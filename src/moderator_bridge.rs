//! Optional Chromium connection to the moderator chat tab the user opens and connects.
use crate::engine::Engine;
use crate::i18n::{tr, trf};
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;
use std::time::Duration;
use tokio::sync::{mpsc, oneshot};
use tokio_tungstenite::tungstenite::Message;

pub const PATH: &str = "/streamerz/moderation";
const FILES: &[(&str, &[u8])] = &[
    (
        "manifest.json",
        include_bytes!("../assets/moderation-extension/manifest.json"),
    ),
    ("bridge.js", include_bytes!("../assets/moderation-extension/bridge.js")),
    ("tab.js", include_bytes!("../assets/moderation-extension/tab.js")),
    ("page.js", include_bytes!("../assets/moderation-extension/page.js")),
];

#[derive(Default)]
pub struct Bridge {
    links: RefCell<HashMap<&'static str, Link>>,
    raiders: RefCell<VecDeque<(String, std::time::Instant)>>,
}

struct Link {
    session: String,
    video: String,
    tx: mpsc::Sender<String>,
    held: Vec<Value>,
    pending: HashMap<String, oneshot::Sender<bool>>,
}

// Shutdown can cancel the server task without reaching the end of its socket loop.
struct Session<'a> {
    bridge: &'a Bridge,
    platform: &'static str,
    id: String,
}

impl Drop for Session<'_> {
    fn drop(&mut self) {
        let mut links = self.bridge.links.borrow_mut();
        if links.get(self.platform).is_some_and(|link| link.session == self.id) {
            links.remove(self.platform);
            drop(links);
            crate::host::chat();
        }
    }
}

pub fn from_extension(origin: Option<&str>) -> bool {
    origin
        .and_then(|o| o.strip_prefix("chrome-extension://"))
        .is_some_and(|id| id.len() == 32 && id.bytes().all(|b| (b'a'..=b'p').contains(&b)))
}

fn id(value: &Value) -> Option<&str> {
    value.as_str().filter(|value| {
        !value.is_empty()
            && value.len() <= 180
            && value
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'='))
    })
}

impl Bridge {
    pub fn held(&self) -> Vec<Value> {
        self.links
            .borrow()
            .get("youtube")
            .map(|link| link.held.clone())
            .unwrap_or_default()
    }

    pub fn forget_youtube(&self, message: &str, approved: bool) {
        let removed = self.links.borrow_mut().get_mut("youtube").is_some_and(|link| {
            let before = link.held.len();
            link.held.retain(|h| h["msgId"] != message);
            if approved {
                if let Some(reply) = link.pending.remove(message) {
                    let _ = reply.send(true);
                }
            }
            before != link.held.len()
        });
        if removed {
            crate::host::chat();
        }
    }

    pub fn take_raider(&self, message: &str) -> bool {
        let mut pending = self.raiders.borrow_mut();
        pending.retain(|(_, at)| at.elapsed() < Duration::from_secs(15));
        let Some(at) = pending.iter().position(|(id, _)| id == message) else {
            return false;
        };
        pending.remove(at);
        true
    }

    fn raid(&self, engine: &Engine, message: &str) {
        if engine.mark_chat_raider(message) {
            return;
        }
        let mut waiting = self.raiders.borrow_mut();
        if waiting.iter().any(|(id, _)| id == message) {
            return;
        }
        if waiting.len() >= 64 {
            waiting.pop_front();
        }
        waiting.push_back((message.into(), std::time::Instant::now()));
    }
}

pub fn setup(engine: &Rc<Engine>) -> Result<Value, String> {
    let folder = crate::extension_folder().with_file_name("moderation-extension");
    let (token, port) = {
        let c = engine.config();
        let token = if c.moderator_bridge_token.is_empty() {
            crate::tiktok_bridge::new_token()
        } else {
            c.moderator_bridge_token.clone()
        };
        let port = c.websockets.port;
        (token, port)
    };
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    for (name, bytes) in FILES {
        crate::tiktok_bridge::write_private(&folder.join(name), bytes).map_err(|e| e.to_string())?;
    }
    let settings = json!({"url": format!("ws://127.0.0.1:{port}{PATH}"), "token": token});
    crate::tiktok_bridge::write_private(&folder.join("config.json"), settings.to_string().as_bytes())
        .map_err(|e| e.to_string())?;
    engine.change(|c| {
        c.moderator_bridge_token = token;
        c.websockets.auto_start = true;
    });
    Ok(json!({"folder": folder}))
}

pub fn disable(engine: &Rc<Engine>) {
    engine.change(|c| c.moderator_bridge_token.clear());
    engine.moderator_bridge.links.borrow_mut().clear();
    engine.moderator_bridge.raiders.borrow_mut().clear();
    crate::host::chat();
}

pub async fn decide(engine: &Rc<Engine>, message: &str, allow: bool, confirmed: bool) -> Result<(), String> {
    if engine.dev() {
        return Err(tr("chat.browser_dev").into());
    }
    if !allow {
        let (video, user, name) = {
            let links = engine.moderator_bridge.links.borrow();
            let link = links
                .get("youtube")
                .ok_or_else(|| tr("chat.browser_disconnected").to_owned())?;
            let held = link
                .held
                .iter()
                .find(|h| h["msgId"] == message)
                .ok_or_else(|| tr("chat.browser_gone").to_owned())?;
            (
                link.video.clone(),
                id(&held["userId"]).unwrap_or_default().to_owned(),
                held["user"].as_str().unwrap_or_default().to_owned(),
            )
        };
        if engine.config().youtube.broadcaster.is_none() || user.is_empty() {
            return Err(tr("chat.browser_ban_account").into());
        }
        if !confirmed {
            let yes = crate::host::confirm(
                trf("chat.browser_ban_confirm", &[("user", &name)]),
                tr("dialogs.cancel"),
                tr("chat.held_ban"),
            );
            if !yes.await.unwrap_or(false) {
                return Ok(());
            }
        }
        if !engine
            .moderator_bridge
            .links
            .borrow()
            .get("youtube")
            .is_some_and(|link| {
                link.video == video && link.held.iter().any(|h| h["msgId"] == message && h["userId"] == user)
            })
        {
            return Err(tr("chat.browser_gone").into());
        }
        engine.youtube_start().ban_user(&video, &user).await?;
        engine.moderator_bridge.forget_youtube(message, false);
        return Ok(());
    }
    let (session, rx) = {
        let mut links = engine.moderator_bridge.links.borrow_mut();
        let link = links
            .get_mut("youtube")
            .ok_or_else(|| tr("chat.browser_disconnected").to_owned())?;
        if !link.held.iter().any(|h| h["msgId"] == message) {
            return Err(tr("chat.browser_gone").into());
        }
        if link.pending.contains_key(message) {
            return Err(tr("chat.browser_waiting").into());
        }
        link.tx
            .try_send(json!({"op": "approve", "id": message}).to_string())
            .map_err(|_| tr("chat.browser_disconnected").to_owned())?;
        let (tx, rx) = oneshot::channel();
        link.pending.insert(message.into(), tx);
        (link.session.clone(), rx)
    };
    if matches!(tokio::time::timeout(Duration::from_secs(6), rx).await, Ok(Ok(true))) {
        return Ok(());
    }
    if let Some(link) = engine
        .moderator_bridge
        .links
        .borrow_mut()
        .get_mut("youtube")
        .filter(|l| l.session == session)
    {
        link.pending.remove(message);
    }
    Err(tr("chat.browser_review_failed").into())
}

pub async fn serve<S>(engine: &Rc<Engine>, ws: tokio_tungstenite::WebSocketStream<S>)
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
{
    let (mut sink, mut stream) = ws.split();
    let Ok(Some(Ok(Message::Text(hello)))) = tokio::time::timeout(Duration::from_secs(5), stream.next()).await else {
        return;
    };
    if hello.len() > 1024 {
        return;
    }
    let Ok(hello) = serde_json::from_str::<Value>(&hello) else {
        return;
    };
    let token = engine.config().moderator_bridge_token.clone();
    if token.is_empty()
        || hello["op"] != "hello"
        || !crate::tiktok_bridge::same(hello["token"].as_str().unwrap_or_default(), &token)
    {
        return;
    }
    let (platform, video) = match hello["platform"].as_str() {
        Some("youtube") if id(&hello["video"]).is_some_and(|v| v.len() == 11) => {
            ("youtube", hello["video"].as_str().unwrap())
        }
        Some("twitch") => ("twitch", ""),
        _ => return,
    };
    let bridge = &engine.moderator_bridge;
    let session = crate::engine::uuid();
    let (tx, mut rx) = mpsc::channel(20);
    bridge.links.borrow_mut().insert(
        platform,
        Link {
            session: session.clone(),
            video: video.into(),
            tx,
            held: Vec::new(),
            pending: HashMap::new(),
        },
    );
    let _cleanup = Session {
        bridge,
        platform,
        id: session.clone(),
    };
    crate::host::chat();
    if sink.send(Message::Text(r#"{"op":"ready"}"#.into())).await.is_ok() {
        // Chromium stops the worker when a WebSocket is silent for 30 seconds.
        let idle = tokio::time::sleep(Duration::from_secs(25));
        tokio::pin!(idle);
        loop {
            tokio::select! {
                _ = &mut idle => {
                    if sink.send(Message::Text(r#"{"op":"idle"}"#.into())).await.is_err() { break; }
                    idle.as_mut().reset(tokio::time::Instant::now() + Duration::from_secs(25));
                }
                received = stream.next() => {
                    match received {
                        Some(Ok(Message::Text(packet))) if packet.len() <= 8192 => {
                            if !bridge.links.borrow().get(platform).is_some_and(|l| l.session == session) {
                                break;
                            }
                            if let Ok(data) = serde_json::from_str(&packet) {
                                incoming(engine, platform, &data);
                            }
                        }
                        Some(Ok(Message::Ping(data))) => {
                            if sink.send(Message::Pong(data)).await.is_err() { break; }
                        }
                        Some(Ok(Message::Pong(_))) => {}
                        _ => break,
                    }
                }
                out = rx.recv() => {
                    let Some(out) = out else { break };
                    if sink.send(Message::Text(out.into())).await.is_err() { break; }
                    idle.as_mut().reset(tokio::time::Instant::now() + Duration::from_secs(25));
                }
            }
        }
    }
}

fn incoming(engine: &Rc<Engine>, platform: &str, data: &Value) {
    let Some(message) = id(&data["id"]) else { return };
    let bridge = &engine.moderator_bridge;
    match (platform, data["op"].as_str()) {
        ("twitch", Some("raid"))
            if id(&data["source"]).is_some_and(|source| source.bytes().all(|b| b.is_ascii_digit())) =>
        {
            bridge.raid(engine, message);
        }
        ("youtube", Some("held")) => {
            let Some(user) = data["user"].as_str().filter(|s| !s.trim().is_empty() && s.len() <= 300) else {
                return;
            };
            let Some(text) = data["text"]
                .as_str()
                .filter(|s| !s.trim().is_empty() && s.len() <= 3000)
            else {
                return;
            };
            if engine.chat_has_message("youtube", message) {
                return;
            }
            if let Some(link) = bridge.links.borrow_mut().get_mut("youtube") {
                if link.held.iter().any(|h| h["msgId"] == message) {
                    return;
                }
                if link.held.len() >= 20 {
                    let first = link.held.remove(0);
                    if let Some(id) = id(&first["msgId"]) {
                        link.pending.remove(id);
                    }
                }
                link.held.push(
                    json!({"platform": "youtube", "msgId": message, "user": user, "text": text,
                    "userId": id(&data["userId"]).unwrap_or_default()}),
                );
            }
            crate::host::chat();
        }
        ("youtube", Some("removed")) => bridge.forget_youtube(message, false),
        ("youtube", Some("approved")) => bridge.forget_youtube(message, true),
        ("youtube", Some("reviewFailed")) => {
            if let Some(tx) = bridge
                .links
                .borrow_mut()
                .get_mut("youtube")
                .and_then(|l| l.pending.remove(message))
            {
                let _ = tx.send(false);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::Chat;

    #[test]
    fn native_raid_matches_the_exact_twitch_message_in_either_arrival_order() {
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let e = crate::engine::tests::engine(json!({"actions": []}));
            let line = |platform: &str, id: &str| Chat {
                platform: platform.into(),
                msg_id: id.into(),
                user: "Ana".into(),
                user_id: "42".into(),
                text: "hello".into(),
                ..Default::default()
            };
            incoming(&e, "twitch", &json!({"op":"raid","id":"before","source":"987"}));
            e.chat(&line("youtube", "before"));
            e.chat(&line("twitch", "before"));
            e.chat(&line("twitch", "after"));
            let gen = e.chat_sync(u64::MAX, 0).0;
            incoming(&e, "twitch", &json!({"op":"raid","id":"after","source":"987"}));
            e.chat(&line("twitch", "ordinary"));
            let (_, reset, lines) = e.chat_sync(gen, 0);
            assert!(reset);
            assert_eq!(
                lines
                    .iter()
                    .filter(|line| line.raider)
                    .map(|line| (line.platform.as_str(), line.msg_id.as_str()))
                    .collect::<Vec<_>>(),
                [("twitch", "before"), ("twitch", "after")]
            );
        });
    }

    #[test]
    fn held_text_stays_private_and_approval_waits_for_the_tab() {
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let e = crate::engine::tests::engine(json!({"actions": []}));
            let (tx, mut rx) = mpsc::channel(1);
            e.moderator_bridge.links.borrow_mut().insert(
                "youtube",
                Link {
                    session: "local-test-session".into(),
                    video: "12345678901".into(),
                    tx,
                    held: Vec::new(),
                    pending: HashMap::new(),
                },
            );
            incoming(
                &e,
                "youtube",
                &json!({"op":"held","id":"review","user":"Ana","text":"held message"}),
            );
            assert_eq!(e.moderator_bridge.held()[0]["text"], "held message");
            assert!(!e.chat_has_message("youtube", "review"));
            let (result, ()) = tokio::join!(decide(&e, "review", true, false), async {
                let command: Value = serde_json::from_str(&rx.recv().await.unwrap()).unwrap();
                assert_eq!(command, json!({"op":"approve","id":"review"}));
                assert_eq!(e.moderator_bridge.held().len(), 1);
                incoming(&e, "youtube", &json!({"op":"removed","id":"review"}));
                assert!(e.moderator_bridge.links.borrow()["youtube"]
                    .pending
                    .contains_key("review"));
                incoming(&e, "youtube", &json!({"op":"approved","id":"review"}));
            });
            assert!(result.is_ok());
            assert!(e.moderator_bridge.held().is_empty());
            assert!(!e.chat_has_message("youtube", "review"));
        });
    }

    #[test]
    fn youtube_held_ban_checks_broadcaster_config_even_before_youtube_runner_starts() {
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let e = crate::engine::tests::engine(json!({"actions": []}));
            let (tx, _rx) = mpsc::channel(1);
            e.moderator_bridge.links.borrow_mut().insert(
                "youtube",
                Link {
                    session: "local-test-session".into(),
                    video: "12345678901".into(),
                    tx,
                    held: Vec::new(),
                    pending: HashMap::new(),
                },
            );
            incoming(
                &e,
                "youtube",
                &json!({"op":"held","id":"ban1","user":"Spammer","userId":"UCspammer123","text":"spam"}),
            );
            // Without a logged-in YouTube broadcaster account, banning fails with browser_ban_account.
            let err = decide(&e, "ban1", false, true).await.unwrap_err();
            assert_eq!(err, tr("chat.browser_ban_account"));

            // With a logged-in broadcaster account (even when the YouTube runner has not started yet),
            // decide reaches confirmation instead of rejecting with browser_ban_account.
            e.change(|c| {
                c.youtube.broadcaster = Some(crate::youtube::YouTubeAccount {
                    channel_id: "UCbroadcaster".into(),
                    ..Default::default()
                });
            });
            assert!(e.youtube().is_none());
            let (res, ()) = tokio::join!(decide(&e, "ban1", false, false), async {
                tokio::task::yield_now().await;
                let prompt = crate::core::prompts::list().pop().expect("confirm ban prompt");
                crate::core::prompts::answer(prompt.id, json!(false)).unwrap();
            });
            assert!(res.is_ok());
            assert!(
                e.youtube().is_none(),
                "cancelling confirmation must not start the YouTube runner"
            );
        });
    }
}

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
    ("icon.png", include_bytes!("../assets/moderation-extension/icon.png")),
    (
        "_locales/en/messages.json",
        include_bytes!("../assets/moderation-extension/_locales/en/messages.json"),
    ),
    (
        "_locales/pt_BR/messages.json",
        include_bytes!("../assets/moderation-extension/_locales/pt_BR/messages.json"),
    ),
    (
        "moderation/background.js",
        include_bytes!("../assets/moderation-extension/moderation/background.js"),
    ),
    (
        "moderation/controller.js",
        include_bytes!("../assets/moderation-extension/moderation/controller.js"),
    ),
    (
        "moderation/page.js",
        include_bytes!("../assets/moderation-extension/moderation/page.js"),
    ),
    (
        "moderation/standalone.js",
        include_bytes!("../assets/moderation-extension/moderation/standalone.js"),
    ),
    (
        "moderation/tab.js",
        include_bytes!("../assets/moderation-extension/moderation/tab.js"),
    ),
];

#[derive(Default)]
pub struct Bridge {
    links: RefCell<HashMap<&'static str, Link>>,
    raiders: RefCell<VecDeque<(String, String, std::time::Instant)>>,
    raid_channels: RefCell<VecDeque<(String, String)>>,
}

struct Link {
    session: String,
    video: String,
    tx: mpsc::Sender<String>,
    ready: bool,
    held: Vec<Value>,
    seen_holds: VecDeque<String>,
    pending: HashMap<String, (u64, oneshot::Sender<bool>)>,
}

// Shutdown can cancel the server task without reaching the end of its socket loop.
struct Session<'a> {
    bridge: &'a Bridge,
    platform: &'static str,
    id: String,
}

struct Review<'a> {
    pending: Option<(&'a Bridge, &'a str, &'a str)>,
    audit: u64,
    finished: bool,
}

impl Review<'_> {
    fn finish(mut self, result: Result<bool, &str>) {
        self.finished = true;
        crate::core::moderation_rules::complete(self.audit, result);
    }
}

impl Drop for Review<'_> {
    fn drop(&mut self) {
        if let Some((bridge, session, message)) = self.pending {
            if let Some(link) = bridge
                .links
                .borrow_mut()
                .get_mut("youtube")
                .filter(|link| link.session == session)
            {
                if link.pending.get(message).is_some_and(|(audit, _)| *audit == self.audit) {
                    link.pending.remove(message);
                }
            }
        }
        if !self.finished {
            crate::core::moderation_rules::unknown(self.audit);
        }
    }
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
    pub fn feed(&self, platform: &str) -> Option<bool> {
        self.links.borrow().get(platform).map(|link| link.ready)
    }

    fn set_feed(&self, platform: &str, ready: bool) {
        let changed = self
            .links
            .borrow_mut()
            .get_mut(platform)
            .is_some_and(|link| std::mem::replace(&mut link.ready, ready) != ready);
        if changed {
            crate::host::chat();
        }
    }

    pub fn remember_raid_channel(&self, id: &str, name: &str) {
        if id.is_empty() || name.is_empty() || !self.links.borrow().contains_key("twitch") {
            return;
        }
        let mut channels = self.raid_channels.borrow_mut();
        channels.retain(|(previous, _)| previous != id);
        if channels.len() == 16 {
            channels.pop_front();
        }
        channels.push_back((id.into(), name.into()));
    }

    pub fn raid_channel(&self, id: &str) -> Option<String> {
        self.raid_channels
            .borrow()
            .iter()
            .find(|(channel, _)| channel == id)
            .map(|(_, name)| name.clone())
    }

    /// Every channel a raid is known to come from, by its id.
    pub fn raid_channels(&self) -> std::collections::VecDeque<(String, String)> {
        self.raid_channels.borrow().clone()
    }

    pub fn held(&self) -> Vec<Value> {
        self.links
            .borrow()
            .get("youtube")
            .map(|link| link.held.clone())
            .unwrap_or_default()
    }

    pub fn known_hold(&self, video: &str, message: &str) -> bool {
        self.links
            .borrow()
            .get("youtube")
            .is_some_and(|link| link.video == video && link.seen_holds.iter().any(|id| id == message))
    }

    pub fn forget_youtube(&self, message: &str, approved: bool) {
        let mut external = false;
        let removed = self.links.borrow_mut().get_mut("youtube").is_some_and(|link| {
            let before = link.held.len();
            link.held.retain(|h| h["msgId"] != message);
            if approved {
                let was_held = link
                    .seen_holds
                    .iter()
                    .position(|id| id == message)
                    .and_then(|index| link.seen_holds.remove(index))
                    .is_some();
                if let Some((_, reply)) = link.pending.remove(message) {
                    let _ = reply.send(true);
                } else {
                    external = was_held;
                }
            }
            before != link.held.len()
        });
        if external {
            crate::core::moderation_rules::browser_resolved_elsewhere();
        }
        if removed {
            crate::host::chat();
        }
    }

    pub fn take_raider(&self, message: &str) -> Option<String> {
        let mut pending = self.raiders.borrow_mut();
        pending.retain(|(_, _, at)| at.elapsed() < Duration::from_secs(15));
        let index = pending.iter().position(|(id, _, _)| id == message)?;
        pending.remove(index).map(|(_, source, _)| source)
    }

    fn raid(&self, engine: &Engine, message: &str, source: &str) {
        if engine.mark_chat_raider(message, source) {
            return;
        }
        let mut waiting = self.raiders.borrow_mut();
        if waiting.iter().any(|(id, _, _)| id == message) {
            return;
        }
        if waiting.len() >= 64 {
            waiting.pop_front();
        }
        waiting.push_back((message.into(), source.into(), std::time::Instant::now()));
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
        let path = folder.join(name);
        crate::fileio::make_parent(&path).map_err(|e| e.to_string())?;
        crate::tiktok_bridge::write_private(&path, bytes).map_err(|e| e.to_string())?;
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
        crate::core::modules::require(engine, "youtube")?;
        let review = Review {
            pending: None,
            audit: crate::core::moderation_rules::browser_review(true),
            finished: false,
        };
        let result = engine.youtube_start().ban_user(&video, &user).await;
        review.finish(result.as_ref().map(|_| true).map_err(String::as_str));
        result?;
        engine.moderator_bridge.forget_youtube(message, false);
        return Ok(());
    }
    let (session, audit, rx) = {
        let mut links = engine.moderator_bridge.links.borrow_mut();
        let link = links
            .get_mut("youtube")
            .ok_or_else(|| tr("chat.browser_disconnected").to_owned())?;
        let held = link
            .held
            .iter()
            .find(|held| held["msgId"] == message)
            .ok_or_else(|| tr("chat.browser_gone").to_owned())?;
        if held["canApprove"] == false {
            return Err(tr("chat.browser_cannot_approve").into());
        }
        if link.pending.contains_key(message) {
            return Err(tr("chat.browser_waiting").into());
        }
        link.tx
            .try_send(json!({"op": "approve", "id": message}).to_string())
            .map_err(|_| tr("chat.browser_disconnected").to_owned())?;
        let (tx, rx) = oneshot::channel();
        let audit = crate::core::moderation_rules::browser_review(false);
        link.pending.insert(message.into(), (audit, tx));
        (link.session.clone(), audit, rx)
    };
    let review = Review {
        pending: Some((&engine.moderator_bridge, &session, message)),
        audit,
        finished: false,
    };
    let error = tr("chat.browser_review_failed");
    match tokio::time::timeout(Duration::from_secs(6), rx).await {
        Ok(Ok(true)) => {
            review.finish(Ok(true));
            Ok(())
        }
        Ok(Ok(false)) => {
            review.finish(Err(error));
            Err(error.into())
        }
        _ => Err(error.into()),
    }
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
            ready: false,
            held: Vec::new(),
            seen_holds: VecDeque::new(),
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
    let bridge = &engine.moderator_bridge;
    if data["op"] == "feed" {
        if let Some(ready) = data["ready"].as_bool() {
            bridge.set_feed(platform, ready);
        }
        return;
    }
    let Some(message) = id(&data["id"]) else { return };
    match (platform, data["op"].as_str()) {
        ("twitch", Some("raid")) => {
            if let Some(source) = id(&data["source"]).filter(|source| source.bytes().all(|b| b.is_ascii_digit())) {
                bridge.set_feed(platform, true);
                bridge.raid(engine, message, source);
            }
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
            bridge.set_feed(platform, true);
            if let Some(link) = bridge.links.borrow_mut().get_mut("youtube") {
                let entry = json!({"platform": "youtube", "msgId": message, "user": user, "text": text,
                    "userId": id(&data["userId"]).unwrap_or_default(), "canApprove": data["canApprove"] != false});
                if let Some(held) = link.held.iter_mut().find(|held| held["msgId"] == message) {
                    if *held != entry {
                        *held = entry;
                        crate::host::chat();
                    }
                    return;
                }
                if link.held.len() >= 20 {
                    let first = link.held.remove(0);
                    if let Some(id) = id(&first["msgId"]) {
                        link.pending.remove(id);
                    }
                }
                if !link.seen_holds.iter().any(|id| id == message) {
                    if link.seen_holds.len() == 64 {
                        link.seen_holds.pop_front();
                    }
                    link.seen_holds.push_back(message.into());
                }
                link.held.push(entry);
            }
            crate::host::chat();
        }
        ("youtube", Some("removed")) => bridge.forget_youtube(message, false),
        ("youtube", Some("approved")) => bridge.forget_youtube(message, true),
        ("youtube", Some("reviewFailed")) => {
            if let Some((_, tx)) = bridge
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
                    .filter_map(|line| Some((
                        line.platform.as_str(),
                        line.msg_id.as_str(),
                        line.raid_source.as_deref()?
                    )))
                    .collect::<Vec<_>>(),
                [("twitch", "before", "987"), ("twitch", "after", "987")]
            );
            let line = lines.iter().find(|line| line.raid_source.is_some()).unwrap();
            assert!(crate::core::chat::overlay_line(&e, line, "")
                .get("raidSource")
                .is_none());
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
                    ready: true,
                    held: Vec::new(),
                    seen_holds: VecDeque::new(),
                    pending: HashMap::new(),
                },
            );
            incoming(
                &e,
                "youtube",
                &json!({"op":"held","id":"review","user":"Ana","text":"held message"}),
            );
            assert_eq!(e.moderator_bridge.held()[0]["text"], "held message");
            assert!(e.moderator_bridge.known_hold("12345678901", "review"));
            assert!(!e.moderator_bridge.known_hold("abcdef12345", "review"));
            assert!(!e.chat_has_message("youtube", "review"));
            let cancelled = tokio::task::spawn_local({
                let e = e.clone();
                async move { decide(&e, "review", true, false).await }
            });
            assert!(rx.recv().await.is_some());
            cancelled.abort();
            assert!(cancelled.await.unwrap_err().is_cancelled());
            assert!(!e.moderator_bridge.links.borrow()["youtube"]
                .pending
                .contains_key("review"));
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
            assert!(!e.moderator_bridge.known_hold("12345678901", "review"));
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
                    ready: true,
                    held: Vec::new(),
                    seen_holds: VecDeque::new(),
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

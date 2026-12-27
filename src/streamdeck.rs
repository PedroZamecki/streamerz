//! The server the Streamer.bot Elgato Stream Deck plugin (`bot.streamer.streamdeck`) connects to, as
//! Streamer.bot runs it on port 8059: the plugin talks the usual WebSocket API (GetActions, DoAction,
//! Subscribe), with no Hello first; the Stream Deck sub-actions push `{"request": "SetTitle", "data":
//! {...}}` to it; Connected and Disconnected fire as it comes and goes. All of it checked against
//! Streamer.bot 1.0.7's own server and the plugin's code. Off unless turned on (Servers page).
//!
//! Streamer.bot Decks need Streamer.bot's website, which Streamerz doesn't use: their sub-actions
//! (21001-21010) are kept on import and skipped with a log line.

use crate::engine::Engine;
use crate::model::Obj;
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::rc::Rc;
use tokio::net::TcpListener;
use tokio_tungstenite::tungstenite::Message;

/// Maximum local image size read by Set Background (16 MiB).
const MAX_IMAGE_BYTES: u64 = 16 << 20;

pub const T_CONNECTED: u32 = 17002;
pub const T_DISCONNECTED: u32 = 17003;
/// What a button press is, in its arguments (`__source`).
const T_ACTION: u32 = 17001;
/// Its connections listen to events with ids from here, apart from the WebSocket server's.
const IDS: u64 = 1 << 40;

/// Streamer.bot's streamDeckSettings.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub auto_start: bool,
    pub address: String,
    pub port: u16,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            auto_start: false,
            address: "127.0.0.1".into(),
            port: 8059,
        }
    }
}

/// Aborts all active client tasks when the server itself is stopped.
struct Children(Vec<tokio::task::AbortHandle>);

impl Drop for Children {
    fn drop(&mut self) {
        for h in self.0.drain(..) {
            h.abort();
        }
    }
}

/// The server, until dropped (its task aborted).
pub async fn run(e: Rc<Engine>, s: Settings) {
    let l = crate::listen::until_bound(
        async || TcpListener::bind((s.address.as_str(), s.port)).await,
        |err| {
            crate::error::record_active(
                "server.stream_deck",
                crate::error::StreamerzError::stream_deck_server_start(&s.address, s.port, &err.to_string()),
            );
        },
    )
    .await;
    crate::error::clear_active("server.stream_deck");
    crate::say(format!("Stream Deck server on ws://{}:{}/", s.address, s.port));
    let mut next = IDS;
    let mut children = Children(Vec::new());
    loop {
        let (tcp, _) = crate::listen::accept(&l).await;
        children.0.retain(|h| !h.is_finished());
        next += 1;
        let (e, id) = (e.clone(), next);
        let handle = tokio::task::spawn_local(async move {
            if let Err(err) = connection(&e, tcp, id).await {
                crate::warn(format!("Stream Deck: {err}"));
            }
        })
        .abort_handle();
        children.0.push(handle);
    }
}

/// Leaves the plugins (and fires Disconnected) however the connection ends.
struct Gone(Rc<Engine>, u64);

impl Drop for Gone {
    fn drop(&mut self) {
        self.0.stream_deck_remove(self.1);
        self.0.unlisten(self.1);
        self.0.fire(
            T_DISCONNECTED,
            "Disconnected",
            "Elgato/Stream Deck",
            "streamdeck",
            &Obj::new(),
            |_| true,
        );
        self.0.emit("StreamDeck", "Disconnected", || json!({}));
    }
}

async fn connection(e: &Rc<Engine>, tcp: tokio::net::TcpStream, id: u64) -> Result<(), String> {
    // The same door as the WebSocket server's: a page on another website is refused, and its requests
    // that change settings need that server's password when it has one (the plugin never asks for them).
    let allowed = e.config().websockets.allowed_origins.clone();
    let (ws, _) = crate::servers::accept(tcp, String::new(), allowed, false, false).await?;
    let (mut sink, mut stream) = ws.split();
    // What the sub-actions push, and the events it subscribed to.
    let (push_tx, mut push_rx) = tokio::sync::mpsc::unbounded_channel::<String>();
    let queue = Rc::new(crate::engine::events::EventQueue::default());
    e.stream_deck_add(id, push_tx);
    let _gone = Gone(e.clone(), id);
    e.fire(
        T_CONNECTED,
        "Connected",
        "Elgato/Stream Deck",
        "streamdeck",
        &Obj::new(),
        |_| true,
    );
    e.emit("StreamDeck", "Connected", || json!({}));
    let mut subs = crate::engine::events::Subs::new();
    let session = async {
        loop {
            let out: String = tokio::select! {
                m = stream.next() => {
                    let t = match m {
                        Some(Ok(Message::Text(t))) => t,
                        Some(Ok(Message::Ping(data))) => {
                            sink.send(Message::Pong(data)).await.map_err(|x| x.to_string())?;
                            continue;
                        }
                        Some(Ok(Message::Close(_))) | None | Some(Err(_)) => return Ok(()),
                        _ => continue,
                    };
                    let Ok(mut req) = serde_json::from_str::<Value>(&t) else { continue };
                    let rid = req.get("id").cloned().unwrap_or(Value::Null);
                    match req["request"].as_str().unwrap_or("") {
                        "Subscribe" | "UnSubscribe" => {
                            let ev = req.get("events").cloned().unwrap_or(json!({}));
                            crate::engine::events::update(&mut subs, &ev, req["request"] == "Subscribe");
                            e.listen_external(id, &subs, &queue);
                            json!({"id": rid, "events": ev, "status": "ok"}).to_string()
                        }
                        // A button: the action runs with where it came from, as Streamer.bot's does.
                        "DoAction" => {
                            if let Some(a) = req["args"].as_object_mut() {
                                a.insert("__source".into(), T_ACTION.into());
                                a.insert("eventSource".into(), "streamdeck".into());
                            } else {
                                req["args"] = json!({"__source": T_ACTION, "eventSource": "streamdeck"});
                            }
                            crate::servers::answer(e, &req, false).unwrap_or(json!({"id": rid})).to_string()
                        }
                        _ => crate::servers::answer(e, &req, false).unwrap_or(json!({"id": rid})).to_string(),
                    }
                }
                p = push_rx.recv() => match p { Some(p) => p, None => return Ok(()) },
                event = queue.front() => {
                    sink.send(Message::Text(event.to_string().into())).await.map_err(|x| x.to_string())?;
                    queue.sent();
                    continue;
                }
            };
            sink.send(Message::Text(out.into())).await.map_err(|x| x.to_string())?;
        }
    };
    tokio::select! {
        biased;
        _ = queue.overloaded() => {}
        result = session => return result,
    }
    crate::servers::close_overloaded(&mut sink).await;
    Ok(())
}

/// What a Stream Deck sub-action pushes to the plugin, by its code and fields (already expanded).
pub fn push(kind: u64, o: &Obj) -> Option<Value> {
    let s = |k: &str| o.get(k).map(crate::vars::text).unwrap_or_default();
    let state = o
        .get("state")
        .and_then(|v| v.as_f64().or_else(|| v.as_str().and_then(|t| t.trim().parse().ok())))
        .filter(|x| x.is_finite())
        .unwrap_or(0.0)
        .max(0.0) as u64;
    let button = s("buttonId");
    let (request, data) = match kind {
        11001 => (
            "SetTitle",
            json!({"buttonId": button, "text": s("title"), "state": state}),
        ),
        11002 => {
            let mut d = json!({"buttonId": button, "state": state});
            let color = s("color");
            if !color.is_empty() {
                d["color"] = color.into();
            }
            let image = s("image");
            let lower = image.to_ascii_lowercase();
            if lower.starts_with("http://") || lower.starts_with("https://") {
                d["imageUrl"] = image.into();
            } else if !image.is_empty() {
                use base64::Engine as _;
                match std::fs::metadata(&image) {
                    Ok(meta) if meta.len() > MAX_IMAGE_BYTES => {
                        crate::warn(format!("Stream Deck Set Background: {image}: file is too large"));
                    }
                    Ok(_) => match std::fs::read(&image) {
                        Ok(b) => d["imageBase64"] = base64::engine::general_purpose::STANDARD.encode(b).into(),
                        Err(err) => crate::warn(format!("Stream Deck Set Background: {image}: {err}")),
                    },
                    Err(err) => crate::warn(format!("Stream Deck Set Background: {image}: {err}")),
                }
            }
            ("SetImage", d)
        }
        11004 => ("SetState", json!({"buttonId": button, "state": state})),
        11005 => ("ShowAlert", json!({"buttonId": button})),
        11006 => ("ShowOk", json!({"buttonId": button})),
        11007 => ("ToggleState", json!({"buttonId": button})),
        11008 => ("SetValue", json!({"buttonId": button, "value": s("value")})),
        _ => return None,
    };
    Some(json!({"request": request, "data": data}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn obj(v: Value) -> Obj {
        v.as_object().cloned().unwrap_or_default()
    }

    #[test]
    fn push_formats_all_subactions_and_handles_images() {
        let m = push(11001, &obj(json!({"buttonId": "b1", "title": "Live", "state": "1"}))).unwrap();
        assert_eq!(
            m,
            json!({"request": "SetTitle", "data": {"buttonId": "b1", "text": "Live", "state": 1}})
        );

        let url = push(
            11002,
            &obj(json!({"buttonId": "b1", "color": "#ff0000", "image": "HTTPS://example.test/a.png", "state": -3})),
        )
        .unwrap();
        assert_eq!(url["request"], "SetImage");
        assert_eq!(url["data"]["color"], "#ff0000");
        assert_eq!(url["data"]["imageUrl"], "HTTPS://example.test/a.png");
        assert_eq!(url["data"]["state"], 0);

        // Local image is base64-encoded.
        let path = std::env::temp_dir().join(format!("streamerz-sd-{}.bin", crate::engine::uuid()));
        std::fs::write(&path, b"PNG!").unwrap();
        let file = push(11002, &obj(json!({"buttonId": "b2", "image": path.to_string_lossy()}))).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(file["data"]["imageBase64"], "UE5HIQ==");

        assert_eq!(
            push(11004, &obj(json!({"buttonId": "b1", "state": 2}))).unwrap()["request"],
            "SetState"
        );
        assert_eq!(
            push(11005, &obj(json!({"buttonId": "b1"}))).unwrap()["request"],
            "ShowAlert"
        );
        assert_eq!(
            push(11006, &obj(json!({"buttonId": "b1"}))).unwrap()["request"],
            "ShowOk"
        );
        assert_eq!(
            push(11007, &obj(json!({"buttonId": "b1"}))).unwrap()["request"],
            "ToggleState"
        );
        assert_eq!(
            push(11008, &obj(json!({"buttonId": "b1", "value": "42"}))).unwrap(),
            json!({"request": "SetValue", "data": {"buttonId": "b1", "value": "42"}})
        );
        assert!(push(11003, &obj(json!({}))).is_none());
    }

    #[test]
    fn server_handles_doaction_push_and_stops_clients_on_abort() {
        use crate::engine::tests::{action, engine, log, run};
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut up = action("up", "up", json!([log("T sd-up")]));
        up["triggers"] = json!([{"id": "t1", "type": T_CONNECTED, "enabled": true}]);
        let mut down = action("down", "down", json!([log("T sd-down")]));
        down["triggers"] = json!([{"id": "t2", "type": T_DISCONNECTED, "enabled": true}]);
        let btn = action("btn", "Button", json!([log("T btn %__source% %eventSource%")]));
        let e = engine(json!({"actions": [up, down, btn]}));

        let out = run(async move {
            let probe = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let port = probe.local_addr().unwrap().port();
            drop(probe);

            let srv = tokio::task::spawn_local(run_server(e.clone(), port)).abort_handle();
            let url = format!("ws://127.0.0.1:{port}/");
            let deadline = tokio::time::Instant::now() + Duration::from_secs(2);
            let mut ws = loop {
                match crate::http::ws_connect(&url).await {
                    Ok((ws, _)) => break ws,
                    Err(err) if tokio::time::Instant::now() < deadline => {
                        let _ = err;
                        tokio::time::sleep(Duration::from_millis(15)).await;
                    }
                    Err(err) => panic!("streamdeck server did not accept on {url}: {err}"),
                }
            };

            // Subscribe and DoAction work over the Stream Deck link.
            ws.send(Message::Text(
                json!({"request": "DoAction", "id": "1", "action": {"id": "btn"}})
                    .to_string()
                    .into(),
            ))
            .await
            .unwrap();
            let reply = tokio::time::timeout(Duration::from_secs(2), ws.next())
                .await
                .unwrap()
                .unwrap()
                .unwrap();
            let v: Value = serde_json::from_str(reply.to_text().unwrap()).unwrap();
            assert_eq!(v["id"], "1");
            assert_eq!(v["status"], "ok");

            // Aborting the server task aborts the connected client and triggers Disconnected.
            srv.abort();
            tokio::time::sleep(Duration::from_millis(120)).await;
        });
        assert!(out.contains(&"T sd-up".to_string()), "{out:?}");
        assert!(out.contains(&"T btn 17001 streamdeck".to_string()), "{out:?}");
        assert!(out.contains(&"T sd-down".to_string()), "{out:?}");
    }

    #[test]
    fn other_websites_are_refused_and_settings_need_the_websocket_password() {
        use crate::engine::tests::{action, engine, log, run};
        use tokio_tungstenite::tungstenite::client::IntoClientRequest;
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let btn = action("btn", "Button", json!([log("T btn")]));
        let e = engine(json!({"actions": [btn]}));
        run(async move {
            e.change(|c| c.websockets.enable_auth = true);
            let probe = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let port = probe.local_addr().unwrap().port();
            drop(probe);
            let srv = tokio::task::spawn_local(run_server(e.clone(), port)).abort_handle();
            let url = format!("ws://127.0.0.1:{port}/");
            let deadline = tokio::time::Instant::now() + Duration::from_secs(2);
            // The plugin (no Origin) gets in.
            let mut ws = loop {
                match crate::http::ws_connect(&url).await {
                    Ok((ws, _)) => break ws,
                    Err(_) if tokio::time::Instant::now() < deadline => {
                        tokio::time::sleep(Duration::from_millis(15)).await
                    }
                    Err(err) => panic!("streamdeck server did not accept on {url}: {err}"),
                }
            };
            // A page on another website doesn't.
            let mut request = url.as_str().into_client_request().unwrap();
            request
                .headers_mut()
                .insert("Origin", "https://evil.example".parse().unwrap());
            assert!(tokio_tungstenite::connect_async(request).await.is_err());

            let mut ask = async |request: Value| -> Value {
                ws.send(Message::Text(request.to_string().into())).await.unwrap();
                let reply = tokio::time::timeout(Duration::from_secs(2), ws.next())
                    .await
                    .unwrap()
                    .unwrap()
                    .unwrap();
                serde_json::from_str(reply.to_text().unwrap()).unwrap()
            };
            let saved = ask(json!({"request": "StreamerzSave", "id": "s", "what": "action",
                "item": {"id": "new", "name": "New"}}))
            .await;
            assert_eq!(saved["status"], "error", "{saved}");
            assert!(e.config().actions.actions.iter().all(|a| a.id != "new"));
            let pressed = ask(json!({"request": "DoAction", "id": "1", "action": {"id": "btn"}})).await;
            assert_eq!(pressed["status"], "ok", "a button still runs its action");
            srv.abort();
        });
    }

    async fn run_server(e: Rc<Engine>, port: u16) {
        run(
            e,
            Settings {
                auto_start: true,
                address: "127.0.0.1".into(),
                port,
            },
        )
        .await;
    }
}

//! Streamer.bot's servers, as drop-ins: the WebSocket server (requests, authentication, events),
//! the HTTP server and the UDP server. Answers are shaped like the real Streamer.bot's (captured from
//! it). They run on the engine's thread and restart when their settings change; a server that's off
//! opens nothing.

use crate::core::protocol::unless_held;
use crate::engine::{events, Engine};
use crate::model::{s as field, Obj};
use base64::Engine as _;
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream, UdpSocket};
use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode;
use tokio_tungstenite::tungstenite::protocol::CloseFrame;
use tokio_tungstenite::tungstenite::Message;

/// The Streamer.bot API level copied (GetInfo/Hello report it, so version-checking clients work).
pub const API_VERSION: &str = "1.0.7";
pub const EVENTS: &str = include_str!("events.json");

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct WsSettings {
    pub auto_start: bool,
    pub address: String,
    pub port: u16,
    pub endpoint: String,
    pub enable_auth: bool,
    pub auth_enforce: bool,
    pub auth_password: String,
    /// WebSocket clients ({id, name, endpoint, autoConnect, reconnectOnDisconnect, retryInterval, ...})
    /// and custom servers ({id, name, address, port, endpoint, autoStart, ...}).
    pub connections: Vec<Obj>,
    pub servers: Vec<Obj>,
    /// Websites (origins like `https://overlays.example.com`), one per line, allowed to connect from
    /// a browser besides local pages. Also used by the HTTP server.
    pub allowed_origins: String,
}

impl WsSettings {
    /// Listener changes exclude client/server lists, without cloning and discarding those lists.
    fn listener_settings(&self) -> Self {
        Self {
            auto_start: self.auto_start,
            address: self.address.clone(),
            port: self.port,
            endpoint: self.endpoint.clone(),
            enable_auth: self.enable_auth,
            auth_enforce: self.auth_enforce,
            auth_password: self.auth_password.clone(),
            allowed_origins: self.allowed_origins.clone(),
            connections: Vec::new(),
            servers: Vec::new(),
        }
    }
}

impl Default for WsSettings {
    fn default() -> Self {
        WsSettings {
            auto_start: true,
            address: "127.0.0.1".into(),
            port: 8080,
            endpoint: "/".into(),
            enable_auth: false,
            auth_enforce: false,
            auth_password: String::new(),
            connections: Vec::new(),
            servers: Vec::new(),
            allowed_origins: String::new(),
        }
    }
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct HttpSettings {
    pub auto_start: bool,
    pub address: String,
    pub port: u16,
}

impl Default for HttpSettings {
    fn default() -> Self {
        HttpSettings {
            auto_start: false,
            address: "127.0.0.1".into(),
            port: 7474,
        }
    }
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct UdpSettings {
    pub auto_start: bool,
    pub port: u16,
}

impl Default for UdpSettings {
    fn default() -> Self {
        UdpSettings {
            auto_start: false,
            port: 4242,
        }
    }
}

const RETRY_WS: u8 = 1 << 0;
const RETRY_HTTP: u8 = 1 << 1;
const RETRY_UDP: u8 = 1 << 2;
const RETRY_STREAM_DECK: u8 = 1 << 3;

static SERVER_RETRY: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
static SERVER_RETRY_NOTIFY: std::sync::OnceLock<tokio::sync::Notify> = std::sync::OnceLock::new();

fn retry_notify() -> &'static tokio::sync::Notify {
    SERVER_RETRY_NOTIFY.get_or_init(tokio::sync::Notify::new)
}

/// Ask `servers::run` to rebind a built-in server immediately (used by UI error recovery).
#[allow(clippy::result_large_err)]
pub fn trigger_server_retry(target: &str) -> crate::error::Result<()> {
    let bit = match target {
        "websocket" => RETRY_WS,
        "http" => RETRY_HTTP,
        "udp" => RETRY_UDP,
        "stream_deck" => RETRY_STREAM_DECK,
        _ => {
            return Err(crate::error::StreamerzError::not_found(format!(
                "unknown server '{target}'"
            )))
        }
    };
    SERVER_RETRY.fetch_or(bit, std::sync::atomic::Ordering::SeqCst);
    retry_notify().notify_one();
    Ok(())
}

/// Start the servers that are on, and restart them when their settings change.
pub async fn run(e: Rc<Engine>) {
    if e.config().instance_id.is_empty() {
        e.change(|c| c.instance_id = crate::engine::uuid());
    }
    let mut rx = e.subscribe();
    let mut running: [Option<tokio::task::AbortHandle>; 3] = Default::default();
    let mut extra: Vec<tokio::task::AbortHandle> = Vec::new();
    let mut custom_error_keys: Vec<String> = Vec::new();
    let mut last_ws: Option<WsSettings> = None;
    let mut last_http: Option<HttpSettings> = None;
    let mut last_udp: Option<UdpSettings> = None;
    let mut last_extra: Option<(Vec<crate::model::Obj>, Vec<crate::model::Obj>)> = None;
    let mut deck: Option<(crate::streamdeck::Settings, Option<tokio::task::AbortHandle>)> = None;
    // The sound outputs are followed only while an action listens for Sound Device Changed.
    let mut devices: Option<tokio::task::AbortHandle> = None;
    let notify = retry_notify();
    loop {
        let retry = SERVER_RETRY.swap(0, std::sync::atomic::Ordering::SeqCst);
        match (e.wants_device_events(), devices.is_some()) {
            (true, false) => {
                devices =
                    Some(tokio::task::spawn_local(crate::engine::sounds::follow_devices(e.clone())).abort_handle());
            }
            (false, true) => {
                if let Some(h) = devices.take() {
                    h.abort();
                }
            }
            _ => {}
        }
        // The Stream Deck plugin's server: on only when turned on, restarted when its settings change.
        let (next_deck, next_extra, next_ws, next_http, next_udp) = {
            let c = rx.borrow_and_update();
            let next_deck = (deck.as_ref().map(|d| &d.0) != Some(&c.stream_deck) || (retry & RETRY_STREAM_DECK) != 0)
                .then(|| c.stream_deck.clone());
            let next_extra = last_extra
                .as_ref()
                .is_none_or(|(conns, srvs)| *conns != c.websockets.connections || *srvs != c.websockets.servers)
                .then(|| (c.websockets.connections.clone(), c.websockets.servers.clone()));
            let ws_now = c.websockets.listener_settings();
            let next_ws = (last_ws.as_ref() != Some(&ws_now) || (retry & RETRY_WS) != 0).then_some(ws_now);
            let next_http = (last_http.as_ref() != Some(&c.http) || (retry & RETRY_HTTP) != 0).then(|| c.http.clone());
            let next_udp = (last_udp.as_ref() != Some(&c.udp) || (retry & RETRY_UDP) != 0).then(|| c.udp.clone());
            (next_deck, next_extra, next_ws, next_http, next_udp)
        };
        if let Some(now_deck) = next_deck {
            if let Some(h) = deck.take().and_then(|d| d.1) {
                h.abort();
            }
            if !now_deck.auto_start {
                crate::error::clear_active("server.stream_deck");
            }
            let h = now_deck
                .auto_start
                .then(|| tokio::task::spawn_local(crate::streamdeck::run(e.clone(), now_deck.clone())).abort_handle());
            deck = Some((now_deck, h));
        }
        if let Some(now_extra) = next_extra {
            for h in extra.drain(..) {
                h.abort();
            }
            for key in custom_error_keys.drain(..) {
                crate::error::clear_active(&key);
            }
            for c in now_extra.0.iter().filter(|c| flag(c, "autoConnect")).cloned() {
                extra.push(tokio::task::spawn_local(ws_client(e.clone(), c)).abort_handle());
            }
            for s in now_extra.1.iter().filter(|s| flag(s, "autoStart")).cloned() {
                custom_error_keys.push(format!("server.custom:{}", field(&s, "name")));
                extra.push(tokio::task::spawn_local(custom_server(e.clone(), s)).abort_handle());
            }
            last_extra = Some(now_extra);
        }
        if let Some(ws) = next_ws {
            if let Some(task) = running[0].take() {
                task.abort();
            }
            if ws.auto_start {
                running[0] = Some(tokio::task::spawn_local(websocket(e.clone(), ws.clone())).abort_handle());
            } else {
                crate::error::clear_active("server.websocket");
            }
            last_ws = Some(ws);
        }
        if let Some(http) = next_http {
            if let Some(task) = running[1].take() {
                task.abort();
                if let Some(previous) = last_http.as_ref() {
                    http_waiters(&previous.address, previous.port, false);
                }
            }
            if http.auto_start {
                running[1] = Some(tokio::task::spawn_local(http_server(e.clone(), http.clone())).abort_handle());
            } else {
                crate::core::status::clear_failure("http");
                crate::error::clear_active("server.http");
            }
            last_http = Some(http);
        }
        if let Some(udp) = next_udp {
            if let Some(task) = running[2].take() {
                task.abort();
            }
            if udp.auto_start {
                running[2] = Some(tokio::task::spawn_local(udp_server(e.clone(), udp.clone())).abort_handle());
            } else {
                crate::error::clear_active("server.udp");
            }
            last_udp = Some(udp);
        }
        // Opt-in: listens only while a Hotkey Press (or Mouse Click) trigger is used.
        e.hotkeys_sync();
        // Opt-in: the process list is watched only while Process Started or Stopped is used.
        e.processes_sync();
        e.midi_sync();
        // Opt-in: a camera is followed only for looks that are on and the triggers that name it.
        crate::core::face::follow(&e);
        // Opt-in: chat is kept for Get Recent Chat only while an action has it.
        e.recent_chat_sync();
        tokio::select! {
            changed = rx.changed() => {
                if changed.is_err() {
                    return;
                }
            }
            _ = notify.notified() => {}
        }
    }
}

fn flag(o: &Obj, k: &str) -> bool {
    o.get(k).and_then(Value::as_bool).unwrap_or(false)
}

/// A remote instance reached by a WebSocket client: it leaves (Remote Instance Disconnected) when
/// this is dropped.
struct RemoteGuard(Rc<Engine>, Option<String>);

impl Drop for RemoteGuard {
    fn drop(&mut self) {
        if let Some(id) = self.1.take() {
            let name = self.0.remote_remove(&id);
            self.0.remote_disconnected(&id, &name);
        }
    }
}

fn text_of(v: &Value) -> String {
    v.as_str().unwrap_or("").to_string()
}

/// Fire a WebSocket client/custom server trigger (filtered by its clientId/serverId) and its event.
fn ws_event(e: &Rc<Engine>, client: bool, kind: &str, owner: &Obj, args: Obj) {
    let id = field(owner, "id").to_string();
    let (code, name) = match (client, kind) {
        (true, "Open") => (803, "Websocket Client Opened"),
        (true, "Close") => (804, "Websocket Client Closed"),
        (true, _) => (805, "Websocket Client Message"),
        (false, "Open") => (2001, "Custom Server Connection Opened"),
        (false, "Close") => (2002, "Custom Server Connection Closed"),
        (false, _) => (2003, "Custom Server Message"),
    };
    let (category, source, key, events) = if client {
        (
            "Core/Websocket/Client",
            "websocketclient",
            "clientId",
            "WebsocketClient",
        )
    } else {
        (
            "Core/Websocket/Custom Server",
            "websocketcustomserver",
            "serverId",
            "WebsocketCustomServer",
        )
    };
    e.fire(code, name, category, source, &args, |t| field(t, key) == id);
    e.emit(events, kind, || {
        let mut d = json!({"id": id, "name": field(owner, "name")});
        if let Some(o) = d.as_object_mut() {
            o.extend(args);
        }
        d
    });
}

/// A text or binary frame's text; None for the rest (and Some("") never).
fn frame_text(m: Message) -> Option<Result<String, ()>> {
    match m {
        Message::Text(t) => Some(Ok(t.to_string())),
        Message::Binary(b) => Some(Ok(String::from_utf8_lossy(&b).into_owned())),
        Message::Close(_) => Some(Err(())),
        _ => None,
    }
}

/// A WebSocket client: connects, fires Opened / Message / Closed; retries every retryInterval
/// seconds after a failed attempt, and after a disconnect when reconnectOnDisconnect is on (a failed
/// attempt fires Closed too, as in Streamer.bot).
async fn ws_client(e: Rc<Engine>, c: Obj) {
    let url = field(&c, "endpoint").to_string();
    let secs = c.get("retryInterval").and_then(Value::as_u64).unwrap_or(5).max(1);
    loop {
        match crate::http::ws_connect(url.as_str()).await {
            Ok((ws, _)) => {
                crate::say(format!("WebSocket client {}: connected to {url}", field(&c, "name")));
                ws_event(&e, true, "Open", &c, Obj::new());
                let (mut sink, mut stream) = ws.split();
                // What goes out (remote triggers and signals), once the server said who it is.
                let (out_tx, mut out_rx) = tokio::sync::mpsc::unbounded_channel::<String>();
                // Leaves the remote instances however the connection ends (closed, or the task aborted
                // when the settings change).
                let mut remote = RemoteGuard(e.clone(), None);
                loop {
                    let m = tokio::select! {
                        m = stream.next() => match m { Some(Ok(m)) => m, _ => break },
                        o = out_rx.recv() => {
                            if let Some(o) = o {
                                if sink.send(Message::Text(o.into())).await.is_err() {
                                    break;
                                }
                            }
                            continue;
                        }
                    };
                    match frame_text(m) {
                        Some(Ok(text)) => {
                            if let Ok(val) = serde_json::from_str::<Value>(&text) {
                                // A Streamer.bot or Streamerz server: a remote instance from now on.
                                let info = &val["info"];
                                if remote.1.is_none() && val["request"] == "Hello" && info["instanceId"].is_string() {
                                    let (id, name) = (text_of(&info["instanceId"]), text_of(&info["name"]));
                                    e.remote_add(&id, &name, out_tx.clone());
                                    e.remote_connected(&id, &name);
                                    remote.1 = Some(id);
                                }
                                if let Some(event) = val.get("event") {
                                    // Streamer.bot's name, and the one older Streamerz builds sent.
                                    let source = event.get("source").and_then(Value::as_str);
                                    if matches!(source, Some("StreamerBotRemote" | "StreamerbotRemote")) {
                                        let ev_type = event.get("type").and_then(Value::as_str).unwrap_or("");
                                        let data =
                                            val.get("data").and_then(Value::as_object).cloned().unwrap_or_default();
                                        let inst = data.get("instanceId").and_then(Value::as_str).unwrap_or("");
                                        let args = data
                                            .get("arguments")
                                            .and_then(Value::as_object)
                                            .cloned()
                                            .unwrap_or_default();
                                        match ev_type {
                                            "InstanceTrigger" => {
                                                let ev = data.get("eventName").and_then(Value::as_str).unwrap_or("");
                                                e.fire_remote_trigger(inst, ev, args);
                                            }
                                            "InstanceSignal" => {
                                                let sig = data.get("signalName").and_then(Value::as_str).unwrap_or("");
                                                e.deliver_remote_signal(inst, sig, args);
                                            }
                                            _ => {}
                                        }
                                    }
                                }
                            }
                            let mut args = Obj::new();
                            args.insert("message".into(), text.into());
                            ws_event(&e, true, "Message", &c, args);
                        }
                        Some(Err(())) => break,
                        None => {}
                    }
                }
                drop(remote);
                ws_event(&e, true, "Close", &c, Obj::new());
                if !flag(&c, "reconnectOnDisconnect") {
                    return;
                }
            }
            Err(err) => {
                crate::warn(format!("WebSocket client {}: {url}: {err}", field(&c, "name")));
                ws_event(&e, true, "Close", &c, Obj::new());
            }
        }
        tokio::time::sleep(std::time::Duration::from_secs(secs)).await;
    }
}

const WEBSOCKET_IO_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_WEBSOCKET_CLIENTS: usize = 128;
/// Every overlay in OBS holds one HTTP connection open for its live feed, beside the short requests.
const MAX_HTTP_CLIENTS: usize = 256;
const MAX_WEBSOCKET_PAYLOAD_BYTES: usize = 16 << 20;

/// A custom WebSocket server: each connection gets a sessionId; fires Opened / Message (data) /
/// Closed, with sessionId and ip.
async fn custom_server(e: Rc<Engine>, s: Obj) {
    let addr = field(&s, "address").to_string();
    let port = s.get("port").and_then(Value::as_u64).unwrap_or(0) as u16;
    let name = field(&s, "name").to_string();
    let err_key = format!("server.custom:{name}");
    let l = crate::listen::until_bound(
        async || TcpListener::bind((addr.as_str(), port)).await,
        |err| {
            let error = crate::error::StreamerzError::custom_server_start(&name, &addr, port, &err.to_string());
            crate::error::record_active(err_key.clone(), error);
        },
    )
    .await;
    crate::error::clear_active(&err_key);
    crate::say(format!(
        "custom server {name} on ws://{addr}:{port}{}",
        field(&s, "endpoint")
    ));
    let mut open = tokio::task::JoinSet::new();
    loop {
        tokio::select! {
            (tcp, peer) = crate::listen::accept(&l), if open.len() < MAX_WEBSOCKET_CLIENTS => {
                let (e, s) = (e.clone(), s.clone());
                open.spawn_local(async move {
                    let allowed = e.config().websockets.allowed_origins.clone();
                    let Ok((ws, _)) = accept(tcp, field(&s, "endpoint").to_string(), allowed, false, false).await else {
                        return;
                    };
                    let mut args = Obj::new();
                    args.insert("sessionId".into(), crate::engine::uuid().into());
                    args.insert("ip".into(), peer.ip().to_string().into());
                    ws_event(&e, false, "Open", &s, args.clone());
                    let (_sink, mut stream) = ws.split();
                    while let Some(Ok(m)) = stream.next().await {
                        match frame_text(m) {
                            Some(Ok(data)) => {
                                let mut a = args.clone();
                                a.insert("data".into(), data.into());
                                ws_event(&e, false, "Message", &s, a);
                            }
                            Some(Err(())) => break,
                            None => {}
                        }
                    }
                    ws_event(&e, false, "Close", &s, args);
                });
            }
            Some(_) = open.join_next(), if !open.is_empty() => {}
        }
    }
}

/// Whether a request may reach the servers. Browsers let any website open `ws://127.0.0.1` or post
/// to `http://127.0.0.1`, so a request from a browser (it sends `Origin`, or `Sec-Fetch-Site` for
/// a plain GET) must come from a local page (`null`/`file:` pages, OBS's local files, localhost)
/// or an allowed website. Apps send neither header and are always let in.
pub fn origin_ok(origin: Option<&str>, fetch_site: Option<&str>, allowed: &str) -> bool {
    let Some(o) = origin.map(|o| o.trim().trim_end_matches('/').to_ascii_lowercase()) else {
        // A GET from another site (an <img> or link) has no Origin, only Sec-Fetch-Site.
        return fetch_site.is_none_or(|f| !f.eq_ignore_ascii_case("cross-site"));
    };
    if o == "null" || o.starts_with("file:") {
        return true;
    }
    let host = o.split_once("://").map_or("", |x| x.1);
    let host = host
        .rsplit_once(':')
        .filter(|(h, p)| !p.contains(']') && !h.is_empty())
        .map_or(host, |x| x.0);
    matches!(host, "localhost" | "127.0.0.1" | "[::1]")
        || allowed
            .lines()
            .any(|a| a.trim().trim_end_matches('/').eq_ignore_ascii_case(&o))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WebSocketRoute {
    Api,
    BrowserApi,
    TikTok,
    Moderation,
}

/// Accept the API or an enabled local extension route. Each extension authenticates its own hello.
#[allow(clippy::result_large_err)]
pub(crate) async fn accept<S>(
    stream: S,
    endpoint: String,
    allowed: String,
    bridge: bool,
    moderation: bool,
) -> Result<(tokio_tungstenite::WebSocketStream<S>, WebSocketRoute), String>
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
{
    use std::sync::Mutex;
    use tokio_tungstenite::tungstenite::handshake::server::{ErrorResponse, Request, Response};
    use tokio_tungstenite::tungstenite::http::StatusCode;
    let route = Arc::new(Mutex::new(WebSocketRoute::Api));
    let seen = route.clone();
    let check = move |req: &Request, resp: Response| -> Result<Response, ErrorResponse> {
        let h = |k: &str| req.headers().get(k).and_then(|v| v.to_str().ok());
        let status = if req.uri().path() == crate::moderator_bridge::PATH {
            if moderation && crate::moderator_bridge::from_extension(h("origin")) {
                *seen.lock().unwrap() = WebSocketRoute::Moderation;
                return Ok(resp);
            }
            StatusCode::FORBIDDEN
        } else if bridge && req.uri().path() == crate::tiktok_bridge::PATH {
            if crate::tiktok_bridge::from_extension(h("origin")) {
                *seen.lock().unwrap() = WebSocketRoute::TikTok;
                return Ok(resp);
            }
            StatusCode::FORBIDDEN
        } else if !endpoint.is_empty() && req.uri().path() != endpoint {
            StatusCode::NOT_FOUND
        } else if !origin_ok(h("origin"), h("sec-fetch-site"), &allowed) {
            crate::warn(format!(
                "WebSocket: refused a browser page from {} (add it to Servers > WebSocket > allowed websites to let it in)",
                h("origin").unwrap_or("another website")
            ));
            StatusCode::FORBIDDEN
        } else {
            if h("origin").is_some() {
                *seen.lock().unwrap() = WebSocketRoute::BrowserApi;
            }
            return Ok(resp);
        };
        let mut r = ErrorResponse::new(None);
        *r.status_mut() = status;
        Err(r)
    };
    let config = tokio_tungstenite::tungstenite::protocol::WebSocketConfig::default()
        .read_buffer_size(4 << 10)
        .max_frame_size(Some(MAX_WEBSOCKET_PAYLOAD_BYTES))
        .max_message_size(Some(MAX_WEBSOCKET_PAYLOAD_BYTES));
    let ws = tokio::time::timeout(
        WEBSOCKET_IO_TIMEOUT,
        tokio_tungstenite::accept_hdr_async_with_config(stream, check, Some(config)),
    )
    .await
    .map_err(|_| "WebSocket handshake timed out".to_owned())?
    .map_err(|e| e.to_string())?;
    let route = *route.lock().unwrap();
    Ok((ws, route))
}

fn info(e: &Engine) -> Value {
    let c = e.config();
    json!({"instanceId": c.instance_id, "name": c.instance_name, "version": API_VERSION,
        "os": if cfg!(windows) { "windows" } else { "linux" }, "osVersion": "unknown", "mode": "ui",
        "darkMode": c.dark, "source": "websocketServer",
        "streamerz": crate::brand::VERSION})
}

fn b64(bytes: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

fn random_b64() -> String {
    let bytes: Vec<u8> = (0..4).flat_map(|_| crate::math::secure_u64().to_le_bytes()).collect();
    b64(&bytes)
}

/// Streamer.bot's (and obs-websocket's) auth: base64(sha256(base64(sha256(password + salt)) + challenge)).
pub fn auth_response(password: &str, salt: &str, challenge: &str) -> String {
    let secret = b64(&Sha256::digest(format!("{password}{salt}")));
    b64(&Sha256::digest(format!("{secret}{challenge}")))
}

/// The action a request names: {id} or {name}.
fn find_action(e: &Engine, a: &Value) -> Option<String> {
    let c = e.config();
    let all = &c.actions.actions;
    let id = a.get("id").and_then(Value::as_str).filter(|s| !s.is_empty());
    let name = a.get("name").and_then(Value::as_str).filter(|s| !s.is_empty());
    id.and_then(|id| all.iter().find(|x| x.id == id))
        .or_else(|| name.and_then(|n| all.iter().find(|x| x.name == n)))
        .map(|x| x.id.clone())
}

/// Prefix `id`, then the fields, then status ok. A field named `id` never replaces the request's: the
/// caller matches the answer by it.
/// An answer: the request's id first, then `fields` (moved, not copied: a page can be large).
fn ok(id: &Value, fields: Value) -> Value {
    let mut out = serde_json::Map::new();
    out.insert("id".into(), id.clone());
    if let Value::Object(fields) = fields {
        out.extend(fields.into_iter().filter(|(k, _)| k != "id"));
        out.insert("status".into(), "ok".into());
    }
    Value::Object(out)
}

fn error(id: &Value, msg: &str) -> Value {
    crate::error::StreamerzError::refused(msg).to_json_response(id)
}

/// A rejected draft or save is an answer to the form. Its language is not an error code.
fn refused(id: &Value, message: &str) -> Value {
    let err = crate::error::StreamerzError::refused(message);
    if err.action.is_some() || !err.recommendations.is_empty() || err.detail.is_some() {
        return err.to_json_response(id);
    }
    crate::error::StreamerzError::validation(message).to_json_response(id)
}

/// The catalog lists StreamerzCatalog gives out.
const CATALOG_KEYS: &[&str] = &[
    "obs.scenes",
    "obs.sources",
    "obs.outputs",
    "obs.face_looks",
    "obs.face_effects",
    "twitch.rewards",
    "kick.rewards",
    "sound.devices",
    "voices",
    "ai.agents",
    "ai.models",
    "tiktok.gifts",
    "midi.inputs",
    "midi.outputs",
    "youtube.broadcasts",
];

/// Streamer.bot permits ordinary requests when authentication is optional.
fn privileged(kind: &str) -> bool {
    kind.starts_with("Streamerz")
        || kind.starts_with("Inject")
        || kind.starts_with("Simulate")
        || matches!(
            kind,
            "SendMessage" | "FireTrigger" | "GetChatOut" | "GetLog" | "GetStatus"
        )
}

/// Answer a WebSocket request (not Authenticate, Subscribe or UnSubscribe, which need the
/// connection). None: an unknown request, answered with just its id.
pub(crate) fn answer(e: &Rc<Engine>, req: &Value, authed: bool) -> Option<Value> {
    answer_for(e, req, authed, false)
}

fn answer_for(e: &Rc<Engine>, req: &Value, authed: bool, private_pipe: bool) -> Option<Value> {
    let id = req.get("id").cloned().unwrap_or(Value::Null);
    let get = |k: &str| req.get(k).and_then(Value::as_str).unwrap_or("");
    let persisted = req.get("persisted").and_then(Value::as_bool).unwrap_or(true);
    let kind = get("request");
    if !authed && privileged(kind) && e.config().websockets.enable_auth {
        return Some(error(&id, "Authentication required to use this method"));
    }
    Some(match kind {
        "StreamerzFloatingChat" if req["op"] != "shot" && req["op"] != "fonts" => {
            match crate::core::floating::request(e, req) {
                Ok(v) => ok(&id, v),
                Err(err) => error(&id, &err),
            }
        }
        "StreamerzPrompts" => {
            let prompts = if private_pipe {
                crate::core::prompts::list()
            } else {
                crate::core::prompts::public_list()
            };
            ok(&id, json!({"prompts": prompts}))
        }
        "StreamerzAnswerPrompt" => match req["promptId"]
            .as_u64()
            .ok_or_else(|| "promptId: an integer".to_owned())
            .and_then(|prompt| crate::core::prompts::answer_from(prompt, req["value"].clone(), private_pipe))
        {
            Ok(()) => ok(&id, json!({"answered": true})),
            Err(message) => error(&id, &message),
        },
        "StreamerzConnection" => match crate::core::connections::apply(e, get("kind"), get("itemId"), get("action")) {
            Ok(value) => ok(&id, value),
            Err(message) => error(&id, &message),
        },
        "StreamerzEntitySchema" => match crate::automation::entities::describe(get("kind")) {
            Ok(value) => ok(&id, value),
            Err(message) => error(&id, &message),
        },
        "StreamerzEntityForm" | "StreamerzEditEntity" | "StreamerzEntityDraft"
            if get("kind").starts_with("floating:") =>
        {
            match crate::core::floating::page::entity(e, req) {
                Ok(v) => ok(&id, v),
                Err(err) => refused(&id, &err),
            }
        }
        "StreamerzEntityForm" | "StreamerzEditEntity" | "StreamerzEntityDraft"
            if get("kind").starts_with("ai_service:") =>
        {
            match crate::core::ai_service::page::entity(e, req) {
                Ok(v) => ok(&id, v),
                Err(err) => refused(&id, &err),
            }
        }
        "StreamerzAiServices" => match crate::core::ai_service::page::request(e, req) {
            Ok(v) => ok(&id, v),
            Err(err) => error(&id, &err),
        },
        "StreamerzEntityForm" if crate::core::overlays::handles(get("kind")) => {
            match crate::core::overlays::form_for(e, req) {
                Ok(value) => ok(&id, value),
                Err(message) => error(&id, &message),
            }
        }
        "StreamerzEditEntity" | "StreamerzEntityDraft" if crate::core::overlays::handles(get("kind")) => {
            match crate::core::overlays::edit_form(e, req, get("request") == "StreamerzEntityDraft") {
                Ok(value) => ok(&id, value),
                Err(message) => refused(&id, &message),
            }
        }
        "StreamerzEntityForm" if crate::core::templates::handles(get("kind")) => {
            match crate::core::templates::form_for(e, req) {
                Ok(value) => ok(&id, value),
                Err(message) => error(&id, &message),
            }
        }
        "StreamerzEditEntity" | "StreamerzEntityDraft" if crate::core::templates::handles(get("kind")) => {
            match crate::core::templates::edit_form(e, req, get("request") == "StreamerzEntityDraft") {
                Ok(value) => ok(&id, value),
                Err(message) => refused(&id, &message),
            }
        }
        "StreamerzToggleEntity" if get("kind") == "template_installed" => {
            match crate::core::templates::set_enabled(e, get("itemId"), None) {
                Ok(value) => ok(&id, value),
                Err(message) => error(&id, &message),
            }
        }
        "StreamerzEntityForm" if crate::core::actions::handles(get("kind")) => {
            match crate::core::actions::form_for(e, req) {
                Ok(value) => ok(&id, value),
                Err(message) => error(&id, &message),
            }
        }
        "StreamerzEditEntity" | "StreamerzEntityDraft" if crate::core::actions::handles(get("kind")) => {
            match crate::core::actions::edit_form(e, req, get("request") == "StreamerzEntityDraft") {
                Ok(value) => ok(&id, value),
                Err(message) => refused(&id, &message),
            }
        }
        "StreamerzEntityForm" => {
            let form = crate::core::pages::external_form(e, get("kind"), get("itemId"))
                .unwrap_or_else(|| crate::automation::entities::form(&e.config(), get("kind"), get("itemId")));
            match form {
                Ok(mut value) => {
                    if !private_pipe {
                        crate::automation::entities::redact_form(get("kind"), &mut value);
                    }
                    ok(&id, value)
                }
                Err(message) => error(&id, &message),
            }
        }
        "StreamerzToggleEntity" => {
            let toggle = || -> Result<Value, String> {
                let kind = get("kind");
                let form = crate::automation::entities::form(&e.config(), kind, get("itemId"))?;
                let field = crate::automation::entities::fields(kind)
                    .ok_or("unknown entity kind")?
                    .iter()
                    .position(|(key, _, _)| ["enabled", "autoConnect", "autoStart"].contains(key))
                    .ok_or("entity has no on/off field")?;
                let edit = json!({"request": "StreamerzEditEntity", "id": id, "kind": kind, "itemId": get("itemId"), "changes": [{"field": field, "value": !form["fields"][field]["value"].as_bool().unwrap_or(false)}]});
                answer(e, &edit, authed).ok_or_else(|| "entity edit is unavailable".into())
            };
            match toggle() {
                Ok(value) => value,
                Err(message) => error(&id, &message),
            }
        }
        "StreamerzEditEntity" | "StreamerzEntityDraft" => {
            let apply = || -> Result<Value, String> {
                use crate::automation::{edits, entities};
                let kind = get("kind");
                let external = crate::core::pages::external_fields(e, kind);
                let keys =
                    || entities::secret_keys(kind, external.or_else(|| entities::fields(kind)).unwrap_or_default());
                let mut item = if external.is_none() && (private_pipe || keys().next().is_none()) {
                    entities::draft(&e.config(), kind, get("itemId"), req)?
                } else {
                    let form = crate::core::pages::external_form(e, kind, get("itemId"))
                        .unwrap_or_else(|| entities::form(&e.config(), kind, get("itemId")))?;
                    let original = if !private_pipe && keys().next().is_some() {
                        form["item"].as_object().cloned()
                    } else {
                        None
                    };
                    let mut item = match external {
                        Some(fields) => entities::draft_with(form, fields, req)?,
                        None => entities::draft_of(form, kind, req)?,
                    };
                    if let Some(original) = original {
                        edits::keep_secrets(&mut item, &original, keys());
                    }
                    item
                };
                if get("request") == "StreamerzEntityDraft" {
                    if !private_pipe {
                        entities::redact_secrets(&mut item, keys());
                    }
                    let text = serde_json::to_string_pretty(&item).map_err(|error| error.to_string())?;
                    return Ok(json!({"item": item, "json": text}));
                }
                if crate::core::settings::fields(kind).is_some() {
                    return crate::core::settings::save(e, kind, item);
                }
                if let Some(saved) = crate::core::pages::save_external(e, kind, get("itemId"), item.clone()) {
                    return saved;
                }
                authoring_for(
                    e,
                    &json!({"request": "StreamerzSave", "what": kind, "item": item}),
                    private_pipe,
                )
            };
            match apply() {
                Ok(value) => ok(&id, value),
                Err(message) => refused(&id, &message),
            }
        }
        "StreamerzCoreStatus" => ok(&id, unless_held(crate::core::status::summary(e), req)),
        "StreamerzSetupOverview" | "StreamerzDoctor" => match crate::core::doctor::request(e, req) {
            Ok(value) => ok(&id, value),
            Err(message) => error(&id, &message),
        },
        "StreamerzCreateCommand" => match crate::core::quick::create_command(e, req) {
            Ok(value) => ok(&id, value),
            Err(message) => error(&id, &message),
        },
        "StreamerzCreateAutomation" => match crate::core::quick::automation(e, req) {
            Ok(value) => ok(&id, value),
            Err(message) => error(&id, &message),
        },
        "StreamerzPatchEntity" => match patch_entity(e, req, private_pipe) {
            Ok(value) => ok(&id, value),
            Err(message) => error(&id, &message),
        },
        "StreamerzObsQuickstart" => match obs_quickstart(e, req, private_pipe) {
            Ok(value) => ok(&id, value),
            Err(message) => error(&id, &message),
        },
        "StreamerzAutomationWarnings" => {
            let kind = crate::automation::requirements::Kind::parse(get("kind"));
            // A code that isn't a type's (negative, or past 32 bits) is refused, never cut to another type's.
            let code = match req.get("code").filter(|c| !c.is_null()) {
                None => Ok(None),
                Some(c) => c
                    .as_u64()
                    .and_then(|c| u32::try_from(c).ok())
                    .map(Some)
                    .ok_or_else(|| "code must be an unsigned 32-bit integer".to_owned()),
            };
            let result = match (get("kind"), kind, code) {
                ("", _, _) if !req["code"].is_null() || !get("connectionId").is_empty() => {
                    Err("kind is required with code or connectionId (trigger or subaction)".into())
                }
                (_, _, Err(message)) => Err(message),
                ("", _, _) => crate::core::requirements::report(e, get("actionId"), None),
                (_, None, _) => Err("kind is trigger or subaction".to_owned()),
                (_, Some(kind), Ok(Some(code))) => {
                    crate::core::requirements::type_report(e, kind, code, get("connectionId"))
                }
                (_, Some(kind), Ok(None)) => crate::core::requirements::report(e, get("actionId"), Some(kind)),
            };
            match result {
                Ok(value) => ok(&id, value),
                Err(message) => error(&id, &message),
            }
        }
        "StreamerzCoreSave" => match crate::core::status::save(e) {
            Ok(value) => ok(&id, value),
            Err(message) => error(&id, &message),
        },
        "StreamerzDismissError" => {
            let key = get("key");
            if key.is_empty() {
                error(&id, "error key is required")
            } else {
                ok(&id, json!({"dismissed": crate::error::clear_active(key)}))
            }
        }
        "StreamerzRetryServer" => {
            let server = get("server");
            match trigger_server_retry(server) {
                Ok(()) => ok(&id, json!({"restarted": server})),
                Err(err) => err.to_json_response(&id),
            }
        }
        "StreamerzCoreQuit" => {
            crate::host::quit();
            ok(&id, json!({"accepted": true}))
        }
        // Another copy of Streamerz was started: this one shows its window instead. Harmless, so it
        // needs no password (the second copy can't always give it).
        "StreamerzShowWindow" => {
            crate::host::show();
            ok(&id, json!({"accepted": true}))
        }
        "StreamerzSelectPage" => {
            // Only the next window to open reads the page: kept quietly, so the page isn't read again.
            if let Some(page) = req.get("page").and_then(Value::as_str).filter(|page| !page.is_empty()) {
                e.change_window(|window| {
                    window.tab != page && {
                        window.tab = page.to_owned();
                        true
                    }
                });
            }
            ok(&id, json!({"saved": true}))
        }
        "StreamerzWindowState" => {
            let x = req.get("x").and_then(Value::as_i64).map(|v| v as i32);
            let y = req.get("y").and_then(Value::as_i64).map(|v| v as i32);
            let w = req.get("w").and_then(Value::as_i64).map(|v| v as i32);
            let h = req.get("h").and_then(Value::as_i64).map(|v| v as i32);
            let maximized = req.get("maximized").and_then(Value::as_bool);
            // A move or resize that leaves the window where it was saves nothing.
            e.change_window(|window| {
                let before = (window.x, window.y, window.w, window.h, window.maximized);
                if let Some(x) = x {
                    window.x = Some(x);
                }
                if let Some(y) = y {
                    window.y = Some(y);
                }
                if let Some(w) = w.filter(|&w| w >= 400) {
                    window.w = w;
                }
                if let Some(h) = h.filter(|&h| h >= 300) {
                    window.h = h;
                }
                if let Some(maximized) = maximized {
                    window.maximized = maximized;
                }
                before != (window.x, window.y, window.w, window.h, window.maximized)
            });
            ok(&id, json!({"saved": true}))
        }
        "StreamerzCoreAction" => {
            let result = if crate::core::setup::supports(get("domain")) {
                crate::core::setup::act(e, get("action"), get("itemId"), &req["value"])
            } else if matches!(get("domain"), "integrations" | "donations") {
                crate::core::integrations::act_req(e, req)
            } else if crate::core::sections::supports(get("domain")) {
                crate::core::sections::act(e, get("domain"), get("action"))
            } else if crate::core::actions::supports(get("domain")) {
                crate::core::actions::act(e, req)
            } else if crate::core::templates::supports(get("domain")) {
                crate::core::templates::act(e, req)
            } else if crate::core::overlay_generator::supports(get("domain")) {
                crate::core::overlay_generator::act(e, req)
            } else if crate::core::overlays::supports(get("domain")) && crate::core::overlays::is_press(get("action")) {
                crate::core::overlays::press(e, req)
            } else if crate::core::overlays::supports(get("domain")) {
                crate::core::overlays::act_req(e, req)
            } else if crate::core::rewards::supports(get("domain")) {
                crate::core::rewards::act(e, get("action"), get("itemId"))
            } else if crate::core::sounds::supports(get("domain")) {
                crate::core::sounds::act_req(e, req)
            } else if crate::core::polls::supports(get("domain")) {
                crate::core::polls::act(e, get("action"))
            } else if crate::core::moderation::supports(get("domain")) {
                crate::core::moderation::act(e, get("action"), get("itemId"))
            } else if crate::core::stream::supports(get("domain")) {
                crate::core::stream::act_req(e, req)
            } else if crate::core::accounts::supports(get("domain")) || get("domain") == "connections" {
                crate::core::accounts::act(e, get("domain"), get("action"), get("itemId"))
            } else if get("domain") == "ai_assistant" {
                crate::core::ai_assistant::act(e, get("action"), &req["value"], private_pipe)
            } else if get("domain") == "command_palette" {
                crate::core::command_palette::act(e, get("action"), &req["value"])
            } else {
                crate::core::pages::act(e, get("domain"), get("action"), get("itemId"))
            };
            match result {
                Ok(value) => ok(&id, value),
                Err(message) => error(&id, &message),
            }
        }
        // Only the window can tell the assistant to stop asking.
        "StreamerzCoreSetting" if !private_pipe && get("key") == "ai_approval" && req["value"] == 2 => {
            error(&id, crate::i18n::tr("ai.gate.window"))
        }
        "StreamerzCoreSetting" => match crate::core::sections::set(e, get("domain"), get("key"), &req["value"]) {
            Ok(value) => ok(&id, value),
            Err(message) => error(&id, &message),
        },
        "StreamerzPreview" => match crate::core::overlays::preview(e, req) {
            Ok(value) => ok(&id, value),
            Err(message) => error(&id, &message),
        },
        "StreamerzTable" => match crate::core::table::request(e, req) {
            Ok(value) => ok(&id, value),
            Err(message) => error(&id, &message),
        },
        "StreamerzCoreView" => match crate::core::view::read_request(e, req) {
            Ok(value) => ok(&id, unless_held(value, req)),
            Err(message) => error(&id, &message),
        },
        "StreamerzPageOpened" => {
            crate::core::view::open_page(e, get("domain"));
            ok(&id, json!({}))
        }
        "StreamerzCoreRead" => match crate::core::read::read(e, get("domain")) {
            Ok(value) => ok(&id, unless_held(value, req)),
            Err(message) => error(&id, &message),
        },
        "StreamerzFirstWords" if e.dev() => ok(&id, json!({"first":e.first_words(get("platform"), get("user"))})),
        "StreamerzMemory" => {
            if let Some(enabled) = req.get("enabled").and_then(Value::as_bool) {
                e.change(|c| c.memory_saver = enabled);
            }
            ok(
                &id,
                json!({"active":e.memory_saver,"enabled":e.config().memory_saver,
                "restartRequired":e.memory_saver != e.config().memory_saver,
                "firstWords":"disk in saver mode, memory otherwise"}),
            )
        }
        "GetInfo" => ok(&id, json!({"info": info(e)})),
        "GetEvents" => ok(
            &id,
            json!({"events": serde_json::from_str::<Value>(EVENTS).unwrap_or_default()}),
        ),
        "GetActions" => {
            let c = e.config();
            let actions: Vec<Value> = c
                .actions
                .actions
                .iter()
                .map(|a| {
                    json!({"id": a.id, "name": a.name, "group": a.group, "enabled": a.enabled,
                        "subaction_count": a.sub_actions.len(), "trigger_count": a.triggers.len()})
                })
                .collect();
            ok(&id, json!({"count": actions.len(), "actions": actions}))
        }
        "DoAction" => {
            let a = req.get("action").cloned().unwrap_or_default();
            let args = req.get("args").and_then(Value::as_object).cloned().unwrap_or_default();
            let what = a.get("name").or(a.get("id")).and_then(Value::as_str).unwrap_or("");
            // An assistant (MCP marks its requests) never runs an action that takes a picture of OBS.
            let assistant = req.get("assistant").and_then(Value::as_bool) == Some(true);
            match find_action(e, &a) {
                Some(action)
                    if assistant
                        && crate::core::obs_layout::action_shows_a_picture(&e.config().actions.actions, &action) =>
                {
                    error(
                        &id,
                        "this action takes a picture of what OBS shows, which is never given to an assistant",
                    )
                }
                Some(action) => match e.queue(&action, args) {
                    Some(args) => ok(&id, json!({"args": args})),
                    None => error(&id, &format!("The action '{what}' is disabled")),
                },
                None => error(&id, &format!("The action '{what}' was not found")),
            }
        }
        "GetBroadcaster" => {
            let config = e.config();
            let mut platforms = Obj::new();
            if let Some(b) = e.twitch_broadcaster() {
                platforms.insert(
                    "twitch".into(),
                    json!({
                        "id": b.user_id,
                        "userName": b.login,
                        "user": b.display_name
                    }),
                );
            }
            if let Some(b) = &config.youtube.broadcaster {
                platforms.insert(
                    "youtube".into(),
                    json!({"id": b.channel_id, "userName": b.handle, "user": b.name}),
                );
            }
            if let Some(b) = &config.kick.broadcaster {
                platforms.insert(
                    "kick".into(),
                    json!({"id": b.user_id.to_string(), "userName": b.username, "user": b.username}),
                );
            }
            let (connected, disconnected): (Vec<_>, Vec<_>) = ["twitch", "youtube", "kick"]
                .into_iter()
                .partition(|platform| e.chat_connected(platform));
            ok(
                &id,
                json!({"platforms": platforms, "connected": connected, "disconnected": disconnected}),
            )
        }
        "GetCredits" => ok(&id, e.credits()),
        "TestCredits" => ok(&id, e.test_credits()),
        "ClearCredits" => {
            e.reset_credits();
            ok(&id, json!({}))
        }
        "GetActiveViewers" => ok(&id, json!({"count": 0, "viewers": []})),
        // Code triggers are registered by C#, which Streamerz doesn't run.
        "GetCodeTriggers" => ok(&id, json!({"count": 0, "triggers": []})),
        "ExecuteCodeTrigger" => {
            let name = get("triggerName").to_string();
            let args = req.get("args").and_then(Value::as_object).cloned().unwrap_or_default();
            e.fire(18002, "Custom Code Event", "Custom", "code", &args, |t| {
                t.get("triggerName").or(t.get("eventName")).and_then(Value::as_str) == Some(name.as_str())
            });
            ok(&id, json!({}))
        }
        "GetCommands" => {
            let c = e.config();
            let cmds: Vec<Value> = c
                .commands
                .iter()
                .map(|x| {
                    let f = |k: &str, d: Value| x.get(k).cloned().unwrap_or(d);
                    json!({"id": f("id", "".into()), "enabled": f("enabled", true.into()), "name": f("name", "".into()),
                        "group": f("group", "".into()), "commands": crate::commands::aliases(x),
                        "caseSensitive": f("caseSensitive", false.into()), "ignoreInternal": f("ignoreInternal", true.into()),
                        "ignoreBotAccount": f("ignoreBotAccount", true.into()), "sources": f("sources", 1.into())})
                })
                .collect();
            ok(&id, json!({"commands": cmds, "count": cmds.len()}))
        }
        "TwitchGetEmotes" => {
            if e.twitch_connected() {
                ok(&id, json!({"emotes": []}))
            } else {
                error(&id, "Twitch is not connected")
            }
        }
        "YouTubeGetEmotes" => error(&id, "YouTube is not connected"),
        "GetGlobals" => {
            let v = e.globals_list(persisted);
            ok(&id, json!({"variables": v, "count": v.len()}))
        }
        "GetGlobal" => {
            let name = get("variable");
            match e.globals_list(persisted).get(name) {
                Some(v) => ok(&id, json!({"variable": v})),
                None => error(&id, &format!("Variable '{name}' not found")),
            }
        }
        "TwitchGetUserGlobals" => {
            let v = e.user_globals_list(
                "twitch",
                Some(get("variable")).filter(|v| !v.is_empty()),
                None,
                persisted,
            );
            ok(&id, json!({"variables": v, "count": v.len()}))
        }
        "TwitchGetUserGlobal" => {
            let name = Some(get("variable")).filter(|v| !v.is_empty());
            let v = e.user_globals_list("twitch", name, Some(get("userId")), persisted);
            ok(&id, json!({"variables": v, "count": v.len()}))
        }
        "SendMessage" => {
            let msg = req
                .get("message")
                .or_else(|| req.get("text"))
                .and_then(Value::as_str)
                .unwrap_or("");
            let bot = req.get("bot").and_then(Value::as_bool).unwrap_or(false);
            let platform = match get("platform").to_ascii_lowercase().as_str() {
                "" => "twitch".to_string(),
                p => p.to_string(),
            };
            if !crate::engine::chatlog::PLATFORMS.contains(&platform.as_str()) && platform != "all" {
                error(&id, &format!("unknown platform '{platform}'"))
            } else if platform != "all" && !e.chat_connected(&platform) && !e.chat_writable(&platform) && !e.dev() {
                error(&id, &format!("{platform} is not connected"))
            } else {
                e.send_chat(&platform, msg, bot);
                ok(&id, json!({}))
            }
        }
        "GetUserPronouns" => {
            let login = get("userLogin");
            let pronoun_val = match crate::remote::get_cached_pronoun(login) {
                Some(info) => crate::remote::pronoun_to_json(&info, true),
                None => crate::remote::default_pronoun_json(),
            };
            ok(&id, json!({"userLogin": login, "pronoun": pronoun_val}))
        }
        "ExecuteRemoteTrigger" | "SendRemoteTrigger" | "RemoteTrigger" => {
            let instance_id = get("instanceId");
            let event_name = get("eventName");
            let args = req.get("args").and_then(Value::as_object).cloned().unwrap_or_default();
            e.fire_remote_trigger(instance_id, event_name, args);
            ok(&id, json!({}))
        }
        "SendRemoteSignal" | "RemoteSignal" => {
            let instance_id = get("instanceId");
            let signal_name = get("signalName");
            let args = req.get("args").and_then(Value::as_object).cloned().unwrap_or_default();
            e.deliver_remote_signal(instance_id, signal_name, args);
            ok(&id, json!({}))
        }
        // Streamerz's own: read and write what's set up (actions, commands...), for the MCP server.
        "StreamerzPlugins" => {
            let on = e.plugins_on();
            let list: Vec<Value> = crate::engine::plugins::installed()
                .into_iter()
                .map(|(id, _)| {
                    let m = on.iter().find(|p| p.0 == id).map(|p| &p.1);
                    json!({"id": id, "on": m.is_some(), "manifest": m})
                })
                .collect();
            ok(&id, json!({"plugins": list, "folder": crate::engine::plugins::dir()}))
        }
        "StreamerzPluginEnable" => {
            let on = req.get("on").and_then(Value::as_bool).unwrap_or(true);
            match e.plugin_turn(get("plugin"), on) {
                Ok(()) => ok(&id, json!({"on": on})),
                Err(message) => error(&id, &message),
            }
        }
        "StreamerzGet" | "StreamerzSave" | "StreamerzDelete" => match authoring_for(e, req, private_pipe) {
            Ok(v) => ok(&id, v),
            Err(m) => error(&id, &m),
        },
        "StreamerzManageActionGroup"
        | "StreamerzActionGroups"
        | "StreamerzGroupVariables"
        | "StreamerzSetGroupVariables"
        | "StreamerzGroupMeta"
        | "StreamerzSetGroupMeta"
        | "StreamerzGroupExport"
        | "StreamerzSaveGroupFiles" => match group_request(e, req) {
            Ok(v) => ok(&id, v),
            Err(m) => error(&id, &m),
        },
        "StreamerzTemplateAdd" => match crate::templates::TEMPLATES
            .iter()
            .find(|t| t.name.eq_ignore_ascii_case(get("name")) || t.title().eq_ignore_ascii_case(get("name")))
        {
            None => error(&id, "template not found"),
            Some(t) => match crate::core::actions::add_template_with(
                e,
                t,
                None,
                crate::package::Options::from_request(req.as_object()),
                req["preview"] == true,
            ) {
                Ok(value) => ok(&id, value),
                Err(message) => error(&id, &message),
            },
        },
        "StreamerzGroupIcon" => {
            let group = get("group");
            if group.is_empty() {
                error(&id, "group is required")
            } else if let Some(icon) = req.get("icon") {
                if !icon.is_null() && crate::group_icons::decode(icon).is_none() {
                    error(&id, "invalid icon")
                } else {
                    e.change(|c| {
                        if icon.is_null() {
                            c.action_group_icons.remove(group);
                        } else {
                            c.action_group_icons.insert(group.into(), icon.clone());
                        }
                    });
                    ok(&id, json!({}))
                }
            } else {
                ok(&id, json!({"icon": e.config().action_group_icons.get(group)}))
            }
        }
        "StreamerzActionExport" => {
            let ids: Vec<String> = req["ids"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect();
            let meta = &req["meta"];
            let get_meta = |k| meta.get(k).and_then(Value::as_str).unwrap_or("");
            if let Some(problem) = crate::edit::export_problem(&e.config(), &ids, &[]) {
                return Some(error(&id, &problem));
            }
            let export = crate::edit::export(
                &e.config(),
                &ids,
                [
                    get_meta("name"),
                    get_meta("author"),
                    get_meta("version"),
                    get_meta("description"),
                ],
            );
            ok(
                &id,
                json!({"export": export, "text": crate::model::write_export(&export)}),
            )
        }
        "StreamerzActionImport" => {
            if let Some(x) = req["export"].as_object() {
                let programs = crate::edit::programs(x);
                if !programs.is_empty() && req["allowPrograms"] != true {
                    error(
                        &id,
                        &format!(
                            "Confirm these programs before setting allowPrograms:\n{}",
                            programs.join("\n")
                        ),
                    )
                } else if let Some(Err(problem)) = x["streamerz"]["groups"]
                    .as_object()
                    .map(|groups| crate::groups::import_claims(&e.config(), groups))
                {
                    error(&id, &problem)
                } else {
                    let mut result = Ok(Vec::new());
                    e.change(|c| result = crate::edit::import(c, x));
                    match result {
                        Ok(unsupported) => ok(&id, json!({"unsupported": unsupported})),
                        Err(msg) => error(&id, &msg),
                    }
                }
            } else {
                error(&id, "export must be an object")
            }
        }
        "StreamerzOverlays" => {
            let (base, files) = {
                let c = e.config();
                let base = crate::overlays::base(&c);
                let files: Vec<Value> = crate::overlays::list(&c)
                    .into_iter()
                    .map(|(g, f)| json!({"group": g, "file": f, "url": crate::overlays::url_at(&base, &g, &f)}))
                    .collect();
                (base, files)
            };
            let topics = e.overlay_topics();
            ok(&id, json!({"overlays": files, "topics": topics, "base": base}))
        }
        "StreamerzSound" => match crate::sound::request(req) {
            Ok(v) => ok(&id, v),
            Err(m) => error(&id, &m),
        },
        "StreamerzSpeech" => match e.speech_request(req) {
            Ok(v) => ok(&id, v),
            Err(m) => error(&id, &m),
        },
        "StreamerzOverlayPublish" => {
            let topic = get("topic").trim();
            if topic.is_empty() {
                error(&id, "topic is required")
            } else if topic.len() > 100 {
                error(&id, "topic is longer than 100 characters")
            } else if e.overlay_publish(topic, req.get("value").cloned().unwrap_or(Value::Null)) {
                ok(&id, json!({}))
            } else {
                error(&id, "Too many overlay topics: reuse an existing topic name")
            }
        }
        // Sending to TikTok through the browser: status, install (writes the extension) or remove.
        "StreamerzTikTokBridge" => {
            let done = match get("action") {
                "" | "status" => Ok(()),
                "install" => crate::tiktok_bridge::install(e).map(drop),
                "retry" => crate::tiktok_bridge::retry(e),
                "login" => crate::core::accounts::act(e, "tiktok_sending", "retry", "").map(drop),

                "remove" => {
                    crate::tiktok_bridge::remove(e);
                    Ok(())
                }
                other => Err(format!("unknown action {other}")),
            };
            match done {
                Ok(()) => ok(&id, crate::tiktok_bridge::status(e)),
                Err(msg) => error(&id, &msg),
            }
        }
        // Where Kick's individual follows come from: see, set, sign in to kick.com or out.
        "StreamerzKickFollows" => match crate::kick::follows::request(e, get("op"), get("source")) {
            Ok(answer) => ok(&id, answer),
            Err(msg) => error(&id, &msg),
        },
        "StreamerzTikTokGifts" => ok(&id, crate::tiktok::gifts::status()),
        // The latest runs first: `actionId` keeps one action's, `limit` caps them, `args` adds the
        // arguments each started and ended with.
        "StreamerzActionHistory" => {
            let action = get("actionId");
            let limit = req["limit"].as_u64().map_or(usize::MAX, |n| n as usize);
            let with_args = req["args"] == true;
            ok(
                &id,
                json!({"runs":e.history().iter().rev().filter(|record| action.is_empty() || record.action_id == action)
                .take(limit).map(|record| {
                    let mut run = json!({"actionId":record.action_id,"name":record.name,"queuedAt":record.queued_at,
                        "durationMs":record.ms,"outcome":record.outcome,"executionStatus":record.outcome.status()});
                    if with_args {
                        run["args"] = Value::Object(record.args());
                        run["after"] = Value::Object(record.after());
                    }
                    run
                }).collect::<Vec<_>>()}),
            )
        }
        // The lists the connections already found (OBS scenes, rewards, voices...): one by `key`, or all.
        "StreamerzCatalog" => {
            let list = |key: &str| {
                crate::core::ai_assistant::once::list(&e.config(), key);
                json!(crate::catalog::get(key)
                    .into_iter()
                    .map(|(id, name)| json!({"id": id, "name": name}))
                    .collect::<Vec<_>>())
            };
            match get("key") {
                "" => ok(
                    &id,
                    json!({"lists": CATALOG_KEYS.iter().map(|key| (key.to_string(), list(key))).collect::<serde_json::Map<_, _>>()}),
                ),
                key if CATALOG_KEYS.contains(&key) => ok(&id, json!({"key": key, "items": list(key)})),
                key => error(&id, &format!("no list {key}; one of {}", CATALOG_KEYS.join(", "))),
            }
        }
        // What the assistant would be shown of a page: the redacted packet, its summary and size.
        "StreamerzAiContext" => {
            let domain = match get("domain") {
                "" => crate::core::navigation::domain(&e.config().window.tab),
                domain => domain.to_owned(),
            };
            match crate::core::ai_context::collect(e, &domain, &req["view"], 0) {
                Ok(packet) => ok(
                    &id,
                    json!({"domain": packet.domain, "summary": packet.summary,
                    "withheld": packet.withheld, "bytes": packet.json.len(), "packet": serde_json::from_str::<Value>(&packet.json).unwrap_or_default()}),
                ),
                Err(crate::core::ai_context::Refused(message)) => error(&id, &message),
            }
        }
        // The assistant's MCP server says a call finished (see StreamerzAssistantGate).
        "StreamerzAssistantDone" => {
            match crate::core::ai_assistant::done(e, get("token"), get("callId"), req["ok"] != false, get("summary")) {
                Ok(value) => ok(&id, value),
                Err(message) => error(&id, &message),
            }
        }
        "StreamerzRecipes" => match crate::core::ai_assistant::recipes_for_agents(e, get("recipe")) {
            Ok(value) => ok(&id, value),
            Err(message) => error(&id, &message),
        },
        "StreamerzCountdown" => {
            let clock_id = get("clockId");
            match crate::templates::clock::get(&e.config(), clock_id, crate::templates::clock::now_ms()) {
                Some(snapshot) => ok(&id, json!({"clockId": clock_id, "snapshot": snapshot})),
                None => error(&id, "Countdown not found"),
            }
        }
        "StreamerzTikTokState" => ok(
            &id,
            json!({
                "stream": crate::tiktok::stream_info(e.chat_connected("tiktok")),
                "topGifters": crate::tiktok::top_gifters(req["count"].as_u64().unwrap_or(10).clamp(1, 100) as usize),
                "pins": e.chat_pins().into_iter().filter(|p| p.platform == "tiktok")
                    .map(|p| json!({"msgId": p.msg_id, "user": p.user, "text": p.text, "by": p.by})).collect::<Vec<_>>()
            }),
        ),
        // Dev mode only: run the same handler as an incoming LIVE event.
        "InjectTikTokEvent" if e.dev() => {
            let event = get("event");
            if !matches!(
                event,
                "chat"
                    | "gift"
                    | "like"
                    | "follow"
                    | "share"
                    | "subscribe"
                    | "member"
                    | "roomUser"
                    | "messageDelete"
                    | "roomPin"
                    | "streamPaused"
                    | "streamResumed"
            ) {
                error(&id, "Unknown TikTok event")
            } else if !req["data"].is_object() {
                error(&id, "data must be an object")
            } else {
                crate::tiktok::handle_tiktok_event(e, &e.config().tiktok.channel, event, &req["data"]);
                ok(&id, json!({}))
            }
        }
        "InjectChat" if e.dev() => match e.inject_chat(
            get("platform"),
            get("user"),
            get("userId"),
            get("role"),
            get("text"),
            req,
        ) {
            Ok(ran) => ok(&id, json!({"ran": ran})),
            Err(m) => error(&id, &m),
        },
        "SimulateStream" if e.dev() => {
            let platform = get("platform");
            if !crate::engine::chatlog::PLATFORMS.contains(&platform) {
                error(&id, "Unknown platform")
            } else {
                e.chat_stream(platform, req.get("live").and_then(Value::as_bool).unwrap_or(false));
                ok(&id, json!({}))
            }
        }
        "SimulateChatConnection" if e.dev() => {
            let platform = get("platform");
            if !crate::engine::chatlog::PLATFORMS.contains(&platform) {
                error(&id, "Unknown platform")
            } else {
                e.simulate_chat_connection(platform, req.get("connected").and_then(Value::as_bool));
                if platform == "tiktok" {
                    if e.chat_connected(platform) {
                        crate::tiktok_bridge::recover(e, false);
                    } else {
                        e.tiktok_bridge.stop_recovery();
                    }
                    // As when TikTok took nothing from a new page either.
                    if req.get("refusing").and_then(Value::as_bool) == Some(true) {
                        e.tiktok_bridge.page_refused();
                    }
                }
                ok(&id, json!({}))
            }
        }
        // Our role on a platform, as if it said so (and, on TikTok, the mute and block it grants).
        "SimulateRole" if e.dev() => {
            let platform = get("platform");
            let role = match get("role") {
                "broadcaster" => crate::roles::Role::Broadcaster,
                "lead_moderator" => crate::roles::Role::LeadModerator,
                "moderator" => crate::roles::Role::Moderator,
                "vip" => crate::roles::Role::Vip,
                "viewer" => crate::roles::Role::Viewer,
                _ => crate::roles::Role::Anonymous,
            };
            let me = req.get("me").and_then(Value::as_str).unwrap_or("dev");
            if !crate::engine::chatlog::PLATFORMS.contains(&platform) {
                error(&id, "Unknown platform")
            } else {
                crate::roles::set(platform, role, me);
                if platform == "tiktok" {
                    let flag = |key: &str| req.get(key).and_then(Value::as_bool).unwrap_or(role.moderates());
                    crate::core::moderation_tiktok::simulate_rights(me, flag("mute"), flag("block"));
                }
                crate::host::changed();
                ok(&id, json!({}))
            }
        }
        "SimulateChatModes" if e.dev() => {
            let platform = get("platform");
            if !["twitch", "kick"].contains(&platform) {
                error(&id, "Unknown platform")
            } else {
                if let Some(role) = req.get("role").and_then(Value::as_str) {
                    let parsed = match role {
                        "broadcaster" => crate::roles::Role::Broadcaster,
                        "lead_moderator" => crate::roles::Role::LeadModerator,
                        "moderator" => crate::roles::Role::Moderator,
                        "vip" => crate::roles::Role::Vip,
                        "viewer" => crate::roles::Role::Viewer,
                        _ => crate::roles::Role::Anonymous,
                    };
                    if crate::roles::set(platform, parsed, "") {
                        crate::host::changed();
                    }
                }
                e.set_chat_modes(
                    platform,
                    Some(crate::engine::ChatModes {
                        emote_only: req.get("emote_only").and_then(Value::as_bool).unwrap_or(false),
                        slow_seconds: req.get("slow_seconds").and_then(Value::as_u64),
                        follower_minutes: req.get("follower_minutes").and_then(Value::as_u64),
                        subscriber_only: req.get("subscriber_only").and_then(Value::as_bool).unwrap_or(false),
                        unique_chat: req.get("unique_chat").and_then(Value::as_bool).unwrap_or(false),
                        delay_seconds: req.get("delay_seconds").and_then(Value::as_u64),
                        shield_mode: req.get("shield_mode").and_then(Value::as_bool).unwrap_or(false),
                    }),
                );
                ok(&id, json!({}))
            }
        }
        "SimulateChatViewers" if e.dev() => {
            let platform = get("platform");
            if !crate::engine::chatlog::PLATFORMS.contains(&platform) {
                error(&id, "Unknown platform")
            } else {
                e.set_chat_viewers(platform, req.get("count").and_then(Value::as_u64));
                ok(&id, json!({}))
            }
        }
        // Dev mode only: a Twitch ad break of "seconds" as overlays see it (the Ad Run trigger is FireTrigger's).
        "SimulateAdBreak" if e.dev() => {
            let seconds = req.get("seconds").and_then(Value::as_u64).unwrap_or(30);
            let automatic = req.get("automatic").and_then(Value::as_bool).unwrap_or(false);
            e.overlay_ad(seconds, automatic, &crate::engine::globals::iso_now());
            ok(&id, json!({}))
        }
        // Dev mode only: a message pinned in a chat ("seconds" 0: no end), or none ("unpin": true).
        "InjectPin" if e.dev() => {
            let platform = get("platform").to_string();
            if req.get("unpin").and_then(Value::as_bool) == Some(true) {
                e.chat_unpinned(&platform, "");
            } else {
                let secs = req.get("seconds").and_then(Value::as_u64).unwrap_or(0);
                e.chat_pinned(crate::engine::chatlog::Pin {
                    platform,
                    msg_id: crate::engine::uuid(),
                    user: get("user").into(),
                    text: get("text").into(),
                    by: get("by").into(),
                    until: (secs > 0).then(|| crate::fmt::now_ms() + secs * 1000),
                });
            }
            ok(&id, json!({}))
        }
        // Dev mode only: a poll or prediction at the top of a chat: "title", "choices" as [[name, votes]],
        // "seconds" left (0: none), "prediction" and "over" as booleans.
        "InjectPoll" if e.dev() => {
            let flag = |k: &str| req.get(k).and_then(Value::as_bool) == Some(true);
            let now = crate::fmt::now_ms();
            let secs = req.get("seconds").and_then(Value::as_u64).unwrap_or(0);
            e.chat_poll(crate::engine::chatlog::Poll {
                platform: get("platform").into(),
                id: get("id").into(),
                title: get("title").into(),
                prediction: flag("prediction"),
                choices: req
                    .get("choices")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .map(|c| (c[0].as_str().unwrap_or("").to_string(), c[1].as_u64().unwrap_or(0)))
                    .collect(),
                ends: (secs > 0).then(|| now + secs * 1000),
                over: flag("over").then_some(now),
            });
            ok(&id, json!({}))
        }
        "GetChatOut" if e.dev() => ok(&id, json!({"messages": e.dev_take().unwrap_or_default()})),
        // Dev mode only: fire any trigger (code or name, e.g. 101 or "TwitchFollow") with these
        // arguments, as its platform would; how many actions ran.
        "FireTrigger" if e.dev() => {
            let t = req.get("trigger").cloned().unwrap_or_default();
            let found = crate::types::TRIGGERS.iter().find(|(c, n)| {
                t.as_u64() == Some(u64::from(*c)) || t.as_str().is_some_and(|s| s.eq_ignore_ascii_case(n))
            });
            match found {
                Some(&(code, name)) => {
                    let args = req.get("args").and_then(Value::as_object).cloned().unwrap_or_default();
                    let ran = e.fire(code, name, "Test", "test", &args, |t| {
                        crate::engine::trigger_matches(code, t, &args)
                    });
                    ok(&id, json!({"trigger": code, "name": name, "ran": ran}))
                }
                None => error(&id, &format!("no trigger {t}")),
            }
        }
        // The log's last lines (up to `lines`, default 50). `level` (debug, info, warn, error) keeps
        // that level and above and `since` (unix seconds) the newer ones, as objects.
        "GetLog" => {
            let n = req.get("lines").and_then(Value::as_u64).unwrap_or(50).min(2000) as usize;
            let level = req["level"].as_str().unwrap_or_default();
            let since = req["since"].as_i64();
            if level.is_empty() && since.is_none() {
                ok(&id, json!({"lines": crate::log_tail_tagged(n)}))
            } else {
                let level = crate::Level::ALL
                    .into_iter()
                    .find(|lv| lv.tag().eq_ignore_ascii_case(level))
                    .unwrap_or(crate::Level::Debug);
                ok(&id, json!({"entries": crate::log_lines(n, level, since.unwrap_or(0))}))
            }
        }
        // What's connected, and how much is set up.
        "GetStatus" => {
            let c = e.config();
            ok(
                &id,
                json!({"info": info(e), "connected": {
                    "twitch": e.twitch_connected(), "youtube": e.youtube_connected(), "kick": e.kick_connected(),
                    "tiktok": e.tiktok_connected(), "obs": e.obs_connected(None), "streamlabsDesktop": e.slobs_connected(),
                    "streamElements": e.donations.borrow().streamelements.get(),
                    "streamlabs": e.donations.borrow().streamlabs.get()},
                    "actions": c.actions.actions.len(), "commands": c.commands.len(), "timers": c.timers.len()}),
            )
        }
        _ => return None,
    })
}

/// The config's lists that can be read and written, by name.
const KINDS: [&str; 5] = ["action", "command", "timer", "group", "queue"];

/// The requests about action groups: StreamerzManageActionGroup {operation: create|rename|delete, group,
/// name?}, StreamerzActionGroups, StreamerzGroupVariables {group} and StreamerzSetGroupVariables {group,
/// values}, StreamerzGroupMeta {group} and StreamerzSetGroupMeta {group, meta}, StreamerzGroupExport
/// {group, meta?} and StreamerzSaveGroupFiles {group, folder}.
fn group_request(e: &Rc<Engine>, req: &Value) -> Result<Value, String> {
    use crate::groups;
    let text = |k: &str| req.get(k).and_then(Value::as_str).unwrap_or("");
    let group = text("group");
    if group.is_empty() && req["request"] != "StreamerzActionGroups" {
        return Err("group is required".into());
    }
    let known = |e: &Rc<Engine>| {
        if groups::exists(&e.config(), group) {
            Ok(())
        } else {
            Err("group not found".to_string())
        }
    };
    match req["request"].as_str().unwrap_or("") {
        "StreamerzManageActionGroup" => {
            let mut result = Ok(());
            let mut kept = false;
            let (op, name) = (text("operation"), text("name"));
            e.change(|c| {
                result = match op {
                    "create" if group.trim().is_empty() => Err("group name is required"),
                    "create" if groups::create(c, group) => Ok(()),
                    "create" => Err("group already exists"),
                    "rename" if !groups::exists(c, group) => Err("group not found"),
                    "rename" if name.trim().is_empty() => Err("new group name is required"),
                    "rename" if name == group => Err("new group name is the same as the current name"),
                    "rename" if groups::rename(c, group, name) => Ok(()),
                    "rename" => Err("new group name is already in use"),
                    // A connected overlay is not the group's to delete: it stays, with no actions.
                    "delete" if groups::listed(c, group) => {
                        kept = groups::ungroup(c, group);
                        Ok(())
                    }
                    "delete" if groups::exists(c, group) => {
                        Err("that is an overlay with no group of actions: delete it with overlay_delete")
                    }
                    "delete" => Err("group not found"),
                    _ => Err("unknown operation"),
                };
            });
            let c = e.config();
            result
                .map(|_| {
                    if kept {
                        json!({"overlayKept": true})
                    } else if op == "create" && groups::connected(&c, group) {
                        json!({"connectedOverlay": true})
                    } else {
                        json!({})
                    }
                })
                .map_err(str::to_string)
        }
        "StreamerzActionGroups" => {
            let c = e.config();
            let names = groups::names(&c);
            let connected: Vec<&String> = names.iter().filter(|g| groups::has_overlay(&c, g)).collect();
            let overlays: Vec<String> = groups::all(&c)
                .into_iter()
                .filter(|g| groups::has_overlay(&c, g))
                .collect();
            Ok(json!({"groups": names, "connected": connected, "overlays": overlays}))
        }
        "StreamerzGroupVariables" => {
            known(e)?;
            Ok(json!({"values": groups::values(&e.config(), group)}))
        }
        "StreamerzSetGroupVariables" => {
            known(e)?;
            let values = req["values"].as_object().ok_or("values must be an object")?.clone();
            let mut result = Ok(());
            e.change(|c| result = groups::set_values(c, group, values));
            result.map(|_| json!({}))
        }
        "StreamerzGroupMeta" => {
            known(e)?;
            let c = e.config();
            let (commands, timers) = groups::members(&c, group);
            // The files' contents (base64) only when asked for: they can be large.
            let protected = groups::is_protected(&groups::meta(&c, group));
            if protected && req["files"].as_bool() == Some(true) {
                return Err(crate::i18n::tr("templates.locked_read").into());
            }
            let meta = if req["files"].as_bool() == Some(true) {
                groups::meta_with_files(&c, group)
            } else {
                groups::meta(&c, group)
            };
            if protected {
                // Its settings and what it says about itself; never what its actions are made of.
                return Ok(
                    json!({"meta": {"description": meta.description, "variables": meta.variables,
                    "template": meta.template}, "protected": true}),
                );
            }
            Ok(json!({"meta": meta, "commands": commands, "timers": timers}))
        }
        "StreamerzSetGroupMeta" => {
            known(e)?;
            let meta: groups::Meta =
                serde_json::from_value(req["meta"].clone()).map_err(|err| format!("invalid meta: {err}"))?;
            let was = groups::meta(&e.config(), group);
            if let Some(problem) = groups::claim_problem(&was, &meta) {
                return Err(problem);
            }
            if groups::is_protected(&was) {
                return Err(crate::i18n::tr("templates.locked_edit").into());
            }
            let mut result = Ok(());
            e.change(|c| {
                let ids = |list: &[crate::model::Obj]| -> Vec<String> {
                    list.iter()
                        .filter_map(|o| o.get("id").and_then(Value::as_str).map(str::to_owned))
                        .collect()
                };
                let (commands, timers) = (ids(&c.commands), ids(&c.timers));
                result = if let Some(id) = meta.commands.iter().find(|i| !commands.contains(i)) {
                    Err(format!("command not found: {id}"))
                } else if let Some(id) = meta.timers.iter().find(|i| !timers.contains(i)) {
                    Err(format!("timer not found: {id}"))
                } else {
                    groups::set_meta(c, group, meta)
                };
                if result.is_ok() {
                    // New settings start at their defaults; the ones already set stay.
                    let values = groups::values(c, group);
                    result = groups::set_values(c, group, values);
                }
            });
            result.map(|_| json!({}))
        }
        "StreamerzGroupExport" => {
            known(e)?;
            if let Some(problem) = crate::edit::export_problem(&e.config(), &[], &[group.to_owned()]) {
                return Err(problem);
            }
            let m = &req["meta"];
            let get = |k| m.get(k).and_then(Value::as_str).unwrap_or("");
            let export = crate::edit::export_group(
                &e.config(),
                group,
                [
                    if get("name").is_empty() { group } else { get("name") },
                    get("author"),
                    get("version"),
                    get("description"),
                ],
            );
            Ok(json!({"text": crate::model::write_export(&export), "export": export}))
        }
        "StreamerzSaveGroupFiles" => {
            known(e)?;
            let saved = groups::save_files(&e.config(), group, std::path::Path::new(text("folder")))?;
            Ok(json!({"files": saved}))
        }
        _ => Err("unknown group request".into()),
    }
}

/// StreamerzGet {what, itemId?|name?}: one item, or all of them; StreamerzSave {what, item}: adds it (a new
/// id when it has none) or replaces the one with its id; StreamerzDelete {what, itemId}.
/// Legacy clients can still use id for selection; MCP keeps it for request correlation.
fn authoring_for(e: &Rc<Engine>, req: &Value, private_pipe: bool) -> Result<Value, String> {
    use crate::automation::{edits, entities};
    let what = req.get("what").and_then(Value::as_str).unwrap_or("");
    let keys = || entities::secret_keys(what, entities::fields(what).unwrap_or_default());
    let redact = |item: &mut Value| {
        if let Some(object) = item.as_object_mut().filter(|_| !private_pipe) {
            entities::redact_secrets(object, keys());
        }
    };
    if crate::core::settings::fields(what).is_some() {
        return match req["request"].as_str().unwrap_or_default() {
            "StreamerzGet" => {
                let mut item = crate::core::settings::read(&e.config(), what);
                if let Some(item) = &mut item {
                    redact(item);
                }
                Ok(json!({"item": item}))
            }
            "StreamerzSave" => {
                let mut item = req["item"].as_object().cloned().ok_or("item: an object")?;
                if !private_pipe && keys().next().is_some() {
                    if let Some(Value::Object(old)) = crate::core::settings::read(&e.config(), what) {
                        edits::keep_secrets(&mut item, &old, keys());
                    }
                }
                crate::core::settings::save(e, what, item)
            }
            _ => Err("settings cannot be deleted".into()),
        };
    }
    if what == "global" {
        let item_id = req.get("itemId").and_then(Value::as_str).unwrap_or_default();
        return match req["request"].as_str().unwrap_or_default() {
            "StreamerzGet" => crate::core::pages::global_item(e, item_id).map(|item| json!({"item": item})),
            "StreamerzSave" => {
                crate::core::pages::save_global(e, item_id, req["item"].as_object().cloned().ok_or("item: an object")?)
            }
            _ => crate::core::pages::delete_global(e, item_id),
        };
    }
    if !KINDS.contains(&what) && crate::automation::entities::items(&e.config(), what).is_none() {
        return Err(format!("what: one of {}", KINDS.join(", ")));
    }
    let list = |c: &crate::Config| -> Vec<Value> {
        if let Some(items) = crate::automation::entities::items(c, what) {
            return items.iter().cloned().map(Value::Object).collect();
        }
        match what {
            "action" => c
                .actions
                .actions
                .iter()
                .filter_map(|a| {
                    if crate::groups::group_protected(c, &a.group) {
                        Some(crate::groups::public_action(a))
                    } else {
                        serde_json::to_value(a).ok()
                    }
                })
                .collect(),
            "command" => c.commands.iter().cloned().map(Value::Object).collect(),
            "timer" => c.timers.iter().cloned().map(Value::Object).collect(),
            "group" => c.groups.iter().cloned().map(Value::Object).collect(),
            _ => c.actions.queues.iter().cloned().map(Value::Object).collect(),
        }
    };
    let key = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let (want_id, want_name) = (
        req.get("itemId")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .unwrap_or_else(|| key(req, "id")),
        key(req, "name"),
    );
    match req.get("request").and_then(Value::as_str).unwrap_or("") {
        "StreamerzGet" => {
            let c = e.config();
            if want_id.is_empty() && want_name.is_empty() {
                let mut all = list(&c);
                for item in &mut all {
                    redact(item);
                }
                return Ok(json!({ "items": all }));
            }
            let found = if what == "action" {
                c.actions.actions.iter().find_map(|a| {
                    let hit =
                        (!want_id.is_empty() && a.id == want_id) || (!want_name.is_empty() && a.name == want_name);
                    if !hit {
                        return None;
                    }
                    if crate::groups::group_protected(&c, &a.group) {
                        Some(crate::groups::public_action(a))
                    } else {
                        serde_json::to_value(a).ok()
                    }
                })
            } else {
                let items = crate::automation::entities::items(&c, what).unwrap_or_else(|| match what {
                    "command" => &c.commands,
                    "timer" => &c.timers,
                    "group" => &c.groups,
                    _ => &c.actions.queues,
                });
                items
                    .iter()
                    .find(|m| {
                        (!want_id.is_empty() && field(m, "id") == want_id)
                            || (!want_name.is_empty() && field(m, "name") == want_name)
                    })
                    .cloned()
                    .map(Value::Object)
            };
            found
                .map(|mut v| {
                    redact(&mut v);
                    json!({ "item": v })
                })
                .ok_or_else(|| format!("no {what} {want_id}{want_name}"))
        }
        "StreamerzSave" => {
            let Some(Value::Object(mut item)) = req.get("item").cloned() else {
                return Err("item: an object".into());
            };
            if what == "timer" {
                return crate::core::timers::save(e, item);
            }
            if what == "action" {
                let c = e.config();
                let id = item.get("id").and_then(Value::as_str).unwrap_or_default();
                let group = item.get("group").and_then(Value::as_str).unwrap_or_default();
                let was = c.actions.actions.iter().find(|a| !id.is_empty() && a.id == id);
                if crate::groups::group_protected(&c, group)
                    || was.is_some_and(|a| crate::groups::group_protected(&c, &a.group))
                {
                    return Err(crate::i18n::tr("templates.locked_edit").into());
                }
            }
            if item.get("id").and_then(Value::as_str).is_none_or(str::is_empty) {
                item.insert("id".into(), crate::engine::uuid().into());
            }
            let new_id = item["id"].as_str().unwrap().to_owned();
            if what == "action" {
                let mut a = crate::automation::action_from_item(item)?;
                for step in a.triggers.iter_mut().chain(&mut a.sub_actions) {
                    crate::core::floating::bind(e, step);
                }
                e.change(|c| match c.actions.actions.iter_mut().find(|x| x.id == a.id) {
                    Some(x) => *x = a,
                    None => c.actions.actions.push(a),
                });
            } else {
                e.change(|c| {
                    let l = match what {
                        "group" => &mut c.groups,
                        "queue" => &mut c.actions.queues,
                        _ => crate::automation::entities::items_mut(c, what).expect("validated entity kind"),
                    };
                    let same = |x: &crate::model::Obj| x.get("id").and_then(Value::as_str) == Some(new_id.as_str());
                    match l.iter_mut().find(|x| same(x)) {
                        Some(x) => {
                            if !private_pipe {
                                edits::keep_secrets(&mut item, x, keys());
                            }
                            *x = item;
                        }
                        None => {
                            if !private_pipe {
                                edits::keep_secrets(&mut item, &Obj::new(), keys());
                            }
                            l.push(item);
                        }
                    }
                });
                if matches!(what, "file_watcher" | "file_tail") {
                    e.watchers();
                }
                crate::core::connections::config_changed(e, what, &new_id);
                if what == "queue" {
                    // Through the engine, so a queue no longer blocking starts what's waiting.
                    let blocking = e.config().actions.queues.iter().any(|queue| {
                        queue.get("id").and_then(Value::as_str) == Some(new_id.as_str())
                            && queue.get("blocking").and_then(Value::as_bool) == Some(true)
                    });
                    e.set_blocking(&new_id, blocking);
                }
            }
            Ok(json!({ "saved": new_id }))
        }
        _ => {
            if want_id.is_empty() {
                return Err("id: the one to delete".into());
            }
            if what == "action" {
                let c = e.config();
                if c.actions
                    .actions
                    .iter()
                    .any(|a| a.id == want_id && crate::groups::group_protected(&c, &a.group))
                {
                    return Err(crate::i18n::tr("templates.locked_edit").into());
                }
            }
            let mut gone = false;
            e.change(|c| {
                let (before, after) = if what == "action" {
                    let before = c.actions.actions.len();
                    c.actions.actions.retain(|x| x.id != want_id);
                    (before, c.actions.actions.len())
                } else {
                    let l = match what {
                        "group" => &mut c.groups,
                        "queue" => &mut c.actions.queues,
                        _ => crate::automation::entities::items_mut(c, what).expect("validated entity kind"),
                    };
                    let before = l.len();
                    l.retain(|x| x.get("id").and_then(Value::as_str) != Some(want_id.as_str()));
                    (before, l.len())
                };
                gone = after < before;
            });
            if gone {
                if what == "queue" {
                    e.change(|c| {
                        for action in c
                            .actions
                            .actions
                            .iter_mut()
                            .filter(|a| a.queue.as_deref() == Some(want_id.as_str()))
                        {
                            action.queue = Some(crate::engine::DEFAULT_QUEUE.into());
                        }
                    });
                }
                if what == "timer" {
                    e.timers();
                }
                if matches!(what, "file_watcher" | "file_tail") {
                    e.watchers();
                }
                crate::core::connections::config_changed(e, what, &want_id);
                Ok(json!({}))
            } else {
                Err(format!("no {what} {want_id}"))
            }
        }
    }
}

/// StreamerzPatchEntity {what, itemId, patch}: merges the named fields into the item and saves it as
/// StreamerzSave does, then says what the checkup finds about it.
fn patch_entity(e: &Rc<Engine>, req: &Value, private_pipe: bool) -> Result<Value, String> {
    let get = |k: &str| req.get(k).and_then(Value::as_str).unwrap_or_default();
    let (kind, item) = crate::core::quick::patched(&e.config(), get("what"), get("itemId"), &req["patch"])?;
    let saved = authoring_for(
        e,
        &json!({"request": "StreamerzSave", "what": kind, "item": item}),
        private_pipe,
    )?;
    let id = saved["saved"].as_str().unwrap_or(get("itemId")).to_owned();
    let warnings: Vec<Value> =
        {
            let config = e.config();
            let overlays = crate::core::doctor::overlay_groups(&config);
            crate::core::doctor::structure(&config, &overlays)
            .into_iter()
            .filter(|check| {
                check["target"]["id"] == id.as_str()
                    || check["target"]["ids"].as_array().is_some_and(|ids| ids.iter().any(|i| i == id.as_str()))
            })
            .map(|check| json!({"code": check["code"], "text": check["state"]["text"], "tip": check["state"]["tip"]}))
            .collect()
        };
    let mut shown = authoring_for(
        e,
        &json!({"request": "StreamerzGet", "what": kind, "itemId": id}),
        false,
    )?;
    let item = shown["item"].take();
    Ok(
        json!({"what": get("what"), "itemId": id, "changed": req["patch"].as_object().map(|p| p.keys().cloned().collect::<Vec<_>>()),
        "item": item, "warnings": warnings}),
    )
}

/// StreamerzObsQuickstart {name?, host?, port?, password?, connect?}: adds or updates the OBS connection,
/// filling in what OBS's own settings say, and connects it unless told not to.
pub(crate) fn obs_quickstart(e: &Rc<Engine>, req: &Value, private_pipe: bool) -> Result<Value, String> {
    let local = crate::core::doctor::obs_local(&crate::agents::Places::here());
    let (item, password) = crate::core::quick::obs_item(&e.config(), req, &local)?;
    let saved = authoring_for(
        e,
        &json!({"request": "StreamerzSave", "what": "obs_connection", "item": item}),
        private_pipe,
    )?;
    let id = saved["saved"].as_str().unwrap_or_default().to_owned();
    let connect = req["connect"].as_bool().unwrap_or(true);
    let connection = if connect {
        crate::core::connections::apply(e, "obs_connection", &id, "connect")?;
        "connecting"
    } else {
        "saved"
    };
    let config = e.config();
    let item = config
        .obs
        .connections
        .iter()
        .find(|x| x.get("id").and_then(Value::as_str) == Some(id.as_str()));
    let field = |k: &str| item.and_then(|i| i.get(k)).cloned().unwrap_or_default();
    Ok(
        json!({"itemId": id, "name": field("name"), "host": field("host"), "port": field("port"),
        "password": password, "connection": connection, "obs": local.json(),
        "nextSteps": crate::core::quick::obs_next_steps(&local, password)}),
    )
}

async fn websocket(e: Rc<Engine>, s: WsSettings) {
    let bind = async || match crate::take_dev_listener(s.port).filter(|_| crate::brand::IS_DEV) {
        Some(reserved) => TcpListener::from_std(reserved),
        None => TcpListener::bind((s.address.as_str(), s.port)).await,
    };
    let l = crate::listen::until_bound(bind, |err| {
        crate::error::record_active(
            "server.websocket",
            crate::error::StreamerzError::websocket_server_start(&s.address, s.port, &err.to_string()),
        );
    })
    .await;
    crate::error::clear_active("server.websocket");
    crate::say(format!(
        "WebSocket server on ws://{}:{}{}",
        s.address, s.port, s.endpoint
    ));
    // The TikTok extension connects here: its files follow this address and version.
    crate::tiktok_bridge::refresh(&e.config());
    let mut open = tokio::task::JoinSet::new();
    loop {
        tokio::select! {
            (tcp, _) = crate::listen::accept(&l), if open.len() < MAX_WEBSOCKET_CLIENTS => {
                let (e, s, id) = (e.clone(), s.clone(), next_websocket_id());
                open.spawn_local(async move {
                    if let Err(err) = connection(&e, &s, tcp, id).await {
                        crate::warn(format!("WebSocket client: {err}"));
                    }
                });
            }
            Some(_) = open.join_next(), if !open.is_empty() => {}
        }
    }
}

/// Each connector behind a port, without secrets: for the MCP `connectors` tool.
pub(crate) fn connectors(e: &Rc<Engine>) -> Value {
    let c = e.config();
    let spotify = crate::spotify::state(&c.spotify);
    let obs: Vec<Value> = c
        .obs
        .connections
        .iter()
        .map(crate::obs::ObsConnInfo::from_obj)
        .map(|i| {
            json!({"id": i.id, "name": i.name, "host": i.host, "port": i.port, "autoConnect": i.auto_connect,
            "connected": e.obs_connected(Some(&i.id))})
        })
        .collect();
    json!({
        "obs": {"started": e.obs().is_some(), "connections": obs},
        "pear": {"enabled":c.pear.enabled,"connected":e.pear.connected(),"approved":c.pear.approved()},
        "spotify": {
            "enabled": spotify.enabled, "signedIn": spotify.signed_in, "apiReady": spotify.api_ready,
            "expired": spotify.expired, "localMonitor": spotify.local_monitor,
        },
    })
}

/// Development only: one platform API call through the running client and its login (Twitch Helix,
/// Kick's official API, YouTube Data API), the answer as it came. Lets a test see what the platform
/// says without copying a token out of the keyring.
async fn platform_api(e: &Rc<Engine>, req: &Value) -> Result<Value, String> {
    let method = match req["method"].as_str().unwrap_or("GET") {
        "GET" => "GET",
        "POST" => "POST",
        "PATCH" => "PATCH",
        "PUT" => "PUT",
        "DELETE" => "DELETE",
        _ => return Err("method must be GET, POST, PATCH, PUT or DELETE".into()),
    };
    let path = req["path"].as_str().unwrap_or_default().trim_start_matches('/');
    let body = req.get("body").filter(|b| !b.is_null()).cloned();
    let query: Vec<(String, String)> = req["query"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(k, v)| (k.clone(), v.as_str().map_or_else(|| v.to_string(), str::to_owned)))
        .collect();
    crate::core::modules::require(e, req["platform"].as_str().unwrap_or_default())?;
    match req["platform"].as_str().unwrap_or_default() {
        "twitch" => {
            let twitch = e.twitch().ok_or("Twitch isn't connected")?;
            let query = query.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
            twitch.helix(method, path, query, body, false, true).await
        }
        "kick" => {
            let kick = e.kick().ok_or("Kick isn't connected")?;
            let mut path = format!("/{path}");
            for (n, (k, v)) in query.iter().enumerate() {
                let sep = if n == 0 { '?' } else { '&' };
                path.push_str(&format!(
                    "{sep}{}={}",
                    crate::commands::url_encode(k),
                    crate::commands::url_encode(v)
                ));
            }
            kick.api(method, &path, body).await
        }
        "youtube" => {
            let token = crate::youtube::token(e, e.cfg_tx(), false, true).await?;
            let mut url = format!("{}/{path}", crate::youtube::YOUTUBE_API_BASE);
            for (n, (k, v)) in query.iter().enumerate() {
                let sep = if n == 0 { '?' } else { '&' };
                url.push_str(&format!(
                    "{sep}{}={}",
                    crate::commands::url_encode(k),
                    crate::commands::url_encode(v)
                ));
            }
            let mut headers = vec![("Authorization".to_string(), format!("Bearer {token}"))];
            let bytes = match &body {
                Some(b) => {
                    headers.push(("Content-Type".to_string(), "application/json".to_string()));
                    serde_json::to_vec(b).unwrap_or_default()
                }
                None => Vec::new(),
            };
            let r = crate::http::request(method, &url, &headers, &bytes).await?;
            let v: Value = serde_json::from_slice(&r.body).unwrap_or_else(|_| Value::String(r.text()));
            if (200..300).contains(&r.status) {
                Ok(v)
            } else {
                Err(format!("YouTube HTTP {}: {v}", r.status))
            }
        }
        _ => Err("platform must be twitch, kick or youtube".into()),
    }
}

/// Channel search for the picker and MCP, including signed TikTok requests.
pub(crate) async fn search_request(e: &Rc<Engine>, req: &Value) -> Result<Value, String> {
    let platform = req["platform"].as_str().unwrap_or_default();
    let query = req["query"].as_str().unwrap_or_default().trim();
    crate::core::modules::require(e, platform)?;
    let found = if query.is_empty() {
        Vec::new()
    } else if platform == "tiktok" {
        crate::tiktok_bridge::search(e, query).await?
    } else if crate::search::can(platform) {
        crate::search::channels(platform, query).await
    } else {
        return Err("Unknown platform".into());
    };
    Ok(
        json!({"channels": found.iter().map(|f| json!({"handle": f.handle, "name": f.name,
        "picture": f.picture, "detail": f.detail, "live": f.live})).collect::<Vec<_>>()}),
    )
}

pub(crate) async fn obs_request(e: &Rc<Engine>, req: &Value) -> Result<Value, String> {
    let kind = req["requestType"]
        .as_str()
        .filter(|k| !k.is_empty())
        .ok_or("requestType is required")?;
    if crate::core::face::try_on::private(kind, &req["requestData"]) {
        return Err("The camera preview is only available in the local window".into());
    }
    if crate::core::obs_layout::is_screenshot(kind) {
        return Err(format!(
            "{kind} is refused: a picture from OBS can hold a camera, a desktop or a private window. Use obs_stage_shot for a picture of the scene made from its layout."
        ));
    }
    crate::core::modules::require(e, "obs")?;
    if e.obs().is_none() && e.config().obs.connections.is_empty() {
        return Err("No OBS connection is set up".into());
    }
    let connection = req["connectionId"].as_str().filter(|c| !c.is_empty());
    let data = req
        .get("requestData")
        .filter(|d| d.is_object())
        .cloned()
        .unwrap_or(json!({}));
    let response = e.obs_start().send_request(connection, kind, data).await?;
    Ok(json!({"responseData": response}))
}

/// The parts of Streamerz in OBS and the browser: `op` list, check, install (also updates) or restore.
async fn addons_request(e: &Rc<Engine>, req: &Value) -> Result<Value, String> {
    let op = req["op"].as_str().unwrap_or("list");
    if op == "list" {
        return Ok(json!({"addons": crate::core::addons::model(e)}));
    }
    let id = req["addon"].as_str().unwrap_or_default();
    Ok(json!({"addon": crate::core::addons::run(e, id, op).await?}))
}

pub(crate) async fn pear_request(e: &Rc<Engine>, req: &Value) -> Result<Value, String> {
    use crate::pear;
    let op = req["op"].as_str().unwrap_or_default();
    match op {
        "status" => Ok(pear::status(e)),
        "connect" => pear::connect(e),
        "cancel" => pear::cancel(e),
        "disconnect" => pear::disconnect(e),
        "player" => {
            let client = pear::client(e)?;
            let result: Result<Value, pear::Error> = async {
                Ok(json!({"song":client.song().await?, "queue":client.queue().await?,
                    "next":client.next_song().await?, "shuffle":client.shuffle_state().await?,
                    "repeat":client.repeat_mode().await?, "requests":e.pear_requests()}))
            }
            .await;
            result.map_err(|err| pear::failed(e, err))
        }
        _ => {
            let code = match op {
                "play" => 99911,
                "pause" => 99912,
                "toggle" => 99913,
                "next" => 99914,
                "previous" => 99915,
                "seek" => 99916,
                "volume" => 99917,
                "change_volume" => 99918,
                "mute" => 99919,
                "add_to_queue" => 99920,
                "remove_from_queue" => 99921,
                "clear_queue" => 99922,
                "song" => 99923,
                "get_queue" => 99924,
                "search" => 99925,
                "like" => 99926,
                "dislike" => 99927,
                "shuffle" => 99928,
                "repeat" => 99929,
                _ => return Err("Unknown Pear Desktop operation".into()),
            };
            let mut fields = crate::model::Obj::new();
            fields.insert("value".into(), req["value"].as_str().unwrap_or_default().into());
            fields.insert("extra".into(), req["insert"].as_str().unwrap_or_default().into());
            let args = e.execute_one(code, fields).await.0;
            if args["pearOk"] == "true" {
                Ok(Value::Object(args))
            } else {
                Err(crate::vars::text(&args["pearError"]))
            }
        }
    }
}

pub(crate) async fn spotify_request(e: &Rc<Engine>, req: &Value) -> Result<Value, String> {
    crate::core::modules::require(e, "spotify")?;
    let music = e.music();
    match req["request"].as_str().unwrap_or("") {
        "StreamerzSpotifyLocal" => Ok(json!({"track": crate::spotify::local::current().await?, "source": "local"})),
        "StreamerzSpotifyCurrent" => {
            let track = music.current(e).await?;
            let source = crate::spotify::current_source(&e.config().spotify, track.as_ref());
            Ok(json!({"track": track, "source": source}))
        }
        "StreamerzSpotifyFind" => Ok(json!({"track": music.find(e, req["query"].as_str().unwrap_or("")).await?})),
        "StreamerzSpotifyPlayer" => {
            let player = music.player(e).await?;
            let queue: Vec<Value> = player
                .queue
                .iter()
                .map(|t| json!({"uri": t.uri, "name": t.name, "artists": t.artists}))
                .collect();
            Ok(
                json!({"playing": player.playing, "progressMs": player.progress_ms, "current": player.current,
                "queue": queue, "requests": e.song_requests()}),
            )
        }
        "StreamerzSpotifyQueue" => Ok(json!({"uri": music.queue(e, req["query"].as_str().unwrap_or("")).await?})),
        "StreamerzSpotifyPlayback" => {
            music.playback(e, req["command"].as_str().unwrap_or("")).await?;
            Ok(json!({}))
        }
        _ => Err("Unknown Spotify request".into()),
    }
}

/// Dispatch a request from the core's private frontend pipe.
pub(crate) async fn request(e: &Rc<Engine>, req: &Value, auth_required: bool, authed: bool) -> Value {
    dispatch(e, req, auth_required, authed, true).await
}

/// Share application rules while keeping credentials on the private pipe.
async fn dispatch(e: &Rc<Engine>, req: &Value, auth_required: bool, authed: bool, private_pipe: bool) -> Value {
    let run = dispatch_request(e, req, auth_required, authed, private_pipe);
    // A call of the assistant the streamer already agreed to doesn't ask the same again.
    match crate::core::ai_assistant::approved(req) {
        Some(agreed) => crate::core::prompts::agreed_to(agreed, Box::pin(run)).await,
        None => run.await,
    }
}

async fn dispatch_request(e: &Rc<Engine>, req: &Value, auth_required: bool, authed: bool, private_pipe: bool) -> Value {
    // Every request takes as much memory as the largest one here, so the large and rare ones have their own (`Box::pin`).
    let id = req.get("id").cloned().unwrap_or(Value::Null);
    let kind = req.get("request").and_then(Value::as_str).unwrap_or("");
    if auth_required && !authed && privileged(kind) {
        return error(&id, "Authentication required to use this method");
    }
    match kind {
        "StreamerzRunSubaction" => match req.get("item").and_then(Value::as_object).cloned() {
            Some(item) => match item.get("type").and_then(Value::as_u64) {
                Some(code) if crate::core::obs_layout::shows_a_picture(code, &item) => error(
                    &id,
                    "pictures of what OBS shows are never given to an assistant: use obs_stage_shot",
                ),
                Some(code)
                    if code <= u32::MAX as u64
                        && crate::types::name(crate::types::SUB_ACTIONS, code as u32).is_some() =>
                {
                    let (args, outcome) = e.execute_one(code, item).await;
                    ok(
                        &id,
                        json!({"args": args, "executionStatus": outcome.status(), "outcome": outcome}),
                    )
                }
                _ => error(&id, "unknown sub-action type"),
            },
            None => error(&id, "item: an object"),
        },

        "StreamerzFloatingChat" if req["op"] == "shot" || req["op"] == "fonts" => {
            match crate::core::floating::told(e, req).await {
                Ok(v) => ok(&id, v),
                Err(err) => error(&id, &err),
            }
        }
        "StreamerzWait" => match crate::core::wait::request(e, req).await {
            Ok(v) => ok(&id, v),
            Err(err) => error(&id, &err),
        },
        "StreamerzChat" => match crate::core::chat::request(e, req).await {
            Ok(v) => ok(&id, v),
            Err(err) => error(&id, &err),
        },
        "StreamerzSearchChannels" => match Box::pin(search_request(e, req)).await {
            Ok(v) => ok(&id, v),
            Err(err) => error(&id, &err),
        },
        "StreamerzTikTokGifts" if req["refresh"] == true => match Box::pin(crate::tiktok::gifts::load(e)).await {
            Ok(value) => ok(&id, crate::tiktok::gifts::with_choices(value)),
            Err(err) => error(&id, &err),
        },
        "StreamerzTikTokBridge" if req["action"] == "login" => match Box::pin(e.tiktok_bridge.login()).await {
            Ok(()) => ok(&id, crate::tiktok_bridge::status(e)),
            Err(err) => error(&id, &err),
        },
        "StreamerzPear" => match Box::pin(pear_request(e, req)).await {
            Ok(fields) => ok(&id, fields),
            Err(message) => error(&id, &message),
        },
        "StreamerzSpotifyLocal"
        | "StreamerzSpotifyCurrent"
        | "StreamerzSpotifyQueue"
        | "StreamerzSpotifyFind"
        | "StreamerzSpotifyPlayer"
        | "StreamerzSpotifyPlayback" => match spotify_request(e, req).await {
            Ok(fields) => ok(&id, fields),
            Err(message) => {
                if kind != "StreamerzSpotifyLocal" {
                    crate::spotify::event(e, 99806, &message);
                }
                error(&id, &message)
            }
        },
        "StreamerzOverlay" => match Box::pin(crate::core::overlays::request(e, req)).await {
            Ok(fields) => ok(&id, fields),
            Err(message) => error(&id, &message),
        },
        "StreamerzVoice" => match Box::pin(e.voice_request(req)).await {
            Ok(fields) => ok(&id, fields),
            Err(message) => error(&id, &message),
        },
        "StreamerzPlatformApi" => {
            if !e.dev() {
                error(&id, "StreamerzPlatformApi needs STREAMERZ_DEV=1")
            } else {
                match Box::pin(platform_api(e, req)).await {
                    Ok(answer) => ok(&id, json!({"answer": answer})),
                    Err(message) => error(&id, &message),
                }
            }
        }
        "StreamerzTemplateCheck"
        | "StreamerzTemplateExport"
        | "StreamerzTemplateInspect"
        | "StreamerzTemplateImport" => match Box::pin(crate::package::request(e, req)).await {
            Ok(fields) => ok(&id, fields),
            Err(message) => error(&id, &message),
        },
        "StreamerzOutputs" => match Box::pin(crate::core::outputs::request(e, req)).await {
            Ok(fields) => ok(&id, fields),
            Err(message) => error(&id, &message),
        },
        "StreamerzDoctor"
            if matches!(req["scope"].as_str(), None | Some("" | "all" | "obs")) && e.obs_connected(None) =>
        {
            if let Err(message) = crate::core::preflight::check(e, &Value::Null).await {
                return error(&id, &message);
            }
            answer_for(e, req, authed, private_pipe).unwrap_or_else(|| json!({"id": id}))
        }
        "StreamerzModules" => {
            let done = match (req["module"].as_str(), req["on"].as_bool()) {
                (Some(module), Some(on)) => crate::core::modules::switch(e, module, on),
                (None, None) => Ok(()),
                _ => Err("module and on go together".into()),
            };
            match done {
                Ok(()) => ok(&id, json!({"modules": crate::core::modules::model(e)})),
                Err(message) => error(&id, &message),
            }
        }
        "StreamerzAddons" => match Box::pin(addons_request(e, req)).await {
            Ok(fields) => ok(&id, fields),
            Err(message) => error(&id, &message),
        },
        "StreamerzSetupBackup" => match Box::pin(crate::core::obs_setup::request(e, req)).await {
            Ok(fields) => ok(&id, fields),
            Err(message) => error(&id, &message),
        },
        "StreamerzFaceView" => {
            if !private_pipe || req["from"] == "mcp" || req["mcp"] == true {
                error(&id, "StreamerzFaceView is only available on the local window pipe")
            } else {
                match crate::core::face::try_on::window(e, req).await {
                    Ok(fields) => ok(&id, fields),
                    Err(message) => error(&id, &message),
                }
            }
        }
        "StreamerzFaceEditor" => {
            if !private_pipe || req["from"] == "mcp" || req["mcp"] == true {
                error(&id, "StreamerzFaceEditor is only available on the local window pipe")
            } else {
                match crate::core::face::design::editor::window(e, req).await {
                    Ok(fields) => ok(&id, fields),
                    Err(message) => error(&id, &message),
                }
            }
        }
        "StreamerzObsFace" => match crate::core::face::request(e, req).await {
            Ok(fields) => ok(&id, fields),
            Err(message) => error(&id, &message),
        },
        "StreamerzObsLayout" => match crate::core::obs_layout::request(e, req).await {
            Ok(fields) => ok(&id, fields),
            Err(message) => error(&id, &message),
        },
        "StreamerzObsStage" => match Box::pin(crate::core::obs_layout::stage_shot(e, req)).await {
            Ok(fields) => ok(&id, fields),
            Err(message) => error(&id, &message),
        },
        "StreamerzCoreView" if req["domain"] == "stream" && !private_pipe => {
            if req["refresh"] == true {
                Box::pin(crate::core::stream::refresh_obs(e)).await;
            }
            let mut read = req.clone();
            read["peek"] = true.into();
            match crate::core::view::read_request(e, &read) {
                Ok(fields) => ok(&id, fields),
                Err(message) => error(&id, &message),
            }
        }
        "StreamerzStudioFrame" => {
            if !private_pipe || req["from"] == "mcp" || req["mcp"] == true {
                error(&id, "StreamerzStudioFrame is only available on the local window pipe")
            } else {
                match crate::core::obs_studio::frame(e, req).await {
                    Ok(fields) => ok(&id, fields),
                    Err(message) => error(&id, &message),
                }
            }
        }
        // It asks for the person's password, so only their own window can.
        #[cfg(not(windows))]
        "StreamerzInputAccess" => {
            if !private_pipe || req["from"] == "mcp" || req["mcp"] == true {
                error(&id, "StreamerzInputAccess is only available on the local window pipe")
            } else {
                match crate::hotkeys::change_access(req).await {
                    Ok(fields) => ok(&id, fields),
                    Err(message) => error(&id, &message),
                }
            }
        }
        "StreamerzCoreAction"
            if req["domain"] == "overlays" && matches!(req["action"].as_str(), Some("test" | "send_open")) =>
        {
            match crate::core::overlays::test_req(e, req).await {
                Ok(fields) => ok(&id, fields),
                Err(message) => error(&id, &message),
            }
        }
        "StreamerzCoreAction"
            if req["domain"].as_str() == Some(crate::core::stream::DOMAIN)
                && crate::core::stream::is_async_action(req["action"].as_str().unwrap_or_default()) =>
        {
            match Box::pin(crate::core::stream::act_async(e, req, private_pipe)).await {
                Ok(fields) => ok(&id, fields),
                Err(message) => crate::error::StreamerzError::refused(&message).to_json_response(&id),
            }
        }
        "StreamerzPreflight" => match crate::core::preflight::request(e, req).await {
            Ok(fields) => ok(&id, fields),
            Err(message) => error(&id, &message),
        },
        // The assistant's MCP server asks before each call: let through, asked in the window, or
        // refused. It may wait for the streamer's answer.
        "StreamerzAssistantGate" => {
            let text = |key: &str| req[key].as_str().unwrap_or_default();
            match crate::core::ai_assistant::gate(e, text("token"), text("tool"), &req["arguments"]).await {
                Ok(value) => ok(&id, value),
                Err(message) => error(&id, &message),
            }
        }
        "StreamerzKickFollows" if req["op"].as_str() == Some("test_relay") => {
            match Box::pin(crate::kick::follows::test_relay(e)).await {
                Ok(report) => ok(
                    &id,
                    json!({"report": report, "status": crate::kick::follows::status_snapshot(e)}),
                ),
                Err(message) => error(&id, &message),
            }
        }
        "StreamerzConnectors" | "StreamerzObsRequest" => {
            if kind == "StreamerzConnectors" {
                ok(&id, connectors(e))
            } else if !e.dev() {
                error(&id, "StreamerzObsRequest needs STREAMERZ_DEV=1")
            } else {
                match obs_request(e, req).await {
                    Ok(fields) => ok(&id, fields),
                    Err(message) => error(&id, &message),
                }
            }
        }
        _ => {
            let result = if private_pipe {
                answer_for(e, req, authed, true)
            } else {
                answer(e, req, authed)
            };
            result.unwrap_or_else(|| json!({"id": id}))
        }
    }
}

pub(crate) fn next_websocket_id() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// Removes subscriptions even when the listener aborts this connection.
struct Subscription<'a>(&'a Engine, u64);

impl Drop for Subscription<'_> {
    fn drop(&mut self) {
        self.0.unlisten(self.1);
    }
}

async fn send_websocket(
    sink: &mut (impl futures_util::Sink<Message, Error = tokio_tungstenite::tungstenite::Error> + Unpin),
    message: Message,
) -> Result<(), String> {
    tokio::time::timeout(WEBSOCKET_IO_TIMEOUT, sink.send(message))
        .await
        .map_err(|_| "WebSocket write timed out".to_owned())?
        .map_err(|error| error.to_string())
}

pub(crate) async fn close_overloaded(
    sink: &mut (impl futures_util::Sink<Message, Error = tokio_tungstenite::tungstenite::Error> + Unpin),
) {
    let close = Message::Close(Some(CloseFrame {
        code: CloseCode::Again,
        reason: "Too slow to read the events".into(),
    }));
    // A write may already be waiting on the socket. Give a reading peer a chance to see the
    // reason, then drop the socket even if it still cannot take another frame.
    let _ = tokio::time::timeout(Duration::from_millis(250), sink.send(close)).await;
}

async fn connection(e: &Rc<Engine>, s: &WsSettings, tcp: TcpStream, conn: u64) -> Result<(), String> {
    let local_peer = tcp.peer_addr().is_ok_and(|peer| peer.ip().to_canonical().is_loopback());
    let bridge = crate::tiktok_bridge::set_up(&e.config());
    let moderation = local_peer && !e.config().moderator_bridge_token.is_empty();
    let (ws, route) = accept(tcp, s.endpoint.clone(), s.allowed_origins.clone(), bridge, moderation).await?;
    match route {
        WebSocketRoute::TikTok => {
            crate::tiktok_bridge::serve(e.clone(), ws).await;
            return Ok(());
        }
        WebSocketRoute::Moderation => {
            crate::moderator_bridge::serve(e, ws).await;
            return Ok(());
        }
        WebSocketRoute::Api | WebSocketRoute::BrowserApi => {}
    }
    serve_api(e, s, ws, conn, route, local_peer).await
}

/// Requests one connection may have running at once.
const IN_FLIGHT: usize = 32;

/// A reply as a client without moderation access may see it: no browser feeds, held YouTube
/// messages or raid details.
fn public_reply(mut reply: Value, moderation_access: bool) -> Value {
    if !moderation_access {
        if let Some(chat) = reply.get_mut("chat").and_then(Value::as_object_mut) {
            chat.remove("browserFeeds");
        }
        if let Some(held) = reply
            .get_mut("chat")
            .and_then(|chat| chat.get_mut("held"))
            .and_then(Value::as_array_mut)
        {
            held.retain(|message| message["platform"] != "youtube");
        }
        for path in ["/chat/lines", "/card/messages"] {
            if let Some(lines) = reply.pointer_mut(path).and_then(Value::as_array_mut) {
                for line in lines.iter_mut().filter_map(Value::as_object_mut) {
                    line.remove("raidTag");
                    line.remove("raidSource");
                    line.remove("raidChannel");
                }
            }
        }
    }
    reply
}

async fn serve_api(
    e: &Rc<Engine>,
    s: &WsSettings,
    ws: tokio_tungstenite::WebSocketStream<impl tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin>,
    conn: u64,
    route: WebSocketRoute,
    local_peer: bool,
) -> Result<(), String> {
    let (mut sink, mut stream) = ws.split();
    let mut hello = json!({"timestamp": crate::engine::globals::iso_now(), "session": crate::engine::uuid(),
        "request": "Hello", "info": info(e)});
    let expected_auth = s.enable_auth.then(|| {
        let (salt, challenge) = (random_b64(), random_b64());
        let expected = auth_response(&s.auth_password, &salt, &challenge);
        hello["authentication"] = json!({"salt": salt, "challenge": challenge});
        expected
    });
    let text = |v: Value| Message::Text(v.to_string().into());
    send_websocket(&mut sink, text(hello)).await?;
    let close = |reason: &'static str| {
        Message::Close(Some(CloseFrame {
            code: CloseCode::from(4009),
            reason: reason.into(),
        }))
    };
    let queue = Rc::new(events::EventQueue::default());
    let _subscription = Subscription(e, conn);
    let mut subs = events::Subs::new();
    let mut authed = false;
    // Requests answer as they finish, so a slow one (a download, a question waiting for the streamer)
    // never holds up the next: up to IN_FLIGHT at a time, then reading waits for one to end.
    let mut running = futures_util::stream::FuturesUnordered::new();
    let session = async {
        loop {
            tokio::select! {
                Some((reply, moderation_access)) = running.next(), if !running.is_empty() => {
                    send_websocket(&mut sink, text(public_reply(reply, moderation_access))).await?;
                }
                m = stream.next(), if running.len() < IN_FLIGHT => {
                    let t = match m {
                        Some(Ok(Message::Text(t))) => t,
                        Some(Ok(Message::Close(_))) | None | Some(Err(_)) => return Ok(()),
                        _ => continue,
                    };
                    let req = serde_json::from_str::<Value>(&t).ok().filter(|r| r.get("request").and_then(Value::as_str).is_some());
                    let Some(req) = req else {
                        send_websocket(&mut sink, Message::Text("{ \"error\": \"malformed command\" }".into())).await?;
                        continue;
                    };
                    let id = req.get("id").cloned().unwrap_or(Value::Null);
                    let kind = req["request"].as_str().unwrap_or("");
                    if kind == "StreamerzShowWindow" && local_peer {
                        crate::host::show();
                        send_websocket(&mut sink, text(ok(&id, json!({"accepted": true})))).await?;
                        continue;
                    }
                    if s.enable_auth && s.auth_enforce && !authed && kind != "Authenticate" {
                        let _ = send_websocket(&mut sink, close("Authentication required")).await;
                        return Ok(());
                    }
                    let moderation_access = (local_peer && route == WebSocketRoute::Api) || (s.enable_auth && authed);
                    let reply = match kind {
                        "StreamerzFloatingChat" if !moderation_access => error(&id,"Floating chat requires a local or authenticated connection"),
                        "StreamerzChat" if !moderation_access
                            && (matches!(req["op"].as_str(), Some("browser_setup" | "quick")) || (req["op"] == "held" && req["platform"] == "youtube")) =>
                        {
                            error(&id, "Browser moderation requires a local or authenticated connection")
                        }
                        "Authenticate" => {
                            let given = req.get("authentication").and_then(Value::as_str).unwrap_or("");
                            if expected_auth.as_deref().is_some_and(|expected| given != expected) {
                                let _ = send_websocket(&mut sink, close("Authentication failed")).await;
                                return Ok(());
                            }
                            authed = true;
                            json!({"id": id, "status": "ok"})
                        }
                        "Subscribe" | "UnSubscribe" => {
                            let ev = req.get("events").cloned().unwrap_or(json!({}));
                            events::update(&mut subs, &ev, kind == "Subscribe");
                            e.listen_external(conn, &subs, &queue);
                            ok(&id, json!({"events": ev}))
                        }
                        // Dev mode: what the window looks like, and where things are (see ui/dev.rs).
                        "StreamerzUi" if e.dev() && (!s.enable_auth || authed) => {
                            let cmd = req.get("do").and_then(Value::as_str).unwrap_or_default().to_string();
                            if cmd == "toggle" { crate::host::toggle(); ok(&id, json!({"result": "ok"})) }
                            else { match crate::host::dev(cmd) {
                                Some(rx) => ok(&id, json!({"result": rx.await.unwrap_or_default()})),
                                None => error(&id, "no window"),
                            } }
                        }
                        _ => {
                            let (e, enable_auth) = (e.clone(), s.enable_auth);
                            running.push(Box::pin(async move {
                                (dispatch(&e, &req, enable_auth, authed, false).await, moderation_access)
                            }) as std::pin::Pin<Box<dyn std::future::Future<Output = (Value, bool)>>>);
                            continue;
                        }
                    };
                    send_websocket(&mut sink, text(public_reply(reply, moderation_access))).await?;
                }
                event = queue.front() => {
                    send_websocket(&mut sink, Message::Text(event.to_string().into())).await?;
                    queue.sent();
                }
            }
        }
    };
    tokio::select! {
        biased;
        _ = queue.overloaded() => {}
        result = session => return result,
    }
    close_overloaded(&mut sink).await;
    Ok(())
}

#[derive(Default)]
struct HttpReadiness {
    sequence: u64,
    bound: Option<(u64, String, u16)>,
    waiting: Vec<HttpWaiter>,
}

type HttpWaiter = (String, u16, tokio::sync::oneshot::Sender<Result<(), String>>);

thread_local! {
    static HTTP_READINESS: std::cell::RefCell<HttpReadiness> = std::cell::RefCell::new(HttpReadiness::default());
}

/// Register before enabling the existing listener. Completion comes from bind, without a poll,
/// timer or another connection. Disabled settings cannot reuse a listener awaiting cancellation.
pub fn wait_for_http(settings: &HttpSettings) -> tokio::sync::oneshot::Receiver<Result<(), String>> {
    let (send, receive) = tokio::sync::oneshot::channel();
    HTTP_READINESS.with_borrow_mut(|state| {
        state.waiting.retain(|(_, _, send)| !send.is_closed());
        if settings.auto_start
            && state
                .bound
                .as_ref()
                .is_some_and(|(_, address, port)| address == &settings.address && *port == settings.port)
        {
            let _ = send.send(Ok(()));
        } else if settings.auto_start && crate::core::status::failure("http").is_some() {
            let _ = send.send(Err(crate::i18n::tr("conns.failure.bind").into()));
        } else if state.waiting.len() >= 16 {
            let _ = send.send(Err(crate::i18n::tr("overlays.server_busy").into()));
        } else {
            state.waiting.push((settings.address.clone(), settings.port, send));
        }
    });
    receive
}

fn http_waiters(address: &str, port: u16, ready: bool) {
    HTTP_READINESS.with_borrow_mut(|state| {
        let mut remaining = Vec::new();
        for (host, number, send) in state.waiting.drain(..) {
            if host == address && number == port {
                let result = if ready {
                    Ok(())
                } else {
                    Err(crate::i18n::tr("conns.failure.bind").into())
                };
                let _ = send.send(result);
            } else if !send.is_closed() {
                remaining.push((host, number, send));
            }
        }
        state.waiting = remaining;
    });
}

struct HttpBound(u64);
impl HttpBound {
    fn new(address: &str, port: u16) -> Self {
        let sequence = HTTP_READINESS.with_borrow_mut(|state| {
            state.sequence = state.sequence.wrapping_add(1);
            state.bound = Some((state.sequence, address.to_owned(), port));
            state.sequence
        });
        http_waiters(address, port, true);
        Self(sequence)
    }
}
impl Drop for HttpBound {
    fn drop(&mut self) {
        HTTP_READINESS.with_borrow_mut(|state| {
            if state.bound.as_ref().is_some_and(|(sequence, _, _)| *sequence == self.0) {
                state.bound = None;
            }
        });
    }
}

async fn http_server(e: Rc<Engine>, s: HttpSettings) {
    let l = crate::listen::until_bound(
        async || TcpListener::bind((s.address.as_str(), s.port)).await,
        |err| {
            crate::core::status::record_failure("http", crate::core::status::Failure::Bind);
            http_waiters(&s.address, s.port, false);
            crate::error::record_active(
                "server.http",
                crate::error::StreamerzError::http_server_start(&s.address, s.port, &err.to_string()),
            );
        },
    )
    .await;
    let _bound = HttpBound::new(&s.address, s.port);
    crate::core::status::clear_failure("http");
    crate::error::clear_active("server.http");
    crate::say(format!("HTTP server on http://{}:{}/", s.address, s.port));
    http_accept(&e, l, MAX_HTTP_CLIENTS).await;
}

/// The answer past the cap: at once, so a caller isn't left waiting with no word.
/// Connections told at once that the server is busy (each for a second at most).
const REFUSING: usize = 64;
const TOO_BUSY: &[u8] =
    b"HTTP/1.1 503 Service Unavailable\r\nRetry-After: 1\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";

/// Serves connections, at most `most` at once (an overlay's live feed stays open); they end with the
/// server. Past that a new one is told the server is busy and closed, never left waiting in a queue.
async fn http_accept(e: &Rc<Engine>, l: TcpListener, most: usize) {
    let mut open = tokio::task::JoinSet::new();
    // Connections being told the server is busy, also capped: past that a flood is simply closed. Ended
    // with the server.
    let mut refusing = tokio::task::JoinSet::new();
    loop {
        tokio::select! {
            (mut tcp, _) = crate::listen::accept(&l) => {
                if open.len() >= most {
                    if refusing.len() >= REFUSING {
                        continue;
                    }
                    // Told, then what it sent is read and dropped: closed with it unread, the system would
                    // reset the connection and the answer could be lost.
                    refusing.spawn_local(async move {
                        let _ = tokio::time::timeout(std::time::Duration::from_secs(1), async {
                            tcp.write_all(TOO_BUSY).await?;
                            tcp.shutdown().await?;
                            let mut rest = [0u8; 512];
                            while tcp.read(&mut rest).await? > 0 {}
                            Ok::<_, std::io::Error>(())
                        })
                        .await;
                    });
                    continue;
                }
                let e = e.clone();
                open.spawn_local(async move {
                    let _ = http_one(&e, tcp).await;
                });
            }
            Some(_) = open.join_next(), if !open.is_empty() => {}
            Some(_) = refusing.join_next(), if !refusing.is_empty() => {}
        }
    }
}

/// The answer to one HTTP request: status and JSON body (None: no body).
/// `signature`: a webhook's signature header (Patreon's), checked by the service's handler.
fn http_answer(e: &Rc<Engine>, method: &str, path: &str, body: &[u8], signature: Option<&str>) -> (u16, Option<Value>) {
    let invalid = || {
        let msg = format!("'{method} {path}' is an invalid request");
        (
            418,
            Some(crate::error::StreamerzError::validation(msg).to_http_response(None)),
        )
    };
    match (method, path) {
        ("GET", "/GetActions") => {
            let c = e.config();
            let actions: Vec<Value> = c
                .actions
                .actions
                .iter()
                .map(|a| json!({"id": a.id, "name": a.name, "group": a.group, "enabled": a.enabled, "subactions_count": a.sub_actions.len()}))
                .collect();
            (200, Some(json!({"count": actions.len(), "actions": actions})))
        }
        ("GET", "/GetCredits") => (200, Some(e.credits())),
        ("GET", "/TestCredits") => (200, Some(e.test_credits())),
        ("GET", "/ClearCredits") => {
            e.reset_credits();
            (204, None)
        }
        ("GET", "/ClearFirstWordsCache") => {
            e.reset_first_words(None);
            (204, None)
        }
        ("GET", "/") => (500, None),
        ("POST", "/DoAction") => {
            let req: Value = match serde_json::from_slice(body) {
                Ok(v) => v,
                Err(err) => {
                    let data = json!({"message": err.to_string()});
                    return (
                        400,
                        Some(
                            crate::error::StreamerzError::validation("unable to parse data provided")
                                .to_http_response(Some(json!({"data": data}))),
                        ),
                    );
                }
            };
            let a = req.get("action").cloned().unwrap_or_default();
            let args = req.get("args").and_then(Value::as_object).cloned().unwrap_or_default();
            match find_action(e, &a).map(|x| e.queue(&x, args)) {
                Some(Some(_)) => (204, None),
                Some(None) => (
                    400,
                    Some(
                        crate::error::StreamerzError::validation("action is disabled")
                            .to_http_response(Some(json!({"data": {"action": a}}))),
                    ),
                ),
                None => (
                    400,
                    Some(
                        crate::error::StreamerzError::not_found("action not found")
                            .to_http_response(Some(json!({"data": {"action": a}}))),
                    ),
                ),
            }
        }
        // A Streamerz custom webhook (Streamer.bot's are made on its website): fires Custom Webhook.
        ("POST", path) if path.starts_with("/webhooks/") && path.len() > "/webhooks/".len() => {
            let name = path["/webhooks/".len()..].trim_end_matches('/');
            e.custom_webhook(&crate::commands::url_decode(name), body);
            (200, Some(json!({"status": "ok"})))
        }
        ("POST", path) if path.starts_with("/api/") || path.starts_with("/") => {
            let p = path.trim_start_matches("/api/").trim_start_matches("/");
            match p {
                "kofi" | "streamelements" | "streamlabs" | "patreon" | "fourthwall" | "throne" | "tipeeestream"
                | "treatstream" | "donordrive" | "pallygg" | "pally" | "shopify" | "streamloots" => {
                    match crate::donations::handle_webhook(e, p, body, signature) {
                        Ok(()) => (200, Some(json!({"status": "ok"}))),
                        Err(err) => (
                            400,
                            Some(crate::error::StreamerzError::from_message(&err).to_http_response(None)),
                        ),
                    }
                }
                _ => invalid(),
            }
        }
        _ => invalid(),
    }
}

const MAX_HTTP_HEADER_BYTES: usize = 64 << 10;
const MAX_HTTP_BODY_BYTES: usize = 1 << 20;

fn http_body_length(headers: &[(&str, &str)]) -> Result<usize, u16> {
    let mut length = None;
    for &(name, value) in headers {
        if name.trim().eq_ignore_ascii_case("transfer-encoding") {
            return Err(400);
        }
        if name.trim().eq_ignore_ascii_case("content-length") {
            let value = value.trim();
            if length.is_some() || value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_digit()) {
                return Err(400);
            }
            length = Some(value.parse::<usize>().map_err(|_| 413u16)?);
        }
    }
    let length = length.unwrap_or(0);
    if length > MAX_HTTP_BODY_BYTES {
        return Err(413);
    }
    Ok(length)
}

async fn read_http_body(
    reader: &mut (impl tokio::io::AsyncRead + Unpin),
    mut buffered: Vec<u8>,
    length: usize,
    deadline: tokio::time::Instant,
) -> std::io::Result<Vec<u8>> {
    buffered.truncate(length);
    let remaining = length - buffered.len();
    if remaining > 0 {
        let mut body = reader.take(remaining as u64);
        tokio::time::timeout_at(deadline, body.read_to_end(&mut buffered)).await??;
        if buffered.len() != length {
            return Err(std::io::ErrorKind::UnexpectedEof.into());
        }
    }
    Ok(buffered)
}

async fn http_one(e: &Rc<Engine>, mut tcp: TcpStream) -> std::io::Result<()> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    // The request must arrive in 10 seconds; an overlay's live feed then stays open as long as it wants.
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(10);
    let late = || std::io::Error::from(std::io::ErrorKind::TimedOut);
    let mut scanned = 0usize;
    let head_end = loop {
        if let Some(i) = buf[scanned..].windows(4).position(|w| w == b"\r\n\r\n") {
            break scanned + i;
        }
        scanned = buf.len().saturating_sub(3);
        if buf.len() >= MAX_HTTP_HEADER_BYTES {
            return Ok(());
        }
        let n = tokio::time::timeout_at(deadline, tcp.read(&mut chunk))
            .await
            .map_err(|_| late())??;
        if n == 0 {
            return Ok(());
        }
        buf.extend_from_slice(&chunk[..n]);
    };
    if head_end + 4 > MAX_HTTP_HEADER_BYTES {
        return Ok(());
    }
    let head = String::from_utf8_lossy(&buf[..head_end]).into_owned();
    let mut lines = head.split("\r\n");
    let mut first = lines.next().unwrap_or("").split(' ');
    let (method, target) = (first.next().unwrap_or(""), first.next().unwrap_or("/"));
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let headers: Vec<(&str, &str)> = lines.filter_map(|l| l.split_once(':')).collect();
    let h = |k: &str| {
        headers
            .iter()
            .find(|(n, _)| n.trim().eq_ignore_ascii_case(k))
            .map(|(_, v)| v.trim())
    };
    // Webhooks (donations, Kick) come from servers, which send no Origin; browsers are checked.
    let origin = h("origin");
    let ok_origin = {
        let c = e.config();
        origin_ok(origin, h("sec-fetch-site"), &c.websockets.allowed_origins)
    };
    if !ok_origin {
        crate::warn(format!(
            "HTTP server: refused a browser page from {}",
            origin.unwrap_or("another website")
        ));
        tcp.write_all(b"HTTP/1.1 403 Forbidden\r\nConnection: close\r\nContent-Length: 0\r\n\r\n")
            .await?;
        return tcp.shutdown().await;
    }
    let preflight = h("access-control-request-method").filter(|_| method == "OPTIONS");
    let cors_method = preflight.unwrap_or(method);
    let cors_origin = origin
        .filter(|origin| {
            if origin.eq_ignore_ascii_case("null")
                || origin
                    .get(..5)
                    .is_some_and(|prefix| prefix.eq_ignore_ascii_case("file:"))
            {
                // Opaque origins also include sandboxed websites. File overlays can read credits and
                // use their token-scoped API, but cannot preflight unrestricted actions.
                return matches!(
                    (cors_method, path),
                    ("GET", "/GetCredits") | ("POST", "/overlays/call" | "/sounds/board/play")
                );
            }
            origin.starts_with("http://") || origin.starts_with("https://")
        })
        .filter(|origin| origin.bytes().all(|b| b.is_ascii_graphic()));
    if let Some(requested) = preflight {
        let permitted = cors_origin.is_some()
            && matches!(requested, "GET" | "POST")
            && h("access-control-request-headers").is_none_or(|headers| {
                headers
                    .split(',')
                    .all(|header| header.trim().eq_ignore_ascii_case("content-type"))
            });
        return if permitted {
            http_json_response(&mut tcp, 204, None, cors_origin, Some(requested)).await
        } else {
            http_json_response(&mut tcp, 403, None, None, None).await
        };
    }
    // The Sounds page's Board as an OBS dock, with its key.
    if method == "GET" && path == "/sounds/board" {
        let token = query
            .split('&')
            .find_map(|p| p.strip_prefix("token="))
            .unwrap_or_default()
            .to_string();
        let page = crate::core::sounds::board_page(&e.config(), &token);
        return match page {
            Some(html) => crate::overlays::respond(&mut tcp, 200, "text/html; charset=utf-8", html.as_bytes()).await,
            None => crate::overlays::respond(&mut tcp, 403, "text/plain; charset=utf-8", b"Not the Board's dock").await,
        };
    }
    if method == "GET" && (path == "/overlays" || path.starts_with("/overlays/")) {
        if path == "/overlays/events" {
            let upgrade = h("upgrade").is_some_and(|u| u.eq_ignore_ascii_case("websocket"));
            if let Some(key) = h("sec-websocket-key").filter(|_| upgrade) {
                return crate::overlays::events_ws(e, tcp, query, key).await;
            }
            return crate::overlays::events(e, tcp, query).await;
        }
        // A page opened as a preview shows the editor's draft.
        let draft = crate::overlays::group_of(path)
            .filter(|_| crate::overlays::is_preview(query))
            .map(|group| e.overlay_draft(&group))
            .unwrap_or_default();
        let served = crate::overlays::file_with(&e.config(), path, &draft);
        return match served {
            crate::overlays::Served::Bytes(status, kind, body) => {
                crate::overlays::respond(&mut tcp, status, kind, &body).await
            }
            crate::overlays::Served::Disk(kind, file) => {
                crate::overlays::respond_disk(&mut tcp, kind, &file, h("range"), h("if-none-match")).await
            }
        };
    }
    let len = match http_body_length(&headers) {
        Ok(len) => len,
        Err(status) => return http_json_response(&mut tcp, status, None, cors_origin, None).await,
    };
    let body = match read_http_body(&mut tcp, buf.split_off(head_end + 4), len, deadline).await {
        Ok(body) => body,
        Err(error) if error.kind() == std::io::ErrorKind::UnexpectedEof => {
            return http_json_response(&mut tcp, 400, None, cors_origin, None).await;
        }
        Err(error) => return Err(error),
    };
    if method == "POST" && path == "/kick/follows" {
        let status = e.kick_follows.receive(e, &headers, &body).await;
        return http_json_response(&mut tcp, status, None, None, None).await;
    }
    if method == "POST" && path == "/sounds/board/play" {
        let (status, answer) = crate::core::sounds::board_press(e, &body);
        return http_json_response(&mut tcp, status, Some(answer), cors_origin, None).await;
    }
    if method == "POST" && path == "/overlays/call" {
        let (status, answer) = crate::overlays::handle_call(e, &body).await;
        return http_json_response(&mut tcp, status, Some(answer), cors_origin, None).await;
    }
    let (status, json) = http_answer(e, method, path, &body, h("x-patreon-signature"));
    http_json_response(&mut tcp, status, json, cors_origin, None).await
}

async fn http_json_response(
    tcp: &mut TcpStream,
    status: u16,
    json: Option<Value>,
    origin: Option<&str>,
    preflight_method: Option<&str>,
) -> std::io::Result<()> {
    let reason = match status {
        200 => "OK",
        204 => "No Content",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        413 => "Content Too Large",
        418 => "I'm a teapot",
        _ => "Internal Server Error",
    };
    use std::fmt::Write as _;
    let body = json.map(|v| crate::model::to_json(&v, false)).unwrap_or_default();
    let mut out = String::with_capacity(256);
    let _ = write!(
        out,
        "HTTP/1.1 {status} {reason}\r\nConnection: close\r\nCache-Control: no-store\r\nVary: Origin\r\nContent-Length: {}\r\n",
        body.len()
    );
    if !body.is_empty() {
        out.push_str("Content-Type: application/json\r\n");
    }
    if let Some(origin) = origin {
        let _ = write!(out, "Access-Control-Allow-Origin: {origin}\r\n");
    }
    if let Some(method) = preflight_method {
        let _ = write!(
            out,
            "Access-Control-Allow-Methods: {method}\r\nAccess-Control-Allow-Headers: Content-Type\r\n"
        );
    }
    out.push_str("\r\n");
    tcp.write_all(out.as_bytes()).await?;
    tcp.write_all(&body).await?;
    tcp.shutdown().await
}

async fn udp_server(e: Rc<Engine>, s: UdpSettings) {
    // All interfaces, like Streamer.bot (devices on the network send these).
    let sock = crate::listen::until_bound(
        async || UdpSocket::bind(("0.0.0.0", s.port)).await,
        |err| {
            let error = crate::error::StreamerzError::udp_server_start(s.port, &err.to_string());
            crate::error::record_active("server.udp", error);
        },
    )
    .await;
    crate::error::clear_active("server.udp");
    crate::say(format!("UDP server on port {}", s.port));
    let mut buf = vec![0u8; 65536];
    loop {
        let Ok((n, _)) = sock.recv_from(&mut buf).await else {
            // An error that stays would come again at once.
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            continue;
        };
        let Ok(req) = serde_json::from_slice::<Value>(&buf[..n]) else {
            continue;
        };
        if req.get("request").and_then(Value::as_str) != Some("DoAction") {
            continue;
        }
        let a = req.get("action").cloned().unwrap_or_default();
        let args = req.get("args").and_then(Value::as_object).cloned().unwrap_or_default();
        if find_action(&e, &a).and_then(|x| e.queue(&x, args)).is_none() {
            crate::error(format!("UDP: no action {a}"));
        }
    }
}

#[cfg(test)]
mod tests {
    // Past the cap a new connection waited in the system's queue with no answer for as long as the
    // overlays' feeds stayed open: every page load and DoAction over HTTP hung.
    #[test]
    fn past_the_http_cap_a_connection_is_told_at_once_the_server_is_busy() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let e = crate::engine::tests::engine(json!({"actions": []}));
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let address = listener.local_addr().unwrap();
            let server = tokio::task::spawn_local(async move { http_accept(&e, listener, 2).await });
            // Two connections that say nothing yet hold both places.
            let _a = tokio::net::TcpStream::connect(address).await.unwrap();
            let _b = tokio::net::TcpStream::connect(address).await.unwrap();
            // Both taken in before the third comes (a third let in would be kept alive, not closed).
            crate::engine::tests::settle().await;
            let mut third = tokio::net::TcpStream::connect(address).await.unwrap();
            third.write_all(b"GET /GetActions HTTP/1.1\r\n\r\n").await.unwrap();
            let mut answer = String::new();
            tokio::time::timeout(std::time::Duration::from_secs(5), third.read_to_string(&mut answer))
                .await
                .expect("an answer, not a wait")
                .unwrap();
            assert!(answer.starts_with("HTTP/1.1 503"), "{answer}");
            server.abort();
        });
    }

    #[test]
    fn external_entities_hide_credentials_and_keep_them_on_round_trip() {
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let e = crate::engine::tests::engine(json!({"actions": []}));
            let secret = "fixture-credential-";
            e.change(|c| {
                c.websockets.enable_auth = true;
                c.websockets.auth_password = format!("{secret}ws");
                c.obs.connections.push(
                    json!({"id":"obs","password":format!("{secret}obs"),"autoConnect":false})
                        .as_object()
                        .unwrap()
                        .clone(),
                );
                c.slobs.connections.push(
                    json!({"id":"slobs","token":format!("{secret}slobs"),"autoConnect":false})
                        .as_object()
                        .unwrap()
                        .clone(),
                );
                c.donations.streamelements_token = format!("{secret}elements");
                c.donations.streamlabs_token = format!("{secret}labs");
                c.donations.kofi_token = format!("{secret}kofi");
                c.donations.patreon_webhook_secret = format!("{secret}patreon");
                c.kick.client_secret = format!("{secret}kick");
                c.kick.relay_secret = format!("{secret}relay");
                c.youtube.client_secret = format!("{secret}youtube");
            });
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let url = format!("ws://{}/", listener.local_addr().unwrap());
            let engine = e.clone();
            let server = tokio::task::spawn_local(async move {
                let (tcp, _) = listener.accept().await.unwrap();
                let settings = engine.config().websockets.clone();
                connection(&engine, &settings, tcp, next_websocket_id()).await.unwrap();
            });
            let (mut socket, _) = crate::http::ws_connect(&url).await.unwrap();
            let hello = socket.next().await.unwrap().unwrap();
            let hello: Value = serde_json::from_str(hello.to_text().unwrap()).unwrap();
            let auth = auth_response(
                &format!("{secret}ws"),
                hello["authentication"]["salt"].as_str().unwrap(),
                hello["authentication"]["challenge"].as_str().unwrap(),
            );
            socket
                .send(Message::Text(
                    json!({"request":"Authenticate","authentication":auth,"id":"auth"})
                        .to_string()
                        .into(),
                ))
                .await
                .unwrap();
            let response = socket.next().await.unwrap().unwrap();
            assert_eq!(
                serde_json::from_str::<Value>(response.to_text().unwrap()).unwrap()["status"],
                "ok"
            );
            let ask = |req: Value| {
                let reply = answer(&e, &req, true).unwrap();
                assert_eq!(reply["status"], "ok", "{reply}");
                assert!(!reply.to_string().contains(secret), "{reply}");
                reply
            };
            for (kind, item_id, key) in [
                ("server_websocket", "", "authPassword"),
                ("obs_connection", "obs", "password"),
                ("slobs_connection", "slobs", "token"),
                ("donations_streamelements", "", "streamelementsToken"),
                ("donations_streamlabs", "", "streamlabsToken"),
                ("donations_donordrive", "", "streamelementsToken"),
                ("account_kick", "", "clientSecret"),
                ("account_kick", "", "relaySecret"),
                ("account_youtube", "", "clientSecret"),
            ] {
                let req = json!({"request":"StreamerzEntityForm","kind":kind,"itemId":item_id});
                socket.send(Message::Text(req.to_string().into())).await.unwrap();
                let response = socket.next().await.unwrap().unwrap();
                let form: Value = serde_json::from_str(response.to_text().unwrap()).unwrap();
                assert_eq!(form["status"], "ok", "{form}");
                assert!(!form.to_string().contains(secret), "{form}");
                assert_eq!(form["item"][key], crate::automation::edits::SECRET_MASK);
                if let Some(field) = form["fields"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|field| field["key"] == key)
                {
                    assert_eq!(field["set"], true);
                    assert_eq!(field["value"], crate::automation::edits::SECRET_MASK);
                }
                let draft = ask(json!({"request":"StreamerzEntityDraft","kind":kind,"itemId":item_id,"changes":[]}));
                assert_eq!(draft["item"][key], form["item"][key]);
                let local = request(&e, &req, false, true).await;
                assert!(local["item"][key].as_str().unwrap().starts_with(secret));
            }
            for (kind, item_id, key) in [
                ("obs_connection", "obs", "password"),
                ("slobs_connection", "slobs", "token"),
            ] {
                let all = ask(json!({"request":"StreamerzGet","what":kind}));
                let saved = ask(json!({"request":"StreamerzGet","what":kind,"itemId":item_id}));
                assert_eq!(all["items"][0], saved["item"]);
                let mut item = saved["item"].clone();
                ask(json!({"request":"StreamerzSave","what":kind,"item":item}));
                item.as_object_mut().unwrap().shift_remove(key);
                ask(json!({"request":"StreamerzSave","what":kind,"item":item}));
                ask(json!({"request":"StreamerzEditEntity","kind":kind,"itemId":item_id,"json":item.to_string()}));
                let req = json!({"request":"StreamerzEntityForm","kind":kind,"itemId":item_id});
                let saved = request(&e, &req, false, true).await;
                assert_eq!(saved["item"][key], format!("{secret}{item_id}"));
                item[key] = "replacement".into();
                ask(json!({"request":"StreamerzSave","what":kind,"item":item}));
                assert_eq!(request(&e, &req, false, true).await["item"][key], "replacement");
            }
            let ws = ask(json!({"request":"StreamerzGet","what":"server_websocket"}));
            let mut item = ws["item"].clone();
            item.as_object_mut().unwrap().shift_remove("authPassword");
            ask(json!({"request":"StreamerzSave","what":"server_websocket","item":item}));
            let form = ask(json!({"request":"StreamerzEntityForm","kind":"server_websocket"}));
            let field = form["fields"]
                .as_array()
                .unwrap()
                .iter()
                .position(|f| f["key"] == "authPassword")
                .unwrap();
            for value in [json!(""), json!(crate::automation::edits::SECRET_MASK), Value::Null] {
                ask(
                    json!({"request":"StreamerzEditEntity","kind":"server_websocket","changes":[{"field":field,"value":value}]}),
                );
                assert_eq!(e.config().websockets.auth_password, format!("{secret}ws"));
            }
            ask(
                json!({"request":"StreamerzEditEntity","kind":"server_websocket","changes":[{"field":field,"value":"replacement"}]}),
            );
            assert_eq!(e.config().websockets.auth_password, "replacement");
            let clear = json!({"request":"StreamerzEditEntity","kind":"server_websocket","changes":[{"field":field,"value":""}]});
            assert_eq!(request(&e, &clear, false, true).await["status"], "ok");
            assert!(e.config().websockets.auth_password.is_empty());
            let edit = json!({"request":"StreamerzEditEntity","kind":"account_kick","json":r#"{"id":"","clientId":"new-client"}"#});
            ask(edit);
            assert_eq!(e.config().kick.client_id, "new-client");
            assert_eq!(e.config().kick.client_secret, format!("{secret}kick"));
            let preview = json!({"request":"StreamerzEntityDraft","kind":"account_kick","changes":[{"field":1,"value":format!("{secret}new")}]});
            assert_eq!(
                ask(preview.clone())["item"]["clientSecret"],
                crate::automation::edits::SECRET_MASK
            );
            assert_eq!(
                request(&e, &preview, false, true).await["item"]["clientSecret"],
                format!("{secret}new")
            );
            assert_eq!(e.config().kick.client_secret, format!("{secret}kick"));
            socket.close(None).await.unwrap();
            server.await.unwrap();
        });
    }

    #[test]
    fn device_login_code_stays_on_the_private_pipe() {
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let e = crate::engine::tests::engine(json!({"actions": []}));
            let wait = tokio::task::spawn_local(std::future::pending::<()>());
            let code = "DEVICE-FIXTURE";
            crate::core::prompts::wait_with(
                "Device login fixture".into(),
                format!("Enter {code}"),
                wait.abort_handle(),
                Some(format!("https://example.test/{code}")),
                Some(code.into()),
            );
            let req = json!({"request":"StreamerzPrompts"});
            let local = request(&e, &req, false, true).await;
            let local = local["prompts"].as_array().unwrap().last().unwrap();
            assert_eq!(local["copy"], code);
            let public = dispatch(&e, &req, false, true, false).await;
            assert!(!public.to_string().contains(code), "{public}");
            let public = public["prompts"].as_array().unwrap().last().unwrap();
            assert_eq!(public["kind"], "wait");
            assert_eq!(public["id"], local["id"]);
            assert!(public["text"].as_str().unwrap().contains("browser"));
            let cancel = json!({"request":"StreamerzAnswerPrompt","promptId":public["id"]});
            assert_eq!(answer(&e, &cancel, true).unwrap()["status"], "ok");
            assert!(wait.await.unwrap_err().is_cancelled());
        });
    }

    #[test]
    fn a_request_takes_little_memory() {
        crate::engine::tests::run(async {
            let e = crate::engine::tests::engine(json!({"actions":[]}));
            let size = std::mem::size_of_val(&dispatch(&e, &json!({}), false, false, false));
            assert!(
                size < 4096,
                "{size} bytes for every request: box the large one in dispatch_request"
            );
        });
    }

    #[test]
    fn studio_pictures_are_private_even_with_forged_window_fields() {
        crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(json!({"actions":[]}));
            let sentinel = "data:image/jpeg;base64,PRIVATE_OBS_SENTINEL";
            for req in [
                json!({"request":"StreamerzFaceView","private_pipe":true,"from":"window"}),
                json!({"request":"StreamerzFaceEditor","op":"open","path":"/etc/hostname","private_pipe":true,"from":"window"}),
                json!({"request":"StreamerzStudioFrame","private_pipe":true,"image":sentinel,"from":"window"}),
                json!({"request":"StreamerzCoreAction","domain":"stream","action":"studio.frame","value":{"request":"StreamerzStudioFrame","image":sentinel}}),
                json!({"request":"StreamerzCoreView","domain":"stream","view":{"request":"StreamerzStudioFrame","image":sentinel}}),
            ] {
                let reply = dispatch(&engine, &req, false, true, false).await;
                assert!(!reply.to_string().contains("PRIVATE_OBS_SENTINEL"));
                if req["request"] == "StreamerzCoreView" {
                    assert!(reply["studio"].is_object());
                } else {
                    assert_eq!(reply["status"], "error");
                }
            }
        });
    }

    /// A picture from a local OBS reaches the window pipe only: never MCP, the WebSocket server or a
    /// later public read, and those can't make Streamerz ask OBS for one either.
    #[test]
    fn a_real_obs_picture_reaches_only_the_window_pipe() {
        // A window closed by another test would close the studio of this one.
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let config: crate::Config = serde_json::from_value(
                json!({"obs": {"connections": [{"id": "c1", "name": "OBS", "host": "127.0.0.1"}]}}),
            )
            .unwrap();
            let engine = crate::engine::Engine::new(std::sync::Arc::new(tokio::sync::watch::channel(config).0), |_| {});
            let obs = Rc::new(crate::ports::fakes::FakeObs::default());
            obs.connected.set(true);
            let sentinel = "data:image/jpeg;base64,UFJJVkFURV9PQlNfU0VOVElORUw=";
            obs.answer("GetSourceScreenshot", json!({"imageData": sentinel}));
            engine.set_obs(obs.clone());
            crate::core::obs_studio::visible(true);
            crate::core::obs_studio::test_snapshot("c1", json!({"items": []}));
            let frame = crate::core::obs_studio::test_frame_request("c1");
            let public = [
                frame.clone(),
                json!({"request": "StreamerzStudioFrame", "from": "mcp", "connectionId": "c1"}),
                json!({"request": "StreamerzCoreAction", "domain": "stream", "action": "studio.frame", "value": frame}),
                json!({"request": "StreamerzCoreView", "domain": "stream"}),
                json!({"request": "StreamerzCoreView", "domain": "stream", "peek": true}),
            ];
            for req in &public {
                let reply = dispatch(&engine, req, false, true, false).await;
                assert!(!reply.to_string().contains("UFJJVkFURV9PQlNfU0VOVElORUw"), "{req}");
            }
            assert!(obs.requests("GetSourceScreenshot").is_empty());
            // The window asks: the picture comes back on its own pipe, once.
            let reply = dispatch(&engine, &frame, false, true, true).await;
            assert_eq!(reply["image"], sentinel);
            assert_eq!(obs.requests("GetSourceScreenshot").len(), 1);
            // MCP's tool asks for the same frame: refused before OBS is asked.
            let mcp = json!({"request": "StreamerzStudioFrame", "from": "mcp", "connectionId": "c1",
                "generation": frame["generation"], "canvasId": "main", "sceneId": frame["sceneId"]});
            assert_eq!(dispatch(&engine, &mcp, false, true, true).await["status"], "error");
            for req in &public {
                let reply = dispatch(&engine, req, false, true, false).await;
                assert!(!reply.to_string().contains("UFJJVkFURV9PQlNfU0VOVElORUw"), "{req}");
            }
            assert_eq!(obs.requests("GetSourceScreenshot").len(), 1);
            crate::core::obs_studio::visible(false);
        });
    }

    /// The drawn view asks for one layer's picture at its own pace, and none for a layer set to off;
    /// the raw feed's size follows the quality picked.
    #[test]
    fn a_layer_picture_follows_its_own_rate_and_the_feed_its_quality() {
        // A window closed by another test would close the studio of this one.
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let config: crate::Config = serde_json::from_value(
                json!({"obs": {"connections": [{"id": "c1", "name": "OBS", "host": "127.0.0.1"}]}}),
            )
            .unwrap();
            let engine = crate::engine::Engine::new(std::sync::Arc::new(tokio::sync::watch::channel(config).0), |_| {});
            let obs = Rc::new(crate::ports::fakes::FakeObs::default());
            obs.connected.set(true);
            obs.answer(
                "GetSourceScreenshot",
                json!({"imageData": "data:image/jpeg;base64,AA=="}),
            );
            engine.set_obs(obs.clone());
            crate::core::obs_studio::visible(true);
            crate::core::obs_studio::test_snapshot(
                "c1",
                json!({"items": [{"id": 1, "name": "Cam", "category": "camera", "visible": true,
                    "sourceWidth": 1280, "sourceHeight": 720}]}),
            );
            let mut cam = crate::core::obs_studio::test_frame_request("c1");
            cam["source"] = "Cam".into();
            let reply = dispatch(&engine, &cam, false, true, true).await;
            assert_eq!(reply["source"], "Cam");
            let asked = obs.requests("GetSourceScreenshot");
            assert_eq!(asked[0]["sourceName"], "Cam");
            assert_eq!(
                (asked[0]["imageWidth"].clone(), asked[0]["imageHeight"].clone()),
                (json!(320), json!(180))
            );
            // A layer that isn't on the scene shown gets nothing from OBS.
            let mut gone = cam.clone();
            gone["source"] = "Elsewhere".into();
            assert_eq!(dispatch(&engine, &gone, false, true, true).await["skipped"], true);
            let set = |value: Value| {
                json!({"request": "StreamerzCoreAction", "domain": "stream", "action": "studio.preview",
                    "itemId": "", "value": value, "id": "p"})
            };
            assert_eq!(
                dispatch(
                    &engine,
                    &set(json!({"layer": "Cam", "fps": 0, "connectionId": "c1", "requestId": "a"})),
                    false,
                    true,
                    true
                )
                .await["preview"]["layers"]["Cam"],
                0
            );
            assert_eq!(dispatch(&engine, &cam, false, true, true).await["off"], true);
            assert_eq!(obs.requests("GetSourceScreenshot").len(), 1);
            // The raw feed at low quality is never larger than 640 px.
            dispatch(
                &engine,
                &set(json!({"quality": 0, "connectionId": "c1", "requestId": "b"})),
                false,
                true,
                true,
            )
            .await;
            let mut feed = crate::core::obs_studio::test_frame_request("c1");
            feed["maxEdge"] = 4000.into();
            dispatch(&engine, &feed, false, true, true).await;
            let asked = obs.requests("GetSourceScreenshot");
            assert_eq!(asked[1]["sourceName"], "Game");
            assert_eq!(asked[1]["imageWidth"], 640);
            assert_eq!(asked[1]["imageCompressionQuality"], 50);
            let view = &engine.config().window.studio_view;
            assert_eq!(
                (view.quality, view.layers.get("Cam").copied()),
                (0, Some(crate::LayerRate::Fps(0)))
            );
            crate::core::obs_studio::visible(false);
        });
    }

    #[test]
    fn broadcaster_lists_reader_state_independently_of_saved_identity() {
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let e = crate::engine::tests::engine(json!({"actions": []}));
            e.dev_mode();
            e.change(|c| {
                c.twitch.broadcaster = Some(crate::twitch::TwitchAccount {
                    user_id: "1".into(),
                    login: "saved".into(),
                    display_name: "Saved".into(),
                    token: Default::default(),
                });
                c.youtube.broadcaster = Some(crate::youtube::YouTubeAccount {
                    channel_id: "UC2".into(),
                    handle: "@yt".into(),
                    name: "YouTube fixture".into(),
                    token: Default::default(),
                });
                c.kick.broadcaster = Some(crate::kick::KickAccount {
                    user_id: 3,
                    username: "kick_fixture".into(),
                    token: Default::default(),
                });
            });
            e.simulate_chat_connection("youtube", Some(true));
            e.simulate_chat_connection("kick", Some(true));
            let req = json!({"request":"GetBroadcaster"});
            let reply = answer(&e, &req, false).unwrap();
            assert_eq!(reply["connected"], json!(["youtube", "kick"]));
            assert_eq!(reply["disconnected"], json!(["twitch"]));
            assert_eq!(
                reply["platforms"]["twitch"],
                json!({"id":"1","userName":"saved","user":"Saved"})
            );
            assert_eq!(reply["platforms"]["youtube"]["id"], "UC2");
            assert_eq!(reply["platforms"]["kick"]["id"], "3");
            assert!(reply["platforms"]
                .as_object()
                .unwrap()
                .values()
                .all(|p| p.get("token").is_none()));
            e.change(|c| c.kick.broadcaster = None);
            let reply = answer(&e, &req, false).unwrap();
            assert_eq!(reply["connected"], json!(["youtube", "kick"]));
            assert!(reply["platforms"]["kick"].is_null());
        });
    }

    #[test]
    fn do_action_distinguishes_disabled_and_missing_actions() {
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let e = crate::engine::tests::engine(json!({"actions":[{"id":"off","name":"Off","enabled":false}]}));
            let call = |action: Value| answer(&e, &json!({"request":"DoAction","action":action}), true).unwrap();
            for action in [json!({"name":"Off"}), json!({"id":"off"})] {
                let reply = call(action.clone());
                assert_eq!(reply["status"], "error");
                assert!(reply["error"].as_str().unwrap().contains("is disabled"));
                let body = json!({"action": action}).to_string();
                let (status, response) = http_answer(&e, "POST", "/DoAction", body.as_bytes(), None);
                assert_eq!(status, 400);
                assert_eq!(response.unwrap()["error"], "action is disabled");
            }
            assert!(call(json!({"name":"Missing"}))["error"]
                .as_str()
                .unwrap()
                .contains("was not found"));
        });
    }

    #[test]
    fn overlay_publish_says_when_a_topic_was_not_sent() {
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let e = crate::engine::tests::engine(json!({"actions": []}));
            let publish = |topic: String| {
                answer(
                    &e,
                    &json!({"request": "StreamerzOverlayPublish", "topic": topic, "value": 1}),
                    true,
                )
                .unwrap()
            };
            assert_eq!(publish("x".repeat(101))["status"], "error");
            let mut n = 0;
            while publish(format!("t{n}"))["status"] == "ok" {
                n += 1;
                assert!(n <= 1000, "the topic limit never stops a publish");
            }
            let full = publish(format!("t{n}"));
            assert!(
                full["error"].as_str().unwrap().contains("Too many overlay topics"),
                "{full}"
            );
            // A topic already known still goes out.
            assert_eq!(publish("t0".into())["status"], "ok");
        });
    }

    #[test]
    fn automation_warnings_refuse_a_code_past_32_bits_and_plugins_report_failures() {
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let e = crate::engine::tests::engine(json!({"actions": []}));
            let ask = |req: Value| answer(&e, &req, true).unwrap();
            let warnings =
                |code: Value| ask(json!({"request": "StreamerzAutomationWarnings", "kind": "trigger", "code": code}));
            // 4294967397 is 101 (Twitch Follow) past 32 bits: refused, not read as 101.
            for code in [json!(4294967397_u64), json!(-1), json!("101")] {
                let reply = warnings(code.clone());
                assert_eq!(reply["status"], "error", "{code}: {reply}");
                assert!(reply["error"].as_str().unwrap().contains("32-bit"), "{reply}");
            }
            assert_eq!(warnings(json!(101))["status"], "ok");
            assert_eq!(warnings(Value::Null)["status"], "ok");
            for (code, connection) in [(json!(101), ""), (Value::Null, "obs-1")] {
                let reply = ask(json!({"request":"StreamerzAutomationWarnings","code":code,"connectionId":connection}));
                assert_eq!(reply["status"], "error");
                assert!(reply["error"].as_str().unwrap().contains("kind is required"));
            }
            assert_eq!(
                ask(json!({"request":"StreamerzAutomationWarnings","kind":"","code":null,"connectionId":""}))["status"],
                "ok"
            );

            let plugin = |id: &str, on: bool| ask(json!({"request": "StreamerzPluginEnable", "plugin": id, "on": on}));
            for on in [true, false] {
                assert_eq!(plugin("mistyped-plugin", on)["status"], "error");
            }
            assert!(!e.config().plugins.contains_key("mistyped-plugin"));
        });
    }

    #[test]
    fn form_refusals_do_not_depend_on_words_in_english() {
        for msg in [
            "That name is already taken.",
            "Escolha outro nome.",
            "No connection name.",
        ] {
            let response = refused(&json!("form"), msg);
            assert_eq!(response["errorInfo"]["code"], "validation");
            assert_eq!(response["error"], msg);
            assert_ne!(response["errorInfo"]["unexpected"], true);
        }
    }

    #[test]
    fn action_save_validates_nested_type_codes_and_fills_ids() {
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let e = crate::engine::tests::engine(json!({"actions": []}));
            let save = |item| {
                answer(
                    &e,
                    &json!({"request":"StreamerzSave","what":"action","item":item}),
                    true,
                )
                .unwrap()
            };
            for (item, message) in [
                (json!({"triggers":[{"type":999999}]}), "unknown trigger type 999999"),
                (
                    json!({"subActions":[{"type":99900,"subActions":[{"type":999999}]}]}),
                    "unknown sub-action type 999999",
                ),
            ] {
                let reply = save(item);
                assert_eq!(reply["status"], "error");
                assert!(reply["error"].as_str().unwrap().contains(message), "{reply}");
            }
            assert!(e.config().actions.actions.is_empty());
            let reply = save(
                json!({"name":"Valid","triggers":[{"type":101}],"subActions":[{"type":99900,"subActions":[{"type":1020,"id":"kept"}]}]}),
            );
            assert_eq!(reply["status"], "ok", "{reply}");
            let config = e.config();
            let action = &config.actions.actions[0];
            assert_eq!(reply["saved"], action.id);
            assert!(!action.id.is_empty());
            assert!(action.enabled);
            assert_eq!(action.queue.as_deref(), Some(crate::engine::DEFAULT_QUEUE));
            let group = &action.sub_actions[0];
            assert_ne!(action.triggers[0]["id"], group["id"]);
            assert!(action.triggers[0]["id"].as_str().is_some_and(|id| !id.is_empty()));
            assert!(group["id"].as_str().is_some_and(|id| !id.is_empty()));
            assert_eq!(group["subActions"][0]["id"], "kept");
            assert_eq!(group["subActions"][0]["parentId"], group["id"]);
            drop(config);
            assert_eq!(save(json!({"enabled":false}))["status"], "ok");
            assert!(!e.config().actions.actions[1].enabled);
        });
    }

    #[test]
    fn raw_timer_save_uses_interval_and_link_validation() {
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let e = crate::engine::tests::engine(json!({"actions":[{"id":"a","name":"Action"}]}));
            let save = |item| answer(&e, &json!({"request":"StreamerzSave","what":"timer","item":item}), true).unwrap();
            for item in [
                json!({"enabled":false,"interval":0}),
                json!({"enabled":false,"interval":30,"randomInterval":true,"upperInterval":10}),
                json!({"enabled":true,"interval":30}),
                json!({"enabled":true,"interval":30,"_linkedActions":["missing"]}),
            ] {
                assert_eq!(save(item)["status"], "error");
                assert!(e.config().timers.is_empty());
            }
            let reply = save(json!({"id":"t","enabled":true,"interval":30,"_linkedActions":["a"],"counter":5}));
            assert_eq!(reply["saved"], "t", "{reply}");
            assert_eq!(e.config().actions.actions[0].triggers[0]["timerId"], "t");
            assert_eq!(
                save(json!({"id":"t","enabled":true,"interval":35,"counter":0}))["saved"],
                "t"
            );
            assert_eq!(e.config().timers[0]["counter"], 5);
        });
    }

    #[test]
    fn rejected_import_and_group_operations_report_the_specific_cause() {
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let e = crate::engine::tests::engine(json!({"actions": [],"groups":["One","Two"]}));
            e.change(|c| {
                c.action_groups.insert("Overlay".into(), json!({}));
            });
            let ask = |req: Value| answer(&e, &req, true).unwrap();
            let reply = ask(json!({"request":"StreamerzActionImport","export":{"data":{"actions":[
                {"name":"First","subActions":[{"type":6,"command":"fixture-a"}]},
                {"name":"Second","subActions":[{"type":6,"command":"fixture-b"}]}
            ]}}}));
            assert_eq!(reply["status"], "error");
            for program in ["fixture-a", "fixture-b"] {
                assert!(reply["error"].as_str().unwrap().contains(program));
            }
            assert!(e.config().actions.actions.is_empty());
            for (op, group, name, expected) in [
                ("create", " ", "", "group name is required"),
                ("create", "One", "", "group already exists"),
                ("rename", "Missing", "Other", "group not found"),
                ("rename", "One", " ", "new group name is required"),
                ("rename", "One", "One", "new group name is the same as the current name"),
                ("rename", "One", "Two", "new group name is already in use"),
                ("delete", "Overlay", "", "overlay_delete"),
            ] {
                let reply =
                    ask(json!({"request":"StreamerzManageActionGroup","operation":op,"group":group,"name":name}));
                assert_eq!(reply["status"], "error", "{reply}");
                assert!(reply["error"].as_str().unwrap().contains(expected), "{reply}");
            }
        });
    }

    #[test]
    fn http_cors_echoes_allowed_origins_and_refuses_untrusted_preflights() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let e = crate::engine::tests::engine(json!({"actions": []}));
            e.change(|c| c.websockets.allowed_origins = "https://overlays.example.test".into());
            async fn send(e: &Rc<Engine>, raw: &str) -> String {
                let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
                let mut client = TcpStream::connect(listener.local_addr().unwrap()).await.unwrap();
                let (server, _) = listener.accept().await.unwrap();
                client.write_all(raw.as_bytes()).await.unwrap();
                http_one(e, server).await.unwrap();
                let mut reply = String::new();
                client.read_to_string(&mut reply).await.unwrap();
                reply
            }
            let credits = send(&e, "GET /GetCredits HTTP/1.1\r\nOrigin: null\r\n\r\n").await;
            assert!(credits.starts_with("HTTP/1.1 200 "));
            assert!(credits.contains("Access-Control-Allow-Origin: null\r\n"));
            let local = send(&e, "GET /GetActions HTTP/1.1\r\nOrigin: http://127.0.0.1:3000\r\n\r\n").await;
            assert!(local.contains("Access-Control-Allow-Origin: http://127.0.0.1:3000\r\n"));
            for path in ["/overlays/call", "/DoAction"] {
                let preflight = |origin| {
                    format!("OPTIONS {path} HTTP/1.1\r\nOrigin: {origin}\r\nAccess-Control-Request-Method: POST\r\nAccess-Control-Request-Headers: content-type\r\n\r\n")
                };
                let allowed = send(&e, &preflight("https://overlays.example.test")).await;
                assert!(allowed.starts_with("HTTP/1.1 204 "));
                assert!(allowed.contains("Access-Control-Allow-Origin: https://overlays.example.test\r\n"));
                assert!(allowed.contains("Access-Control-Allow-Methods: POST\r\n"));
                assert!(allowed.contains("Access-Control-Allow-Headers: Content-Type\r\n"));
                let refused = send(&e, &preflight("https://other.example.test")).await;
                assert!(refused.starts_with("HTTP/1.1 403 "));
                assert!(!refused.contains("Access-Control-Allow-Origin"));
                if path == "/DoAction" {
                    let opaque = send(&e, &preflight("null")).await;
                    assert!(opaque.starts_with("HTTP/1.1 403 "));
                    assert!(!opaque.contains("Access-Control-Allow-Origin"));
                }
            }
            let post = send(
                &e,
                "POST /DoAction HTTP/1.1\r\nOrigin: https://overlays.example.test\r\nContent-Length: 2\r\n\r\n{}",
            )
            .await;
            assert!(post.starts_with("HTTP/1.1 400 "));
            assert!(post.contains("Access-Control-Allow-Origin: https://overlays.example.test\r\n"));
            let app = send(&e, "GET /GetActions HTTP/1.1\r\n\r\n").await;
            assert!(app.starts_with("HTTP/1.1 200 "));
            assert!(!app.contains("Access-Control-Allow-Origin"));
        });
    }

    #[test]
    fn authoring_rejects_entities_without_a_config_list() {
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let e = crate::engine::tests::engine(json!({"actions": []}));
            for (operation, entity) in [("StreamerzSave", "quote"), ("StreamerzDelete", "user_group")] {
                let request = json!({"request": operation, "id": "edit", "what": entity,
                    "item": {"id": "sample"}, "itemId": "sample"});
                let reply = answer(&e, &request, true).unwrap();
                assert_eq!(reply["id"], "edit");
                assert_eq!(reply["status"], "error");
                assert!(reply["error"].as_str().unwrap().starts_with("what: one of "));
            }
        });
    }

    #[test]
    fn editing_and_deleting_stream_apps_closes_the_old_socket() {
        use tokio::io::{AsyncBufReadExt, BufReader};

        async fn receive_upgrade(listener: &TcpListener) -> BufReader<TcpStream> {
            let mut socket = BufReader::new(listener.accept().await.unwrap().0);
            let mut line = String::new();
            assert_ne!(socket.read_line(&mut line).await.unwrap(), 0);
            assert!(line.starts_with("GET "), "{line}");
            loop {
                line.clear();
                assert_ne!(socket.read_line(&mut line).await.unwrap(), 0);
                if line == "\r\n" {
                    return socket;
                }
            }
        }

        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            for kind in ["obs_connection", "slobs_connection"] {
                tokio::time::timeout(Duration::from_secs(3), async {
                    let original = TcpListener::bind("127.0.0.1:0").await.unwrap();
                    let edited = TcpListener::bind("127.0.0.1:0").await.unwrap();
                    let e = crate::engine::tests::engine(json!({"actions": []}));
                    let save = |listener: &TcpListener| {
                        let request = json!({"request": "StreamerzSave", "what": kind, "item": {
                            "id": "local", "name": "Local", "host": "127.0.0.1",
                            "port": listener.local_addr().unwrap().port(), "autoConnect": false,
                            "reconnect": true, "reconnectOnDisconnect": true
                        }});
                        assert_eq!(authoring_for(&e, &request, false).unwrap()["saved"], "local");
                    };
                    save(&original);
                    assert!(e.obs().is_none(), "saving settings does not start an OBS runner");
                    crate::core::connections::apply(&e, kind, "local", "connect").unwrap();
                    let mut old_socket = receive_upgrade(&original).await;
                    save(&edited);
                    // Closed by the edit itself, before the new socket is even taken.
                    assert_eq!(
                        old_socket.read(&mut [0]).await.unwrap(),
                        0,
                        "the old socket remains open"
                    );
                    let mut new_socket = receive_upgrade(&edited).await;

                    authoring_for(
                        &e,
                        &json!({"request": "StreamerzDelete", "what": kind, "itemId": "local"}),
                        false,
                    )
                    .unwrap();
                    assert_eq!(
                        new_socket.read(&mut [0]).await.unwrap(),
                        0,
                        "the deleted socket remains open"
                    );
                })
                .await
                .unwrap_or_else(|_| panic!("{kind} did not apply its settings to the running connection"));
            }
        });
    }

    #[test]
    fn http_body_uses_the_declared_length_and_requires_a_complete_read() {
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let deadline = tokio::time::Instant::now() + Duration::from_secs(1);
            let body = br#"{"action":{"name":"Example"}}"#;
            let length = body.len().to_string();
            assert_eq!(http_body_length(&[("content-length", &length)]), Ok(body.len()));
            assert_eq!(
                http_body_length(&[("Content-Length", &(MAX_HTTP_BODY_BYTES + 1).to_string())]),
                Err(413)
            );
            assert_eq!(http_body_length(&[("Transfer-Encoding", "chunked")]), Err(400));
            assert_eq!(http_body_length(&[("Content-Length", "abc")]), Err(400));

            let mut rest = &body[10..];
            let received = read_http_body(&mut rest, body[..10].to_vec(), body.len(), deadline)
                .await
                .unwrap();
            assert_eq!(
                serde_json::from_slice::<Value>(&received).unwrap()["action"]["name"],
                "Example"
            );
            let mut eof = &[][..];
            let read_ahead = [body.as_slice(), b"next"].concat();
            assert_eq!(
                read_http_body(&mut eof, read_ahead, body.len(), deadline)
                    .await
                    .unwrap(),
                body
            );
            assert_eq!(
                read_http_body(&mut eof, body[..10].to_vec(), body.len(), deadline)
                    .await
                    .unwrap_err()
                    .kind(),
                std::io::ErrorKind::UnexpectedEof
            );
        });
    }

    #[test]
    fn websocket_handshakes_apply_the_same_limits_to_the_api_and_bridge() {
        use tokio_tungstenite::tungstenite::client::IntoClientRequest;

        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap();
        runtime.block_on(async {
            for (path, bridge) in [("/", false), (crate::tiktok_bridge::PATH, true)] {
                let (client, server) = tokio::io::duplex(1024);
                let mut request = format!("ws://localhost{path}").into_client_request().unwrap();
                if bridge {
                    let origin = format!("chrome-extension://{}", crate::tiktok_bridge::EXTENSION_ID);
                    request.headers_mut().insert("origin", origin.parse().unwrap());
                }
                let (accepted, connected) = tokio::join!(
                    accept(server, "/".into(), String::new(), true, false),
                    tokio_tungstenite::client_async(request, client),
                );
                connected.unwrap();
                let (socket, is_bridge) = accepted.unwrap();
                assert_eq!(is_bridge == WebSocketRoute::TikTok, bridge);
                let config = socket.get_config();
                assert_eq!(config.read_buffer_size, 4 << 10);
                assert_eq!(config.max_frame_size, Some(16 << 20));
                assert_eq!(config.max_message_size, config.max_frame_size);
            }
        });
    }

    #[test]
    fn websocket_overload_closes_during_a_blocked_write_or_async_request() {
        use futures_util::poll;
        use tokio_tungstenite::{tungstenite::protocol::Role, WebSocketStream};

        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            for waiting_for_request in [false, true] {
                let engine = crate::engine::tests::engine(json!({"actions": []}));
                let (client, server) = tokio::io::duplex(4096);
                let mut client = WebSocketStream::from_raw_socket(client, Role::Client, None).await;
                let server = WebSocketStream::from_raw_socket(server, Role::Server, None).await;
                let settings = WsSettings::default();
                let mut server = std::pin::pin!(serve_api(
                    &engine,
                    &settings,
                    server,
                    next_websocket_id(),
                    WebSocketRoute::Api,
                    true,
                ));
                assert!(poll!(&mut server).is_pending());
                assert!(client.next().await.unwrap().unwrap().is_text());
                client
                    .send(Message::text(
                        r#"{"request":"Subscribe","events":{"General":["Custom"]}}"#,
                    ))
                    .await
                    .unwrap();
                assert!(poll!(&mut server).is_pending());
                assert!(client.next().await.unwrap().unwrap().is_text());
                assert!(engine.listening("General", "Custom"));

                if waiting_for_request {
                    client
                        .send(Message::text(
                            r#"{"request":"StreamerzRunSubaction","item":{"type":1002,"value":60000}}"#,
                        ))
                        .await
                        .unwrap();
                } else {
                    engine.emit("General", "Custom", || json!("first".repeat(2048)));
                }
                assert!(poll!(&mut server).is_pending());

                let value = "a".repeat(1 << 20);
                for _ in 0..8 {
                    engine.emit("General", "Custom", || json!(&value));
                }
                assert!(
                    !engine.listening("General", "Custom"),
                    "overflow prunes the listener at enqueue"
                );
                tokio::time::timeout(Duration::from_secs(2), server)
                    .await
                    .unwrap()
                    .unwrap();
                if waiting_for_request {
                    assert!(
                        matches!(client.next().await, Some(Ok(Message::Close(Some(frame)))) if frame.code == CloseCode::Again)
                    );
                }
            }
        });
    }

    #[test]
    fn websocket_subscriptions_are_removed_when_the_connection_is_dropped() {
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let e = crate::engine::tests::engine(json!({"actions": []}));
            let id = next_websocket_id();
            assert_ne!(id, next_websocket_id());
            let subscription = Subscription(&e, id);
            let mut subs = events::Subs::new();
            events::update(&mut subs, &json!({"General": ["Custom"]}), true);
            let queue = Rc::new(events::EventQueue::default());
            e.listen_external(id, &subs, &queue);
            e.emit("General", "Custom", || json!({"sequence": 0}));
            let event = tokio::time::timeout(Duration::from_secs(1), queue.front())
                .await
                .unwrap();
            let event: Value = serde_json::from_str(&event).unwrap();
            assert_eq!(event["event"], json!({"source": "General", "type": "Custom"}));
            assert_eq!(event["data"]["sequence"], 0);
            drop(subscription);
            assert!(!e.listening("General", "Custom"));
        });
    }

    #[test]
    fn optional_auth_protects_core_requests_and_allows_compatibility_reads() {
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let e = crate::engine::tests::engine(json!({"actions": []}));
            e.change(|c| c.websockets.enable_auth = true);
            let req = json!({"request": "StreamerzEntitySchema", "id": "core", "kind": "timer"});
            let denied = request(&e, &req, true, false).await;
            assert_eq!(denied["id"], "core");
            assert_eq!(denied["status"], "error");
            let schema = request(&e, &req, true, true).await;
            assert_eq!(schema["status"], "ok");
            assert_eq!(schema["kind"], "timer");
            let compatible = request(&e, &json!({"request": "GetActions", "id": "actions"}), true, false).await;
            assert_eq!(
                compatible,
                json!({"id": "actions", "count": 0, "actions": [], "status": "ok"})
            );
        });
    }

    #[test]
    fn an_answer_keeps_the_requests_id() {
        let answer = ok(&json!("r7"), json!({"id": 3, "durationMs": 10}));
        assert_eq!(answer, json!({"id": "r7", "durationMs": 10, "status": "ok"}));
        assert_eq!(
            answer.as_object().unwrap().keys().next().map(String::as_str),
            Some("id")
        );
    }

    #[test]
    fn a_raw_platform_call_goes_through_the_running_client_in_dev_mode_only() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(serde_json::json!({"actions": []}));
            let fakes = crate::scenario::fakes::install(
                &engine,
                &serde_json::json!({"twitch": {"GET streams": {"data": [{"type": "live"}]}},
                    "kick": {"GET /channels?slug=me": {"data": [{"slug": "me"}]}}}),
                None,
            );
            let twitch = serde_json::json!({"request": "StreamerzPlatformApi", "id": "1", "platform": "twitch",
                "path": "streams", "query": {"user_id": "{broadcaster_id}"}});
            let refused = super::request(&engine, &twitch, false, true).await;
            assert_eq!(
                refused["status"], "error",
                "a normal instance has no raw calls: {refused}"
            );
            assert!(fakes.calls.borrow().is_empty());
            let answer = super::platform_api(&engine, &twitch).await.unwrap();
            assert_eq!(answer["data"][0]["type"], "live");
            assert_eq!(
                fakes.calls.borrow()[0]["query"]["user_id"],
                "{broadcaster_id}",
                "the client fills in the channel"
            );
            let kick = serde_json::json!({"platform": "kick", "path": "/channels", "query": {"slug": "me"}});
            assert_eq!(
                super::platform_api(&engine, &kick).await.unwrap()["data"][0]["slug"],
                "me"
            );
            for bad in [
                serde_json::json!({"platform": "myspace", "path": "x"}),
                serde_json::json!({"platform": "kick", "path": "x", "method": "TRACE"}),
            ] {
                assert!(super::platform_api(&engine, &bad).await.is_err(), "{bad}");
            }
            crate::scenario::fakes::uninstall();
        });
    }

    #[test]
    fn overlay_setup_waits_for_bind_and_reports_an_already_failed_listener() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            super::HTTP_READINESS.with_borrow_mut(|state| *state = Default::default());
            crate::core::status::clear_failure("http");
            let mut settings = crate::Config::default().http;
            settings.auto_start = false;
            let waiting = super::wait_for_http(&settings);
            let bound = super::HttpBound::new(&settings.address, settings.port);
            assert!(waiting.await.unwrap().is_ok());
            settings.auto_start = true;
            assert!(super::wait_for_http(&settings).await.unwrap().is_ok());
            drop(bound);
            crate::core::status::record_failure("http", crate::core::status::Failure::Bind);
            assert!(super::wait_for_http(&settings).await.unwrap().is_err());
            crate::core::status::clear_failure("http");
            super::HTTP_READINESS.with_borrow_mut(|state| *state = Default::default());
        });
    }

    #[test]
    fn disabled_http_and_udp_edits_keep_the_existing_websocket_session() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let port = std::net::TcpListener::bind("127.0.0.1:0")
                .unwrap()
                .local_addr()
                .unwrap()
                .port();
            let engine = crate::engine::tests::engine(json!({"actions":[]}));
            engine.change(|config| config.websockets.port = port);
            tokio::task::spawn_local(run(engine.clone()));
            let url = format!("ws://127.0.0.1:{port}/");
            let mut socket = tokio::time::timeout(std::time::Duration::from_secs(2), async {
                loop {
                    if let Ok((socket, _)) = crate::http::ws_connect(&url).await {
                        break socket;
                    }
                    tokio::time::sleep(std::time::Duration::from_millis(10)).await;
                }
            })
            .await
            .unwrap();
            assert!(matches!(socket.next().await, Some(Ok(Message::Text(_)))));
            for which in 0..2 {
                engine.change(|config| {
                    if which == 0 {
                        config.http.port += 1;
                    } else {
                        config.udp.port += 1;
                    }
                });
                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                socket
                    .send(Message::Text(
                        json!({"request":"GetInfo","id":which}).to_string().into(),
                    ))
                    .await
                    .unwrap();
                let reply = tokio::time::timeout(std::time::Duration::from_secs(2), socket.next())
                    .await
                    .unwrap()
                    .unwrap()
                    .unwrap();
                let reply: Value = serde_json::from_str(reply.to_text().unwrap()).unwrap();
                assert_eq!(reply["status"], "ok");
                assert_eq!(reply["id"], which);
            }
        });
    }

    #[test]
    fn moderation_form_round_trip_rejects_changed_channel() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(serde_json::json!({"actions": []}));
            let fakes = crate::scenario::fakes::install(&engine, &serde_json::json!({"twitch": {}}), None);
            let form = super::answer(
                &engine,
                &serde_json::json!({"request":"StreamerzEntityForm", "kind":"moderation_twitch_ban"}),
                true,
            )
            .unwrap();
            assert_eq!(form["status"], "ok");
            let kind = form["kind"].as_str().unwrap();
            let edit = serde_json::json!({"request":"StreamerzEditEntity", "kind":kind, "changes":[{"field":0, "value":"viewer"}, {"field":1, "value":"60"}]});
            engine.change(|c| c.twitch.channel = "another-channel".into());
            let reply = super::answer(&engine, &edit, true).unwrap();
            assert_eq!(reply["status"], "error");
            assert!(fakes.calls.borrow().is_empty());
            crate::scenario::fakes::uninstall();
        });
    }

    #[test]
    fn core_entity_validation_is_atomic_and_preserves_imported_fields() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(serde_json::json!({"actions": []}));
            let original = serde_json::json!({"id":"cmd","name":"Before","enabled":true,"command":"!test","sources":8,"globalCooldown":0,"unknown":{"keep":true}});
            let save = super::answer(
                &engine,
                &serde_json::json!({"request":"StreamerzSave","what":"command","item":original}),
                true,
            )
            .unwrap();
            assert_eq!(save["status"], "ok");
            let form = super::answer(
                &engine,
                &serde_json::json!({"request":"StreamerzEntityForm","kind":"command","itemId":"cmd"}),
                true,
            )
            .unwrap();
            let fields = form["fields"].as_array().unwrap();
            let index = |key| fields.iter().position(|field| field["key"] == key).unwrap();
            let bad = super::answer(&engine, &serde_json::json!({"request":"StreamerzEditEntity","kind":"command","itemId":"cmd","changes":[{"field":index("name"),"value":"After"},{"field":index("globalCooldown"),"value":"bad"}]}), true).unwrap();
            assert_eq!(bad["status"], "error");
            assert_eq!(engine.config().commands[0]["name"], "Before");
            let good = super::answer(&engine, &serde_json::json!({"request":"StreamerzEditEntity","kind":"command","itemId":"cmd","changes":[{"field":index("name"),"value":"After"},{"field":index("globalCooldown"),"value":"10"},{"field":index("sources"),"value":true}]}), true).unwrap();
            assert_eq!(good["saved"], "cmd");
            assert_eq!(engine.config().commands.len(), 1);
            assert_eq!(engine.config().commands[0]["unknown"], original["unknown"]);
            assert_eq!(engine.config().commands[0]["sources"], 9);
            let toggle = super::answer(
                &engine,
                &serde_json::json!({"request":"StreamerzToggleEntity","kind":"command","itemId":"cmd"}),
                true,
            )
            .unwrap();
            assert_eq!(toggle["status"], "ok");
            assert_eq!(engine.config().commands[0]["enabled"], false);
            engine.change(|config| config.websockets.enable_auth = true);
            for request in [
                "StreamerzEntityForm",
                "StreamerzEditEntity",
                "StreamerzToggleEntity",
                "StreamerzCoreRead",
                "StreamerzCoreView",
            ] {
                let result = super::answer(
                    &engine,
                    &serde_json::json!({"request":request,"kind":"command","itemId":"cmd","domain":"commands"}),
                    false,
                )
                .unwrap();
                assert_eq!(result["status"], "error", "{request}");
            }
            assert_eq!(engine.config().commands[0]["enabled"], false);
        });
    }

    use super::*;

    #[test]
    fn tiktok_state_and_event_injection_use_the_real_handler() {
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let e = crate::engine::tests::engine(json!({"actions": []}));
            let inject = json!({"request": "InjectTikTokEvent", "event": "streamPaused", "data": {}});
            assert!(answer(&e, &inject, true).is_none());
            e.dev_mode();
            e.change(|c| c.window.chat.save_history = true);
            e.simulate_chat_connection("tiktok", Some(true));
            assert_eq!(answer(&e, &inject, true).unwrap()["status"], "ok");
            let state = answer(&e, &json!({"request": "StreamerzTikTokState"}), true).unwrap();
            assert_eq!(state["stream"]["isPaused"], true);
            assert_eq!(state["stream"]["isLive"], true);
            assert_eq!(
                answer(
                    &e,
                    &json!({"request": "InjectTikTokEvent", "event": "missing", "data": {}}),
                    true
                )
                .unwrap()["status"],
                "error"
            );
            assert_eq!(
                answer(
                    &e,
                    &json!({"request": "InjectTikTokEvent", "event": "chat", "data": []}),
                    true
                )
                .unwrap()["status"],
                "error"
            );
            let retry = json!({"request": "StreamerzTikTokBridge", "action": "retry"});
            assert_eq!(answer(&e, &retry, true).unwrap()["status"], "error");
            e.change(|c| c.websockets.enable_auth = true);
            assert_eq!(
                answer(&e, &json!({"request": "StreamerzTikTokState"}), false).unwrap()["status"],
                "error"
            );
        });
    }

    #[test]
    fn action_group_requests_preserve_data_on_rename_and_export() {
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        tokio::task::LocalSet::new().block_on(&rt, async {
            let e = crate::engine::tests::engine(json!({"actions": []}));
            let ask = |req: Value| answer(&e, &req, true).unwrap();
            assert_eq!(
                ask(json!({"request":"StreamerzManageActionGroup", "group":"one", "operation":"create"}))["status"],
                "ok"
            );
            assert_eq!(
                ask(json!({"request":"StreamerzSetGroupVariables", "group":"one", "values":{"x":1}}))["status"],
                "ok"
            );
            assert_eq!(
                ask(json!({"request":"StreamerzManageActionGroup", "group":"one", "operation":"rename", "name":"two"}))
                    ["status"],
                "ok"
            );
            assert_eq!(
                ask(json!({"request":"StreamerzGroupVariables", "group":"two"}))["values"]["x"],
                1
            );
            assert_eq!(
                ask(json!({"request":"StreamerzActionGroups"}))["groups"],
                json!(["two"])
            );
            assert_eq!(
                ask(json!({"request":"StreamerzManageActionGroup", "group":"two", "operation":"delete"}))["status"],
                "ok"
            );
            assert_eq!(ask(json!({"request":"StreamerzActionGroups"}))["groups"], json!([]));
        });
    }

    #[test]
    fn countdown_request_obeys_authentication() {
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        tokio::task::LocalSet::new().block_on(&rt, async {
            let e = crate::engine::tests::engine(json!({"actions": []}));
            e.change(|c| {
                c.websockets.enable_auth = true;
                crate::templates::clock::create(c, "test", 5_000, 10_000, crate::templates::clock::now_ms());
            });
            let req = json!({"id": "1", "request": "StreamerzCountdown", "clockId": "test"});
            assert_eq!(answer(&e, &req, false).unwrap()["status"], "error");
            let response = answer(&e, &req, true).unwrap();
            assert_eq!(response["status"], "ok");
            assert_eq!(response["clockId"], "test");
            assert_eq!(response["snapshot"]["maxMs"], 10_000);
        });
    }

    #[test]
    fn spotify_requests_require_an_enabled_login() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        tokio::task::LocalSet::new().block_on(&rt, async {
            let cfg = Arc::new(tokio::sync::watch::channel(crate::Config::default()).0);
            let e = Engine::new(cfg, |_| {});
            let request = json!({"request": "StreamerzSpotifyQueue", "query": "song"});
            assert_eq!(spotify_request(&e, &request).await.unwrap_err(), "Spotify is disabled");
            e.change(|c| c.spotify.enabled = true);
            assert_eq!(
                spotify_request(&e, &request).await.unwrap_err(),
                "Spotify login is required"
            );
        });
    }

    #[test]
    fn memory_policy_is_inspectable_and_changes_require_restart() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        tokio::task::LocalSet::new().block_on(&rt, async {
            let cfg = Arc::new(tokio::sync::watch::channel(crate::Config::default()).0);
            let e = Engine::new(cfg, |_| {});
            let result = answer(&e, &json!({"request":"StreamerzMemory","enabled":true}), true).unwrap();
            assert_eq!(result["restartRequired"], true);
            assert_eq!(result["active"], false);
            assert_eq!(result["enabled"], true);
        });
    }

    /// The TikTok extension's path: only its origin, only with this install's token, and only once
    /// sending is set up. Once in, Streamerz opens its tab and learns the browser's account.
    #[test]
    fn tiktok_extension_pairs_with_its_origin_and_token() {
        use tokio_tungstenite::tungstenite::client::IntoClientRequest;
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let e = crate::engine::tests::engine(json!({"actions": []}));
        crate::engine::tests::run(async move {
            e.dev_mode();
            e.change(|c| {
                c.websockets.auto_start = true;
                c.websockets.address = "127.0.0.1".into();
                c.websockets.port = port;
                c.websockets.endpoint = "/".into();
                c.tiktok.bridge_token = "right".into();
            });
            tokio::task::spawn_local(super::run(e.clone()));
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
            let open = |origin: &str| {
                let mut req = format!("ws://127.0.0.1:{port}{}", crate::tiktok_bridge::PATH)
                    .into_client_request()
                    .unwrap();
                req.headers_mut().insert("origin", origin.parse().unwrap());
                crate::http::ws_connect(req)
            };
            let ext = format!("chrome-extension://{}", crate::tiktok_bridge::EXTENSION_ID);
            // Any other page is refused.
            assert!(open("https://www.tiktok.com").await.is_err());
            // The extension with a wrong token: closed, never connected.
            let (mut ws, _) = open(&ext).await.unwrap();
            ws.send(Message::Text(
                json!({"op": "hello", "token": "wrong", "protocol": 2})
                    .to_string()
                    .into(),
            ))
            .await
            .unwrap();
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            assert!(!e.tiktok_bridge.is_connected());
            // The right token: connected; it asks for the page, then who is logged in.
            let (mut ws, _) = open(&ext).await.unwrap();
            ws.send(Message::Text(
                json!({"op": "hello", "token": "right", "protocol": 2})
                    .to_string()
                    .into(),
            ))
            .await
            .unwrap();
            let page = loop {
                if let Some(Ok(Message::Text(t))) = ws.next().await {
                    break serde_json::from_str::<Value>(&t).unwrap();
                }
            };
            assert_eq!(page["op"], "page");
            assert!(e.tiktok_bridge.is_connected());
            let reply = json!({"id": page["id"], "params": {"device_id": "42", "aid": "1988", "max_time": "0"}});
            ws.send(Message::Text(reply.to_string().into())).await.unwrap();
            let who = loop {
                if let Some(Ok(Message::Text(t))) = ws.next().await {
                    break serde_json::from_str::<Value>(&t).unwrap();
                }
            };
            assert_eq!(who["op"], "fetch");
            assert!(who["url"].as_str().unwrap().contains("/passport/web/account/info/"));
            let body = json!({"data": {"username": "tester", "user_id_str": "42", "avatar_url": ""}}).to_string();
            let reply = json!({"id": who["id"], "status": 200, "body": body});
            ws.send(Message::Text(reply.to_string().into())).await.unwrap();
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            // Passport's missing avatar is filled from the existing signed search endpoint.
            let avatar_request = match tokio::time::timeout(std::time::Duration::from_secs(2), ws.next())
                .await
                .unwrap()
                .unwrap()
                .unwrap()
            {
                Message::Text(t) => serde_json::from_str::<Value>(&t).unwrap(),
                _ => panic!("avatar search"),
            };
            assert_eq!(avatar_request["op"], "search");
            assert_eq!(avatar_request["query"], "tester");
            let reply = json!({"id": avatar_request["id"], "status": 200, "body": json!({"status_code": 0,
                "user_list": [{"user_info": {"unique_id": "tester", "avatar_thumb": {"url_list": ["https://example.test/avatar.png"]}}}]}).to_string()});
            ws.send(Message::Text(reply.to_string().into())).await.unwrap();
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            assert_eq!(e.tiktok_bridge.user(), "tester");
            assert_eq!(e.tiktok_bridge.avatar(), "https://example.test/avatar.png");
            assert!(e.tiktok_bridge.ready());
            let search_engine = e.clone();
            let search = tokio::task::spawn_local(async move {
                search_request(&search_engine, &json!({"platform": "tiktok", "query": "tester"})).await
            });
            let request = match ws.next().await.unwrap().unwrap() {
                Message::Text(t) => serde_json::from_str::<Value>(&t).unwrap(),
                _ => panic!("search request"),
            };
            assert_eq!(request["op"], "search");
            let reply = json!({"id": request["id"], "status": 200, "body": json!({"status_code": 0,
                "user_list": [{"user_info": {"unique_id": "tester", "nickname": "Tester"}}]}).to_string()});
            ws.send(Message::Text(reply.to_string().into())).await.unwrap();
            assert_eq!(search.await.unwrap().unwrap()["channels"][0]["handle"], "tester");
            let room_engine = e.clone();
            let room =
                tokio::task::spawn_local(async move { crate::tiktok_bridge::room_id(&room_engine, "creator").await });
            let request = match ws.next().await.unwrap().unwrap() {
                Message::Text(t) => serde_json::from_str::<Value>(&t).unwrap(),
                _ => panic!("room request"),
            };
            assert_eq!(request["op"], "fetch");
            assert!(request["url"].as_str().unwrap().contains("uniqueId=creator"));
            assert!(request["url"].as_str().unwrap().contains("user_is_login=true"));
            let reply = json!({"id": request["id"], "status": 200, "body": json!({"statusCode": 0,
                "data": {"user": {"roomId": "777"}, "liveRoom": {"status": 2}}}).to_string()});
            ws.send(Message::Text(reply.to_string().into())).await.unwrap();
            assert_eq!(room.await.unwrap(), Ok(777));
            let gift_engine = e.clone();
            let gifts =
                tokio::task::spawn_local(async move { crate::tiktok_bridge::gift_list(&gift_engine, "777").await });
            let request = match ws.next().await.unwrap().unwrap() {
                Message::Text(text) => serde_json::from_str::<Value>(&text).unwrap(),
                _ => panic!("gift request"),
            };
            assert_eq!(request["op"], "fetch");
            let url = request["url"].as_str().unwrap();
            assert!(url.starts_with("https://webcast.tiktok.com/webcast/gift/list/?"));
            assert!(url.contains("room_id=777") && url.contains("device_id=42"));
            let body =
                json!({"status_code":0,"data":{"gifts":[{"id":998877,"name":"New gift","diamond_count":25,"type":1}]}});
            ws.send(Message::Text(
                json!({"id":request["id"],"status":200,"body":body.to_string()})
                    .to_string()
                    .into(),
            ))
            .await
            .unwrap();
            let gifts = crate::tiktok::gifts::parse(&gifts.await.unwrap().unwrap()).unwrap();
            assert_eq!(gifts[0].id, "998877");
            assert_eq!(gifts[0].coins, 25);
            ws.send(Message::Text(json!({"op": "session_changed"}).to_string().into()))
                .await
                .unwrap();
            let reload = match tokio::time::timeout(std::time::Duration::from_secs(2), ws.next())
                .await
                .unwrap()
                .unwrap()
                .unwrap()
            {
                Message::Text(t) => serde_json::from_str::<Value>(&t).unwrap(),
                _ => panic!("reload request"),
            };
            assert_eq!(reload["op"], "page");
            assert!(e.tiktok_bridge.user().is_empty());
            assert!(e.tiktok_bridge.avatar().is_empty());
            assert_eq!(crate::roles::get("tiktok").0, crate::roles::Role::Anonymous);
            assert!(!e.tiktok_bridge.ready());
            ws.send(Message::Text(
                json!({"id": reload["id"], "error": "Log in to TikTok"})
                    .to_string()
                    .into(),
            ))
            .await
            .unwrap();
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            assert_eq!(e.tiktok_bridge.error(), "Log in to TikTok");
            assert!(e.tiktok_bridge.login_required());
            assert!(!e.tiktok_bridge.ready());
            // It goes away with its socket.
            ws.close(None).await.unwrap();
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            assert!(!e.tiktok_bridge.is_connected());
            assert!(!e.tiktok_bridge.ready());
            assert!(search_request(&e, &json!({"platform": "tiktok", "query": "tester"}))
                .await
                .unwrap_err()
                .contains("isn't connected"));
            // Not set up: the path isn't there at all.
            e.change(|c| c.tiktok.bridge_token.clear());
            assert!(open(&ext).await.is_err());
        });
    }

    #[test]
    fn origins() {
        let ok = |o: Option<&str>, f: Option<&str>| origin_ok(o, f, "https://Overlays.example.com/\r\n");
        assert!(ok(None, None)); // apps
        assert!(ok(None, Some("none")));
        assert!(!ok(None, Some("cross-site"))); // <img src=...> from a website
        for o in [
            "null",
            "file://",
            "http://localhost:3000",
            "http://127.0.0.1",
            "http://[::1]:8080",
        ] {
            assert!(ok(Some(o), None), "{o}");
        }
        assert!(ok(Some("https://overlays.example.com"), Some("cross-site")));
        for o in [
            "https://evil.com",
            "http://localhost.evil.com",
            "http://127.0.0.1.evil.com",
            "https://overlays.example.com.evil.com",
        ] {
            assert!(!ok(Some(o), None), "{o}");
        }
    }

    #[test]
    fn auth() {
        // obs-websocket's documented example (same scheme).
        assert_eq!(
            auth_response(
                "supersecretpassword",
                "lM1GncleQOaCu9lT1yeUZhFYnqhsLLP1G5lAGo3ixaI=",
                "+IxH4CnCiqpX1rM9scsNynZzbOe4KhDeYcTNS3PDaeY="
            ),
            "1Ct943GAT+6YQUUX47Ia/ncufilbe6+oD6lY+5kaCu4="
        );
    }

    #[test]
    fn client_and_custom_server() {
        use crate::engine::tests::{action, engine, log};
        let in_engine = crate::engine::tests::run;
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let watch = |id: &str, kind: u32, key: &str, owner: &str, msg: &str| {
            let mut a = action(id, id, json!([log(msg)]));
            a["triggers"] = json!([{key: owner, "id": id, "type": kind, "enabled": true}]);
            a
        };
        let e = engine(json!({"actions": [
            watch("1", 803, "clientId", "c", "T client open %triggerCategory%"),
            watch("2", 805, "clientId", "c", "T client got %message%"),
            watch("3", 2001, "serverId", "s", "T server open %ip%"),
            watch("4", 2003, "serverId", "s", "T server got %data%"),
            watch("5", 2002, "serverId", "s", "T server closed"),
            watch("6", 804, "clientId", "c", "T client closed"),
        ]}));
        let out = in_engine(async move {
            e.change(|c| {
                c.websockets.auto_start = false;
                let o = |v: Value| v.as_object().unwrap().clone();
                c.websockets.servers = vec![o(json!({"id": "s", "name": "S", "address": "127.0.0.1", "port": port,
                "endpoint": "/x", "autoStart": true}))];
            });
            tokio::task::spawn_local(super::run(e.clone()));
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            // An outside client says hello to the custom server.
            let (mut ws, _) = crate::http::ws_connect(&format!("ws://127.0.0.1:{port}/x"))
                .await
                .unwrap();
            ws.send(Message::Text("hi".into())).await.unwrap();
            ws.close(None).await.unwrap();
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            // Streamerz's own client, talking to a one-shot server.
            let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let p2 = l.local_addr().unwrap().port();
            tokio::task::spawn_local(async move {
                let (tcp, _) = l.accept().await.unwrap();
                let mut ws = tokio_tungstenite::accept_async(tcp).await.unwrap();
                ws.send(Message::Text("yo".into())).await.unwrap();
                ws.close(None).await.unwrap();
            });
            e.change(|c| {
                c.websockets.connections = vec![
                    json!({"id": "c", "name": "C", "endpoint": format!("ws://127.0.0.1:{p2}/"),
                    "autoConnect": true, "reconnectOnDisconnect": false})
                    .as_object()
                    .unwrap()
                    .clone(),
                ];
            });
            tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        });
        for w in [
            "T server open 127.0.0.1",
            "T server got hi",
            "T server closed",
            "T client open Core/Websocket/Client",
            "T client got yo",
            "T client closed",
        ] {
            assert!(out.iter().any(|x| x == w), "{w} missing: {out:?}");
        }
    }

    /// A WebSocket client connected to an instance's server makes it a remote instance: Remote Instance
    /// Connected, then a Send Remote Trigger and Signal reach it (here its own server: a loopback).
    #[test]
    fn remote_triggers_and_signals_go_over_the_websocket() {
        use crate::engine::tests::{action, engine, log};
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let on = |id: &str, kind: u32, extra: Value, msg: &str| {
            let mut a = action(id, id, json!([log(msg)]));
            let mut t = json!({"id": id, "type": kind, "enabled": true});
            t.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            a["triggers"] = json!([t]);
            a
        };
        let send = action(
            "send",
            "send",
            json!([
            {"type": 20001, "instanceId": "", "eventName": "boom", "customArgs": {"color": "blue"}},
            {"type": 20002, "instanceId": "Any", "signalName": "go", "customArgs": {"n": "5"}}]),
        );
        let wait = action(
            "wait",
            "wait",
            json!([
            {"type": 20003, "instanceId": "", "signalName": "go", "timeout": 2000},
            log("T signal n=%n% timeout=%signalTimeout%")]),
        );
        let e = engine(json!({"actions": [
            on("up", 29001, json!({}), "T remote up %instanceName%"),
            on("boom", 29003, json!({"eventName": "boom"}), "T remote boom %color%"),
            on("sig", 29004, json!({"signalName": "go"}), "T remote signal %signalName%"),
            on("down", 29002, json!({}), "T remote down %instanceName%"),
            send, wait]}));
        let out = crate::engine::tests::run(async move {
            e.change(|c| {
                c.instance_name = "Loop".into();
                c.websockets.auto_start = true;
                c.websockets.address = "127.0.0.1".into();
                c.websockets.port = port;
                c.websockets.endpoint = "/".into();
            });
            tokio::task::spawn_local(super::run(e.clone()));
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
            e.change(|c| {
                c.websockets.connections = vec![
                    json!({"id": "c", "name": "C", "endpoint": format!("ws://127.0.0.1:{port}/"),
                    "autoConnect": true, "reconnectOnDisconnect": false})
                    .as_object()
                    .unwrap()
                    .clone(),
                ];
            });
            tokio::time::sleep(std::time::Duration::from_millis(400)).await;
            e.queue("wait", Obj::new());
            e.queue("send", Obj::new());
            tokio::time::sleep(std::time::Duration::from_millis(400)).await;
            // Removing the client (its task is aborted) leaves the remote instance.
            e.change(|c| c.websockets.connections.clear());
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        });
        for w in [
            "T remote up Loop",
            "T remote boom blue",
            "T remote signal go",
            "T signal n=5 timeout=False",
            "T remote down Loop",
        ] {
            assert!(out.iter().any(|x| x == w), "{w} missing: {out:?}");
        }
    }

    /// The Stream Deck plugin's side, as it talked to Streamer.bot 1.0.7 (dev/ notes): no Hello, GetActions,
    /// a button's DoAction, then the sub-actions' pushes; Connected and Disconnected around it.
    #[test]
    fn the_stream_deck_plugin_gets_its_pushes() {
        use crate::engine::tests::{action, engine, log};
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let on = |id: &str, kind: u32, msg: &str| {
            let mut a = action(id, id, json!([log(msg)]));
            a["triggers"] = json!([{"id": id, "type": kind, "enabled": true}]);
            a
        };
        let press = action(
            "press",
            "press",
            json!([
            log("T pressed %sdButtonId% %eventSource% %__source%"),
            {"type": 11001, "buttonId": "%sdButtonId%", "title": "Hello", "state": 0},
            {"type": 11002, "buttonId": "b1", "image": "", "color": "#FF0000", "state": 1},
            {"type": 11004, "buttonId": "b1", "state": 1},
            {"type": 11005, "buttonId": "b1"},
            {"type": 11006, "buttonId": "b1"},
            {"type": 11007, "buttonId": "b1"},
            {"type": 11008, "buttonId": "b1", "value": "+=5"}]),
        );
        let e = engine(json!({"actions": [on("up", 17002, "T deck up"), on("down", 17003, "T deck down"), press]}));
        let got = std::rc::Rc::new(std::cell::RefCell::new(Vec::<Value>::new()));
        let got2 = got.clone();
        let out = crate::engine::tests::run(async move {
            e.change(|c| {
                c.websockets.auto_start = false;
                c.stream_deck = crate::streamdeck::Settings {
                    auto_start: true,
                    address: "127.0.0.1".into(),
                    port,
                };
            });
            tokio::task::spawn_local(super::run(e.clone()));
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
            let (mut ws, _) = crate::http::ws_connect(&format!("ws://127.0.0.1:{port}/"))
                .await
                .unwrap();
            ws.send(Message::Text(r#"{"request":"GetActions","id":"ga"}"#.into()))
                .await
                .unwrap();
            ws.send(Message::Text(
                r#"{"request":"DoAction","id":"da","action":{"name":"press"},"args":{"sdButtonId":"b9"}}"#.into(),
            ))
            .await
            .unwrap();
            let until = tokio::time::Instant::now() + std::time::Duration::from_millis(600);
            while let Ok(Some(Ok(Message::Text(t)))) = tokio::time::timeout_at(until, ws.next()).await {
                got2.borrow_mut().push(serde_json::from_str(&t).unwrap());
            }
            ws.close(None).await.unwrap();
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        });
        let got = got.borrow();
        assert_eq!(got[0]["id"], "ga", "no Hello first: {got:?}");
        assert_eq!(got[0]["count"], 3);
        let pushes: Vec<&Value> = got.iter().filter(|m| m.get("request").is_some()).collect();
        let want = [
            json!({"request": "SetTitle", "data": {"buttonId": "b9", "text": "Hello", "state": 0}}),
            json!({"request": "SetImage", "data": {"buttonId": "b1", "color": "#FF0000", "state": 1}}),
            json!({"request": "SetState", "data": {"buttonId": "b1", "state": 1}}),
            json!({"request": "ShowAlert", "data": {"buttonId": "b1"}}),
            json!({"request": "ShowOk", "data": {"buttonId": "b1"}}),
            json!({"request": "ToggleState", "data": {"buttonId": "b1"}}),
            json!({"request": "SetValue", "data": {"buttonId": "b1", "value": "+=5"}}),
        ];
        assert_eq!(pushes, want.iter().collect::<Vec<_>>());
        for w in ["T deck up", "T pressed b9 streamdeck 17001", "T deck down"] {
            assert!(out.iter().any(|x| x == w), "{w} missing: {out:?}");
        }
    }

    #[test]
    fn overlay_requests_list_pages_and_set_topics() {
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let e = crate::engine::tests::engine(json!({"actions": []}));
            crate::core::overlays::add_example(&e, "viewers").unwrap();
            let ask = |req: Value| answer(&e, &req, true).unwrap();
            let list = ask(json!({"request": "StreamerzOverlays", "id": "1"}));
            assert_eq!(list["overlays"][0]["group"], "Viewer counter");
            assert_eq!(
                list["overlays"][0]["url"],
                format!(
                    "{}/overlays/Viewer%20counter/index.html",
                    list["base"].as_str().unwrap()
                )
            );
            let publish = json!({"request": "StreamerzOverlayPublish", "topic": " song ", "value": {"title": "A"}});
            assert_eq!(ask(publish.clone())["status"], "ok");
            assert_eq!(e.overlay_value("song"), Some(json!({"title": "A"})));
            assert!(ask(json!({"request": "StreamerzOverlays"}))["topics"]
                .as_array()
                .unwrap()
                .contains(&json!("song")));
            assert_eq!(
                ask(json!({"request": "StreamerzOverlayPublish", "topic": " "}))["status"],
                "error"
            );
            // With authentication on, a client that hasn't logged in can't set topics.
            e.change(|c| c.websockets.enable_auth = true);
            assert_eq!(answer(&e, &publish, false).unwrap()["status"], "error");
        });
    }

    #[test]
    fn overlays_are_served_with_a_live_feed() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        tokio::task::LocalSet::new().block_on(&rt, async {
            let publish = json!([{"type": 99880, "topic": "custom", "value": "{\"n\": 5}"}]);
            let e =
                crate::engine::tests::engine(json!({"actions": [crate::engine::tests::action("a1", "pub", publish)]}));
            crate::core::overlays::add_example(&e, "ad").unwrap();
            // The real server, on a free port.
            let addr = TcpListener::bind("127.0.0.1:0").await.unwrap().local_addr().unwrap();
            let settings = HttpSettings {
                auto_start: true,
                address: "127.0.0.1".into(),
                port: addr.port(),
            };
            let server = tokio::task::spawn_local(http_server(e.clone(), settings));
            let get = |path: &'static str| async move {
                let mut t = loop {
                    match TcpStream::connect(addr).await {
                        Ok(t) => break t,
                        Err(_) => tokio::time::sleep(std::time::Duration::from_millis(10)).await,
                    }
                };
                t.write_all(format!("GET {path} HTTP/1.1\r\nHost: x\r\n\r\n").as_bytes())
                    .await
                    .unwrap();
                t
            };
            let mut page = get("/overlays/Ad%20break/index.html").await;
            let mut text = String::new();
            page.read_to_string(&mut text).await.unwrap();
            assert!(
                text.starts_with("HTTP/1.1 200") && text.contains("streamerz.on(\"ad\""),
                "{text}"
            );
            let mut none = get("/overlays/Nope/x.html").await;
            let mut text = String::new();
            none.read_to_string(&mut text).await.unwrap();
            assert!(text.starts_with("HTTP/1.1 404"));
            // Other files come from disk as they are, also in a folder: whole, a part, or not at all
            // when the browser has this version.
            e.change(|c| {
                let mut m = crate::groups::meta(c, "Ad overlay");
                m.files.push(crate::groups::text_file("css/look.css", "0123456789"));
                crate::groups::set_meta(c, "Ad overlay", m).unwrap();
            });
            let ask = |more: String| async move {
                let mut t = TcpStream::connect(addr).await.unwrap();
                let head = format!("GET /overlays/Ad%20overlay/css/look.css HTTP/1.1\r\nHost: x\r\n{more}\r\n");
                t.write_all(head.as_bytes()).await.unwrap();
                let mut text = String::new();
                t.read_to_string(&mut text).await.unwrap();
                text
            };
            let whole = ask(String::new()).await;
            assert!(
                whole.starts_with("HTTP/1.1 200")
                    && whole.contains("text/css")
                    && whole.ends_with("\r\n\r\n0123456789"),
                "{whole}"
            );
            let part = ask("Range: bytes=2-4\r\n".into()).await;
            assert!(
                part.starts_with("HTTP/1.1 206")
                    && part.contains("Content-Range: bytes 2-4/10")
                    && part.ends_with("\r\n\r\n234"),
                "{part}"
            );
            assert!(ask("Range: bytes=50-\r\n".into()).await.starts_with("HTTP/1.1 416"));
            let tag = whole.split("ETag: ").nth(1).unwrap().split("\r\n").next().unwrap();
            let same = ask(format!("If-None-Match: {tag}\r\n")).await;
            assert!(same.starts_with("HTTP/1.1 304") && same.ends_with("\r\n\r\n"), "{same}");
            let mut outside = get("/overlays/Ad%20overlay/..%2F..%2Fstreamerz.json").await;
            let mut text = String::new();
            outside.read_to_string(&mut text).await.unwrap();
            assert!(text.starts_with("HTTP/1.1 404"), "{text}");
            // The feed starts with what a topic has, then follows changes.
            e.overlay_publish("ad", json!({"running": false}));
            let mut feed = get("/overlays/events?topics=ad,viewers,custom&events=Raw.ActionCompleted").await;
            let mut seen = String::new();
            let read = async |feed: &mut TcpStream, seen: &mut String, want: &str| {
                let mut chunk = [0u8; 2048];
                while !seen.contains(want) {
                    let n = tokio::time::timeout(std::time::Duration::from_secs(5), feed.read(&mut chunk))
                        .await
                        .unwrap_or_else(|_| panic!("the feed went quiet waiting for {want}: {seen}"))
                        .unwrap();
                    assert!(n > 0, "the feed closed: {seen}");
                    *seen += &String::from_utf8_lossy(&chunk[..n]);
                }
            };
            read(&mut feed, &mut seen, "\"running\":false").await;
            assert!(seen.contains("text/event-stream") && seen.contains("\"total\":0"));
            // The Overlay sub-action: a JSON value arrives as JSON.
            e.queue("a1", crate::model::Obj::new()).unwrap();
            read(&mut feed, &mut seen, "\"n\":5").await;
            e.overlay_publish("ad", json!({"running": true}));
            read(&mut feed, &mut seen, "\"running\":true").await;
            e.emit("Raw", "ActionCompleted", || json!({"name": "overlay event test"}));
            read(&mut feed, &mut seen, "overlay event test").await;
            assert!(e.listening("Overlay", "viewers"));
            drop(feed);
            for _ in 0..50 {
                if !e.listening("Overlay", "viewers") {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
            assert!(!e.listening("Overlay", "viewers"), "a closed page stops listening");
            // Turning the server off ends the feeds that are open.
            let mut feed = get("/overlays/events?topics=viewers").await;
            let mut seen = String::new();
            read(&mut feed, &mut seen, "\"total\"").await;
            assert!(e.listening("Overlay", "viewers"));
            server.abort();
            let mut rest = Vec::new();
            let closed = tokio::time::timeout(std::time::Duration::from_secs(5), feed.read_to_end(&mut rest)).await;
            assert!(closed.is_ok(), "the feed is still open after the server stopped");
            assert!(
                !e.listening("Overlay", "viewers"),
                "a stopped server leaves no listener"
            );
        });
    }

    #[test]
    fn http_answers() {
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        tokio::task::LocalSet::new().block_on(&rt, async {
            let e =
                crate::engine::tests::engine(json!({"actions": [crate::engine::tests::action("a1", "hi", json!([]))]}));
            assert_eq!(
                http_answer(&e, "POST", "/DoAction", br#"{"action":{"name":"hi"}}"#, None).0,
                204
            );
            let (st, v) = http_answer(&e, "POST", "/DoAction", br#"{"action":{"name":"nope"}}"#, None);
            assert_eq!((st, v.unwrap()["error"].clone()), (400, json!("action not found")));
            let (st, v) = http_answer(&e, "GET", "/GetActions", b"", None);
            assert_eq!((st, v.unwrap()["count"].clone()), (200, json!(1)));
            let (st, v) = http_answer(&e, "OPTIONS", "/DoAction", b"", None);
            assert_eq!(
                (st, v.unwrap()["error"].clone()),
                (418, json!("'OPTIONS /DoAction' is an invalid request"))
            );
            assert_eq!(http_answer(&e, "POST", "/DoAction", b"xx", None).0, 400);
            // A custom webhook by name (spaces encoded); /webhooks/ alone is no webhook.
            assert_eq!(
                http_answer(&e, "POST", "/webhooks/my%20hook", br#"{"a":1}"#, None).0,
                200
            );
            assert_eq!(http_answer(&e, "POST", "/webhooks/", b"", None).0, 418);
            assert_eq!(
                http_answer(&e, "POST", "/api/kofi", br#"{"type":"Donation","amount":"5.00"}"#, None).0,
                200
            );
            assert_eq!(
                http_answer(&e, "POST", "/streamelements", br#"{"type":"tip","amount":10.0}"#, None).0,
                200
            );
            let req = json!({"request": "DoAction", "id": "1", "action": {"name": "hi"}, "args": {"k": 1}});
            let r = answer(&e, &req, false).unwrap();
            assert_eq!(r["args"]["queueName"], "Default");
            assert_eq!(r["args"]["k"], 1);
            let keys: Vec<&String> = r.as_object().unwrap().keys().collect();
            assert_eq!(keys, ["id", "args", "status"]);
            assert!(answer(&e, &json!({"request": "Bogus", "id": "x"}), false).is_none());
        });
    }

    #[test]
    fn group_settings_templates_and_export_work_over_requests() {
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        tokio::task::LocalSet::new().block_on(&rt, async {
            let e = crate::engine::tests::engine(json!({"actions": []}));
            let ask = |req: Value| answer(&e, &req, true).unwrap();
            assert_eq!(
                ask(json!({"request": "StreamerzTemplateAdd", "name": "nope"}))["status"],
                "error"
            );
            assert_eq!(
                request(
                    &e,
                    &json!({"request": "StreamerzOverlay", "op": "add_example", "slug": "subathon"}),
                    false,
                    true
                )
                .await["status"],
                "ok"
            );
            let meta = ask(json!({"request": "StreamerzGroupMeta", "group": "Subathon"}));
            assert_eq!(meta["meta"]["variables"].as_array().unwrap().len(), 12);
            assert_eq!(meta["meta"]["files"][0]["name"], "index.html");
            let mut changed = meta["meta"].clone();
            changed["variables"][1]["default"] = json!(7_200_000);
            changed["variables"]
                .as_array_mut()
                .unwrap()
                .push(json!({"name": "bonus", "label": "Bonus", "kind": "integer", "default": 3}));
            assert_eq!(
                ask(json!({"request": "StreamerzSetGroupMeta", "group": "Subathon", "meta": changed}))["status"],
                "ok"
            );
            let values = ask(json!({"request": "StreamerzGroupVariables", "group": "Subathon"}))["values"].clone();
            assert_eq!(
                (values["bonus"].clone(), values["currency"].clone()),
                (json!(3), json!("USD"))
            );
            let wrong =
                ask(json!({"request": "StreamerzSetGroupVariables", "group": "Subathon", "values": {"start": "soon"}}));
            assert_eq!(wrong["status"], "error");
            let mut bad = changed.clone();
            bad["variables"][0]["default"] = json!("x");
            assert_eq!(
                ask(json!({"request": "StreamerzSetGroupMeta", "group": "Subathon", "meta": bad}))["status"],
                "error"
            );
            let mut missing = changed.clone();
            missing["commands"] = json!(["no-such-command"]);
            assert_eq!(
                ask(json!({"request": "StreamerzSetGroupMeta", "group": "Subathon", "meta": missing}))["status"],
                "error"
            );
            let exported = ask(json!({"request": "StreamerzGroupExport", "group": "Subathon"}));
            assert_eq!(
                exported["export"]["streamerz"]["groups"]["Subathon"]["variables"][1]["default"],
                7_200_000
            );
            let dir = std::env::temp_dir().join(format!("streamerz-group-files-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            let saved = ask(json!({"request": "StreamerzSaveGroupFiles", "group": "Subathon", "folder": dir}));
            assert_eq!(saved["status"], "ok");
            assert!(dir.join("index.html").exists());
            assert_eq!(
                ask(json!({"request": "StreamerzSaveGroupFiles", "group": "Subathon", "folder": dir}))["status"],
                "error"
            );
            std::fs::remove_dir_all(dir).unwrap();
            assert_eq!(
                ask(json!({"request": "StreamerzGroupMeta", "group": "missing"}))["status"],
                "error"
            );
        });
    }

    #[test]
    fn select_page_and_window_state_requests_update_config() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(serde_json::json!({"actions": []}));
            assert_eq!(engine.config().window.tab, "");

            let page_res = super::answer(
                &engine,
                &serde_json::json!({"request": "StreamerzSelectPage", "page": "Settings"}),
                true,
            )
            .unwrap();
            assert_eq!(page_res["status"], "ok");
            assert_eq!(engine.config().window.tab, "Settings");

            let win_res = super::answer(
                &engine,
                &serde_json::json!({
                    "request": "StreamerzWindowState",
                    "x": 120,
                    "y": 80,
                    "w": 1280,
                    "h": 900,
                    "maximized": true,
                }),
                true,
            )
            .unwrap();
            assert_eq!(win_res["status"], "ok");
            assert_eq!(engine.config().window.x, Some(120));
            assert_eq!(engine.config().window.y, Some(80));
            assert_eq!(engine.config().window.w, 1280);
            assert_eq!(engine.config().window.h, 900);
            assert!(engine.config().window.maximized);
        });
    }

    #[test]
    fn page_and_window_state_are_kept_quietly_and_saved_only_when_they_change() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static SAVES: AtomicUsize = AtomicUsize::new(0);
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let config = tokio::sync::watch::channel(crate::Config::default()).0;
            let engine = crate::engine::Engine::new(std::sync::Arc::new(config), |_| {
                SAVES.fetch_add(1, Ordering::SeqCst);
            });
            let mut watcher = engine.subscribe();
            watcher.borrow_and_update();
            let ask = |request: serde_json::Value| super::answer(&engine, &request, true).unwrap();
            let place =
                json!({"request": "StreamerzWindowState", "x": 10, "y": 20, "w": 900, "h": 700, "maximized": false});

            assert_eq!(
                ask(json!({"request": "StreamerzSelectPage", "page": "Settings"}))["status"],
                "ok"
            );
            assert_eq!(engine.config().window.tab, "Settings");
            // Reading a page remembers it too, the same quiet way.
            assert_eq!(
                ask(json!({"request": "StreamerzCoreView", "domain": "log"}))["status"],
                "ok"
            );
            assert_eq!(engine.config().window.tab, "Log");
            assert_eq!(ask(place.clone())["status"], "ok");
            assert_eq!((engine.config().window.x, engine.config().window.w), (Some(10), 900));
            // No settings watcher woke: none of them reads the window's page or place.
            assert!(!watcher.has_changed().unwrap());
            tokio::time::sleep(std::time::Duration::from_millis(1200)).await;
            assert_eq!(SAVES.load(Ordering::SeqCst), 1, "one save for the burst");

            // The same page and place again (a startup, a move that ends where it began): nothing is saved.
            ask(json!({"request": "StreamerzSelectPage", "page": "Log"}));
            ask(json!({"request": "StreamerzCoreView", "domain": "log"}));
            ask(place);
            ask(json!({"request": "StreamerzWindowState", "w": 100, "h": 100}));
            tokio::time::sleep(std::time::Duration::from_millis(1200)).await;
            assert_eq!(SAVES.load(Ordering::SeqCst), 1);
            assert_eq!((engine.config().window.w, engine.config().window.h), (900, 700));
        });
    }

    #[test]
    fn http_and_ws_bind_failure_records_and_clears_structured_error() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::error::clear_all_active_for_test();
        crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(serde_json::json!({"actions": []}));
            let occupied_http = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let http_port = occupied_http.local_addr().unwrap().port();
            let occupied_ws = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let ws_port = occupied_ws.local_addr().unwrap().port();

            let http = tokio::task::spawn_local(super::http_server(
                engine.clone(),
                super::HttpSettings {
                    auto_start: true,
                    address: "127.0.0.1".into(),
                    port: http_port,
                },
            ));
            let ws = tokio::task::spawn_local(super::websocket(
                engine.clone(),
                super::WsSettings {
                    auto_start: true,
                    address: "127.0.0.1".into(),
                    port: ws_port,
                    ..Default::default()
                },
            ));
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;

            let active = crate::error::active_list();
            let http_err = active
                .iter()
                .find(|entry| entry.key == "server.http")
                .expect("http bind error");
            assert_eq!(http_err.error.code, "server.http.bind");
            assert!(!http_err.error.title.is_empty());
            assert!(http_err.error.description.contains(&http_port.to_string()));
            assert!(!http_err.error.recommendation.is_empty());

            let ws_err = active
                .iter()
                .find(|entry| entry.key == "server.websocket")
                .expect("ws bind error");
            assert_eq!(ws_err.error.code, "server.websocket.bind");
            assert!(ws_err.error.description.contains(&ws_port.to_string()));

            // The other program closes: the server takes its port, and the error goes away by itself.
            drop(occupied_http);
            tokio::time::timeout(std::time::Duration::from_secs(5), async {
                while crate::error::active_list().iter().any(|e| e.key == "server.http") {
                    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
                }
            })
            .await
            .unwrap();
            http.abort();
            ws.abort();

            let dismiss = super::answer(
                &engine,
                &json!({"request": "StreamerzDismissError", "id": "d1", "key": "server.websocket"}),
                true,
            )
            .unwrap();
            assert_eq!(dismiss["status"], "ok");
            assert_eq!(dismiss["dismissed"], true);
            assert!(crate::error::active_list().iter().all(|e| e.key != "server.websocket"));

            let retry_bad = super::answer(
                &engine,
                &json!({"request": "StreamerzRetryServer", "id": "r1", "server": "bogus"}),
                true,
            )
            .unwrap();
            assert_eq!(retry_bad["status"], "error");
            assert_eq!(retry_bad["errorInfo"]["code"], "not_found");

            let retry_ok = super::answer(
                &engine,
                &json!({"request": "StreamerzRetryServer", "id": "r2", "server": "http"}),
                true,
            )
            .unwrap();
            assert_eq!(retry_ok["status"], "ok");
            assert_eq!(retry_ok["restarted"], "http");

            let handle = tokio::task::spawn_local(super::http_server(
                engine.clone(),
                super::HttpSettings {
                    auto_start: true,
                    address: "127.0.0.1".into(),
                    port: http_port,
                },
            ));
            tokio::time::sleep(std::time::Duration::from_millis(25)).await;
            handle.abort();
            assert!(crate::error::active_list().iter().all(|e| e.key != "server.http"));
            crate::error::clear_all_active_for_test();
        });
    }

    // The chat's TikTok mutes and blocks could only be tried in a live where TikTok made us a moderator.
    #[test]
    fn dev_mode_sets_a_role_and_tiktoks_rights() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let e = crate::engine::tests::engine(json!({"actions": []}));
            e.dev_mode();
            let answer = crate::servers::answer(
                &e,
                &json!({"request": "SimulateRole", "platform": "tiktok", "role": "moderator",
            "me": "me", "block": false, "id": "r"}),
                true,
            )
            .unwrap();
            assert_eq!(answer["status"], "ok", "{answer}");
            assert_eq!(crate::roles::get("tiktok").0, crate::roles::Role::Moderator);
            assert_eq!(crate::core::moderation_tiktok::chat_rights(), (true, false));
            let wrong = crate::servers::answer(
                &e,
                &json!({"request": "SimulateRole", "platform": "nope", "id": "r"}),
                true,
            )
            .unwrap();
            assert_eq!(wrong["status"], "error");
            crate::roles::clear("tiktok");
            crate::core::moderation_tiktok::simulate_rights("", false, false);
        });
    }

    #[test]
    fn streamerz_get_single_item_matches_list_with_redaction() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let e = crate::engine::tests::engine(json!({
                "actions": [
                    {"id": "a1", "name": "First", "enabled": true, "group": "G", "triggers": [], "subActions": []},
                    {"id": "a2", "name": "Second", "enabled": false, "group": "G", "triggers": [], "subActions": []}
                ]
            }));
            e.change(|c| {
                c.commands.push(
                    json!({"id": "c1", "name": "!hi", "enabled": true})
                        .as_object()
                        .unwrap()
                        .clone(),
                );
                c.obs.connections.push(
                    json!({"id": "obs1", "name": "Main", "password": "secret-pw"})
                        .as_object()
                        .unwrap()
                        .clone(),
                );
            });
            let by_id = authoring_for(
                &e,
                &json!({"request": "StreamerzGet", "what": "action", "itemId": "a2"}),
                false,
            )
            .unwrap();
            assert_eq!(by_id["item"]["name"], "Second");
            let by_name = authoring_for(
                &e,
                &json!({"request": "StreamerzGet", "what": "command", "name": "!hi"}),
                false,
            )
            .unwrap();
            assert_eq!(by_name["item"]["id"], "c1");
            let obs_public = authoring_for(
                &e,
                &json!({"request": "StreamerzGet", "what": "obs_connection", "itemId": "obs1"}),
                false,
            )
            .unwrap();
            assert_eq!(obs_public["item"]["password"], "[redacted]");
            let obs_private = authoring_for(
                &e,
                &json!({"request": "StreamerzGet", "what": "obs_connection", "itemId": "obs1"}),
                true,
            )
            .unwrap();
            assert_eq!(obs_private["item"]["password"], "secret-pw");
            assert!(authoring_for(
                &e,
                &json!({"request": "StreamerzGet", "what": "action", "itemId": "missing"}),
                false
            )
            .is_err());
        });
    }
}

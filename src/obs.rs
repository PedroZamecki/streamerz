//! OBS Studio integration via obs-websocket v5 protocol.
//! Supports multiple OBS connections, SHA-256 challenge-response authentication,
//! automatic reconnection, full event dispatch to triggers (14001..=14009),
//! and execution of all 29 OBS sub-actions.

use crate::engine::Engine;
use crate::model::Obj;
use crate::Config;
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{mpsc, oneshot, watch};
use tokio_tungstenite::tungstenite::Message;

pub const T_OBS_CONNECTED: u32 = 14001;
pub const T_OBS_DISCONNECTED: u32 = 14002;
pub const T_OBS_EVENT: u32 = 14003;
pub const T_OBS_SCENE_CHANGED: u32 = 14004;
pub const T_OBS_STREAMING_STARTED: u32 = 14005;
pub const T_OBS_STREAMING_STOPPED: u32 = 14006;
pub const T_OBS_RECORDING_STARTED: u32 = 14007;
pub const T_OBS_RECORDING_STOPPED: u32 = 14008;
pub const T_OBS_VENDOR_EVENT: u32 = 14009;

// OBS WebSocket v5 OpCodes
pub const OP_HELLO: u64 = 0;
pub const OP_IDENTIFY: u64 = 1;
pub const OP_IDENTIFIED: u64 = 2;
pub const OP_REIDENTIFY: u64 = 3;
pub const OP_EVENT: u64 = 5;
pub const OP_REQUEST: u64 = 6;
pub const OP_REQUEST_RESPONSE: u64 = 7;
pub const OP_REQUEST_BATCH: u64 = 8;
pub const OP_REQUEST_BATCH_RESPONSE: u64 = 9;

// All non-high-volume event subscriptions: General (1), Config (2), Scenes (4), Inputs (8),
// Transitions (16), Filters (32), Outputs (64), SceneItems (128), MediaInputs (256), Vendors (512), Ui (1024).
pub const EVENT_SUBSCRIPTIONS_ALL: u64 = 2047;

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ObsConfig {
    /// Configured OBS connections ({id, name, host, port, password, autoConnect, reconnect, retryInterval, version}).
    pub connections: Vec<Obj>,
}

/// Parsed connection parameters with sensible defaults.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ObsConnInfo {
    pub id: String,
    pub name: String,
    pub host: String,
    pub port: u16,
    pub password: String,
    pub auto_connect: bool,
    pub reconnect: bool,
    pub retry_interval: u64,
    pub version: u8,
}

/// WebSocket URL for an OBS host and port, bracketing bare IPv6 addresses.
pub(crate) fn ws_url(host: &str, port: u16) -> String {
    let h = host.trim();
    let h = if h.is_empty() { "127.0.0.1" } else { h };
    if h.contains(':') && !h.starts_with('[') {
        format!("ws://[{h}]:{port}")
    } else {
        format!("ws://{h}:{port}")
    }
}

/// Exponential reconnect delay starting at `base_secs` (at least 1s), capped at `max(base_secs, 60)`s.
pub(crate) fn reconnect_delay(base_secs: u64, attempt: u32) -> Duration {
    let base = base_secs.max(1);
    let cap = base.max(60);
    let factor = 1u64 << attempt.saturating_sub(1).min(4);
    Duration::from_secs(base.saturating_mul(factor).min(cap))
}

impl ObsConnInfo {
    pub fn from_obj(o: &Obj) -> Self {
        let str_val = |key: &str| -> &str { o.get(key).and_then(Value::as_str).unwrap_or("").trim() };
        let bool_val = |key: &str, def: bool| -> bool { o.get(key).and_then(Value::as_bool).unwrap_or(def) };
        let u64_val = |key: &str, def: u64| -> u64 {
            o.get(key)
                .and_then(Value::as_u64)
                .or_else(|| o.get(key).and_then(Value::as_i64).map(|n| n.max(0) as u64))
                .unwrap_or(def)
        };

        let id = str_val("id").to_string();
        let name = match str_val("name") {
            "" => "OBS".to_string(),
            n => n.to_string(),
        };
        let host = match str_val("host") {
            "" => "127.0.0.1".to_string(),
            h => h.to_string(),
        };
        let port = u16::try_from(u64_val("port", 4455))
            .ok()
            .filter(|&p| p > 0)
            .unwrap_or(4455);
        // Preserve leading/trailing spaces in passwords.
        let password = o.get("password").and_then(Value::as_str).unwrap_or("").to_string();
        let auto_connect = bool_val("autoConnect", true);
        let reconnect = bool_val("reconnect", bool_val("reconnectOnDisconnect", true));
        let retry_interval = u64_val("retryInterval", 5).max(1);
        let version = u64_val("version", 5).min(u8::MAX as u64) as u8;

        Self {
            id,
            name,
            host,
            port,
            password,
            auto_connect,
            reconnect,
            retry_interval,
            version,
        }
    }
}

pub struct ObsRequest {
    pub request_type: String,
    pub request_id: String,
    pub request_data: Value,
    pub resp: oneshot::Sender<Result<Value, String>>,
}

/// At most this many questions in one message to OBS.
const PACKED: usize = 128;

/// The message for a request. Questions (`Get...`) asked together go together: a reading of the setup asks
/// hundreds, and each message of its own costs OBS and us a wake-up. OBS answers each as if asked alone.
/// Anything else is sent alone, in its turn: what was taken off the line and isn't a question comes back.
async fn pack(
    first: ObsRequest,
    line: &mut mpsc::UnboundedReceiver<ConnCmd>,
    pending: &mut HashMap<String, oneshot::Sender<Result<Value, String>>>,
) -> (Value, Option<ConnCmd>) {
    let mut packet = |req: ObsRequest| {
        let mut d = json!({"requestType": req.request_type, "requestId": req.request_id});
        if !req.request_data.is_null() {
            d["requestData"] = req.request_data;
        }
        pending.insert(req.request_id, req.resp);
        d
    };
    // A picture takes long to make: nothing waits for it.
    let question = |req: &ObsRequest| {
        req.request_type.starts_with("Get") && !crate::core::obs_layout::is_screenshot(&req.request_type)
    };
    let alone = !question(&first);
    let mut requests = vec![packet(first)];
    let mut held = None;
    if !alone {
        // Those asked in the same moment are on their way here.
        tokio::task::yield_now().await;
        while requests.len() < PACKED {
            match line.try_recv() {
                Ok(ConnCmd::Request(req)) if question(&req) => requests.push(packet(req)),
                Ok(other) => {
                    held = Some(other);
                    break;
                }
                Err(_) => break,
            }
        }
    }
    let message = if requests.len() == 1 {
        json!({"op": OP_REQUEST, "d": requests.remove(0)})
    } else {
        let id = format!("packed:{}", requests[0]["requestId"].as_str().unwrap_or_default());
        json!({"op": OP_REQUEST_BATCH, "d": {"requestId": id, "haltOnFailure": false, "executionType": 0, "requests": requests}})
    };
    (message, held)
}

pub enum ConnCmd {
    Request(ObsRequest),
    Disconnect,
}

pub enum ObsCmd {
    Request {
        connection_id: Option<String>,
        request_type: String,
        request_data: Value,
        resp: oneshot::Sender<Result<Value, String>>,
    },
    Connect {
        connection_id: Option<String>,
    },
    Disconnect {
        connection_id: Option<String>,
    },
    Reload,
}

#[derive(Clone)]
pub struct ObsHandle {
    tx: mpsc::UnboundedSender<ObsCmd>,
    connections: Arc<std::sync::RwLock<HashMap<String, Arc<AtomicBool>>>>,
}

// obs-websocket can identify clients while OBS is still loading its collection.
// Code 207 explicitly refuses the request before dispatch. Only retry reads.
const NOT_READY: &str = "OBS is not ready (207)";

fn retry_read(kind: &str, data: &Value) -> bool {
    kind.starts_with("Get")
        || (kind == "CallVendorRequest"
            && matches!(
                data["requestType"].as_str(),
                Some("get_outputs" | "get_canvas" | "list_targets" | "status" | "version" | "outputs")
            ))
}

/// Only our module's documented requests. Vendor data can include scene settings and access tokens.
fn module_request(kind: &str, data: &Value) -> Option<&'static str> {
    if kind != "CallVendorRequest" || data["vendorName"] != "streamerz" {
        return None;
    }
    let name = data["requestType"].as_str()?;
    [
        "version",
        "outputs",
        "profile_begin",
        "profile_read",
        "scene_links",
        "scene_adopt",
        "scene_link",
        "view_open",
        "view_close",
        "levels_open",
        "aitum_refresh",
        "transitions",
        "transition_set",
        "transition_remove",
        "vertical_transitions",
        "vertical_transition_set",
        "vertical_transition_remove",
        "vertical_transition_scene",
    ]
    .into_iter()
    .find(|&known| name == known)
}

/// The module can refuse a request even when obs-websocket reports success.
fn module_answer(kind: &str, reply: &Result<Value, String>) -> &'static str {
    let data = match reply {
        Ok(response) => &response["responseData"],
        Err(error) => {
            return match error.as_str() {
                NOT_READY => "OBS still loading (207)",
                "No vendor was found by that name." => "module missing",
                "No request was found by that name." => "request unavailable",
                "OBS request timed out" => "timed out",
                "OBS connection closed" | "OBS is not connected" | "No configured OBS connection" => "disconnected",
                "OBS request cancelled" | "OBS runner is down" => "cancelled",
                _ => "request refused",
            }
        }
    };
    if kind == "version" && data["version"].is_u64() {
        return "loaded";
    }
    if kind == "profile_begin" && data["token"].is_u64() {
        return "sampling";
    }
    match data["state"].as_str() {
        Some("ready") => "ready",
        Some("invalid") => "invalid request",
        Some("unsupported") => "unsupported",
        Some("no_scene") => "scene missing",
        Some("no_vertical") => "vertical scene missing",
        Some("no_list") => "Aitum list missing",
        Some("no_canvas") => "canvas missing",
        Some("no_input") => "no input with sound",
        Some("no_transition") => "transition missing",
        Some("conflict") => "conflict",
        Some("failed") => "change failed",
        Some("busy") => "busy",
        Some("empty") => "empty",
        Some("expired") => "expired",
        _ => "unexpected answer",
    }
}

fn log_module(kind: &str, reply: &Result<Value, String>, elapsed: Duration) {
    let state = module_answer(kind, reply);
    let Some(skipped) = crate::logs::seldom_unless_changed(kind, state, Duration::from_secs(60)) else {
        return;
    };
    let version = reply
        .as_ref()
        .ok()
        .filter(|_| state == "loaded")
        .map(|v| {
            let data = &v["responseData"];
            let mut version = format!(", protocol {}", data["version"]);
            if let Some(release) = data["release"].as_str().filter(|s| crate::addons::version(s).is_some()) {
                version.push_str(&format!(", release {release}"));
            }
            version
        })
        .unwrap_or_default();
    let line = format!(
        "OBS module: {kind}, {state}{version} in {} ms{}",
        elapsed.as_millis(),
        crate::logs::more(skipped)
    );
    match state {
        "change failed" | "timed out" | "unexpected answer" => crate::warn(line),
        _ => crate::debug(line),
    }
}

impl crate::ports::ObsPort for ObsHandle {
    fn send_request<'a>(
        &'a self,
        connection_id: Option<&'a str>,
        request_type: &'a str,
        request_data: Value,
    ) -> crate::ports::Fut<'a, Result<Value, String>> {
        Box::pin(async move {
            let module = module_request(request_type, &request_data);
            let send = |request_data| async move {
                let started = module.map(|_| std::time::Instant::now());
                let result = crate::runner::ask(
                    &self.tx,
                    crate::runner::ReplyErrors {
                        down: "OBS runner is down",
                        cancelled: "OBS request cancelled",
                        timeout: Some((Duration::from_secs(30), "OBS request timed out")),
                    },
                    |resp| ObsCmd::Request {
                        connection_id: connection_id.map(String::from),
                        request_type: request_type.to_string(),
                        request_data,
                        resp,
                    },
                )
                .await;
                if let (Some(kind), Some(started)) = (module, started) {
                    log_module(kind, &result, started.elapsed());
                }
                result
            };
            if retry_read(request_type, &request_data) {
                // The page waits for these, so not for long: `once_ready` reads again when OBS has loaded.
                let mut retries = 0;
                let started = tokio::time::Instant::now();
                while started.elapsed() < Duration::from_secs(8) {
                    let result = send(request_data.clone()).await;
                    if !matches!(&result, Err(error) if error == NOT_READY) {
                        return result;
                    }
                    tokio::time::sleep(crate::http::reconnect_delay(&mut retries, 32) / 16).await;
                }
            }
            send(request_data).await
        })
    }

    fn is_connected(&self, connection_id: Option<&str>) -> bool {
        let map = match self.connections.read() {
            Ok(m) => m,
            Err(_) => return false,
        };
        if let Some(id) = connection_id.filter(|s| !s.is_empty()) {
            map.get(id).is_some_and(|st| st.load(Ordering::Relaxed))
        } else {
            map.values().any(|st| st.load(Ordering::Relaxed))
        }
    }

    fn connect(&self, connection_id: Option<&str>) {
        let _ = self.tx.send(ObsCmd::Connect {
            connection_id: connection_id.map(String::from),
        });
    }

    fn disconnect(&self, connection_id: Option<&str>) {
        let _ = self.tx.send(ObsCmd::Disconnect {
            connection_id: connection_id.map(String::from),
        });
    }

    fn reload(&self) {
        let _ = self.tx.send(ObsCmd::Reload);
    }
}

/// Matches trigger filter criteria: empty/unspecified matches all, otherwise case-insensitive equals.
pub fn field_matches(t: &Obj, field: &str, expected: &str) -> bool {
    match t.get(field).and_then(Value::as_str) {
        None => true,
        Some(s) if s.trim().is_empty() => true,
        Some(s) => s.trim().eq_ignore_ascii_case(expected.trim()) || s.trim() == expected.trim(),
    }
}

struct ConnHandle {
    info: ObsConnInfo,
    connected: Arc<AtomicBool>,
    cmd_tx: mpsc::UnboundedSender<ConnCmd>,
    task: Option<tokio::task::AbortHandle>,
}

impl ConnHandle {
    fn is_running(&self) -> bool {
        self.task.as_ref().is_some_and(|t| !t.is_finished())
    }
}

pub fn start(engine: Rc<Engine>, cfg: &Arc<watch::Sender<Config>>) -> ObsHandle {
    let (tx, rx) = mpsc::unbounded_channel();
    let connections = Arc::new(std::sync::RwLock::new(HashMap::new()));
    let handle = ObsHandle {
        tx,
        connections: connections.clone(),
    };

    let runner = Runner {
        engine,
        cfg: cfg.clone(),
        rx,
        connections,
        conn_handles: HashMap::new(),
        conn_order: Vec::new(),
    };
    tokio::task::spawn_local(runner.run());
    handle
}

struct Runner {
    engine: Rc<Engine>,
    cfg: Arc<watch::Sender<Config>>,
    rx: mpsc::UnboundedReceiver<ObsCmd>,
    connections: Arc<std::sync::RwLock<HashMap<String, Arc<AtomicBool>>>>,
    conn_handles: HashMap<String, ConnHandle>,
    conn_order: Vec<String>,
}

impl Runner {
    async fn run(mut self) {
        self.sync_connections(true);

        while let Some(cmd) = self.rx.recv().await {
            match cmd {
                ObsCmd::Request {
                    connection_id,
                    request_type,
                    request_data,
                    resp,
                } => {
                    self.dispatch_request(connection_id.as_deref(), request_type, request_data, resp);
                }
                ObsCmd::Connect { connection_id } => {
                    self.sync_connections(false);
                    if let Some(id) = connection_id.as_deref() {
                        self.start_connection(id);
                    } else {
                        let all_ids = self.conn_order.clone();
                        for id in all_ids {
                            self.start_connection(&id);
                        }
                    }
                }
                ObsCmd::Disconnect { connection_id } => {
                    if let Some(id) = connection_id.as_deref() {
                        self.stop_connection(id);
                    } else {
                        let all_ids = self.conn_order.clone();
                        for id in all_ids {
                            self.stop_connection(&id);
                        }
                    }
                }
                ObsCmd::Reload => {
                    self.sync_connections(false);
                }
            }
        }
    }

    fn stop_connection(&mut self, id: &str) {
        crate::core::status::clear_failure(&format!("obs:{id}"));
        if let Some(h) = self.conn_handles.get_mut(id) {
            let _ = h.cmd_tx.send(ConnCmd::Disconnect);
            if !h.connected.load(Ordering::Relaxed) {
                if let Some(task) = h.task.take() {
                    task.abort();
                }
            }
        }
    }

    fn sync_connections(&mut self, auto_start: bool) {
        let obs_cfg = self.cfg.borrow().obs.clone();
        let mut active_ids = Vec::new();
        let mut restart_ids = Vec::new();

        for obj in &obs_cfg.connections {
            let mut info = ObsConnInfo::from_obj(obj);
            if info.id.is_empty() {
                info.id = crate::engine::uuid();
            }
            active_ids.push(info.id.clone());

            if !self.conn_handles.contains_key(&info.id) {
                let connected = Arc::new(AtomicBool::new(false));
                let (cmd_tx, _) = mpsc::unbounded_channel();
                if let Ok(mut map) = self.connections.write() {
                    map.insert(info.id.clone(), connected.clone());
                }

                let handle = ConnHandle {
                    info: info.clone(),
                    connected: connected.clone(),
                    cmd_tx,
                    task: None,
                };
                self.conn_handles.insert(info.id.clone(), handle);
            } else if let Some(h) = self.conn_handles.get_mut(&info.id) {
                if h.info != info {
                    crate::core::status::clear_failure(&format!("obs:{}", info.id));
                    let was_running = h.is_running();
                    let was_connected = h.connected.swap(false, Ordering::Relaxed);
                    let old_info = h.info.clone();
                    if let Some(task) = h.task.take() {
                        task.abort();
                    }
                    if was_connected {
                        fire_disconnected(&self.engine, &old_info);
                    }
                    h.info = info.clone();
                    if was_running {
                        restart_ids.push(info.id.clone());
                    }
                }
            }
        }

        // Remove deleted connections
        let mut removed_connected = Vec::new();
        self.conn_handles.retain(|id, h| {
            if !active_ids.contains(id) {
                crate::core::status::clear_failure(&format!("obs:{id}"));
                let _ = h.cmd_tx.send(ConnCmd::Disconnect);
                if let Some(task) = h.task.take() {
                    task.abort();
                }
                if h.connected.swap(false, Ordering::Relaxed) {
                    removed_connected.push(h.info.clone());
                }
                SEEN.with_borrow_mut(|m| m.remove(id));
                if let Ok(mut map) = self.connections.write() {
                    map.remove(id);
                }
                false
            } else {
                true
            }
        });
        for old_info in removed_connected {
            fire_disconnected(&self.engine, &old_info);
        }
        self.conn_order = active_ids;

        for id in restart_ids {
            self.start_connection(&id);
        }

        if auto_start {
            let ids_to_start: Vec<String> = self
                .conn_order
                .iter()
                .filter(|id| {
                    self.conn_handles
                        .get(*id)
                        .is_some_and(|h| h.info.auto_connect && !h.is_running())
                })
                .cloned()
                .collect();
            for id in ids_to_start {
                self.start_connection(&id);
            }
        }
    }

    fn start_connection(&mut self, id: &str) {
        if !self.engine.uses("obs") {
            return;
        }
        if let Some(h) = self.conn_handles.get_mut(id) {
            if h.connected.load(Ordering::Relaxed) {
                return;
            }
            if let Some(task) = h.task.take() {
                task.abort();
            }
            let (cmd_tx, mut cmd_rx) = mpsc::unbounded_channel();
            h.cmd_tx = cmd_tx;
            let engine = self.engine.clone();
            let info = h.info.clone();
            let connected = h.connected.clone();
            let task = tokio::task::spawn_local(async move {
                run_conn_loop(engine, info, connected, &mut cmd_rx).await;
            })
            .abort_handle();
            h.task = Some(task);
        }
    }

    fn select_connection(&self, connection_id: Option<&str>) -> Option<&ConnHandle> {
        if let Some(id) = connection_id.filter(|s| !s.is_empty()) {
            if let Some(h) = self.conn_handles.get(id) {
                return Some(h);
            }
            // Check by name or deterministic config index
            if let Some(h) = self
                .conn_order
                .iter()
                .filter_map(|k| self.conn_handles.get(k))
                .find(|h| h.info.name == id)
            {
                return Some(h);
            }
            if let Ok(idx) = id.parse::<usize>() {
                if let Some(h) = self.conn_order.get(idx).and_then(|k| self.conn_handles.get(k)) {
                    return Some(h);
                }
            }
        }
        // Fall back to first connected connection, or first connection in config order
        self.conn_order
            .iter()
            .filter_map(|k| self.conn_handles.get(k))
            .find(|h| h.connected.load(Ordering::Relaxed))
            .or_else(|| self.conn_order.first().and_then(|k| self.conn_handles.get(k)))
    }

    fn dispatch_request(
        &self,
        connection_id: Option<&str>,
        request_type: String,
        request_data: Value,
        resp: oneshot::Sender<Result<Value, String>>,
    ) {
        let req_id = crate::engine::uuid();
        if let Some(h) = self.select_connection(connection_id) {
            let req = ObsRequest {
                request_type,
                request_id: req_id,
                request_data,
                resp,
            };
            if let Err(mpsc::error::SendError(ConnCmd::Request(req))) = h.cmd_tx.send(ConnCmd::Request(req)) {
                let _ = req.resp.send(Err("OBS is not connected".to_string()));
            }
        } else {
            let _ = resp.send(Err("No configured OBS connection".to_string()));
        }
    }
}

/// Replies immediately to a request received while OBS is not ready; returns true if the task should exit.
fn handle_offline_cmd(cmd: Option<ConnCmd>) -> bool {
    match cmd {
        Some(ConnCmd::Request(req)) => {
            let _ = req.resp.send(Err("OBS is not connected".to_string()));
            false
        }
        Some(ConnCmd::Disconnect) | None => true,
    }
}

async fn run_conn_loop(
    engine: Rc<Engine>,
    info: ObsConnInfo,
    is_connected: Arc<AtomicBool>,
    cmd_rx: &mut mpsc::UnboundedReceiver<ConnCmd>,
) {
    let url = ws_url(&info.host, info.port);
    crate::say(format!("OBS '{}': connecting to {url}...", info.name));
    let mut attempt: u32 = 0;
    let mut last_err: Option<String> = None;

    loop {
        let connect_fut = tokio::time::timeout(Duration::from_secs(15), crate::http::ws_connect(&url));
        tokio::pin!(connect_fut);
        let connect_res = loop {
            tokio::select! {
                res = &mut connect_fut => break res,
                cmd = cmd_rx.recv() => {
                    if handle_offline_cmd(cmd) {
                        return;
                    }
                }
            }
        };

        match connect_res {
            Ok(Ok((ws, _))) => {
                let (mut sink, mut stream) = ws.split();
                let mut identified = false;
                let mut pending: HashMap<String, oneshot::Sender<Result<Value, String>>> = HashMap::new();

                // Step 1: Wait for Op 0 (Hello) and Op 2 (Identified) with a handshake timeout.
                let handshake_deadline = tokio::time::sleep(Duration::from_secs(15));
                tokio::pin!(handshake_deadline);
                let mut close_note: Option<String> = None;
                loop {
                    tokio::select! {
                        _ = &mut handshake_deadline => {
                            crate::warn(format!("OBS '{}': handshake timed out", info.name));
                            break;
                        }
                        cmd = cmd_rx.recv() => {
                            if handle_offline_cmd(cmd) {
                                let _ = tokio::time::timeout(Duration::from_secs(1), sink.close()).await;
                                return;
                            }
                        }
                        msg_opt = stream.next() => {
                            let Some(msg_res) = msg_opt else { break };
                            let msg = match msg_res {
                                Ok(m) => m,
                                Err(e) => {
                                    crate::warn(format!("OBS '{}': handshake error: {e}", info.name));
                                    break;
                                }
                            };
                            match msg {
                                Message::Ping(data) => {
                                    let _ = sink.send(Message::Pong(data)).await;
                                }
                                Message::Close(frame) => {
                                    if let Some(f) = frame {
                                        close_note = Some(format!("code {} ({})", u16::from(f.code), f.reason));
                                    }
                                    break;
                                }
                                Message::Text(txt) => {
                                    if let Ok(v) = serde_json::from_str::<Value>(&txt) {
                                        let op = v.get("op").and_then(Value::as_u64).unwrap_or(99);
                                        if op == OP_HELLO {
                                            let d = v.get("d").cloned().unwrap_or(json!({}));
                                            let ws_ver = d["obsWebSocketVersion"].as_str().unwrap_or("").to_string();
                                            let studio = d["obsStudioVersion"].as_str().unwrap_or("").to_string();
                                            SEEN.with_borrow_mut(|m| m.entry(info.id.clone()).or_default().0 = (studio, ws_ver));
                                            let auth_obj = d.get("authentication").filter(|a| a.is_object());
                                            let identify_data = if let Some(auth) = auth_obj {
                                                let salt = auth.get("salt").and_then(Value::as_str).unwrap_or("");
                                                let challenge = auth.get("challenge").and_then(Value::as_str).unwrap_or("");
                                                let auth_response = crate::servers::auth_response(&info.password, salt, challenge);
                                                json!({
                                                    "rpcVersion": 1,
                                                    "authentication": auth_response,
                                                    "eventSubscriptions": EVENT_SUBSCRIPTIONS_ALL,
                                                })
                                            } else {
                                                json!({
                                                    "rpcVersion": 1,
                                                    "eventSubscriptions": EVENT_SUBSCRIPTIONS_ALL,
                                                })
                                            };

                                            let identify_msg = json!({
                                                "op": OP_IDENTIFY,
                                                "d": identify_data,
                                            });
                                            if sink.send(Message::Text(identify_msg.to_string().into())).await.is_err() {
                                                break;
                                            }
                                        } else if op == OP_IDENTIFIED {
                                            identified = true;
                                            attempt = 0;
                                            last_err = None;
                                            is_connected.store(true, Ordering::Relaxed);
                                            crate::core::status::clear_failure(&format!("obs:{}", info.id));
                                            crate::say(format!(
                                                "OBS '{}' ({}): connected and identified at {url}",
                                                info.name, info.id
                                            ));

                                            let args = obs_args(&info);
                                            engine.fire(T_OBS_CONNECTED, "ObsConnected", "OBS Studio", "obs", &args, |t| {
                                                field_matches(t, "connectionId", &info.id)
                                            });
                                            engine.emit("Obs", "Connected", || &args);
                                            tokio::task::spawn_local(once_ready(engine.clone(), info.id.clone()));
                                            break;
                                        }
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                }

                if !identified {
                    crate::core::status::record_failure(
                        &format!("obs:{}", info.id),
                        crate::core::status::Failure::Handshake,
                    );
                    if let Some(note) = close_note {
                        crate::error(format!("OBS '{}': identification failed: {note}", info.name));
                    } else {
                        crate::error(format!("OBS '{}': identification failed", info.name));
                    }
                } else {
                    // The Studio mixer borrows this socket only while it is on screen.
                    let mut meters = crate::core::obs_studio::meter_subscription();
                    let mut subscribed = false;
                    let mut held: Option<ConnCmd> = None;
                    meters.mark_changed();
                    // Step 2: Active communication loop
                    loop {
                        tokio::select! {
                            _ = meters.changed() => {
                                let wanted = meters.borrow_and_update().as_deref() == Some(&info.id);
                                if wanted != subscribed {
                                    let mask = EVENT_SUBSCRIPTIONS_ALL | if wanted {1 << 16} else {0};
                                    let packet = json!({"op":OP_REIDENTIFY,"d":{"eventSubscriptions":mask}});
                                    if sink.send(Message::Text(packet.to_string().into())).await.is_err(){break;}
                                    subscribed = wanted;
                                }
                            }
                            cmd_opt = async { match held.take() { Some(cmd) => Some(cmd), None => cmd_rx.recv().await } } => {
                                match cmd_opt {
                                    Some(ConnCmd::Request(req)) => {
                                        let req_msg;
                                        (req_msg, held) = pack(req, cmd_rx, &mut pending).await;
                                        if sink.send(Message::Text(req_msg.to_string().into())).await.is_err() {
                                            break;
                                        }
                                    }
                                    Some(ConnCmd::Disconnect) | None => {
                                        let _ = tokio::time::timeout(Duration::from_secs(1), sink.close()).await;
                                        for (_, tx) in pending.drain() {
                                            let _ = tx.send(Err("OBS connection closed".to_string()));
                                        }
                                        crate::say(format!("OBS '{}': disconnected by user request", info.name));
                                        is_connected.store(false, Ordering::Relaxed);
                                        fire_disconnected(&engine, &info);
                                        return;
                                    }
                                }
                            }
                            msg_opt = stream.next() => {
                                match msg_opt {
                                    Some(Ok(Message::Text(txt))) => {
                                        handle_obs_message(&engine, &info, &txt, &mut pending);
                                    }
                                    Some(Ok(Message::Ping(data))) => {
                                        let _ = sink.send(Message::Pong(data)).await;
                                    }
                                    Some(Ok(Message::Close(_))) | Some(Err(_)) | None => {
                                        crate::core::status::record_failure(&format!("obs:{}", info.id), crate::core::status::Failure::Closed);
                                        crate::warn(format!("OBS '{}': connection closed", info.name));
                                        break;
                                    }
                                    _ => {}
                                }
                            }
                        }
                    }
                }

                // Cleanup on disconnect
                is_connected.store(false, Ordering::Relaxed);
                for (_, tx) in pending.drain() {
                    let _ = tx.send(Err("OBS connection closed".to_string()));
                }
                if identified {
                    fire_disconnected(&engine, &info);
                }
            }
            Ok(Err(e)) => {
                crate::core::status::record_failure(&format!("obs:{}", info.id), crate::core::status::Failure::Connect);
                let msg = e.to_string();
                if last_err.as_deref() != Some(msg.as_str()) {
                    crate::warn(format!("OBS '{}': failed to connect to {url}: {msg}", info.name));
                    last_err = Some(msg);
                }
            }
            Err(_) => {
                crate::core::status::record_failure(&format!("obs:{}", info.id), crate::core::status::Failure::Connect);
                let msg = "connection timed out".to_string();
                if last_err.as_deref() != Some(msg.as_str()) {
                    crate::warn(format!("OBS '{}': failed to connect to {url}: {msg}", info.name));
                    last_err = Some(msg);
                }
            }
        }

        if !info.reconnect {
            break;
        }

        attempt = attempt.saturating_add(1);
        let wait = tokio::time::sleep(reconnect_delay(info.retry_interval, attempt));
        tokio::pin!(wait);
        loop {
            tokio::select! {
                _ = &mut wait => break,
                cmd = cmd_rx.recv() => {
                    if handle_offline_cmd(cmd) {
                        return;
                    }
                }
            }
        }
    }
}

/// A connection's (OBS Studio version, obs-websocket version), and its program scene.
type Seen = ((String, String), String);

#[derive(Clone, Debug, Default)]
pub struct SceneDestination {
    pub name: String,
    pub uuid: String,
    pub canvas: String,
    pub canvas_name: String,
}
impl From<&str> for SceneDestination {
    fn from(name: &str) -> Self {
        Self {
            name: name.into(),
            ..Default::default()
        }
    }
}

fn destinations(list: &Value, canvas: &Value) -> Vec<SceneDestination> {
    list["scenes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| {
            Some(SceneDestination {
                name: s["sceneName"].as_str()?.to_owned(),
                uuid: s["sceneUuid"].as_str().unwrap_or_default().into(),
                canvas: canvas["canvasUuid"].as_str().unwrap_or_default().into(),
                canvas_name: canvas["canvasName"].as_str().unwrap_or_default().into(),
            })
        })
        .collect()
}

const CATALOG_SCENES: u8 = 1 << 0;
const CATALOG_INPUTS: u8 = 1 << 1;
const CATALOG_OUTPUTS: u8 = 1 << 2;
const CATALOG_ALL: u8 = CATALOG_SCENES | CATALOG_INPUTS | CATALOG_OUTPUTS;

#[derive(Default)]
struct CatalogSync {
    running: bool,
    pending: u8,
}

thread_local! {
    static SEEN: std::cell::RefCell<HashMap<String, Seen>> = Default::default();
    static SCENE_LISTS: std::cell::RefCell<HashMap<String, Vec<SceneDestination>>> = Default::default();
    static CATALOG: std::cell::RefCell<HashMap<String, CatalogSync>> = Default::default();
}

/// Last program scene received from this explicit connection, without a request or a poll.
pub fn current_scene(connection: &str) -> Option<String> {
    SEEN.with_borrow(|seen| {
        seen.get(connection)
            .map(|(_, scene)| scene.clone())
            .filter(|scene| !scene.is_empty())
    })
}

/// All scenes known for a connection (populated on connect; empty until the catalog arrives).
pub fn scenes_for(connection: &str) -> Vec<SceneDestination> {
    SCENE_LISTS.with_borrow(|m| m.get(connection).cloned().unwrap_or_default())
}

#[cfg(test)]
pub fn seed_scenes_for_test(connection: &str, scenes: Vec<SceneDestination>) {
    SCENE_LISTS.with_borrow_mut(|m| m.insert(connection.to_owned(), scenes));
}

#[cfg(test)]
pub fn seed_current_scene_for_test(connection: &str, scene: &str) {
    SEEN.with_borrow_mut(|m| m.entry(connection.to_owned()).or_default().1 = scene.to_owned());
}

/// Streamer.bot's obs.* variables for a connection (and the old names Streamerz used).
fn obs_args(info: &ObsConnInfo) -> Obj {
    let ((studio, ws), _) = SEEN.with_borrow(|m| m.get(&info.id).cloned().unwrap_or_default());
    let mut a = Obj::new();
    for (k, v) in [
        ("obs.id", info.id.clone()),
        ("obs.name", info.name.clone()),
        ("obs.host", format!("{}:{}", info.host, info.port)),
        ("obs.studioVersion", studio),
        ("obs.websocketVersion", ws),
        ("connectionId", info.id.clone()),
        ("connectionName", info.name.clone()),
    ] {
        a.insert(k.into(), v.into());
    }
    a
}

/// Reads what OBS has once it finished loading. It takes connections before that and refuses every
/// request, for as long as a plugin's own window waits for an answer. It never says when it is over,
/// so one small question asks, and only while it is refused.
async fn once_ready(engine: Rc<Engine>, connection: String) {
    let Some(obs) = engine.obs() else { return };
    let mut retries = 0;
    while let Err(error) = obs.send_request(Some(&connection), "GetVersion", json!({})).await {
        if error != NOT_READY {
            break;
        }
        tokio::time::sleep(crate::http::reconnect_delay(&mut retries, 20) / 4).await;
    }
    // Closed meanwhile: the next connection asks again.
    if !obs.is_connected(Some(&connection)) {
        return;
    }
    crate::core::preflight::on_obs_connected(&engine, &connection);
    crate::core::face::returned(&engine, &connection);
    schedule_catalog(&engine, &connection, CATALOG_ALL);
    if retries > 0 && crate::core::obs_studio::active() {
        // The page is open, and read nothing yet.
        crate::core::obs_studio::refresh(&engine).await;
        crate::host::changed();
    }
}

/// Coalesces rapid scene/input bursts per connection into one scoped catalog refresh.
fn schedule_catalog(engine: &Rc<Engine>, connection: &str, mask: u8) {
    let start = CATALOG.with_borrow_mut(|all| {
        let entry = all.entry(connection.to_owned()).or_default();
        entry.pending |= mask;
        if entry.running {
            false
        } else {
            entry.running = true;
            true
        }
    });
    if !start {
        return;
    }
    let engine = engine.clone();
    let connection = connection.to_owned();
    tokio::task::spawn_local(async move {
        // Let events arriving in the same tick merge before issuing requests.
        tokio::task::yield_now().await;
        loop {
            let mask = CATALOG.with_borrow_mut(|all| {
                let Some(entry) = all.get_mut(&connection) else {
                    return 0;
                };
                let next = std::mem::take(&mut entry.pending);
                if next == 0 {
                    all.remove(&connection);
                }
                next
            });
            if mask == 0 {
                break;
            }
            publish_catalog(&engine, &connection, mask).await;
        }
    });
}

/// Reads OBS's scenes, inputs and outputs into the catalog (the editors' pickers).
async fn publish_catalog(engine: &Rc<Engine>, connection: &str, mask: u8) {
    let Some(obs) = engine.obs() else { return };
    let names = |v: &Value, list: &str, key: &str| -> Vec<(String, String)> {
        v[list]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|x| x[key].as_str())
            .map(|n| (n.to_string(), n.to_string()))
            .collect()
    };
    let want_scenes = mask & CATALOG_SCENES != 0;
    let want_inputs = mask & CATALOG_INPUTS != 0;
    let want_outputs = mask & CATALOG_OUTPUTS != 0;
    let version = crate::core::obs_studio::generation(connection);
    let ask_if = |on: bool, kind: &'static str| {
        let obs = obs.clone();
        async move {
            if on {
                obs.send_request(Some(connection), kind, json!({})).await.ok()
            } else {
                None
            }
        }
    };
    let (scene_list, canvas_list, input_list, output_list) = tokio::join!(
        ask_if(want_scenes, "GetSceneList"),
        ask_if(want_scenes, "GetCanvasList"),
        ask_if(want_inputs, "GetInputList"),
        ask_if(want_outputs, "GetOutputList"),
    );
    if let Some(v) = scene_list {
        if let Some(scene) = v["currentProgramSceneName"].as_str() {
            SEEN.with_borrow_mut(|seen| seen.entry(connection.to_owned()).or_default().1 = scene.to_owned());
        }
        let mut scenes = destinations(&v, &Value::Null);
        crate::catalog::set("obs.scenes", names(&v, "scenes", "sceneName"));
        // The main catalog remains compatible with action pickers. Browser
        // sources can also be placed on an OBS 33 auxiliary canvas.
        if let Some(all) = canvas_list {
            let aux: Vec<&Value> = all["canvases"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|c| !crate::core::obs_studio::is_main_canvas(c) && c["canvasUuid"].is_string())
                .collect();
            let extra = futures_util::future::join_all(aux.iter().map(|canvas| {
                let obs = obs.clone();
                let data = json!({"canvasUuid": canvas["canvasUuid"]});
                async move { obs.send_request(Some(connection), "GetSceneList", data).await.ok() }
            }))
            .await;
            for (canvas, other) in aux.into_iter().zip(extra) {
                if let Some(other) = other {
                    scenes.extend(destinations(&other, canvas));
                }
            }
        }
        if crate::core::obs_studio::generation(connection) == version && obs.is_connected(Some(connection)) {
            SCENE_LISTS.with_borrow_mut(|m| m.insert(connection.to_owned(), scenes));
        }
    }
    if let Some(v) = input_list {
        crate::catalog::set("obs.sources", names(&v, "inputs", "inputName"));
    }
    // Outputs by name, for the Output sub-action (multistream and vertical canvas plugins add theirs).
    if let Some(v) = output_list {
        crate::catalog::set("obs.outputs", names(&v, "outputs", "outputName"));
    }
}

fn fire_disconnected(engine: &Rc<Engine>, info: &ObsConnInfo) {
    crate::core::outputs::reset_connection(&info.id);
    crate::core::outputs::forget_streaming(&info.id);
    crate::core::obs_studio::disconnected(&info.id);
    crate::core::stream::outputs_changed(engine);
    let args = obs_args(info);
    SEEN.with_borrow_mut(|m| {
        if let Some(entry) = m.get_mut(&info.id) {
            entry.1.clear();
        }
    });
    SCENE_LISTS.with_borrow_mut(|m| {
        m.remove(&info.id);
    });
    CATALOG.with_borrow_mut(|m| {
        m.remove(&info.id);
    });
    engine.fire(T_OBS_DISCONNECTED, "ObsDisconnected", "OBS Studio", "obs", &args, |t| {
        field_matches(t, "connectionId", &info.id)
    });
    engine.emit("Obs", "Disconnected", || &args);
}

pub(crate) fn handle_obs_message(
    engine: &Rc<Engine>,
    info: &ObsConnInfo,
    txt: &str,
    pending: &mut HashMap<String, oneshot::Sender<Result<Value, String>>>,
) {
    // High-volume audio never enters the general trigger or JSON event paths.
    if txt.contains("InputVolumeMeters") {
        #[derive(Deserialize)]
        struct Packet<'a> {
            op: u64,
            #[serde(borrow)]
            d: Event<'a>,
        }
        #[derive(Deserialize)]
        struct Event<'a> {
            #[serde(rename = "eventType")]
            kind: &'a str,
            #[serde(rename = "eventData", borrow)]
            data: Audio<'a>,
        }
        #[derive(Deserialize)]
        struct Audio<'a> {
            #[serde(borrow)]
            inputs: &'a serde_json::value::RawValue,
        }
        if let Ok(packet) = serde_json::from_str::<Packet>(txt) {
            if packet.op == OP_EVENT && packet.d.kind == "InputVolumeMeters" {
                crate::core::obs_studio::meter_event(&info.id, packet.d.data.inputs);
                return;
            }
        }
    }
    let mut v: Value = match serde_json::from_str(txt) {
        Ok(val) => val,
        Err(_) => return,
    };
    let op = v.get("op").and_then(Value::as_u64).unwrap_or(99);
    let d = match v.get_mut("d") {
        Some(val) => val,
        None => return,
    };

    match op {
        OP_EVENT => {
            let event_type = d.get("eventType").and_then(Value::as_str).unwrap_or("");
            let event_data = d.get("eventData").and_then(Value::as_object);
            // These are local, opt-in signals. Keep them out of generic OBS
            // events, WebSocket broadcasts and their raw argument history.
            if event_type == "VendorEvent" && d["eventData"]["vendorName"] == crate::core::face::VENDOR {
                let event = &d["eventData"];
                crate::core::face::event(
                    engine,
                    &info.id,
                    event["eventType"].as_str().unwrap_or(""),
                    &event["eventData"],
                );
                return;
            }
            if matches!(event_type, "CurrentSceneCollectionChanged" | "InputCreated") {
                crate::core::face::returned(engine, &info.id);
            }
            crate::core::outputs::observe(&info.id, event_type, &d["eventData"]);
            crate::core::obs_studio::observe(&info.id, event_type, &d["eventData"]);
            // A multistream or vertical output that started or stopped changes what is streamed.
            // Aitum output_started is already discovered by preflight::on_obs_stream_starting below.
            if event_type == "VendorEvent" {
                let vendor = d.pointer("/eventData/vendorName").and_then(Value::as_str).unwrap_or("");
                let kind = d.pointer("/eventData/eventType").and_then(Value::as_str).unwrap_or("");
                let handled_by_preflight =
                    (vendor == "aitum-multistream" || vendor == "aitum-stream-suite") && kind == "output_started";
                if kind.contains("start") || kind.contains("stop") || kind.contains("reconnect") {
                    // A plugin makes its outputs as they start: the editors' picker offers them from then on.
                    schedule_catalog(engine, &info.id, CATALOG_OUTPUTS);
                    if !handled_by_preflight {
                        crate::core::stream::outputs_changed(engine);
                    }
                }
            }

            // Every field twice, and OBS says a lot while a scene is arranged: only build event args
            // when they are read, by an event with a trigger of its own or by whoever hears them all.
            let specific = matches!(
                event_type,
                "CurrentProgramSceneChanged" | "StreamStateChanged" | "RecordStateChanged" | "VendorEvent"
            );
            let read = specific || engine.fires(T_OBS_EVENT) || engine.listening("Obs", "Event");
            let mut args = if read {
                let mut args = obs_args(info);
                args.insert("eventType".into(), event_type.to_string().into());
                if let Some(data) = event_data {
                    for (k, val) in data {
                        args.insert(k.clone(), val.clone());
                        args.insert(format!("obsEvent.{k}"), val.clone());
                    }
                }
                // Keep obsEvent.eventType as the outer OBS event type even when eventData has its own eventType.
                args.insert("obsEvent.eventType".into(), event_type.to_string().into());

                // Fire 14003: ObsEvent
                let ev_type_owned = event_type.to_string();
                let info_id = info.id.clone();
                engine.fire(T_OBS_EVENT, "ObsEvent", "OBS Studio", "obs", &args, move |t| {
                    field_matches(t, "connectionId", &info_id) && field_matches(t, "eventType", &ev_type_owned)
                });
                engine.emit("Obs", "Event", || &args);
                Some(args)
            } else {
                None
            };

            // Specific triggers
            match event_type {
                "CurrentProgramSceneChanged" => {
                    crate::core::obs_studio::program_changed(engine, &info.id, &d["eventData"]);
                    let scene_name = d
                        .pointer("/eventData/sceneName")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    let info_id = info.id.clone();
                    let scene_clone = scene_name.clone();
                    let mut scene_args = args.take().unwrap_or_default();
                    let old = SEEN.with_borrow_mut(|m| {
                        std::mem::replace(&mut m.entry(info.id.clone()).or_default().1, scene_name.clone())
                    });
                    scene_args.insert("obs.sceneName".into(), scene_name.clone().into());
                    scene_args.insert("obs.oldSceneName".into(), old.into());
                    scene_args.insert("sceneName".into(), scene_name.into());
                    engine.fire(
                        T_OBS_SCENE_CHANGED,
                        "ObsSceneChanged",
                        "OBS Studio",
                        "obs",
                        &scene_args,
                        move |t| {
                            field_matches(t, "connectionId", &info_id) && field_matches(t, "sceneName", &scene_clone)
                        },
                    );
                    engine.emit("Obs", "SceneChanged", || &scene_args);
                }
                // The scenes and sources the editors offer follow what OBS has.
                "CurrentSceneCollectionChanged" => {
                    schedule_catalog(engine, &info.id, CATALOG_ALL);
                }
                "SceneListChanged" | "SceneCreated" | "SceneRemoved" | "SceneNameChanged" => {
                    schedule_catalog(engine, &info.id, CATALOG_SCENES);
                }
                "InputCreated" | "InputRemoved" | "InputNameChanged" => {
                    schedule_catalog(engine, &info.id, CATALOG_INPUTS);
                }
                "StreamStateChanged" => {
                    // Starting and stopping are their own states (outputActive false while starting).
                    let state = d
                        .pointer("/eventData/outputState")
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    if state == "OBS_WEBSOCKET_OUTPUT_STARTING" {
                        crate::core::preflight::on_obs_stream_starting(engine, &info.id, None);
                        return;
                    }
                    crate::core::stream::outputs_changed(engine);
                    if state != "OBS_WEBSOCKET_OUTPUT_STARTED" && state != "OBS_WEBSOCKET_OUTPUT_STOPPED" {
                        return;
                    }
                    let active = state == "OBS_WEBSOCKET_OUTPUT_STARTED";
                    let info_id = info.id.clone();
                    let args = args.unwrap_or_default();
                    if active {
                        engine.notify_stream_started();
                        engine.fire(
                            T_OBS_STREAMING_STARTED,
                            "ObsStreamingStarted",
                            "OBS Studio",
                            "obs",
                            &args,
                            move |t| field_matches(t, "connectionId", &info_id),
                        );
                        engine.emit("Obs", "StreamingStarted", || &args);
                    } else {
                        engine.fire(
                            T_OBS_STREAMING_STOPPED,
                            "ObsStreamingStopped",
                            "OBS Studio",
                            "obs",
                            &args,
                            move |t| field_matches(t, "connectionId", &info_id),
                        );
                        engine.emit("Obs", "StreamingStopped", || &args);
                    }
                }
                "RecordStateChanged" => {
                    // Starting and stopping are their own states (outputActive false while starting).
                    let state = d
                        .pointer("/eventData/outputState")
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    crate::core::stream::outputs_changed(engine);
                    if state != "OBS_WEBSOCKET_OUTPUT_STARTED" && state != "OBS_WEBSOCKET_OUTPUT_STOPPED" {
                        return;
                    }
                    let active = state == "OBS_WEBSOCKET_OUTPUT_STARTED";
                    let info_id = info.id.clone();
                    let args = args.unwrap_or_default();
                    if active {
                        engine.fire(
                            T_OBS_RECORDING_STARTED,
                            "ObsRecordingStarted",
                            "OBS Studio",
                            "obs",
                            &args,
                            move |t| field_matches(t, "connectionId", &info_id),
                        );
                        engine.emit("Obs", "RecordingStarted", || &args);
                    } else {
                        engine.fire(
                            T_OBS_RECORDING_STOPPED,
                            "ObsRecordingStopped",
                            "OBS Studio",
                            "obs",
                            &args,
                            move |t| field_matches(t, "connectionId", &info_id),
                        );
                        engine.emit("Obs", "RecordingStopped", || &args);
                    }
                }
                "VendorEvent" => {
                    let vendor_name = d
                        .pointer("/eventData/vendorName")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    let v_ev_type = d
                        .pointer("/eventData/eventType")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    if (vendor_name == "aitum-multistream" || vendor_name == "aitum-stream-suite")
                        && v_ev_type == "output_started"
                    {
                        let out_name = d
                            .pointer("/eventData/eventData/name")
                            .or_else(|| d.pointer("/eventData/eventData/output_name"))
                            .and_then(Value::as_str);
                        crate::core::preflight::on_obs_stream_starting(engine, &info.id, out_name);
                    }
                    let info_id = info.id.clone();
                    let mut args = args.take().unwrap_or_default();
                    args.insert("obsVendorEvent.vendor".into(), vendor_name.clone().into());
                    args.insert("obsVendorEvent.event".into(), v_ev_type.clone().into());
                    let vendor_clone = vendor_name.clone();
                    let v_type_clone = v_ev_type.clone();
                    engine.fire(
                        T_OBS_VENDOR_EVENT,
                        "ObsVendorEvent",
                        "OBS Studio",
                        "obs",
                        &args,
                        move |t| {
                            field_matches(t, "connectionId", &info_id)
                                && field_matches(t, "vendorName", &vendor_clone)
                                && field_matches(t, "eventType", &v_type_clone)
                        },
                    );
                    engine.emit("Obs", "VendorEvent", || &args);
                }
                _ => {}
            }
        }
        OP_REQUEST_RESPONSE => {
            answered(d, pending);
        }
        OP_REQUEST_BATCH_RESPONSE => {
            // Questions that went together (`pack`).
            for each in d.get_mut("results").and_then(Value::as_array_mut).into_iter().flatten() {
                answered(each, pending);
            }
        }
        _ => {}
    }
}

/// Hands OBS's answer to whoever asked.
fn answered(d: &mut Value, pending: &mut HashMap<String, oneshot::Sender<Result<Value, String>>>) {
    let req_id = d.get("requestId").and_then(Value::as_str).unwrap_or("");
    if let Some(resp_tx) = pending.remove(req_id) {
        let status = d.get("requestStatus");
        let success = status
            .and_then(|s| s.get("result"))
            .and_then(Value::as_bool)
            .unwrap_or(false);
        if success {
            let resp_data = d.get_mut("responseData").map(Value::take).unwrap_or(Value::Null);
            let _ = resp_tx.send(Ok(resp_data));
        } else {
            let comment = status
                .and_then(|s| s.get("comment"))
                .and_then(Value::as_str)
                .unwrap_or("OBS request returned error");
            let what = d.get("requestType").and_then(Value::as_str).unwrap_or("request");
            let code = status.and_then(|s| s.get("code")).and_then(Value::as_u64).unwrap_or(0);
            if code == 207 {
                let _ = resp_tx.send(Err(NOT_READY.into()));
                return;
            }
            if !is_capability_answer(what, code, comment) {
                crate::error(format!("OBS {what}: {comment}"));
            }
            let _ = resp_tx.send(Err(comment.to_string()));
        }
    }
}

/// A failed request that only says what OBS can't do here, returned to the caller and never logged: a
/// screenshot, an absent optional vendor, or a read of something this OBS doesn't have (604, invalid
/// resource state: no virtual camera without v4l2loopback, a camera with no sound for GetInputVolume).
fn is_capability_answer(what: &str, code: u64, comment: &str) -> bool {
    const INVALID_RESOURCE_STATE: u64 = 604;
    crate::core::obs_layout::is_screenshot(what)
        || (what == "CallVendorRequest"
            && matches!(
                comment,
                "No vendor was found by that name." | "No request was found by that name."
            ))
        || (what.starts_with("Get") && code == INVALID_RESOURCE_STATE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn module_log_uses_only_known_requests_and_states() {
        let request = |name: &str| {
            module_request(
                "CallVendorRequest",
                &json!({"vendorName":"streamerz","requestType":name}),
            )
        };
        assert_eq!(request("outputs"), Some("outputs"));
        assert_eq!(request("secret"), None);
        assert_eq!(
            module_request(
                "CallVendorRequest",
                &json!({"vendorName":"another","requestType":"outputs"})
            ),
            None
        );
        let answer = |data: Value| module_answer("view_open", &Ok(json!({"responseData":data})));
        assert_eq!(answer(json!({"state":"no_scene","name":"secret"})), "scene missing");
        assert_eq!(answer(json!({"state":"secret"})), "unexpected answer");
        assert_eq!(
            module_answer("version", &Err("No vendor was found by that name.".into())),
            "module missing"
        );
        assert_eq!(
            module_answer("outputs", &Err(NOT_READY.into())),
            "OBS still loading (207)"
        );
        assert_eq!(module_answer("outputs", &Err("secret".into())), "request refused");
    }

    #[tokio::test]
    async fn startup_refusals_retry_reads_and_never_replay_changes() {
        use crate::ports::ObsPort;
        let (tx, mut rx) = mpsc::unbounded_channel();
        let obs = ObsHandle {
            tx,
            connections: Default::default(),
        };
        let answer = async {
            for (kind, code) in [
                ("GetSceneList", 207),
                ("GetSceneList", 100),
                ("CallVendorRequest", 207),
                ("CallVendorRequest", 100),
                ("StopStream", 207),
            ] {
                let Some(ObsCmd::Request { request_type, resp, .. }) = rx.recv().await else {
                    panic!()
                };
                assert_eq!(kind, request_type);
                answered(
                    &mut json!({"requestId":"r","requestStatus":{"result":code==100,"code":code},"responseData":{"ready":true}}),
                    &mut HashMap::from([("r".into(), resp)]),
                );
            }
        };
        let request = async {
            for (kind, data) in [
                ("GetSceneList", json!({})),
                ("CallVendorRequest", json!({"requestType":"get_outputs"})),
            ] {
                assert_eq!(obs.send_request(None, kind, data).await.unwrap()["ready"], true);
            }
            assert_eq!(
                obs.send_request(None, "StopStream", Value::Null).await.unwrap_err(),
                NOT_READY
            );
            assert!(!retry_read("CallVendorRequest", &json!({"requestType":"start_output"})));
        };
        tokio::join!(answer, request);
    }

    #[test]
    fn what_obs_has_is_read_once_it_finished_loading_however_long_that_takes() {
        crate::engine::tests::run(async {
            struct Loading(std::cell::Cell<u32>, std::cell::RefCell<Vec<String>>);
            impl crate::ports::ObsPort for Loading {
                fn send_request<'a>(
                    &'a self,
                    _: Option<&'a str>,
                    kind: &'a str,
                    _: Value,
                ) -> crate::ports::Fut<'a, Result<Value, String>> {
                    self.1.borrow_mut().push(kind.into());
                    let left = self.0.get();
                    self.0.set(left.saturating_sub(1));
                    Box::pin(async move {
                        if left > 0 {
                            Err(NOT_READY.into())
                        } else {
                            Ok(json!({}))
                        }
                    })
                }
                fn is_connected(&self, _: Option<&str>) -> bool {
                    true
                }
                fn connect(&self, _: Option<&str>) {}
                fn disconnect(&self, _: Option<&str>) {}
                fn reload(&self) {}
            }
            let obs = Rc::new(Loading(std::cell::Cell::new(2), Default::default()));
            let engine = crate::engine::tests::engine(json!({"actions":[]}));
            engine.set_obs(obs.clone());
            once_ready(engine.clone(), "loading".into()).await;
            assert_eq!(
                obs.1.borrow()[..3],
                ["GetVersion"; 3],
                "nothing else is asked while it loads"
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
            for kind in ["GetSceneList", "GetInputList", "GetOutputList"] {
                assert!(obs.1.borrow().iter().any(|k| k == kind), "{kind} was not read");
            }
        });
    }

    #[tokio::test]
    async fn questions_asked_together_go_in_one_message_and_changes_alone_in_their_turn() {
        let (line, mut rx) = mpsc::unbounded_channel();
        let ask = |kind: &str, id: &str| {
            let (resp, answer) = oneshot::channel();
            let _ = line.send(ConnCmd::Request(ObsRequest {
                request_type: kind.into(),
                request_id: id.into(),
                request_data: json!({"n": id}),
                resp,
            }));
            answer
        };
        let next = |cmd: Option<ConnCmd>| match cmd {
            Some(ConnCmd::Request(req)) => req,
            _ => panic!("a request"),
        };
        let mut pending = HashMap::new();
        let (first, second) = (ask("GetStats", "1"), ask("GetVersion", "2"));
        let _change = ask("SetCurrentProgramScene", "3");
        let _later = ask("GetSceneList", "4");
        let _picture = ask("GetSourceScreenshot", "5");
        let (message, held) = pack(next(rx.recv().await), &mut rx, &mut pending).await;
        assert_eq!(message["op"], OP_REQUEST_BATCH);
        let kinds = |m: &Value| -> Vec<String> {
            let list = m["d"]["requests"].as_array().unwrap();
            list.iter()
                .map(|r| r["requestType"].as_str().unwrap().to_owned())
                .collect()
        };
        assert_eq!(kinds(&message), ["GetStats", "GetVersion"]);
        // The change waits for its turn, alone, and what was asked after it stays after it.
        let (message, none) = pack(next(held), &mut rx, &mut pending).await;
        assert_eq!((message["op"].as_u64(), none.is_none()), (Some(OP_REQUEST), true));
        assert_eq!(message["d"]["requestType"], "SetCurrentProgramScene");
        // A picture takes long: nothing waits for it.
        let (message, held) = pack(next(rx.recv().await), &mut rx, &mut pending).await;
        assert_eq!(message["d"]["requestType"], "GetSceneList");
        assert_eq!(next(held).request_type, "GetSourceScreenshot");
        // Each gets its own answer, also when OBS refused one of them.
        let results = json!([
            {"requestType": "GetStats", "requestId": "1", "requestStatus": {"result": true, "code": 100}, "responseData": {"cpuUsage": 1}},
            {"requestType": "GetVersion", "requestId": "2", "requestStatus": {"result": false, "code": 604, "comment": "no"}},
        ]);
        let answer = json!({"op": OP_REQUEST_BATCH_RESPONSE, "d": {"requestId": "packed:1", "results": results}});
        let info = ObsConnInfo {
            id: "obs1".into(),
            name: "OBS".into(),
            host: "127.0.0.1".into(),
            port: 0,
            password: String::new(),
            auto_connect: true,
            reconnect: true,
            retry_interval: 5,
            version: 5,
        };
        let engine = crate::engine::tests::engine(json!({}));
        handle_obs_message(&engine, &info, &answer.to_string(), &mut pending);
        assert_eq!(first.await.unwrap().unwrap()["cpuUsage"], 1);
        assert_eq!(second.await.unwrap(), Err("no".into()));
    }

    #[test]
    fn what_obs_cannot_do_here_is_not_logged_as_an_error() {
        // OBS 33 without v4l2loopback, and a camera with no sound.
        assert!(is_capability_answer(
            "GetVirtualCamStatus",
            604,
            "VirtualCam is not available."
        ));
        assert!(is_capability_answer(
            "GetInputVolume",
            604,
            "The specified input does not support audio."
        ));
        assert!(is_capability_answer(
            "CallVendorRequest",
            400,
            "No vendor was found by that name."
        ));
        // A change that fails, or a read of something gone, is still an error.
        assert!(!is_capability_answer(
            "StartVirtualCam",
            604,
            "VirtualCam is not available."
        ));
        assert!(!is_capability_answer(
            "GetInputVolume",
            600,
            "No source was found by the name of `x`."
        ));
    }

    #[test]
    fn obs_conn_info_defaults() {
        let mut obj = Obj::new();
        obj.insert("name".into(), "Main OBS".into());
        obj.insert("port".into(), 4455.into());
        let info = ObsConnInfo::from_obj(&obj);
        assert_eq!(info.name, "Main OBS");
        assert_eq!(info.host, "127.0.0.1");
        assert_eq!(info.port, 4455);
        assert!(info.auto_connect);
        assert!(info.reconnect);
        assert_eq!(info.version, 5);
    }

    #[test]
    fn obs_field_matches() {
        let mut t = Obj::new();
        assert!(field_matches(&t, "connectionId", "conn-1"));

        t.insert("connectionId".into(), "".into());
        assert!(field_matches(&t, "connectionId", "conn-1"));

        t.insert("connectionId".into(), "conn-1".into());
        assert!(field_matches(&t, "connectionId", "conn-1"));
        assert!(!field_matches(&t, "connectionId", "conn-2"));

        t.insert("sceneName".into(), "Gaming".into());
        assert!(field_matches(&t, "sceneName", "gaming"));
        assert!(!field_matches(&t, "sceneName", "Just Chatting"));
    }

    #[test]
    fn obs_auth_challenge_response() {
        // Known obs-websocket v5 example test
        let pass = "supersecretpassword";
        let salt = "lM1GncleQOaCu9lT1yeUZhFYnqhsLLP1G5lAGo3ixaI=";
        let challenge = "+IxH4CnCiqpX1rM9scsNynZzbOe4KhDeYcTNS3PDaeY=";
        let expected = "1Ct943GAT+6YQUUX47Ia/ncufilbe6+oD6lY+5kaCu4=";
        assert_eq!(crate::servers::auth_response(pass, salt, challenge), expected);
        // Empty and Unicode passwords still produce valid 44-char base64 SHA-256 digests.
        let empty = crate::servers::auth_response("", salt, challenge);
        let unicode = crate::servers::auth_response("pässwörd 🎬", salt, challenge);
        assert_eq!(empty.len(), 44);
        assert_eq!(unicode.len(), 44);
        assert_ne!(empty, unicode);
        assert_ne!(empty, expected);
    }

    #[test]
    fn obs_conn_info_and_url_edge_cases() {
        let mut obj = Obj::new();
        obj.insert("port".into(), 70000.into());
        obj.insert("password".into(), " keep spaces ".into());
        obj.insert("retryInterval".into(), (-5).into());
        obj.insert("version".into(), 999.into());
        let info = ObsConnInfo::from_obj(&obj);
        assert_eq!(info.port, 4455, "port above u16::MAX falls back to default");
        assert_eq!(info.password, " keep spaces ");
        assert_eq!(info.retry_interval, 1);
        assert_eq!(info.version, 255);

        assert_eq!(ws_url("127.0.0.1", 4455), "ws://127.0.0.1:4455");
        assert_eq!(ws_url("", 4455), "ws://127.0.0.1:4455");
        assert_eq!(ws_url("::1", 4455), "ws://[::1]:4455");
        assert_eq!(ws_url("[::1]", 4455), "ws://[::1]:4455");
    }

    #[test]
    fn reconnect_delay_backs_off_with_cap() {
        let seq: Vec<u64> = (1..=6).map(|n| reconnect_delay(5, n).as_secs()).collect();
        assert_eq!(seq, [5, 10, 20, 40, 60, 60]);
        assert_eq!(reconnect_delay(0, 1).as_secs(), 1);
        assert_eq!(reconnect_delay(120, 1).as_secs(), 120);
        assert_eq!(reconnect_delay(120, 5).as_secs(), 120);
    }

    #[test]
    fn responses_reach_who_asked() {
        let (tx, _rx) = watch::channel(Config::default());
        let engine = Engine::new(Arc::new(tx), |_| {});
        let info = ObsConnInfo::from_obj(&Obj::new());
        let mut pending = HashMap::new();

        let (ok_tx, mut ok_rx) = oneshot::channel();
        let (err_tx, mut err_rx) = oneshot::channel();
        pending.insert("r1".into(), ok_tx);
        pending.insert("r2".into(), err_tx);
        let (third_tx, mut third) = oneshot::channel();
        let (fourth_tx, mut fourth) = oneshot::channel();
        pending.insert("r3".into(), third_tx);
        pending.insert("r4".into(), fourth_tx);

        // Unknown request id leaves real pending requests untouched.
        handle_obs_message(
            &engine,
            &info,
            &json!({"op": OP_REQUEST_RESPONSE, "d": {"requestId": "other", "requestStatus": {"result": true}}})
                .to_string(),
            &mut pending,
        );
        assert_eq!(pending.len(), 4);

        handle_obs_message(
            &engine,
            &info,
            &json!({
                "op": OP_REQUEST_RESPONSE,
                "d": {
                    "requestType": "GetVersion",
                    "requestId": "r1",
                    "requestStatus": {"result": true, "code": 100},
                    "responseData": {"obsVersion": "31.0.0"}
                }
            })
            .to_string(),
            &mut pending,
        );
        assert_eq!(ok_rx.try_recv().unwrap().unwrap()["obsVersion"], "31.0.0");

        handle_obs_message(
            &engine,
            &info,
            &json!({
                "op": OP_REQUEST_RESPONSE,
                "d": {
                    "requestType": "SetCurrentProgramScene",
                    "requestId": "r2",
                    "requestStatus": {"result": false, "code": 600, "comment": "No scene found"}
                }
            })
            .to_string(),
            &mut pending,
        );
        assert_eq!(err_rx.try_recv().unwrap().unwrap_err(), "No scene found");

        handle_obs_message(
            &engine,
            &info,
            &json!({
                "op": OP_REQUEST_BATCH_RESPONSE,
                "d": {
                    "requestId": "packed:r3",
                    "results": [
                        {"requestId": "r3", "requestStatus": {"result": true}, "responseData": {"n": 3}},
                        {"requestId": "r4", "requestStatus": {"result": false, "comment": "No source"}}
                    ]
                }
            })
            .to_string(),
            &mut pending,
        );
        assert_eq!(third.try_recv().unwrap().unwrap()["n"], 3);
        assert_eq!(fourth.try_recv().unwrap().unwrap_err(), "No source");
        assert!(pending.is_empty());
    }

    #[test]
    fn vendor_event_and_record_states_and_disconnect_clears_scene() {
        use crate::engine::tests::{action, engine, log, run};
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mk = |id: &str, code: u32, msg: &str, extra: Value| {
            let mut a = action(id, id, json!([log(msg)]));
            let mut t = extra;
            t["id"] = "t".into();
            t["type"] = code.into();
            t["enabled"] = true.into();
            a["triggers"] = json!([t]);
            a
        };
        let e = engine(json!({
            "actions": [
                mk("rec_on", T_OBS_RECORDING_STARTED, "T R on", json!({})),
                mk("rec_off", T_OBS_RECORDING_STOPPED, "T R off", json!({})),
                mk("vend", T_OBS_VENDOR_EVENT, "T V %obsEvent.eventType% %obsVendorEvent.vendor% %obsVendorEvent.event%", json!({"vendorName": "my-plugin"})),
            ]
        }));
        let info = ObsConnInfo {
            id: "obs-v".into(),
            name: "Studio".into(),
            host: "127.0.0.1".into(),
            port: 4455,
            password: String::new(),
            auto_connect: false,
            reconnect: false,
            retry_interval: 1,
            version: 5,
        };
        let out = run(async move {
            let mut p = HashMap::new();
            let ev = |t: &str, d: Value| json!({"op": OP_EVENT, "d": {"eventType": t, "eventData": d}}).to_string();
            handle_obs_message(
                &e,
                &info,
                &ev("CurrentProgramSceneChanged", json!({"sceneName": "Live"})),
                &mut p,
            );
            assert_eq!(current_scene("obs-v").as_deref(), Some("Live"));
            for st in ["STARTING", "STARTED", "PAUSED", "RESUMED", "STOPPING", "STOPPED"] {
                handle_obs_message(
                    &e,
                    &info,
                    &ev(
                        "RecordStateChanged",
                        json!({"outputState": format!("OBS_WEBSOCKET_OUTPUT_{st}")}),
                    ),
                    &mut p,
                );
            }
            handle_obs_message(
                &e,
                &info,
                &ev("VendorEvent", json!({"vendorName": "my-plugin", "eventType": "cue"})),
                &mut p,
            );
            fire_disconnected(&e, &info);
            assert_eq!(current_scene("obs-v"), None, "disconnect clears cached scene");
            tokio::time::sleep(Duration::from_millis(100)).await;
        });
        assert_eq!(out, ["T R on", "T R off", "T V VendorEvent my-plugin cue"]);
    }

    #[tokio::test]
    async fn mock_obs_no_auth_null_and_backoff_offline_requests() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let mut ws = tokio_tungstenite::accept_async(stream).await.unwrap();
            let hello = json!({
                "op": OP_HELLO,
                "d": { "obsWebSocketVersion": "5.5.0", "rpcVersion": 1, "authentication": null }
            });
            ws.send(Message::Text(hello.to_string().into())).await.unwrap();
            if let Some(Ok(Message::Text(txt))) = ws.next().await {
                let v: Value = serde_json::from_str(&txt).unwrap();
                assert_eq!(v["op"].as_u64(), Some(OP_IDENTIFY));
                assert!(
                    v["d"].get("authentication").is_none(),
                    "null auth must not send auth string"
                );
            }
            ws.send(Message::Text(
                json!({"op": OP_IDENTIFIED, "d": {"negotiatedRpcVersion": 1}})
                    .to_string()
                    .into(),
            ))
            .await
            .unwrap();
            if let Some(Ok(Message::Text(txt))) = ws.next().await {
                let v: Value = serde_json::from_str(&txt).unwrap();
                assert_eq!(v["op"].as_u64(), Some(OP_REQUEST));
                let id = v["d"]["requestId"].as_str().unwrap();
                ws.send(Message::Text(
                    json!({"op": OP_REQUEST_RESPONSE, "d": {"requestId": id, "requestStatus": {"result": true}, "responseData": {"n": 1}}})
                        .to_string()
                        .into(),
                ))
                .await
                .unwrap();
            }
            let _ = ws.close(None).await;
        });

        let local = tokio::task::LocalSet::new();
        local
            .run_until(async move {
                let (tx, _rx) = watch::channel(Config::default());
                let engine = Engine::new(Arc::new(tx), |_| {});
                let info = ObsConnInfo {
                    id: "mock-null-auth".into(),
                    name: "Mock".into(),
                    host: "127.0.0.1".into(),
                    port,
                    password: "ignored".into(),
                    auto_connect: true,
                    reconnect: true,
                    retry_interval: 10,
                    version: 5,
                };
                let connected = Arc::new(AtomicBool::new(false));
                let (cmd_tx, mut cmd_rx) = mpsc::unbounded_channel();
                let cc = connected.clone();
                let task = tokio::task::spawn_local(async move {
                    run_conn_loop(engine, info, cc, &mut cmd_rx).await;
                });

                let start = std::time::Instant::now();
                while !connected.load(Ordering::Relaxed) && start.elapsed() < Duration::from_secs(2) {
                    tokio::time::sleep(Duration::from_millis(15)).await;
                }
                assert!(connected.load(Ordering::Relaxed));

                let (atx, arx) = oneshot::channel();
                cmd_tx
                    .send(ConnCmd::Request(ObsRequest {
                        request_type: "GetVersion".into(),
                        request_id: "first".into(),
                        request_data: json!({}),
                        resp: atx,
                    }))
                    .unwrap();
                assert_eq!(arx.await.unwrap().unwrap()["n"], 1);

                // Wait for close so the loop enters its 10s reconnect wait.
                let start = std::time::Instant::now();
                while connected.load(Ordering::Relaxed) && start.elapsed() < Duration::from_secs(2) {
                    tokio::time::sleep(Duration::from_millis(15)).await;
                }
                assert!(!connected.load(Ordering::Relaxed));

                // Requests during reconnect wait fail fast without waking or aborting the sleep.
                let (rtx, rrx) = oneshot::channel();
                cmd_tx
                    .send(ConnCmd::Request(ObsRequest {
                        request_type: "GetVersion".into(),
                        request_id: "offline-1".into(),
                        request_data: json!({}),
                        resp: rtx,
                    }))
                    .unwrap();
                let err = tokio::time::timeout(Duration::from_millis(500), rrx)
                    .await
                    .unwrap()
                    .unwrap()
                    .unwrap_err();
                assert!(err.contains("not connected"), "unexpected error: {err}");

                // Disconnect exits the reconnect wait promptly.
                let _ = cmd_tx.send(ConnCmd::Disconnect);
                tokio::time::timeout(Duration::from_secs(1), task)
                    .await
                    .unwrap()
                    .unwrap();
            })
            .await;
    }

    #[tokio::test]
    #[ignore = "requires a live local OBS instance"]
    async fn live_obs_connection_test() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async move {
                let (tx, _rx) = watch::channel(Config::default());
                let engine = Engine::new(Arc::new(tx), |_| {});
                let info = ObsConnInfo {
                    id: "test-live".into(),
                    name: "Live OBS".into(),
                    host: "127.0.0.1".into(),
                    port: 4455,
                    password: std::env::var("OBS_TEST_PASSWORD").unwrap_or_default(),
                    auto_connect: false,
                    reconnect: false,
                    retry_interval: 1,
                    version: 5,
                };
                let connected = Arc::new(AtomicBool::new(false));
                let (cmd_tx, mut cmd_rx) = mpsc::unbounded_channel();
                let connected_clone = connected.clone();
                let task = tokio::task::spawn_local(async move {
                    run_conn_loop(engine, info, connected_clone, &mut cmd_rx).await;
                });

                let start = std::time::Instant::now();
                while !connected.load(Ordering::Relaxed) && start.elapsed().as_millis() < 800 {
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }

                if !connected.load(Ordering::Relaxed) {
                    // OBS not running in environment (e.g. CI), skip gracefully
                    let _ = cmd_tx.send(ConnCmd::Disconnect);
                    let _ = task.await;
                    return;
                }

                let (resp_tx, resp_rx) = oneshot::channel();
                let _ = cmd_tx.send(ConnCmd::Request(ObsRequest {
                    request_type: "GetVersion".into(),
                    request_id: crate::engine::uuid(),
                    request_data: json!({}),
                    resp: resp_tx,
                }));

                let ver = resp_rx.await.unwrap().unwrap();
                println!("OBS Live Version Response: {ver}");
                assert!(ver.get("obsVersion").is_some());

                let _ = cmd_tx.send(ConnCmd::Disconnect);
                let _ = task.await;
            })
            .await;
    }

    #[test]
    fn stream_states_and_scene_variables() {
        use crate::engine::tests::{action, engine, log, run};
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let watch: &[(u32, &str)] = &[
            (T_OBS_STREAMING_STARTED, "started %obs.name% %obs.host%"),
            (T_OBS_STREAMING_STOPPED, "stopped"),
            (T_OBS_SCENE_CHANGED, "%obs.oldSceneName%>%obs.sceneName%"),
        ];
        let actions: Vec<Value> = watch
            .iter()
            .map(|(code, vars)| {
                let mut a = action(&code.to_string(), "a", json!([log(&format!("T {vars}"))]));
                a["triggers"] = json!([{"id": "t", "type": code, "enabled": true}]);
                a
            })
            .collect();
        let e = engine(json!({ "actions": actions }));
        let info = ObsConnInfo {
            id: "c".into(),
            name: "Main".into(),
            host: "127.0.0.1".into(),
            port: 4455,
            password: String::new(),
            auto_connect: false,
            reconnect: false,
            retry_interval: 0,
            version: 5,
        };
        let out = run(async move {
            let mut p = HashMap::new();
            let ev = |t: &str, d: Value| json!({"op": OP_EVENT, "d": {"eventType": t, "eventData": d}}).to_string();
            for (state, active) in [
                ("STARTING", false),
                ("STARTED", true),
                ("STOPPING", true),
                ("STOPPED", false),
            ] {
                let d = json!({"outputActive": active, "outputState": format!("OBS_WEBSOCKET_OUTPUT_{state}")});
                handle_obs_message(&e, &info, &ev("StreamStateChanged", d), &mut p);
            }
            for scene in ["Intro", "Game"] {
                handle_obs_message(
                    &e,
                    &info,
                    &ev("CurrentProgramSceneChanged", json!({"sceneName": scene})),
                    &mut p,
                );
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        });
        assert_eq!(
            out,
            ["T started Main 127.0.0.1:4455", "T stopped", "T >Intro", "T Intro>Game"]
        );
    }

    #[tokio::test]
    async fn mock_obs_v5_protocol_and_events() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();

        // Spawn mock OBS server
        tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let mut ws = tokio_tungstenite::accept_async(stream).await.unwrap();

            // 1. Send Op 0 (Hello)
            let hello = json!({
                "op": OP_HELLO,
                "d": {
                    "obsWebSocketVersion": "5.7.4",
                    "rpcVersion": 1,
                    "authentication": {
                        "challenge": "+IxH4CnCiqpX1rM9scsNynZzbOe4KhDeYcTNS3PDaeY=",
                        "salt": "lM1GncleQOaCu9lT1yeUZhFYnqhsLLP1G5lAGo3ixaI="
                    }
                }
            });
            ws.send(Message::Text(hello.to_string().into())).await.unwrap();

            // 2. Receive Op 1 (Identify)
            if let Some(Ok(Message::Text(txt))) = ws.next().await {
                let v: Value = serde_json::from_str(&txt).unwrap();
                assert_eq!(v["op"].as_u64(), Some(OP_IDENTIFY));
                assert_eq!(
                    v["d"]["authentication"].as_str(),
                    Some("1Ct943GAT+6YQUUX47Ia/ncufilbe6+oD6lY+5kaCu4=")
                );
            }

            // 3. Send Op 2 (Identified)
            let identified = json!({
                "op": OP_IDENTIFIED,
                "d": { "negotiatedRpcVersion": 1 }
            });
            ws.send(Message::Text(identified.to_string().into())).await.unwrap();

            // 4. Send Events
            // SceneChanged
            let ev_scene = json!({
                "op": OP_EVENT,
                "d": {
                    "eventType": "CurrentProgramSceneChanged",
                    "eventData": { "sceneName": "Gaming" }
                }
            });
            ws.send(Message::Text(ev_scene.to_string().into())).await.unwrap();

            // StreamStateChanged
            let ev_stream = json!({
                "op": OP_EVENT,
                "d": {
                    "eventType": "StreamStateChanged",
                    "eventData": { "outputActive": true }
                }
            });
            ws.send(Message::Text(ev_stream.to_string().into())).await.unwrap();

            // RecordStateChanged
            let ev_rec = json!({
                "op": OP_EVENT,
                "d": {
                    "eventType": "RecordStateChanged",
                    "eventData": { "outputActive": true }
                }
            });
            ws.send(Message::Text(ev_rec.to_string().into())).await.unwrap();

            // VendorEvent
            let ev_vendor = json!({
                "op": OP_EVENT,
                "d": {
                    "eventType": "VendorEvent",
                    "eventData": {
                        "vendorName": "streamerz",
                        "eventType": "test_vendor_event",
                        "custom": 42
                    }
                }
            });
            ws.send(Message::Text(ev_vendor.to_string().into())).await.unwrap();

            // 5. Handle a Request
            if let Some(Ok(Message::Text(txt))) = ws.next().await {
                let v: Value = serde_json::from_str(&txt).unwrap();
                if v["op"].as_u64() == Some(OP_REQUEST) {
                    let req_id = v["d"]["requestId"].as_str().unwrap();
                    let resp = json!({
                        "op": OP_REQUEST_RESPONSE,
                        "d": {
                            "requestType": v["d"]["requestType"],
                            "requestId": req_id,
                            "requestStatus": { "result": true, "code": 100 },
                            "responseData": { "currentProgramSceneName": "Gaming" }
                        }
                    });
                    ws.send(Message::Text(resp.to_string().into())).await.unwrap();
                }
            }

            // Let client process and then close
            tokio::time::sleep(Duration::from_millis(50)).await;
            let _ = ws.close(None).await;
        });

        // Run client in local set
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async move {
                // Connected and Disconnected fire for this connection.
                use crate::engine::tests::{action, engine as with_actions};
                let on = |id: &str, code: u32| {
                    let mut a = action(id, id, json!([]));
                    a["triggers"] = json!([{"id": "t", "type": code, "enabled": true}]);
                    a
                };
                let engine =
                    with_actions(json!({"actions": [on("up", T_OBS_CONNECTED), on("down", T_OBS_DISCONNECTED)]}));
                let info = ObsConnInfo {
                    id: "mock-obs".into(),
                    name: "Mock OBS".into(),
                    host: "127.0.0.1".into(),
                    port,
                    password: "supersecretpassword".into(),
                    auto_connect: true,
                    reconnect: false,
                    retry_interval: 1,
                    version: 5,
                };
                let connected = Arc::new(AtomicBool::new(false));
                let (cmd_tx, mut cmd_rx) = mpsc::unbounded_channel();
                let connected_clone = connected.clone();
                let engine_clone = engine.clone();

                let task = tokio::task::spawn_local(async move {
                    run_conn_loop(engine_clone, info, connected_clone, &mut cmd_rx).await;
                });

                // Wait until connected
                let start = std::time::Instant::now();
                while !connected.load(Ordering::Relaxed) && start.elapsed().as_millis() < 1000 {
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
                assert!(connected.load(Ordering::Relaxed));

                // Test request
                let (resp_tx, resp_rx) = oneshot::channel();
                let req_id = crate::engine::uuid();
                cmd_tx
                    .send(ConnCmd::Request(ObsRequest {
                        request_type: "GetCurrentProgramScene".into(),
                        request_id: req_id,
                        request_data: json!({}),
                        resp: resp_tx,
                    }))
                    .unwrap();

                let res = resp_rx.await.unwrap().unwrap();
                assert_eq!(res["currentProgramSceneName"].as_str(), Some("Gaming"));

                // Wait for events to process
                tokio::time::sleep(Duration::from_millis(100)).await;
                let _ = task.await;
                assert!(!connected.load(Ordering::Relaxed));
                tokio::time::sleep(Duration::from_millis(50)).await;
                let ran: Vec<String> = engine.history().iter().map(|r| r.name.clone()).collect();
                assert_eq!(ran, ["up", "down"], "Connected, then Disconnected");
            })
            .await;
    }

    #[test]
    fn catalog_bursts_coalesce_by_scope_and_aitum_start_discovers_once() {
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let config: Config = serde_json::from_value(json!({
                "obs": {"connections": [{"id": "c-burst", "name": "Studio"}]}
            }))
            .unwrap();
            let engine = Engine::new(Arc::new(watch::channel(config).0), |_| {});
            let obs = Rc::new(crate::ports::fakes::FakeObs::default());
            obs.connected.set(true);
            obs.answer("GetInputList", json!({"inputs": [{"inputName": "Mic"}]}));
            obs.answer("GetSceneList", json!({"scenes": [{"sceneName": "Main"}]}));
            obs.answer("GetCanvasList", json!({"canvases": []}));
            obs.answer("GetStreamStatus", json!({"outputActive": true}));
            engine.set_obs(obs.clone());

            let info = ObsConnInfo {
                id: "c-burst".into(),
                name: "Studio".into(),
                host: "127.0.0.1".into(),
                port: 4455,
                password: String::new(),
                auto_connect: false,
                reconnect: false,
                retry_interval: 1,
                version: 5,
            };
            let mut p = HashMap::new();
            let ev = |t: &str, d: Value| json!({"op": OP_EVENT, "d": {"eventType": t, "eventData": d}}).to_string();

            // Six input events in a burst coalesce into one GetInputList (and no scene/output reads).
            for i in 0..6 {
                handle_obs_message(
                    &engine,
                    &info,
                    &ev("InputCreated", json!({"inputName": format!("Src{i}")})),
                    &mut p,
                );
            }
            for _ in 0..6 {
                tokio::task::yield_now().await;
            }
            assert_eq!(obs.requests("GetInputList").len(), 1);
            assert!(obs.requests("GetSceneList").is_empty());
            assert!(obs.requests("GetCanvasList").is_empty());
            assert!(obs.requests("GetOutputList").is_empty());

            // Aitum output_started discovers outputs once (not both refresh_streaming and preflight).
            handle_obs_message(
                &engine,
                &info,
                &ev(
                    "VendorEvent",
                    json!({"vendorName": "aitum-multistream", "eventType": "output_started", "eventData": {"name": "aitum_multi_output_Kick"}}),
                ),
                &mut p,
            );
            for _ in 0..8 {
                tokio::task::yield_now().await;
            }
            assert_eq!(obs.requests("GetStreamStatus").len(), 1);
            assert!(crate::core::outputs::streaming());
            let cached = || crate::core::stream::cached_obs_inventories()[0].1.outputs[0].active;
            assert_eq!(cached(), Some(true));
            obs.answer("GetStreamStatus", json!({"outputActive":false}));
            for event in ["output_stopped", "output_reconnected"] {
                handle_obs_message(
                    &engine,
                    &info,
                    &ev("VendorEvent", json!({"vendorName":"streamerz","eventType":event})),
                    &mut p,
                );
            }
            tokio::time::sleep(Duration::from_millis(300)).await;
            assert_eq!(obs.requests("GetStreamStatus").len(), 2);
            assert_eq!(cached(), Some(false));
            fire_disconnected(&engine, &info);
        });
    }
}

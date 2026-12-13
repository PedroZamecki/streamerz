//! A Pear Desktop API server in memory, for tests: HTTP and WebSocket on one port, with its Allow
//! dialog, its queue that fills in later (as YouTube Music answers Pear Desktop), its one-shot Electron
//! answers that must not overlap, and every way it can fail.
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio_tungstenite::tungstenite::protocol::{frame::coding::CloseCode, CloseFrame};
use tokio_tungstenite::tungstenite::Message;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Auth {
    /// "Authorize at first": the dialog answers Allow at once.
    Allow,
    /// The dialog answers Allow after a while.
    Slow(Duration),
    Deny,
    /// No authorization: every call works, and `/auth` still gives a token.
    None,
}

#[derive(Clone, Debug)]
pub struct Item {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub seconds: u64,
}

pub fn item(id: &str, title: &str, artist: &str, seconds: u64) -> Item {
    Item {
        id: id.into(),
        title: title.into(),
        artist: artist.into(),
        seconds,
    }
}

pub struct Mock {
    pub auth: Auth,
    pub token: String,
    pub revoked: bool,
    pub auth_calls: u32,
    pub issued: u32,
    pub queue: Vec<Item>,
    pub current: Option<usize>,
    pub playing: bool,
    /// Pear Desktop has a queue to add to (none before anything played).
    pub queue_ready: bool,
    /// Videos YouTube Music knows: only these reach the queue.
    pub catalog: HashMap<String, Item>,
    /// Added, shown at the next look at the queue.
    pending: Vec<(String, String)>,
    pub search: Value,
    pub search_hang: bool,
    ipc_busy: u32,
    pub ipc_overlap: bool,
    pub log: Vec<String>,
    pub volume: u32,
    pub muted: bool,
    pub like: String,
    /// Sent after PLAYER_INFO on each WebSocket.
    pub ws_script: Vec<Value>,
    /// Close each WebSocket with this code after its script (none: keep it open).
    pub ws_close: Option<u16>,
    pub ws_connections: u32,
    pub kick: Rc<tokio::sync::Notify>,
}

impl Default for Mock {
    fn default() -> Self {
        Self {
            auth: Auth::Allow,
            token: String::new(),
            revoked: false,
            auth_calls: 0,
            issued: 0,
            queue: Vec::new(),
            current: None,
            playing: false,
            queue_ready: true,
            catalog: HashMap::new(),
            pending: Vec::new(),
            search: Value::Null,
            search_hang: false,
            ipc_busy: 0,
            ipc_overlap: false,
            log: Vec::new(),
            volume: 50,
            muted: false,
            like: "INDIFFERENT".into(),
            ws_script: Vec::new(),
            ws_close: None,
            ws_connections: 0,
            kick: Rc::new(tokio::sync::Notify::new()),
        }
    }
}

impl Mock {
    /// A queue that plays its item `current`, with every item also in the catalog.
    pub fn with_queue(&mut self, items: Vec<Item>, current: Option<usize>) {
        for i in &items {
            self.catalog.insert(i.id.clone(), i.clone());
        }
        self.queue = items;
        self.current = current;
        self.playing = current.is_some();
    }

    pub fn know(&mut self, items: &[Item]) {
        for i in items {
            self.catalog.insert(i.id.clone(), i.clone());
        }
    }

    pub fn calls(&self, prefix: &str) -> usize {
        self.log.iter().filter(|l| l.starts_with(prefix)).count()
    }

    pub fn ids(&self) -> Vec<String> {
        self.queue.iter().map(|i| i.id.clone()).collect()
    }

    fn song(&self) -> Option<Value> {
        let i = &self.queue[self.current?];
        Some(
            json!({"title": i.title, "artist": i.artist, "album": null, "imageSrc": "https://img/cover.jpg",
            "isPaused": !self.playing, "songDuration": i.seconds, "elapsedSeconds": 3, "url": "",
            "videoId": i.id, "playlistId": "", "mediaType": "AUDIO", "views": 0, "uploadDate": ""}),
        )
    }

    fn queue_json(&self) -> Value {
        let items: Vec<Value> = self
            .queue
            .iter()
            .enumerate()
            .map(|(n, i)| {
                let r = json!({"videoId": i.id, "title": {"runs": [{"text": i.title}]},
                    "shortBylineText": {"runs": [{"text": i.artist}]},
                    "lengthText": {"runs": [{"text": format!("{}:{:02}", i.seconds / 60, i.seconds % 60)}]},
                    "selected": Some(n) == self.current});
                // Every third item is wrapped, as YouTube Music does for songs with other versions.
                if n % 3 == 2 {
                    json!({"playlistPanelVideoWrapperRenderer": {"primaryRenderer": {"playlistPanelVideoRenderer": r}}})
                } else {
                    json!({"playlistPanelVideoRenderer": r})
                }
            })
            .collect();
        json!({"items": items, "autoPlaying": false})
    }

    /// The songs added since the last look reach the queue now, as YouTube Music answered them.
    fn settle(&mut self) {
        for (id, position) in std::mem::take(&mut self.pending) {
            let Some(item) = self.catalog.get(&id).cloned() else {
                continue;
            };
            if !self.queue_ready && self.queue.is_empty() {
                continue;
            }
            let at = match (position.as_str(), self.current) {
                ("INSERT_AFTER_CURRENT_VIDEO", Some(c)) => c + 1,
                _ => self.queue.len(),
            };
            self.queue.insert(at, item);
        }
    }

    fn remove(&mut self, index: usize) {
        if index >= self.queue.len() {
            return;
        }
        self.queue.remove(index);
        self.current = match self.current {
            Some(c) if c == index => None,
            Some(c) if c > index => Some(c - 1),
            other => other,
        };
    }

    fn move_item(&mut self, from: usize, to: usize) {
        if from >= self.queue.len() {
            return;
        }
        let playing = self.current.map(|c| self.queue[c].id.clone());
        let item = self.queue.remove(from);
        let to = to.min(self.queue.len());
        self.queue.insert(to, item);
        if let Some(id) = playing {
            self.current = self.queue.iter().position(|i| i.id == id);
        }
    }
}

/// Start the server; its port.
pub async fn serve(mock: Rc<RefCell<Mock>>) -> u16 {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::task::spawn_local(async move {
        loop {
            let Ok((stream, _)) = listener.accept().await else {
                return;
            };
            tokio::task::spawn_local(connection(mock.clone(), stream));
        }
    });
    port
}

/// A port nothing listens on.
pub async fn closed_port() -> u16 {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    listener.local_addr().unwrap().port()
}

async fn connection(mock: Rc<RefCell<Mock>>, mut stream: tokio::net::TcpStream) {
    let mut peek = [0u8; 64];
    let mut seen = 0;
    for _ in 0..50 {
        seen = stream.peek(&mut peek).await.unwrap_or(0);
        if seen >= 16 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(2)).await;
    }
    if peek[..seen].starts_with(b"GET /api/v1/ws") {
        return websocket(mock, stream).await;
    }
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    let head_end = loop {
        if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break i + 4;
        }
        let n = stream.read(&mut chunk).await.unwrap_or(0);
        if n == 0 {
            return;
        }
        buf.extend_from_slice(&chunk[..n]);
    };
    let head = String::from_utf8_lossy(&buf[..head_end]).to_string();
    let length = head
        .lines()
        .find_map(|l| {
            l.to_ascii_lowercase()
                .strip_prefix("content-length:")
                .map(|v| v.trim().parse::<usize>().unwrap_or(0))
        })
        .unwrap_or(0);
    while buf.len() < head_end + length {
        let n = stream.read(&mut chunk).await.unwrap_or(0);
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
    }
    let body: Value = serde_json::from_slice(&buf[head_end..]).unwrap_or(Value::Null);
    let mut first = head.lines().next().unwrap_or("").split(' ');
    let (method, path) = (
        first.next().unwrap_or("").to_string(),
        first.next().unwrap_or("").to_string(),
    );
    let bearer = head
        .lines()
        .find_map(|l| l.strip_prefix("Authorization: Bearer ").map(str::to_string));
    let (status, answer) = route(&mock, &method, &path, &body, bearer).await;
    let text = if answer.is_null() {
        String::new()
    } else {
        answer.to_string()
    };
    let reply = format!(
        "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}",
        text.len()
    );
    let _ = stream.write_all(reply.as_bytes()).await;
    let _ = stream.shutdown().await;
}

fn authorized(m: &Mock, bearer: Option<&str>) -> bool {
    m.auth == Auth::None || (!m.revoked && !m.token.is_empty() && bearer == Some(m.token.as_str()))
}

const IPC: &[(&str, &str)] = &[
    ("POST", "/api/v1/search"),
    ("GET", "/api/v1/queue"),
    ("GET", "/api/v1/queue/next"),
    ("GET", "/api/v1/shuffle"),
    ("GET", "/api/v1/fullscreen"),
];

async fn route(
    mock: &Rc<RefCell<Mock>>,
    method: &str,
    path: &str,
    body: &Value,
    bearer: Option<String>,
) -> (u16, Value) {
    mock.borrow_mut().log.push(format!(
        "{method} {path} {}",
        if body.is_null() {
            String::new()
        } else {
            body.to_string()
        }
    ));
    if let Some(id) = path.strip_prefix("/auth/") {
        let auth = {
            let mut m = mock.borrow_mut();
            m.auth_calls += 1;
            m.auth
        };
        assert_eq!(method, "POST");
        assert!(!id.is_empty());
        match auth {
            Auth::Deny => return (403, Value::Null),
            Auth::Slow(wait) => tokio::time::sleep(wait).await,
            Auth::Allow | Auth::None => {}
        }
        let mut m = mock.borrow_mut();
        m.issued += 1;
        m.token = format!("token-{}", m.issued);
        m.revoked = false;
        return (200, json!({"accessToken": m.token}));
    }
    if !authorized(&mock.borrow(), bearer.as_deref()) {
        return (401, Value::Null);
    }
    let ipc = IPC.iter().any(|(m, p)| *m == method && *p == path);
    if ipc {
        let hang = {
            let mut m = mock.borrow_mut();
            m.ipc_busy += 1;
            if m.ipc_busy > 1 {
                m.ipc_overlap = true;
            }
            path.ends_with("/search") && m.search_hang
        };
        if hang {
            // The search box is not on the page: Pear Desktop never answers.
            tokio::time::sleep(Duration::from_secs(3600)).await;
        }
        tokio::time::sleep(Duration::from_millis(15)).await;
        mock.borrow_mut().ipc_busy -= 1;
    }
    let mut m = mock.borrow_mut();
    let index = |p: &str| p.rsplit('/').next().and_then(|n| n.parse::<usize>().ok());
    match (method, path) {
        ("GET", "/api/v1/song") => m.song().map_or((204, Value::Null), |s| (200, s)),
        ("GET", "/api/v1/queue") => {
            m.settle();
            if m.queue.is_empty() {
                (204, Value::Null)
            } else {
                (200, m.queue_json())
            }
        }
        ("GET", "/api/v1/queue/next") => {
            let next = m.current.map(|c| c + 1).filter(|n| *n < m.queue.len());
            match next {
                Some(n) => (200, m.queue_json()["items"][n]["playlistPanelVideoRenderer"].clone()),
                None => (204, Value::Null),
            }
        }
        ("POST", "/api/v1/queue") => {
            let id = body["videoId"].as_str().unwrap_or("").to_string();
            let at = body["insertPosition"].as_str().unwrap_or("INSERT_AT_END").to_string();
            m.pending.push((id, at));
            (204, Value::Null)
        }
        ("PATCH", "/api/v1/queue") => {
            m.current = body["index"]
                .as_u64()
                .map(|i| i as usize)
                .filter(|i| *i < m.queue.len());
            (204, Value::Null)
        }
        ("DELETE", "/api/v1/queue") => {
            m.queue.clear();
            m.current = None;
            (204, Value::Null)
        }
        ("PATCH", p) if p.starts_with("/api/v1/queue/") => {
            let to = body["toIndex"].as_u64().unwrap_or(0) as usize;
            if let Some(from) = index(p) {
                m.move_item(from, to);
            }
            (204, Value::Null)
        }
        ("DELETE", p) if p.starts_with("/api/v1/queue/") => {
            if let Some(i) = index(p) {
                m.remove(i);
            }
            (204, Value::Null)
        }
        ("POST", "/api/v1/search") => (200, m.search.clone()),
        ("POST", "/api/v1/play") => {
            m.playing = m.current.is_some();
            (204, Value::Null)
        }
        ("POST", "/api/v1/pause") => {
            m.playing = false;
            (204, Value::Null)
        }
        ("POST", "/api/v1/toggle-play") => {
            m.playing = !m.playing;
            (204, Value::Null)
        }
        ("POST", "/api/v1/next") => {
            m.current = m.current.map(|c| c + 1).filter(|n| *n < m.queue.len());
            (204, Value::Null)
        }
        ("POST", "/api/v1/previous") => {
            m.current = m.current.map(|c| c.saturating_sub(1));
            (204, Value::Null)
        }
        ("GET", "/api/v1/volume") => (200, json!({"state": m.volume, "isMuted": m.muted})),
        ("POST", "/api/v1/volume") => {
            m.volume = body["volume"].as_u64().unwrap_or(0) as u32;
            (204, Value::Null)
        }
        ("POST", "/api/v1/toggle-mute") => {
            m.muted = !m.muted;
            (204, Value::Null)
        }
        ("GET", "/api/v1/like-state") => (200, json!({"state": m.like})),
        ("POST", "/api/v1/like") => {
            m.like = if m.like == "LIKE" {
                "INDIFFERENT".into()
            } else {
                "LIKE".into()
            };
            (204, Value::Null)
        }
        ("POST", "/api/v1/dislike") => {
            m.like = "DISLIKE".into();
            (204, Value::Null)
        }
        ("GET", "/api/v1/shuffle") => (200, json!({"state": false})),
        ("GET", "/api/v1/repeat-mode") => (200, json!({"mode": "NONE"})),
        (
            "POST",
            "/api/v1/shuffle" | "/api/v1/switch-repeat" | "/api/v1/seek-to" | "/api/v1/go-back" | "/api/v1/go-forward",
        ) => (204, Value::Null),
        _ => (404, Value::Null),
    }
}

#[allow(clippy::result_large_err)]
async fn websocket(mock: Rc<RefCell<Mock>>, stream: tokio::net::TcpStream) {
    let mut query = String::new();
    let callback = |req: &tokio_tungstenite::tungstenite::handshake::server::Request,
                    res: tokio_tungstenite::tungstenite::handshake::server::Response| {
        query = req.uri().query().unwrap_or("").to_string();
        Ok(res)
    };
    let Ok(mut ws) = tokio_tungstenite::accept_hdr_async(stream, callback).await else {
        return;
    };
    let token = query
        .split('&')
        .find_map(|p| p.strip_prefix("token="))
        .map(str::to_string);
    let (ok, info, script, close, kick) = {
        let mut m = mock.borrow_mut();
        m.ws_connections += 1;
        let ok = authorized(&m, token.as_deref());
        let info = json!({"type": "PLAYER_INFO", "song": m.song(), "isPlaying": m.playing, "muted": m.muted,
            "position": 3, "volume": m.volume, "repeat": "NONE", "shuffle": false});
        (ok, info, m.ws_script.clone(), m.ws_close, m.kick.clone())
    };
    if !ok {
        let _ = ws
            .send(Message::Close(Some(CloseFrame {
                code: CloseCode::Policy,
                reason: "Unauthorized".into(),
            })))
            .await;
        return;
    }
    if ws.send(Message::Text(info.to_string().into())).await.is_err() {
        return;
    }
    for message in script {
        tokio::time::sleep(Duration::from_millis(5)).await;
        if ws.send(Message::Text(message.to_string().into())).await.is_err() {
            return;
        }
    }
    if let Some(code) = close {
        let _ = ws
            .send(Message::Close(Some(CloseFrame {
                code: CloseCode::from(code),
                reason: "".into(),
            })))
            .await;
        return;
    }
    loop {
        tokio::select! {
            m = ws.next() => if !matches!(m, Some(Ok(_))) { return },
            _ = kick.notified() => {
                let _ = ws.send(Message::Close(Some(CloseFrame { code: CloseCode::Away, reason: "".into() }))).await;
                return;
            }
        }
    }
}

use super::{api::Insert, parse, Error, Problem, State};
use crate::engine::{tests::engine, Engine};

fn test(f: impl std::future::Future<Output = ()>) {
    let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    crate::engine::tests::run(f);
}

async fn until(ready: impl Fn() -> bool) {
    tokio::time::timeout(Duration::from_secs(5), async {
        while !ready() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
}

async fn setup(auth: Auth) -> (Rc<Engine>, Rc<RefCell<Mock>>) {
    let e = engine(json!({"actions":[]}));
    let mock = Rc::new(RefCell::new(Mock {
        auth,
        ..Default::default()
    }));
    let port = serve(mock.clone()).await;
    assert_ne!(port, super::DEFAULT_PORT);
    super::save_settings(&e, super::DEFAULT_HOST, port.into(), false, true).unwrap();
    e.pear.pace.set(Some(Duration::from_millis(5)));
    (e, mock)
}

#[test]
fn disabled_never_connects_and_approval_is_bound_to_the_endpoint() {
    test(async {
        let (e, m) = setup(Auth::Allow).await;
        super::auto_connect(&e);
        assert!(crate::servers::pear_request(&e, &json!({"op":"get_queue"}))
            .await
            .is_err());
        assert!(!e.pear.active() && m.borrow().log.is_empty());
        assert_eq!(m.borrow().ws_connections, 0);
        assert_eq!(super::connect(&e).unwrap()["approval"], true);
        until(|| e.pear.connected()).await;
        assert_eq!(m.borrow().calls("POST /auth/streamerz "), 1);
        let form = crate::core::settings::read(&e.config(), "integration_pear").unwrap();
        assert_eq!(form.as_object().unwrap().len(), 4);
        assert!(!super::status(&e).to_string().contains("token-1"));
        super::disconnect(&e).unwrap();
        super::auto_connect(&e);
        assert!(!e.pear.active());
        assert_eq!(super::connect(&e).unwrap()["approval"], false);
        until(|| e.pear.connected()).await;
        assert_eq!(m.borrow().auth_calls, 1);
        let other = Rc::new(RefCell::new(Mock::default()));
        let port = serve(other.clone()).await;
        super::save_settings(&e, "127.0.0.1", port.into(), false, true).unwrap();
        assert!(!e.config().pear.approved() && !e.pear.active());
        assert_eq!(super::connect(&e).unwrap()["approval"], true);
        until(|| e.pear.connected()).await;
        assert_eq!(other.borrow().auth_calls, 1);
        super::disconnect(&e).unwrap();
    });
}

#[test]
fn cancel_ignores_late_allow_and_denial_or_offline_stops() {
    test(async {
        let (e, m) = setup(Auth::Slow(Duration::from_millis(100))).await;
        super::connect(&e).unwrap();
        until(|| m.borrow().auth_calls == 1).await;
        super::cancel(&e).unwrap();
        until(|| m.borrow().issued == 1).await;
        assert!(!e.config().pear.approved() && !e.pear.active());
        assert_eq!(m.borrow().ws_connections, 0);
        m.borrow_mut().auth = Auth::Deny;
        super::connect(&e).unwrap();
        until(|| !e.pear.active()).await;
        assert_eq!(e.pear.state(), State::Attention(Problem::Denied));
        assert_eq!(m.borrow().auth_calls, 2);
        let port = closed_port().await;
        assert_ne!(port, super::DEFAULT_PORT);
        super::save_settings(&e, "127.0.0.1", port.into(), false, false).unwrap();
        super::connect(&e).unwrap();
        until(|| !e.pear.active()).await;
        assert_eq!(e.pear.state(), State::Attention(Problem::NotRunning));
        super::disconnect(&e).unwrap();
    });
}

#[test]
fn revoked_over_http_or_websocket_requires_new_approval() {
    test(async {
        let (e, m) = setup(Auth::Allow).await;
        super::connect(&e).unwrap();
        until(|| e.pear.connected()).await;
        m.borrow_mut().revoked = true;
        assert!(crate::servers::pear_request(&e, &json!({"op":"song"})).await.is_err());
        assert_eq!(e.pear.state(), State::Attention(Problem::Revoked));
        assert!(!e.pear.active() && !e.config().pear.approved());
        m.borrow_mut().ws_close = Some(1008);
        super::connect(&e).unwrap();
        until(|| !e.pear.active()).await;
        assert_eq!(e.pear.state(), State::Attention(Problem::Revoked));
        assert!(!e.config().pear.approved());
        assert_eq!(m.borrow().ws_connections, 2);
        super::disconnect(&e).unwrap();
    });
}

#[test]
fn websocket_updates_song_and_player_without_polling() {
    test(async {
        let (e, m) = setup(Auth::None).await;
        m.borrow_mut()
            .with_queue(vec![item("playing0001", "First", "Band", 120)], Some(0));
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let subs = [
            ("Pear".to_string(), ["*".to_string()].into_iter().collect()),
            ("Overlay".to_string(), ["song".to_string()].into_iter().collect()),
        ]
        .into_iter()
        .collect();
        e.listen(1, &subs, &tx);
        m.borrow_mut().ws_script = vec![
            json!({"type":"VIDEO_CHANGED","song":{"videoId":"playing0002","title":"Second","artist":"Band","isPaused":false,"songDuration":200}}),
            json!({"type":"PLAYER_STATE_CHANGED","isPlaying":false,"position":4}),
            json!({"type":"POSITION_CHANGED","position":45}),
            json!({"type":"VOLUME_CHANGED","volume":74,"muted":true}),
            json!({"type":"REPEAT_CHANGED","repeat":"ONE"}),
            json!({"type":"SHUFFLE_CHANGED","shuffle":true}),
        ];
        super::connect(&e).unwrap();
        until(|| e.pear.now.borrow().shuffle == Some(true)).await;
        let mut events = Vec::new();
        let mut songs = Vec::new();
        while let Ok(event) = rx.try_recv() {
            let value: Value = serde_json::from_str(&event).unwrap();
            if value["event"]["source"] == "Pear" {
                events.push(value["event"]["type"].as_str().unwrap().to_owned());
            } else {
                songs.push(value["data"].clone());
            }
        }
        assert_eq!(
            events,
            [
                "Connected",
                "TrackChanged",
                "PlaybackPaused",
                "VolumeChanged",
                "RepeatChanged",
                "ShuffleChanged"
            ]
        );
        assert_eq!(songs[0]["title"], "First");
        assert_eq!(songs[1]["title"], "Second");
        assert_eq!(songs[2]["playing"], false);
        assert_eq!(songs[3]["positionMs"], 45000);
        let state = super::status(&e);
        assert_eq!(state["volume"], 74);
        assert_eq!(state["muted"], true);
        assert_eq!(state["repeat"], "ONE");
        let overlay = e.overlay_value("song").unwrap();
        assert_eq!(overlay["source"], "pear");
        assert_eq!(overlay["title"], "Second");
        assert_eq!(overlay["playing"], false);
        assert_eq!(overlay["positionMs"], 45000);
        assert_eq!(m.borrow().calls("GET "), 0);
        super::disconnect(&e).unwrap();
        assert_eq!(e.overlay_value("song"), Some(json!({"playing":false})));
    });
}

#[test]
fn ipc_calls_take_turns_and_a_hung_search_times_out() {
    test(async {
        let (e, m) = setup(Auth::None).await;
        super::connect(&e).unwrap();
        until(|| e.pear.connected()).await;
        let mut c = super::client(&e).unwrap();
        c.token.clear();
        assert!(c.song().await.unwrap().is_none());
        m.borrow_mut().search = parse::tests::search_answer();
        let (search, queue) = tokio::join!(c.search("Never"), c.queue());
        assert!(!search.unwrap().is_empty());
        assert!(queue.unwrap().items.is_empty());
        assert!(!m.borrow().ipc_overlap);
        m.borrow_mut().search_hang = true;
        c.ipc_timeout = Duration::from_millis(100);
        assert_eq!(c.search("hung").await.unwrap_err(), Error::Timeout);
        assert!(c.ipc.try_lock().is_ok());
        super::disconnect(&e).unwrap();
    });
}

#[test]
fn queue_add_verifies_positions_and_removes_by_index() {
    test(async {
        let (e, m) = setup(Auth::Allow).await;
        super::connect(&e).unwrap();
        until(|| e.pear.connected()).await;
        let c = super::client(&e).unwrap();
        let [a, b, d, f] = ["playing0001", "request0001", "request0002", "autoplay001"];
        for id in [a, b, d, f] {
            m.borrow_mut().know(&[item(id, id, "Band", 100)]);
        }
        c.add(a, Insert::AfterRequests, &[]).await.unwrap();
        assert!(m.borrow().playing);
        assert_eq!(m.borrow().current, Some(0));
        c.add(f, Insert::EndOfQueue, &[]).await.unwrap();
        c.add(b, Insert::AfterRequests, &[]).await.unwrap();
        let (_, at) = c.add(d, Insert::AfterRequests, &[b.into()]).await.unwrap();
        assert_eq!(at, 2);
        assert_eq!(m.borrow().ids(), [a, b, d, f]);
        assert_eq!(c.remove(d).await.unwrap().unwrap().video_id, d);
        assert_eq!(m.borrow().calls("DELETE /api/v1/queue/2"), 1);
        c.add(d, Insert::EndOfQueue, &[b.into()]).await.unwrap();
        assert_eq!(m.borrow().ids(), [a, b, f, d]);
        assert!(c.add("bad", Insert::EndOfQueue, &[]).await.is_err());
        let before = m.borrow().calls("GET /api/v1/queue");
        assert!(c.add("missing0001", Insert::EndOfQueue, &[]).await.is_err());
        assert_eq!(m.borrow().calls("GET /api/v1/queue") - before, 5);
        super::disconnect(&e).unwrap();
    });
}

#[test]
fn requests_apply_rules_and_publish_only_waiting_songs() {
    test(async {
        let (e, m) = setup(Auth::Allow).await;
        m.borrow_mut()
            .with_queue(vec![item("playing0001", "Playing", "Band", 120)], Some(0));
        m.borrow_mut()
            .know(&[item("dQw4w9WgXcQ", "Never Gonna Give You Up", "Rick Astley", 214)]);
        m.borrow_mut().search = parse::tests::search_answer();
        super::connect(&e).unwrap();
        until(|| e.pear.connected()).await;
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let subs = [(
            "Overlay".to_string(),
            ["songrequests.queue".to_string()].into_iter().collect(),
        )]
        .into_iter()
        .collect();
        e.listen(1, &subs, &tx);
        let run = async |fields: Value| {
            e.execute_with(
                99910,
                fields.as_object().unwrap().clone(),
                json!({"user":"Ana","userId":"1"}).as_object().unwrap().clone(),
                String::new(),
            )
            .await
            .0
        };
        for rule in [
            json!({"open":false}),
            json!({"who":"moderators"}),
            json!({"blockedUsers":"Ana"}),
            json!({"maxLengthMs":1000}),
            json!({"blockedArtists":"Rick Astley"}),
            json!({"blockedSongs":"dQw4w9WgXcQ"}),
        ] {
            let mut fields = rule;
            fields["query"] = "Never Gonna Give You Up".into();
            assert_eq!(run(fields).await["pearOk"], "false");
        }
        assert_eq!(m.borrow().calls("POST /api/v1/queue"), 0);
        let request = json!({"operation":"request","query":"Never Gonna Give You Up","reply":"Added %pearTitle%"});
        let added = run(request.clone()).await;
        assert_eq!(added["pearReply"], "Added Never Gonna Give You Up");
        assert_eq!(run(request).await["pearOk"], "false");
        assert_eq!(e.overlay_value("songrequests.queue").unwrap()[0]["user"], "Ana");
        assert_eq!(run(json!({"operation":"remove"})).await["pearOk"], "true");
        assert_eq!(m.borrow().calls("DELETE /api/v1/queue/1"), 1);
        assert_eq!(e.overlay_value("songrequests.queue"), Some(json!([])));
        let mut queues = Vec::new();
        while let Ok(msg) = rx.try_recv() {
            queues.push(serde_json::from_str::<Value>(&msg).unwrap()["data"].clone());
        }
        assert!(queues.iter().any(|q| q[0]["user"] == "Ana"));
        assert_eq!(queues.last(), Some(&json!([])));
        super::disconnect(&e).unwrap();
    });
}

#[test]
fn every_step_reaches_pear_desktop_and_every_trigger_fires() {
    test(async {
        let (e, m) = setup(Auth::Allow).await;
        e.change(|c| crate::templates::pear_songs::made().add_to(c).unwrap());
        let group = crate::templates::pear_songs::NAME.to_string();
        let songs: Vec<Item> = (1..=8)
            .map(|n| item(&format!("queued{n:05}"), &format!("Song {n}"), "Band", 100))
            .collect();
        m.borrow_mut().with_queue(songs, Some(0));
        m.borrow_mut()
            .know(&[item("dQw4w9WgXcQ", "Never Gonna Give You Up", "Rick Astley", 214)]);
        m.borrow_mut().search = parse::tests::search_answer();
        m.borrow_mut().ws_script = vec![
            json!({"type":"VIDEO_CHANGED","song":{"videoId":"queued00002","title":"Song 2","artist":"Band","isPaused":false,"songDuration":100}}),
            json!({"type":"PLAYER_STATE_CHANGED","isPlaying":false,"position":1}),
            json!({"type":"PLAYER_STATE_CHANGED","isPlaying":true,"position":2}),
        ];
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let subs = [("Pear".to_string(), ["*".to_string()].into_iter().collect())]
            .into_iter()
            .collect();
        e.listen(1, &subs, &tx);
        super::connect(&e).unwrap();
        until(|| e.pear.connected() && e.pear.now.borrow().playing).await;
        let run = async |kind: u64, fields: Value| {
            e.execute_with(
                kind,
                fields.as_object().unwrap().clone(),
                json!({"user":"Ana","userId":"1"}).as_object().unwrap().clone(),
                group.clone(),
            )
            .await
            .0
        };
        let rick = "Never Gonna Give You Up";
        // The song requests: refused, asked, taken back, skipped, voted off, liked and blocked.
        assert_eq!(
            run(99910, json!({"query": rick, "open": false})).await["pearOk"],
            "false"
        );
        assert_eq!(run(99910, json!({"query": rick})).await["pearOk"], "true");
        assert_eq!(run(99910, json!({"operation": "remove"})).await["pearOk"], "true");
        for operation in ["like", "skip", "voteskip", "bansong"] {
            let done = run(99910, json!({"operation": operation, "votesNeeded": 1})).await;
            assert_eq!(done["pearOk"], "true", "{operation}: {done:?}");
        }
        // The player, the queue and the requests' own switches.
        for (kind, fields) in [
            (99911, json!({})),
            (99912, json!({})),
            (99913, json!({})),
            (99914, json!({})),
            (99915, json!({})),
            (99916, json!({"value": "+10"})),
            (99917, json!({"value": "40%"})),
            (99918, json!({"value": "-5"})),
            (99919, json!({})),
            (99920, json!({"value": "dQw4w9WgXcQ", "extra": "end"})),
            (99921, json!({"value": "dQw4w9WgXcQ"})),
            (99923, json!({})),
            (99924, json!({})),
            (99925, json!({"value": "Never"})),
            (99926, json!({})),
            (99927, json!({})),
            (99928, json!({})),
            (99929, json!({"value": "2"})),
            (99922, json!({})),
        ] {
            let done = run(kind, fields).await;
            assert_eq!(done["pearOk"], "true", "{kind}: {done:?}");
        }
        assert_eq!(run(99918, json!({"value": "0"})).await["pearVolume"], "35");
        assert_eq!(run(99930, json!({"state": 1})).await["pearRequestsOpen"], "false");
        assert_eq!(crate::groups::values(&e.config(), &group)["open"], false);
        assert_eq!(run(99931, json!({})).await["pearOk"], "true");
        assert_eq!(
            run(99932, json!({"rule": 1, "value": "3"})).await["pearRule"],
            "maxPerUser"
        );
        for call in [
            "POST /api/v1/play",
            "POST /api/v1/pause",
            "POST /api/v1/toggle-play",
            "POST /api/v1/previous",
            "POST /api/v1/go-forward",
            "POST /api/v1/toggle-mute",
            "POST /api/v1/dislike",
            "POST /api/v1/shuffle",
            "POST /api/v1/switch-repeat",
            "DELETE /api/v1/queue",
        ] {
            assert!(m.borrow().calls(call) > 0, "{call}");
        }
        // A step that fails says so, and the end of the connection is heard.
        assert_eq!(run(99921, json!({"value": "missing0001"})).await["pearOk"], "false");
        super::disconnect(&e).unwrap();
        let mut events = std::collections::BTreeSet::new();
        while let Ok(event) = rx.try_recv() {
            let value: Value = serde_json::from_str(&event).unwrap();
            events.insert(value["event"]["type"].as_str().unwrap_or_default().to_owned());
        }
        for kind in super::T_CONNECTED..=super::T_SHUFFLE_CHANGED {
            if matches!(kind, super::T_VOLUME_CHANGED..=super::T_SHUFFLE_CHANGED) {
                continue; // websocket_updates_song_and_player_without_polling
            }
            let (_, event) = super::trigger(kind).unwrap();
            assert!(events.contains(event), "{event} did not fire: {events:?}");
        }
    });
}

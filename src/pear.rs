//! Pear Desktop (YouTube Music on the desktop) through its API Server plugin. Off until the streamer
//! presses Connect: then Pear Desktop shows its Allow dialog once, the access it gives is kept (bound
//! to the address it was given for), and a WebSocket tells what plays, so nothing is polled. A refused
//! or withdrawn access stops every attempt until the streamer connects again: Pear Desktop's dialog
//! never comes back by itself.
use crate::engine::Engine;
use crate::model::Obj;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::Rc;
use std::time::{Duration, Instant};

pub mod api;
#[cfg(test)]
pub(crate) mod mock;
pub mod parse;

pub use api::{Client, Endpoint, Error, Insert};

pub const DEFAULT_HOST: &str = "127.0.0.1";
pub const DEFAULT_PORT: u16 = 26538;
/// The name Pear Desktop shows in its Allow dialog and keeps in its list of allowed clients.
pub const DEFAULT_CLIENT: &str = "streamerz";

/// The triggers, by code.
pub const T_CONNECTED: u32 = 99940;
pub const T_DISCONNECTED: u32 = 99941;
pub const T_ERROR: u32 = 99942;
pub const T_TRACK_CHANGED: u32 = 99943;
pub const T_PLAYBACK_STARTED: u32 = 99944;
pub const T_PLAYBACK_PAUSED: u32 = 99945;
pub const T_SONG_REQUESTED: u32 = 99946;
pub const T_REQUEST_REFUSED: u32 = 99947;
pub const T_REQUEST_TAKEN_BACK: u32 = 99948;
pub const T_SONG_SKIPPED: u32 = 99949;
pub const T_VOTE_SKIP: u32 = 99950;
pub const T_SONG_BLOCKED: u32 = 99951;
pub const T_SONG_LIKED: u32 = 99952;
pub const T_VOLUME_CHANGED: u32 = 99953;
pub const T_REPEAT_CHANGED: u32 = 99954;
pub const T_SHUFFLE_CHANGED: u32 = 99955;

/// The song request sub-action, and the first and last of the player sub-actions.
pub const S_QUEUE: u32 = 99910;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PearConfig {
    /// Connected by the streamer and not disconnected since: actions can use it.
    pub enabled: bool,
    pub host: String,
    pub port: u16,
    pub https: bool,
    /// Connect when Streamerz starts (never asks for access by itself).
    pub auto_connect: bool,
    pub client_id: String,
    /// What Pear Desktop gave when the streamer chose Allow (kept with the other secrets).
    pub access_token: String,
    /// The address the access was given for: another address needs a new Allow.
    pub endpoint_key: String,
}

impl Default for PearConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            host: DEFAULT_HOST.into(),
            port: DEFAULT_PORT,
            https: false,
            auto_connect: false,
            client_id: DEFAULT_CLIENT.into(),
            access_token: String::new(),
            endpoint_key: String::new(),
        }
    }
}

impl PearConfig {
    pub fn endpoint(&self) -> Result<Endpoint, String> {
        Endpoint::new(&self.host, self.port, self.https)
    }

    /// The client id Pear Desktop knows us by.
    pub fn client(&self) -> &str {
        let id = self.client_id.trim();
        if id.is_empty() {
            DEFAULT_CLIENT
        } else {
            id
        }
    }

    /// Whether the saved access is for the address set now.
    pub fn approved(&self) -> bool {
        !self.access_token.is_empty() && self.endpoint().is_ok_and(|e| e.key() == self.endpoint_key)
    }

    /// Set up: connected once, so it shows in the status line.
    pub fn set_up(&self) -> bool {
        self.enabled
    }
}

/// What this computer says about Pear Desktop, read from its settings file only (no connection).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Local {
    pub installed: bool,
    /// Its API Server plugin is on.
    pub api_server: bool,
    /// The port and authorization it uses, when they are not the defaults.
    pub port: Option<u16>,
    pub auth: String,
}

/// Where Pear Desktop keeps its settings on this system (it kept the folder of its old name).
fn settings_files() -> Vec<std::path::PathBuf> {
    let base = if cfg!(windows) {
        std::env::var_os("APPDATA").map(std::path::PathBuf::from)
    } else if cfg!(target_os = "macos") {
        std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join("Library/Application Support"))
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(std::path::PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".config")))
    };
    base.map(|b| {
        ["YouTube Music", "Pear Desktop", "pear-desktop"]
            .iter()
            .map(|n| b.join(n).join("config.json"))
            .collect()
    })
    .unwrap_or_default()
}

/// What a Pear Desktop settings file says.
pub fn read_local(settings: &Value) -> Local {
    let plugin = &settings["plugins"]["api-server"];
    Local {
        installed: true,
        api_server: plugin["enabled"].as_bool().unwrap_or(false),
        port: plugin["port"]
            .as_u64()
            .and_then(|p| u16::try_from(p).ok())
            .filter(|p| *p != 0),
        auth: plugin["authStrategy"].as_str().unwrap_or("").to_string(),
    }
}

/// Whether Pear Desktop is installed here and its API Server is on. Reads a file; never connects.
pub fn detect_local() -> Local {
    settings_files()
        .into_iter()
        .find_map(|path| std::fs::read(path).ok())
        .map(|bytes| read_local(&serde_json::from_slice(&bytes).unwrap_or_default()))
        .unwrap_or_default()
}

/// Why it needs the streamer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem {
    Denied,
    Revoked,
    NotRunning,
    Timeout,
    InvalidEndpoint,
    Protocol,
}

impl Problem {
    fn of(error: &Error) -> Self {
        match error {
            Error::Denied => Problem::Denied,
            Error::Unauthorized => Problem::Revoked,
            Error::Unreachable(_) => Problem::NotRunning,
            Error::Timeout => Problem::Timeout,
            Error::Status(_) | Error::Protocol(_) => Problem::Protocol,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Problem::Denied => "pear.state.denied",
            Problem::Revoked => "pear.state.revoked",
            Problem::NotRunning => "pear.state.unreachable",
            Problem::Timeout => "pear.state.timeout",
            Problem::InvalidEndpoint => "pear.state.invalid",
            Problem::Protocol => "pear.state.protocol",
        }
    }

    fn failure(self) -> crate::core::status::Failure {
        match self {
            Problem::Denied | Problem::Revoked | Problem::Protocol => crate::core::status::Failure::Handshake,
            _ => crate::core::status::Failure::Connect,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Off,
    /// Asked for access: Pear Desktop shows its Allow dialog.
    Waiting,
    Connecting,
    Connected,
    Reconnecting,
    Attention(Problem),
}

impl State {
    pub fn name(self) -> &'static str {
        match self {
            State::Off => "off",
            State::Waiting => "waiting",
            State::Connecting => "connecting",
            State::Connected => "connected",
            State::Reconnecting => "reconnecting",
            State::Attention(_) => "attention",
        }
    }
}

/// What plays, as the WebSocket last told it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Now {
    pub song: Option<parse::Song>,
    pub playing: bool,
    pub position_ms: u64,
    /// When `position_ms` was true (ms since the epoch).
    pub at_ms: u64,
    pub volume: Option<u32>,
    pub muted: bool,
    pub repeat: String,
    pub shuffle: Option<bool>,
}

impl Now {
    /// What the pages listening to the `song` topic get (the same as for Spotify).
    pub fn overlay(&self) -> Value {
        match &self.song {
            None => json!({"playing": false}),
            Some(s) => json!({"title": s.title, "artist": s.artist(), "album": s.album, "cover": s.cover,
                "playing": self.playing, "durationMs": s.duration_ms, "positionMs": self.position_ms,
                "at": self.at_ms, "source": "pear"}),
        }
    }

    /// Where the song would be now by playing on.
    fn expected(&self, at_ms: u64) -> u64 {
        if self.playing {
            self.position_ms.saturating_add(at_ms.saturating_sub(self.at_ms))
        } else {
            self.position_ms
        }
    }
}

/// The connection and the song requests while Streamerz runs. Nothing runs until Connect.
#[derive(Default)]
pub struct Live {
    state: Cell<Option<State>>,
    task: RefCell<Option<crate::emote_events::Abort>>,
    generation: Cell<u64>,
    pub(crate) now: RefCell<Now>,
    pub(crate) ipc: Rc<tokio::sync::Mutex<()>>,
    pub(crate) songs: RefCell<crate::songrequests::Requests>,
    pub(crate) turn: tokio::sync::Mutex<()>,
    pub(crate) votes: RefCell<(String, HashSet<String>)>,
    pub(crate) last_skip: Cell<Option<Instant>>,
    /// The video that played when the requests were last compared with the queue.
    pub(crate) playing: RefCell<Option<String>>,
    /// Tests: how long to wait for a song just added, and between reconnects.
    pub(crate) pace: Cell<Option<Duration>>,
}

impl Live {
    pub fn state(&self) -> State {
        self.state.get().unwrap_or(State::Off)
    }

    pub fn connected(&self) -> bool {
        self.state() == State::Connected
    }

    /// A connection is running or being set up.
    pub fn active(&self) -> bool {
        self.task.borrow().as_ref().is_some_and(|t| !t.0.is_finished())
    }
}

/// The name, WebSocket event and category of a trigger.
fn trigger(kind: u32) -> Option<(&'static str, &'static str)> {
    Some(match kind {
        T_CONNECTED => ("Pear Desktop Connected", "Connected"),
        T_DISCONNECTED => ("Pear Desktop Disconnected", "Disconnected"),
        T_ERROR => ("Pear Desktop Error", "Error"),
        T_TRACK_CHANGED => ("Pear Desktop Track Changed", "TrackChanged"),
        T_PLAYBACK_STARTED => ("Pear Desktop Playback Started", "PlaybackStarted"),
        T_PLAYBACK_PAUSED => ("Pear Desktop Playback Paused", "PlaybackPaused"),
        T_SONG_REQUESTED => ("Pear Desktop Song Requested", "SongRequested"),
        T_REQUEST_REFUSED => ("Pear Desktop Song Request Refused", "SongRequestRefused"),
        T_REQUEST_TAKEN_BACK => ("Pear Desktop Song Request Taken Back", "SongRequestTakenBack"),
        T_SONG_SKIPPED => ("Pear Desktop Song Skipped", "SongSkipped"),
        T_VOTE_SKIP => ("Pear Desktop Vote Skip", "VoteSkip"),
        T_SONG_BLOCKED => ("Pear Desktop Song Blocked", "SongBlocked"),
        T_SONG_LIKED => ("Pear Desktop Song Liked", "SongLiked"),
        T_VOLUME_CHANGED => ("Pear Desktop Volume Changed", "VolumeChanged"),
        T_REPEAT_CHANGED => ("Pear Desktop Repeat Changed", "RepeatChanged"),
        T_SHUFFLE_CHANGED => ("Pear Desktop Shuffle Changed", "ShuffleChanged"),
        _ => return None,
    })
}

/// Fire a Pear Desktop trigger and tell the WebSocket listeners of `Pear` events.
pub fn event(engine: &Rc<Engine>, kind: u32, args: Obj) {
    let Some((name, event)) = trigger(kind) else { return };
    engine.fire(kind, name, "Integrations/Pear Desktop", "pear", &args, |_| true);
    engine.emit("Pear", event, || Value::Object(args));
}

/// The arguments that say which song: `pearTitle`, `pearArtist`, `pearVideoId`, `pearUrl`...
pub fn song_args(song: &parse::Song) -> Obj {
    let mut args = Obj::new();
    args.insert("pearTitle".into(), song.title.clone().into());
    args.insert("pearArtist".into(), song.artist().into());
    args.insert("pearAlbum".into(), song.album.clone().into());
    args.insert("pearVideoId".into(), song.video_id.clone().into());
    args.insert("pearUrl".into(), song.url().into());
    args.insert("pearDurationMs".into(), song.duration_ms.into());
    args.insert("pearCover".into(), song.cover.clone().into());
    args
}

fn error_event(engine: &Rc<Engine>, text: &str) {
    let mut args = Obj::new();
    args.insert("pearError".into(), text.into());
    event(engine, T_ERROR, args);
}

fn set_state(engine: &Rc<Engine>, state: State) {
    if engine.pear.state.replace(Some(state)) != Some(state) {
        crate::host::changed();
    }
}

fn current(engine: &Rc<Engine>, generation: u64) -> bool {
    engine.pear.generation.get() == generation
}

/// Stop whatever runs (approval, connection or retry), so a late answer is ignored.
fn stop(engine: &Rc<Engine>) -> bool {
    engine.pear.generation.set(engine.pear.generation.get().wrapping_add(1));
    let was_up = engine.pear.connected();
    engine.pear.task.borrow_mut().take();
    if was_up {
        *engine.pear.now.borrow_mut() = Now::default();
        if engine.overlay_value("song").is_some_and(|v| v["source"] == "pear") {
            publish_song(engine, None);
        }
    }
    was_up
}

/// Start connecting with the saved settings: ask for access first when there is none for this address.
pub fn connect(engine: &Rc<Engine>) -> Result<Value, String> {
    crate::core::modules::require(engine, "pear")?;
    let config = engine.config().pear.clone();
    let endpoint = match config.endpoint() {
        Ok(e) => e,
        Err(why) => {
            stop(engine);
            set_state(engine, State::Attention(Problem::InvalidEndpoint));
            return Err(why);
        }
    };
    let approve = !config.approved();
    if stop(engine) {
        event(engine, T_DISCONNECTED, Obj::new());
    }
    crate::core::status::clear_failure("pear");
    let generation = engine.pear.generation.get();
    set_state(engine, if approve { State::Waiting } else { State::Connecting });
    let task = tokio::task::spawn_local(run(engine.clone(), generation, endpoint, approve, false));
    *engine.pear.task.borrow_mut() = Some(crate::emote_events::Abort(task));
    Ok(json!({"accepted": true, "approval": approve}))
}

/// At start: reconnect with the access already given, when the streamer asked for that. Never asks
/// for access, so Pear Desktop's dialog never opens by itself.
pub fn auto_connect(engine: &Rc<Engine>) {
    let config = engine.config().pear.clone();
    if !engine.uses("pear") || !config.auto_connect || !config.enabled || !config.approved() || engine.pear.active() {
        return;
    }
    let Ok(endpoint) = config.endpoint() else { return };
    let generation = engine.pear.generation.get();
    let task = tokio::task::spawn_local(run(engine.clone(), generation, endpoint, false, true));
    *engine.pear.task.borrow_mut() = Some(crate::emote_events::Abort(task));
}

/// Stop waiting for Allow: the request is dropped, and an answer that still comes is ignored.
pub fn cancel(engine: &Rc<Engine>) -> Result<Value, String> {
    if engine.pear.state() != State::Waiting {
        return Err("Pear Desktop is not waiting for approval".into());
    }
    stop(engine);
    set_state(engine, State::Off);
    Ok(json!({"accepted": true}))
}

/// End the session: no socket, timer or task is left, and actions stop using Pear Desktop until
/// Connect. The access stays, so connecting again needs no new Allow.
pub fn disconnect(engine: &Rc<Engine>) -> Result<Value, String> {
    turn_off(engine);
    engine.change(|c| c.pear.enabled = false);
    Ok(json!({"accepted": true}))
}

/// End the session and leave the settings as they are: it connects again by itself once it is used again.
pub fn turn_off(engine: &Rc<Engine>) {
    let was_up = stop(engine);
    set_state(engine, State::Off);
    crate::core::status::clear_failure("pear");
    if was_up {
        event(engine, T_DISCONNECTED, Obj::new());
    }
}

/// Save the connection settings. Another address drops the access given for the old one.
pub fn save_settings(engine: &Rc<Engine>, host: &str, port: u64, https: bool, auto: bool) -> Result<Value, String> {
    let port = u16::try_from(port)
        .ok()
        .filter(|p| *p != 0)
        .ok_or("The port is a number from 1 to 65535")?;
    let endpoint = Endpoint::new(host, port, https)?;
    let changed = engine.config().pear.endpoint().ok().as_ref() != Some(&endpoint);
    if changed {
        engine.pear.songs.borrow_mut().clear();
        engine.song_queue_changed();
        crate::core::status::clear_failure("pear");
        if stop(engine) {
            event(engine, T_DISCONNECTED, Obj::new());
        }
        set_state(engine, State::Off);
    }
    engine.change(|c| {
        c.pear.host = endpoint.host.clone();
        c.pear.port = endpoint.port;
        c.pear.https = endpoint.https;
        c.pear.auto_connect = auto;
        if changed || c.pear.endpoint_key != endpoint.key() {
            c.pear.access_token.clear();
            c.pear.endpoint_key.clear();
            c.pear.enabled = false;
        }
    });
    Ok(json!({"saved": "integration_pear", "approvalNeeded": changed}))
}

/// The access is no longer accepted: forget it, stop, and say so. Connect asks again.
fn revoked(engine: &Rc<Engine>) {
    let was_up = stop(engine);
    engine.change(|c| {
        c.pear.access_token.clear();
        c.pear.endpoint_key.clear();
    });
    attention(engine, Problem::Revoked, &Error::Unauthorized.to_string());
    if was_up {
        event(engine, T_DISCONNECTED, Obj::new());
    }
}

fn attention(engine: &Rc<Engine>, problem: Problem, text: &str) {
    set_state(engine, State::Attention(problem));
    crate::core::status::record_failure("pear", problem.failure());
    crate::warn(format!("Pear Desktop: {text}"));
    error_event(engine, text);
}

/// A client for actions: only while the streamer has Pear Desktop connected (no socket otherwise).
pub fn client(engine: &Rc<Engine>) -> Result<Client, String> {
    crate::core::modules::require(engine, "pear")?;
    let config = engine.config().pear.clone();
    if !config.enabled {
        return Err("Connect Pear Desktop first (Integrations, Pear Desktop)".into());
    }
    let endpoint = config.endpoint()?;
    if !config.approved() {
        return Err("Pear Desktop needs your approval again: press Connect in Integrations".into());
    }
    let mut c = Client::new(endpoint, &config.access_token, engine.pear.ipc.clone());
    if let Some(pace) = engine.pear.pace.get() {
        c.settle = pace;
    }
    Ok(c)
}

/// What a failed call means for the streamer; a withdrawn access also stops the connection.
pub fn failed(engine: &Rc<Engine>, error: Error) -> String {
    if error == Error::Unauthorized {
        revoked(engine);
    }
    error.to_string()
}

/// The connection: ask for access when needed, then keep the WebSocket open, reconnecting after a
/// drop (sooner after one that worked). A refusal or a withdrawn access ends it.
async fn run(engine: Rc<Engine>, generation: u64, endpoint: Endpoint, approve: bool, auto: bool) {
    if approve {
        set_state(&engine, State::Waiting);
        let client_id = engine.config().pear.client().to_string();
        let client = Client::new(endpoint.clone(), "", engine.pear.ipc.clone());
        crate::say("Pear Desktop: waiting for Allow in Pear Desktop".to_string());
        let answer = client.authorize(&client_id).await;
        if !current(&engine, generation) {
            return;
        }
        match answer {
            Ok(token) => {
                let key = endpoint.key();
                engine.change(|c| {
                    c.pear.access_token = token;
                    c.pear.endpoint_key = key;
                    c.pear.enabled = true;
                });
            }
            Err(e) => return attention(&engine, Problem::of(&e), &e.to_string()),
        }
    } else if !engine.config().pear.enabled {
        engine.change(|c| c.pear.enabled = true);
    }
    let auto = auto || engine.config().pear.auto_connect;
    let mut retries = 0u32;
    let mut ever_up = false;
    loop {
        set_state(
            &engine,
            if retries > 0 {
                State::Reconnecting
            } else {
                State::Connecting
            },
        );
        let end = listen(&engine, generation, &endpoint, &mut ever_up, &mut retries).await;
        if !current(&engine, generation) {
            return;
        }
        match end {
            End::Unauthorized => return revoked(&engine),
            End::Unreachable(why) if !ever_up && !auto => {
                let _ = why;
                return attention(
                    &engine,
                    Problem::NotRunning,
                    &Error::Unreachable(String::new()).to_string(),
                );
            }
            End::Unreachable(_) => crate::core::status::record_failure("pear", crate::core::status::Failure::Connect),
            End::Closed => crate::core::status::record_failure("pear", crate::core::status::Failure::Closed),
        }
        set_state(&engine, State::Reconnecting);
        let wait = engine
            .pear
            .pace
            .get()
            .unwrap_or_else(|| crate::http::reconnect_delay(&mut retries, 60));
        retries = retries.max(1);
        tokio::time::sleep(wait).await;
    }
}

enum End {
    Unauthorized,
    Unreachable(String),
    Closed,
}

/// One WebSocket session, until it ends.
async fn listen(
    engine: &Rc<Engine>,
    generation: u64,
    endpoint: &Endpoint,
    ever_up: &mut bool,
    retries: &mut u32,
) -> End {
    use futures_util::StreamExt;
    use tokio_tungstenite::tungstenite::{protocol::frame::coding::CloseCode, Error as WsError, Message};
    let token = engine.config().pear.access_token.clone();
    let mut url = endpoint.ws();
    if !token.is_empty() {
        url.push_str("?token=");
        url.push_str(&crate::commands::url_encode(&token));
    }
    let opened = tokio::time::timeout(api::CALL_TIMEOUT, crate::http::ws_connect(url.as_str())).await;
    let mut ws = match opened {
        Err(_) => return End::Unreachable("timed out".into()),
        Ok(Err(WsError::Http(r))) if r.status().as_u16() == 401 || r.status().as_u16() == 403 => {
            return End::Unauthorized
        }
        // The address alone: the error can hold the URL, and the URL holds the access.
        Ok(Err(_)) => return End::Unreachable(endpoint.authority()),
        Ok(Ok((ws, _))) => ws,
    };
    let mut up = false;
    let end = loop {
        let Some(message) = ws.next().await else {
            break End::Closed;
        };
        if !current(engine, generation) {
            return End::Closed;
        }
        match message {
            Ok(Message::Text(text)) => {
                let Ok(v) = serde_json::from_str::<Value>(&text) else {
                    continue;
                };
                if !up {
                    if v["type"] != "PLAYER_INFO" {
                        continue;
                    }
                    // Pear Desktop says who it is (PLAYER_INFO) once it accepts the access.
                    up = true;
                    *ever_up = true;
                    *retries = 0;
                    set_state(engine, State::Connected);
                    crate::core::status::clear_failure("pear");
                    crate::say(format!("Pear Desktop: connected to {}", endpoint.authority()));
                    event(engine, T_CONNECTED, Obj::new());
                }
                heard(engine, &v).await;
            }
            Ok(Message::Close(frame)) => {
                break match frame {
                    Some(f) if f.code == CloseCode::Policy => End::Unauthorized,
                    _ => End::Closed,
                };
            }
            Ok(_) => {}
            Err(_) => break End::Closed,
        }
    };
    if up {
        *engine.pear.now.borrow_mut() = Now::default();
        if !matches!(end, End::Unauthorized) {
            event(engine, T_DISCONNECTED, Obj::new());
            crate::warn("Pear Desktop: the connection closed, connecting again".to_string());
        }
        publish_song(engine, None);
    }
    end
}

/// The `song` topic: the song that plays, or nothing.
fn publish_song(engine: &Rc<Engine>, now: Option<&Now>) {
    let value = now.map_or_else(|| json!({"playing": false}), Now::overlay);
    if engine.overlay_value("song").as_ref() != Some(&value) {
        engine.overlay_publish("song", value);
    }
}

fn change_event(engine: &Rc<Engine>, kind: u32, value: String, previous: String) {
    let mut args = Obj::new();
    args.insert("pearValue".into(), value.into());
    args.insert("pearPrevious".into(), previous.into());
    event(engine, kind, args);
}

/// One WebSocket message: what changed fires its trigger, and the `song` topic follows the song, its
/// state and a jump in it (a seek), never the second-by-second position.
pub(crate) async fn heard(engine: &Rc<Engine>, v: &Value) {
    let at = crate::fmt::now_ms();
    let seconds = |k: &str| {
        v[k].as_f64()
            .filter(|n| n.is_finite() && *n >= 0.0)
            .map(|s| (s * 1000.0) as u64)
    };
    let kind = v["type"].as_str().unwrap_or("");
    // Regular position messages need no allocations and no overlay update.
    if kind == "POSITION_CHANGED" {
        let Some(p) = seconds("position") else { return };
        let mut now = engine.pear.now.borrow_mut();
        let seek = p.abs_diff(now.expected(at)) > 1500;
        now.position_ms = p;
        now.at_ms = at;
        if seek {
            publish_song(engine, Some(&now));
        }
        return;
    }
    let before = engine.pear.now.borrow().clone();
    let mut now = before.clone();
    let mut fired = Vec::new();
    let mut publish = false;
    match kind {
        "PLAYER_INFO" => {
            now.song = parse::playing(&v["song"]).map(|p| p.song);
            now.playing = v["isPlaying"].as_bool().unwrap_or(false);
            now.position_ms = seconds("position").unwrap_or(0);
            now.at_ms = at;
            now.volume = v["volume"].as_f64().map(|n| n.clamp(0.0, 100.0).round() as u32);
            now.muted = v["muted"].as_bool().unwrap_or(false);
            now.repeat = v["repeat"].as_str().unwrap_or("").to_string();
            now.shuffle = v["shuffle"].as_bool();
            publish = true;
        }
        "VIDEO_CHANGED" => {
            let playing = parse::playing(&v["song"]);
            now.song = playing.as_ref().map(|p| p.song.clone());
            if let Some(p) = &playing {
                now.playing = !p.paused;
            }
            now.position_ms = seconds("position").unwrap_or(0);
            now.at_ms = at;
            if now.song.as_ref().map(|s| &s.video_id) != before.song.as_ref().map(|s| &s.video_id) {
                fired.push(T_TRACK_CHANGED);
            }
            publish = true;
        }
        "PLAYER_STATE_CHANGED" => {
            now.playing = v["isPlaying"].as_bool().unwrap_or(false);
            if let Some(p) = seconds("position") {
                now.position_ms = p;
            }
            now.at_ms = at;
            if now.playing != before.playing {
                fired.push(if now.playing {
                    T_PLAYBACK_STARTED
                } else {
                    T_PLAYBACK_PAUSED
                });
                publish = true;
            }
        }
        "VOLUME_CHANGED" => {
            now.volume = v["volume"].as_f64().map(|n| n.clamp(0.0, 100.0).round() as u32);
            now.muted = v["muted"].as_bool().unwrap_or(before.muted);
        }
        "REPEAT_CHANGED" => now.repeat = v["repeat"].as_str().unwrap_or("").to_string(),
        "SHUFFLE_CHANGED" => now.shuffle = v["shuffle"].as_bool(),
        _ => return,
    }
    *engine.pear.now.borrow_mut() = now.clone();
    if kind != "PLAYER_INFO" {
        if now.volume != before.volume {
            let text = |n: &Now| n.volume.map(|v| v.to_string()).unwrap_or_default();
            change_event(engine, T_VOLUME_CHANGED, text(&now), text(&before));
        }
        if now.repeat != before.repeat {
            change_event(engine, T_REPEAT_CHANGED, now.repeat.clone(), before.repeat.clone());
        }
        if now.shuffle != before.shuffle {
            let text = |s: Option<bool>| s.map(|s| s.to_string()).unwrap_or_default();
            change_event(engine, T_SHUFFLE_CHANGED, text(now.shuffle), text(before.shuffle));
        }
    }
    if publish {
        publish_song(engine, Some(&now));
    }
    for kind in fired {
        let mut args = now.song.as_ref().map(song_args).unwrap_or_default();
        args.insert("pearPlaying".into(), now.playing.into());
        event(engine, kind, args);
    }
    if kind == "VIDEO_CHANGED" {
        engine
            .pear_track_changed(now.song.as_ref().map(|s| s.video_id.clone()))
            .await;
    }
}

/// The state for the window, MCP and the WebSocket server.
pub fn status(engine: &Rc<Engine>) -> Value {
    let config = engine.config().pear.clone();
    let state = engine.pear.state();
    let now = engine.pear.now.borrow().clone();
    let problem = match state {
        State::Attention(p) => Some(crate::i18n::tr(p.key())),
        _ => None,
    };
    json!({"state": state.name(), "problem": problem, "enabled": config.enabled,
        "endpoint": config.endpoint().map(|e| e.key()).unwrap_or_default(),
        "approved": config.approved(), "autoConnect": config.auto_connect,
        "song": now.song, "playing": now.playing, "positionMs": now.position_ms, "volume": now.volume,
        "muted": now.muted, "repeat": now.repeat, "shuffle": now.shuffle,
        "requests": engine.pear_requests(), "local": detect_local()})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_defaults_are_off_and_the_access_is_bound_to_its_address() {
        let mut c = PearConfig::default();
        assert!(!c.enabled && !c.auto_connect && !c.approved());
        assert_eq!(c.endpoint().unwrap().key(), "http://127.0.0.1:26538");
        c.access_token = "t".into();
        c.endpoint_key = "http://127.0.0.1:26538".into();
        assert!(c.approved());
        c.port = 26539;
        assert!(!c.approved(), "another port needs a new Allow");
        c.port = DEFAULT_PORT;
        c.https = true;
        assert!(!c.approved(), "HTTPS is another address");
        c.client_id = " ".into();
        assert_eq!(c.client(), "streamerz");
    }

    #[test]
    fn the_access_token_is_kept_with_the_secrets() {
        let mut v = json!({"pear": {"accessToken": "secret-access", "host": "127.0.0.1"}});
        let secrets = crate::secrets::split(&mut v);
        assert_eq!(v["pear"]["accessToken"], "");
        assert_eq!(secrets["pear/accessToken"], "secret-access");
        assert_eq!(v["pear"]["host"], "127.0.0.1");
    }

    #[test]
    fn pear_desktops_settings_file_says_whether_its_api_server_is_on() {
        let on =
            read_local(&json!({"plugins": {"api-server": {"enabled": true, "port": 9000, "authStrategy": "NONE"}}}));
        assert!(on.installed && on.api_server);
        assert_eq!(on.port, Some(9000));
        assert_eq!(on.auth, "NONE");
        let off = read_local(&json!({"plugins": {}}));
        assert!(off.installed && !off.api_server && off.port.is_none());
    }

    #[test]
    fn the_overlay_payload_is_the_spotify_one() {
        let now = Now {
            song: Some(parse::Song {
                video_id: "dQw4w9WgXcQ".into(),
                title: "T".into(),
                artists: vec!["A".into()],
                duration_ms: 1000,
                ..Default::default()
            }),
            playing: true,
            position_ms: 10,
            at_ms: 20,
            ..Default::default()
        };
        let v = now.overlay();
        for key in [
            "title",
            "artist",
            "album",
            "cover",
            "playing",
            "durationMs",
            "positionMs",
            "at",
        ] {
            assert!(v.get(key).is_some(), "{key}");
        }
        assert_eq!(Now::default().overlay(), json!({"playing": false}));
        assert_eq!(now.expected(1020), 1010);
    }
}

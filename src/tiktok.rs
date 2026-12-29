//! TikTok Live, read natively (see webcast.rs): chat, gifts, likes, follows, shares, subscriptions
//! and joins fire the TikTok triggers and chat commands. The browser extension handles account access.
//! A live is read up to three ways at once (see feeds.rs), each message once.

use crate::commands::Chat;
use crate::core::status::{record_failure, Failure};
use crate::engine::badge::Badge;
use crate::engine::chatlog::{local_hhmm, normalize_line_emotes, Line};
use crate::engine::Engine;
use crate::model::Obj;
use crate::runner::Handle;
use crate::webcast::RoomLookupError;
use crate::Config;
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::{mpsc, watch};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::Message;

mod browser_feed;
pub mod feeds;
pub mod gifts;

use feeds::Feed;

// TikTok Trigger IDs
pub const T_TIKTOK_CHAT_MESSAGE: u32 = 41001;
pub const T_TIKTOK_GIFT: u32 = 41002;
pub const T_TIKTOK_LIKE: u32 = 41003;
pub const T_TIKTOK_FOLLOW: u32 = 41004;
pub const T_TIKTOK_SHARE: u32 = 41005;
pub const T_TIKTOK_SUBSCRIBE: u32 = 41006;
pub const T_TIKTOK_JOIN: u32 = 41007;
pub const T_TIKTOK_CONNECTED: u32 = 41008;
pub const T_TIKTOK_DISCONNECTED: u32 = 41009;
pub const T_TIKTOK_VIEWER_COUNT: u32 = 41010;
pub const T_TIKTOK_STREAM_ONLINE: u32 = 41011;
pub const T_TIKTOK_STREAM_OFFLINE: u32 = 41012;
pub const T_TIKTOK_ROOM_PIN: u32 = 41013;
pub const T_TIKTOK_MESSAGE_DELETED: u32 = 41014;
pub const T_TIKTOK_MESSAGE_PINNED: u32 = 41015;
pub const T_TIKTOK_MESSAGE_UNPINNED: u32 = 41016;

/// The live being read: its viewers, likes and gifts, for Get Stream Info and Get Top Gifters.
#[derive(Default)]
struct Stream {
    room: String,
    paused: bool,
    pin_id: String,
    viewers: u64,
    likes: u64,
    coins: u64,
    /// By user id: name and coins sent.
    gifters: std::collections::HashMap<String, (String, u64)>,
}

thread_local!(static STREAM: std::cell::RefCell<Stream> = std::cell::RefCell::default());

/// Get Stream Info's variables.
pub fn stream_info(live: bool) -> Obj {
    STREAM.with_borrow(|s| {
        let mut a = Obj::new();
        a.insert("isLive".into(), live.into());
        a.insert("isPaused".into(), (live && s.paused).into());
        a.insert("roomId".into(), s.room.clone().into());
        a.insert("viewerCount".into(), s.viewers.into());
        a.insert("totalLikes".into(), s.likes.into());
        a.insert("totalCoins".into(), s.coins.into());
        a
    })
}

/// Live metrics already tracked in memory: (paused, total likes, gift coins).
pub fn live_metrics() -> (bool, u64, u64) {
    STREAM.with_borrow(|s| (s.paused, s.likes, s.coins))
}

/// Get Top Gifters' variables: the `count` who sent the most coins this live.
pub fn top_gifters(count: usize) -> Obj {
    STREAM.with_borrow(|s| {
        let mut top: Vec<(&String, &(String, u64))> = s.gifters.iter().collect();
        top.sort_by(|a, b| b.1 .1.cmp(&a.1 .1).then_with(|| a.1 .0.cmp(&b.1 .0)));
        top.truncate(count);
        let mut a = Obj::new();
        a.insert("topGifterCount".into(), top.len().into());
        for (i, (id, (name, coins))) in top.iter().enumerate() {
            a.insert(format!("topGifter{i}"), name.clone().into());
            a.insert(format!("topGifter{i}UserId"), (*id).clone().into());
            a.insert(format!("topGifter{i}Coins"), (*coins).into());
        }
        a
    })
}

#[derive(Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase", from = "StoredTikTokConfig")]
pub struct TikTokConfig {
    pub channel: String,
    pub manual_connect: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub bridge_token: String,
    /// Only the name picked in Accounts. The program and enabled profile are checked on each use.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub bridge_browser: String,
    /// The title for the next live, set while offline: TikTok makes each live a new room, so
    /// Streamerz sets it through the browser extension when the live starts.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub next_title: String,
    /// Don't read the live through the browser extension too (it does when it is connected).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub extension_feed_off: bool,
    /// Read the live through a hidden Chromium too (off: it costs a browser while live).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub browser_feed: bool,
    /// Don't start the browser in the background when its link is lost during a live.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub browser_reopen_off: bool,
    /// The wait between two messages sent to TikTok, in milliseconds (none: `SEND_GAP_MS`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub send_gap_ms: Option<u64>,
}

/// The wait between two messages sent to TikTok unless Accounts says otherwise: replies that come
/// faster are hidden or refused by TikTok's spam defense.
pub const SEND_GAP_MS: u64 = 2000;
/// The shortest and longest waits that can be set.
pub const SEND_GAP_RANGE: std::ops::RangeInclusive<u64> = 500..=60_000;

impl TikTokConfig {
    /// The wait between two messages sent to TikTok.
    pub fn send_gap(&self) -> Duration {
        Duration::from_millis(
            self.send_gap_ms
                .unwrap_or(SEND_GAP_MS)
                .clamp(*SEND_GAP_RANGE.start(), *SEND_GAP_RANGE.end()),
        )
    }
}

/// Old logins are read only to preserve the chosen channel, never their credentials.
#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct StoredTikTokConfig {
    channel: String,
    manual_connect: bool,
    bridge_token: String,
    bridge_browser: String,
    next_title: String,
    extension_feed_off: bool,
    browser_feed: bool,
    browser_reopen_off: bool,
    send_gap_ms: Option<u64>,
    broadcaster: Option<LegacyAccount>,
}
#[derive(Deserialize, Default)]
#[serde(default)]
struct LegacyAccount {
    username: String,
}
impl From<StoredTikTokConfig> for TikTokConfig {
    fn from(old: StoredTikTokConfig) -> Self {
        let channel = if old.channel.trim().is_empty() {
            old.broadcaster
                .map(|a| clean_tiktok_channel(&a.username))
                .unwrap_or_default()
        } else {
            old.channel
        };
        Self {
            channel,
            manual_connect: old.manual_connect,
            bridge_token: old.bridge_token,
            bridge_browser: old.bridge_browser,
            next_title: old.next_title,
            extension_feed_off: old.extension_feed_off,
            browser_feed: old.browser_feed,
            browser_reopen_off: old.browser_reopen_off,
            send_gap_ms: old.send_gap_ms,
        }
    }
}

/// Strip URLs, @ signs, and slashes from a TikTok channel input.
pub fn clean_tiktok_channel(input: &str) -> String {
    let mut s = input.trim();
    for prefix in &[
        "https://www.tiktok.com/@",
        "http://www.tiktok.com/@",
        "https://m.tiktok.com/@",
        "http://m.tiktok.com/@",
        "https://tiktok.com/@",
        "http://tiktok.com/@",
        "www.tiktok.com/@",
        "m.tiktok.com/@",
        "tiktok.com/@",
    ] {
        if s.as_bytes()
            .get(..prefix.len())
            .is_some_and(|head| head.eq_ignore_ascii_case(prefix.as_bytes()))
        {
            s = &s[prefix.len()..];
            break;
        }
    }
    s.trim_start_matches('@')
        .split(['/', '?', '#'])
        .next()
        .unwrap_or_default()
        .trim()
        .to_string()
}

#[derive(Clone, Debug, PartialEq, Default)]
pub enum TikTokStatus {
    #[default]
    Disconnected,
    /// Account exists and is currently offline, waiting for stream start.
    Standby(String),
    Connecting(String),
    Connected(String),
    Error(String),
}

pub enum TikTokCmd {
    Connect,
    Disconnect,
}

/// Where one way of reading the live is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FeedState {
    #[default]
    Off,
    Connecting,
    Up,
    /// It failed and is tried again soon.
    Retrying,
}

impl FeedState {
    pub fn id(self) -> &'static str {
        match self {
            FeedState::Off => "off",
            FeedState::Connecting => "connecting",
            FeedState::Up => "up",
            FeedState::Retrying => "retrying",
        }
    }
}

/// What the reader shares with the handle (read from the UI's queries).
#[derive(Clone, Default)]
pub struct Shared {
    connected: Arc<AtomicBool>,
    status: Arc<Mutex<TikTokStatus>>,
    room_id: Arc<Mutex<Option<String>>>,
    /// The room of a live that was lost and is being connected to again: what is written now is for it.
    lost_room: Arc<Mutex<Option<String>>>,
    /// Each way of reading the live (`feeds::ALL` order).
    feeds: Arc<Mutex<[FeedState; 3]>>,
    /// When a live being read was lost, until it is read again or known to be over.
    lost: Arc<Mutex<Option<std::time::Instant>>>,
}

impl AsRef<AtomicBool> for Shared {
    fn as_ref(&self) -> &AtomicBool {
        &self.connected
    }
}

impl Shared {
    fn set(&self, s: TikTokStatus) {
        let was = self
            .connected
            .swap(matches!(s, TikTokStatus::Connected(_)), Ordering::Relaxed);
        match s {
            TikTokStatus::Error(_) | TikTokStatus::Connecting(_) => self.note_lost(was),
            _ => {
                self.over();
                crate::core::status::clear_failure("tiktok");
            }
        }
        if let Ok(mut m) = self.status.lock() {
            *m = s;
        }
        crate::host::changed();
    }

    fn note_lost(&self, was_connected: bool) {
        if let Ok(mut lost) = self.lost.lock() {
            if was_connected && lost.is_none() {
                *lost = Some(std::time::Instant::now());
            }
        }
    }

    /// The live is no longer read: its room is remembered while it may come back.
    fn drop_room(&self) {
        let room = self.room_id.lock().ok().and_then(|mut room| room.take());
        if let (Some(room), Ok(mut lost)) = (room, self.lost_room.lock()) {
            *lost = Some(room);
        }
    }

    fn over(&self) {
        if let Ok(mut room) = self.lost_room.lock() {
            *room = None;
        }
        if let Ok(mut lost) = self.lost.lock() {
            *lost = None;
        }
    }
}

pub type TikTokHandle = Handle<TikTokCmd, Shared>;

impl TikTokHandle {
    pub fn room_id(&self) -> Option<String> {
        self.state.room_id.lock().ok().and_then(|r| r.clone())
    }

    /// The room a message written now is for: the live's, or the one that is coming back.
    pub fn room_written_to(&self) -> Option<String> {
        let lost = || self.state.lost_room.lock().ok().and_then(|room| room.clone());
        self.room_id().or_else(|| self.is_recovering().then(lost).flatten())
    }

    /// Each way of reading the live and where it is.
    pub fn feeds(&self) -> [(Feed, FeedState); 3] {
        let states = self.state.feeds.lock().map(|s| *s).unwrap_or_default();
        feeds::ALL.map(|feed| (feed, states[feed as usize]))
    }

    /// Whether a live that was being read is being connected to again.
    pub fn is_recovering(&self) -> bool {
        let lost = self.state.lost.lock().ok().and_then(|lost| *lost);
        lost.is_some_and(|at| at.elapsed() < crate::engine::outbox::KEEP)
    }

    pub fn is_standby(&self) -> bool {
        matches!(self.current_status(), TikTokStatus::Standby(_))
    }

    pub fn current_status(&self) -> TikTokStatus {
        self.state.status.lock().map(|s| s.clone()).unwrap_or_default()
    }

    /// A live being read, with nothing behind it.
    #[cfg(test)]
    pub(crate) fn test_live(room: &str) -> Self {
        let handle = Self::new(mpsc::unbounded_channel().0, Shared::default());
        handle.set_status(TikTokStatus::Connected("live".into()));
        handle.set_room(Some(room));
        handle
    }

    #[cfg(test)]
    pub(crate) fn set_status(&self, s: TikTokStatus) {
        self.state.set(s);
    }

    #[cfg(test)]
    pub(crate) fn lose_room(&self) {
        self.state.drop_room();
    }

    /// The live is read by Streamerz's own connection (or by none).
    #[cfg(test)]
    pub(crate) fn set_native(&self, up: bool) {
        self.state.feeds.lock().unwrap()[Feed::Native as usize] = if up { FeedState::Up } else { FeedState::Off };
    }

    #[cfg(test)]
    pub(crate) fn set_room(&self, room: Option<&str>) {
        *self.state.room_id.lock().unwrap() = room.map(str::to_owned);
    }
}

pub fn start(engine: Rc<Engine>, cfg: &Arc<watch::Sender<Config>>) -> TikTokHandle {
    let (tx, rx) = mpsc::unbounded_channel();
    let shared = Shared::default();
    let runner = Runner {
        engine,
        cfg: cfg.clone(),
        rx,
        shared: shared.clone(),
        read_task: None,
    };
    tokio::task::spawn_local(runner.run());
    TikTokHandle::new(tx, shared)
}

struct Runner {
    engine: Rc<Engine>,
    cfg: Arc<watch::Sender<Config>>,
    rx: mpsc::UnboundedReceiver<TikTokCmd>,
    shared: Shared,
    read_task: Option<tokio::task::JoinHandle<()>>,
}

enum LiveEnd {
    Standby { never_live: bool },
    NotFound,
    Error(String, u64),
}

impl Runner {
    async fn run(mut self) {
        if self.engine.uses("tiktok")
            && !self.cfg.borrow().tiktok.manual_connect
            && !self.cfg.borrow().tiktok.channel.trim().is_empty()
        {
            self.connect();
        }
        while let Some(cmd) = self.rx.recv().await {
            match cmd {
                TikTokCmd::Connect if !self.engine.uses("tiktok") => {}
                TikTokCmd::Connect => self.connect(),
                TikTokCmd::Disconnect => {
                    if let Some(task) = self.read_task.take() {
                        task.abort();
                        if self.shared.connected.load(Ordering::Relaxed) {
                            disconnected(&self.engine, &self.cfg.borrow().tiktok.channel);
                        }
                    }
                    if let Ok(mut room) = self.shared.room_id.lock() {
                        *room = None;
                    }
                    self.engine.chat_polls_clear("tiktok");
                    self.engine.chat_unpinned("tiktok", "");
                    crate::host::polls_changed();
                    self.engine.tiktok_bridge.stop_recovery();
                    self.shared.set(TikTokStatus::Disconnected);
                    crate::say("TikTok: disconnected".into());
                }
            }
        }
    }

    fn connect(&mut self) {
        gifts::invalidate();
        let was = self.shared.connected.swap(false, Ordering::Relaxed);
        self.shared.note_lost(was);
        self.engine.set_chat_viewers("tiktok", None);
        self.shared.drop_room();
        if let Some(task) = self.read_task.take() {
            task.abort();
        }
        let (engine, cfg, shared) = (self.engine.clone(), self.cfg.clone(), self.shared.clone());
        self.read_task = Some(tokio::task::spawn_local(async move {
            let mut said = String::new();
            let mut standby_logged = false;
            let mut consecutive_errors: u32 = 0;
            // The OBS stream to TikTok already warned about, so it's said once.
            let mut warned_for: Option<std::time::Instant> = None;
            loop {
                let (channel, known_account) = {
                    let c = cfg.borrow();
                    let ch = clean_tiktok_channel(&c.tiktok.channel);
                    let known = engine.tiktok_bridge.user().eq_ignore_ascii_case(&ch);
                    (ch, known)
                };
                if channel.is_empty() {
                    shared.set(TikTokStatus::Error("set the channel".into()));
                    return;
                }
                let attempt_start = std::time::Instant::now();
                let wait = match live(&engine, &cfg, &channel, known_account, &shared).await {
                    Ok(()) => {
                        said.clear();
                        standby_logged = false;
                        consecutive_errors = 0;
                        2
                    }
                    Err(LiveEnd::Standby { never_live }) => {
                        if shared.connected.load(Ordering::Relaxed) {
                            disconnected(&engine, &channel);
                        }
                        if let Ok(mut room) = shared.room_id.lock() {
                            *room = None;
                        }
                        consecutive_errors = 0;
                        // Not live is no news: the connections window shows the standby.
                        if !standby_logged {
                            standby_logged = true;
                            said.clear();
                        }
                        let obs = crate::core::outputs::streaming_to("tiktok");
                        let label = if obs.is_some() {
                            format!("OBS is streaming to TikTok, waiting for @{channel} to go live")
                        } else if never_live {
                            format!("@{channel} isn't live yet")
                        } else {
                            format!("@{channel} isn't live, waiting")
                        };
                        engine.tiktok_bridge.stop_recovery();
                        shared.set(TikTokStatus::Standby(label));
                        if let Some(since) = obs {
                            warn_obs_waiting(&mut warned_for, since, || {
                                format!(
                                    "TikTok: OBS has been streaming to TikTok for 3 minutes, but @{channel} isn't live \
                                     there yet. Check the stream key and the account in Accounts. Still checking."
                                )
                            });
                            obs_retry(since)
                        } else if engine.stream_warming_up() {
                            10
                        } else if never_live {
                            120
                        } else {
                            90
                        }
                    }
                    Err(LiveEnd::NotFound) => {
                        if shared.connected.load(Ordering::Relaxed) {
                            disconnected(&engine, &channel);
                        }
                        if let Ok(mut room) = shared.room_id.lock() {
                            *room = None;
                        }
                        consecutive_errors = 0;
                        let msg = format!("@{channel} not found, check the @handle in Accounts");
                        if msg != said {
                            crate::warn(format!("TikTok: {msg}"));
                            said.clone_from(&msg);
                            standby_logged = false;
                        }
                        engine.tiktok_bridge.stop_recovery();
                        shared.set(TikTokStatus::Error(msg));
                        record_failure("tiktok", Failure::NotFound);
                        180
                    }
                    Err(LiveEnd::Error(e, base_wait)) => {
                        let was_connected = shared.connected.load(Ordering::Relaxed);
                        if was_connected {
                            disconnected(&engine, &channel);
                            if attempt_start.elapsed() >= Duration::from_secs(30) {
                                consecutive_errors = 0;
                                said.clear();
                            }
                        }
                        shared.drop_room();
                        consecutive_errors = consecutive_errors.saturating_add(1);
                        let mut wait = reconnect_wait(base_wait, consecutive_errors);
                        // OBS sends to TikTok: keep trying often until the chat connects.
                        if let Some(since) = crate::core::outputs::streaming_to("tiktok") {
                            wait = wait.min(obs_retry(since));
                        }
                        if e != said {
                            crate::warn(format!("TikTok (@{channel}): {e}"));
                            said.clone_from(&e);
                            standby_logged = false;
                        }
                        shared.set(TikTokStatus::Error(format!("{e}, retrying in {wait}s")));
                        let reason = if was_connected {
                            Failure::Closed
                        } else {
                            Failure::Connect
                        };
                        record_failure("tiktok", reason);
                        wait
                    }
                };
                tokio::select! {
                    _ = tokio::time::sleep(Duration::from_secs(wait)) => {}
                    _ = engine.live_wake.notified() => {
                        // Only worth a line when it changes what happens (not while connected).
                        if !shared.connected.load(Ordering::Relaxed) {
                            crate::say(format!("TikTok: stream started, checking @{channel}"));
                        }
                    }
                }
            }
        }));
    }
}

/// How long OBS may stream to a platform before its live not showing up is worth a warning.
pub(crate) const OBS_LIVE_WARN: Duration = Duration::from_secs(180);

/// Seconds between checks while OBS streams to the platform and its live isn't found yet: often
/// at first, a little less once it has been a while.
pub(crate) fn obs_retry(since: std::time::Instant) -> u64 {
    if since.elapsed() < OBS_LIVE_WARN {
        10
    } else {
        20
    }
}

/// Warns once per OBS stream that the live still isn't there after `OBS_LIVE_WARN`.
pub(crate) fn warn_obs_waiting(
    warned_for: &mut Option<std::time::Instant>,
    since: std::time::Instant,
    message: impl FnOnce() -> String,
) {
    if since.elapsed() >= OBS_LIVE_WARN && *warned_for != Some(since) {
        *warned_for = Some(since);
        crate::warn(message());
    }
}

/// Exponential backoff for consecutive errors, capped at 60s (or `base` if larger).
fn reconnect_wait(base: u64, consecutive_errors: u32) -> u64 {
    if consecutive_errors <= 1 {
        return base;
    }
    let shift = (consecutive_errors - 1).min(5);
    base.saturating_mul(1u64 << shift).min(60.max(base))
}

/// How long each way waits before it is tried again, by how many times in a row it failed.
const WAY_RETRY: [u64; 5] = [2, 5, 15, 30, 60];
/// A way that sent nothing for this long is reconnected (TikTok sends the viewer count every few
/// seconds, so a working one never goes quiet).
const WAY_QUIET: Duration = Duration::from_secs(60);
/// Lagging again within this long, the extension's frame starts over, then the extension itself.
const STRIKES_WITHIN: Duration = Duration::from_secs(600);

struct Way {
    out: mpsc::UnboundedSender<Vec<u8>>,
    task: tokio::task::JoinHandle<()>,
    up_at: Option<tokio::time::Instant>,
    last_rx: tokio::time::Instant,
    /// When this way joined, in unix seconds: comments older than this are the room's recent ones.
    joined_sec: u64,
    generation: u64,
}

/// The ways one live is read, each its own connection.
struct Ways {
    engine: Rc<Engine>,
    room: u64,
    url: String,
    cookie: String,
    ttwid: String,
    queue: feeds::Queue,
    generation: u64,
    open: [Option<Way>; 3],
    fails: [u32; 3],
    retry_at: [Option<tokio::time::Instant>; 3],
    /// The extension's recent laggings (it is restarted harder each time).
    strikes: Vec<tokio::time::Instant>,
    shared: Shared,
}

impl Ways {
    fn wanted(&self, feed: Feed) -> bool {
        let c = self.engine.config();
        match feed {
            Feed::Native => true,
            Feed::Extension => !c.tiktok.extension_feed_off && self.engine.tiktok_bridge.relays(),
            Feed::Browser => c.tiktok.browser_feed,
        }
    }

    fn open(&mut self, feed: Feed) {
        self.close(feed);
        let (out, rx) = mpsc::unbounded_channel();
        self.generation += 1;
        let tx = self.queue.way(feed, self.generation);
        let (engine, url, cookie, ttwid) = (
            self.engine.clone(),
            self.url.clone(),
            self.cookie.clone(),
            self.ttwid.clone(),
        );
        let task = tokio::task::spawn_local(async move {
            let why = match feed {
                Feed::Native => native_way(url, cookie, &tx, rx).await,
                Feed::Extension => extension_way(engine, url, &tx, rx).await,
                Feed::Browser => browser_feed::run(url, ttwid, &tx, rx).await,
            };
            tx.down(why).await;
        });
        self.open[feed as usize] = Some(Way {
            out,
            task,
            up_at: None,
            last_rx: tokio::time::Instant::now(),
            joined_sec: 0,
            generation: self.generation,
        });
        self.retry_at[feed as usize] = None;
        self.show();
    }

    /// Ends a way without a Down (the caller knows).
    fn close(&mut self, feed: Feed) {
        if let Some(way) = self.open[feed as usize].take() {
            way.task.abort();
            if feed == Feed::Extension {
                self.engine.tiktok_bridge.relay_close();
            }
            self.show();
        }
    }

    /// A way ended by itself: tried again later, sooner if it had been working a while.
    fn ended(&mut self, feed: Feed, now: tokio::time::Instant) {
        if let Some(way) = self.open[feed as usize].take() {
            if way.up_at.is_some_and(|at| now.duration_since(at) > WAY_QUIET) {
                self.fails[feed as usize] = 0;
            }
        }
        let fails = &mut self.fails[feed as usize];
        let wait = WAY_RETRY[(*fails as usize).min(WAY_RETRY.len() - 1)];
        *fails += 1;
        self.retry_at[feed as usize] = Some(now + Duration::from_secs(wait));
        self.show();
    }

    fn up(&mut self, feed: Feed, now: tokio::time::Instant) {
        if let Some(way) = self.open[feed as usize].as_mut() {
            way.up_at = Some(now);
            way.last_rx = now;
            way.joined_sec = crate::fmt::now_secs();
        }
        self.send(feed, crate::webcast::heartbeat(self.room));
        self.send(feed, crate::webcast::enter_room(self.room));
        self.show();
    }

    fn send(&self, feed: Feed, bytes: Vec<u8>) {
        match (feed, &self.open[feed as usize]) {
            (Feed::Extension, Some(way)) if way.up_at.is_some() => self.engine.tiktok_bridge.relay_send(&bytes),
            (_, Some(way)) if way.up_at.is_some() => {
                let _ = way.out.send(bytes);
            }
            _ => {}
        }
    }

    fn any_open(&self) -> bool {
        self.open.iter().any(Option::is_some)
    }

    /// Opens what is wanted and due, closes what is no longer wanted.
    fn tend(&mut self, now: tokio::time::Instant) {
        for feed in feeds::ALL {
            let wanted = self.wanted(feed);
            let open = self.open[feed as usize].is_some();
            if open && !wanted && feed != Feed::Native {
                self.close(feed);
            } else if !open && wanted && self.retry_at[feed as usize].is_none_or(|at| at <= now) {
                self.open(feed);
            }
        }
    }

    /// A way that missed what the others got: reconnected; the extension harder each time.
    fn restart(&mut self, feed: Feed, now: tokio::time::Instant) {
        if feed == Feed::Extension {
            self.close(feed);
            self.strike(now);
            return;
        }
        self.open(feed);
    }

    /// The extension's way failed again (it fell behind, or its socket didn't open): first its socket
    /// is opened again, then its TikTok frame starts over, then its whole connection.
    fn strike(&mut self, now: tokio::time::Instant) {
        self.strikes.retain(|at| now.duration_since(*at) < STRIKES_WITHIN);
        self.strikes.push(now);
        match self.strikes.len() {
            1 => {}
            2 => {
                crate::warn("TikTok: starting the browser extension's TikTok frame over".into());
                self.engine.tiktok_bridge.relay_reset();
            }
            _ => {
                crate::warn("TikTok: restarting the browser extension's connection".into());
                self.engine.tiktok_bridge.restart();
                self.strikes.clear();
            }
        }
        // The extension needs a moment for a new frame or connection.
        let at = &mut self.retry_at[Feed::Extension as usize];
        *at = Some((*at).unwrap_or(now).max(now + Duration::from_secs(5)));
        self.show();
    }

    /// What the connections window and Accounts show about each way.
    fn show(&self) {
        let states = feeds::ALL.map(|feed| match &self.open[feed as usize] {
            Some(way) if way.up_at.is_some() => FeedState::Up,
            Some(_) => FeedState::Connecting,
            None if self.retry_at[feed as usize].is_some() => FeedState::Retrying,
            None => FeedState::Off,
        });
        if let Ok(mut s) = self.shared.feeds.lock() {
            *s = states;
        }
        crate::host::changed();
    }
}

impl Drop for Ways {
    fn drop(&mut self) {
        for feed in feeds::ALL {
            if let Some(way) = self.open[feed as usize].take() {
                way.task.abort();
                if feed == Feed::Extension {
                    self.engine.tiktok_bridge.relay_close();
                }
            }
        }
        if let Ok(mut s) = self.shared.feeds.lock() {
            *s = [FeedState::Off; 3];
        }
        crate::host::changed();
    }
}

/// Streamerz's own WebSocket to the live.
async fn native_way(url: String, cookie: String, tx: &feeds::Tx, mut out: mpsc::UnboundedReceiver<Vec<u8>>) -> String {
    let mut req = match url.into_client_request() {
        Ok(req) => req,
        Err(e) => return e.to_string(),
    };
    for (k, v) in [
        ("User-Agent", crate::webcast::UA),
        ("Referer", "https://www.tiktok.com/"),
        ("Origin", "https://www.tiktok.com"),
        ("Cookie", &cookie),
    ] {
        if let Ok(v) = v.parse() {
            req.headers_mut().insert(k, v);
        }
    }
    let ws = match tokio::time::timeout(Duration::from_secs(20), crate::http::ws_connect(req)).await {
        Err(_) => return "timed out joining".into(),
        Ok(Err(tokio_tungstenite::tungstenite::Error::Http(r))) => {
            let why = r
                .headers()
                .get("Handshake-Msg")
                .and_then(|v| v.to_str().ok())
                .unwrap_or("refused");
            return format!("couldn't join ({why})");
        }
        Ok(Err(e)) => return format!("couldn't join ({e})"),
        Ok(Ok((ws, _))) => ws,
    };
    let (mut w, mut r) = ws.split();
    if let Err(why) = tx.up().await {
        return why;
    }
    loop {
        tokio::select! {
            bytes = out.recv() => {
                let Some(bytes) = bytes else { return "closed".into() };
                match tokio::time::timeout(Duration::from_secs(15), w.send(Message::Binary(bytes.into()))).await {
                    Ok(Ok(())) => {}
                    Ok(Err(e)) => return format!("connection lost ({e})"),
                    Err(_) => return "sending timed out".into(),
                }
            }
            m = r.next() => match m {
                Some(Ok(Message::Binary(d))) => {
                    if let Err(why) = tx.frame(d.to_vec()) {
                        return why;
                    }
                }
                Some(Ok(_)) => {}
                Some(Err(e)) => return format!("connection lost ({e})"),
                None => return "TikTok closed the connection".into(),
            }
        }
    }
}

/// The live's WebSocket opened in the browser extension's TikTok frame.
async fn extension_way(
    engine: Rc<Engine>,
    url: String,
    tx: &feeds::Tx,
    mut out: mpsc::UnboundedReceiver<Vec<u8>>,
) -> String {
    let mut relayed = match engine.tiktok_bridge.relay_open(&url).await {
        Ok(rx) => rx,
        Err(e) => return e,
    };
    if let Err(why) = tx.up().await {
        return why;
    }
    loop {
        tokio::select! {
            // Sending goes straight to the bridge (`Ways::send`); this only ends with the way.
            bytes = out.recv() => if bytes.is_none() { return "closed".into() },
            m = relayed.recv() => match m {
                Some(crate::tiktok_bridge::Relayed::Frame(d)) => {
                    if let Err(why) = tx.frame(d) {
                        engine.tiktok_bridge.relay_close();
                        return why;
                    }
                }
                Some(crate::tiktok_bridge::Relayed::Closed(why)) => return why,
                None => return "the extension's connection closed".into(),
            }
        }
    }
}

/// The gift catalog read once a live is joined (given up with the live).
type GiftRead<'a> = std::pin::Pin<Box<dyn std::future::Future<Output = Result<Value, String>> + 'a>>;

/// The channel's live, read every way there is, until the stream ends or no way can read it.
async fn live(
    engine: &Rc<Engine>,
    _cfg: &watch::Sender<Config>,
    channel: &str,
    known_account: bool,
    shared: &Shared,
) -> Result<(), LiveEnd> {
    if !matches!(shared.status.lock().map(|s| s.clone()), Ok(TikTokStatus::Standby(_))) {
        shared.set(TikTokStatus::Connecting(format!("checking @{channel}'s live...")));
    }
    let session = engine.tiktok_bridge.session().await;
    let ttwid = match browser_ttwid(&session) {
        Some(cookie) => cookie.to_string(),
        None => crate::webcast::ttwid().await.map_err(|e| LiveEnd::Error(e, 15))?,
    };
    let lookup = crate::webcast::room_id(channel, &ttwid, known_account).await;
    // Public lookup can be challenged while the browser's signed, logged-in request still works.
    let lookup = if matches!(lookup, Err(RoomLookupError::Transient(_))) && engine.tiktok_bridge.ready() {
        crate::tiktok_bridge::room_id(engine, channel).await
    } else {
        lookup
    };
    let room = match lookup {
        Ok(r) => r,
        Err(RoomLookupError::NeverLive) => return Err(LiveEnd::Standby { never_live: true }),
        Err(RoomLookupError::Offline) => return Err(LiveEnd::Standby { never_live: false }),
        Err(RoomLookupError::NotFound) => return Err(LiveEnd::NotFound),
        Err(RoomLookupError::Transient(e)) => return Err(LiveEnd::Error(e, 30)),
    };
    if let Ok(mut r) = shared.room_id.lock() {
        *r = Some(room.to_string());
    }
    gifts::invalidate();
    let cookie = if browser_ttwid(&session).is_some() {
        session
    } else {
        let mut cookie = format!("ttwid={ttwid}");
        if !session.is_empty() {
            cookie.push_str("; ");
            cookie.push_str(&session);
        }
        cookie
    };
    let (queue, mut rx) = feeds::channel();
    let mut ways = Ways {
        engine: engine.clone(),
        room,
        url: crate::webcast::ws_url(room),
        cookie,
        ttwid,
        queue,
        generation: 0,
        open: [None, None, None],
        fails: [0; 3],
        retry_at: [None; 3],
        strikes: Vec::new(),
        shared: shared.clone(),
    };
    let opened = tokio::time::Instant::now();
    ways.tend(opened);
    let mut check = feeds::Check::default();
    let mut hb = tokio::time::interval(Duration::from_secs(10));
    hb.tick().await;
    let mut started = false;
    let mut first_way: Option<Feed> = None;
    let mut last_why = String::new();
    let mut gift_request: Option<GiftRead<'_>> = None;
    loop {
        tokio::select! {
            _ = async { gift_request.as_mut().unwrap().await }, if gift_request.is_some() => { gift_request = None; }
            _ = hb.tick() => {
                let now = tokio::time::Instant::now();
                if !started && now.duration_since(opened) > Duration::from_secs(30) {
                    let why = if last_why.is_empty() { "no answer".to_string() } else { last_why.clone() };
                    return Err(LiveEnd::Error(format!("couldn't join @{channel}'s live ({why})"), 5));
                }
                for feed in feeds::ALL {
                    ways.send(feed, crate::webcast::heartbeat(room));
                    let quiet = ways.open[feed as usize]
                        .as_ref()
                        .is_some_and(|w| w.up_at.is_some() && now.duration_since(w.last_rx) >= WAY_QUIET);
                    if quiet {
                        crate::warn(format!("TikTok: {} got nothing for a minute, reconnecting it", feed.name()));
                        check.down(feed);
                        ways.restart(feed, now);
                    }
                }
                for feed in check.sweep(now.into_std()) {
                    crate::warn(format!(
                        "TikTok: {} missed messages the other ways got, reconnecting it",
                        feed.name()
                    ));
                    check.down(feed);
                    ways.restart(feed, now);
                }
                ways.tend(now);
                if started && !check.any_up() && !ways.any_open() {
                    return Err(LiveEnd::Error(format!("lost @{channel}'s live ({last_why})"), 2));
                }
            }
            event = rx.recv() => {
                let Some(feeds::Update { feed, generation, event }) = event else {
                    return Err(LiveEnd::Error("TikTok closed the connection".into(), 2));
                };
                let Some(way) = ways.open[feed as usize].as_mut().filter(|w| w.generation == generation) else {
                    continue;
                };
                let now = tokio::time::Instant::now();
                match event {
                    feeds::Event::Up => {
                        check.up(feed, now.into_std());
                        ways.up(feed, now);
                        if !started {
                            started = true;
                            first_way = Some(feed);
                            joined(engine, channel, room, shared);
                            gift_request = Some(Box::pin(gifts::refresh(engine)));
                        } else {
                            crate::say(format!("TikTok: reading @{channel}'s live through {} too", feed.name()));
                        }
                    }
                    feeds::Event::Down(why) => {
                        let was_up = check.is_up(feed);
                        check.down(feed);
                        ways.ended(feed, now);
                        if feed == Feed::Extension && !was_up && engine.tiktok_bridge.relays() {
                            ways.strike(now);
                        }
                        if was_up {
                            crate::warn(format!("TikTok: {} lost @{channel}'s live ({why})", feed.name()));
                        }
                        last_why = why;
                        if !check.any_up() && !ways.any_open() {
                            let wait = if started { 2 } else { 5 };
                            let what = if started { "lost" } else { "couldn't join" };
                            return Err(LiveEnd::Error(format!("{what} @{channel}'s live ({last_why})"), wait));
                        }
                    }
                    feeds::Event::Frame(data, _bytes, _frame) => {
                        way.last_rx = now;
                        let (way_joined, way_up) = (way.joined_sec, way.up_at.unwrap_or(now));
                        let lead = feeds::ALL.into_iter().find(|f| check.is_up(*f));
                        let frame = crate::webcast::read_frame(&data, |id| {
                            check.saw(feed, id, now.into_std()) && (id != 0 || lead == Some(feed))
                        });
                        if let Some(ack) = frame.ack {
                            ways.send(feed, ack);
                        }
                        // A way's first seconds bring the room's recent comments: the first way's are
                        // shown, not run, and a later way's are old news (only then: a clock off by
                        // a few seconds would otherwise drop real ones).
                        let joining = now.duration_since(way_up) < Duration::from_secs(4);
                        let welcome = joining && first_way == Some(feed);
                        let mut prejoin_batch = Vec::new();
                        for (name, data) in frame.events {
                            if name == "streamEnd" {
                                crate::say(format!("TikTok: @{channel}'s live stream ended"));
                                if !engine.chat_stream_ended("tiktok") {
                                    crate::notify::send(crate::notify::Kind::Streams, "Streamerz", &crate::i18n::trf("chat.state_ended_title", &[("platform", "TikTok")]));
                                }
                                engine.chat_stream("tiktok", false);
                                let mut args = stream_info(false);
                                args.insert("channel".into(), channel.into());
                                engine.fire(T_TIKTOK_STREAM_OFFLINE, "TikTokStreamOffline", "TikTok", "tiktok", &args, |_| true);
                                engine.emit("TikTok", "StreamOffline", || &args);
                                return Err(LiveEnd::Standby { never_live: false });
                            }
                            if joining && name == "chat" && is_prejoin_comment(&data, way_joined) {
                                if welcome {
                                    if let Some(line) = tiktok_chat_line(channel, &data) {
                                        prejoin_batch.push(line);
                                    }
                                }
                                continue;
                            }
                            handle_tiktok_event(engine, channel, name, &data);
                        }
                        if !prejoin_batch.is_empty() {
                            engine.chat_welcome("tiktok", prejoin_batch);
                        }
                    }
                }
            }
        }
    }
}

/// The first way joined the live: it is connected, and a room not seen before is a new live.
fn joined(engine: &Rc<Engine>, channel: &str, room: u64, shared: &Shared) {
    engine.chat_welcome("tiktok", Vec::new());
    shared.set(TikTokStatus::Connected(format!("live @{channel}")));
    crate::tiktok_bridge::recover(engine, false);
    crate::say(format!("TikTok: connected to @{channel}'s live (room {room})"));
    engine.settle_role("tiktok");
    engine.chat_stream("tiktok", true);
    let mut args = Obj::new();
    args.insert("channel".into(), channel.into());
    args.insert("roomId".into(), room.to_string().into());
    // A room not seen before is a new live: its tallies start over, and Stream Online fires.
    let new_live = STREAM.with_borrow_mut(|s| {
        s.paused = false;
        let new = s.room != room.to_string();
        if new {
            *s = Stream {
                room: room.to_string(),
                ..Stream::default()
            };
        }
        new
    });
    if new_live {
        engine.fire(
            T_TIKTOK_STREAM_ONLINE,
            "TikTokStreamOnline",
            "TikTok",
            "tiktok",
            &args,
            |_| true,
        );
        engine.emit("TikTok", "StreamOnline", || &args);
        engine.reset_first_words(Some("tiktok"));
        crate::core::stream::tiktok_live_started(engine);
    } else {
        crate::core::stream::tiktok_title_ready(engine);
    }
    engine.fire(T_TIKTOK_CONNECTED, "TikTokConnected", "TikTok", "tiktok", &args, |_| {
        true
    });
    engine.emit("TikTok", "Connected", || &args);
}

/// Reuse the browser's existing device cookie instead of downloading an anonymous page each lookup.
fn browser_ttwid(session: &str) -> Option<&str> {
    session
        .split(';')
        .find_map(|part| part.trim().strip_prefix("ttwid=").filter(|s| !s.is_empty()))
}

fn comment_unix_sec(d: &Value) -> u64 {
    let raw = d["createTime"].as_u64().unwrap_or(0);
    if raw > 10_000_000_000 {
        raw / 1000
    } else {
        raw
    }
}

fn is_prejoin_comment(d: &Value, joined_sec: u64) -> bool {
    let ts = comment_unix_sec(d);
    ts > 0 && ts.saturating_add(2) < joined_sec
}

/// The badges of a TikTok event's sender, and the colour of their name. The ones TikTok sends are used as they
/// are; a role it says without a badge for it gets the drawing Streamerz has.
pub fn tiktok_badges_and_color(channel: &str, d: &Value) -> (Vec<Badge>, String) {
    let unique_id = d["uniqueId"].as_str().unwrap_or("");
    let broadcaster = !channel.is_empty() && unique_id.eq_ignore_ascii_case(channel);
    let moderator = d["isModerator"].as_bool().unwrap_or(false);
    let subscriber = d["isSubscriber"].as_bool().unwrap_or(false);
    let friend = d["followRole"].as_u64() == Some(2);

    let mut badges: Vec<Badge> = match d["badgeList"].as_array() {
        Some(list) => list.iter().filter_map(Badge::from_arg).collect(),
        None => d["badgeUrls"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(|url| Badge::new("tiktok:badge", url))
            .collect(),
    };
    badges.retain(|badge| badge.url.is_empty() || badge.url.starts_with("https://"));
    let has = |badges: &[Badge], kinds: &[&str]| badges.iter().any(|b| kinds.contains(&&b.key[..]));
    let role = if broadcaster { "tiktok:host" } else { "tiktok:moderator" };
    if (broadcaster || moderator) && !has(&badges, &[role]) {
        badges.insert(0, Badge::new(role, ""));
    }
    if subscriber && !has(&badges, &["tiktok:subscriber", "tiktok:fans", "tiktok:badge"]) {
        badges.push(Badge::new("tiktok:subscriber", ""));
    }
    if friend && !broadcaster && !has(&badges, &["tiktok:friend"]) {
        badges.push(Badge::new("tiktok:friend", ""));
    }

    let color = if broadcaster {
        "#FE2C55"
    } else if moderator {
        "#25F4EE"
    } else if subscriber {
        "#FF9F2E"
    } else {
        "#8EC5FF"
    };
    (badges, color.to_string())
}

/// TikTok's chat smileys: a viewer's `[laughcry]` comes as that text, and TikTok's own app draws the
/// picture it keeps for the word. Streamerz has the same pictures (`assets/emotes/tiktok`).
pub(crate) const SMILEYS: [&str; 24] = [
    "congrat",
    "heart",
    "hi",
    "jolliekissingface",
    "jolliesatisfied",
    "jolliespeechless",
    "jolliewow",
    "laugh",
    "laughcry",
    "rockycool",
    "rockyloveit",
    "rockyproud",
    "rockyserious",
    "rosieawkward",
    "rosiecute",
    "rosiedislike",
    "rosiekisskiss",
    "sageclever",
    "sagefulfilled",
    "sagemoney",
    "sagethink",
    "thanks",
    "thumb",
    "wow",
];

/// Where a smiley's picture is: on the overlay server's built-in folder, so an overlay page draws it
/// as it is and the core's picture cache reads it from the program.
pub(crate) fn smiley_url(name: &str) -> String {
    format!("/overlays/-/emotes/tiktok/{name}.png")
}

/// The smileys in `text`, as (`[name]`, picture) pairs, each once.
pub(crate) fn tiktok_smileys(text: &str) -> Vec<(String, String)> {
    if !text.contains('[') {
        return Vec::new();
    }
    SMILEYS
        .iter()
        .map(|name| (format!("[{name}]"), *name))
        .filter(|(token, _)| text.contains(token.as_str()))
        .map(|(token, name)| (token, smiley_url(name)))
        .collect()
}

/// The stickers of a comment (the subscriber emotes TikTok sends with a picture address).
fn tiktok_stickers(d: &Value) -> Vec<(String, String)> {
    d["emotes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|e| {
            let tok = e["token"].as_str()?;
            let url = e["url"].as_str()?;
            (!tok.is_empty() && url.starts_with("https://")).then(|| (tok.to_string(), url.to_string()))
        })
        .collect()
}

/// Every picture of a comment: its stickers, then the smileys typed in it.
pub(crate) fn tiktok_emotes(d: &Value) -> Vec<(String, String)> {
    let mut emotes = tiktok_stickers(d);
    emotes.extend(tiktok_smileys(d["comment"].as_str().unwrap_or_default()));
    emotes
}

fn tiktok_chat_line(channel: &str, d: &Value) -> Option<Line> {
    let s = |k: &str| d[k].as_str().unwrap_or("").to_string();
    let user = Some(s("nickname"))
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| s("uniqueId"));
    let comment = s("comment");
    if user.is_empty() || comment.is_empty() {
        return None;
    }
    let raw_emotes = tiktok_emotes(d);
    let (text, emotes) = normalize_line_emotes("tiktok", comment, &raw_emotes);
    let (badges, color) = tiktok_badges_and_color(channel, d);
    let ts = comment_unix_sec(d);
    let time = if ts > 0 {
        local_hhmm(ts as i64)
    } else {
        crate::fmt::shown_time(&crate::fmt::now())
    };
    Some(Line {
        platform: "tiktok".into(),
        msg_id: s("msgId"),
        time,
        ts: i64::try_from(ts).unwrap_or(i64::MAX).saturating_mul(1000),
        user,
        user_id: s("userId"),
        handle: d["uniqueId"].as_str().filter(|s| !s.is_empty()).map(Box::<str>::from),
        text,
        emotes,
        broadcaster: !channel.is_empty() && s("uniqueId").eq_ignore_ascii_case(channel),
        moderator: d["isModerator"].as_bool().unwrap_or(false),
        subscriber: d["isSubscriber"].as_bool().unwrap_or(false),
        badges,
        color,
        historical: true,
        ..Default::default()
    })
}

fn disconnected(engine: &Rc<Engine>, channel: &str) {
    gifts::invalidate();
    engine.set_chat_viewers("tiktok", None);
    engine.chat_unpinned("tiktok", "");
    STREAM.with_borrow_mut(|s| {
        s.paused = false;
        s.pin_id.clear();
        s.viewers = 0;
    });
    let mut args = Obj::new();
    args.insert("channel".into(), clean_tiktok_channel(channel).into());
    engine.fire(
        T_TIKTOK_DISCONNECTED,
        "TikTokDisconnected",
        "TikTok",
        "tiktok",
        &args,
        |_| true,
    );
    engine.emit("TikTok", "Disconnected", || &args);
}

/// One TikTok event (TikTok-Live-Connector names and fields, as webcast.rs makes them): its
/// trigger, the WebSocket event, and for chat the commands and the Chat tab.
pub fn handle_tiktok_event(engine: &Rc<Engine>, channel: &str, event: &str, d: &Value) {
    if presentation_event(engine, channel, event, d) {
        return;
    }
    let (kind, name, ev) = match event {
        "chat" => (T_TIKTOK_CHAT_MESSAGE, "TikTokChatMessage", "ChatMessage"),
        "gift" => (T_TIKTOK_GIFT, "TikTokGift", "Gift"),
        "like" => (T_TIKTOK_LIKE, "TikTokLike", "Like"),
        "follow" => (T_TIKTOK_FOLLOW, "TikTokFollow", "Follow"),
        "share" => (T_TIKTOK_SHARE, "TikTokShare", "Share"),
        "subscribe" => (T_TIKTOK_SUBSCRIBE, "TikTokSubscribe", "Subscribe"),
        "member" => (T_TIKTOK_JOIN, "TikTokJoin", "Join"),
        "roomUser" => (T_TIKTOK_VIEWER_COUNT, "TikTokViewerCountUpdate", "ViewerCountUpdate"),
        _ => return,
    };
    // Every few seconds, mostly the same: only a change fires.
    if event == "roomUser" {
        let n = d["viewerCount"].as_u64().unwrap_or(0);
        engine.set_chat_viewers("tiktok", d["viewerCount"].as_u64());
        if STREAM.with_borrow_mut(|s| std::mem::replace(&mut s.viewers, n)) == n {
            return;
        }
    }
    let s = |k: &str| d[k].as_str().unwrap_or("").to_string();
    let user = Some(s("nickname"))
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| s("uniqueId"));
    let mut args: Obj = d.as_object().cloned().unwrap_or_default().into_iter().collect();
    if event == "gift" {
        gifts::enrich(&mut args);
    }
    args.insert("user".into(), user.clone().into());
    args.insert("channel".into(), channel.into());
    let (badges, color) = tiktok_badges_and_color(channel, d);
    // The site shows them on what a person does too, not only on what they say.
    if matches!(event, "chat" | "gift" | "follow" | "share" | "subscribe") {
        args.insert("badges".into(), badges.iter().map(Badge::arg).collect());
    }
    match event {
        "chat" => {
            args.insert("message".into(), s("comment").into());
            args.insert("color".into(), color.into());
        }
        "gift" => {
            gifts::observe(d);
            let coins = args
                .get("diamondCount")
                .and_then(Value::as_u64)
                .unwrap_or(0)
                .saturating_mul(d["repeatCount"].as_u64().unwrap_or(1).max(1));
            args.insert("coins".into(), coins.into());
            // A combo gift (type 1) repeats with a growing count while it lasts: counted when it ends.
            let done =
                args.get("giftType").and_then(Value::as_u64) != Some(1) || d["repeatEnd"].as_bool() == Some(true);
            let uid = s("userId");
            let total = STREAM.with_borrow_mut(|st| {
                if done {
                    st.coins = st.coins.saturating_add(coins);
                    if uid.is_empty() {
                        return coins;
                    }
                    if coins > 0 {
                        let g = st.gifters.entry(uid).or_insert_with(|| (user.clone(), 0));
                        if !user.is_empty() {
                            g.0.clone_from(&user);
                        }
                        g.1 = g.1.saturating_add(coins);
                        return g.1;
                    }
                }
                if uid.is_empty() {
                    0
                } else {
                    st.gifters.get(&uid).map_or(0, |g| g.1)
                }
            });
            args.insert("userTotalCoins".into(), total.into());
        }
        "like" => {
            args.insert("totalLikes".into(), d["totalLikeCount"].clone());
            STREAM.with_borrow_mut(|st| st.likes = st.likes.max(d["totalLikeCount"].as_u64().unwrap_or(0)));
        }
        _ => {}
    }
    engine.fire(kind, name, "TikTok", "tiktok", &args, |t| {
        event != "gift" || gifts::matches_args(t, &args)
    });
    engine.emit("TikTok", ev, || &args);
    if event == "chat" {
        let flag = |k: &str| d[k].as_bool().unwrap_or(false);
        engine.chat(&Chat {
            platform: "tiktok".into(),
            source: 4_194_304,
            msg_id: s("msgId"),
            user,
            user_id: s("userId"),
            text: s("comment"),
            emotes: tiktok_emotes(d),
            broadcaster: !channel.is_empty() && s("uniqueId").eq_ignore_ascii_case(channel),
            moderator: flag("isModerator"),
            subscriber: flag("isSubscriber"),
            args,
            ..Default::default()
        });
    }
}

/// Updates existing chat presentation without inventing Streamer.bot trigger IDs.
fn presentation_event(engine: &Rc<Engine>, channel: &str, event: &str, d: &Value) -> bool {
    let emitted = match event {
        "messageDelete" => {
            let msg_ids: Vec<String> = d["deleteMsgIds"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(String::from)
                .collect();
            let user_ids: Vec<String> = d["deleteUserIds"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(String::from)
                .collect();
            for id in &msg_ids {
                engine.chat_remove("tiktok", id, "");
                engine.chat_unpinned("tiktok", id);
            }
            for id in &user_ids {
                engine.chat_remove("tiktok", "", id);
            }
            let mut args = Obj::new();
            args.insert("channel".into(), channel.into());
            args.insert("messageIds".into(), json!(msg_ids));
            args.insert("userIds".into(), json!(user_ids));
            if let Some(first) = msg_ids.first() {
                args.insert("messageId".into(), first.clone().into());
            }
            if let Some(first) = user_ids.first() {
                args.insert("userId".into(), first.clone().into());
            }
            engine.fire(
                T_TIKTOK_MESSAGE_DELETED,
                "TikTokMessageDeleted",
                "TikTok/Chat",
                "tiktok",
                &args,
                |_| true,
            );
            "MessageDeleted"
        }
        "roomPin" => {
            let chat = &d["chatMessage"];
            let msg_id = chat["msgId"].as_str().filter(|id| *id != "0").unwrap_or_default();
            let pin_msg_id = d["pinMsgId"]
                .as_str()
                .filter(|id| !id.is_empty() && *id != "0")
                .unwrap_or_default();
            let mut args = Obj::new();
            args.insert("channel".into(), channel.into());
            args.insert("pinMsgId".into(), pin_msg_id.into());
            args.insert("messageId".into(), msg_id.into());
            let pin_user = chat["nickname"]
                .as_str()
                .filter(|s| !s.is_empty())
                .or_else(|| chat["uniqueId"].as_str())
                .unwrap_or_default();
            args.insert("user".into(), pin_user.into());
            if let Some(uid) = chat["userId"].as_str().filter(|s| !s.is_empty()) {
                args.insert("userId".into(), uid.into());
            }
            if let Some(uniq) = chat["uniqueId"].as_str().filter(|s| !s.is_empty()) {
                args.insert("uniqueId".into(), uniq.into());
            }
            args.insert("message".into(), chat["comment"].as_str().unwrap_or_default().into());
            let operator_by = d["operator"]["nickname"]
                .as_str()
                .filter(|s| !s.is_empty())
                .or_else(|| d["operator"]["uniqueId"].as_str().filter(|s| !s.is_empty()));
            if let Some(by) = operator_by {
                args.insert("pinnedBy".into(), by.into());
            }
            match d["action"].as_u64() {
                Some(1) if !msg_id.is_empty() && chat["comment"].as_str().is_some_and(|s| !s.is_empty()) => {
                    STREAM.with_borrow_mut(|s| s.pin_id = pin_msg_id.into());
                    let mut text = chat["comment"].as_str().unwrap_or_default().to_string();
                    for (token, _) in tiktok_stickers(chat) {
                        text = text.replace(&token, crate::i18n::tr("tip.tiktok_emote"));
                    }
                    engine.chat_pinned(crate::engine::chatlog::Pin {
                        platform: "tiktok".into(),
                        msg_id: msg_id.into(),
                        user: pin_user.into(),
                        text,
                        by: operator_by.unwrap_or_default().into(),
                        // Expiry units are not established by the schema. Follow explicit cancellation.
                        until: None,
                    });
                    args.insert("action".into(), "pin".into());
                    engine.fire(
                        T_TIKTOK_ROOM_PIN,
                        "TikTokRoomPin",
                        "TikTok/Chat",
                        "tiktok",
                        &args,
                        |_| true,
                    );
                    engine.fire(
                        T_TIKTOK_MESSAGE_PINNED,
                        "TikTokMessagePinned",
                        "TikTok/Chat",
                        "tiktok",
                        &args,
                        |_| true,
                    );
                }
                Some(2) => {
                    let id = d["pinMsgId"].as_str().filter(|id| !id.is_empty() && *id != "0");
                    if STREAM.with_borrow(|s| id.is_some_and(|id| !s.pin_id.is_empty() && id != s.pin_id)) {
                        return true;
                    }
                    engine.chat_unpinned("tiktok", msg_id);
                    STREAM.with_borrow_mut(|s| s.pin_id.clear());
                    args.insert("action".into(), "unpin".into());
                    engine.fire(
                        T_TIKTOK_ROOM_PIN,
                        "TikTokRoomPin",
                        "TikTok/Chat",
                        "tiktok",
                        &args,
                        |_| true,
                    );
                    engine.fire(
                        T_TIKTOK_MESSAGE_UNPINNED,
                        "TikTokMessageUnpinned",
                        "TikTok/Chat",
                        "tiktok",
                        &args,
                        |_| true,
                    );
                }
                _ => return true,
            }
            "MessagePinned"
        }
        "streamPaused" | "streamResumed" => {
            let paused = event == "streamPaused";
            if STREAM.with_borrow_mut(|s| std::mem::replace(&mut s.paused, paused)) == paused {
                return true;
            }
            crate::core::stream::tiktok_paused(paused);
            engine.chat_note(
                "tiktok",
                crate::i18n::tr(if paused {
                    "chat.tiktok_paused"
                } else {
                    "chat.tiktok_resumed"
                })
                .into(),
            );
            if paused {
                "StreamPaused"
            } else {
                "StreamResumed"
            }
        }
        _ => return false,
    };
    engine.emit("TikTok", emitted, || {
        let mut data = d.clone();
        data["channel"] = channel.into();
        data
    });
    true
}

#[cfg(test)]
pub mod tests {
    use super::*;

    #[test]
    fn a_stream_obs_sends_is_checked_often_and_warned_about_once() {
        let now = std::time::Instant::now();
        assert_eq!(obs_retry(now), 10);
        let long = now - OBS_LIVE_WARN - Duration::from_secs(1);
        assert_eq!(obs_retry(long), 20);
        let mut warned = None;
        let mut said = 0;
        warn_obs_waiting(&mut warned, now, || {
            said += 1;
            String::new()
        });
        assert_eq!(said, 0, "not before three minutes");
        for _ in 0..3 {
            warn_obs_waiting(&mut warned, long, || {
                said += 1;
                String::new()
            });
        }
        assert_eq!(said, 1, "once per stream");
        let next = long - Duration::from_secs(1);
        warn_obs_waiting(&mut warned, next, || {
            said += 1;
            String::new()
        });
        assert_eq!(said, 2, "again for a new stream");
    }

    #[test]
    fn reconnect_clears_the_old_room_before_looking_up_the_new_channel() {
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let shared = Shared::default();
            shared.connected.store(true, Ordering::Relaxed);
            *shared.room_id.lock().unwrap() = Some("old room".into());
            let mut runner = Runner {
                engine: crate::engine::tests::engine(json!({"actions":[]})),
                cfg: Arc::new(watch::channel(Config::default()).0),
                rx: mpsc::unbounded_channel().1,
                shared: shared.clone(),
                read_task: None,
            };
            runner.connect();
            assert!(!shared.connected.load(Ordering::Relaxed));
            assert!(shared.room_id.lock().unwrap().is_none());
            runner.read_task.take().unwrap().abort();
        });
    }

    #[test]
    fn disconnect_publishes_the_missing_viewer_count() {
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(json!({"actions": []}));
            engine.dev_mode();
            engine.simulate_chat_connection("tiktok", Some(true));
            let (tx, mut rx) = mpsc::unbounded_channel();
            let subs = std::collections::HashMap::from([("Overlay".into(), ["viewers".into()].into())]);
            engine.listen(1, &subs, &tx);
            handle_tiktok_event(&engine, "host", "roomUser", &json!({"viewerCount": 42}));
            let count: Value = serde_json::from_str(&rx.try_recv().unwrap()).unwrap();
            assert_eq!(count["data"]["tiktok"], 42);
            disconnected(&engine, "host");
            let cleared: Value = serde_json::from_str(&rx.try_recv().unwrap()).unwrap();
            assert_eq!(cleared["data"]["tiktok"], Value::Null);
            assert_eq!(cleared["data"]["total"], 0);
        });
    }

    #[test]
    fn old_accounts_preserve_the_channel_but_not_their_credentials() {
        let old = json!({"broadcaster": {"username": "@creator", "sessionCookie": "old"},
            "bot": {"username": "old_bot", "sessionCookie": "old"}, "bridgeToken": "pairing"});
        let config: TikTokConfig = serde_json::from_value(old).unwrap();
        assert_eq!(config.channel, "creator");
        assert_eq!(config.bridge_token, "pairing");
        let saved = serde_json::to_value(&config).unwrap();
        assert!(saved.get("broadcaster").is_none() && saved.get("bot").is_none());
        let chosen: TikTokConfig =
            serde_json::from_value(json!({"channel": "other", "broadcaster": {"username": "creator"}})).unwrap();
        assert_eq!(chosen.channel, "other");
    }

    #[test]
    fn test_clean_tiktok_channel() {
        assert_eq!(clean_tiktok_channel("https://www.tiktok.com/@streamer"), "streamer");
        assert_eq!(clean_tiktok_channel("http://tiktok.com/@cooluser/"), "cooluser");
        assert_eq!(clean_tiktok_channel("@awesome_creator"), "awesome_creator");
        assert_eq!(clean_tiktok_channel("just_name"), "just_name");
        assert_eq!(clean_tiktok_channel("  @spaced_name/  "), "spaced_name");
        for suffix in ["/live", "/live?lang=en", "/video/123#comments", "?lang=en", "/?share=1"] {
            assert_eq!(
                clean_tiktok_channel(&format!("https://www.tiktok.com/@creator{suffix}")),
                "creator"
            );
        }
    }

    #[test]
    fn browser_device_cookie_is_reused_without_accepting_similar_names() {
        assert_eq!(
            browser_ttwid("sessionid=s; ttwid=device%7Ctoken; uid_tt=u"),
            Some("device%7Ctoken")
        );
        assert_eq!(browser_ttwid("ttwid=; sessionid=s"), None);
        assert_eq!(browser_ttwid("other_ttwid=no; notttwid=no"), None);
        assert_eq!(browser_ttwid(""), None);
    }

    #[test]
    fn tiktok_badges_and_colors_from_platform_payload() {
        let d = json!({
            "uniqueId": "mod_user",
            "nickname": "Mod",
            "isModerator": true,
            "isSubscriber": true,
            "badgeUrls": ["https://p16-webcast.tiktokcdn.com/sub_lv1.png"],
        });
        let (badges, color) = tiktok_badges_and_color("streamer", &d);
        assert_eq!(color, "#25F4EE");
        assert_eq!(badges[0], Badge::new("tiktok:moderator", ""));
        assert_eq!(
            badges[1],
            Badge::new("tiktok:badge", "https://p16-webcast.tiktokcdn.com/sub_lv1.png")
        );

        // The platform's own badge of a role takes the place of ours.
        let own = Badge::new("tiktok:moderator", "https://p16-webcast.tiktokcdn.com/moderator.png");
        let mut d = d;
        d["badgeList"] = json!([
            own.arg(),
            Badge::new("tiktok:fans", "https://p16-webcast.tiktokcdn.com/fans.png").arg()
        ]);
        let (badges, _) = tiktok_badges_and_color("streamer", &d);
        assert_eq!(badges.len(), 2);
        assert_eq!(badges[0], own);
    }

    /// A chat from TikTok's wire format runs a command, as the real stream would.
    #[test]
    fn chat_runs_commands() {
        let cfg = Arc::new(watch::channel(Config::default()).0);
        let engine = Engine::new(cfg, |_| {});
        let d = json!({ "nickname": "Tester", "uniqueId": "tester", "userId": "1", "comment": "hi" });
        handle_tiktok_event(&engine, "mychannel", "chat", &d);
        let gift = json!({ "nickname": "G", "giftName": "Rose", "diamondCount": 1, "repeatCount": 10 });
        handle_tiktok_event(&engine, "mychannel", "gift", &gift);
        handle_tiktok_event(&engine, "mychannel", "roomUser", &json!({}));
    }

    #[test]
    fn deleted_messages_and_user_history_remove_their_pins() {
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let e = crate::engine::tests::engine(json!({"actions": []}));
            e.dev_mode();
            e.change(|c| c.window.chat.save_history = true);
            let chat =
                json!({"msgId": "100", "userId": "42", "uniqueId": "creator", "nickname": "Creator", "comment": ":)"});
            handle_tiktok_event(&e, "fixture", "chat", &chat);
            handle_tiktok_event(
                &e,
                "fixture",
                "roomPin",
                &json!({"action": 1, "pinMsgId": "200", "chatMessage": chat}),
            );
            assert_eq!(e.chat_pins()[0].text, ":)");
            // A cancellation for the previous pin cannot remove the newer one.
            handle_tiktok_event(&e, "fixture", "roomPin", &json!({"action": 2, "pinMsgId": "199"}));
            assert_eq!(e.chat_pins().len(), 1);
            handle_tiktok_event(&e, "fixture", "messageDelete", &json!({"deleteMsgIds": ["100"]}));
            assert!(e.chat_pins().is_empty());
            assert!(
                e.chat_sync(999, 0)
                    .2
                    .iter()
                    .find(|l| l.msg_id == "100")
                    .unwrap()
                    .deleted
            );
            let mut next = chat.clone();
            next["msgId"] = json!("101");
            handle_tiktok_event(&e, "fixture", "chat", &next);
            handle_tiktok_event(
                &e,
                "fixture",
                "roomPin",
                &json!({"action": 1, "pinMsgId": "201", "chatMessage": next}),
            );
            handle_tiktok_event(&e, "fixture", "messageDelete", &json!({"deleteUserIds": ["42"]}));
            assert!(e.chat_pins().is_empty());
            assert!(e
                .chat_sync(999, 0)
                .2
                .iter()
                .filter(|l| l.user_id == "42")
                .all(|l| l.deleted));
        });
    }

    #[test]
    fn paused_lives_keep_the_connection_and_emit_only_changes() {
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let e = crate::engine::tests::engine(json!({"actions": []}));
            e.dev_mode();
            e.change(|c| c.window.chat.save_history = true);
            e.simulate_chat_connection("tiktok", Some(true));
            STREAM.with_borrow_mut(|s| *s = Stream::default());
            let (tx, mut rx) = mpsc::unbounded_channel();
            e.listen(
                900,
                &std::collections::HashMap::from([("TikTok".into(), std::collections::HashSet::from(["*".into()]))]),
                &tx,
            );
            handle_tiktok_event(&e, "fixture", "streamPaused", &json!({}));
            handle_tiktok_event(&e, "fixture", "streamPaused", &json!({}));
            assert!(e.chat_connected("tiktok"));
            assert_eq!(stream_info(true)["isPaused"], true);
            assert_eq!(stream_info(false)["isPaused"], false);
            assert!(rx.try_recv().unwrap().contains("StreamPaused"));
            assert!(rx.try_recv().is_err());
            handle_tiktok_event(&e, "fixture", "streamResumed", &json!({}));
            assert_eq!(stream_info(true)["isPaused"], false);
            assert!(rx.try_recv().unwrap().contains("StreamResumed"));
            assert_eq!(e.chat_sync(999, 0).2.iter().filter(|l| l.note).count(), 2);
        });
    }

    /// Combo gifts count once, when they end; the top gifters and stream info come from that.
    #[test]
    fn tallies_gifts_and_viewers() {
        STREAM.with_borrow_mut(|s| *s = Stream::default());
        let cfg = Arc::new(watch::channel(Config::default()).0);
        let engine = Engine::new(cfg, |_| {});
        let gift = |id: &str, n: u64, end: bool| json!({ "userId": id, "nickname": id, "giftType": 1, "diamondCount": 5, "repeatCount": n, "repeatEnd": end });
        for (id, n, end) in [("a", 1, false), ("a", 3, true), ("b", 2, true), ("b", 1, true)] {
            handle_tiktok_event(&engine, "me", "gift", &gift(id, n, end));
        }
        handle_tiktok_event(&engine, "me", "roomUser", &json!({ "viewerCount": 42 }));
        let top = top_gifters(5);
        assert_eq!(
            (top["topGifter0"].clone(), top["topGifter0Coins"].clone()),
            (json!("a"), json!(15))
        );
        assert_eq!(top["topGifter1Coins"], 15);
        let info = stream_info(true);
        assert_eq!(
            (info["totalCoins"].clone(), info["viewerCount"].clone()),
            (json!(30), json!(42))
        );
    }

    #[test]
    fn gift_streak_fires_once_at_end_and_skips_incomplete_gifters() {
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            STREAM.with_borrow_mut(|s| *s = Stream::default());
            let mut action = crate::edit::new_action("Gift", "");
            action.triggers.push(crate::edit::new_trigger(T_TIKTOK_GIFT));
            action
                .sub_actions
                .push(json!({"id": "s1", "type": 1003, "enabled": true, "variableName": "fires", "value": "1", "persisted": false, "autoType": false, "index": 0}).as_object().unwrap().clone());
            let e = crate::engine::tests::engine(json!({"actions": [action]}));
            // Streak in progress and missing repeatEnd must not count coins or populate top gifters.
            handle_tiktok_event(
                &e,
                "host",
                "gift",
                &json!({"userId": "u1", "nickname": "First", "giftId": 5655, "giftType": 1, "diamondCount": 2, "repeatCount": 1, "repeatEnd": false}),
            );
            handle_tiktok_event(
                &e,
                "host",
                "gift",
                &json!({"userId": "u1", "nickname": "First", "giftId": 5655, "giftType": 1, "diamondCount": 2, "repeatCount": 2}),
            );
            assert_eq!(stream_info(true)["totalCoins"], 0);
            assert_eq!(top_gifters(5)["topGifterCount"], 0);
            // Streak ends: counted once, display name updated, and trigger fires.
            handle_tiktok_event(
                &e,
                "host",
                "gift",
                &json!({"userId": "u1", "nickname": "Renamed", "giftId": 5655, "giftType": 1, "diamondCount": 2, "repeatCount": 4, "repeatEnd": true}),
            );
            assert_eq!(stream_info(true)["totalCoins"], 8);
            let top = top_gifters(5);
            assert_eq!(top["topGifterCount"], 1);
            assert_eq!(top["topGifter0"], "Renamed");
            assert_eq!(top["topGifter0Coins"], 8);
            // Non-combo gift with repeatEnd=false still counts immediately.
            handle_tiktok_event(
                &e,
                "host",
                "gift",
                &json!({"userId": "u2", "nickname": "Big", "giftId": 999, "giftType": 2, "diamondCount": 50, "repeatCount": 1, "repeatEnd": false}),
            );
            assert_eq!(stream_info(true)["totalCoins"], 58);
            assert_eq!(top_gifters(5)["topGifter0"], "Big");
        });
    }

    #[test]
    fn reconnect_wait_backs_off_and_caps() {
        assert_eq!(reconnect_wait(2, 1), 2);
        assert_eq!(reconnect_wait(2, 2), 4);
        assert_eq!(reconnect_wait(2, 3), 8);
        assert_eq!(reconnect_wait(2, 4), 16);
        assert_eq!(reconnect_wait(2, 5), 32);
        assert_eq!(reconnect_wait(2, 6), 60);
        assert_eq!(reconnect_wait(2, 20), 60);
        assert_eq!(reconnect_wait(30, 1), 30);
        assert_eq!(reconnect_wait(30, 2), 60);
        assert_eq!(reconnect_wait(90, 2), 90);
    }

    #[test]
    fn disconnect_clears_cached_room_id() {
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let shared = Shared::default();
            *shared.room_id.lock().unwrap() = Some("12345".into());
            let (tx, rx) = mpsc::unbounded_channel();
            let runner = Runner {
                engine: crate::engine::tests::engine(json!({"actions": []})),
                cfg: Arc::new(watch::channel(Config::default()).0),
                rx,
                shared: shared.clone(),
                read_task: None,
            };
            let handle = TikTokHandle::new(tx, shared.clone());
            let task = tokio::task::spawn_local(runner.run());
            handle.send(TikTokCmd::Disconnect);
            drop(handle);
            let _ = tokio::time::timeout(Duration::from_secs(1), task).await;
            assert!(shared.room_id.lock().unwrap().is_none());
        });
    }

    #[test]
    fn chat_line_saturates_huge_timestamp_and_checks_non_empty_channel() {
        let line = tiktok_chat_line(
            "",
            &json!({"nickname": "Guest", "uniqueId": "", "comment": "hi", "createTime": u64::MAX}),
        )
        .unwrap();
        assert_eq!(line.ts, i64::MAX);
        assert!(!line.broadcaster);
        assert_eq!(clean_tiktok_channel("HTTPS://M.TIKTOK.COM/@Creator/live"), "Creator");
    }

    #[test]
    fn smileys_typed_as_words_show_as_their_pictures() {
        let line = tiktok_chat_line(
            "",
            &json!({"nickname": "Aline", "comment": "[laughcry][laughcry] ok [heart] [notone] [laugh"}),
        )
        .unwrap();
        assert_eq!(line.text, "[laughcry] [laughcry] ok [heart] [notone] [laugh");
        assert_eq!(
            line.emotes,
            vec![
                ("[heart]".to_string(), "/overlays/-/emotes/tiktok/heart.png".to_string()),
                (
                    "[laughcry]".to_string(),
                    "/overlays/-/emotes/tiktok/laughcry.png".to_string()
                ),
            ]
        );
        // A pin keeps the smiley's word: only stickers become "TikTok emote".
        assert!(tiktok_stickers(&json!({"comment": "[heart]"})).is_empty());
        for name in SMILEYS {
            let file =
                std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("assets/emotes/tiktok/{name}.png"));
            assert!(file.is_file(), "{name}");
        }
    }
}

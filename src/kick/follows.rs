//! Individual follows only. A public total can't identify a follower or distinguish
//! simultaneous follows and unfollows. Kick's Advanced picks where they come from: the kick.com
//! website session (unofficial, `session.rs`), the Streamerz relay of Kick's signed webhooks (or the
//! user's own app posting to the local HTTP server), Streamlabs or StreamElements (when the Kick
//! channel is linked there), automatic or off.
//!
//! A fallback source (or, in Automatic, every source after the first that is up) is held for
//! `FALLBACK_WAIT`: when the main source delivers the same follower meanwhile, only that runs.
//!
//! Every follow gets an event key, `kick-follow-<channel id>-<follower id>-<unix time>`: the same
//! follower seen again by another source within two minutes is that event, logged and given its key,
//! and doesn't run the actions twice.
use super::*;
use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    time::Instant,
};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;

const EVENT: &str = "channel.followed";
/// The Streamerz account feature that opens the relay.
pub(crate) const RELAY_FEATURE: &str = "kick_follows";
/// Maximum WebSocket text frame accepted from a Kick webhook relay (64 KiB raw Kick body plus
/// JSON envelope and escaping).
pub(crate) const MAX_RELAY_FRAME_BYTES: usize = 131_072;
/// Maximum HTTP body accepted on the local Kick webhook endpoint (64 KiB).
const MAX_LOCAL_WEBHOOK_BYTES: usize = 65_536;
/// Deadline for a Custom VPS relay health check request.
const RELAY_TEST_TIMEOUT: Duration = Duration::from_secs(10);

/// Event groups a user can request from a Custom VPS Kick webhook relay.
/// Each entry is `(group_id, locale_label_key, kick_v1_event_names)`.
pub const RELAY_EVENT_GROUPS: [(&str, &str, &[&str]); 6] = [
    ("follows", "accounts.kick_follows.group_follows", &["channel.followed"]),
    (
        "live",
        "accounts.kick_follows.group_live",
        &["livestream.status.updated", "livestream.metadata.updated"],
    ),
    (
        "subscriptions",
        "accounts.kick_follows.group_subscriptions",
        &[
            "channel.subscription.new",
            "channel.subscription.renewal",
            "channel.subscription.gifts",
        ],
    ),
    (
        "moderation",
        "accounts.kick_follows.group_moderation",
        &["moderation.banned"],
    ),
    ("kicks", "accounts.kick_follows.group_kicks", &["kicks.gifted"]),
    ("chat", "accounts.kick_follows.group_chat", &["chat.message.sent"]),
];

/// Expand selected group IDs into deduplicated Kick v1 event names in canonical order.
pub fn expand_relay_event_groups(groups: &[String]) -> Vec<&'static str> {
    let mut out = Vec::new();
    for (id, _, events) in RELAY_EVENT_GROUPS {
        if groups.iter().any(|g| g == id) {
            for ev in events.iter() {
                if !out.contains(ev) {
                    out.push(*ev);
                }
            }
        }
    }
    out
}

/// Validate and deduplicate selected Custom VPS relay event group IDs.
pub fn validate_relay_events(groups: &[String]) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    for g in groups {
        let trimmed = g.trim();
        if !RELAY_EVENT_GROUPS.iter().any(|(id, _, _)| *id == trimmed) {
            return Err(format!("unknown Kick relay event group {trimmed:?}"));
        }
        if !out.iter().any(|seen: &String| seen == trimmed) {
            out.push(trimmed.to_owned());
        }
    }
    if out.is_empty() {
        return Err(crate::i18n::tr("accounts.kick_follows.relay_events_required").into());
    }
    Ok(out)
}

/// Validate and normalize a Custom VPS relay origin (`https://host[:port]`).
/// Rejects insecure schemes, paths, queries, fragments, user info and invalid host/port values.
pub fn normalize_relay_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(crate::i18n::tr("accounts.kick_follows.relay_url_required").into());
    }
    let Some((scheme, rest)) = trimmed.split_once("://") else {
        return Err(crate::i18n::tr("accounts.kick_follows.relay_url_https").into());
    };
    if !scheme.eq_ignore_ascii_case("https") {
        return Err(crate::i18n::tr("accounts.kick_follows.relay_url_https").into());
    }
    let authority = rest.strip_suffix('/').unwrap_or(rest);
    if authority.is_empty()
        || authority.contains('/')
        || authority.contains('?')
        || authority.contains('#')
        || authority.contains('@')
        || authority.bytes().any(|b| b <= 0x20 || b == 0x7f)
    {
        return Err(crate::i18n::tr("accounts.kick_follows.relay_url_origin").into());
    }
    let (host, port) = if let Some(after_open) = authority.strip_prefix('[') {
        let Some((ipv6, tail)) = after_open.split_once(']') else {
            return Err(crate::i18n::tr("accounts.kick_follows.relay_url_origin").into());
        };
        if ipv6.is_empty() || ipv6.parse::<std::net::Ipv6Addr>().is_err() {
            return Err(crate::i18n::tr("accounts.kick_follows.relay_url_origin").into());
        }
        let port = match tail {
            "" => None,
            t => {
                let p = t
                    .strip_prefix(':')
                    .and_then(|s| s.parse::<u16>().ok())
                    .filter(|p| *p > 0)
                    .ok_or_else(|| crate::i18n::tr("accounts.kick_follows.relay_url_origin").to_owned())?;
                Some(p)
            }
        };
        (format!("[{}]", ipv6.to_ascii_lowercase()), port)
    } else {
        let (h, p) = match authority.rsplit_once(':') {
            Some((h, p)) => {
                let port = p
                    .parse::<u16>()
                    .ok()
                    .filter(|p| *p > 0)
                    .ok_or_else(|| crate::i18n::tr("accounts.kick_follows.relay_url_origin").to_owned())?;
                (h, Some(port))
            }
            None => (authority, None),
        };
        let valid_host = !h.is_empty()
            && h.len() <= 253
            && !h.starts_with('.')
            && !h.ends_with('.')
            && h.split('.').all(|label| {
                !label.is_empty()
                    && label.len() <= 63
                    && !label.starts_with('-')
                    && !label.ends_with('-')
                    && label.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            });
        if !valid_host {
            return Err(crate::i18n::tr("accounts.kick_follows.relay_url_origin").into());
        }
        (h.to_ascii_lowercase(), p)
    };
    Ok(match port {
        Some(443) | None => format!("https://{host}"),
        Some(p) => format!("https://{host}:{p}"),
    })
}

/// Canonical `host[:port]` extracted from a relay URL, for safe UI labels.
pub fn relay_host(url: &str) -> &str {
    url.trim()
        .strip_prefix("https://")
        .or_else(|| url.trim().strip_prefix("http://"))
        .unwrap_or(url.trim())
        .trim_end_matches('/')
}

/// Where follows come from, as chosen in Kick's Advanced.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FollowSource {
    /// Combine available sources for the watched channel, pairing their deliveries.
    #[default]
    Auto,
    Session,
    Relay,
    Streamlabs,
    #[serde(rename = "streamelements")]
    StreamElements,
    #[serde(rename = "custom_vps")]
    CustomVps,
    Off,
}

impl FollowSource {
    pub const ALL: [Self; 7] = [
        Self::Auto,
        Self::Session,
        Self::Relay,
        Self::Streamlabs,
        Self::StreamElements,
        Self::CustomVps,
        Self::Off,
    ];
    /// The form's options, in the order of `ALL` (locale keys).
    pub const LABELS: &'static [&'static str] = &[
        "accounts.kick_follows.auto",
        "accounts.kick_follows.session",
        "accounts.kick_follows.relay",
        "accounts.kick_follows.streamlabs",
        "accounts.kick_follows.streamelements",
        "accounts.kick_follows.custom_vps",
        "accounts.kick_follows.off",
    ];

    pub fn is_auto(&self) -> bool {
        *self == Self::Auto
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Session => "session",
            Self::Relay => "relay",
            Self::Streamlabs => "streamlabs",
            Self::StreamElements => "streamelements",
            Self::CustomVps => "custom_vps",
            Self::Off => "off",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.id() == id)
    }

    /// The fallback form's options: none, then each source (Custom VPS is primary-only).
    pub const FALLBACKS: [Option<Self>; 5] = [
        None,
        Some(Self::Session),
        Some(Self::Relay),
        Some(Self::Streamlabs),
        Some(Self::StreamElements),
    ];
    pub const FALLBACK_LABELS: &'static [&'static str] = &[
        "accounts.kick_follows.no_fallback",
        "accounts.kick_follows.session",
        "accounts.kick_follows.relay",
        "accounts.kick_follows.streamlabs",
        "accounts.kick_follows.streamelements",
    ];

    /// How its follows are delivered.
    fn feed(self) -> Option<Feed> {
        Some(match self {
            Self::Session => Feed::Session,
            Self::Relay | Self::CustomVps => Feed::Signed,
            Self::Streamlabs => Feed::Streamlabs,
            Self::StreamElements => Feed::StreamElements,
            Self::Auto | Self::Off => return None,
        })
    }

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|s| *s == self).unwrap_or(0)
    }
}

/// The way follows would come, from the choice and what is available.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Way {
    None,
    Session,
    Relay,
    CustomVps,
}

/// The kick.com login or the relay that listens, from the choice, its fallback and what is available.
/// The other one may run beside it (`secondary_session`).
pub(crate) fn way(choice: FollowSource, fallback: Option<FollowSource>, relay: bool, session: bool) -> Way {
    use FollowSource::*;
    match choice {
        Auto if relay => Way::Relay,
        Auto if session => Way::Session,
        Auto | Off => Way::None,
        // The session runs beside the relay.
        Session if fallback == Some(Relay) && relay => Way::Relay,
        Session => Way::Session,
        Relay => Way::Relay,
        CustomVps => Way::CustomVps,
        Streamlabs | StreamElements => match fallback {
            Some(Session) => Way::Session,
            Some(Relay) => Way::Relay,
            _ => Way::None,
        },
    }
}

/// How long a follow from a fallback waits for the main source.
#[cfg(not(test))]
const FALLBACK_WAIT: Duration = Duration::from_secs(10);
#[cfg(test)]
const FALLBACK_WAIT: Duration = Duration::from_millis(300);

/// The sources whose follows count, most trusted first: a follow from one waits for those before it
/// that are up. Automatic: the relay, the kick.com login, Streamlabs, StreamElements.
fn order(k: &KickConfig) -> Vec<Feed> {
    match k.follow_source() {
        FollowSource::Auto => vec![Feed::Signed, Feed::Session, Feed::Streamlabs, Feed::StreamElements],
        FollowSource::Off => Vec::new(),
        main => main
            .feed()
            .into_iter()
            .chain(k.follow_fallback().and_then(FollowSource::feed))
            .collect(),
    }
}

/// Whether a source is connected now, so a follow it would deliver is worth waiting for.
fn feed_up(engine: &Engine, feed: Feed) -> bool {
    match feed {
        Feed::Signed => {
            matches!(
                source(engine),
                Source::Hosted(_) | Source::Local(..) | Source::CustomVps { .. }
            ) && engine.kick_follows.phase.get() == Phase::Up
        }
        Feed::Session => engine.kick_follows.session_phase.get() == Phase::Up,
        Feed::Streamlabs => alerts_ready(engine, FollowSource::Streamlabs),
        Feed::StreamElements => alerts_ready(engine, FollowSource::StreamElements),
    }
}

pub(super) fn pusher(engine: &Rc<Engine>, channel: &str, data: &Value) {
    if engine.config().kick.follow_source() != FollowSource::Auto
        || source(engine).active()
        || alerts_ready(engine, FollowSource::Streamlabs)
        || alerts_ready(engine, FollowSource::StreamElements)
        || data
            .get("followed")
            .is_some_and(|v| v != true && v != 1 && v != "true" && v != "1")
    {
        return;
    }
    let Some(name) = data["username"].as_str().filter(|name| !name.trim().is_empty()) else {
        return;
    };
    let id = data.get("user_id").or_else(|| data.get("id"));
    let mut args = Obj::new();
    kick_broadcaster(engine, &mut args, channel);
    kick_user(&mut args, &json!({"username":name,"id":id,"slug":data["slug"]}));
    args.insert("followersCount".into(), data["followersCount"].clone());
    kick(engine, T_KICK_FOLLOW, "KickFollow", "Follow", &args);
}

#[derive(Clone, Deserialize)]
pub(super) struct Follow {
    pub(super) id: String,
    pub(super) time: String,
    pub(super) broadcaster: u64,
    pub(super) user_id: u64,
    pub(super) username: String,
    pub(super) slug: Option<String>,
    #[serde(default)]
    pub(super) followers: Value,
}

/// What the follows connection is doing now, for the Kick page.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) enum Phase {
    #[default]
    Connecting,
    Up,
    Retrying,
    /// The relay said this account doesn't have Kick follows.
    NotEnabled,
    /// The relay said the channel isn't the Kick login's.
    NotYours,
    /// Custom VPS relay refused the shared secret (stop automatic retries).
    Refused,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Feed {
    Signed,
    Session,
    Streamlabs,
    StreamElements,
}

impl Feed {
    fn id(self) -> &'static str {
        match self {
            Self::Signed => "webhook",
            Self::Session => "session",
            Self::Streamlabs => "streamlabs",
            Self::StreamElements => "streamelements",
        }
    }
}

struct Delivery {
    broadcaster: u64,
    user: u64,
    username: String,
    time: i64,
    feed: Feed,
    id: String,
    /// The event it is, shared by every source that saw it.
    key: Rc<str>,
    /// A widget's test follow: never paired with a real one.
    test: bool,
    /// The sources that saw it, as bits of `Feed`; 0 on a delivery paired with an earlier one.
    sources: u8,
    /// A fallback's follow waiting for the main source: run when `FALLBACK_WAIT` ends unless the
    /// main source delivered it meanwhile.
    held: Option<(Follow, Feed)>,
}

#[derive(Default)]
pub(crate) struct Follows {
    key: tokio::sync::Mutex<Option<(Instant, Vec<u8>)>>,
    recent: RefCell<VecDeque<Delivery>>,
    pub(crate) phase: Cell<Phase>,
    pub(crate) session_phase: Cell<Phase>,
    /// Kick stopped giving the kick.com session a channel token (cleared by a new sign-in).
    pub(crate) session_ended: Cell<bool>,
    /// A sign-in window is open.
    pub(crate) signing_in: Cell<bool>,
    /// Last sanitized Custom VPS relay health check report (never holds secrets or raw bodies).
    pub(crate) last_relay_report: RefCell<Option<Value>>,
    /// Last verified Custom VPS delivery ULID per broadcaster for `?after=` resume.
    last_vps_id: RefCell<Option<(u64, String)>>,
    /// Keys of what was dispatched in the last minute (a replayed webhook, or a chat line the public
    /// feed and the relay both carried), newest last.
    seen: RefCell<VecDeque<(String, Instant)>>,
}

impl Follows {
    /// Whether `key` is new: it is remembered for a minute, and the table holds at most 256 keys.
    pub(crate) fn fresh(&self, key: &str) -> bool {
        let now = Instant::now();
        let mut seen = self.seen.borrow_mut();
        while seen
            .front()
            .is_some_and(|(_, at)| now.duration_since(*at) > Duration::from_secs(60))
        {
            seen.pop_front();
        }
        if seen.iter().any(|(k, _)| k == key) {
            return false;
        }
        if seen.len() >= 256 {
            seen.pop_front();
        }
        seen.push_back((key.to_owned(), now));
        true
    }
}

fn message_id(id: &str) -> bool {
    id.len() == 26 && id.bytes().all(|b| b.is_ascii_alphanumeric())
}

fn set_phase(engine: &Engine, phase: Phase) {
    if engine.kick_follows.phase.replace(phase) != phase {
        crate::host::changed();
    }
}

/// Runs Kick Follow for a follow, with its event key.
fn run(engine: &Rc<Engine>, item: Follow, feed: Feed, test: bool, key: &str) {
    let channel = engine.config().kick.channel.clone();
    let mut args = Obj::new();
    crate::platform_args::broadcaster(
        &mut args,
        "broadcastUsername",
        item.broadcaster.into(),
        channel.to_lowercase(),
        Some(&channel),
    );
    kick_user(
        &mut args,
        &json!({"id":item.user_id,"username":item.username,"slug":item.slug}),
    );
    args.insert("isTest".into(), test.into());
    args.insert("followSource".into(), feed.id().into());
    args.insert("eventKey".into(), key.into());
    args.insert("messageId".into(), item.id.into());
    args.insert("eventTimestamp".into(), item.time.into());
    args.insert("followersCount".into(), item.followers);
    kick(engine, T_KICK_FOLLOW, "KickFollow", "Follow", &args);
}

impl Follows {
    /// Runs Kick Follow once per delivery id. False when it isn't for the channel watched.
    pub(super) fn deliver(&self, engine: &Rc<Engine>, item: Follow) -> bool {
        self.ingest(engine, item, Feed::Signed, false)
    }

    /// The follows seen lately, newest first, for MCP and the log: each one's event key, who, when
    /// and every source that delivered it.
    pub(crate) fn recent_json(&self, limit: usize) -> Vec<Value> {
        let recent = self.recent.borrow();
        let mut out: Vec<Value> = Vec::new();
        for d in recent.iter().rev() {
            if let Some(seen) = out.iter_mut().find(|v| v["eventKey"] == *d.key) {
                if let Some(list) = seen["sources"].as_array_mut() {
                    list.insert(0, json!({"source": d.feed.id(), "deliveryId": d.id}));
                }
                continue;
            }
            if out.len() == limit {
                continue;
            }
            out.push(json!({
                "eventKey": &*d.key,
                "userId": d.user,
                "user": d.username,
                "time": crate::fmt::iso_utc(d.time),
                "isTest": d.test,
                "sources": [{"source": d.feed.id(), "deliveryId": d.id}],
            }));
        }
        out
    }

    pub(super) fn ingest(&self, engine: &Rc<Engine>, item: Follow, feed: Feed, test: bool) -> bool {
        let order = {
            let cfg = engine.config();
            let k = &cfg.kick;
            if k.channel_user_id != Some(item.broadcaster)
                || item.broadcaster == 0
                || item.user_id == 0
                || item.username.trim().is_empty()
                || item.id.is_empty()
                || item.id.len() > 64
            {
                return false;
            }
            order(k)
        };
        let rank = order.iter().position(|f| *f == feed).unwrap_or(order.len());
        // A source before this one is up: its copy of the follow is the one to run.
        let wait = !test && order[..rank].iter().any(|f| feed_up(engine, *f));
        let mut recent = self.recent.borrow_mut();
        if let Some(r) = recent
            .iter()
            .find(|r| r.broadcaster == item.broadcaster && r.feed == feed && r.test == test && r.id == item.id)
        {
            crate::debug(format!(
                "Kick follow: {} again from {} ({}), already {}",
                item.username,
                feed.id(),
                item.id,
                r.key
            ));
            return true;
        }
        // Providers use unrelated event ids. Pair each occurrence at most once per provider,
        // so a new follow with a different id on the same feed still counts.
        let time = crate::fmt::parse_iso(&item.time).unwrap_or_else(|| crate::fmt::now_secs() as i64);
        let bit = 1 << feed as u8;
        let mut run_now = None;
        let paired = if test {
            None
        } else {
            recent
                .iter_mut()
                .rev()
                .find(|r| {
                    r.broadcaster == item.broadcaster
                        && r.user == item.user_id
                        && !r.test
                        && r.sources != 0
                        && r.sources & bit == 0
                        && r.time.abs_diff(time) <= 120
                })
                .map(|r| {
                    r.sources |= bit;
                    // A fallback's copy waits: this one, from a source before it, takes its place.
                    let before = r
                        .held
                        .as_ref()
                        .is_some_and(|(_, held)| rank < order.iter().position(|f| f == held).unwrap_or(order.len()));
                    if before {
                        if wait {
                            r.held = Some((item.clone(), feed));
                        } else {
                            r.held = None;
                            run_now = Some(r.key.clone());
                        }
                    }
                    r.key.clone()
                })
        };
        let key: Rc<str> = paired.clone().unwrap_or_else(|| {
            let kind = if test { "kick-follow-test" } else { "kick-follow" };
            format!("{kind}-{}-{}-{time}", item.broadcaster, item.user_id).into()
        });
        if recent.len() >= 5000 {
            recent.pop_front();
        }
        let held = (paired.is_none() && wait).then(|| (item.clone(), feed));
        recent.push_back(Delivery {
            broadcaster: item.broadcaster,
            user: item.user_id,
            username: item.username.clone(),
            time,
            feed,
            id: item.id.clone(),
            key: key.clone(),
            test,
            sources: if paired.is_some() { 0 } else { bit },
            held,
        });
        drop(recent);
        if run_now.is_some() {
            crate::say(format!(
                "Kick follow: {} came from {} ({}) before the fallback's wait ended, event {key}",
                item.username,
                feed.id(),
                item.id
            ));
            run(engine, item, feed, test, &key);
            return true;
        }
        if paired.is_some() {
            crate::say(format!(
                "Kick follow: {} also came from {} ({}), the same event {key}, not run again",
                item.username,
                feed.id(),
                item.id
            ));
            return true;
        }
        if wait {
            crate::say(format!(
                "Kick follow: {} ({}) from the fallback {} ({}), event {key}, waiting for the main source",
                item.username,
                item.user_id,
                feed.id(),
                item.id
            ));
            let engine = engine.clone();
            tokio::task::spawn_local(async move {
                tokio::time::sleep(FALLBACK_WAIT).await;
                let held = engine
                    .kick_follows
                    .recent
                    .borrow_mut()
                    .iter_mut()
                    .find(|r| r.key == key && r.held.is_some())
                    .and_then(|r| r.held.take());
                if let Some((item, feed)) = held {
                    crate::say(format!(
                        "Kick follow: the main source didn't deliver {}, so {} runs it, event {key}",
                        item.username,
                        feed.id()
                    ));
                    run(&engine, item, feed, false, &key);
                }
            });
            return true;
        }
        crate::say(format!(
            "Kick follow: {} ({}) from {} ({}), event {key}",
            item.username,
            item.user_id,
            feed.id(),
            item.id
        ));
        run(engine, item, feed, test, &key);
        true
    }

    /// Whether Kick signed `id.time.body`: with its public key, fetched once an hour and again once
    /// when a signature fails. None when the key can't be had.
    async fn signed(&self, id: &str, time: &str, body: &[u8], sig: &[u8]) -> Option<bool> {
        let mut cache = self.key.lock().await;
        if cache.as_ref().is_none_or(|(at, _)| at.elapsed().as_secs() >= 3600) {
            *cache = Some((Instant::now(), public_key().await?));
        }
        let (at, key) = cache.as_ref()?;
        if verified(key, id, time, body, sig) {
            return Some(true);
        }
        // Kick may have changed its key: one more look, unless it was just fetched.
        if at.elapsed().as_secs() <= 60 {
            return Some(false);
        }
        let key = public_key().await?;
        let good = verified(&key, id, time, body, sig);
        *cache = Some((Instant::now(), key));
        Some(good)
    }

    /// POST /kick/follows belongs to the user's own app. The hosted route never
    /// needs access to this server. Verify the exact bytes before parsing the JSON.
    pub(crate) async fn receive(&self, engine: &Rc<Engine>, headers: &[(&str, &str)], body: &[u8]) -> u16 {
        let active = || engine.kick_connected() && matches!(source(engine), Source::Local(..));
        if !active() {
            return 404;
        }
        if body.len() > MAX_LOCAL_WEBHOOK_BYTES {
            return 413;
        }
        let h = |name: &str| {
            let mut found = headers.iter().filter(|(k, _)| k.trim().eq_ignore_ascii_case(name));
            let v = found.next()?.1.trim();
            found.next().is_none().then_some(v)
        };
        if h("Kick-Event-Type") != Some(EVENT) || h("Kick-Event-Version") != Some("1") {
            return 204;
        }
        let (Some(id), Some(time), Some(signature)) = (
            h("Kick-Event-Message-Id"),
            h("Kick-Event-Message-Timestamp"),
            h("Kick-Event-Signature"),
        ) else {
            return 403;
        };
        if !message_id(id)
            || !crate::fmt::parse_iso(time).is_some_and(|t| t.abs_diff(crate::fmt::now_secs() as i64) < 300)
        {
            return 403;
        }
        let Some(sig) = signature_bytes(signature) else {
            return 403;
        };
        match self.signed(id, time, body, &sig).await {
            None => return 503,
            Some(false) => return 403,
            Some(true) => {}
        }
        if !active() {
            return 404;
        }
        let Ok(payload) = serde_json::from_slice::<Value>(body) else {
            return 400;
        };
        match followed(id, time, &payload) {
            Some(Some(item)) => {
                self.deliver(engine, item);
                204
            }
            Some(None) => 204,
            None => 400,
        }
    }
}

fn signature_bytes(signature: &str) -> Option<Vec<u8>> {
    BASE64
        .decode(signature.trim())
        .ok()
        .filter(|sig| (256..=512).contains(&sig.len()))
}

/// The follower of Kick's `channel.followed` payload: None when it isn't one, Some(None) for an
/// anonymous follow (nothing to run).
fn followed(id: &str, time: &str, payload: &Value) -> Option<Option<Follow>> {
    let follower = &payload["follower"];
    if follower["is_anonymous"] == true {
        return Some(None);
    }
    serde_json::from_value(json!({
        "id":id,"time":time,"broadcaster":payload["broadcaster"]["user_id"],
        "user_id":follower["user_id"],"username":follower["username"],"slug":follower["channel_slug"]
    }))
    .ok()
    .map(Some)
}

fn verified(key: &[u8], id: &str, time: &str, body: &[u8], sig: &[u8]) -> bool {
    use ring::signature::{UnparsedPublicKey, RSA_PKCS1_2048_8192_SHA256};
    let mut signed = format!("{id}.{time}.").into_bytes();
    signed.extend_from_slice(body);
    UnparsedPublicKey::new(&RSA_PKCS1_2048_8192_SHA256, key)
        .verify(&signed, sig)
        .is_ok()
}

// Kick returns a PEM SubjectPublicKeyInfo. ring expects its inner PKCS#1 key.
fn rsa_key(pem: &str) -> Option<Vec<u8>> {
    let data = pem
        .trim()
        .strip_prefix("-----BEGIN PUBLIC KEY-----")?
        .strip_suffix("-----END PUBLIC KEY-----")?;
    let der = BASE64.decode(data.split_whitespace().collect::<String>()).ok()?;
    let [0x30, 0x82, a, b, 0x30, 0x0d, 0x06, 0x09, 0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x01, 0x05, 0x00, 0x03, 0x82, c, d, 0, key @ ..] =
        der.as_slice()
    else {
        return None;
    };
    (usize::from(u16::from_be_bytes([*a, *b])) + 4 == der.len()
        && usize::from(u16::from_be_bytes([*c, *d])) == key.len() + 1)
        .then(|| key.to_vec())
}

async fn public_key() -> Option<Vec<u8>> {
    let r = crate::http::request_once("GET", &format!("{KICK_API_BASE}/public-key"), &[], &[])
        .await
        .ok()?;
    if r.status != 200 {
        return None;
    }
    let v: Value = serde_json::from_slice(&r.body).ok()?;
    rsa_key(v["data"]["public_key"].as_str()?)
}

/// What follows come through now, or why none do (a locale key).
#[derive(Clone, Debug, PartialEq)]
enum Source {
    Local(u64, String, String),
    Hosted(u64),
    CustomVps {
        uid: u64,
        url: String,
        secret: String,
        events: Vec<String>,
    },
    Session {
        uid: u64,
        channel: u64,
        token: String,
    },
    Idle(&'static str),
}

impl Source {
    fn active(&self) -> bool {
        !matches!(self, Self::Idle(_))
    }
}

mod idle {
    pub const OFF: &str = "accounts.kick_follows.state_off";
    pub const UNUSED: &str = "accounts.kick_follows.state_unused";
    pub const NO_CHANNEL: &str = "accounts.kick_follows.state_no_channel";
    pub const NOTHING: &str = "accounts.kick_follows.state_nothing";
    pub const SESSION_MISSING: &str = "accounts.kick_follows.state_session_missing";
    pub const SESSION_ENDED: &str = "accounts.kick_follows.state_session_ended";
    pub const SIGNED_OUT: &str = "accounts.kick_follows.state_signed_out";
    pub const NOT_ENABLED: &str = "accounts.kick_follows.state_not_enabled";
    pub const KICK_LOGIN: &str = "accounts.kick_follows.state_kick_login";
    pub const MISSING_APP: &str = "accounts.kick_follows.state_missing_app";
    pub const MISSING_HTTP: &str = "accounts.kick_follows.state_missing_http";
    pub const VPS_MISSING_URL: &str = "accounts.kick_follows.state_vps_missing_url";
    pub const VPS_MISSING_SECRET: &str = "accounts.kick_follows.state_vps_missing_secret";
    pub const VPS_REFUSED: &str = "accounts.kick_follows.state_vps_refused";
}

/// Whether at least one enabled trigger uses any of the selected Custom VPS event groups.
fn custom_vps_has_demand(engine: &Engine, groups: &[String]) -> bool {
    groups.iter().any(|g| match g.as_str() {
        "follows" => engine.uses_trigger(T_KICK_FOLLOW),
        "live" => {
            engine.uses_trigger(T_KICK_STREAM_ONLINE)
                || engine.uses_trigger(T_KICK_STREAM_OFFLINE)
                || engine.uses_trigger(T_KICK_CHANNEL_UPDATE)
        }
        "subscriptions" => {
            engine.uses_trigger(T_KICK_SUBSCRIPTION)
                || engine.uses_trigger(T_KICK_RESUBSCRIPTION)
                || engine.uses_trigger(T_KICK_GIFT_SUBSCRIPTION)
                || engine.uses_trigger(T_KICK_MASS_GIFT_SUBSCRIPTION)
        }
        "moderation" => engine.uses_trigger(T_KICK_USER_BANNED) || engine.uses_trigger(T_KICK_USER_TIMED_OUT),
        "kicks" => engine.uses_trigger(T_KICK_KICKS_GIFTED),
        "chat" => engine.uses_trigger(T_KICK_CHAT_MESSAGE),
        _ => false,
    })
}

fn source(engine: &Engine) -> Source {
    let cfg = engine.config();
    let k = &cfg.kick;
    let choice = k.follow_source();
    if choice == FollowSource::Off {
        return Source::Idle(idle::OFF);
    }
    if k.channel.is_empty() {
        return Source::Idle(idle::NO_CHANNEL);
    }
    if choice == FollowSource::CustomVps {
        let groups = k.effective_relay_events();
        if !custom_vps_has_demand(engine, &groups) {
            return Source::Idle(idle::UNUSED);
        }
        let url = k.relay_url.trim();
        if url.is_empty() {
            return Source::Idle(idle::VPS_MISSING_URL);
        }
        let secret = k.relay_secret.trim();
        if secret.is_empty() {
            return Source::Idle(idle::VPS_MISSING_SECRET);
        }
        let Some(uid) = k.channel_user_id.filter(|id| *id > 0) else {
            return Source::Idle(idle::NO_CHANNEL);
        };
        return Source::CustomVps {
            uid,
            url: url.to_owned(),
            secret: secret.to_owned(),
            events: expand_relay_event_groups(&groups)
                .into_iter()
                .map(str::to_owned)
                .collect(),
        };
    }
    if !engine.uses_trigger(T_KICK_FOLLOW) {
        return Source::Idle(idle::UNUSED);
    }
    let signed_in = !k.session_token.is_empty();
    let ended = engine.kick_follows.session_ended.get();
    let uid = k.channel_user_id.filter(|id| *id > 0);
    let relay =
        engine.cloud.has_feature(RELAY_FEATURE) && k.broadcaster.as_ref().is_some_and(|b| Some(b.user_id) == uid);
    match way(choice, k.follow_fallback(), relay, signed_in) {
        Way::None if ended => Source::Idle(idle::SESSION_ENDED),
        Way::None => Source::Idle(idle::NOTHING),
        Way::CustomVps => Source::Idle(idle::VPS_MISSING_URL),
        Way::Session if !signed_in => Source::Idle(if ended {
            idle::SESSION_ENDED
        } else {
            idle::SESSION_MISSING
        }),
        Way::Session => match (uid, k.channel_id.filter(|id| *id > 0)) {
            (Some(uid), Some(channel)) => Source::Session {
                uid,
                channel,
                token: k.session_token.clone(),
            },
            _ => Source::Idle(idle::NO_CHANNEL),
        },
        Way::Relay => {
            let Some(uid) = uid else {
                return Source::Idle(idle::NO_CHANNEL);
            };
            match (k.client_id.trim(), k.client_secret.trim()) {
                ("", "") if !engine.cloud.has_session() => Source::Idle(idle::SIGNED_OUT),
                // The relay serves only the channel of the Kick login on this desktop.
                ("", "") if k.broadcaster.as_ref().is_none_or(|b| b.user_id != uid) => Source::Idle(idle::KICK_LOGIN),
                ("", "") if !engine.cloud.has_feature(RELAY_FEATURE) => Source::Idle(idle::NOT_ENABLED),
                ("", "") => Source::Hosted(uid),
                ("", _) | (_, "") => Source::Idle(idle::MISSING_APP),
                _ if !cfg.http.auto_start => Source::Idle(idle::MISSING_HTTP),
                (id, secret) => Source::Local(uid, id.into(), secret.into()),
            }
        }
    }
}

// Streamlabs and StreamElements identify the follower, but not the Kick channel linked there.
fn alerts_channel(engine: &Engine, service: FollowSource) -> Option<u64> {
    let cfg = engine.config();
    let k = &cfg.kick;
    let uid = k.channel_user_id.filter(|id| *id > 0)?;
    let choice = k.follow_source();
    let chosen = choice == service || k.follow_fallback() == Some(service);
    if !(chosen || choice == FollowSource::Auto)
        || k.channel.is_empty()
        // In Automatic, only for the Kick login's own channel.
        || k.broadcaster.as_ref().map_or(!chosen, |b| b.user_id != uid)
    {
        return None;
    }
    Some(uid)
}

/// Streamlabs or StreamElements is connected and its follows are taken for the watched channel.
fn alerts_ready(engine: &Engine, service: FollowSource) -> bool {
    let up = match service {
        FollowSource::Streamlabs => engine.donations.borrow().streamlabs.get(),
        FollowSource::StreamElements => engine.donations.borrow().streamelements.get(),
        _ => false,
    };
    up && engine.kick_connected() && alerts_channel(engine, service).is_some()
}

/// Only the authenticated Streamlabs Socket API enters here. Never accept follows over a donation URL.
pub(crate) fn streamlabs(engine: &Rc<Engine>, event: &Value) {
    if event["type"] != "follow"
        || event["for"] != "kick_account"
        || event["isPreview"] == true
        || !engine.kick_connected()
        || !engine.uses_trigger(T_KICK_FOLLOW)
    {
        return;
    }
    let Some(broadcaster) = alerts_channel(engine, FollowSource::Streamlabs) else {
        return;
    };
    for (index, m) in event["message"].as_array().into_iter().flatten().enumerate() {
        if m["isPreview"] == true {
            continue;
        }
        let Some(user_id) = m["id"].as_u64().or_else(|| m["id"].as_str()?.parse().ok()) else {
            continue;
        };
        let Some(name) = m["name"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty() && s.len() <= 100)
        else {
            continue;
        };
        let test = m["isTest"] == true || event["isTest"] == true;
        let at = m["created_at"].as_str().and_then(crate::fmt::parse_iso);
        let id = match event["event_id"].as_str().filter(|id| !id.is_empty()) {
            Some(id) => format!("{id}:{index}"),
            None => at
                .filter(|_| !test)
                .map_or_else(crate::engine::uuid, |at| format!("{user_id}:{at}")),
        };
        engine.kick_follows.ingest(
            engine,
            Follow {
                id,
                time: at
                    .map(crate::fmt::iso_utc)
                    .unwrap_or_else(crate::engine::globals::iso_now),
                broadcaster,
                user_id,
                username: name.into(),
                slug: None,
                followers: Value::Null,
            },
            Feed::Streamlabs,
            test,
        );
    }
}

/// A StreamElements activity: a `follower` from its `kick` provider, with the follower's Kick id as
/// `providerId`. `test` for the dashboard's Emulate button. Only the authenticated socket enters here.
pub(crate) fn streamelements(engine: &Rc<Engine>, activity: &Value, test: bool) {
    if activity["type"] == "follower" && !test && activity["provider"] != "kick" {
        crate::debug(format!(
            "StreamElements: a follower from {}, not Kick",
            activity["provider"].as_str().unwrap_or("an unknown platform")
        ));
    }
    if activity["type"] != "follower"
        || (!test && activity["provider"] != "kick")
        || !engine.kick_connected()
        || !engine.uses_trigger(T_KICK_FOLLOW)
    {
        return;
    }
    let Some(broadcaster) = alerts_channel(engine, FollowSource::StreamElements) else {
        return;
    };
    let d = &activity["data"];
    let user_id = d["providerId"]
        .as_u64()
        .or_else(|| d["providerId"].as_str()?.parse().ok())
        .or_else(|| test.then_some(0));
    let name = [&d["displayName"], &d["username"], &d["name"]]
        .into_iter()
        .find_map(|v| v.as_str().map(str::trim).filter(|s| !s.is_empty() && s.len() <= 100));
    let (Some(user_id), Some(name)) = (user_id, name) else {
        return;
    };
    // A test has no Kick id: a stand-in, so it reaches the action like Streamlabs' test.
    let user_id = if user_id == 0 { 1 } else { user_id };
    let at = activity["createdAt"].as_str().and_then(crate::fmt::parse_iso);
    let id = [&activity["_id"], &activity["activityId"]]
        .into_iter()
        .find_map(|v| v.as_str().filter(|s| !s.is_empty()).map(str::to_owned))
        .unwrap_or_else(crate::engine::uuid);
    engine.kick_follows.ingest(
        engine,
        Follow {
            id,
            time: at
                .map(crate::fmt::iso_utc)
                .unwrap_or_else(crate::engine::globals::iso_now),
            broadcaster,
            user_id,
            username: name.into(),
            slug: d["username"].as_str().map(str::to_lowercase),
            followers: Value::Null,
        },
        Feed::StreamElements,
        test,
    );
}

/// The Follows state for the Kick page and MCP: the way that runs ("session", "relay", "own" or
/// "none"), its health and what to say (a locale key).
pub(crate) fn status(engine: &Engine) -> (&'static str, &'static str, &'static str) {
    if engine.kick_follows.signing_in.get() {
        return ("session", "busy", "accounts.kick_follows.state_signing_in");
    }
    let current = source(engine);
    let choice = engine.config().kick.follow_source();
    for (service, way, up, missing) in [
        (
            FollowSource::Streamlabs,
            "streamlabs",
            "accounts.kick_follows.state_sl_up",
            "accounts.kick_follows.state_sl_missing",
        ),
        (
            FollowSource::StreamElements,
            "streamelements",
            "accounts.kick_follows.state_se_up",
            "accounts.kick_follows.state_se_missing",
        ),
    ] {
        if !engine.uses_trigger(T_KICK_FOLLOW)
            || !(choice == service
                || (choice == FollowSource::Auto && !current.active() && alerts_ready(engine, service)))
        {
            continue;
        }
        if !engine.kick_connected() {
            return (way, "off", "accounts.kick_follows.state_waiting_kick");
        }
        if alerts_channel(engine, service).is_none() {
            return (way, "attention", idle::KICK_LOGIN);
        }
        return if alerts_ready(engine, service) {
            (way, "up", up)
        } else {
            (way, "unset", missing)
        };
    }
    let way = match &current {
        Source::Local(..) => "own",
        Source::Hosted(_) => "relay",
        Source::CustomVps { .. } => "custom_vps",
        Source::Session { .. } => "session",
        Source::Idle(key) => {
            let health = match *key {
                idle::OFF | idle::UNUSED => "off",
                idle::NOTHING
                | idle::SESSION_MISSING
                | idle::NO_CHANNEL
                | idle::VPS_MISSING_URL
                | idle::VPS_MISSING_SECRET => "unset",
                _ => "attention",
            };
            return ("none", health, key);
        }
    };
    if !engine.kick_connected() {
        return (way, "off", "accounts.kick_follows.state_waiting_kick");
    }
    let session_phase = engine.kick_follows.session_phase.get();
    let phase = if way == "session" {
        session_phase
    } else {
        engine.kick_follows.phase.get()
    };
    if choice == FollowSource::Auto && phase != Phase::Up {
        if session_phase == Phase::Up && secondary_session(engine, &current).is_some() {
            return ("session", "up", "accounts.kick_follows.state_session_up");
        }
        if alerts_ready(engine, FollowSource::Streamlabs) {
            return ("streamlabs", "up", "accounts.kick_follows.state_sl_up");
        }
        if alerts_ready(engine, FollowSource::StreamElements) {
            return ("streamelements", "up", "accounts.kick_follows.state_se_up");
        }
    }
    let (health, key) = match phase {
        Phase::Connecting => ("busy", "accounts.kick_follows.state_connecting"),
        Phase::Retrying => ("attention", "accounts.kick_follows.state_retrying"),
        Phase::NotEnabled => ("attention", idle::NOT_ENABLED),
        Phase::NotYours => ("attention", "accounts.kick_follows.state_not_yours"),
        Phase::Refused => ("attention", idle::VPS_REFUSED),
        Phase::Up => match way {
            "session" => ("up", "accounts.kick_follows.state_session_up"),
            "relay" => ("up", "accounts.kick_follows.state_relay_up"),
            "custom_vps" => ("up", "accounts.kick_follows.state_vps_up"),
            _ => ("up", "accounts.kick_follows.state_own_up"),
        },
    };
    (way, health, key)
}

/// The `StreamerzKickFollows` request (MCP's kick_follows): op status, set (with `source`),
/// set_fallback, sign_in, sign_out, forget_relay_secret. (`test_relay` runs asynchronously in
/// `servers.rs` via [`test_relay`].) Gives the state after it.
pub(crate) fn request(engine: &Rc<Engine>, op: &str, source: &str) -> Result<Value, String> {
    match op {
        "" | "status" => {}
        "set" => {
            let chosen = FollowSource::from_id(source).ok_or_else(|| format!("unknown source {source:?}"))?;
            engine.change(|c| {
                c.kick.follows = chosen;
                c.kick.legacy_follow_webhook = false;
            });
            crate::host::changed();
        }
        "set_fallback" => {
            let chosen = match source {
                "" | "none" => None,
                id => Some(
                    FollowSource::from_id(id)
                        .filter(|f| *f != FollowSource::CustomVps && f.feed().is_some())
                        .ok_or_else(|| format!("unknown fallback {id:?}"))?,
                ),
            };
            engine.change(|c| c.kick.follows_fallback = chosen);
            crate::host::changed();
        }
        "sign_in" => super::session::start_sign_in(engine),
        "sign_out" => super::session::sign_out(engine),
        "forget_relay_secret" => {
            let engine_ref = engine.clone();
            let question = crate::core::prompts::confirm(
                crate::i18n::tr("accounts.kick_follows.forget_secret_confirm").into(),
                crate::i18n::tr("dialogs.cancel"),
                crate::i18n::tr("accounts.kick_follows.forget_secret"),
            );
            crate::host::prompts_changed();
            tokio::task::spawn_local(async move {
                if question.await.unwrap_or(false) {
                    engine_ref.change(|c| c.kick.relay_secret.clear());
                    engine_ref.kick_follows.last_relay_report.borrow_mut().take();
                    crate::host::changed();
                }
            });
        }
        other => return Err(format!("unknown op {other}")),
    }
    Ok(status_snapshot(engine))
}

/// Sanitized status snapshot returned by `StreamerzKickFollows` / MCP `kick_follows`.
/// Never exposes `relay_secret`, raw relay bodies, or private tickets.
pub(crate) fn status_snapshot(engine: &Engine) -> Value {
    let (way, health, text) = status(engine);
    let cfg = engine.config();
    let k = &cfg.kick;
    let events = k.effective_relay_events();
    let follows_enabled = k.relay_wants_follows();
    let secret_set = !k.relay_secret.trim().is_empty();
    let host = (!k.relay_url.trim().is_empty()).then(|| relay_host(&k.relay_url).to_owned());
    let last_report = engine.kick_follows.last_relay_report.borrow().clone();
    json!({
        "source": k.follow_source().id(),
        "fallback": k.follow_fallback().map(FollowSource::id),
        "active": way,
        "health": health,
        "state": crate::i18n::tr(text),
        "sessionSignedIn": !k.session_token.is_empty(),
        "sessionEnded": engine.kick_follows.session_ended.get(),
        "signingIn": engine.kick_follows.signing_in.get(),
        "relayAvailable": engine.cloud.has_feature(RELAY_FEATURE),
        "kickConnected": engine.kick_connected(),
        "streamlabsReady": alerts_ready(engine, FollowSource::Streamlabs),
        "streamelementsReady": alerts_ready(engine, FollowSource::StreamElements),
        "customVps": {
            "configured": !k.relay_url.trim().is_empty() && secret_set,
            "url": k.relay_url,
            "host": host,
            "secretSet": secret_set,
            "events": events,
            "kickEvents": expand_relay_event_groups(&k.effective_relay_events()),
            "followsEnabled": follows_enabled,
            "note": (!follows_enabled && k.follow_source() == FollowSource::CustomVps)
                .then(|| crate::i18n::tr("accounts.kick_follows.state_vps_follows_off")),
            "lastReport": last_report,
        },
        "recent": engine.kick_follows.recent_json(20),
    })
}

fn secondary_session(engine: &Engine, primary: &Source) -> Option<Source> {
    let cfg = engine.config();
    let k = &cfg.kick;
    let wanted = matches!(k.follow_source(), FollowSource::Auto | FollowSource::Session)
        || k.follow_fallback() == Some(FollowSource::Session);
    if !matches!(
        primary,
        Source::Hosted(_) | Source::Local(..) | Source::CustomVps { .. }
    ) || !wanted
        || k.session_token.is_empty()
    {
        return None;
    }
    Some(Source::Session {
        uid: k.channel_user_id?,
        channel: k.channel_id?,
        token: k.session_token.clone(),
    })
}

// Runs inside the connection future. Changes to the watched channel, trigger or
// account immediately drop the old stream. No requests or timers while disabled.
pub(super) async fn watch_channel(engine: &Rc<Engine>) {
    let mut cfg = engine.cfg_tx().subscribe();
    loop {
        let current = source(engine);
        let secondary = secondary_session(engine, &current);
        let changed = async {
            loop {
                tokio::select! {
                    _=engine.cloud.session_changed.notified()=>{},
                    _=cfg.changed()=>{},
                }
                if current != source(engine) || secondary != secondary_session(engine, &current) {
                    break;
                }
            }
        };
        let listen = async {
            if current.active() {
                engine.kick_follows.session_phase.set(Phase::Connecting);
                set_phase(engine, Phase::Connecting);
                if let Some(session) = &secondary {
                    tokio::join!(listen(engine, &current), listen(engine, session));
                } else {
                    listen(engine, &current).await;
                }
            }
            std::future::pending::<()>().await
        };
        tokio::select! {biased; _=changed=>{}, _=listen=>{} }
    }
}

async fn listen(engine: &Rc<Engine>, current: &Source) {
    let mut failures = 0;
    loop {
        let result = match current {
            Source::Local(uid, id, secret) => match subscribe(*uid, id, secret).await {
                Ok(()) => {
                    set_phase(engine, Phase::Up);
                    crate::say("Kick: subscribed to individual follows. Waiting for signed deliveries.".into());
                    return;
                }
                Err(()) => Stop::Retry,
            },
            Source::Hosted(uid) => hosted(engine, *uid, &mut failures).await,
            Source::CustomVps {
                uid,
                url,
                secret,
                events,
            } => custom_vps_connect_at(engine, url, *uid, secret, events, &mut failures).await,
            Source::Session { uid, channel, token } => {
                super::session::run(
                    engine,
                    &super::session::Endpoints::KICK,
                    *uid,
                    *channel,
                    token,
                    &mut failures,
                )
                .await
            }
            Source::Idle(_) => return,
        };
        match result {
            // The relay requested a fresh session. Resume from the last delivery.
            Stop::Renew => continue,
            Stop::Retry => {}
            Stop::NotEnabled => {
                set_phase(engine, Phase::NotEnabled);
                crate::warn(
                    "Kick follows: the relay is for supporters, turned on by the Streamerz team. Not retrying.".into(),
                );
                return;
            }
            Stop::NotYours => {
                set_phase(engine, Phase::NotYours);
                crate::warn("Kick follows: the relay only serves the channel of the Kick login here.".into());
                return;
            }
            Stop::Refused => {
                set_phase(engine, Phase::Refused);
                crate::warn(
                    "Kick custom VPS relay: the relay refused the shared secret. Edit the secret in Accounts > Kick."
                        .into(),
                );
                return;
            }
            Stop::SessionEnded => {
                crate::warn("Kick follows: the kick.com session ended. Sign in to kick.com again.".into());
                engine.kick_follows.session_ended.set(true);
                // The session is dead: forget it. The change stops this listener.
                engine.change(|c| c.kick.session_token.clear());
                crate::host::changed();
                return;
            }
        }
        if failures == 0 {
            crate::warn("Kick follows: the event service is unavailable or refused the connection. Retrying.".into())
        }
        if matches!(current, Source::Session { .. }) {
            engine.kick_follows.session_phase.set(Phase::Retrying);
            crate::host::changed();
        } else {
            set_phase(engine, Phase::Retrying);
        }
        tokio::time::sleep(crate::http::reconnect_delay(&mut failures, 300)).await;
    }
}

/// Why a follows connection stopped.
#[derive(Debug, PartialEq)]
pub(super) enum Stop {
    Retry,
    Renew,
    NotEnabled,
    NotYours,
    Refused,
    SessionEnded,
}

async fn subscribe(uid: u64, id: &str, secret: &str) -> Result<(), ()> {
    // A user token always targets the signed-in channel. An app token can
    // subscribe to the channel being watched, even when they differ.
    let token = crate::oauth::token(
        KICK_TOKEN_URL,
        &[
            ("grant_type", "client_credentials"),
            ("client_id", id),
            ("client_secret", secret),
        ],
    )
    .await
    .map_err(|_| ())?;
    let list = api(
        &token.access,
        "GET",
        &format!("/events/subscriptions?broadcaster_user_id={uid}"),
        None,
    )
    .await
    .map_err(|_| ())?;
    if list["data"].as_array().ok_or(())?.iter().any(|s| {
        s["event"] == EVENT && s["version"] == 1 && s["method"] == "webhook" && s["broadcaster_user_id"] == uid
    }) {
        return Ok(());
    }
    let body = json!({"method":"webhook","broadcaster_user_id":uid,"events":[{"name":EVENT,"version":1}]});
    let response = api(&token.access, "POST", "/events/subscriptions", Some(body))
        .await
        .map_err(|_| ())?;
    response["data"]
        .as_array()
        .ok_or(())?
        .iter()
        .any(|s| {
            s["name"] == EVENT
                && s["version"] == 1
                && s["subscription_id"].as_str().is_some_and(|v| !v.is_empty())
                && s["error"].as_str().is_none_or(str::is_empty)
        })
        .then_some(())
        .ok_or(())
}

/// What a refused relay handshake means.
fn refused(status: u16, body: Option<&[u8]>) -> Stop {
    let error = body
        .and_then(|b| serde_json::from_slice::<Value>(b).ok())
        .and_then(|v| v["error"].as_str().map(str::to_owned))
        .unwrap_or_default();
    match (status, error.as_str()) {
        (403, "kick_follows_not_enabled") => Stop::NotEnabled,
        (403, "kick_channel_not_yours") => Stop::NotYours,
        _ => Stop::Retry,
    }
}

async fn hosted(engine: &Rc<Engine>, uid: u64, failures: &mut u32) -> Stop {
    let cloud = &engine.cloud;
    let Some(origin) = crate::cloud::origin().map(|o| o.replacen("http", "ws", 1)) else {
        return Stop::Retry;
    };
    let mut url = format!("{origin}/api/v1/desktop/kick/follows/{uid}");
    if let Some(delivery) = engine
        .kick_follows
        .recent
        .borrow()
        .iter()
        .rev()
        .find(|d| d.broadcaster == uid && d.feed == Feed::Signed)
    {
        url.push_str("?after=");
        url.push_str(&delivery.id);
    }
    let Ok(mut request) = url.into_client_request() else {
        return Stop::Retry;
    };
    // The relay checks that the Kick login owns the channel.
    let Ok(kick_token) = super::token(engine, engine.cfg_tx(), false, false).await else {
        return Stop::Retry;
    };
    {
        let _operation = cloud.operation.lock().await;
        let Ok(access) = cloud.access_with(false).await else {
            return Stop::Retry;
        };
        let headers = request.headers_mut();
        for (name, value) in [("Authorization", access), ("Kick-Authorization", kick_token)] {
            let Ok(value) = format!("Bearer {value}").parse() else {
                return Stop::Retry;
            };
            headers.insert(name, value);
        }
    }
    let mut ws = match tokio::time::timeout(Duration::from_secs(30), crate::http::ws_connect(request)).await {
        Ok(Ok((ws, _))) => ws,
        Ok(Err(tokio_tungstenite::tungstenite::Error::Http(response))) => {
            return refused(response.status().as_u16(), response.body().as_deref())
        }
        _ => return Stop::Retry,
    };
    *failures = 0;
    set_phase(engine, Phase::Up);
    crate::say("Kick: connected to individual follows.".into());
    #[cfg(test)]
    println!("listening for follows");
    match read_hosted(engine, uid, &mut ws).await {
        Ok(()) => Stop::Renew,
        Err(()) => Stop::Retry,
    }
}

/// Build the Custom VPS WebSocket feed URL: `/api/v1/desktop/kick/events/{uid}?events=...`
/// (or `/api/v1/desktop/kick/follows/{uid}` when falling back to an older follows-only server).
pub(crate) fn custom_vps_ws_url(
    origin: &str,
    uid: u64,
    events: &[String],
    after: Option<&str>,
    legacy_follows: bool,
) -> String {
    let ws_origin = if let Some(rest) = origin.strip_prefix("https://") {
        format!("wss://{}", rest.trim_end_matches('/'))
    } else if let Some(rest) = origin.strip_prefix("http://") {
        format!("ws://{}", rest.trim_end_matches('/'))
    } else {
        origin.trim_end_matches('/').to_owned()
    };
    let mut url = if legacy_follows {
        format!("{ws_origin}/api/v1/desktop/kick/follows/{uid}")
    } else {
        let mut u = format!("{ws_origin}/api/v1/desktop/kick/events/{uid}");
        if !events.is_empty() {
            u.push_str("?events=");
            u.push_str(&events.join(","));
        }
        u
    };
    if let Some(id) = after.filter(|id| message_id(id)) {
        url.push(if url.contains('?') { '&' } else { '?' });
        url.push_str("after=");
        url.push_str(id);
    }
    url
}

async fn custom_vps_connect_at(
    engine: &Rc<Engine>,
    origin: &str,
    uid: u64,
    secret: &str,
    events: &[String],
    failures: &mut u32,
) -> Stop {
    let after = engine
        .kick_follows
        .last_vps_id
        .borrow()
        .as_ref()
        .filter(|(b, _)| *b == uid)
        .map(|(_, id)| id.clone())
        .or_else(|| {
            engine
                .kick_follows
                .recent
                .borrow()
                .iter()
                .rev()
                .find(|d| d.broadcaster == uid && d.feed == Feed::Signed && message_id(&d.id))
                .map(|d| d.id.clone())
        });
    let follows_only = events.len() == 1 && events[0] == EVENT;
    let mut tried_legacy = false;
    let mut ws = loop {
        let url = custom_vps_ws_url(origin, uid, events, after.as_deref(), tried_legacy);
        let Ok(mut request) = url.into_client_request() else {
            return Stop::Retry;
        };
        let Ok(auth_val) = format!("Bearer {secret}").parse() else {
            return Stop::Refused;
        };
        request.headers_mut().insert("Authorization", auth_val);
        match tokio::time::timeout(Duration::from_secs(30), crate::http::ws_connect(request)).await {
            Ok(Ok((ws, _))) => break ws,
            Ok(Err(tokio_tungstenite::tungstenite::Error::Http(response))) => {
                let status = response.status().as_u16();
                if status == 404 && follows_only && !tried_legacy {
                    tried_legacy = true;
                    continue;
                }
                if matches!(status, 401 | 403) {
                    return Stop::Refused;
                }
                return Stop::Retry;
            }
            _ => return Stop::Retry,
        }
    };
    *failures = 0;
    set_phase(engine, Phase::Up);
    crate::say(format!(
        "Kick: connected to custom VPS relay at {}.",
        relay_host(origin)
    ));
    match read_custom_vps(engine, uid, events, &mut ws).await {
        Ok(()) => Stop::Renew,
        Err(()) => Stop::Retry,
    }
}

/// One relay message: Kick's own delivery (`body` is its exact JSON), checked against Kick's
/// signature here, so the relay can't invent or change an event.
#[derive(Deserialize)]
struct Signed {
    id: String,
    time: String,
    signature: String,
    #[serde(rename = "eventType", default)]
    event_type: Option<String>,
    #[serde(rename = "eventVersion", default)]
    event_version: Option<String>,
    body: String,
}

/// The relay keeps missed events for 24 hours.
const RELAY_KEEPS: u64 = 25 * 3600;

/// Extract broadcaster user ID from a signed Kick webhook payload.
fn payload_broadcaster(payload: &Value) -> Option<u64> {
    let a = payload["broadcaster"]["user_id"].as_u64();
    let b = payload["broadcaster_user_id"].as_u64();
    match (a, b) {
        (Some(x), Some(y)) if x == y && x > 0 => Some(x),
        (Some(x), None) if x > 0 => Some(x),
        (None, Some(y)) if y > 0 => Some(y),
        _ => None,
    }
}

/// Infer the Kick v1 event type directly from the signed JSON payload.
/// Never trust an unsigned envelope `eventType` header on its own; if supplied, it must agree
/// with what the signed payload actually contains.
pub(crate) fn infer_signed_event_type(payload: &Value, envelope_type: Option<&str>) -> Option<&'static str> {
    let inferred = if payload["follower"].is_object()
        && (payload["follower"]["user_id"].as_u64().is_some() || payload["follower"]["is_anonymous"] == true)
    {
        "channel.followed"
    } else if payload["is_live"].is_boolean() {
        "livestream.status.updated"
    } else if payload["banned_user"].is_object() && payload["moderator"].is_object() {
        "moderation.banned"
    } else if payload["metadata"].is_object() {
        "livestream.metadata.updated"
    } else if payload["giftees"].is_array() && payload["gifter"].is_object() {
        "channel.subscription.gifts"
    } else if payload["subscriber"].is_object() {
        let duration = payload["duration"].as_u64().unwrap_or(1);
        if duration > 1 {
            "channel.subscription.renewal"
        } else {
            "channel.subscription.new"
        }
    } else if payload["gift"].is_object() && payload["sender"].is_object() {
        "kicks.gifted"
    } else if payload["message_id"].is_string() && payload["content"].is_string() && payload["sender"].is_object() {
        "chat.message.sent"
    } else {
        return None;
    };
    if let Some(claimed) = envelope_type.filter(|s| !s.is_empty()) {
        if claimed != inferred {
            return None;
        }
    }
    Some(inferred)
}

/// Dispatch a verified, signed Kick v1 webhook event for `uid` into the normal Kick triggers with
/// cross-source deduplication.
fn dispatch_signed_event(engine: &Rc<Engine>, uid: u64, event_type: &str, id: &str, time: &str, payload: &Value) {
    let channel = engine.config().kick.channel.clone();
    match event_type {
        "channel.followed" => {
            if let Some(Some(follow)) = followed(id, time, payload) {
                if follow.broadcaster == uid {
                    engine.kick_follows.deliver(engine, follow);
                }
            }
        }
        "livestream.status.updated" => {
            if !engine.kick_follows.fresh(&format!("webhook:live:{uid}:{id}")) {
                return;
            }
            let is_live = payload["is_live"].as_bool().unwrap_or(false);
            let mut args = Obj::new();
            kick_broadcaster(engine, &mut args, &channel);
            args.insert("isLive".into(), is_live.into());
            args.insert("title".into(), payload["title"].clone());
            args.insert("startedAt".into(), payload["started_at"].clone());
            args.insert("endedAt".into(), payload["ended_at"].clone());
            args.insert("messageId".into(), id.into());
            args.insert("eventSource".into(), "webhook".into());
            if is_live {
                kick(engine, T_KICK_STREAM_ONLINE, "KickStreamOnline", "StreamOnline", &args);
            } else {
                kick(
                    engine,
                    T_KICK_STREAM_OFFLINE,
                    "KickStreamOffline",
                    "StreamOffline",
                    &args,
                );
            }
        }
        "livestream.metadata.updated" => {
            if !engine.kick_follows.fresh(&format!("webhook:meta:{uid}:{id}")) {
                return;
            }
            let meta = &payload["metadata"];
            let mut args = Obj::new();
            kick_broadcaster(engine, &mut args, &channel);
            args.insert("title".into(), meta["title"].clone());
            args.insert("category".into(), meta["category"]["name"].clone());
            args.insert("categoryId".into(), meta["category"]["id"].clone());
            args.insert("language".into(), meta["language"].clone());
            args.insert("messageId".into(), id.into());
            args.insert("eventSource".into(), "webhook".into());
            kick(
                engine,
                T_KICK_CHANNEL_UPDATE,
                "KickChannelUpdate",
                "ChannelUpdate",
                &args,
            );
        }
        "channel.subscription.new" | "channel.subscription.renewal" => {
            if !engine.kick_follows.fresh(&format!("webhook:sub:{uid}:{id}")) {
                return;
            }
            let sub = &payload["subscriber"];
            let months = payload["duration"].as_u64().unwrap_or(1);
            let mut args = Obj::new();
            kick_broadcaster(engine, &mut args, &channel);
            kick_user(
                &mut args,
                &json!({"id": sub["user_id"], "username": sub["username"], "slug": sub["channel_slug"]}),
            );
            args.insert("months".into(), months.into());
            args.insert("messageId".into(), id.into());
            args.insert("eventSource".into(), "webhook".into());
            if event_type == "channel.subscription.renewal" || months > 1 {
                kick(
                    engine,
                    T_KICK_RESUBSCRIPTION,
                    "KickResubscription",
                    "Resubscription",
                    &args,
                );
            } else {
                kick(engine, T_KICK_SUBSCRIPTION, "KickSubscription", "Subscription", &args);
            }
        }
        "channel.subscription.gifts" => {
            if !engine.kick_follows.fresh(&format!("webhook:gifts:{uid}:{id}")) {
                return;
            }
            let gifter = &payload["gifter"];
            let giftees: Vec<&str> = payload["giftees"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|g| g["username"].as_str())
                .collect();
            let count = giftees.len().max(1);
            let mut args = Obj::new();
            kick_broadcaster(engine, &mut args, &channel);
            kick_user(
                &mut args,
                &json!({"id": gifter["user_id"], "username": gifter["username"], "slug": gifter["channel_slug"]}),
            );
            args.insert("gifts".into(), count.into());
            args.insert("count".into(), count.into());
            args.insert("recipients".into(), json!(giftees));
            kick_recipients(&mut args, &giftees);
            args.insert("messageId".into(), id.into());
            args.insert("eventSource".into(), "webhook".into());
            if count > 1 {
                kick(
                    engine,
                    T_KICK_MASS_GIFT_SUBSCRIPTION,
                    "KickMassGiftSubscription",
                    "MassGiftSubscription",
                    &args,
                );
            } else {
                if let Some(first) = giftees.first() {
                    args.insert("recipientUser".into(), (*first).into());
                }
                kick(
                    engine,
                    T_KICK_GIFT_SUBSCRIPTION,
                    "KickGiftSubscription",
                    "GiftSubscription",
                    &args,
                );
            }
        }
        "moderation.banned" => {
            if !engine.kick_follows.fresh(&format!("webhook:ban:{uid}:{id}")) {
                return;
            }
            let banned = &payload["banned_user"];
            let moderator = &payload["moderator"];
            let meta = &payload["metadata"];
            let expires_at = meta["expires_at"].as_str().filter(|s| !s.is_empty());
            let permanent = expires_at.is_none();
            let mut args = Obj::new();
            kick_broadcaster(engine, &mut args, &channel);
            kick_user(
                &mut args,
                &json!({"id": banned["user_id"], "username": banned["username"], "slug": banned["channel_slug"]}),
            );
            let mod_name = moderator["username"].as_str().unwrap_or_default();
            args.insert("bannedBy".into(), mod_name.into());
            args.insert("createdByDisplayName".into(), mod_name.into());
            args.insert("createdById".into(), moderator["user_id"].clone());
            args.insert("reason".into(), meta["reason"].clone());
            args.insert("permanent".into(), permanent.into());
            args.insert("messageId".into(), id.into());
            args.insert("eventSource".into(), "webhook".into());
            if permanent {
                kick(engine, T_KICK_USER_BANNED, "KickUserBanned", "UserBanned", &args);
            } else {
                kick(engine, T_KICK_USER_TIMED_OUT, "KickUserTimedOut", "UserTimedOut", &args);
            }
        }
        "kicks.gifted" => {
            if !engine.kick_follows.fresh(&format!("webhook:kicks:{uid}:{id}")) {
                return;
            }
            let sender = &payload["sender"];
            let gift = &payload["gift"];
            let mut args = Obj::new();
            kick_broadcaster(engine, &mut args, &channel);
            kick_user(
                &mut args,
                &json!({"id": sender["user_id"], "username": sender["username"], "slug": sender["channel_slug"]}),
            );
            let text = payload["message"]
                .as_str()
                .or_else(|| gift["message"].as_str())
                .unwrap_or("");
            crate::commands::input_args(text, text, &mut args);
            for (key, value) in [
                ("kicks.amount", &gift["amount"]),
                ("kicks.name", &gift["name"]),
                ("kicks.type", &gift["type"]),
                ("kicks.tier", &gift["tier"]),
                ("kicks.createdAt", &payload["created_at"]),
                ("giftName", &gift["name"]),
                ("giftId", &gift["gift_id"]),
                ("amount", &gift["amount"]),
            ] {
                args.insert(key.into(), value.clone());
            }
            args.insert("message".into(), text.into());
            args.insert("messageId".into(), id.into());
            args.insert("eventSource".into(), "webhook".into());
            kick(engine, T_KICK_KICKS_GIFTED, "KickKicksGifted", "KicksGifted", &args);
        }
        "chat.message.sent" => {
            let sender = &payload["sender"];
            let normalized = json!({
                "id": payload["message_id"],
                "content": payload["content"],
                "created_at": payload["created_at"],
                "sender": {
                    "id": sender["user_id"],
                    "username": sender["username"],
                    "slug": sender["channel_slug"],
                    "identity": sender["identity"],
                },
            });
            super::handle_kick_event(engine, &channel, "ChatMessageEvent", &normalized);
        }
        _ => {}
    }
}

async fn relayed(engine: &Rc<Engine>, uid: u64, text: &str) -> Result<(), ()> {
    let allowed = [EVENT.to_owned()];
    relayed_signed(engine, uid, text, &allowed, true).await
}

/// Verify and dispatch one signed Kick webhook message from either the hosted relay
/// (`require_cloud_session = true`) or a Custom VPS relay (`require_cloud_session = false`).
pub(crate) async fn relayed_signed(
    engine: &Rc<Engine>,
    uid: u64,
    text: &str,
    allowed_events: &[String],
    require_cloud_session: bool,
) -> Result<(), ()> {
    let Ok(item) = serde_json::from_str::<Signed>(text) else {
        return Ok(());
    };
    if item.event_version.as_deref().is_some_and(|v| v != "1") {
        return Ok(());
    }
    let Some(sig) = signature_bytes(&item.signature) else {
        return Ok(());
    };
    if !message_id(&item.id)
        || !crate::fmt::parse_iso(&item.time).is_some_and(|t| t.abs_diff(crate::fmt::now_secs() as i64) < RELAY_KEEPS)
    {
        return Ok(());
    }
    let follows = &engine.kick_follows;
    // Without Kick's key nothing can be checked: reconnect and get it again from the last delivery.
    if !follows
        .signed(&item.id, &item.time, item.body.as_bytes(), &sig)
        .await
        .ok_or(())?
    {
        return Ok(());
    }
    let Ok(payload) = serde_json::from_str::<Value>(&item.body) else {
        return Ok(());
    };
    if payload_broadcaster(&payload) != Some(uid) {
        return Ok(());
    }
    if require_cloud_session && !engine.cloud.has_session() {
        return Ok(());
    }
    let Some(event_type) = infer_signed_event_type(&payload, item.event_type.as_deref()) else {
        return Ok(());
    };
    if !allowed_events.iter().any(|ev| ev == event_type) {
        return Ok(());
    }
    if !require_cloud_session {
        *follows.last_vps_id.borrow_mut() = Some((uid, item.id.clone()));
    }
    dispatch_signed_event(engine, uid, event_type, &item.id, &item.time, &payload);
    Ok(())
}

async fn read_hosted(engine: &Rc<Engine>, uid: u64, ws: &mut crate::http::Ws) -> Result<(), ()> {
    while let Some(Ok(frame)) = ws.next().await {
        match frame {
            Message::Text(text) if text.len() <= MAX_RELAY_FRAME_BYTES => relayed(engine, uid, &text).await?,
            Message::Ping(_) => ws.flush().await.map_err(|_| ())?,
            Message::Close(Some(frame)) if frame.reason == "Renew" => return Ok(()),
            Message::Close(_) => break,
            _ => {}
        }
    }
    Err(())
}

async fn read_custom_vps(engine: &Rc<Engine>, uid: u64, events: &[String], ws: &mut crate::http::Ws) -> Result<(), ()> {
    while let Some(Ok(frame)) = ws.next().await {
        match frame {
            Message::Text(text) if text.len() <= MAX_RELAY_FRAME_BYTES => {
                relayed_signed(engine, uid, &text, events, false).await?;
            }
            Message::Ping(_) => ws.flush().await.map_err(|_| ())?,
            Message::Close(Some(frame)) if frame.reason == "Renew" => return Ok(()),
            Message::Close(_) => break,
            _ => {}
        }
    }
    Err(())
}

/// Run an explicit, bounded health check against the saved Custom VPS relay.
/// Uses only the relay's shared secret, rejects redirects, enforces a 10-second deadline,
/// never mutates remote subscriptions, and never dispatches any event.
pub(crate) async fn test_relay(engine: &Rc<Engine>) -> Result<Value, String> {
    if crate::secrets::is_locked() {
        return Err(crate::i18n::tr("preflight.issue.keyring_locked").into());
    }
    let (url, secret, uid, groups) = {
        let cfg = engine.config();
        let k = &cfg.kick;
        (
            k.relay_url.trim().to_owned(),
            k.relay_secret.trim().to_owned(),
            k.channel_user_id.filter(|id| *id > 0),
            k.effective_relay_events(),
        )
    };
    let origin = normalize_relay_url(&url)?;
    if secret.is_empty() {
        return Err(crate::i18n::tr("accounts.kick_follows.relay_secret_required").into());
    }
    test_relay_at(engine, &origin, &secret, uid, &groups).await
}

/// Internal health check runner accepting an explicit `origin` (so tests can exercise a local HTTP server).
pub(crate) async fn test_relay_at(
    engine: &Rc<Engine>,
    origin: &str,
    secret: &str,
    uid: Option<u64>,
    groups: &[String],
) -> Result<Value, String> {
    use crate::i18n::{tr, trf};
    let host = relay_host(origin).to_owned();
    let requested = expand_relay_event_groups(groups);
    let headers = vec![
        ("Authorization".to_owned(), format!("Bearer {secret}")),
        ("Accept".to_owned(), "application/json".to_owned()),
    ];
    let started = Instant::now();
    let checked_at = crate::engine::globals::iso_now();
    let status_url = format!("{}/api/v1/relay/status", origin.trim_end_matches('/'));
    let status_reply = crate::http::request_within("GET", &status_url, &headers, b"", RELAY_TEST_TIMEOUT).await;
    let elapsed_ms = started.elapsed().as_millis().max(1) as u64;

    let finish = |report: Value| -> Result<Value, String> {
        *engine.kick_follows.last_relay_report.borrow_mut() = Some(report.clone());
        let rows: Vec<Value> = report["events"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|ev| {
                json!({
                    "label": ev["event"].as_str().unwrap_or_default(),
                    "value": ev["state"].as_str().unwrap_or_default(),
                })
            })
            .collect();
        let mut summary_rows = vec![
            json!({"label": "Relay", "value": report["host"].as_str().unwrap_or_default()}),
            json!({"label": "Authentication", "value": report["auth"].as_str().unwrap_or_default()}),
            json!({"label": "Signature", "value": report["signatureCheck"].as_str().unwrap_or_default()}),
        ];
        if let Some(ms) = report["latencyMs"].as_u64() {
            summary_rows.push(json!({"label": "Latency", "value": format!("{ms} ms")}));
        }
        let mut prompt_groups =
            vec![json!({"title": tr("accounts.kick_follows.relay_reported_by"), "rows": summary_rows})];
        if !rows.is_empty() {
            prompt_groups.push(json!({"title": tr("accounts.kick_follows.relay_events_label"), "rows": rows}));
        }
        drop(crate::core::prompts::report(crate::core::prompts::Report {
            title: tr("accounts.kick_follows.relay_test_title").into(),
            text: report["summary"].as_str().unwrap_or_default().to_owned(),
            groups: prompt_groups,
            yes: String::new(),
            blocked: false,
        }));
        crate::host::prompts_changed();
        crate::host::changed();
        Ok(report)
    };

    let response = match status_reply {
        None | Some(Err(_)) => {
            return finish(json!({
                "ok": false,
                "health": "down",
                "reachable": false,
                "host": host,
                "checkedAt": checked_at,
                "latencyMs": Value::Null,
                "auth": "unknown",
                "signatureCheck": "unknown",
                "activeCount": 0,
                "requestedCount": requested.len(),
                "summary": tr("accounts.kick_follows.relay_unreachable"),
                "reportedBy": tr("accounts.kick_follows.relay_reported_by"),
                "events": [],
            }));
        }
        Some(Ok(resp)) => resp,
    };

    // Never follow redirects when authenticating with a shared secret.
    if (300..400).contains(&response.status) {
        return finish(json!({
            "ok": false,
            "health": "attention",
            "reachable": true,
            "host": host,
            "checkedAt": checked_at,
            "latencyMs": elapsed_ms,
            "auth": "redirect_rejected",
            "signatureCheck": "unknown",
            "activeCount": 0,
            "requestedCount": requested.len(),
            "summary": tr("accounts.kick_follows.relay_url_origin"),
            "reportedBy": tr("accounts.kick_follows.relay_reported_by"),
            "events": [],
        }));
    }

    if matches!(response.status, 401 | 403) {
        return finish(json!({
            "ok": false,
            "health": "attention",
            "reachable": true,
            "host": host,
            "checkedAt": checked_at,
            "latencyMs": elapsed_ms,
            "auth": "refused",
            "signatureCheck": "unknown",
            "activeCount": 0,
            "requestedCount": requested.len(),
            "summary": tr("accounts.kick_follows.relay_auth_refused"),
            "reportedBy": tr("accounts.kick_follows.relay_reported_by"),
            "events": [],
        }));
    }

    if response.status != 200 {
        return finish(json!({
            "ok": false,
            "health": "down",
            "reachable": true,
            "host": host,
            "checkedAt": checked_at,
            "latencyMs": elapsed_ms,
            "auth": "unknown",
            "signatureCheck": "unknown",
            "activeCount": 0,
            "requestedCount": requested.len(),
            "summary": tr("accounts.kick_follows.relay_unreachable"),
            "reportedBy": tr("accounts.kick_follows.relay_reported_by"),
            "events": [],
        }));
    }

    let status_json: Value = serde_json::from_slice(&response.body).unwrap_or(Value::Null);
    let supported: Vec<String> = status_json["supportedEvents"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_str().map(str::to_owned))
        .collect();
    let broadcasters = status_json["broadcasters"].as_array();
    let broadcaster_row = uid.and_then(|wanted| {
        broadcasters
            .into_iter()
            .flatten()
            .find(|b| b["id"].as_u64() == Some(wanted))
    });
    let active_subs: Vec<String> = broadcaster_row
        .and_then(|b| b["subscriptions"].as_array())
        .into_iter()
        .flatten()
        .filter_map(|s| s["event"].as_str().map(str::to_owned))
        .collect();
    let mut active_count = 0usize;
    let mut events_out = Vec::with_capacity(requested.len());
    for ev in &requested {
        let state = if active_subs.iter().any(|s| s == ev) {
            active_count += 1;
            "active"
        } else if !supported.is_empty() && !supported.iter().any(|s| s == ev) {
            "unsupported"
        } else {
            "missing"
        };
        let group = RELAY_EVENT_GROUPS
            .iter()
            .find(|(_, _, list)| list.contains(ev))
            .map(|(id, _, _)| *id)
            .unwrap_or("unknown");
        events_out.push(json!({"group": group, "event": ev, "state": state}));
    }

    // Optional signed sample verification (never dispatches or marks delivered).
    let sig_check = if let Some(sample) = status_json.get("lastDelivery").filter(|v| v.is_object()) {
        if let Ok(signed) = serde_json::from_value::<Signed>(sample.clone()) {
            let valid_meta = message_id(&signed.id)
                && crate::fmt::parse_iso(&signed.time)
                    .is_some_and(|t| t.abs_diff(crate::fmt::now_secs() as i64) < RELAY_KEEPS);
            let sig_bytes = signature_bytes(&signed.signature);
            match (valid_meta, sig_bytes) {
                (true, Some(sig)) => match engine
                    .kick_follows
                    .signed(&signed.id, &signed.time, signed.body.as_bytes(), &sig)
                    .await
                {
                    Some(true) => {
                        let parsed = serde_json::from_str::<Value>(&signed.body).ok();
                        let channel_ok =
                            uid.is_none_or(|wanted| parsed.as_ref().and_then(payload_broadcaster) == Some(wanted));
                        let type_ok = parsed
                            .as_ref()
                            .and_then(|p| infer_signed_event_type(p, signed.event_type.as_deref()))
                            .is_some();
                        if channel_ok && type_ok {
                            "verified"
                        } else {
                            "invalid"
                        }
                    }
                    Some(false) => "invalid",
                    None => "unknown",
                },
                _ => "invalid",
            }
        } else {
            "invalid"
        }
    } else {
        "waiting"
    };

    // Run bounded POST /api/v1/relay/test within remaining deadline if supported by the relay.
    let self_test = if let Some(remaining) = RELAY_TEST_TIMEOUT.checked_sub(started.elapsed()) {
        if remaining >= Duration::from_millis(200) {
            let test_url = format!("{}/api/v1/relay/test", origin.trim_end_matches('/'));
            match crate::http::request_within("POST", &test_url, &headers, b"", remaining).await {
                Some(Ok(r)) if r.status == 200 => serde_json::from_slice::<Value>(&r.body).ok().map(|v| {
                    // Sanitize to only known boolean check fields.
                    let pick = |k: &str| {
                        json!({
                            "ok": v["checks"][k]["ok"].as_bool().unwrap_or(false),
                            "error": v["checks"][k]["error"].as_str(),
                        })
                    };
                    json!({
                        "ok": v["ok"].as_bool().unwrap_or(false),
                        "appCredentials": pick("appCredentials"),
                        "publicKey": pick("publicKey"),
                        "subscriptions": pick("subscriptions"),
                    })
                }),
                _ => None,
            }
        } else {
            None
        }
    } else {
        None
    };

    let self_test_ok = self_test.as_ref().is_none_or(|t| t["ok"] == true);
    let health = if sig_check == "invalid" || !self_test_ok || active_count < requested.len() {
        "attention"
    } else if sig_check == "verified" {
        "up"
    } else {
        "standby"
    };
    let summary = trf(
        "accounts.kick_follows.relay_summary",
        &[
            ("active", &active_count.to_string()),
            ("requested", &requested.len().to_string()),
        ],
    );
    finish(json!({
        "ok": health == "up" || health == "standby",
        "health": health,
        "reachable": true,
        "host": host,
        "checkedAt": checked_at,
        "latencyMs": elapsed_ms,
        "auth": "accepted",
        "mode": status_json["mode"].as_str().unwrap_or("unknown"),
        "signatureCheck": sig_check,
        "activeCount": active_count,
        "requestedCount": requested.len(),
        "summary": summary,
        "reportedBy": tr("accounts.kick_follows.relay_reported_by"),
        "events": events_out,
        "checks": self_test,
    }))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A test RSA key (2048 bits, PKCS#8): signs deliveries as Kick would.
    const TEST_KEY: &[u8] = include_bytes!("test-signing-key.pk8");

    #[test]
    fn webhook_events_say_everything_in_the_chat() {
        let cfg = Arc::new(tokio::sync::watch::channel(crate::Config::default()).0);
        let engine = Engine::new(cfg, |_| {});
        let duda = json!({"user_id": 2, "username": "duda", "channel_slug": "duda"});
        let kai = json!({"user_id": 3, "username": "Kai", "channel_slug": "kai"});
        for (n, (event, payload)) in [
            ("channel.subscription.new", json!({"subscriber": duda, "duration": 1})),
            (
                "channel.subscription.renewal",
                json!({"subscriber": duda, "duration": 3}),
            ),
            ("channel.subscription.gifts", json!({"gifter": duda, "giftees": [kai]})),
            (
                "channel.subscription.gifts",
                json!({"gifter": duda, "giftees": [kai, duda]}),
            ),
            (
                "kicks.gifted",
                json!({"sender": duda, "gift": {"amount": 100, "name": "Rocket", "message": "Go!"}}),
            ),
        ]
        .into_iter()
        .enumerate()
        {
            dispatch_signed_event(&engine, 1, event, &format!("say-{n}"), "", &payload);
        }
        let said: Vec<String> = engine
            .chat_recent(10, true, true)
            .iter()
            .map(|line| line["event"].as_str().unwrap_or_default().to_string())
            .collect();
        assert_eq!(
            said,
            [
                "subscribed",
                "resubscribed: 3 months",
                "gifted a sub to Kai",
                "gifted 2 subs",
                "sent 100 Kicks"
            ]
        );
    }

    pub(crate) fn kick_signer() -> ring::signature::RsaKeyPair {
        ring::signature::RsaKeyPair::from_pkcs8(TEST_KEY).unwrap()
    }

    fn sign(key: &ring::signature::RsaKeyPair, id: &str, time: &str, body: &str) -> String {
        let mut sig = vec![0; key.public().modulus_len()];
        key.sign(
            &ring::signature::RSA_PKCS1_SHA256,
            &ring::rand::SystemRandom::new(),
            format!("{id}.{time}.{body}").as_bytes(),
            &mut sig,
        )
        .unwrap();
        BASE64.encode(sig)
    }

    async fn trust(engine: &Engine, key: &ring::signature::RsaKeyPair) {
        use ring::signature::KeyPair;
        *engine.kick_follows.key.lock().await = Some((Instant::now(), key.public_key().as_ref().to_vec()));
    }

    fn follow_engine() -> Rc<Engine> {
        let mut action = crate::engine::tests::action("follow", "Follow", json!([]));
        action["triggers"] = json!([{"type": T_KICK_FOLLOW}]);
        let engine = crate::engine::tests::engine(json!({"actions": [action]}));
        engine.change(|c| {
            c.kick.channel = "yoda".into();
            c.kick.channel_id = Some(7);
            c.kick.channel_user_id = Some(42);
        });
        engine
    }

    #[test]
    fn the_choice_picks_the_way() {
        use FollowSource::*;
        assert_eq!(way(Auto, None, true, true), Way::Relay);
        assert_eq!(way(Auto, None, false, true), Way::Session);
        assert_eq!(way(Auto, None, false, false), Way::None);
        assert_eq!(way(Session, None, true, false), Way::Session);
        assert_eq!(way(Relay, None, false, true), Way::Relay);
        assert_eq!(way(Off, None, true, true), Way::None);
        // A fallback of the kick.com login or the relay listens behind Streamlabs or StreamElements.
        assert_eq!(way(Streamlabs, Some(Session), false, true), Way::Session);
        assert_eq!(way(StreamElements, Some(Relay), true, false), Way::Relay);
        assert_eq!(way(Streamlabs, Some(StreamElements), true, true), Way::None);
        // The relay as the login's fallback: the relay listens and the login runs beside it.
        assert_eq!(way(Session, Some(Relay), true, true), Way::Relay);
        assert_eq!(way(Session, Some(Relay), false, true), Way::Session);
        for (i, s) in FollowSource::ALL.into_iter().enumerate() {
            assert_eq!(s.index(), i);
            assert_eq!(FollowSource::from_id(s.id()), Some(s));
        }
    }

    #[test]
    fn the_old_switch_means_the_relay_until_a_choice_is_made() {
        let k: KickConfig = serde_json::from_value(json!({"followWebhook": true})).unwrap();
        assert_eq!(k.follow_source(), FollowSource::Relay);
        let k: KickConfig = serde_json::from_value(json!({"followWebhook": false})).unwrap();
        assert_eq!(k.follow_source(), FollowSource::Auto);
        let k: KickConfig = serde_json::from_value(json!({"followWebhook": true, "follows": "off"})).unwrap();
        assert_eq!(k.follow_source(), FollowSource::Off);
        let saved = serde_json::to_value(KickConfig::default()).unwrap();
        assert!(saved.get("follows").is_none() && saved.get("followWebhook").is_none());
        let k = KickConfig {
            follows: FollowSource::Session,
            ..Default::default()
        };
        assert_eq!(serde_json::to_value(&k).unwrap()["follows"], "session");
    }

    #[test]
    fn the_source_follows_the_account_and_the_session() {
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(json!({"actions": []}));
            engine.change(|c| {
                c.kick.channel = "yoda".into();
                c.kick.channel_id = Some(7);
                c.kick.channel_user_id = Some(42);
            });
            // Nothing opens without a Kick Follow action.
            assert_eq!(source(&engine), Source::Idle(idle::UNUSED));
            let engine = follow_engine();
            assert_eq!(source(&engine), Source::Idle(idle::NOTHING));
            engine.change(|c| c.kick.session_token = "130|abc".into());
            assert_eq!(
                source(&engine),
                Source::Session {
                    uid: 42,
                    channel: 7,
                    token: "130|abc".into()
                }
            );
            engine.change(|c| c.kick.follows = FollowSource::Relay);
            assert_eq!(source(&engine), Source::Idle(idle::SIGNED_OUT));
            engine.change(|c| c.kick.follows = FollowSource::Off);
            assert_eq!(source(&engine), Source::Idle(idle::OFF));
            assert_eq!(status(&engine), ("none", "off", idle::OFF));
            engine.change(|c| {
                c.kick.follows = FollowSource::Session;
                c.kick.session_token.clear();
            });
            assert_eq!(source(&engine), Source::Idle(idle::SESSION_MISSING));
            engine.kick_follows.session_ended.set(true);
            assert_eq!(source(&engine), Source::Idle(idle::SESSION_ENDED));
            assert_eq!(status(&engine).1, "attention");
        });
    }

    #[test]
    fn the_follow_source_is_seen_and_set_over_the_websocket() {
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let engine = follow_engine();
            let ask = |r: Value| crate::servers::answer(&engine, &r, true).unwrap();
            let seen = ask(json!({"request":"StreamerzKickFollows"}));
            assert_eq!(seen["status"], "ok", "{seen}");
            assert_eq!(seen["source"], "auto");
            assert_eq!(seen["active"], "none");
            assert_eq!(seen["relayAvailable"], false);
            let set = ask(json!({"request":"StreamerzKickFollows","op":"set","source":"off"}));
            assert_eq!(set["source"], "off");
            assert_eq!(engine.config().kick.follow_source(), FollowSource::Off);
            pusher(&engine, "yoda", &json!({"username":"Fan","user_id":501}));
            crate::engine::tests::settle().await;
            assert!(engine.history().is_empty());
            assert_eq!(
                ask(json!({"request":"StreamerzKickFollows","op":"set","source":"sideways"}))["status"],
                "error"
            );
            // An account the team turned the relay on for picks it automatically.
            engine.cloud.test_account(json!(["kick_follows"]));
            engine.change(|c| {
                c.kick.follows = FollowSource::Auto;
                c.kick.broadcaster = Some(KickAccount {
                    user_id: 42,
                    username: "yoda".into(),
                    token: Default::default(),
                });
            });
            assert_eq!(source(&engine), Source::Hosted(42));
            engine.cloud.test_account(json!([]));
            engine.change(|c| c.kick.follows = FollowSource::Relay);
            assert_eq!(source(&engine), Source::Idle(idle::NOT_ENABLED));
            engine.cloud.test_account(json!(["kick_follows"]));
            let seen = ask(json!({"request":"StreamerzKickFollows"}));
            assert_eq!(
                (seen["active"].as_str(), seen["relayAvailable"].as_bool()),
                (Some("relay"), Some(true))
            );
        });
    }

    #[test]
    fn a_refused_relay_says_why() {
        assert_eq!(
            refused(403, Some(br#"{"error":"kick_follows_not_enabled"}"#)),
            Stop::NotEnabled
        );
        assert_eq!(
            refused(403, Some(br#"{"error":"kick_channel_not_yours"}"#)),
            Stop::NotYours
        );
        assert_eq!(refused(403, None), Stop::Retry);
        assert_eq!(
            refused(503, Some(br#"{"error":"kick_follows_not_enabled"}"#)),
            Stop::Retry
        );
    }

    #[test]
    fn renewal_returns_before_the_transport_closes() {
        use tokio_tungstenite::tungstenite::protocol::{frame::coding::CloseCode, CloseFrame};
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(json!({"actions":[]}));
            let server = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let url = format!("ws://{}", server.local_addr().unwrap());
            let relay = async {
                let (tcp, _) = server.accept().await.unwrap();
                let mut peer = tokio_tungstenite::accept_async(tcp).await.unwrap();
                peer.close(Some(CloseFrame {
                    code: CloseCode::Normal,
                    reason: "Renew".into(),
                }))
                .await
                .unwrap();
                std::future::pending::<()>().await;
            };
            let desktop = async {
                let (mut ws, _) = crate::http::ws_connect(url).await.unwrap();
                assert!(read_hosted(&engine, 42, &mut ws).await.is_ok());
            };
            tokio::select! {
                _ = relay => unreachable!(),
                _ = desktop => {},
                _ = tokio::time::sleep(Duration::from_secs(5)) => panic!("stuck waiting for the old socket"),
            }
        });
    }

    #[test]
    fn relayed_follows_need_kicks_signature() {
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let engine = follow_engine();
            engine.cloud.test_account(json!([]));
            let key = kick_signer();
            trust(&engine, &key).await;
            let time = crate::fmt::iso_utc(crate::fmt::now_secs() as i64);
            let body = |user: u64, name: &str| {
                json!({"broadcaster":{"user_id":42,"username":"yoda","channel_slug":"yoda"},
                    "follower":{"is_anonymous":false,"user_id":user,"username":name,"channel_slug":name.to_lowercase()}})
                .to_string()
            };
            let message = |id: &str, body: &str, signature: &str| {
                json!({"id":id,"time":time,"signature":signature,"body":body}).to_string()
            };
            let good = body(123, "Follower");
            let id = "01KCF0000000000000000000A1";
            let signed = sign(&key, id, &time, &good);
            relayed(&engine, 42, &message(id, &good, &signed)).await.unwrap();
            // The same delivery again (a resend after a reconnect) runs nothing more.
            relayed(&engine, 42, &message(id, &good, &signed)).await.unwrap();
            // A changed body with the old signature, a forged signature and garbage are dropped.
            let changed = body(666, "Forged");
            let other = "01KCF0000000000000000000A2";
            relayed(&engine, 42, &message(other, &changed, &signed)).await.unwrap();
            relayed(&engine, 42, &message(other, &changed, &BASE64.encode([7u8; 256])))
                .await
                .unwrap();
            relayed(&engine, 42, "not json").await.unwrap();
            // Signed by Kick, but for another channel.
            let elsewhere = good.replace("\"user_id\":42", "\"user_id\":43");
            let third = "01KCF0000000000000000000A3";
            relayed(
                &engine,
                42,
                &message(third, &elsewhere, &sign(&key, third, &time, &elsewhere)),
            )
            .await
            .unwrap();
            crate::engine::tests::settle().await;
            let history = engine.history();
            assert_eq!(history.len(), 1);
            assert_eq!(history[0].args()["user"], "Follower");
            assert_eq!(history[0].args()["userId"], 123);
            assert_eq!(history[0].args()["messageId"], id);
        });
    }

    #[test]
    fn streamlabs_matches_kick_deliveries_without_losing_distinct_follows() {
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let engine = follow_engine();
            engine.kick_start().set_connected(true);
            let mut event = json!({"type":"follow","for":"kick_account","event_id":"abc",
                "message":[{"name":"Fan","id":"501"},{"id":502,"name":"Other"},{"name":"Nobody"},
                {"name":"Preview","id":"503","isPreview":true}]});
            streamlabs(&engine, &event);
            engine.change(|c| {
                c.kick.broadcaster = Some(KickAccount {
                    user_id: 43,
                    ..Default::default()
                })
            });
            streamlabs(&engine, &event);
            engine.change(|c| c.kick.broadcaster.as_mut().unwrap().user_id = 42);
            let mut other = event.clone();
            other["for"] = "twitch_account".into();
            streamlabs(&engine, &other);
            crate::engine::tests::settle().await;
            assert!(engine.history().is_empty());
            streamlabs(&engine, &event);
            streamlabs(&engine, &event);
            let mut follow = json!({"id":"signed-a","time":crate::engine::globals::iso_now(),"broadcaster":42,"user_id":501,"username":"Fan"});
            assert!(engine
                .kick_follows
                .deliver(&engine, serde_json::from_value(follow.clone()).unwrap()));
            follow["id"] = "private-a".into();
            assert!(engine.kick_follows.ingest(
                &engine,
                serde_json::from_value(follow.clone()).unwrap(),
                Feed::Session,
                false
            ));
            crate::engine::tests::settle().await;
            assert_eq!(engine.history().len(), 2);
            follow["id"] = "signed-b".into();
            assert!(engine
                .kick_follows
                .deliver(&engine, serde_json::from_value(follow).unwrap()));
            event["message"] = json!([{"name":"Fan","id":"501"}]);
            event["event_id"] = "new".into();
            streamlabs(&engine, &event);
            event["message"] = json!([{"name":"Fan","display_name":"Fan","id":501,
                "created_at":"2026-12-14 01:48:56","isTest":true}]);
            streamlabs(&engine, &event);
            engine.change(|c| c.kick.follows = FollowSource::Off);
            event["event_id"] = "off".into();
            streamlabs(&engine, &event);
            crate::engine::tests::settle().await;
            let history = engine.history();
            assert_eq!(history.len(), 4);
            assert_eq!(history.iter().filter(|h| h.args()["isTest"] == true).count(), 1);
            assert_eq!(
                history.iter().filter(|h| h.args()["followSource"] == "webhook").count(),
                1
            );
            let ready = crate::core::requirements::Readiness::capture(&engine);
            assert!(ready
                .for_code(crate::automation::requirements::Kind::Trigger, T_KICK_FOLLOW, "")
                .iter()
                .any(|w| w.code == "kick_follow_source"));
        });
    }

    /// StreamElements' Kick follows run Kick Follow; the same follower from Streamlabs right after is
    /// that event (one run, one key, both sources listed), and a test follow is its own.
    #[test]
    fn a_fallback_runs_only_what_the_main_source_missed() {
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let engine = follow_engine();
            engine.change(|c| {
                c.kick.follows = FollowSource::Streamlabs;
                c.kick.follows_fallback = Some(FollowSource::StreamElements);
            });
            engine.kick_start().set_connected(true);
            engine.donations.borrow().streamlabs.set(true);
            engine.donations.borrow().streamelements.set(true);
            assert_eq!(order(&engine.config().kick), [Feed::Streamlabs, Feed::StreamElements]);
            assert_eq!(request(&engine, "status", "").unwrap()["fallback"], "streamelements");
            let se = |user: &str, id: &str| {
                json!({"_id": id, "type": "follower", "provider": "kick",
                    "createdAt": crate::engine::globals::iso_now(),
                    "data": {"username": user, "displayName": user, "providerId": &user[3..]}})
            };
            let sl = |user: &str, id: &str| {
                json!({"type":"follow","for":"kick_account","event_id":id,
                    "message":[{"name":user,"id":&user[3..]}]})
            };
            // The fallback first, then the main source: only the main one runs.
            streamelements(&engine, &se("fan701", "se-1"), false);
            crate::engine::tests::settle().await;
            assert!(engine.history().is_empty(), "the fallback waits for the main source");
            streamlabs(&engine, &sl("fan701", "sl-1"));
            // The main source first, then the fallback: the fallback adds nothing.
            streamlabs(&engine, &sl("fan702", "sl-2"));
            streamelements(&engine, &se("fan702", "se-2"), false);
            // Only the fallback: it runs once its wait ends.
            streamelements(&engine, &se("fan703", "se-3"), false);
            crate::engine::tests::settle().await;
            assert_eq!(engine.history().len(), 2);
            tokio::time::sleep(FALLBACK_WAIT + Duration::from_millis(100)).await;
            crate::engine::tests::settle().await;
            let history = engine.history();
            let runs: Vec<(String, String)> = history
                .iter()
                .map(|h| {
                    (
                        h.args()["userId"].to_string(),
                        h.args()["followSource"].as_str().unwrap().to_owned(),
                    )
                })
                .collect();
            assert_eq!(runs.len(), 3, "{runs:?}");
            for (user, source) in [("701", "streamlabs"), ("702", "streamlabs"), ("703", "streamelements")] {
                assert!(
                    runs.contains(&(user.into(), source.into())),
                    "{user} {source}: {runs:?}"
                );
            }
            // Every source of a follow shares its key.
            let recent = engine.kick_follows.recent_json(10);
            let fan701 = recent.iter().find(|r| r["userId"] == 701).unwrap();
            assert_eq!(fan701["sources"].as_array().unwrap().len(), 2);
            let ran = history.iter().find(|h| h.args()["userId"] == 701).unwrap();
            assert_eq!(ran.args()["eventKey"], fan701["eventKey"]);
            drop(history);
            // A fallback can't be the main source, Automatic or Off.
            assert!(request(&engine, "set_fallback", "auto").is_err());
            request(&engine, "set_fallback", "streamlabs").unwrap();
            assert_eq!(engine.config().kick.follow_fallback(), None);
            assert_eq!(
                request(&engine, "set_fallback", "none").unwrap()["fallback"],
                Value::Null
            );
        });
    }

    #[test]
    fn streamelements_and_streamlabs_share_one_event_key() {
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let engine = follow_engine();
            engine.change(|c| {
                c.kick.broadcaster = Some(KickAccount {
                    user_id: 42,
                    ..Default::default()
                })
            });
            engine.kick_start().set_connected(true);
            let activity = |provider: &str, id: &str| {
                json!({"_id": id, "type": "follower", "provider": provider,
                    "createdAt": crate::engine::globals::iso_now(),
                    "data": {"username": "fan601", "displayName": "Fan601", "providerId": "601"}})
            };
            streamelements(&engine, &activity("twitch", "tw-1"), false);
            streamelements(&engine, &activity("kick", "se-1"), false);
            streamelements(&engine, &activity("kick", "se-1"), false);
            streamlabs(
                &engine,
                &json!({"type":"follow","for":"kick_account","event_id":"sl-1",
                    "message":[{"name":"Fan601","id":"601"}]}),
            );
            streamelements(
                &engine,
                &json!({"type": "follower", "data": {"displayName": "Tester"}}),
                true,
            );
            crate::engine::tests::settle().await;
            let history = engine.history();
            assert_eq!(
                history.len(),
                2,
                "{:?}",
                history.iter().map(|h| h.args()).collect::<Vec<_>>()
            );
            let real = history.iter().find(|h| h.args()["isTest"] == false).unwrap();
            assert_eq!(real.args()["followSource"], "streamelements");
            assert_eq!(real.args()["userId"], 601);
            let key = real.args()["eventKey"].as_str().unwrap().to_owned();
            assert!(key.starts_with("kick-follow-42-601-"), "{key}");
            let test = history.iter().find(|h| h.args()["isTest"] == true).unwrap();
            assert!(test.args()["eventKey"]
                .as_str()
                .unwrap()
                .starts_with("kick-follow-test-42-"));
            let recent = engine.kick_follows.recent_json(10);
            let seen = recent.iter().find(|r| r["eventKey"] == key.as_str()).unwrap();
            let sources: Vec<&str> = seen["sources"]
                .as_array()
                .unwrap()
                .iter()
                .map(|s| s["source"].as_str().unwrap())
                .collect();
            assert_eq!(sources, ["streamelements", "streamlabs"]);
            assert_eq!(
                request(&engine, "status", "").unwrap()["recent"]
                    .as_array()
                    .unwrap()
                    .len(),
                2
            );
        });
    }

    #[test]
    fn individual_follows_reach_history_once() {
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let engine = follow_engine();
            let data = json!({"id":"00000000000000000000000001","time":"2026-12-13T18:00:00Z","broadcaster":42,"user_id":123,"username":"Follower","slug":"follower"});
            assert!(engine
                .kick_follows
                .deliver(&engine, serde_json::from_value(data.clone()).unwrap()));
            assert!(engine
                .kick_follows
                .deliver(&engine, serde_json::from_value(data.clone()).unwrap()));
            let mut wrong = data;
            wrong["broadcaster"] = 43.into();
            assert!(!engine
                .kick_follows
                .deliver(&engine, serde_json::from_value(wrong).unwrap()));
            crate::engine::tests::settle().await;
            let history = engine.history();
            assert_eq!(history.len(), 1);
            assert_eq!(history[0].args()["user"], "Follower");
            assert_eq!(history[0].args()["userId"], 123);
        });
    }

    #[test]
    #[ignore = "run by the local web integration with STREAMERZ_KICK_TEST"]
    fn through_worker() {
        let mut input = String::new();
        std::io::stdin().read_line(&mut input).unwrap();
        let (port, token) = input.trim().split_once(' ').unwrap();
        let mut pem = String::new();
        let mut login = String::new();
        std::io::stdin().read_line(&mut pem).unwrap();
        std::io::stdin().read_line(&mut login).unwrap();
        crate::engine::tests::run(async {
            let mut action = crate::engine::tests::action("follow", "Test", json!([]));
            action["triggers"] = json!([{"type": T_KICK_FOLLOW}]);
            let e = crate::engine::tests::engine(json!({"actions": [action]}));
            e.cloud.test_account(json!(["kick_follows"]));
            e.cloud.local_test_session(port.parse().unwrap(), token.into());
            let key = rsa_key(&serde_json::from_str::<String>(&pem).unwrap()).unwrap();
            *e.kick_follows.key.lock().await = Some((Instant::now(), key));
            e.change(|c| {
                c.kick.channel = "test".into();
                c.kick.channel_user_id = Some(42);
                c.kick.follows = FollowSource::Relay;
                c.kick.broadcaster = Some(KickAccount {
                    user_id: 42,
                    username: "test".into(),
                    token: KickToken {
                        access_token: login.trim().into(),
                        expires_at: u64::MAX,
                        ..Default::default()
                    },
                });
            });
            tokio::select! {
                _ = watch_channel(&e) => panic!("listener stopped"),
                _ = tokio::time::sleep(Duration::from_secs(25)) => panic!("only {} follows", e.history().len()),
                _ = async {
                    while e.history().len()<16 { crate::engine::tests::settle().await; }
                    crate::engine::tests::settle().await;
                    let h=e.history();
                    assert_eq!(h.len(),16);
                    for id in 1..=16 {
                        assert!(h.iter().any(|r|r.name=="Test" && r.args()["userId"]==id && r.args()["user"]==format!("Fan{id}") && r.args()["broadcastUserId"]==42));
                    }
                } => {}
            }
        });
    }

    #[test]
    fn custom_vps_url_events_and_ws_paths_follow_contract() {
        assert_eq!(
            normalize_relay_url(" https://Relay.Example.COM:8443/ ").unwrap(),
            "https://relay.example.com:8443"
        );
        assert_eq!(
            normalize_relay_url("https://relay.example.com:443").unwrap(),
            "https://relay.example.com"
        );
        assert!(normalize_relay_url("").is_err());
        assert!(normalize_relay_url("http://relay.example.com").is_err());
        assert!(normalize_relay_url("https://user:pass@relay.example.com").is_err());
        assert!(normalize_relay_url("https://relay.example.com/extra").is_err());
        assert!(normalize_relay_url("https://relay.example.com?a=1").is_err());
        assert!(normalize_relay_url("https://relay.example.com#frag").is_err());
        assert_eq!(relay_host("https://relay.example.com:8443"), "relay.example.com:8443");

        let all_groups: Vec<String> = RELAY_EVENT_GROUPS.iter().map(|(id, _, _)| (*id).to_owned()).collect();
        let expanded = expand_relay_event_groups(&all_groups);
        assert_eq!(expanded.len(), 9);
        assert!(validate_relay_events(&[]).is_err());
        assert!(validate_relay_events(&["bogus".into()]).is_err());
        assert_eq!(
            validate_relay_events(&["follows".into(), "follows".into(), "kicks".into()]).unwrap(),
            vec!["follows", "kicks"]
        );

        let url = custom_vps_ws_url(
            "https://relay.example.com",
            42,
            &["channel.followed".into(), "kicks.gifted".into()],
            Some("01KCF0000000000000000000A1"),
            false,
        );
        assert_eq!(
            url,
            "wss://relay.example.com/api/v1/desktop/kick/events/42?events=channel.followed,kicks.gifted&after=01KCF0000000000000000000A1"
        );
        let legacy = custom_vps_ws_url(
            "https://relay.example.com",
            42,
            &["channel.followed".into()],
            Some("01KCF0000000000000000000A1"),
            true,
        );
        assert_eq!(
            legacy,
            "wss://relay.example.com/api/v1/desktop/kick/follows/42?after=01KCF0000000000000000000A1"
        );
    }

    #[test]
    #[allow(clippy::result_large_err)] // the handshake callback answers with tungstenite's own error type
    fn custom_vps_accepts_over_64kib_signed_frames_and_rejects_forged_event_types() {
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let mut follow_action = crate::engine::tests::action("follow", "Follow", json!([]));
            follow_action["triggers"] = json!([{"type": T_KICK_FOLLOW}]);
            let mut kicks_action = crate::engine::tests::action("kicks", "Kicks", json!([]));
            kicks_action["triggers"] = json!([{"type": T_KICK_KICKS_GIFTED}]);
            let mut live_action = crate::engine::tests::action("live", "Live", json!([]));
            live_action["triggers"] = json!([{"type": T_KICK_STREAM_ONLINE}]);
            let engine = crate::engine::tests::engine(json!({"actions": [follow_action, kicks_action, live_action]}));
            engine.change(|c| {
                c.kick.channel = "yoda".into();
                c.kick.channel_id = Some(7);
                c.kick.channel_user_id = Some(42);
                c.kick.follows = FollowSource::CustomVps;
                c.kick.relay_url = "https://relay.example.com".into();
                c.kick.relay_secret = "super-secret-relay-key-1234567890123456".into();
                c.kick.relay_events = vec!["follows".into(), "kicks".into(), "live".into()];
            });
            let key = kick_signer();
            trust(&engine, &key).await;
            let time = crate::fmt::iso_utc(crate::fmt::now_secs() as i64);

            // Build a >64 KiB WebSocket frame (previously dropped by 32 KiB cap) carrying a valid signed kicks.gifted event.
            let big_pad = "p".repeat(65 * 1024);
            let big_body = json!({
                "broadcaster": {"user_id": 42, "username": "yoda", "channel_slug": "yoda"},
                "sender": {"user_id": 99, "username": "Gifter", "channel_slug": "gifter"},
                "gift": {"gift_id": "g1", "name": "Crown", "amount": 500},
                "message": big_pad,
            })
            .to_string();
            assert!(big_body.len() > 64 * 1024);
            let big_id = "01KCF0000000000000000000B1";
            let big_sig = sign(&key, big_id, &time, &big_body);
            let big_frame = json!({
                "id": big_id,
                "time": time,
                "signature": big_sig,
                "eventType": "kicks.gifted",
                "eventVersion": "1",
                "body": big_body,
            })
            .to_string();
            assert!(big_frame.len() > 65_536 && big_frame.len() <= MAX_RELAY_FRAME_BYTES);

            // Forged unsigned eventType claiming channel.followed while signed body is livestream.status.updated.
            let live_body = json!({
                "broadcaster": {"user_id": 42, "username": "yoda"},
                "is_live": true,
                "title": "Evening stream",
                "started_at": time,
            })
            .to_string();
            let spoof_id = "01KCF0000000000000000000B2";
            let spoof_sig = sign(&key, spoof_id, &time, &live_body);
            let spoofed_frame = json!({
                "id": spoof_id,
                "time": time,
                "signature": spoof_sig,
                "eventType": "channel.followed",
                "eventVersion": "1",
                "body": live_body,
            })
            .to_string();

            // Legitimate livestream.status.updated with matching envelope type.
            let live_id = "01KCF0000000000000000000B3";
            let live_sig = sign(&key, live_id, &time, &live_body);
            let live_frame = json!({
                "id": live_id,
                "time": time,
                "signature": live_sig,
                "eventType": "livestream.status.updated",
                "eventVersion": "1",
                "body": live_body,
            })
            .to_string();

            // Send over a real local WebSocket server and verify read_custom_vps handles >64 KiB cleanly.
            let server = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let origin = format!("http://{}", server.local_addr().unwrap());
            let allowed = vec![
                "channel.followed".to_owned(),
                "kicks.gifted".to_owned(),
                "livestream.status.updated".to_owned(),
            ];
            let srv = tokio::task::spawn_local(async move {
                let (tcp, _) = server.accept().await.unwrap();
                let mut peer = tokio_tungstenite::accept_hdr_async(
                    tcp,
                    |req: &tokio_tungstenite::tungstenite::handshake::server::Request,
                     resp: tokio_tungstenite::tungstenite::handshake::server::Response| {
                        assert!(req.uri().path().starts_with("/api/v1/desktop/kick/events/42"));
                        assert!(req.uri().query().unwrap_or("").contains("events=channel.followed"));
                        assert_eq!(
                            req.headers().get("authorization").and_then(|v| v.to_str().ok()),
                            Some("Bearer super-secret-relay-key-1234567890123456")
                        );
                        assert!(req.headers().get("origin").is_none());
                        Ok(resp)
                    },
                )
                .await
                .unwrap();
                peer.send(Message::Text(big_frame.into())).await.unwrap();
                peer.send(Message::Text(spoofed_frame.into())).await.unwrap();
                peer.send(Message::Text(live_frame.into())).await.unwrap();
                peer.close(None).await.unwrap();
            });

            let mut failures = 0;
            let stop = custom_vps_connect_at(
                &engine,
                &origin,
                42,
                "super-secret-relay-key-1234567890123456",
                &allowed,
                &mut failures,
            )
            .await;
            assert_eq!(stop, Stop::Retry);
            srv.await.unwrap();
            crate::engine::tests::settle().await;
            let history = engine.history();
            assert_eq!(
                history.len(),
                2,
                "only the valid >64KiB kicks event and valid live event run"
            );
            assert!(history.iter().any(|h| h.name == "Kicks" && h.args()["amount"] == 500));
            assert!(history.iter().any(|h| h.name == "Live" && h.args()["isLive"] == true));
        });
    }

    #[test]
    fn custom_vps_test_relay_verifies_auth_subscriptions_and_signed_samples_without_dispatching() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let engine = follow_engine();
            let key = kick_signer();
            trust(&engine, &key).await;
            let secret = "my-top-secret-vps-key-0123456789abcdef";
            engine.change(|c| {
                c.kick.follows = FollowSource::CustomVps;
                c.kick.relay_url = "https://relay.example.com".into();
                c.kick.relay_secret = secret.into();
                c.kick.relay_events = vec!["follows".into()];
            });
            let time = crate::fmt::iso_utc(crate::fmt::now_secs() as i64);
            let body = json!({
                "broadcaster": {"user_id": 42, "username": "yoda", "channel_slug": "yoda"},
                "follower": {"is_anonymous": false, "user_id": 901, "username": "SampleFan", "channel_slug": "samplefan"}
            })
            .to_string();
            let sample_id = "01KCF0000000000000000000C1";
            let sample_sig = sign(&key, sample_id, &time, &body);

            let status_body = json!({
                "ok": true,
                "mode": "shared_secret",
                "supportedEvents": ["channel.followed", "kicks.gifted"],
                "broadcasters": [{
                    "id": 42,
                    "clients": 1,
                    "subscriptions": [{"event": "channel.followed", "id": "sub-1", "owned": true}],
                    "refused": [],
                    "queuedEvents": 0
                }],
                "lastDelivery": {
                    "id": sample_id,
                    "time": time,
                    "signature": sample_sig,
                    "eventType": "channel.followed",
                    "eventVersion": "1",
                    "body": body,
                }
            })
            .to_string();
            let self_test_body = json!({
                "ok": true,
                "checks": {
                    "appCredentials": {"ok": true},
                    "publicKey": {"ok": true},
                    "subscriptions": {"ok": true}
                }
            })
            .to_string();

            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let origin = format!("http://{}", listener.local_addr().unwrap());
            let srv = tokio::task::spawn_local(async move {
                // Request 1: wrong secret -> 401
                // Request 2: GET /api/v1/relay/status -> 200
                // Request 3: POST /api/v1/relay/test -> 200
                for step in 0..3 {
                    let (mut sock, _) = listener.accept().await.unwrap();
                    let mut buf = vec![0u8; 4096];
                    let n = sock.read(&mut buf).await.unwrap();
                    let req = String::from_utf8_lossy(&buf[..n]);
                    let resp = match step {
                        0 => "HTTP/1.1 401 Unauthorized\r\nContent-Type: application/json\r\nContent-Length: 33\r\nConnection: close\r\n\r\n{\"error\":\"relay_secret_required\"}".to_owned(),
                        1 => {
                            assert!(req.starts_with("GET /api/v1/relay/status "));
                            assert!(req.contains(&format!("Authorization: Bearer {secret}")));
                            format!(
                                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                                status_body.len(),
                                status_body
                            )
                        }
                        _ => {
                            assert!(req.starts_with("POST /api/v1/relay/test "));
                            format!(
                                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                                self_test_body.len(),
                                self_test_body
                            )
                        }
                    };
                    sock.write_all(resp.as_bytes()).await.unwrap();
                }
            });

            // 1. Auth refused
            let bad = test_relay_at(&engine, &origin, "wrong-secret", Some(42), &["follows".into()])
                .await
                .unwrap();
            assert_eq!(bad["health"], "attention");
            assert_eq!(bad["auth"], "refused");
            assert!(!bad.to_string().contains("wrong-secret"));

            // 2. Valid check with signed sample: verified, and ZERO actions dispatched!
            let good = test_relay_at(&engine, &origin, secret, Some(42), &["follows".into()])
                .await
                .unwrap();
            assert_eq!(good["ok"], true);
            assert_eq!(good["health"], "up");
            assert_eq!(good["auth"], "accepted");
            assert_eq!(good["signatureCheck"], "verified");
            assert_eq!(good["activeCount"], 1);
            assert_eq!(good["requestedCount"], 1);
            assert!(!good.to_string().contains(secret));
            crate::engine::tests::settle().await;
            assert!(engine.history().is_empty(), "health check must never dispatch events");
            srv.await.unwrap();

            // 3. Status snapshot never exposes relay_secret, and forget_relay_secret confirms before clearing.
            let snap = status_snapshot(&engine);
            assert_eq!(snap["customVps"]["secretSet"], true);
            assert!(!snap.to_string().contains(secret));
            request(&engine, "forget_relay_secret", "").unwrap();
            let prompt = crate::core::prompts::list().into_iter().last().unwrap();
            crate::core::prompts::answer(prompt.id, json!(true)).unwrap();
            tokio::task::yield_now().await;
            assert!(engine.config().kick.relay_secret.is_empty());
            for prompt in crate::core::prompts::list() {
                let _ = crate::core::prompts::answer(prompt.id, Value::Null);
            }
        });
    }
}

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
    Off,
}

impl FollowSource {
    pub const ALL: [Self; 6] = [
        Self::Auto,
        Self::Session,
        Self::Relay,
        Self::Streamlabs,
        Self::StreamElements,
        Self::Off,
    ];
    /// The form's options, in the order of `ALL` (locale keys).
    pub const LABELS: &'static [&'static str] = &[
        "accounts.kick_follows.auto",
        "accounts.kick_follows.session",
        "accounts.kick_follows.relay",
        "accounts.kick_follows.streamlabs",
        "accounts.kick_follows.streamelements",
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
            Self::Off => "off",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.id() == id)
    }

    /// The fallback form's options: none, then each source.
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
            Self::Relay => Feed::Signed,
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
            matches!(source(engine), Source::Hosted(_) | Source::Local(..))
                && engine.kick_follows.phase.get() == Phase::Up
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
        if body.len() > 16384 {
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
    Session { uid: u64, channel: u64, token: String },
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
        Source::Session { .. } => "session",
        Source::Idle(key) => {
            let health = match *key {
                idle::OFF | idle::UNUSED => "off",
                idle::NOTHING | idle::SESSION_MISSING | idle::NO_CHANNEL => "unset",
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
        Phase::Up => match way {
            "session" => ("up", "accounts.kick_follows.state_session_up"),
            "relay" => ("up", "accounts.kick_follows.state_relay_up"),
            _ => ("up", "accounts.kick_follows.state_own_up"),
        },
    };
    (way, health, key)
}

/// The `StreamerzKickFollows` request (MCP's kick_follows): op status, set (with `source`), sign_in or
/// sign_out. Gives the state after it.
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
                        .filter(|f| f.feed().is_some())
                        .ok_or_else(|| format!("unknown fallback {id:?}"))?,
                ),
            };
            engine.change(|c| c.kick.follows_fallback = chosen);
            crate::host::changed();
        }
        "sign_in" => super::session::start_sign_in(engine),
        "sign_out" => super::session::sign_out(engine),
        other => return Err(format!("unknown op {other}")),
    }
    let (way, health, text) = status(engine);
    let cfg = engine.config();
    Ok(json!({
        "source": cfg.kick.follow_source().id(),
        "fallback": cfg.kick.follow_fallback().map(FollowSource::id),
        "active": way,
        "health": health,
        "state": crate::i18n::tr(text),
        "sessionSignedIn": !cfg.kick.session_token.is_empty(),
        "sessionEnded": engine.kick_follows.session_ended.get(),
        "signingIn": engine.kick_follows.signing_in.get(),
        "relayAvailable": engine.cloud.has_feature(RELAY_FEATURE),
        "kickConnected": engine.kick_connected(),
        "streamlabsReady": alerts_ready(engine, FollowSource::Streamlabs),
        "streamelementsReady": alerts_ready(engine, FollowSource::StreamElements),
        "recent": engine.kick_follows.recent_json(20),
    }))
}

fn secondary_session(engine: &Engine, primary: &Source) -> Option<Source> {
    let cfg = engine.config();
    let k = &cfg.kick;
    let wanted = matches!(k.follow_source(), FollowSource::Auto | FollowSource::Session)
        || k.follow_fallback() == Some(FollowSource::Session);
    if !matches!(primary, Source::Hosted(_) | Source::Local(..)) || !wanted || k.session_token.is_empty() {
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

/// One relay message: Kick's own delivery (`body` is its exact JSON), checked against Kick's
/// signature here, so the relay can't invent or change a follow.
#[derive(Deserialize)]
struct Signed {
    id: String,
    time: String,
    signature: String,
    body: String,
}

/// The relay keeps missed follows for 24 hours.
const RELAY_KEEPS: u64 = 25 * 3600;

async fn relayed(engine: &Rc<Engine>, uid: u64, text: &str) -> Result<(), ()> {
    let Ok(item) = serde_json::from_str::<Signed>(text) else {
        return Ok(());
    };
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
    if let Some(Some(follow)) = followed(&item.id, &item.time, &payload) {
        if follow.broadcaster == uid && engine.cloud.has_session() {
            follows.deliver(engine, follow);
        }
    }
    Ok(())
}

async fn read_hosted(engine: &Rc<Engine>, uid: u64, ws: &mut crate::http::Ws) -> Result<(), ()> {
    while let Some(Ok(frame)) = ws.next().await {
        match frame {
            Message::Text(text) if text.len() <= 32768 => relayed(engine, uid, &text).await?,
            Message::Ping(_) => ws.flush().await.map_err(|_| ())?,
            Message::Close(Some(frame)) if frame.reason == "Renew" => return Ok(()),
            Message::Close(_) => break,
            _ => {}
        }
    }
    Err(())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A test RSA key (2048 bits, PKCS#8): signs deliveries as Kick would.
    const TEST_KEY: &[u8] = include_bytes!("test-signing-key.pk8");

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
            assert_eq!(history[0].args["user"], "Follower");
            assert_eq!(history[0].args["userId"], 123);
            assert_eq!(history[0].args["messageId"], id);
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
            assert_eq!(history.iter().filter(|h| h.args["isTest"] == true).count(), 1);
            assert_eq!(
                history.iter().filter(|h| h.args["followSource"] == "webhook").count(),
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
                        h.args["userId"].to_string(),
                        h.args["followSource"].as_str().unwrap().to_owned(),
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
            let ran = history.iter().find(|h| h.args["userId"] == 701).unwrap();
            assert_eq!(ran.args["eventKey"], fan701["eventKey"]);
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
                history.iter().map(|h| &h.args).collect::<Vec<_>>()
            );
            let real = history.iter().find(|h| h.args["isTest"] == false).unwrap();
            assert_eq!(real.args["followSource"], "streamelements");
            assert_eq!(real.args["userId"], 601);
            let key = real.args["eventKey"].as_str().unwrap().to_owned();
            assert!(key.starts_with("kick-follow-42-601-"), "{key}");
            let test = history.iter().find(|h| h.args["isTest"] == true).unwrap();
            assert!(test.args["eventKey"]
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
            assert_eq!(history[0].args["user"], "Follower");
            assert_eq!(history[0].args["userId"], 123);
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
                        assert!(h.iter().any(|r|r.name=="Test" && r.args["userId"]==id && r.args["user"]==format!("Fan{id}") && r.args["broadcastUserId"]==42));
                    }
                } => {}
            }
        });
    }
}

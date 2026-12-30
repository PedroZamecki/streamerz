//! The Accounts page: one section per platform (state, Connect, Advanced, the account and bot logins,
//! the channel read), the TikTok sending setup dialog and the connections dialog's Retry.
//!
//! The page and the dialog are section models; every button is `act`, every login a cancellable prompt,
//! so MCP and any frontend reach exactly the same behaviour. Credentials never enter a model: it names
//! who is logged in, never their token.

use super::view::{button, buttons, state};
use crate::{
    automation::schema::{F, W::*},
    engine::{community::Leftover, Engine},
    i18n::{tr, trf},
};
use serde_json::{json, Value};
use std::rc::Rc;
use std::sync::Mutex;

pub const DOMAINS: &[&str] = &["accounts", "tiktok_sending"];

/// Whether two account names are the same person: case, spaces and a leading @ aside (empty is no one).
pub fn same_account(a: &str, b: &str) -> bool {
    let norm = |s: &str| s.trim().trim_start_matches('@').replace(' ', "").to_lowercase();
    !a.trim().is_empty() && norm(a) == norm(b)
}

pub fn supports(domain: &str) -> bool {
    DOMAINS.contains(&domain)
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum P {
    Twitch,
    YouTube,
    Kick,
    TikTok,
}

const ALL: [P; 4] = [P::Twitch, P::YouTube, P::Kick, P::TikTok];

/// A Twitch channel from what was typed: its login, without a URL or @.
fn clean_twitch_channel(raw: &str) -> String {
    let s = raw.trim();
    let s = s.rsplit("twitch.tv/").next().unwrap_or(s);
    s.trim_start_matches('@').trim_end_matches('/').trim().to_lowercase()
}

/// The broadcaster's and the bot's names on `platform` (`None`: nobody logged in there).
pub fn account_names(config: &crate::Config, platform: &str) -> [Option<String>; 2] {
    match P::from_slug(platform) {
        Some(p) => [p.raw_account_name(config, false), p.raw_account_name(config, true)],
        None => [None, None],
    }
}

impl P {
    fn from_slug(slug: &str) -> Option<Self> {
        ALL.into_iter().find(|p| p.slug() == slug)
    }
    fn slug(self) -> &'static str {
        match self {
            P::Twitch => "twitch",
            P::YouTube => "youtube",
            P::Kick => "kick",
            P::TikTok => "tiktok",
        }
    }
    fn name(self) -> &'static str {
        match self {
            P::Twitch => "Twitch",
            P::YouTube => "YouTube",
            P::Kick => "Kick",
            P::TikTok => "TikTok",
        }
    }

    /// The logged-in broadcaster's or bot's display name (without status notes).
    fn raw_account_name(self, c: &crate::Config, bot: bool) -> Option<String> {
        match self {
            P::Twitch => if bot { &c.twitch.bot } else { &c.twitch.broadcaster }
                .as_ref()
                .map(|a| a.display_name.clone()),
            P::YouTube => if bot { &c.youtube.bot } else { &c.youtube.broadcaster }
                .as_ref()
                .map(|a| a.name.clone()),
            P::Kick => if bot { &c.kick.bot } else { &c.kick.broadcaster }
                .as_ref()
                .map(|a| a.username.clone()),
            P::TikTok => None,
        }
        .filter(|s| !s.is_empty())
    }

    /// A warning on the account: a locked keyring, an expired token or new scopes.
    fn account_note(self, c: &crate::Config, bot: bool) -> Option<&'static str> {
        let locked = crate::secrets::is_locked();
        // No token left: the keyring holds it, or the login ran out.
        let gone = |locked: bool| {
            tr(if locked {
                "accounts.note.keyring_locked"
            } else {
                "accounts.note.login_expired"
            })
        };
        match self {
            P::Twitch => {
                let a = if bot { &c.twitch.bot } else { &c.twitch.broadcaster }.as_ref()?;
                let want = if bot {
                    crate::twitch::BOT_SCOPES
                } else {
                    crate::twitch::BROADCASTER_SCOPES
                };
                if a.token.access_token.is_empty() {
                    Some(gone(locked))
                } else if want.iter().any(|w| !a.token.scope.iter().any(|g| g == w)) {
                    Some(tr("accounts.note.new_permissions"))
                } else {
                    None
                }
            }
            P::YouTube => {
                let a = if bot { &c.youtube.bot } else { &c.youtube.broadcaster }.as_ref()?;
                (a.token.access_token.is_empty() && a.token.refresh_token.is_empty()).then(|| gone(locked))
            }
            P::Kick => {
                let a = if bot { &c.kick.bot } else { &c.kick.broadcaster }.as_ref()?;
                if a.token.access_token.is_empty() && a.token.refresh_token.is_empty() {
                    Some(gone(locked))
                } else if !bot && a.token.lacks_new_scopes() {
                    Some(tr("accounts.note.new_permissions"))
                } else {
                    None
                }
            }
            P::TikTok => None,
        }
    }

    /// The account's login ran out (not a locked keyring): only a new login fixes it.
    fn expired(self, c: &crate::Config, bot: bool) -> bool {
        self.account_note(c, bot) == Some(tr("accounts.note.login_expired"))
    }

    /// A Kick login that works but lacks a newer permission: a new login adds it.
    fn lacks_permissions(self, c: &crate::Config, bot: bool) -> bool {
        self == P::Kick && self.account_note(c, bot) == Some(tr("accounts.note.new_permissions"))
    }

    /// Forget an account; its revoke URL (Kick and Google need the token in the URL). No token left (a
    /// locked keyring, a login that ran out): nothing to revoke, so no request is made.
    fn logout(self, c: &mut crate::Config, bot: bool) -> Option<String> {
        let e = crate::commands::url_encode;
        let revoke = match self {
            P::Twitch => if bot { &c.twitch.bot } else { &c.twitch.broadcaster }
                .as_ref()
                .filter(|a| !a.token.access_token.is_empty())
                .map(|a| {
                    format!(
                        "https://id.twitch.tv/oauth2/revoke?client_id={}&token={}",
                        crate::twitch::client_id(),
                        e(&a.token.access_token)
                    )
                }),
            P::YouTube => if bot { &c.youtube.bot } else { &c.youtube.broadcaster }
                .as_ref()
                .and_then(|a| {
                    // Revoking the refresh token ends the whole grant.
                    let t = if a.token.refresh_token.is_empty() {
                        &a.token.access_token
                    } else {
                        &a.token.refresh_token
                    };
                    (!t.is_empty()).then(|| format!("https://oauth2.googleapis.com/revoke?token={}", e(t)))
                }),
            P::Kick => if bot { &c.kick.bot } else { &c.kick.broadcaster }
                .as_ref()
                .and_then(|a| {
                    let (t, hint) = if a.token.access_token.is_empty() {
                        (&a.token.refresh_token, "refresh_token")
                    } else {
                        (&a.token.access_token, "access_token")
                    };
                    (!t.is_empty())
                        .then(|| format!("https://id.kick.com/oauth/revoke?token={}&token_hint_type={hint}", e(t)))
                }),
            P::TikTok => None,
        };
        match (self, bot) {
            (P::Twitch, false) => c.twitch.broadcaster = None,
            (P::Twitch, true) => c.twitch.bot = None,
            (P::YouTube, false) => c.youtube.broadcaster = None,
            (P::YouTube, true) => c.youtube.bot = None,
            (P::Kick, false) => c.kick.broadcaster = None,
            (P::Kick, true) => c.kick.bot = None,
            (P::TikTok, _) => {}
        }
        revoke
    }

    /// The channel to read (empty: the logged-in account's own).
    fn channel(self, c: &crate::Config) -> &str {
        match self {
            P::Twitch => &c.twitch.channel,
            P::YouTube => &c.youtube.channel_id,
            P::Kick => &c.kick.channel,
            P::TikTok => &c.tiktok.channel,
        }
    }

    /// Whether the channel read is the broadcaster's own (by id, or by name ignoring case, spaces and @).
    fn own(self, c: &crate::Config) -> bool {
        let norm = |s: &str| s.trim_start_matches('@').replace(' ', "").to_lowercase();
        let ch = norm(self.channel(c));
        let mine = match self {
            P::Twitch => return !crate::twitch::other_channel(c),
            P::YouTube => c
                .youtube
                .broadcaster
                .as_ref()
                .map(|b| [norm(&b.channel_id), norm(&b.name)]),
            P::Kick => c.kick.broadcaster.as_ref().map(|b| [norm(&b.username), String::new()]),
            P::TikTok => None,
        };
        ch.is_empty() || mine.is_some_and(|m| m.contains(&ch))
    }

    /// What the channel shows as typed: nothing while the channel read is the broadcaster's own.
    fn typed_channel(self, c: &crate::Config) -> &str {
        if self.raw_account_name(c, false).is_some() && self.own(c) {
            ""
        } else {
            self.channel(c)
        }
    }

    /// The channel from what was typed (a URL or @handle also works).
    fn clean_channel(self, raw: &str) -> String {
        match self {
            P::Twitch => clean_twitch_channel(raw),
            P::YouTube => crate::youtube::clean_youtube_channel(raw),
            P::Kick => crate::kick::clean_kick_channel(raw),
            P::TikTok => crate::tiktok::clean_tiktok_channel(raw),
        }
    }

    fn save_channel(self, c: &mut crate::Config, channel: String) {
        match self {
            P::Twitch => {
                c.twitch.channel = channel;
                c.twitch.channel_id.clear();
            }
            P::YouTube => c.youtube.channel_id = channel,
            P::Kick => {
                c.kick.channel = channel;
                c.kick.channel_id = None;
                c.kick.channel_user_id = None;
                c.kick.chatroom_id = None;
            }
            P::TikTok => c.tiktok.channel = channel,
        }
    }

    /// Whether it connects when Streamerz starts (it does, unless turned off).
    fn auto(self, c: &crate::Config) -> bool {
        match self {
            P::Twitch => !c.twitch.manual_connect,
            P::YouTube => !c.youtube.manual_connect,
            P::Kick => !c.kick.manual_connect,
            P::TikTok => !c.tiktok.manual_connect,
        }
    }
    fn manual_mut(self, c: &mut crate::Config) -> &mut bool {
        match self {
            P::Twitch => &mut c.twitch.manual_connect,
            P::YouTube => &mut c.youtube.manual_connect,
            P::Kick => &mut c.kick.manual_connect,
            P::TikTok => &mut c.tiktok.manual_connect,
        }
    }

    fn connect(self, e: &Rc<Engine>, on: bool) {
        match (self, on) {
            (P::Twitch, true) => e.twitch_start().send(crate::twitch::TwitchCmd::Connect),
            (P::YouTube, true) => e.youtube_start().send(crate::youtube::YouTubeCmd::Connect),
            (P::Kick, true) => e.kick_start().send(crate::kick::KickCmd::Connect),
            (P::TikTok, true) => e.tiktok_start().send(crate::tiktok::TikTokCmd::Connect),
            (P::Twitch, false) => {
                if let Some(t) = e.twitch() {
                    t.send(crate::twitch::TwitchCmd::Disconnect);
                }
            }
            (P::YouTube, false) => {
                if let Some(y) = e.youtube() {
                    y.send(crate::youtube::YouTubeCmd::Disconnect);
                }
            }
            (P::Kick, false) => {
                if let Some(k) = e.kick() {
                    k.send(crate::kick::KickCmd::Disconnect);
                }
            }
            (P::TikTok, false) => {
                if let Some(t) = e.tiktok() {
                    t.send(crate::tiktok::TikTokCmd::Disconnect);
                }
            }
        }
    }
}

/// Each platform's state, read on the engine's thread: connected, standby, and TikTok's status text.
fn states(e: &Rc<Engine>) -> ([bool; 4], [bool; 4], String) {
    let tiktok = match e.tiktok().map(|t| t.current_status()) {
        Some(
            crate::tiktok::TikTokStatus::Error(m)
            | crate::tiktok::TikTokStatus::Connecting(m)
            | crate::tiktok::TikTokStatus::Standby(m),
        ) => m,
        _ => String::new(),
    };
    (
        [
            e.twitch_connected(),
            e.youtube_connected(),
            e.kick_connected(),
            e.tiktok_connected(),
        ],
        [false, e.youtube_standby(), false, e.tiktok_standby()],
        tiktok,
    )
}

/// TikTok connected: the ways it reads the live, and the ones being reconnected.
fn tiktok_ways(engine: &Rc<Engine>) -> (&'static str, String) {
    use crate::tiktok::FeedState;
    let Some(feeds) = engine.tiktok().map(|t| t.feeds()) else {
        return ("up", tr("conns.connected").to_string());
    };
    let names = |want: &dyn Fn(FeedState) -> bool| {
        feeds
            .iter()
            .filter(|(_, state)| want(*state))
            .map(|(feed, _)| {
                tr(match feed {
                    crate::tiktok::feeds::Feed::Native => "accounts.tiktok_feed.native",
                    crate::tiktok::feeds::Feed::Extension => "accounts.tiktok_feed.extension",
                    crate::tiktok::feeds::Feed::Browser => "accounts.tiktok_feed.browser",
                })
            })
            .collect::<Vec<_>>()
            .join(", ")
    };
    let up = names(&|s| s == FeedState::Up);
    let mending = names(&|s| matches!(s, FeedState::Connecting | FeedState::Retrying));
    if up.is_empty() {
        return ("up", tr("conns.connected").to_string());
    }
    let text = trf("accounts.tiktok_through", &[("ways", &up)]);
    if mending.is_empty() {
        ("up", text)
    } else {
        (
            "up",
            trf("accounts.tiktok_mending", &[("text", &text), ("ways", &mending)]),
        )
    }
}

// Pictures

/// Pictures looked up this run, by key and when: a lookup that found nothing waits before the next.
static LOOKED: Mutex<Vec<(String, u64)>> = Mutex::new(Vec::new());
const FRESH: u64 = 24 * 60 * 60;
const RETRY: u64 = 5 * 60;

/// Whether a signed address (`x-expires=` in it) stops working within ten minutes of `now`.
pub(crate) fn expiring_url(url: &str, now: u64) -> bool {
    expiring(url, now)
}

fn expiring(url: &str, now: u64) -> bool {
    url.split(['?', '&'])
        .find_map(|kv| kv.strip_prefix("x-expires="))
        .and_then(|v| v.parse::<u64>().ok())
        .is_some_and(|at| at <= now + 600)
}

fn stale(url: &str, at: u64, now: u64) -> bool {
    url.is_empty() || now.saturating_sub(at) >= FRESH || expiring(url, now)
}

/// Whether the lookup of `key` may start `now` (once every `RETRY` seconds at most); it is noted.
fn may_look(key: &str, now: u64) -> bool {
    let Ok(mut looked) = LOOKED.lock() else { return false };
    if looked.len() >= 64 {
        looked.retain(|(_, at)| now.saturating_sub(*at) < RETRY);
    }
    match looked.iter_mut().find(|(have, _)| have == key) {
        Some((_, at)) if now.saturating_sub(*at) < RETRY => false,
        Some((_, at)) => {
            *at = now;
            true
        }
        None => {
            looked.push((key.to_owned(), now));
            true
        }
    }
}

/// The account's profile picture URL, as its platform says (the login is asked; TikTok has none).
async fn avatar(engine: &Rc<Engine>, p: P, bot: bool) -> Option<String> {
    let get = |url: String, headers: Vec<(String, String)>| async move {
        let reply = crate::http::request("GET", &url, &headers, b"").await.ok()?;
        serde_json::from_slice::<Value>(&reply.body).ok()
    };
    let bearer = |token: &str| ("Authorization".to_string(), format!("Bearer {token}"));
    let cfg = engine.cfg_tx().clone();
    let found = match p {
        P::Twitch => {
            let (id, token) = {
                let config = cfg.borrow();
                let account = if bot {
                    &config.twitch.bot
                } else {
                    &config.twitch.broadcaster
                }
                .clone()?;
                (account.user_id, account.token.access_token)
            };
            if token.is_empty() {
                return None;
            }
            let headers = vec![("Client-Id".into(), crate::twitch::client_id()), bearer(&token)];
            get(format!("{}/users?id={id}", crate::twitch::HELIX_URL), headers)
                .await?
                .pointer("/data/0/profile_image_url")
                .cloned()
        }
        P::Kick => {
            let token = crate::kick::token(engine, &cfg, bot, false).await.ok()?;
            get(format!("{}/users", crate::kick::KICK_API_BASE), vec![bearer(&token)])
                .await?
                .pointer("/data/0/profile_picture")
                .cloned()
        }
        P::YouTube => {
            let token = crate::youtube::token(engine, &cfg, bot, false).await.ok()?;
            let url = format!("{}/channels?part=snippet&mine=true", crate::youtube::YOUTUBE_API_BASE);
            get(url, vec![bearer(&token)])
                .await?
                .pointer("/items/0/snippet/thumbnails/default/url")
                .cloned()
        }
        P::TikTok => None,
    };
    found?.as_str().filter(|url| url.starts_with("http")).map(str::to_owned)
}

/// The file holding the account's picture, when it is on disk. The address is kept (looked up again
/// after a day, or when it is about to stop working); the picture itself comes from the images cache,
/// and the page is told when either arrives.
fn picture(engine: &Rc<Engine>, p: P, bot: bool, name: &str, peek: bool) -> Option<String> {
    if peek {
        return None;
    }
    let key = format!("{}:{bot}:{name}", p.name());
    let now = crate::fmt::now_secs();
    let saved = kept(&key);
    let url = saved[0].as_str().unwrap_or_default().to_owned();
    // A new login looks again at once: the wait after a failed lookup was for the old one.
    let (login, token) = login_of(&engine.config(), p, bot);
    let tail: String = token.chars().rev().take(8).collect();
    if stale(&url, saved[1].as_u64().unwrap_or(0), now) && may_look(&format!("{key}:{tail}"), now) {
        let engine = engine.clone();
        tokio::task::spawn_local(async move {
            // The account's own lookup, else its public profile (no login needed).
            let found = match avatar(&engine, p, bot).await {
                Some(url) => Some(url),
                None => channel_profile(&engine, p, &login).await.0,
            };
            let Some(url) = found else {
                return;
            };
            let mut all = avatars();
            if !all.is_object() {
                all = json!({});
            }
            all[&key] = json!([url, crate::fmt::now_secs()]);
            save_avatars(&all);
            let _ = super::images::lookup(&url);
            crate::host::images_changed();
        });
    }
    if expiring(&url, now) {
        super::images::lookup_on_disk(&url).map(|file| file.to_string_lossy().into_owned())
    } else {
        super::images::lookup(&url).map(|file| file.to_string_lossy().into_owned())
    }
}

/// An account's public name (what its profile is found by) and its access token ("" when none).
fn login_of(c: &crate::Config, p: P, bot: bool) -> (String, String) {
    match p {
        P::Twitch => if bot { &c.twitch.bot } else { &c.twitch.broadcaster }
            .as_ref()
            .map(|a| (a.login.clone(), a.token.access_token.clone())),
        P::YouTube => if bot { &c.youtube.bot } else { &c.youtube.broadcaster }
            .as_ref()
            .map(|a| (a.channel_id.clone(), a.token.access_token.clone())),
        P::Kick => if bot { &c.kick.bot } else { &c.kick.broadcaster }
            .as_ref()
            .map(|a| (a.username.clone(), a.token.access_token.clone())),
        P::TikTok => None,
    }
    .unwrap_or_default()
}

thread_local! {
    /// The kept picture addresses, read from the cache folder once (the chat asks for one on every line,
    /// read with `kept`, which copies only that entry).
    static AVATARS: std::cell::RefCell<Option<Value>> = const { std::cell::RefCell::new(None) };
}

/// The kept picture addresses by key: `[address, when, name]`.
fn avatars() -> Value {
    AVATARS.with_borrow_mut(|kept| {
        kept.get_or_insert_with(|| crate::cache::saved("avatars").map(|saved| saved.1).unwrap_or_default())
            .clone()
    })
}

/// One kept picture's entry (`Null` when there is none), without copying the others.
fn kept(key: &str) -> Value {
    AVATARS.with_borrow_mut(|kept| {
        kept.get_or_insert_with(|| crate::cache::saved("avatars").map(|saved| saved.1).unwrap_or_default())
            .get(key)
            .cloned()
            .unwrap_or_default()
    })
}

const MAX_AVATAR_ENTRIES: usize = 256;
const MAX_AVATAR_AGE: u64 = 30 * 24 * 60 * 60;

fn prune_avatars(all: &mut Value, now: u64) {
    let Some(map) = all.as_object_mut() else {
        return;
    };
    if map.len() <= MAX_AVATAR_ENTRIES {
        return;
    }
    map.retain(|k, v| k == "tiktok:browser" || now.saturating_sub(v[1].as_u64().unwrap_or(0)) < MAX_AVATAR_AGE);
    if map.len() > MAX_AVATAR_ENTRIES {
        let mut by_age: Vec<(u64, String)> = map
            .iter()
            .filter(|(k, _)| k.as_str() != "tiktok:browser")
            .map(|(k, v)| (v[1].as_u64().unwrap_or(0), k.clone()))
            .collect();
        by_age.sort_unstable_by_key(|(at, _)| *at);
        let drop_count = map.len().saturating_sub(MAX_AVATAR_ENTRIES);
        for (_, key) in by_age.into_iter().take(drop_count) {
            map.remove(&key);
        }
    }
}

fn save_avatars(all: &Value) {
    let mut trimmed = all.clone();
    prune_avatars(&mut trimmed, crate::fmt::now_secs());
    crate::cache::save("avatars", &trimmed);
    AVATARS.with_borrow_mut(|kept| *kept = Some(trimmed));
}

/// A channel's profile picture address and display name ("umaNanaAi"), from public profiles (it works for
/// channels that are not ours).
async fn channel_profile(engine: &Rc<Engine>, p: P, channel: &str) -> (Option<String>, Option<String>) {
    let clean = channel.trim().trim_start_matches('@');
    if clean.is_empty() || !engine.uses(p.slug()) {
        return (None, None);
    }
    let text = |v: &Value, pointer: &str| {
        v.pointer(pointer)
            .and_then(Value::as_str)
            .filter(|t| !t.trim().is_empty())
            .map(str::to_owned)
    };
    let link = |v: Option<String>| v.filter(|url| url.starts_with("http"));
    match p {
        P::Twitch => {
            let token = {
                let config = engine.cfg_tx().borrow();
                config
                    .twitch
                    .broadcaster
                    .as_ref()
                    .or(config.twitch.bot.as_ref())
                    .map(|account| account.token.access_token.clone())
                    .unwrap_or_default()
            };
            if !token.is_empty() {
                let headers = vec![
                    ("Client-Id".to_owned(), crate::twitch::client_id()),
                    ("Authorization".to_owned(), format!("Bearer {token}")),
                ];
                let (by, who) = twitch_who(clean);
                let url = format!(
                    "{}/users?{by}={}",
                    crate::twitch::HELIX_URL,
                    crate::commands::url_encode(who)
                );
                if let Ok(reply) = crate::http::request("GET", &url, &headers, b"").await {
                    if let Ok(v) = serde_json::from_slice::<Value>(&reply.body) {
                        let found = (
                            link(text(&v, "/data/0/profile_image_url")),
                            text(&v, "/data/0/display_name"),
                        );
                        if found.0.is_some() || found.1.is_some() {
                            return found;
                        }
                    }
                }
            }
            // Without a login: twitch.tv's own public query.
            let headers = [
                ("Client-Id".to_owned(), "kimne78kx3ncx6brgo4mv6wki5h1ko".to_owned()),
                ("Content-Type".to_owned(), "application/json".to_owned()),
            ];
            if let Ok(reply) = crate::http::request(
                "POST",
                "https://gql.twitch.tv/gql",
                &headers,
                twitch_public_query(clean).as_bytes(),
            )
            .await
            {
                if let Ok(v) = serde_json::from_slice::<Value>(&reply.body) {
                    return (
                        link(text(&v, "/data/user/profileImageURL")),
                        text(&v, "/data/user/displayName"),
                    );
                }
            }
            (None, None)
        }
        P::YouTube => {
            let (_, picture, name) = crate::youtube::public_profile(clean).await;
            (picture, name)
        }
        P::Kick => {
            let headers = [("Accept".to_owned(), "application/json".to_owned())];
            let url = kick_channel_url(clean);
            let Ok(reply) = crate::http::request("GET", &url, &headers, b"").await else {
                return (None, None);
            };
            let Ok(v) = serde_json::from_slice::<Value>(&reply.body) else {
                return (None, None);
            };
            (
                link(text(&v, "/user/profile_pic").or_else(|| text(&v, "/user/profile_picture"))),
                text(&v, "/user/username"),
            )
        }
        P::TikTok => {
            let (mut pic, mut shown) = crate::webcast::public_profile(clean).await;
            if pic.is_none() && engine.tiktok_bridge.ready() {
                if let Ok(found) = crate::tiktok_bridge::search(engine, clean).await {
                    if let Some(hit) = found.into_iter().find(|f| f.handle.eq_ignore_ascii_case(clean)) {
                        pic = (!hit.picture.is_empty()).then_some(hit.picture);
                        if shown.is_none() && !hit.name.is_empty() {
                            shown = Some(hit.name);
                        }
                    }
                }
            }
            (link(pic), shown)
        }
    }
}

/// Cache a channel's profile picture URL and display name that another request already fetched,
/// kicking off the image download immediately so headers and account cards show it right away.
pub fn remember_channel_profile(platform: &str, channel: &str, url: Option<&str>, name: Option<&str>) {
    let Some(p) = P::from_slug(platform) else {
        return;
    };
    let norm = channel.trim().trim_start_matches('@').to_lowercase();
    if norm.is_empty() {
        return;
    }
    let url = url.map(str::trim).filter(|u| u.starts_with("http")).unwrap_or_default();
    let name = name.map(str::trim).filter(|s| !s.is_empty()).unwrap_or_default();
    if url.is_empty() && name.is_empty() {
        return;
    }
    let key = channel_key(p, &norm);
    let was = kept(&key);
    let keep = |new: &str, at: usize| {
        if new.is_empty() {
            was[at].as_str().unwrap_or_default().to_owned()
        } else {
            new.to_owned()
        }
    };
    let next_url = keep(url, 0);
    let next_name = keep(name, 2);
    let now = crate::fmt::now_secs();
    let changed = was[0].as_str() != Some(next_url.as_str())
        || was[2].as_str() != Some(next_name.as_str())
        || stale(was[0].as_str().unwrap_or_default(), was[1].as_u64().unwrap_or(0), now);
    if changed {
        let mut all = avatars();
        if !all.is_object() {
            all = json!({});
        }
        all[&key] = json!([next_url, now, next_name]);
        save_avatars(&all);
    }
    if !next_url.is_empty() {
        let _ = super::images::lookup(&next_url);
    }
    if changed {
        crate::host::images_changed();
    }
}

/// twitch.tv's public query for a channel's display name and picture. The name goes in as a quoted
/// string, so a quote or brace typed in the channel box can't change the query.
fn twitch_public_query(channel: &str) -> String {
    let (by, who) = twitch_who(channel);
    let name = serde_json::to_string(who).unwrap_or_else(|_| "\"\"".into());
    json!({"query": format!("{{ user({by}: {name}) {{ displayName profileImageURL(width: 150) }} }}")}).to_string()
}

/// Kick's public channel page for `channel`, the name encoded so it stays one path segment (a slug is
/// letters, digits, - and _; anything else, a dot or a slash, is escaped).
fn kick_channel_url(channel: &str) -> String {
    let mut url = String::from("https://kick.com/api/v2/channels/");
    crate::commands::percent_into(&mut url, channel, |b| {
        b.is_ascii_alphanumeric() || b == b'-' || b == b'_'
    });
    url
}

/// What a channel's picture and name are kept by, however it was looked up.
fn channel_key(p: P, name: &str) -> String {
    format!(
        "{}:chan:{}",
        p.slug(),
        name.trim().trim_start_matches('@').to_lowercase()
    )
}

/// Which field of Twitch's users finds this channel, and its value: "id:123" is an account id (no
/// login has a colon), anything else a login.
fn twitch_who(channel: &str) -> (&'static str, &str) {
    channel.strip_prefix("id:").map_or(("login", channel), |id| ("id", id))
}

/// Keep a channel's picture and name as a lookup would, without writing them to disk.
#[cfg(test)]
pub(crate) fn keep_channel_for_test(platform: &str, channel: &str, url: &str, name: &str) {
    let key = channel_key(P::from_slug(platform).unwrap(), channel);
    let mut all = avatars();
    if !all.is_object() {
        all = json!({});
    }
    all[key] = json!([url, crate::fmt::now_secs(), name]);
    AVATARS.with_borrow_mut(|kept| *kept = Some(all));
}

/// How a Shared Chat's channel is looked up: by its id where there is one, since anonymous reading gets
/// only that and a login can change hands.
pub fn source_who(platform: &str, source: &crate::engine::chatlog::SourceChannel) -> String {
    if platform == "twitch" && !source.id.is_empty() && source.id.bytes().all(|b| b.is_ascii_digit()) {
        format!("id:{}", source.id)
    } else if source.login.is_empty() {
        source.name.clone()
    } else {
        source.login.clone()
    }
}

/// The address of a channel's picture, if it was looked up already.
pub fn channel_picture_url(platform: &str, channel: &str) -> Option<String> {
    let entry = kept(&channel_key(P::from_slug(platform)?, channel));
    entry[0].as_str().filter(|url| !url.is_empty()).map(str::to_owned)
}

/// The display name and picture file of a channel a Shared Chat's messages come from. With `ask`, what
/// is missing or old is looked up in the background; without it, only what is kept is read.
pub fn source_card(
    engine: &Rc<Engine>,
    platform: &str,
    source: &crate::engine::chatlog::SourceChannel,
    ask: bool,
) -> (Option<String>, Option<String>) {
    let Some(p) = P::from_slug(platform) else {
        return (None, None);
    };
    let channel = source_who(platform, source);
    if ask {
        return channel_card(engine, p, &channel, false);
    }
    let known = kept(&channel_key(p, &channel))[2].as_str().map(str::to_owned);
    (
        known.filter(|known| !known.is_empty()),
        cached_channel_picture(platform, &channel),
    )
}

/// A channel's cached avatar file on disk, if both its URL and file are already cached.
/// Never starts a network lookup or download.
pub fn cached_channel_picture(platform: &str, channel: &str) -> Option<String> {
    let p = P::from_slug(platform)?;
    let norm = channel.trim().trim_start_matches('@').to_lowercase();
    if norm.is_empty() {
        return None;
    }
    let entry = kept(&channel_key(p, &norm));
    let url = entry[0].as_str().filter(|u| !u.is_empty())?;
    super::images::lookup_on_disk(url).map(|file| file.to_string_lossy().into_owned())
}

/// A channel's display name and picture file: kept on disk (a day), looked up in the background when
/// missing, old or about to stop working. The frontend is told when either arrives.
fn channel_card(engine: &Rc<Engine>, p: P, name: &str, peek: bool) -> (Option<String>, Option<String>) {
    let norm = name.trim().trim_start_matches('@').to_lowercase();
    if norm.is_empty() {
        return (None, None);
    }
    let key = channel_key(p, &norm);
    let now = crate::fmt::now_secs();
    let entry = kept(&key);
    let (url, at, known) = (
        entry[0].as_str().unwrap_or_default().to_owned(),
        entry[1].as_u64().unwrap_or(0),
        entry[2].as_str().unwrap_or_default().to_owned(),
    );
    let need_name = p != P::TikTok && known.is_empty();
    if !peek && (stale(&url, at, now) || need_name) && may_look(&key, now) {
        let engine = engine.clone();
        tokio::task::spawn_local(async move {
            let (url, shown) = channel_profile(&engine, p, &norm).await;
            let (url, shown) = (url.unwrap_or_default(), shown.unwrap_or_default());
            // Nothing found (a bot check, no network): what was known stays and it is asked again later.
            if url.is_empty() && shown.is_empty() {
                return;
            }
            let mut all = avatars();
            if !all.is_object() {
                all = json!({});
            }
            let was = all[&key].clone();
            let keep = |new: &str, at: usize| {
                if new.is_empty() {
                    was[at].as_str().unwrap_or_default().to_owned()
                } else {
                    new.to_owned()
                }
            };
            let next_url = keep(&url, 0);
            all[&key] = json!([next_url, crate::fmt::now_secs(), keep(&shown, 2)]);
            save_avatars(&all);
            if !next_url.is_empty() {
                let _ = super::images::lookup(&next_url);
            }
            crate::host::images_changed();
        });
    }
    let file = (!peek)
        .then(|| {
            if expiring(&url, now) {
                super::images::lookup_on_disk(&url)
            } else {
                super::images::lookup(&url)
            }
            .map(|file| file.to_string_lossy().into_owned())
        })
        .flatten();
    (Some(known).filter(|known| !known.is_empty()), file)
}

pub fn room_with(engine: &Rc<Engine>, platform: &str, peek: bool) -> Value {
    let Some(p) = P::from_slug(platform) else {
        return json!({"name": "", "picture": ""});
    };
    let config = engine.config();
    let set = p.channel(&config).trim().trim_start_matches('@').to_owned();
    let mine = p.raw_account_name(&config, false);
    let own = p.own(&config);
    let name = if set.is_empty() {
        mine.clone().unwrap_or_default()
    } else {
        set
    };
    if name.is_empty() {
        return json!({"name": "", "picture": ""});
    }
    if p == P::TikTok {
        let bridge = &engine.tiktok_bridge;
        let user = bridge.user();
        let ours =
            !user.is_empty() && (config.tiktok.channel.is_empty() || user.eq_ignore_ascii_case(&config.tiktok.channel));
        let target = if ours { user.as_str() } else { name.as_str() };
        let mut picture = if ours {
            let pic = account_picture_with(engine, "tiktok", false, peek);
            (!pic.is_empty()).then_some(pic)
        } else {
            None
        };
        if picture.is_none() {
            picture = channel_card(engine, P::TikTok, target, peek).1;
        }
        return json!({"name": target, "picture": picture.unwrap_or_default()});
    }
    // The account's own display name when the channel is its own ("umaNanaAi"); else the platform's.
    let (known, file) = channel_card(engine, p, &name, peek);
    let shown = match (&mine, own && matches!(p, P::Twitch | P::YouTube)) {
        (Some(mine), true) if !mine.is_empty() => mine.clone(),
        _ => known.unwrap_or_else(|| mine.clone().filter(|_| own).unwrap_or_else(|| name.clone())),
    };
    let picture = if own {
        mine.as_ref()
            .and_then(|mine| picture(engine, p, false, mine, peek))
            .or(file)
    } else {
        file
    };
    json!({"name": shown, "picture": picture.unwrap_or_default()})
}

/// The browser account's picture file: the live URL (kept on disk when it changes), falling back
/// to the previous on-disk copy while a newly rotated URL downloads, or to the public profile card
/// if the live URL is absent or an expired URL is no longer on disk.
fn tiktok_account_file(engine: &Rc<Engine>, peek: bool) -> String {
    const KEY: &str = "tiktok:browser";
    let bridge = &engine.tiktok_bridge;
    let (user, live) = (bridge.user(), bridge.avatar());
    let saved = kept(KEY);
    let saved_url = saved[0].as_str().unwrap_or_default().to_owned();
    let saved_user = saved[2].as_str().unwrap_or_default().to_owned();
    if !user.is_empty() && !live.is_empty() {
        if !peek && (saved_url != live || saved_user != user) {
            let mut all = avatars();
            if !all.is_object() {
                all = json!({});
            }
            all[KEY] = json!([live, crate::fmt::now_secs(), user]);
            save_avatars(&all);
        }
        if let Some(file) = super::images::lookup(&live) {
            return file.to_string_lossy().into_owned();
        }
        // Keep the previous on-disk copy for the same user while the new signed URL downloads.
        if !saved_url.is_empty() && saved_user.eq_ignore_ascii_case(&user) {
            if let Some(file) = super::images::lookup_on_disk(&saved_url) {
                return file.to_string_lossy().into_owned();
            }
        }
    } else if !saved_url.is_empty() {
        if let Some(file) = super::images::lookup_on_disk(&saved_url) {
            return file.to_string_lossy().into_owned();
        }
        if !expiring(&saved_url, crate::fmt::now_secs()) {
            if let Some(file) = super::images::lookup(&saved_url) {
                return file.to_string_lossy().into_owned();
            }
        }
    }
    let effective = if !user.is_empty() {
        user.as_str()
    } else {
        saved_user.as_str()
    };
    if !effective.is_empty() {
        if let Some(file) = channel_card(engine, P::TikTok, effective, peek).1 {
            return file;
        }
    }
    String::new()
}

pub fn account_picture_with(engine: &Rc<Engine>, platform: &str, bot: bool, peek: bool) -> String {
    if peek {
        return String::new();
    }
    let Some(p) = P::from_slug(platform) else {
        return String::new();
    };
    if p == P::TikTok {
        return tiktok_account_file(engine, peek);
    }
    let config = engine.config();
    p.raw_account_name(&config, bot)
        .and_then(|name| picture(engine, p, bot, &name, peek))
        .unwrap_or_default()
}

// Model

fn section(title: &str, brand: &str, rows: Vec<Value>) -> Value {
    let mut section = json!({"title": title, "icon": "", "rows": rows});
    if !brand.is_empty() {
        section["brand"] = brand.into();
        // A platform's state and buttons sit on its heading's line, all of it in a card of its own.
        section["inline"] = true.into();
        section["card"] = true.into();
    }
    section
}

pub fn read(engine: &Rc<Engine>, domain: &str) -> Result<Value, String> {
    read_with(engine, domain, false)
}

/// Read an Accounts page model; when `peek` is true, skip background lookups and disk refreshes.
pub fn read_with(engine: &Rc<Engine>, domain: &str, peek: bool) -> Result<Value, String> {
    let sections = match domain {
        "accounts" => accounts(engine, peek),
        "tiktok_sending" => tiktok_sending(engine, peek),
        _ => return Err(format!("no accounts page for {domain}")),
    };
    Ok(json!({"domain": domain, "sections": sections}))
}

/// Reading capability, independent of whether sending is authorized.
fn can_connect(engine: &Rc<Engine>, p: P, config: &crate::Config) -> bool {
    !p.channel(config).trim().is_empty()
        || p.raw_account_name(config, false).is_some()
        || (p == P::YouTube && !config.youtube.video_id.trim().is_empty())
        || (p == P::TikTok && !engine.tiktok_bridge.user().is_empty())
}

fn lock_banner(reason: &str) -> Value {
    let detail = if reason.is_empty() {
        tr("accounts.locked_default").to_owned()
    } else {
        trf("accounts.locked_reason", &[("reason", reason)])
    };
    json!({"kind":"banner","id":"locked","state":state("locked",tr("accounts.locked_short")),
        "note":detail,"buttons":[button("unlock",tr("accounts.unlock_logins"),"lock-open")]})
}

/// Only the selected platform may look up pictures. Tab health comes from live state.
pub fn read_view(engine: &Rc<Engine>, view: &Value, peek: bool) -> Value {
    let selected = match view["tab"].as_str() {
        Some("cloud") => "cloud",
        tab => tab
            .and_then(P::from_slug)
            .filter(|p| engine.uses(p.slug()))
            .or_else(|| ALL.into_iter().find(|p| engine.uses(p.slug())))
            .map_or("cloud", P::slug),
    };
    let (on, standby, tiktok) = states(engine);
    let locked = crate::secrets::locked_reason();
    let config = engine.config();
    let mut tabs = Vec::with_capacity(5);
    let mut sections = Vec::new();
    if super::modules::platforms(&config).is_empty() {
        sections.push(
            json!({"id": "platforms_off", "kind": "empty", "title": tr("accounts.all_off"), "icon": "plug",
            "about": tr("accounts.all_off_about"),
            "buttons": [{"id": "go_settings", "label": tr("error.action.open_settings"), "icon": "settings", "go": "Settings"}]}),
        );
    }
    for (i, p) in ALL.into_iter().enumerate().filter(|(_, p)| engine.uses(p.slug())) {
        let slug = p.slug();
        let active = on[i] || standby[i];
        let ready = active || can_connect(engine, p, &config);
        let status = if on[i] && p == P::TikTok {
            let (h, t) = tiktok_ways(engine);
            state(h, &t)
        } else if on[i] {
            state("up", tr("conns.connected"))
        } else if standby[i] {
            state(
                "standby",
                if p == P::TikTok && !tiktok.is_empty() {
                    &tiktok
                } else {
                    tr("accounts.waiting_live")
                },
            )
        } else if let Some(f) = super::status::failure(slug) {
            state("attention", f["text"].as_str().unwrap_or_default())
        } else if locked.is_some() && p.raw_account_name(&config, false).is_some() {
            state("locked", tr("accounts.locked_short"))
        } else if ready {
            state("off", tr("conns.off"))
        } else {
            state("unset", tr("accounts.not_set_up"))
        };
        tabs.push(json!({"id":slug,"brand":slug,"label":p.name(),"state":status}));
        if slug != selected {
            continue;
        }
        let mut actions = Vec::new();
        let mut rows = Vec::new();
        if ready {
            actions.push(if active {
                button(&format!("{slug}.disconnect"), tr("btn.disconnect"), "unplug")
            } else {
                button(&format!("{slug}.connect"), tr("btn.connect"), "plug")
            });
            rows.push(json!({"key":format!("{slug}.autostart"),"label":tr("accounts.autostart"),"tip":tr("accounts.autostart_about"),
                "control":{"type":"switch","value":p.auto(&config)}}));
        }
        let form = format!("account_{slug}");
        if external_fields(&form).is_some() {
            actions.push(json!({"id":"settings","form":form,"label":trf("integrations.settings",&[("service",p.name())]),"icon":"settings","icon_only":true}));
        }
        sections.push(
            json!({"kind":"connection","id":format!("{slug}.connection"),"title":p.name(),"brand":slug,
            "state":status,"rows":rows,"buttons":actions}),
        );
        if p != P::TikTok {
            for bot in [false, true] {
                let mut card = json!({"kind":"identity","card":true,"id":format!("{slug}.{}",if bot{"bot"}else{"account"}),
                    "title":tr(if bot{"accounts.bot_title"}else{"accounts.main"})});
                let mut actions = Vec::new();
                let prefix = if bot { "bot_" } else { "" };
                if let Some(name) = p.raw_account_name(&config, bot) {
                    card["identity"] = json!({"name":name,"icon":"user","picture":picture(engine,p,bot,&name,peek)});
                    if p == P::Twitch {
                        let account = if bot {
                            &config.twitch.bot
                        } else {
                            &config.twitch.broadcaster
                        };
                        if let Some(a) = account
                            .as_ref()
                            .filter(|a| !a.login.is_empty() && !same_account(&name, &a.login))
                        {
                            card["identity"]["handle"] = format!("@{}", a.login).into();
                        }
                    }
                    if let Some(note) = p.account_note(&config, bot) {
                        card["note"] = note.into()
                    }
                    if p.expired(&config, bot) {
                        actions.push(button(
                            &format!("{slug}.{prefix}login"),
                            tr("accounts.login_again"),
                            "log-in",
                        ));
                    } else {
                        if p.lacks_permissions(&config, bot) {
                            actions.push(button(
                                &format!("{slug}.{prefix}login"),
                                tr("accounts.login_again"),
                                "log-in",
                            ));
                        }
                        if p == P::Twitch && !bot {
                            if let Some(more) = more_permissions_row(&config) {
                                card["detail"] = more["value"].clone();
                                actions.push(button(
                                    "twitch.more_permissions",
                                    tr("accounts.grant_extra"),
                                    "shield-plus",
                                ));
                            }
                        }
                        let mut logout = button(&format!("{slug}.{prefix}logout"), tr("accounts.log_out"), "log-out");
                        logout["tooltip"] = trf("accounts.log_out_named", &[("name", &name)]).into();
                        actions.push(logout);
                    }
                } else if bot {
                    card["about"] = tr(if ready {
                        "accounts.bot_about"
                    } else {
                        "accounts.bot_pending"
                    })
                    .into();
                    if ready {
                        actions.push(button(&format!("{slug}.bot_login"), tr("accounts.bot_add"), "plus"))
                    }
                } else {
                    card["about"] = tr("accounts.not_logged_in").into();
                    actions.push(button(&format!("{slug}.login"), tr("btn.login"), "log-in"));
                }
                card["buttons"] = actions.into();
                sections.push(card);
            }
        }
        let browser = p == P::TikTok;
        let mut room = room_with(engine, slug, peek);
        let user = engine.tiktok_bridge.user();
        if browser && room["name"] == "" && !user.is_empty() {
            room["name"] = user.clone().into()
        }
        let known = room["name"].as_str().is_some_and(|s| !s.is_empty());
        let (role, _) = crate::roles::get(slug);
        let (code, hint) = if !known {
            (
                "unknown",
                if browser {
                    "accounts.paste_handle"
                } else {
                    "accounts.read_hint"
                },
            )
        } else if if browser {
            user.is_empty()
        } else {
            p.raw_account_name(&config, false).is_none()
        } {
            ("read_only", "accounts.read_only")
        } else if if browser {
            typed_channel(engine, p, &config).is_empty()
        } else {
            p.own(&config)
        } {
            ("own", "accounts.channel_placeholder")
        } else if role.moderates() {
            ("moderator", "accounts.role_mod")
        } else if role == crate::roles::Role::Viewer {
            ("viewer", "accounts.viewer")
        } else {
            ("unknown", "accounts.role_unknown")
        };
        sections.push(json!({"id":format!("{slug}.channel"),"kind":if browser{"identity"}else{"channel"},"card":browser,
            "title":tr(if browser{"accounts.channel_read"}else{"accounts.channel"}),"identity":room,"role":code,"about":tr(hint),
            "buttons":[button(&format!("{slug}.channel"),tr(if known{"accounts.change_channel"}else{"accounts.channel_pick"}),"search")]}));
        if p == P::Kick {
            sections.push(kick_follows_card(engine, &config));
        }
        if browser {
            let (h, t) = sending_state(&config, &engine.tiktok_bridge);
            sections.push(json!({"id":"tiktok.sending","kind":"identity","card":true,"title":tr("accounts.row_sending"),
                "identity":{"name":user,"picture":account_picture_with(engine,slug,false,peek)},"state":state(h,&t),
                "buttons":[{"id":"tiktok.sending","label":tr("btn.set_up"),"icon":"puzzle","dialog":"tiktok_sending"}]}));
        }
    }
    let cloud = super::cloud::workspace(engine, peek, selected == "cloud");
    tabs.push(json!({"id":"cloud","label":"Streamerz","icon":"user","state":cloud[0]["state"]}));
    if selected == "cloud" {
        // After the notice that every platform is off, when they are.
        sections.extend(cloud);
    }
    let mut model =
        json!({"domain":"accounts","tabs":{"label":"","selected":selected,"options":tabs},"sections":sections});
    if let Some(reason) = locked {
        model["banner"] = lock_banner(&reason)
    }
    model
}

fn accounts(engine: &Rc<Engine>, peek: bool) -> Vec<Value> {
    let (on, standby, tiktok) = states(engine);
    let bridge = &engine.tiktok_bridge;
    let locked = crate::secrets::is_locked();
    let config = engine.config();
    let mut sections = Vec::new();
    if locked {
        let detail = match crate::secrets::locked_reason() {
            Some(reason) if !reason.is_empty() => trf("accounts.locked_reason", &[("reason", &reason)]),
            _ => tr("accounts.locked_default").to_string(),
        };
        sections.push(section(
            "",
            "",
            vec![json!({"status": state("locked", &detail),
                "control": buttons(vec![button("unlock", tr("accounts.unlock_logins"), "lock-open")])})],
        ));
    }
    sections.push(super::cloud::section(engine, peek));
    for (i, p) in ALL.into_iter().enumerate().filter(|(_, p)| engine.uses(p.slug())) {
        let slug = p.slug();
        let active = on[i] || standby[i];
        let ready = can_connect(engine, p, &config);
        let unset = !ready && !active;
        let (health, text) = if on[i] && p == P::TikTok {
            tiktok_ways(engine)
        } else if on[i] {
            ("up", tr("conns.connected").to_string())
        } else if standby[i] {
            match p {
                P::TikTok if !tiktok.is_empty() => ("standby", tiktok.clone()),
                _ => ("standby", tr("accounts.standby_default").to_string()),
            }
        } else if locked && p.raw_account_name(&config, false).is_some() {
            ("locked", tr("accounts.keyring_locked_above").to_string())
        } else {
            let why = match p {
                P::Twitch if config.twitch.broadcaster.is_none() && config.twitch.channel.trim().is_empty() => {
                    tr("accounts.login_broadcaster_first").into()
                }
                P::Twitch => String::new(),
                P::TikTok if !tiktok.is_empty() => tiktok.clone(),
                _ if !ready => tr("accounts.login_broadcaster_first").into(),
                _ => String::new(),
            };
            if why.is_empty() {
                ("off", tr("conns.off").to_string())
            } else {
                ("off", trf("accounts.off_why", &[("why", &why)]))
            }
        };
        let mut line = if active {
            vec![button(&format!("{slug}.disconnect"), tr("btn.disconnect"), "unplug")]
        } else if ready {
            vec![button(&format!("{slug}.connect"), tr("btn.connect"), "plug")]
        } else if p == P::TikTok {
            let mut setup = button("tiktok.sending", tr("btn.set_up"), "puzzle");
            setup["dialog"] = "tiktok_sending".into();
            vec![setup, button("tiktok.channel", tr("accounts.channel_pick"), "search")]
        } else {
            vec![
                button(&format!("{slug}.login"), tr("btn.login"), "log-in"),
                button(&format!("{slug}.channel"), tr("accounts.channel_pick"), "search"),
            ]
        };
        if !unset && p != P::TikTok && p.raw_account_name(&config, true).is_none() {
            line.push(button(&format!("{slug}.bot_login"), tr("accounts.add_bot"), "plus"));
        }
        // The rarely needed settings, behind the gear.
        if external_fields(&format!("account_{slug}")).is_some() {
            let mut settings = button("settings", tr("accounts.settings_tooltip"), "settings");
            settings["form"] = format!("account_{slug}").into();
            settings["icon_only"] = true.into();
            line.push(settings);
        }
        let health = if unset { "unset" } else { health };
        let text = if unset {
            tr("accounts.setup_read_or_login").to_owned()
        } else {
            text
        };
        let mut status = if unset && p == P::TikTok {
            let (health, text) = sending_state(&config, bridge);
            state(health, &text)
        } else {
            state(health, &text)
        };
        if !active {
            if let Some(failure) = super::status::failure(slug) {
                status["health"] = "attention".into();
                status["text"] = failure["text"].clone();
            }
        }
        let mut rows = vec![json!({"status": status, "control": buttons(line)})];
        if unset {
            if p == P::TikTok {
                rows.push(json!({"about": tr("accounts.tiktok_native_reading")}));
            }
            sections.push(section(p.name(), slug, rows));
            continue;
        }
        if p != P::TikTok {
            for bot in [false, true] {
                let name = p.raw_account_name(&config, bot);
                if bot && name.is_none() {
                    continue;
                }
                let key = format!("{slug}.{}", if bot { "bot" } else { "account" });
                let label = tr(if bot {
                    "accounts.row_bot"
                } else {
                    "accounts.row_account"
                });
                let prefix = if bot { "bot_" } else { "" };
                let label_button = match name {
                    Some(_) if p.expired(&config, bot) || p.lacks_permissions(&config, bot) => {
                        button(&format!("{slug}.{prefix}login"), tr("btn.login"), "log-in")
                    }
                    Some(_) => button(&format!("{slug}.{prefix}logout"), tr("btn.logout"), "log-out"),
                    None => button(&format!("{slug}.{prefix}login"), tr("btn.login"), "log-in"),
                };
                let mut row = json!({"key": key, "label": label, "control": buttons(vec![label_button])});
                match &name {
                    Some(name) => {
                        // A warning goes with the name: "Streamer (log in again: ...)".
                        row["value"] = match p.account_note(&config, bot) {
                            Some(note) => format!("{name} ({note})"),
                            None => name.clone(),
                        }
                        .into();
                        if let Some(file) = picture(engine, p, bot, name, peek) {
                            row["picture"] = file.into();
                        }
                    }
                    None => {
                        row["value"] = tr("accounts.not_logged_in").into();
                        row["muted"] = true.into();
                    }
                }
                rows.push(row);
                if !bot && p == P::Twitch && name.is_some() && !p.expired(&config, false) {
                    if let Some(more) = more_permissions_row(&config) {
                        rows.push(more);
                    }
                }
                if !bot {
                    rows.push(channel_row(engine, p, &config, peek));
                }
            }
        } else {
            let (health, text) = sending_state(&config, bridge);
            let mut set_up = button("tiktok.sending", tr("btn.set_up"), "puzzle");
            set_up["dialog"] = "tiktok_sending".into();
            let mut sending = json!({"key": "tiktok.sending", "label": tr("accounts.row_sending"),
                "status": state(health, &text), "control": buttons(vec![set_up])});
            // The browser account's picture, as the other accounts have theirs.
            let face = account_picture_with(engine, "tiktok", false, peek);
            if !face.is_empty() {
                sending["picture"] = face.into();
            }
            rows.push(sending);
            rows.push(channel_row(engine, p, &config, peek));
        }
        rows.push(
            json!({"key": format!("{slug}.autostart"), "label": tr("accounts.autostart"),
            "value": tr("accounts.autostart_about"), "muted": true, "control": {"type": "switch", "value": p.auto(&config)}}),
        );
        sections.push(section(p.name(), slug, rows));
    }
    sections.push(section("", "", vec![json!({"about": tr("accounts.guide")})]));
    sections
}

/// Whose chat is read: the typed channel (or "your own"), and what the logged-in account is there.
fn channel_row(engine: &Rc<Engine>, p: P, config: &crate::Config, peek: bool) -> Value {
    let shown = typed_channel(engine, p, config);
    // A channel that was picked shows as the platform writes it ("umaNanaAi"), with its picture.
    let room = if shown.is_empty() {
        Value::Null
    } else {
        room_with(engine, p.slug(), peek)
    };
    let shown = room["name"]
        .as_str()
        .filter(|name| !name.is_empty())
        .map_or(shown, str::to_owned);
    let (role, _) = crate::roles::get(&p.name().to_lowercase());
    // "Your own channel" says whose it is; another one says what the account is there.
    let whose = if shown.is_empty() || p.raw_account_name(config, false).is_none() {
        String::new()
    } else if role.moderates() {
        trf("accounts.channel_moderator", &[("role", role.name())])
    } else if role >= crate::roles::Role::Viewer {
        tr("accounts.channel_viewer").into()
    } else {
        tr("accounts.channel_theirs").into()
    };
    let mut pick = button(
        &format!("{}.channel", p.slug()),
        tr(if shown.is_empty() {
            "accounts.channel_pick"
        } else {
            "accounts.channel_change"
        }),
        "search",
    );
    pick["tooltip"] = tr("accounts.channel_tooltip").into();
    let mut row = json!({"key": format!("{}.channel", p.slug()), "label": tr("accounts.channel"),
        "value": if shown.is_empty() { tr("accounts.channel_placeholder").to_owned() } else { shown.clone() },
        "control": buttons(vec![pick])});
    if shown.is_empty() {
        row["muted"] = true.into();
    }
    if let Some(picture) = room["picture"].as_str().filter(|file| !file.is_empty()) {
        row["picture"] = picture.into();
    }
    if !whose.is_empty() {
        row["about"] = whose.into();
    }
    row
}

/// What the channel shows as typed: nothing while it is the account's own (TikTok's: the browser
/// account's, the one it sends as).
fn typed_channel(engine: &Rc<Engine>, p: P, config: &crate::Config) -> String {
    if p == P::TikTok {
        let user = engine.tiktok_bridge.user();
        let channel = crate::tiktok::clean_tiktok_channel(&config.tiktok.channel);
        return if !user.is_empty() && user.eq_ignore_ascii_case(&channel) {
            String::new()
        } else {
            config.tiktok.channel.clone()
        };
    }
    p.typed_channel(config).to_owned()
}

use crate::tiktok_bridge::older;

/// TikTok sending through the browser: its health and a line saying so.
fn sending_state(config: &crate::Config, bridge: &crate::tiktok_bridge::Bridge) -> (&'static str, String) {
    let (connected, user, ready, error, outdated, version) = (
        bridge.is_connected(),
        bridge.user(),
        bridge.ready(),
        bridge.error(),
        bridge.is_outdated(),
        bridge.version(),
    );
    let refused = bridge.refused();
    if !crate::tiktok_bridge::set_up(config) {
        let installed = crate::browsers::installed().iter().any(|browser| {
            browser
                .extension_installs(crate::tiktok_bridge::EXTENSION_ID, &crate::tiktok_bridge::folder())
                .iter()
                .any(|copy| matches!(copy.state, "enabled" | "disabled"))
        });
        if installed {
            ("attention", tr("accounts.tiktok_sending.installed_unpaired").into())
        } else {
            ("unset", tr("accounts.tiktok_sending.not_set_up").into())
        }
    } else if !connected && !refused.is_empty() {
        ("down", refused)
    } else if let Some(why) = bridge.sending_warning() {
        ("attention", why.into())
    } else if !connected {
        ("standby", tr("accounts.tiktok_sending.waiting").to_string())
    } else if bridge.login_required() {
        ("attention", tr("accounts.tiktok_sending.socket_login").into())
    } else if !error.is_empty() {
        ("attention", error)
    } else if !ready {
        ("standby", tr("accounts.tiktok_sending.socket_loading").to_string())
    } else if outdated {
        (
            "attention",
            trf(
                "accounts.tiktok_sending.outdated",
                &[
                    ("installed", &version),
                    ("latest", crate::tiktok_bridge::EXTENSION_VERSION),
                ],
            ),
        )
    } else if user.is_empty() {
        ("standby", tr("accounts.tiktok_sending.login_needed").to_string())
    } else {
        ("up", trf("accounts.tiktok_sending.connected", &[("user", &user)]))
    }
}

fn extension_evidence(copy: &crate::browsers::ExtensionInstall) -> String {
    let version = copy.version.as_deref().unwrap_or("?");
    let key = match copy.state {
        "disabled" => "accounts.tiktok_sending.detect_disabled",
        "missing_folder" => "accounts.tiktok_sending.detect_missing_folder",
        "enabled"
            if copy
                .version
                .as_deref()
                .is_some_and(|version| older(version, crate::tiktok_bridge::EXTENSION_VERSION)) =>
        {
            "accounts.tiktok_sending.detect_outdated"
        }
        "enabled" => "accounts.tiktok_sending.detect_enabled",
        "unverifiable" => "accounts.tiktok_sending.detect_unknown",
        _ => "accounts.tiktok_sending.not_detected",
    };
    let mut text = trf(
        key,
        &[
            ("version", version),
            ("profile", &copy.profile),
            ("latest", crate::tiktok_bridge::EXTENSION_VERSION),
        ],
    );
    if copy.expected_folder == Some(false) && copy.state == "enabled" {
        text.push('\n');
        text.push_str(tr("accounts.tiktok_sending.detect_other_folder"));
    }
    text
}

/// The browser the setup was started in this run.
static PICKED: Mutex<Option<String>> = Mutex::new(None);

fn picked() -> Option<String> {
    PICKED.lock().ok().and_then(|picked| picked.clone())
}

/// Whether the setup steps speak of Firefox: the browser picked in this run, else the one the
/// extension was found in (Zen, for one; it once got Chrome's "Load unpacked").
fn steps_for_firefox(
    picked: Option<&str>,
    browsers: &[crate::browsers::Browser],
    found_in: Option<&crate::browsers::Browser>,
) -> bool {
    match picked {
        Some(name) => browsers.iter().any(|b| b.name == name && b.is_firefox_based()),
        None => found_in.is_some_and(|b| b.is_firefox_based()),
    }
}

static ADVANCED_SETUP: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The browser whose signed Firefox add-on is being downloaded, while it is.
static DOWNLOADING: Mutex<Option<String>> = Mutex::new(None);

fn downloading() -> Option<String> {
    DOWNLOADING.lock().ok().and_then(|d| d.clone())
}

fn tiktok_sending(engine: &Rc<Engine>, peek: bool) -> Vec<Value> {
    let config = engine.config();
    let bridge = &engine.tiktok_bridge;
    let (connected, user, ready, login_required, error, outdated, version) = (
        bridge.is_connected(),
        bridge.user(),
        bridge.ready(),
        bridge.login_required(),
        bridge.error(),
        bridge.is_outdated(),
        bridge.version(),
    );
    let set_up = crate::tiktok_bridge::set_up(&config);
    // Not connected: the extension's files on disk follow this Streamerz again (its address and token),
    // whatever changed them. Unchanged files are left alone. Never write during a read-only peek.
    if !peek && set_up && !connected {
        crate::tiktok_bridge::refresh(&config);
    }
    let is_advanced = ADVANCED_SETUP.load(std::sync::atomic::Ordering::Relaxed);
    let browsers = crate::browsers::installed();
    let chosen = picked().or_else(|| crate::browsers::running_browser().map(|b| b.name.to_owned()));
    let folder = crate::tiktok_bridge::folder();
    let mut rows = Vec::new();
    let mut known_any = false;
    // The first browser the extension is in, when one is: the steps speak of that one.
    let mut found_in: Option<&crate::browsers::Browser> = None;
    if browsers.is_empty() {
        rows.push(json!({"status": state("off", tr("accounts.tiktok_sending.no_browser"))}));
    }
    for (index, b) in browsers.iter().enumerate() {
        let copies = b.extension_installs(crate::tiktok_bridge::EXTENSION_ID, &folder);
        let known = copies.iter().any(|copy| copy.state == "enabled");
        let outdated_copy = copies.iter().any(|copy| {
            copy.state == "enabled"
                && copy
                    .version
                    .as_deref()
                    .is_some_and(|version| older(version, crate::tiktok_bridge::EXTENSION_VERSION))
        });
        known_any |= known;
        if known && found_in.is_none() {
            found_in = Some(b);
        }
        let running = b.is_running();
        let (health, text) = match (known, running) {
            (true, true) => ("up", tr("accounts.tiktok_sending.installed_running").to_owned()),
            (true, false) => ("standby", tr("accounts.tiktok_sending.installed_closed").to_owned()),
            (false, _) => (
                "unset",
                copies
                    .iter()
                    .find(|copy| copy.state != "not_detected")
                    .map(extension_evidence)
                    .unwrap_or_else(|| tr("accounts.tiktok_sending.not_detected").to_owned()),
            ),
        };
        let evidence = copies
            .iter()
            .filter(|copy| copy.state != "not_detected")
            .map(extension_evidence)
            .filter(|evidence| evidence != &text)
            .collect::<Vec<_>>()
            .join("\n");
        let health = if outdated_copy
            || (!known
                && copies
                    .iter()
                    .any(|copy| matches!(copy.state, "disabled" | "missing_folder" | "unverifiable")))
        {
            "attention"
        } else {
            health
        };
        let (label, icon) = if outdated_copy {
            (tr("accounts.tiktok_sending.update_copy"), "download")
        } else if connected && login_required && known {
            (tr("btn.login"), "log-in")
        } else if known && !running {
            (tr("btn.open_browser"), "external-link")
        } else if known {
            (tr("btn.open"), "external-link")
        } else {
            (tr("accounts.tiktok_sending.install"), "download")
        };
        let mut row_btns = vec![button(&format!("setup:{index}"), label, icon)];
        if (is_advanced && !known) || outdated_copy {
            row_btns.push(button(
                &format!("manual_setup:{index}"),
                tr("accounts.tiktok_sending.load_unpacked"),
                "folder",
            ));
        }
        let mut row = json!({
            "key": format!("browser.{index}"),
            "label": b.name,
            "brand": b.icon(),
            "status": state(health, &text),
            "control": buttons(row_btns), "about": evidence,
        });
        if is_advanced {
            // The home folder as ~, so the path fits beside the buttons.
            let path = b.data.display().to_string();
            let home = std::env::var("HOME")
                .or_else(|_| std::env::var("USERPROFILE"))
                .unwrap_or_default();
            let path = match path.strip_prefix(&home).filter(|_| !home.is_empty()) {
                Some(rest) => format!("~{rest}"),
                None => path,
            };
            row["about"] = format!("{}\n{path}", row["about"].as_str().unwrap_or_default()).into();
        }
        rows.push(row);
    }
    let installed = connected || known_any;
    let old_store_copy = if connected {
        None
    } else {
        browsers.iter().find_map(|b| {
            let version = b.store_copy_version()?;
            // Firefox's copy comes from Streamerz itself, never a store that can lag behind.
            (!b.is_firefox_based() && older(&version, "1.3.0")).then(|| (b.name.to_owned(), version))
        })
    };
    let any_running = browsers.iter().any(|b| b.is_running());
    let logged = connected && ready && !user.is_empty();
    let enabled = |mut button: Value, yes: bool| {
        button["enabled"] = yes.into();
        button
    };
    let mut copy = button("copy_path", tr("btn.copy_path"), "copy");
    copy["copy"] = folder.display().to_string().into();

    let (health, text) = if logged && outdated {
        (
            "standby",
            trf(
                "accounts.tiktok_sending.outdated_warning",
                &[
                    ("installed", &version),
                    ("latest", crate::tiktok_bridge::EXTENSION_VERSION),
                ],
            ),
        )
    } else if logged {
        (
            "up",
            trf("accounts.tiktok_sending.complete_version", &[("version", &version)]),
        )
    } else if login_required {
        ("attention", tr("accounts.tiktok_sending.socket_login").to_string())
    } else if !error.is_empty() {
        ("down", error)
    } else if connected {
        ("busy", tr("accounts.tiktok_sending.socket_loading").to_string())
    } else if let Some(browser) = downloading() {
        (
            "busy",
            trf("accounts.tiktok_sending.firefox_downloading", &[("browser", &browser)]),
        )
    } else if !bridge.refused().is_empty() {
        ("down", bridge.refused())
    } else if let Some(why) = bridge.sending_warning() {
        ("attention", why.into())
    } else if let Some((browser, version)) = old_store_copy.clone() {
        // A store copy older than 1.3.0 has no way to learn where Streamerz is: it waits forever.
        (
            "down",
            trf(
                "accounts.tiktok_sending.store_too_old",
                &[
                    ("browser", &browser),
                    ("version", &version),
                    ("latest", crate::tiktok_bridge::EXTENSION_VERSION),
                ],
            ),
        )
    } else if installed && !any_running {
        ("standby", tr("accounts.tiktok_sending.browser_closed").to_string())
    } else if is_advanced {
        ("standby", tr("accounts.tiktok_sending.waiting").to_string())
    } else {
        ("standby", tr("accounts.tiktok_sending.waiting_simple").to_string())
    };

    if is_advanced {
        let step = |done: bool, now: bool| match (done, now) {
            (true, _) => "up",
            (false, true) => "busy",
            _ => "off",
        };
        let browser = chosen.as_deref();
        let firefox = steps_for_firefox(browser, &browsers, found_in);
        let steps = [
            (
                step(browser.is_some() || installed, browser.is_none() && !installed),
                match browser {
                    Some(b) => trf("accounts.tiktok_sending.step_open_done", &[("browser", b)]),
                    None => tr("accounts.tiktok_sending.step_open").to_string(),
                },
            ),
            (
                step(installed, browser.is_some() && !installed),
                trf(
                    if firefox {
                        "accounts.tiktok_sending.step_load_firefox"
                    } else {
                        "accounts.tiktok_sending.step_load"
                    },
                    &[("browser", browser.unwrap_or(tr("accounts.tiktok_sending.your_browser")))],
                ),
            ),
            (
                step(connected, installed && !connected),
                tr("accounts.tiktok_sending.step_connect").to_string(),
            ),
            (
                step(logged, connected && !logged),
                if logged {
                    trf("accounts.tiktok_sending.step_login_done", &[("user", &user)])
                } else {
                    tr("accounts.tiktok_sending.step_login").to_string()
                },
            ),
        ];

        vec![
            section(
                tr("accounts.tiktok_sending.title"),
                "tiktok",
                vec![
                    json!({"about": tr("accounts.tiktok_sending.why")}),
                    json!({"status": state(health, &text)}),
                    json!({"label":tr("overlays.header.address"), "value":crate::tiktok_bridge::server_url(&config)}),
                ],
            ),
            section(tr("accounts.tiktok_sending.browsers"), "", rows),
            section(
                "",
                "",
                steps
                    .into_iter()
                    .map(|(health, text)| json!({"status": state(health, &text)}))
                    .collect(),
            ),
            section(
                "",
                "",
                vec![json!({"control": buttons(vec![
                    enabled(button("remove", tr("btn.remove_streamerz"), "trash-2"), set_up),
                    copy,
                    enabled(button("retry", tr("btn.retry"), "refresh-cw"), connected && (!ready || login_required)),
                    button("toggle_advanced", tr("accounts.tiktok_sending.simple_mode"), "arrow-left"),
                ])})],
            ),
        ]
    } else {
        vec![
            section(
                tr("accounts.tiktok_sending.title"),
                "tiktok",
                vec![
                    json!({"about": tr("accounts.tiktok_sending.why")}),
                    json!({"status": state(health, &text)}),
                    json!({"label":tr("overlays.header.address"), "value":crate::tiktok_bridge::server_url(&config)}),
                ],
            ),
            section(tr("accounts.tiktok_sending.browsers"), "", rows),
            section(
                "",
                "",
                vec![json!({"control": buttons(vec![
                    enabled(button("remove", tr("btn.remove_streamerz"), "trash-2"), set_up),
                    enabled(button("retry", tr("btn.retry"), "refresh-cw"), connected && (!ready || login_required)),
                    button("toggle_advanced", tr("accounts.tiktok_sending.advanced_mode"), "settings"),
                ])})],
            ),
        ]
    }
}

// Advanced forms

// The labels are locale keys.
const TWITCH_ADVANCED: &[F] = &[
    ("subCounterRollover", "accounts.field.sub_counter_rollover", Int),
    ("clientId", "accounts.field.twitch_client_id", Text),
];
const YOUTUBE_ADVANCED: &[F] = &[
    ("videoId", "accounts.field.video_id", Text),
    ("clientId", "accounts.field.google_client_id", Text),
    ("clientSecret", "accounts.field.google_client_secret", Secret),
];
const TIKTOK_ADVANCED: &[F] = &[
    ("sendGap", "accounts.field.tiktok_send_gap", Int),
    ("extensionFeed", "accounts.field.tiktok_extension_feed", Bool),
    ("browserFeed", "accounts.field.tiktok_browser_feed", Bool),
    ("browserReopen", "accounts.field.tiktok_browser_reopen", Bool),
];
const KICK_ADVANCED: &[F] = &[
    ("clientId", "accounts.field.client_id", Text),
    ("clientSecret", "accounts.field.client_secret", Secret),
    (
        "follows",
        "accounts.field.kick_follows",
        Pick(crate::kick::follows::FollowSource::LABELS),
    ),
    (
        "followsFallback",
        "accounts.field.kick_follows_fallback",
        Pick(crate::kick::follows::FollowSource::FALLBACK_LABELS),
    ),
    ("relayUrl", "accounts.kick_follows.relay_url_label", Text),
    ("relaySecret", "accounts.kick_follows.relay_secret_label", Secret),
    ("relayEvents", "accounts.kick_follows.relay_events_label", Multi),
];

fn advanced_platform(kind: &str) -> Option<P> {
    P::from_slug(kind.strip_prefix("account_")?)
}

/// The fields of an Advanced form, for the shared entity form requests.
pub fn external_fields(kind: &str) -> Option<&'static [F]> {
    Some(match advanced_platform(kind)? {
        P::Twitch => TWITCH_ADVANCED,
        P::YouTube => YOUTUBE_ADVANCED,
        P::Kick => KICK_ADVANCED,
        P::TikTok => TIKTOK_ADVANCED,
    })
}

fn advanced_item(config: &crate::Config, p: P) -> Value {
    let mut item = json!({"id": ""});
    match p {
        P::Twitch => {
            item["subCounterRollover"] = config.twitch.sub_counter_rollover.into();
            item["clientId"] = config.twitch.client_id.clone().into();
        }
        P::YouTube => {
            item["videoId"] = config.youtube.video_id.clone().into();
            item["clientId"] = config.youtube.client_id.clone().into();
            item["clientSecret"] = config.youtube.client_secret.clone().into();
        }
        P::Kick => {
            item["clientId"] = config.kick.client_id.clone().into();
            item["clientSecret"] = config.kick.client_secret.clone().into();
            item["follows"] = config.kick.follow_source().index().into();
            item["followsFallback"] = crate::kick::follows::FollowSource::FALLBACKS
                .iter()
                .position(|f| *f == config.kick.follows_fallback)
                .unwrap_or(0)
                .into();
            item["relayUrl"] = config.kick.relay_url.clone().into();
            item["relaySecret"] = config.kick.relay_secret.clone().into();
            item["relayEvents"] = json!(config.kick.effective_relay_events());
        }
        P::TikTok => {
            item["sendGap"] = (config.tiktok.send_gap().as_millis() as u64).into();
            item["extensionFeed"] = (!config.tiktok.extension_feed_off).into();
            item["browserFeed"] = config.tiktok.browser_feed.into();
            item["browserReopen"] = (!config.tiktok.browser_reopen_off).into();
        }
    }
    item
}

fn hint(p: P) -> String {
    match p {
        P::Kick => format!(
            "{}\n\n{}",
            trf("accounts.kick.help", &[("url", crate::kick::KICK_REDIRECT)]),
            tr("accounts.kick_follows.help")
        ),
        P::YouTube => tr("accounts.youtube.help").into(),
        P::Twitch => format!(
            "{}\n\n{}",
            tr("accounts.twitch.sub_counter_help"),
            tr("accounts.twitch.app_help")
        ),
        P::TikTok => format!(
            "{}\n\n{}",
            tr("accounts.tiktok.send_gap_help"),
            tr("accounts.tiktok.feeds_help")
        ),
    }
}

/// The Advanced form for `kind` ("account_twitch"...) with the current values.
pub fn external_form(engine: &Rc<Engine>, kind: &str) -> Option<Result<Value, String>> {
    let p = advanced_platform(kind)?;
    let fields = external_fields(kind)?;
    let item = advanced_item(&engine.config(), p);
    let object = item.as_object()?;
    // A few plain fields: no JSON to edit.
    let mut form = json!({"kind": kind, "title": trf("accounts.settings_title", &[("platform", p.name())]),
        "hint": hint(p), "new": item.clone(), "json": false,
        "fields": fields.iter().map(|(key, label, widget)| {
            let mut field = json!({"key": key, "label": tr(label), "widget": widget,
                "holds": widget.about(), "value": crate::automation::edits::shown(widget, object.get(*key))});
            if let Pick(options) = widget {
                field["widget"]["options"] = json!(options.iter().map(|option| tr(option)).collect::<Vec<_>>());
            }
            field
        }).collect::<Vec<_>>()});
    if p == P::Kick {
        form["okLabel"] = tr("btn.save").into();
        let custom_idx = crate::kick::follows::FollowSource::CustomVps.index();
        if let Some(fields_arr) = form["fields"].as_array_mut() {
            // Conditional Custom VPS fields (indices 4, 5, 6).
            if let Some(url_field) = fields_arr.get_mut(4) {
                url_field["showIf"] = json!({"field": 2, "equals": custom_idx});
                url_field["placeholder"] = "https://kick-relay.example.com".into();
            }
            if let Some(sec_field) = fields_arr.get_mut(5) {
                sec_field["showIf"] = json!({"field": 2, "equals": custom_idx});
                let saved_url = engine.config().kick.relay_url.clone();
                if !engine.config().kick.relay_secret.trim().is_empty() && !saved_url.is_empty() {
                    sec_field["note"] = trf(
                        "accounts.kick_follows.relay_secret_saved_for",
                        &[("host", crate::kick::follows::relay_host(&saved_url))],
                    )
                    .into();
                }
            }
            if let Some(ev_field) = fields_arr.get_mut(6) {
                ev_field["showIf"] = json!({"field": 2, "equals": custom_idx});
                ev_field["widget"] = json!({
                    "kind": "checks",
                    "options": crate::kick::follows::RELAY_EVENT_GROUPS
                        .iter()
                        .map(|(id, label, _)| json!({"id": id, "label": tr(label)}))
                        .collect::<Vec<_>>()
                });
                ev_field["value"] = json!(engine.config().kick.effective_relay_events());
            }
            fields_arr.push(json!({
                "key": "relayTest",
                "label": tr("accounts.kick_follows.relay_test_btn"),
                "buttonLabel": tr("accounts.kick_follows.relay_test_btn"),
                "widget": {"kind": "button", "icon": "radio"},
                "showIf": {"field": 2, "equals": custom_idx},
                "press": {"request": {"request": "StreamerzKickFollows", "op": "test_relay"}}
            }));
            if !engine.config().kick.relay_secret.trim().is_empty() {
                fields_arr.push(json!({
                    "key": "forgetRelaySecret",
                    "label": tr("accounts.kick_follows.forget_secret"),
                    "buttonLabel": tr("accounts.kick_follows.forget_secret"),
                    "widget": {"kind": "button", "icon": "trash-2"},
                    "showIf": {"field": 2, "equals": custom_idx},
                    "press": {"request": {"request": "StreamerzKickFollows", "op": "forget_relay_secret"}}
                }));
            }
            if engine.config().kick.session_token.is_empty() {
                let label = if engine.kick_follows.session_ended.get() {
                    "accounts.kick_follows.sign_in_again"
                } else {
                    "accounts.kick_follows.sign_in"
                };
                fields_arr.push(json!({
                    "key": "kickSignIn",
                    "label": tr("accounts.kick_follows.session_field"),
                    "buttonLabel": tr(label),
                    "widget": {"kind": "button", "icon": "log-in"},
                    "press": {"request": {"request": "StreamerzKickFollows", "op": "sign_in"}}
                }));
            }
        }
    }
    form["item"] = item;
    Some(Ok(form))
}

/// Whether `platform` connects when Streamerz starts (the Autostart switch on its card).
pub fn set_autostart(engine: &Rc<Engine>, platform: &str, on: bool) -> Result<(), String> {
    let p = P::from_slug(platform).ok_or_else(|| format!("accounts has no platform {platform}"))?;
    engine.change(|config| *p.manual_mut(config) = !on);
    Ok(())
}

/// Save an Advanced form's item.
pub fn save_external(engine: &Rc<Engine>, kind: &str, item: crate::model::Obj) -> Option<Result<Value, String>> {
    let p = advanced_platform(kind)?;
    let text = |key: &str| {
        item.get(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim()
            .to_owned()
    };
    let rollover = item.get("subCounterRollover").and_then(Value::as_u64).unwrap_or(0);
    let on = |key: &str| item.get(key).and_then(Value::as_bool);
    if p == P::Kick {
        let existing = engine.config().kick.clone();
        let chosen_source = item
            .get("follows")
            .and_then(|v| {
                v.as_u64()
                    .and_then(|i| crate::kick::follows::FollowSource::ALL.get(i as usize).copied())
                    .or_else(|| v.as_str().and_then(crate::kick::follows::FollowSource::from_id))
            })
            .unwrap_or_else(|| existing.follow_source());
        let raw_url = text("relayUrl");
        let new_secret = item
            .get("relaySecret")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty() && *s != crate::automation::edits::SECRET_MASK)
            .map(str::to_owned);
        let parsed_events: Option<Vec<String>> = match item.get("relayEvents") {
            Some(Value::Array(arr)) => Some(
                arr.iter()
                    .filter_map(Value::as_str)
                    .map(|s| s.trim().to_owned())
                    .filter(|s| !s.is_empty())
                    .collect(),
            ),
            Some(Value::String(s)) => Some(
                s.split([',', '\n'])
                    .map(|p| p.trim().to_owned())
                    .filter(|p| !p.is_empty())
                    .collect(),
            ),
            _ => None,
        };
        let normalized_url = if raw_url.is_empty() {
            if chosen_source == crate::kick::follows::FollowSource::CustomVps {
                return Some(Err(tr("accounts.kick_follows.relay_url_required").into()));
            }
            String::new()
        } else {
            match crate::kick::follows::normalize_relay_url(&raw_url) {
                Ok(u) => u,
                Err(err) => return Some(Err(err)),
            }
        };
        let host_changed = !existing.relay_url.is_empty() && existing.relay_url != normalized_url;
        // Never forward an existing secret to a changed host.
        let final_secret = if let Some(sec) = new_secret {
            sec
        } else if host_changed {
            String::new()
        } else {
            existing.relay_secret.clone()
        };
        if chosen_source == crate::kick::follows::FollowSource::CustomVps && final_secret.is_empty() {
            return Some(Err(tr("accounts.kick_follows.relay_secret_required").into()));
        }
        let final_events = if let Some(ev) = parsed_events {
            if chosen_source == crate::kick::follows::FollowSource::CustomVps {
                match crate::kick::follows::validate_relay_events(&ev) {
                    Ok(valid) => valid,
                    Err(err) => return Some(Err(err)),
                }
            } else {
                ev
            }
        } else {
            existing.relay_events.clone()
        };
        let target_changed = existing.relay_url != normalized_url
            || existing.relay_secret != final_secret
            || existing.relay_events != final_events;
        if target_changed {
            engine.kick_follows.last_relay_report.borrow_mut().take();
        }
        let new_client_secret = item
            .get("clientSecret")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| *s != crate::automation::edits::SECRET_MASK)
            .map(str::to_owned);
        engine.change(|config| {
            config.kick.client_id = text("clientId");
            if let Some(cs) = new_client_secret {
                config.kick.client_secret = cs;
            }
            config.kick.follows = chosen_source;
            config.kick.legacy_follow_webhook = false;
            if let Some(fallback) = item
                .get("followsFallback")
                .and_then(Value::as_u64)
                .and_then(|i| crate::kick::follows::FollowSource::FALLBACKS.get(i as usize))
            {
                config.kick.follows_fallback = *fallback;
            }
            config.kick.relay_url = normalized_url;
            config.kick.relay_secret = final_secret;
            config.kick.relay_events = final_events;
        });
        return Some(Ok(json!({"saved": kind})));
    }
    engine.change(|config| match p {
        P::Kick => unreachable!(),
        P::YouTube => {
            config.youtube.video_id = crate::youtube::clean_youtube_video(&text("videoId"));
            config.youtube.client_id = text("clientId");
            config.youtube.client_secret = text("clientSecret");
        }
        P::Twitch => {
            config.twitch.sub_counter_rollover = rollover;
            let app = text("clientId");
            if app != config.twitch.client_id.trim() {
                // A login works only with the app that made it: both accounts log in again.
                config.twitch.client_id = app;
                config.twitch.broadcaster = None;
                config.twitch.bot = None;
            }
        }
        P::TikTok => {
            let gap = item.get("sendGap");
            let gap = gap
                .and_then(Value::as_f64)
                .or_else(|| gap?.as_str()?.trim().parse().ok());
            if let Some(ms) = gap {
                let range = crate::tiktok::SEND_GAP_RANGE;
                let ms = (ms.max(0.0) as u64).clamp(*range.start(), *range.end());
                config.tiktok.send_gap_ms = (ms != crate::tiktok::SEND_GAP_MS).then_some(ms);
            }
            if let Some(on) = on("extensionFeed") {
                config.tiktok.extension_feed_off = !on;
            }
            if let Some(on) = on("browserFeed") {
                config.tiktok.browser_feed = on;
            }
            if let Some(on) = on("browserReopen") {
                config.tiktok.browser_reopen_off = !on;
            }
        }
    });
    Some(Ok(json!({"saved": kind})))
}

// Operations

/// Connect a platform using the same checks for Accounts Connect and Connections Retry:
/// an expired login starts relogin instead, and an unconfigured platform returns an error.
fn connect_platform(engine: &Rc<Engine>, p: P) -> Result<Value, String> {
    super::modules::require(engine, p.slug())?;
    let config = engine.config();
    if p.expired(&config, false) {
        drop(config);
        login(engine, p, false);
        return Ok(json!({"accepted": true, "relogin": true}));
    }
    if !can_connect(engine, p, &config) {
        return Err(tr("accounts.setup_read_or_login").into());
    }
    drop(config);
    p.connect(engine, true);
    Ok(json!({"accepted": true}))
}

/// Disconnects `platform` (its slug), which is being turned off, and gives up on its open sign-ins.
pub(super) fn leave(engine: &Rc<Engine>, platform: &str) {
    if let Some(p) = P::from_slug(platform) {
        ASKS.with_borrow_mut(|asks| {
            asks.retain(|(q, _, handle)| {
                if *q == p {
                    handle.abort();
                }
                *q != p
            });
        });
        crate::host::prompts_changed();
        super::status::clear_failure(platform);
        disconnect(engine, platform);
    }
}

/// Disconnects `platform` (its slug) until something connects it again.
pub fn disconnect(engine: &Rc<Engine>, platform: &str) {
    if let Some(p) = P::from_slug(platform) {
        p.connect(engine, false);
    }
}

/// Run one button of the Accounts page or the TikTok sending dialog.
pub fn act(engine: &Rc<Engine>, domain: &str, action: &str, id: &str) -> Result<Value, String> {
    let accepted = Ok(json!({"accepted": true}));
    if domain == "connections" {
        return retry(engine, action, id);
    }
    if domain == "tiktok_sending" {
        return sending(engine, action);
    }
    if let Some(action) = action.strip_prefix("cloud.") {
        return super::cloud::act(engine, action);
    }
    if action == "unlock" {
        let engine = engine.clone();
        tokio::task::spawn_local(async move {
            match engine.unlock_saved_logins(true).await {
                Ok(_) => {}
                Err(error) => super::prompts::notice(
                    tr("accounts.unlock_logins").into(),
                    trf("accounts.keyring_unlock_failed", &[("error", &error.to_string())]),
                ),
            }
            crate::host::prompts_changed();
            crate::host::changed();
        });
        return accepted;
    }
    let (slug, what) = action
        .split_once('.')
        .ok_or_else(|| format!("accounts has no action {action}"))?;
    let p = P::from_slug(slug).ok_or_else(|| format!("accounts has no platform {slug}"))?;
    if !matches!(what, "disconnect" | "logout" | "bot_logout" | "follows_sign_out") {
        super::modules::require(engine, slug)?;
    }
    match what {
        "connect" => return connect_platform(engine, p),
        "disconnect" => {
            super::status::clear_failure(slug);
            p.connect(engine, false);
        }
        "login" | "bot_login" => login(engine, p, what == "bot_login"),
        // The few tools that need more of Twitch: the broadcaster logs in again, asked for them too.
        "more_permissions" if p == P::Twitch => {
            engine.change(|c| c.twitch.more_permissions = true);
            login(engine, p, false);
        }
        "logout" | "bot_logout" if engine.uses(slug) && p.expired(&engine.config(), what == "bot_logout") => {
            login(engine, p, what == "bot_logout")
        }
        "logout" | "bot_logout" => logout(engine, p, what == "bot_logout"),
        "channel" => return Ok(finder(engine, p)),
        "follows_sign_in" if p == P::Kick => crate::kick::session::start_sign_in(engine),
        "follows_sign_out" if p == P::Kick => crate::kick::session::sign_out(engine),
        "set_channel" | "own_channel" => return choose_channel(engine, p, (what == "set_channel").then_some(id)),
        _ => return Err(format!("accounts has no action {action}")),
    }
    accepted
}

/// Kick's Follows card: the source chosen, the one that runs and its state, and the kick.com sign-in.
fn kick_follows_card(engine: &Rc<Engine>, config: &crate::Config) -> Value {
    use crate::kick::follows::FollowSource;
    let (_, health, text) = crate::kick::follows::status(engine);
    let choice = config.kick.follow_source();
    let follows = &engine.kick_follows;
    let mut actions = Vec::new();
    if !config.kick.session_token.is_empty() {
        actions.push(button(
            "kick.follows_sign_out",
            tr("accounts.kick_follows.sign_out"),
            "log-out",
        ));
    } else if matches!(choice, FollowSource::Auto | FollowSource::Session) && !follows.signing_in.get() {
        let again = follows.session_ended.get();
        actions.push(button(
            "kick.follows_sign_in",
            tr(if again {
                "accounts.kick_follows.sign_in_again"
            } else {
                "accounts.kick_follows.sign_in"
            }),
            "log-in",
        ));
    }
    actions.push(
        json!({"id":"settings","form":"account_kick","label":tr("accounts.kick_follows.change"),"icon":"settings"}),
    );
    json!({"kind":"identity","card":true,"id":"kick.follows","title":tr("accounts.kick_follows.title"),
        "state":state(health, tr(text)),
        "about":match config.kick.follow_fallback() {
            Some(fallback) => trf("accounts.kick_follows.chosen_fallback", &[
                ("source", tr(FollowSource::LABELS[choice.index()])),
                ("fallback", tr(FollowSource::LABELS[fallback.index()])),
            ]),
            None => trf("accounts.kick_follows.chosen", &[("source", tr(FollowSource::LABELS[choice.index()]))]),
        },
        "buttons":actions})
}

/// Twitch's "more permissions" row, while the login lacks what a few tools need.
fn more_permissions_row(config: &crate::Config) -> Option<Value> {
    let granted = &config.twitch.broadcaster.as_ref()?.token.scope;
    if crate::engine::TWITCH_EXTRA_SCOPES
        .iter()
        .all(|s| granted.iter().any(|g| g == s))
    {
        return None;
    }
    let button = button(
        "twitch.more_permissions",
        tr("accounts.more_permissions_btn"),
        "shield-plus",
    );
    Some(
        json!({"key": "twitch.more_permissions", "label": tr("accounts.row_permissions"),
        "value": tr("accounts.more_permissions"), "muted": true, "control": buttons(vec![button])}),
    )
}

/// Try a connection again: a platform, an OBS or Streamlabs Desktop connection, or a donation service.
fn retry(engine: &Rc<Engine>, action: &str, key: &str) -> Result<Value, String> {
    if action != "retry" {
        return Err(format!("connections has no action {action}"));
    }
    let result = if let Some(p) = P::from_slug(key) {
        connect_platform(engine, p)?
    } else if let Some(id) = key.strip_prefix("obs:") {
        super::connections::apply(engine, "obs_connection", id, "connect")?
    } else if let Some(id) = key.strip_prefix("slobs:") {
        super::connections::apply(engine, "slobs_connection", id, "connect")?
    } else if key == "pear" {
        crate::pear::connect(engine)?
    } else if matches!(key, "streamelements" | "streamlabs") {
        engine.donations_retry_one(key);
        json!({"accepted": true})
    } else {
        return Err(format!("no connection {key}"));
    };
    crate::host::changed();
    Ok(result)
}

fn logout(engine: &Rc<Engine>, p: P, bot: bool) {
    let mut revoke = None;
    engine.change(|config| revoke = p.logout(config, bot));
    crate::emotes::load_local(&engine.config());
    if let Some(url) = revoke {
        // Best effort: the token is gone here either way.
        tokio::task::spawn_local(async move {
            let headers = [(
                "Content-Type".to_string(),
                "application/x-www-form-urlencoded".to_string(),
            )];
            // Kick reads the token from the query; Twitch and Google from a form.
            let (target, query) = match url.split_once('?') {
                Some((target, query)) if !target.contains("kick.com") => (target, query),
                _ => (url.as_str(), ""),
            };
            let reply = crate::http::request("POST", target, &headers, query.as_bytes()).await;
            let ok = reply.as_ref().is_ok_and(|reply| (200..300).contains(&reply.status));
            crate::warn(format!(
                "{}: login revoked{}",
                p.name(),
                if ok { "" } else { " (the server didn't confirm)" }
            ));
        });
    }
    if p == P::Twitch && !bot {
        p.connect(engine, false);
    }
}

/// Look at every saved login once, whether or not its platform connects (at start, and when the keyring
/// opens): one that ran out, or lacks permissions Streamerz now needs, is asked about at once instead of
/// when something first uses it. `remote` also renews the tokens about to run out, which tells a login
/// the platform turned down (off in dev mode, which shares the logins: a renewal there would spend them).
pub fn check_logins(engine: &Rc<Engine>, remote: bool) {
    if crate::secrets::is_locked() {
        return;
    }
    let config = engine.config();
    let mut present = Vec::new();
    for p in [P::Twitch, P::YouTube, P::Kick] {
        if !engine.uses(p.slug()) {
            continue;
        }
        for bot in [false, true] {
            if p.raw_account_name(&config, bot).is_none() {
                continue;
            }
            match p.account_note(&config, bot) {
                Some(note) if note == tr("accounts.note.new_permissions") => {
                    crate::notify::permissions_needed(p.name(), bot)
                }
                Some(note) if note == tr("accounts.note.login_expired") => crate::notify::login_needed(p.name(), bot),
                _ => present.push((p, bot)),
            }
        }
    }
    drop(config);
    if !remote || present.is_empty() {
        return;
    }
    let engine = engine.clone();
    tokio::task::spawn_local(async move {
        let cfg = engine.config_sender();
        // Each renewal says so itself when the platform refuses it.
        for (p, bot) in renewals(present) {
            match p {
                P::Twitch => crate::twitch::renew_logins(&engine, &cfg).await,
                P::YouTube => drop(crate::youtube::token(&engine, &cfg, bot, false).await),
                P::Kick if bot => drop(crate::kick::token(&engine, &cfg, bot, false).await),
                P::Kick => {
                    drop(crate::kick::token(&engine, &cfg, false, false).await);
                    crate::kick::learn_scopes(&engine, &cfg).await;
                }
                P::TikTok => {}
            }
        }
    });
}

/// The renewals for the logins found: Twitch renews its broadcaster and bot together, so once.
fn renewals(mut present: Vec<(P, bool)>) -> Vec<(P, bool)> {
    let mut twitch = false;
    present.retain(|(p, _)| *p != P::Twitch || !std::mem::replace(&mut twitch, true));
    present
}

/// A login ran out: ask, in a dialog, whether to log in again now. "Log in" runs the same
/// login as the Accounts button.
pub fn ask_relogin(engine: &Rc<Engine>, platform: &'static str, bot: bool) {
    let Some(p) = ALL.into_iter().find(|p| p.name() == platform) else {
        return;
    };
    if !engine.uses(p.slug()) {
        return;
    }
    // A login that works but lacks what Streamerz now asks for says so, not that it ran out.
    let permissions = p.account_note(&engine.config(), bot) == Some(tr("accounts.note.new_permissions"));
    let text = trf(
        match (permissions, bot) {
            (true, false) => "relogin.ask_permissions",
            (true, true) => "relogin.ask_permissions_bot",
            (false, false) => "relogin.ask",
            (false, true) => "relogin.ask_bot",
        },
        &[("platform", platform)],
    );
    let answer = crate::host::confirm(text, tr("relogin.later"), tr("relogin.now"));
    let engine = engine.clone();
    let task = tokio::task::spawn_local(async move {
        if answer.await == Ok(true) {
            login(&engine, p, bot);
        }
    });
    // The questions already answered go: only the open ones are kept.
    ASKS.with_borrow_mut(|asks| {
        asks.retain(|(_, _, handle)| !handle.is_finished());
        asks.push((p, bot, task.abort_handle()))
    });
}

thread_local! {
    /// The "log in again" questions on screen, so a login saved by another way takes its question away.
    static ASKS: std::cell::RefCell<Vec<(P, bool, tokio::task::AbortHandle)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// A new login was saved: the platform may ask about it again, and its open question is stale (aborting
/// the task drops the prompt's receiver, which closes it).
fn login_saved(p: P, bot: bool) {
    crate::host::relogin_done(p.name(), bot);
    ASKS.with_borrow_mut(|asks| {
        asks.retain(|(q, b, handle)| {
            let stale = *q == p && *b == bot;
            if stale {
                handle.abort();
            }
            !stale
        })
    });
    crate::host::prompts_changed();
}

fn who(bot: bool) -> String {
    tr(if bot {
        "accounts.who_bot"
    } else {
        "accounts.who_broadcaster"
    })
    .to_lowercase()
}

fn save_kick_login(engine: &Rc<Engine>, bot: bool, account: crate::kick::KickAccount) {
    login_saved(P::Kick, bot);
    engine.change(|config| {
        if bot {
            config.kick.bot = Some(account);
        } else {
            config.kick.broadcaster = Some(account);
            if config.kick.channel.trim().is_empty() {
                config.kick.channel_id = None;
                config.kick.channel_user_id = None;
                config.kick.chatroom_id = None;
            }
            config.own_channels();
        }
    });
    crate::emotes::load_local(&engine.config());
}

fn save_youtube_login(engine: &Rc<Engine>, bot: bool, account: crate::youtube::YouTubeAccount) {
    login_saved(P::YouTube, bot);
    engine.change(|config| {
        if bot {
            config.youtube.bot = Some(account);
        } else {
            config.youtube.broadcaster = Some(account);
            config.own_channels();
        }
    });
}

/// A login is under way: the old token stays empty until it ends, so the "log in again" question is
/// not asked again meanwhile (it is released only when the new login is saved).
fn login(engine: &Rc<Engine>, p: P, bot: bool) {
    match p {
        P::Twitch => twitch_login(engine, bot),
        P::TikTok => {
            let engine = engine.clone();
            tokio::task::spawn_local(async move {
                if let Err(error) = engine.tiktok_bridge.login().await {
                    crate::warn(format!("TikTok: {error}"));
                }
            });
        }
        P::Kick => {
            let config = engine.config_sender();
            super::login::spawn(
                engine,
                "Kick",
                &who(bot),
                async move { crate::kick::login(&config, bot).await },
                move |engine, account| save_kick_login(engine, bot, account),
            );
        }
        P::YouTube => {
            let config = engine.config_sender();
            super::login::spawn(
                engine,
                "YouTube",
                &who(bot),
                async move { crate::youtube::login(&config).await },
                move |engine, account| save_youtube_login(engine, bot, account),
            );
        }
    }
}

/// Twitch's device login: a code to type on Twitch's page, polled until it is approved or cancelled.
fn twitch_login(engine: &Rc<Engine>, bot: bool) {
    let who = if bot { "Bot" } else { "Broadcaster" };
    let mut scopes = if bot {
        crate::twitch::BOT_SCOPES
    } else {
        crate::twitch::BROADCASTER_SCOPES
    }
    .to_vec();
    if !bot && engine.config().twitch.more_permissions {
        scopes.extend_from_slice(crate::engine::TWITCH_EXTRA_SCOPES);
    }
    let (handle_tx, handle_rx) = tokio::sync::oneshot::channel::<tokio::task::AbortHandle>();
    let engine = engine.clone();
    let task = tokio::task::spawn_local(async move {
        let title = trf("accounts.twitch_device.title", &[("who", who)]);
        let code = match crate::twitch::device_flow_start(&crate::twitch::client_id(), &scopes).await {
            Ok(code) => code,
            Err(error) => {
                super::prompts::notice(
                    title,
                    trf("accounts.twitch_device.start_failed", &[("error", &error.to_string())]),
                );
                return;
            }
        };
        crate::oauth::open_browser(&code.verification_uri);
        if let Ok(handle) = handle_rx.await {
            super::prompts::wait_with(
                title.clone(),
                trf(
                    "accounts.twitch_device.msg",
                    &[("code", &code.user_code), ("url", &code.verification_uri)],
                ),
                handle,
                Some(code.verification_uri.clone()),
                Some(code.user_code.clone()),
            );
        }
        let interval = code.interval.max(1);
        let mut ticker = tokio::time::interval(std::time::Duration::from_secs(interval));
        let outcome = async {
            for _ in 0..(code.expires_in / interval) {
                ticker.tick().await;
                if let Some(token) =
                    crate::twitch::device_flow_poll(&crate::twitch::client_id(), &code.device_code).await?
                {
                    let mut account =
                        crate::twitch::fetch_user(&crate::twitch::client_id(), &token.access_token, None).await?;
                    let expires_at = crate::fmt::now_secs() + token.expires_in;
                    account.token = crate::twitch::TwitchToken {
                        access_token: token.access_token,
                        refresh_token: token.refresh_token,
                        scope: token.scope,
                        expires_at,
                    };
                    return Ok(Some(account));
                }
            }
            Ok::<_, String>(None)
        }
        .await;
        match outcome {
            Ok(Some(account)) => {
                let (name, user_id) = (account.display_name.clone(), account.user_id.clone());
                login_saved(P::Twitch, bot);
                engine.change(|config| {
                    if bot {
                        config.twitch.bot = Some(account);
                    } else {
                        config.twitch.broadcaster = Some(account);
                    }
                });
                crate::emotes::load_local(&engine.config());
                if !bot {
                    let mut args = crate::model::Obj::new();
                    args.insert("user".into(), name.clone().into());
                    args.insert("userId".into(), user_id.into());
                    engine.fire(
                        crate::twitch::T_AUTHED,
                        "Broadcaster Authenticated",
                        "Twitch/Connections",
                        "twitch",
                        &args,
                        |_| true,
                    );
                    engine.emit("Twitch", "BroadcasterAuthenticated", || json!({"user": name}));
                    engine.twitch_start().connect();
                }
                crate::say(format!("Twitch {who} logged in as {name}"));
                super::prompts::notice(
                    title,
                    trf("accounts.twitch_device.success", &[("who", who), ("name", &name)]),
                );
            }
            Ok(None) => {}
            Err(error) => super::prompts::notice(
                title,
                trf("accounts.twitch_device.failed", &[("error", &error.to_string())]),
            ),
        }
        crate::host::prompts_changed();
        crate::host::changed();
    });
    let _ = handle_tx.send(task.abort_handle());
}

// The channel read

/// The channel finder a frontend opens for the Channel button: a search box (results come from
/// `StreamerzSearchChannels`), the channels that match with their picture, followers and whether they are
/// live, and "Use my own channel". The pick is applied with `<platform>.set_channel` (the handle, or what
/// was typed: a link or an @name) or `<platform>.own_channel`.
fn finder(engine: &Rc<Engine>, p: P) -> Value {
    let searchable = p == P::TikTok || crate::search::can(p.slug());
    let note = if searchable {
        String::new()
    } else {
        trf("find.no_search", &[("platform", p.name())])
    };
    json!({"finder": {
        "platform": p.slug(), "title": trf("find.title", &[("platform", p.name())]),
        "placeholder": tr("find.placeholder"), "searchable": searchable, "note": note,
        "typed": typed_channel(engine, p, &engine.config()),
        "labels": {"channel": tr("find.channel"), "followers": tr("find.followers"), "live": tr("find.live"),
            "empty": tr("find.empty"), "searching": tr("find.searching"), "none": tr("find.none"),
            "own": tr("find.own"), "ok": tr("dialogs.ok"), "cancel": tr("dialogs.cancel")},
    }})
}

thread_local! {
    // A newer pick replaces the earlier prompt for the same platform.
    static CHANNEL_CHANGES: std::cell::RefCell<[Option<tokio::task::JoinHandle<()>>; ALL.len()]> =
        const { std::cell::RefCell::new([const { None }; ALL.len()]) };
}

/// Read the channel picked in the finder (`None`: the account's own). Only Twitch reads its account's
/// channel from an empty one; Kick and YouTube need the channel written (the account's username or
/// channel id), and TikTok's is the browser account's.
fn choose_channel(engine: &Rc<Engine>, p: P, picked: Option<&str>) -> Result<Value, String> {
    let own = |name: Option<String>| {
        name.filter(|name| !name.trim().is_empty())
            .ok_or_else(|| trf("find.login_first", &[("platform", p.name())]))
    };
    let channel = match picked.map(str::trim) {
        Some(picked) => picked.to_owned(),
        None => match p {
            P::TikTok => {
                let user = engine.tiktok_bridge.user();
                if user.is_empty() {
                    return Err(tr("find.tiktok_login").into());
                }
                user
            }
            P::Kick => own(engine.config().kick.broadcaster.as_ref().map(|a| a.username.clone()))?,
            P::YouTube => own(engine
                .config()
                .youtube
                .broadcaster
                .as_ref()
                .map(|a| a.channel_id.clone()))?,
            P::Twitch => String::new(),
        },
    };
    let index = p as usize;
    let previous = CHANNEL_CHANGES.with_borrow_mut(|changes| changes[index].take());
    if let Some(task) = &previous {
        task.abort();
    }
    let engine = engine.clone();
    let task = tokio::task::spawn_local(async move {
        // Let the previous task drop its prompt before showing a new one.
        if let Some(previous) = previous {
            let _ = previous.await;
        }
        set_channel(&engine, p, &channel, None).await;
        CHANNEL_CHANGES.with_borrow_mut(|changes| drop(changes[index].take()));
        crate::host::prompts_changed();
        crate::host::changed();
    });
    CHANNEL_CHANGES.with_borrow_mut(|changes| changes[index] = Some(task));
    Ok(json!({"accepted": true}))
}

/// Read `raw` as the platform's channel. When there was another one with saved people, `leftover` (or
/// the person, asked) decides what happens to them; the new one is read at once if the old was.
async fn set_channel(engine: &Rc<Engine>, p: P, raw: &str, leftover: Option<Leftover>) {
    let slug = p.slug();
    let before = p.channel(&engine.config()).to_owned();
    let channel = p.clean_channel(raw);
    if before == channel {
        return;
    }
    let old = engine.broadcaster(slug);
    let saved = engine.community_of(slug, &old);
    let what = match leftover {
        Some(what) => what,
        None if saved == 0 => Leftover::Keep,
        None => {
            let options = vec![
                super::prompts::Choice {
                    id: "keep".into(),
                    label: tr("room.keep").into(),
                },
                super::prompts::Choice {
                    id: "move".into(),
                    label: tr("room.move").into(),
                },
                super::prompts::Choice {
                    id: "delete".into(),
                    label: tr("room.delete").into(),
                },
            ];
            let question = trf(
                "room.ask",
                &[("platform", p.name()), ("channel", &old), ("count", &saved.to_string())],
            );
            match super::prompts::choice(question, options).await {
                Ok(Some(id)) if id == "move" => Leftover::Move,
                Ok(Some(id)) if id == "delete" => Leftover::Delete,
                _ => Leftover::Keep,
            }
        }
    };
    // Keep incoming chat in the old room while the prompt is visible. Another settings operation
    // can still change that room while we wait, so discard the now-stale answer in that case.
    if p.channel(&engine.config()) != before || engine.broadcaster(slug) != old {
        return;
    }
    engine.change(|config| p.save_channel(config, channel));
    crate::emotes::load_local(&engine.config());
    engine.channel_changed(slug, &old, what);
    let (on, standby, _) = states(engine);
    let index = p as usize;
    if on[index] || standby[index] {
        p.connect(engine, false);
        if can_connect(engine, p, &engine.config()) {
            p.connect(engine, true);
        } else {
            super::status::clear_failure(slug);
        }
    }
}

// TikTok sending

fn sending(engine: &Rc<Engine>, action: &str) -> Result<Value, String> {
    let accepted = Ok(json!({"accepted": true}));
    let bridge = &engine.tiktok_bridge;
    match action {
        "copy_path" => {
            crate::tiktok_bridge::install(engine)?;
            accepted
        }
        "retry" => {
            if bridge.is_connected() && bridge.login_required() {
                tiktok_login(engine);
            } else {
                crate::tiktok_bridge::retry(engine)?;
            }
            accepted
        }
        "remove" => {
            let engine = engine.clone();
            tokio::task::spawn_local(async move {
                let yes = crate::host::confirm(
                    tr("accounts.tiktok_sending.remove_confirm").into(),
                    tr("dialogs.cancel"),
                    tr("btn.remove_streamerz"),
                );
                if yes.await.unwrap_or(false) {
                    crate::tiktok_bridge::remove(&engine);
                    crate::host::changed();
                }
            });
            accepted
        }
        "toggle_advanced" => {
            let curr = ADVANCED_SETUP.load(std::sync::atomic::Ordering::Relaxed);
            ADVANCED_SETUP.store(!curr, std::sync::atomic::Ordering::Relaxed);
            crate::host::changed();
            accepted
        }
        action if action.starts_with("manual_setup:") => {
            let index: usize = action
                .strip_prefix("manual_setup:")
                .and_then(|index| index.parse().ok())
                .ok_or_else(|| format!("tiktok_sending has no action {action}"))?;
            let browsers = crate::browsers::installed();
            let b = browsers.get(index).ok_or("no such browser")?;
            let mut folder = crate::tiktok_bridge::install(engine)?;
            let setup = if b.is_firefox_based() {
                // Firefox loads a folder only as a temporary add-on, with its own manifest.
                folder = crate::tiktok_bridge::write_firefox_files(&engine.config())?;
                crate::tiktok_bridge::Setup::FirefoxTemporary
            } else {
                crate::tiktok_bridge::Setup::Chromium { store: b.store_url() }
            };
            let page = crate::tiktok_bridge::write_setup_page(b.name, b.extensions_page, &folder, &setup)?;
            b.open_setup(&page, &crate::tiktok_bridge::pairing(&engine.config()))
                .map_err(|error| {
                    trf(
                        "accounts.tiktok_sending.cant_open",
                        &[("browser", b.name), ("error", &error.to_string())],
                    )
                })?;
            if !bridge.is_connected() {
                engine.change(|c| c.tiktok.bridge_browser = b.name.to_owned());
            }
            if let Ok(mut picked) = PICKED.lock() {
                *picked = Some(b.name.to_owned());
            }
            crate::host::changed();
            accepted
        }
        _ => {
            let index: usize = action
                .strip_prefix("setup:")
                .and_then(|index| index.parse().ok())
                .ok_or_else(|| format!("tiktok_sending has no action {action}"))?;
            let browsers = crate::browsers::installed();
            let b = browsers.get(index).ok_or("no such browser")?;
            if bridge.is_connected() && bridge.login_required() {
                tiktok_login(engine);
                return accepted;
            }
            let cant_open = |error: std::io::Error| {
                trf(
                    "accounts.tiktok_sending.cant_open",
                    &[("browser", b.name), ("error", &error.to_string())],
                )
            };
            if bridge.is_connected() {
                b.command("https://www.tiktok.com/live/history/center")
                    .spawn()
                    .map_err(cant_open)?;
            } else if b.is_firefox_based() {
                // Firefox: the signed add-on of exactly this version, downloaded, then opened next to
                // the setup page (Firefox asks to add it, and the extension pairs from that page).
                let folder = crate::tiktok_bridge::install(engine)?;
                if downloading().is_some() {
                    return accepted;
                }
                if let Ok(mut d) = DOWNLOADING.lock() {
                    *d = Some(b.name.to_owned());
                }
                let (engine, b) = (engine.clone(), b.clone());
                tokio::task::spawn_local(async move {
                    let got = crate::tiktok_bridge::firefox_xpi().await;
                    if let Ok(mut d) = DOWNLOADING.lock() {
                        *d = None;
                    }
                    crate::host::changed();
                    let opened = got.and_then(|addon| {
                        let setup = crate::tiktok_bridge::Setup::Firefox { addon: &addon };
                        let page = crate::tiktok_bridge::write_setup_page(b.name, b.extensions_page, &folder, &setup)?;
                        b.open_setup_with_addon(&page, &crate::tiktok_bridge::pairing(&engine.config()), &addon)
                            .map_err(|error| {
                                trf(
                                    "accounts.tiktok_sending.cant_open",
                                    &[("browser", b.name), ("error", &error.to_string())],
                                )
                            })
                    });
                    if let Err(error) = opened {
                        crate::warn(format!("TikTok extension: {error}"));
                        let _ = crate::host::confirm(error, tr("dialogs.ok"), "").await;
                    }
                });
            } else {
                // Not connected yet (not installed, or installed but never paired): the setup page, with
                // the pairing in its address. It also offers the store and the steps to load the copy on
                // disk; the extension closes it once it connects.
                let folder = crate::tiktok_bridge::install(engine)?;
                let setup = crate::tiktok_bridge::Setup::Chromium { store: b.store_url() };
                let page = crate::tiktok_bridge::write_setup_page(b.name, b.extensions_page, &folder, &setup)?;
                b.open_setup(&page, &crate::tiktok_bridge::pairing(&engine.config()))
                    .map_err(cant_open)?;
            }
            if !bridge.is_connected() {
                engine.change(|c| c.tiktok.bridge_browser = b.name.to_owned());
            }
            if let Ok(mut picked) = PICKED.lock() {
                *picked = Some(b.name.to_owned());
            }
            crate::host::changed();
            accepted
        }
    }
}

fn tiktok_login(engine: &Rc<Engine>) {
    let engine = engine.clone();
    tokio::task::spawn_local(async move {
        if let Err(error) = engine.tiktok_bridge.login().await {
            crate::warn(format!("TikTok: {error}"));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn account_names_match_without_case_spaces_or_at() {
        assert!(same_account("@Ana Bia", "anabia") && same_account(" Ana ", "@ana"));
        assert!(!same_account("", "") && !same_account("ana", "bia"));
    }

    fn engine() -> Rc<Engine> {
        crate::engine::tests::engine(json!({"actions": []}))
    }

    #[test]
    fn selected_workspaces_and_legacy_accounts_are_available_over_the_same_request() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let e = engine();
            let request = |view: Value| {
                crate::servers::answer(
                    &e,
                    &json!({"request":"StreamerzCoreView","domain":"accounts","view":view,"peek":true}),
                    true,
                )
                .unwrap()
            };
            let legacy = request(Value::Null);
            assert!(legacy["tabs"].is_null());
            assert!(legacy["sections"].as_array().unwrap().len() >= 5);
            let tabs = ["twitch", "youtube", "kick", "tiktok", "cloud"];
            for tab in tabs {
                let model = request(json!({"tab":tab}));
                assert_eq!(model["tabs"]["selected"], tab);
                for (i, id) in tabs.iter().enumerate() {
                    let option = &model["tabs"]["options"][i];
                    assert_eq!(option["id"], *id);
                    assert!(option["state"]["health"].is_string());
                }
                let parts = &model["sections"];
                assert_eq!(parts[0]["kind"], "connection");
                assert_eq!(parts[0]["id"], format!("{tab}.connection"));
                if tab == "cloud" {
                    assert_eq!(parts[1]["id"], "cloud.backups");
                    assert_eq!(parts[2]["id"], "cloud.packs");
                } else {
                    for i in 1..=2 {
                        assert_eq!(parts[i]["kind"], "identity");
                        assert_eq!(parts[i]["card"], true);
                    }
                    if tab == "tiktok" {
                        assert_eq!(parts[2]["buttons"][0]["dialog"], "tiktok_sending");
                    } else {
                        assert_eq!(parts[3]["kind"], "channel");
                    }
                }
            }
            assert_eq!(request(json!({"tab":"bogus"}))["tabs"]["selected"], "twitch");
            let banner = lock_banner("locked");
            assert_eq!(banner["buttons"][0]["id"], "unlock");
            assert_eq!(banner["state"]["health"], "locked");
            assert!(banner["note"].as_str().unwrap().contains("locked"));
        });
    }

    fn rows(model: &Value) -> Vec<Value> {
        model["sections"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|section| section["rows"].as_array().unwrap().clone())
            .collect()
    }

    /// Accounts offers the extra Twitch permissions only while the login lacks one of them.
    #[test]
    fn more_permissions_show_only_while_some_are_missing() {
        let mut config = crate::Config::default();
        assert!(more_permissions_row(&config).is_none(), "no login, nothing to offer");
        config.twitch.broadcaster = Some(crate::twitch::TwitchAccount::default());
        let row = more_permissions_row(&config).unwrap();
        assert_eq!(row["control"]["buttons"][0]["id"], "twitch.more_permissions", "{row}");
        let account = config.twitch.broadcaster.as_mut().unwrap();
        account.token.scope = crate::engine::TWITCH_EXTRA_SCOPES
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert!(more_permissions_row(&config).is_none());
    }

    #[test]
    fn setup_steps_speak_of_the_browser_the_extension_is_in() {
        use crate::browsers::{Browser, BrowserEngine};
        let browser = |name: &'static str, engine| Browser {
            name,
            engine,
            exe: "/x".into(),
            data: "/x".into(),
            extensions_page: "about:addons",
        };
        let (zen, chrome) = (
            browser("Zen Browser", BrowserEngine::Firefox),
            browser("Chromium", BrowserEngine::Chromium),
        );
        let all = [zen.clone(), chrome.clone()];
        assert!(steps_for_firefox(None, &all, Some(&zen)));
        assert!(!steps_for_firefox(None, &all, Some(&chrome)));
        assert!(!steps_for_firefox(None, &all, None));
        assert!(steps_for_firefox(Some("Zen Browser"), &all, Some(&chrome)));
        assert!(!steps_for_firefox(Some("Chromium"), &all, Some(&zen)));
    }

    #[test]
    fn pictures_are_looked_up_again_when_missing_old_or_expiring_and_not_too_often() {
        let now = 1_800_000_000;
        let signed = |at: u64| format!("https://p16.tiktokcdn.com/a.jpeg?dr=1&x-expires={at}&x-signature=z");
        assert!(stale("", now, now), "a lookup that found nothing is tried again");
        assert!(!stale("https://x/a.png", now - 60, now));
        assert!(stale("https://x/a.png", now - 25 * 3600, now), "a day old");
        assert!(!stale(&signed(now + 2 * 86400), now - 60, now));
        assert!(stale(&signed(now + 60), now - 60, now), "it stops working in a minute");
        assert!(may_look("test:accounts:retry", now));
        assert!(!may_look("test:accounts:retry", now + 5));
        assert!(may_look("test:accounts:retry", now + RETRY));
    }

    #[test]
    fn a_platform_heads_its_section_with_its_state_and_an_account_row_may_carry_a_picture() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let engine = engine();
            engine.change(|config| {
                config.kick.broadcaster = Some(crate::kick::KickAccount {
                    username: "Ana".into(),
                    ..Default::default()
                })
            });
            let model = read(&engine, "accounts").unwrap();
            let sections = model["sections"].as_array().unwrap();
            assert!(sections
                .iter()
                .filter(|section| section["brand"].is_string())
                .all(|section| section["inline"] == true));
            // No saved address and no network answer yet: the row names the account and has no picture.
            let kick = sections.iter().find(|section| section["brand"] == "kick").unwrap();
            let account = kick["rows"]
                .as_array()
                .unwrap()
                .iter()
                .find(|row| row["value"].as_str().unwrap_or_default().starts_with("Ana"))
                .unwrap();
            assert!(account["picture"].is_null());
            // A saved account with no token left is a login that ran out, and says so.
            assert_eq!(account["value"], format!("Ana ({})", tr("accounts.note.login_expired")));
        });
    }

    #[test]
    fn every_platform_reads_without_credentials_and_offers_login_when_logged_out() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let engine = engine();
            let model = read(&engine, "accounts").unwrap();
            let sections = model["sections"].as_array().unwrap();
            let brands: Vec<_> = sections.iter().filter_map(|s| s["brand"].as_str()).collect();
            assert!(brands.starts_with(&["twitch", "youtube", "kick", "tiktok"]));
            let all = rows(&model);
            let ids: Vec<_> = all
                .iter()
                .flat_map(|row| row["control"]["buttons"].as_array().cloned().unwrap_or_default())
                .filter_map(|button| button["id"].as_str().map(str::to_owned))
                .collect();
            for id in [
                "twitch.login",
                "twitch.channel",
                "kick.login",
                "tiktok.channel",
                "tiktok.sending",
            ] {
                assert!(ids.contains(&id.to_owned()), "{id} in {ids:?}");
            }
            assert!(!ids.contains(&"twitch.connect".to_owned()));
            assert!(!ids.contains(&"twitch.bot_login".to_owned()));
            assert!(act(&engine, "accounts", "twitch.connect", "").is_err());
            assert!(
                !ids.contains(&"tiktok.login".to_owned()),
                "TikTok logs in through its browser account"
            );
            engine.change(|config| {
                let mut account = crate::twitch::TwitchAccount {
                    display_name: "Ana".into(),
                    login: "ana".into(),
                    ..Default::default()
                };
                account.token.access_token = "secret-access".into();
                account.token.refresh_token = "secret-refresh".into();
                config.twitch.broadcaster = Some(account);
                config.kick.client_secret = "kick-secret".into();
            });
            let model = read(&engine, "accounts").unwrap();
            let text = model.to_string();
            assert!(
                !text.contains("secret-access") && !text.contains("secret-refresh") && !text.contains("kick-secret")
            );
            let all = rows(&model);
            let account = all.iter().find(|row| row["key"] == "twitch.account").unwrap();
            // The name, with what it needs said beside it (this login lacks scopes).
            assert_eq!(
                account["value"],
                format!("Ana ({})", tr("accounts.note.new_permissions"))
            );
            assert!(account["about"].is_null());
            assert_eq!(account["control"]["buttons"][0]["id"], "twitch.logout");
            // The channel box is empty on the account's own channel.
            let channel = all.iter().find(|row| row["key"] == "twitch.channel").unwrap();
            assert_eq!(channel["value"], tr("accounts.channel_placeholder"));
        });
    }

    #[test]
    fn logging_out_forgets_the_account_and_the_bot_independently() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let engine = engine();
            engine.change(|config| {
                let mut account = crate::kick::KickAccount {
                    username: "Ana".into(),
                    ..Default::default()
                };
                account.token.access_token = "token".into();
                config.kick.broadcaster = Some(account.clone());
                config.kick.bot = Some(account);
            });
            act(&engine, "accounts", "kick.bot_logout", "").unwrap();
            assert!(engine.config().kick.bot.is_none() && engine.config().kick.broadcaster.is_some());
            act(&engine, "accounts", "kick.logout", "").unwrap();
            assert!(engine.config().kick.broadcaster.is_none());
            assert!(act(&engine, "accounts", "nothing", "").is_err());
            assert!(act(&engine, "accounts", "orkut.login", "").is_err());
            assert!(act(&engine, "accounts", "kick.dance", "").is_err());
        });
    }

    #[test]
    fn the_channel_is_cleaned_changed_once_and_its_leftover_people_are_kept() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let engine = engine();
            set_channel(&engine, P::Twitch, "https://www.twitch.tv/Umanana/", None).await;
            assert_eq!(engine.config().twitch.channel, "umanana");
            // The same channel again changes nothing and asks nothing.
            set_channel(&engine, P::Twitch, "@Umanana", None).await;
            assert_eq!(engine.config().twitch.channel, "umanana");
            set_channel(&engine, P::Twitch, "", Some(Leftover::Keep)).await;
            assert_eq!(engine.config().twitch.channel, "");
            engine.change(|config| {
                let account = crate::kick::KickAccount {
                    username: "Ana".into(),
                    ..Default::default()
                };
                config.kick.broadcaster = Some(account);
                config.kick.channel = "ana".into();
            });
            let model = read(&engine, "accounts").unwrap();
            let channel = rows(&model)
                .into_iter()
                .find(|row| row["key"] == "kick.channel")
                .unwrap();
            assert_eq!(channel["value"], tr("accounts.channel_placeholder"));
            // "Your own channel" says it all: no note beside it.
            assert!(channel["about"].is_null());
            set_channel(&engine, P::Kick, "Bia", None).await;
            let model = read(&engine, "accounts").unwrap();
            let channel = rows(&model)
                .into_iter()
                .find(|row| row["key"] == "kick.channel")
                .unwrap();
            assert_eq!(channel["value"], "Bia");
            // TikTok's own channel is the browser account's, and says so like the others.
            engine.tiktok_bridge.test_account("pedro", "1");
            engine.change(|config| config.tiktok.channel = "@Pedro".into());
            let model = read(&engine, "accounts").unwrap();
            let channel = rows(&model)
                .into_iter()
                .find(|row| row["key"] == "tiktok.channel")
                .unwrap();
            assert_eq!(channel["value"], tr("accounts.channel_placeholder"));
            engine.change(|config| config.tiktok.channel = "bia".into());
            let model = read(&engine, "accounts").unwrap();
            let channel = rows(&model)
                .into_iter()
                .find(|row| row["key"] == "tiktok.channel")
                .unwrap();
            assert_eq!(channel["value"], "bia");
        });
    }

    #[test]
    fn chat_stays_in_the_old_channel_until_the_latest_pick_is_answered() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let engine = engine();
            engine.change(|config| config.twitch.channel = "old".into());

            let receive_chat = |user: &str| {
                engine.chat(&crate::commands::Chat {
                    platform: "twitch".into(),
                    user_id: user.into(),
                    user: user.into(),
                    text: "hello".into(),
                    ..Default::default()
                });
            };
            let next_prompt = |after: u64| async move {
                tokio::time::timeout(std::time::Duration::from_secs(2), async move {
                    loop {
                        let prompts = super::super::prompts::list();
                        if let Some(prompt) = prompts.iter().find(|prompt| {
                            prompt.id > after
                                && matches!(
                                    &prompt.content,
                                    super::super::prompts::Content::Choice { options, .. }
                                        if options.iter().any(|option| option.id == "move")
                                )
                        }) {
                            return prompt.id;
                        }
                        tokio::task::yield_now().await;
                    }
                })
                .await
                .expect("channel change prompt")
            };
            receive_chat("before");
            let last = super::super::prompts::list().last().map_or(0, |prompt| prompt.id);
            act(&engine, "accounts", "twitch.set_channel", "first").unwrap();
            let first = next_prompt(last).await;
            receive_chat("during");
            assert_eq!(engine.broadcaster("twitch"), "old");
            assert_eq!(engine.community_of("twitch", "old"), 2);
            assert_eq!(engine.community_of("twitch", "first"), 0);

            act(&engine, "accounts", "twitch.set_channel", "latest").unwrap();
            let latest = next_prompt(first).await;
            assert!(super::super::prompts::answer(first, json!("delete")).is_err());
            receive_chat("last");
            // Cancel keeps the old people apart while still reading the new channel.
            super::super::prompts::answer(latest, Value::Null).unwrap();
            tokio::time::timeout(std::time::Duration::from_secs(2), async {
                while engine.broadcaster("twitch") == "old" {
                    tokio::task::yield_now().await;
                }
            })
            .await
            .expect("channel change applied");
            assert_eq!(engine.broadcaster("twitch"), "latest");
            assert_eq!(engine.community_of("twitch", "old"), 3);
            assert_eq!(engine.community_of("twitch", "first"), 0);
            assert_eq!(engine.community_of("twitch", "latest"), 0);
        });
    }

    #[test]
    fn settings_forms_hold_only_the_rare_settings_and_autostart_is_a_switch_on_the_card() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let engine = engine();
            for kind in ["account_twitch", "account_youtube", "account_kick", "account_tiktok"] {
                let form = external_form(&engine, kind).unwrap().unwrap();
                assert_eq!(form["json"], false, "no Edit JSON for a few plain fields");
                let fields = form["fields"].as_array().unwrap();
                assert_eq!(
                    fields.len(),
                    external_fields(kind).unwrap().len() + if kind == "account_kick" { 2 } else { 0 }
                );
                assert!(fields
                    .iter()
                    .all(|field| field["key"] != "autoConnect"
                        && !field["label"].as_str().unwrap().starts_with("accounts.")));
            }
            // TikTok's: the wait between messages sent (2 s), and the extra ways to read a live (through
            // the extension on, the hidden browser off).
            let tiktok = external_form(&engine, "account_tiktok").unwrap().unwrap();
            assert_eq!(tiktok["fields"][0]["value"], "2000");
            assert_eq!(tiktok["fields"][1]["value"], true);
            assert_eq!(tiktok["fields"][2]["value"], false);
            assert_eq!(tiktok["fields"][3]["value"], true);
            let save = |item: Value| save_external(&engine, "account_tiktok", item.as_object().unwrap().clone());
            save(json!({"sendGap": 3500, "extensionFeed": false, "browserFeed": true, "browserReopen": false}));
            let config = engine.config().tiktok.clone();
            assert!(config.extension_feed_off && config.browser_feed && config.browser_reopen_off);
            assert_eq!(config.send_gap(), std::time::Duration::from_millis(3500));
            // Faster than half a second is too fast; the default is kept as no setting at all.
            save(json!({"sendGap": "10"}));
            assert_eq!(engine.config().tiktok.send_gap_ms, Some(500));
            save(json!({"sendGap": 2000}));
            assert_eq!(engine.config().tiktok.send_gap_ms, None);
            assert!(external_form(&engine, "account_orkut").is_none());
            engine.change(|config| config.kick.channel = "example".into());
            let model = read(&engine, "accounts").unwrap();
            let gears = model["sections"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|section| {
                    section["rows"][0]["control"]["buttons"]
                        .as_array()
                        .is_some_and(|buttons| buttons.iter().any(|button| button["icon_only"] == true))
                })
                .count();
            assert_eq!(gears, 4);
            // Autostart is on by default, and its switch turns it off.
            let autostart = rows(&model)
                .into_iter()
                .find(|row| row["key"] == "kick.autostart")
                .unwrap();
            assert_eq!(autostart["control"]["value"], true);
            crate::core::sections::set(&engine, "accounts", "kick.autostart", &json!(false)).unwrap();
            assert!(engine.config().kick.manual_connect);
            assert!(crate::core::sections::set(&engine, "accounts", "orkut.autostart", &json!(false)).is_err());
            let item = json!({"id": "", "videoId": " https://youtu.be/abcdefghijk ", "clientId": " id ", "clientSecret": "shh"});
            save_external(&engine, "account_youtube", item.as_object().unwrap().clone())
                .unwrap()
                .unwrap();
            let config = engine.config();
            assert!(config.youtube.client_id == "id" && config.youtube.client_secret == "shh");
            assert!(!config.youtube.manual_connect, "the form leaves autostart alone");
            assert_eq!(config.youtube.video_id, "abcdefghijk");
            drop(config);
            let item = json!({"id": "", "subCounterRollover": 50});
            save_external(&engine, "account_twitch", item.as_object().unwrap().clone())
                .unwrap()
                .unwrap();
            assert_eq!(engine.config().twitch.sub_counter_rollover, 50);
            let form = external_form(&engine, "account_twitch").unwrap().unwrap();
            assert_eq!(form["fields"][0]["value"], "50");
        });
    }

    #[test]
    fn retrying_a_connection_validates_its_key() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let engine = engine();
            assert!(act(&engine, "connections", "retry", "nothing").is_err());
            assert!(act(&engine, "connections", "retry", "obs:missing").is_err());
            assert!(act(&engine, "connections", "explode", "kick").is_err());
            assert!(act(&engine, "connections", "retry", "streamelements").is_ok());
        });
    }

    #[test]
    fn the_tiktok_dialog_lists_steps_and_only_enables_what_can_work() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let engine = engine();
            let model = read(&engine, "tiktok_sending").unwrap();
            let sections = model["sections"].as_array().unwrap();
            assert_eq!(sections[0]["title"], tr("accounts.tiktok_sending.title"));
            let last = sections.last().unwrap()["rows"][0]["control"]["buttons"].clone();
            let enabled =
                |id: &str| last.as_array().unwrap().iter().find(|b| b["id"] == id).unwrap()["enabled"].clone();
            assert_eq!(enabled("remove"), false, "nothing to remove before it is set up");
            assert_eq!(enabled("retry"), false, "nothing to retry while the extension is away");
            assert!(act(&engine, "tiktok_sending", "setup:999", "").is_err());
            assert!(act(&engine, "tiktok_sending", "nonsense", "").is_err());
            assert!(act(&engine, "tiktok_sending", "toggle_advanced", "").is_ok());
            let advanced_model = read(&engine, "tiktok_sending").unwrap();
            assert_eq!(advanced_model["sections"].as_array().unwrap().len(), 4);
            assert!(act(&engine, "tiktok_sending", "toggle_advanced", "").is_ok());
            let simple_model = read(&engine, "tiktok_sending").unwrap();
            assert_eq!(simple_model["sections"].as_array().unwrap().len(), 3);
            assert!(
                !model.to_string().contains(&engine.config().tiktok.bridge_token)
                    || engine.config().tiktok.bridge_token.is_empty()
            );
        });
    }

    #[test]
    fn a_login_that_ran_out_asks_in_a_dialog() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let engine = engine();
            let before = super::super::prompts::list().len();
            ask_relogin(&engine, "Kick", true);
            let prompts = super::super::prompts::list();
            assert_eq!(prompts.len(), before + 1);
            let asked = serde_json::to_string(&prompts.last().unwrap().content).unwrap();
            assert!(asked.contains("Kick") && asked.contains(tr("relogin.now")), "{asked}");
            // "Later" closes it and nothing else happens.
            super::super::prompts::answer(prompts.last().unwrap().id, json!(false)).unwrap();
            tokio::task::yield_now().await;
            assert_eq!(super::super::prompts::list().len(), before);
            // A platform it doesn't know asks nothing.
            ask_relogin(&engine, "Nowhere", false);
            assert_eq!(super::super::prompts::list().len(), before);
        });
    }

    #[test]
    fn saved_logins_are_checked_at_start_whether_or_not_they_connect() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            // No desktop popups from a test.
            crate::notify::configure(crate::notify::Settings {
                login: false,
                ..Default::default()
            });
            let engine = engine();
            let asked = || {
                crate::host::RELOGINS
                    .lock()
                    .map(|mut queue| std::mem::take(&mut *queue))
                    .unwrap()
            };
            let forget = || {
                for p in ALL {
                    for bot in [false, true] {
                        crate::host::relogin_done(p.name(), bot);
                    }
                }
            };
            forget();
            asked();
            engine.change(|c| {
                // Twitch: a working token with every permission; Kick: its token is gone.
                c.twitch.broadcaster = Some(crate::twitch::TwitchAccount {
                    display_name: "Ana".into(),
                    token: crate::twitch::TwitchToken {
                        access_token: "a".into(),
                        scope: crate::twitch::BROADCASTER_SCOPES
                            .iter()
                            .map(|s| s.to_string())
                            .collect(),
                        ..Default::default()
                    },
                    ..Default::default()
                });
                c.twitch.manual_connect = true;
                c.kick.broadcaster = Some(crate::kick::KickAccount {
                    username: "Ana".into(),
                    ..Default::default()
                });
            });
            check_logins(&engine, false);
            assert_eq!(asked(), vec![("Kick", false)], "asked though Kick never connected");
            // Asked once: the next check doesn't ask again until it's done.
            check_logins(&engine, false);
            assert!(asked().is_empty());
            // Permissions Streamerz now needs are asked for as such.
            engine.change(|c| c.twitch.broadcaster.as_mut().unwrap().token.scope.clear());
            check_logins(&engine, false);
            assert_eq!(asked(), vec![("Twitch", false)]);
            let before = super::super::prompts::list().len();
            ask_relogin(&engine, "Twitch", false);
            let prompt = serde_json::to_string(&super::super::prompts::list().last().unwrap().content).unwrap();
            assert!(
                prompt.contains(&trf("relogin.ask_permissions", &[("platform", "Twitch")])),
                "{prompt}"
            );
            let id = super::super::prompts::list().last().unwrap().id;
            super::super::prompts::answer(id, json!(false)).unwrap();
            tokio::task::yield_now().await;
            assert_eq!(super::super::prompts::list().len(), before);
            forget();
            crate::notify::configure(crate::notify::Settings::default());
        });
    }

    #[test]
    fn a_store_copy_before_pairing_by_link_is_told_apart() {
        assert!(older("1.2.0", "1.3.0"));
        assert!(older("1.2", "1.3.0"));
        assert!(!older("1.3.0", "1.3.0"));
        assert!(!older("1.10.0", "1.3.0"));
    }

    #[test]
    fn the_channel_button_opens_the_finder_and_a_pick_is_read() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let engine = engine();
            let before = super::super::prompts::list().len();
            // The button answers with the finder (nothing asked through prompts).
            let finder = act(&engine, "accounts", "kick.channel", "").unwrap();
            assert_eq!(finder["finder"]["platform"], "kick");
            assert_eq!(finder["finder"]["searchable"], true);
            assert!(!finder["finder"]["labels"]["own"].as_str().unwrap().is_empty());
            assert_eq!(super::super::prompts::list().len(), before);
            // YouTube can't be searched: the finder says to paste a link or an @name.
            let youtube = act(&engine, "accounts", "youtube.channel", "").unwrap();
            assert_eq!(youtube["finder"]["searchable"], crate::search::can("youtube"));
            // A pick is read as the channel; "own" goes back to the account's own.
            act(&engine, "accounts", "kick.set_channel", "someone").unwrap();
            for _ in 0..5 {
                tokio::task::yield_now().await;
            }
            assert_eq!(engine.config().kick.channel, "someone");
            // Kick and YouTube need a channel to connect: "own" with no login says so and keeps it.
            assert_eq!(
                act(&engine, "accounts", "kick.own_channel", "").unwrap_err(),
                trf("find.login_first", &[("platform", "Kick")])
            );
            assert!(act(&engine, "accounts", "youtube.own_channel", "").is_err());
            assert_eq!(engine.config().kick.channel, "someone");
            // Logged in: "own" writes the account's channel, which reads as its own.
            engine.change(|c| {
                c.kick.broadcaster = Some(crate::kick::KickAccount {
                    user_id: 7,
                    username: "Mine".into(),
                    ..Default::default()
                });
                c.youtube.broadcaster = Some(crate::youtube::YouTubeAccount {
                    channel_id: "UCmine".into(),
                    name: "Me".into(),
                    ..Default::default()
                });
            });
            act(&engine, "accounts", "kick.own_channel", "").unwrap();
            act(&engine, "accounts", "youtube.own_channel", "").unwrap();
            for _ in 0..5 {
                tokio::task::yield_now().await;
            }
            assert_eq!(engine.config().kick.channel, "Mine");
            assert_eq!(engine.config().youtube.channel_id, "UCmine");
            assert_eq!(P::Kick.typed_channel(&engine.config()), "", "shown as your own channel");
            // Twitch reads its account's channel from an empty one.
            act(&engine, "accounts", "twitch.set_channel", "someone").unwrap();
            for _ in 0..5 {
                tokio::task::yield_now().await;
            }
            act(&engine, "accounts", "twitch.own_channel", "").unwrap();
            for _ in 0..5 {
                tokio::task::yield_now().await;
            }
            assert_eq!(engine.config().twitch.channel, "");
            // TikTok's own channel needs the browser account.
            assert!(act(&engine, "accounts", "tiktok.own_channel", "").is_err());
        });
    }

    #[test]
    fn the_page_dialogs_and_retry_are_reachable_through_the_mcp_requests() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let engine = engine();
            let ask = |request: Value| crate::servers::answer(&engine, &request, true).unwrap();
            assert_eq!(
                ask(json!({"request":"StreamerzCoreView","domain":"accounts"}))["status"],
                "ok"
            );
            assert_eq!(
                ask(json!({"request":"StreamerzCoreView","domain":"tiktok_sending"}))["status"],
                "ok"
            );
            assert_eq!(
                ask(json!({"request":"StreamerzCoreAction","domain":"accounts","action":"twitch.disconnect"}))
                    ["status"],
                "ok"
            );
            assert_eq!(
                ask(
                    json!({"request":"StreamerzCoreAction","domain":"connections","action":"retry","itemId":"nothing"})
                )["status"],
                "error"
            );
            let form = ask(json!({"request":"StreamerzEntityForm","kind":"account_kick"}));
            assert_eq!(form["status"], "ok");
            assert!(form["fields"]
                .as_array()
                .unwrap()
                .iter()
                .any(|f| f["press"]["request"] == json!({"request":"StreamerzKickFollows","op":"sign_in"})));
            assert!(form["fields"]
                .as_array()
                .unwrap()
                .iter()
                .any(|f| f["press"]["request"] == json!({"request":"StreamerzKickFollows","op":"test_relay"})));
            let saved = ask(
                json!({"request":"StreamerzEditEntity","kind":"account_kick","changes":[{"field":0,"value":"abc"}]}),
            );
            assert_eq!(saved["status"], "ok");
            assert_eq!(engine.config().kick.client_id, "abc");
            let saved =
                ask(json!({"request":"StreamerzEditEntity","kind":"account_kick","changes":[{"field":2,"value":1}]}));
            assert_eq!(saved["status"], "ok");
            assert_eq!(
                engine.config().kick.follow_source(),
                crate::kick::follows::FollowSource::Session
            );
            let form = ask(json!({"request":"StreamerzEntityForm","kind":"account_kick"}));
            assert_eq!(
                form["fields"][2]["widget"]["options"][0],
                tr("accounts.kick_follows.auto")
            );
            let set =
                ask(json!({"request":"StreamerzCoreSetting","domain":"accounts","key":"kick.autostart","value":false}));
            assert_eq!(set["status"], "ok");
            assert!(engine.config().kick.manual_connect);
            let status = crate::core::status::summary(&engine);
            assert!(status["connections"]
                .as_array()
                .unwrap()
                .iter()
                .all(|c| c["key"].is_string()));
        });
    }

    #[test]
    fn an_own_twitch_app_is_used_everywhere_and_signs_the_old_logins_out() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let engine = engine();
            let account = crate::twitch::TwitchAccount {
                user_id: "1".into(),
                login: "me".into(),
                ..Default::default()
            };
            engine.change(|c| {
                c.twitch.broadcaster = Some(account.clone());
                c.twitch.bot = Some(account.clone());
            });
            assert_eq!(crate::twitch::client_id(), crate::twitch::CLIENT_ID);
            let ask = |request: Value| crate::servers::answer(&engine, &request, true).unwrap();
            let form = ask(json!({"request":"StreamerzEntityForm","kind":"account_twitch"}));
            let field = form["form"]["fields"]
                .as_array()
                .or(form["fields"].as_array())
                .unwrap()
                .iter()
                .position(|f| f["key"] == "clientId")
                .unwrap();
            // The rollover alone keeps the logins.
            let rollover = json!({"request":"StreamerzEditEntity","kind":"account_twitch",
                "changes":[{"field":0,"value":5}]});
            assert_eq!(ask(rollover)["status"], "ok");
            assert!(engine.config().twitch.broadcaster.is_some());
            let own = json!({"request":"StreamerzEditEntity","kind":"account_twitch",
                "changes":[{"field":field,"value":" myapp "}]});
            assert_eq!(ask(own)["status"], "ok");
            {
                let c = engine.config();
                assert_eq!(c.twitch.client_id, "myapp");
                assert!(c.twitch.broadcaster.is_none() && c.twitch.bot.is_none());
            }
            assert_eq!(crate::twitch::client_id(), "myapp");
            engine.change(|c| c.twitch.client_id.clear());
            assert_eq!(crate::twitch::client_id(), crate::twitch::CLIENT_ID);
        });
    }

    #[test]
    fn a_typed_channel_cannot_change_the_public_profile_lookups() {
        let query: Value = serde_json::from_str(&twitch_public_query("ana")).unwrap();
        assert_eq!(
            query["query"],
            "{ user(login: \"ana\") { displayName profileImageURL(width: 150) } }"
        );
        // A shared chat's channel is asked by its id.
        let query: Value = serde_json::from_str(&twitch_public_query("id:42")).unwrap();
        assert_eq!(
            query["query"],
            "{ user(id: \"42\") { displayName profileImageURL(width: 150) } }"
        );
        // A quote typed in the box stays inside the string the query asks for.
        let query: Value = serde_json::from_str(&twitch_public_query("a\") { id } x(login: \"b")).unwrap();
        let text = query["query"].as_str().unwrap();
        assert!(
            text.starts_with("{ user(login: \"a\\\") { id } x(login: \\\"b\") {"),
            "{text}"
        );
        assert_eq!(kick_channel_url("ana_1-x"), "https://kick.com/api/v2/channels/ana_1-x");
        assert_eq!(
            kick_channel_url("../users/me?x=1"),
            "https://kick.com/api/v2/channels/%2E%2E%2Fusers%2Fme%3Fx%3D1"
        );
        assert_eq!(kick_channel_url("é"), "https://kick.com/api/v2/channels/%C3%A9");
    }

    #[test]
    fn logging_out_revokes_only_a_token_that_is_there() {
        let mut c = crate::Config::default();
        // A login that ran out (or a locked keyring): forgotten, with no revoke request.
        c.twitch.broadcaster = Some(crate::twitch::TwitchAccount::default());
        c.youtube.bot = Some(crate::youtube::YouTubeAccount::default());
        c.kick.broadcaster = Some(crate::kick::KickAccount::default());
        assert_eq!(P::Twitch.logout(&mut c, false), None);
        assert_eq!(P::YouTube.logout(&mut c, true), None);
        assert_eq!(P::Kick.logout(&mut c, false), None);
        assert!(c.twitch.broadcaster.is_none() && c.youtube.bot.is_none() && c.kick.broadcaster.is_none());
        // Twitch revokes the access token, Google the refresh token (the whole grant).
        let mut twitch = crate::twitch::TwitchAccount::default();
        twitch.token.access_token = "a b".into();
        c.twitch.bot = Some(twitch);
        let url = P::Twitch.logout(&mut c, true).unwrap();
        assert!(
            url.starts_with("https://id.twitch.tv/oauth2/revoke?client_id="),
            "{url}"
        );
        assert!(url.ends_with("&token=a+b"), "{url}");
        assert!(c.twitch.bot.is_none());
        let mut youtube = crate::youtube::YouTubeAccount::default();
        youtube.token.access_token = "access".into();
        youtube.token.refresh_token = "refresh".into();
        c.youtube.broadcaster = Some(youtube);
        assert_eq!(
            P::YouTube.logout(&mut c, false).as_deref(),
            Some("https://oauth2.googleapis.com/revoke?token=refresh")
        );
        // Kick: the refresh token, said so, when the access token is gone.
        let mut kick = crate::kick::KickAccount::default();
        kick.token.refresh_token = "r".into();
        c.kick.bot = Some(kick);
        assert_eq!(
            P::Kick.logout(&mut c, true).as_deref(),
            Some("https://id.kick.com/oauth/revoke?token=r&token_hint_type=refresh_token")
        );
        assert_eq!(P::TikTok.logout(&mut c, false), None);
    }

    #[test]
    fn twitch_renews_its_two_logins_once() {
        let found = vec![(P::Twitch, false), (P::Kick, false), (P::Twitch, true), (P::Kick, true)];
        assert_eq!(renewals(found), [(P::Twitch, false), (P::Kick, false), (P::Kick, true)]);
        assert_eq!(renewals(vec![(P::Twitch, true)]), [(P::Twitch, true)]);
        assert!(renewals(Vec::new()).is_empty());
    }

    #[test]
    fn answered_relogin_questions_are_not_kept() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let engine = engine();
            let open = || ASKS.with_borrow(|asks| asks.len());
            let start = open();
            for _ in 0..3 {
                ask_relogin(&engine, "YouTube", false);
                let id = super::super::prompts::list().last().unwrap().id;
                super::super::prompts::answer(id, json!(false)).unwrap();
                tokio::task::yield_now().await;
            }
            // Each new question drops the ones already answered: one left, the last.
            assert!(open() <= start + 1, "{} kept", open());
            ask_relogin(&engine, "YouTube", false);
            login_saved(P::YouTube, false);
            assert!(ASKS.with_borrow(|asks| asks.iter().all(|(p, bot, _)| *p != P::YouTube || *bot)));
            tokio::task::yield_now().await;
        });
    }

    #[test]
    fn one_kept_picture_is_read_without_the_others() {
        let before = AVATARS.with_borrow(|kept| kept.clone());
        AVATARS.with_borrow_mut(|kept| *kept = Some(json!({"twitch:chan:ana": ["https://x/a.png", 5, "Ana"]})));
        assert_eq!(kept("twitch:chan:ana")[2], "Ana");
        assert!(kept("twitch:chan:bia").is_null());
        // A cache that isn't an object holds nothing.
        AVATARS.with_borrow_mut(|kept| *kept = Some(json!([1, 2])));
        assert!(kept("twitch:chan:ana").is_null());
        AVATARS.with_borrow_mut(|kept| *kept = before);
    }

    #[test]
    fn every_advanced_field_is_shown_and_saved_under_the_same_key() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let engine = engine();
            for p in [P::Twitch, P::YouTube, P::Kick] {
                let kind = format!("account_{}", p.slug());
                let fields = external_fields(&kind).unwrap();
                let mut item = advanced_item(&engine.config(), p);
                for (key, _, _) in fields {
                    assert!(item.get(*key).is_some(), "{kind} shows no {key}");
                    item[*key] = match *key {
                        "subCounterRollover" => json!(12),
                        "videoId" => json!("abcdefghijk"),
                        "follows" => json!(2),
                        "followsFallback" => json!(3),
                        "relayUrl" => json!("https://relay.example.com"),
                        "relayEvents" => json!(["follows", "kicks"]),
                        other => json!(format!("{other}-value")),
                    };
                }
                save_external(&engine, &kind, item.as_object().unwrap().clone())
                    .unwrap()
                    .unwrap();
                assert_eq!(advanced_item(&engine.config(), p), item, "{kind}");
                // And the form shows what was saved.
                let form = external_form(&engine, &kind).unwrap().unwrap();
                let shown: Vec<&str> = form["fields"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter(|field| field["widget"]["kind"] != "button")
                    .map(|field| field["key"].as_str().unwrap())
                    .collect();
                let keys: Vec<&str> = fields.iter().map(|(key, _, _)| *key).collect();
                assert_eq!(shown, keys);
            }
        });
    }

    #[test]
    fn kick_and_youtube_broadcaster_login_fills_empty_channels_only() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let engine = engine();
            // Bot login does not fill empty channels.
            save_kick_login(
                &engine,
                true,
                crate::kick::KickAccount {
                    username: "KickBot".into(),
                    ..Default::default()
                },
            );
            save_youtube_login(
                &engine,
                true,
                crate::youtube::YouTubeAccount {
                    channel_id: "UC-bot".into(),
                    name: "Bot".into(),
                    ..Default::default()
                },
            );
            assert!(engine.config().kick.channel.is_empty());
            assert!(engine.config().youtube.channel_id.is_empty());

            // Broadcaster login fills empty channels so Connect works immediately.
            save_kick_login(
                &engine,
                false,
                crate::kick::KickAccount {
                    username: "KickBroadcaster".into(),
                    ..Default::default()
                },
            );
            save_youtube_login(
                &engine,
                false,
                crate::youtube::YouTubeAccount {
                    channel_id: "UC-broadcaster".into(),
                    name: "Broadcaster".into(),
                    ..Default::default()
                },
            );
            assert_eq!(engine.config().kick.channel, "kickbroadcaster");
            assert_eq!(engine.config().youtube.channel_id, "UC-broadcaster");
            assert!(can_connect(&engine, P::Kick, &engine.config()));
            assert!(can_connect(&engine, P::YouTube, &engine.config()));

            // Existing non-empty channels are kept untouched.
            engine.change(|c| {
                c.kick.channel = "watched_kick".into();
                c.youtube.channel_id = "UC-watched".into();
            });
            save_kick_login(
                &engine,
                false,
                crate::kick::KickAccount {
                    username: "AnotherKick".into(),
                    ..Default::default()
                },
            );
            save_youtube_login(
                &engine,
                false,
                crate::youtube::YouTubeAccount {
                    channel_id: "UC-another".into(),
                    name: "Another".into(),
                    ..Default::default()
                },
            );
            assert_eq!(engine.config().kick.channel, "watched_kick");
            assert_eq!(engine.config().youtube.channel_id, "UC-watched");
        });
    }

    #[test]
    fn retrying_donations_resets_cached_config_and_clears_failure() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let engine = engine();
            // Cache the unchanged empty donations config so donations_sync() alone would return early.
            engine.donations_sync();
            crate::core::status::record_failure("streamelements", crate::core::status::Failure::Handshake);
            assert!(crate::core::status::failure("streamelements").is_some());
            assert!(act(&engine, "connections", "retry", "streamelements").is_ok());
            assert!(crate::core::status::failure("streamelements").is_none());

            crate::core::status::record_failure("streamlabs", crate::core::status::Failure::Handshake);
            assert!(crate::core::status::failure("streamlabs").is_some());
            assert!(act(&engine, "connections", "retry", "streamlabs").is_ok());
            assert!(crate::core::status::failure("streamlabs").is_none());
        });
    }

    #[test]
    fn clearing_watched_channel_without_login_disconnects_cleanly() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let engine = engine();
            // TikTok in standby with a watched channel and no login: clearing must disconnect, not error.
            // Set to connect by hand, so no runner ever opens a socket here.
            engine.change(|c| {
                c.tiktok.channel = "alice".into();
                c.tiktok.manual_connect = true;
                c.kick.manual_connect = true;
            });
            let tt = engine.tiktok_start();
            tt.set_status(crate::tiktok::TikTokStatus::Standby("Offline".into()));
            crate::core::status::record_failure("tiktok", crate::core::status::Failure::Closed);
            set_channel(&engine, P::TikTok, "", Some(Leftover::Keep)).await;
            for _ in 0..10 {
                tokio::task::yield_now().await;
            }
            assert!(engine.config().tiktok.channel.is_empty());
            assert_eq!(tt.current_status(), crate::tiktok::TikTokStatus::Disconnected);
            assert!(crate::core::status::failure("tiktok").is_none());

            // Kick connected with a watched channel and no login: clearing must disconnect cleanly without empty-channel error.
            engine.change(|c| c.kick.channel = "someone".into());
            let kick = engine.kick_start();
            kick.set_connected(true);
            crate::core::status::record_failure("kick", crate::core::status::Failure::Closed);
            set_channel(&engine, P::Kick, "", Some(Leftover::Keep)).await;
            for _ in 0..10 {
                tokio::task::yield_now().await;
            }
            assert!(engine.config().kick.channel.is_empty());
            assert!(!kick.is_connected());
            assert!(crate::core::status::failure("kick").is_none());
            // The Kick runner said nothing about connecting to an empty channel.
            let logged = crate::CAPTURE.with_borrow(|lines| lines.clone().unwrap_or_default());
            assert!(
                !logged.iter().any(|line| line.contains("channel name is empty")),
                "clearing the Kick channel must not reconnect into an error: {logged:?}"
            );
        });
    }

    #[test]
    fn connections_retry_matches_accounts_connect_checks_and_tiktok_retry_returns_error() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let engine = engine();
            // Unconfigured platform fails with the same setup error as Accounts Connect.
            let err = act(&engine, "connections", "retry", "twitch").unwrap_err();
            assert_eq!(err, tr("accounts.setup_read_or_login"));
            assert!(engine.twitch().is_none());

            // Expired login triggers relogin rather than connecting with an empty token.
            engine.change(|c| {
                c.twitch.broadcaster = Some(crate::twitch::TwitchAccount {
                    user_id: "1".into(),
                    login: "streamer".into(),
                    display_name: "Streamer".into(),
                    token: crate::twitch::TwitchToken::default(),
                });
            });
            let relogin = act(&engine, "connections", "retry", "twitch").unwrap();
            assert_eq!(relogin["relogin"], true);
            assert!(engine.twitch().is_none());

            // TikTok retry when bridge is disconnected surfaces the same error as tiktok_bridge::retry.
            let bridge_err = crate::tiktok_bridge::retry(&engine).unwrap_err();
            let sending_err = act(&engine, "tiktok_sending", "retry", "").unwrap_err();
            assert_eq!(sending_err, bridge_err);
        });
    }

    #[test]
    fn peek_reads_do_not_schedule_profile_lookups_or_write_tiktok_extension_files() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let engine = engine();
            engine.change(|c| {
                c.twitch.channel = "cold_lookup_channel".into();
                c.twitch.broadcaster = Some(crate::twitch::TwitchAccount {
                    user_id: "1".into(),
                    login: "cold_lookup_user".into(),
                    display_name: "ColdLookup".into(),
                    token: crate::twitch::TwitchToken {
                        access_token: "tok".into(),
                        refresh_token: "ref".into(),
                        expires_at: crate::fmt::now_secs() + 3600,
                        scope: vec![],
                    },
                });
                c.tiktok.bridge_token = "a".repeat(64);
            });
            // Other tests may look up their own pictures meanwhile: only this test's names count.
            let ours = || {
                LOOKED.lock().unwrap().iter().any(|(key, _)| {
                    let key = key.to_lowercase();
                    key.contains("cold_lookup") || key.contains("coldlookup")
                })
            };
            let _ = read_view(&engine, &json!({"tab":"twitch"}), true);
            let _ = read_with(&engine, "accounts", true).unwrap();
            assert!(!ours(), "peek accounts read must not schedule profile lookups");
            // Without peek the same read does look them up, so the check above can see one.
            let _ = read_with(&engine, "accounts", false).unwrap();
            assert!(ours(), "a normal accounts read looks up the pictures");

            // Seed an out-of-date scratch extension config.json in the isolated test folder.
            let dir = crate::tiktok_bridge::folder();
            std::fs::create_dir_all(&dir).unwrap();
            let cfg_file = dir.join("config.json");
            std::fs::write(&cfg_file, b"stale-config").unwrap();
            let _ = read_with(&engine, "tiktok_sending", true).unwrap();
            assert_eq!(
                std::fs::read(&cfg_file).unwrap(),
                b"stale-config",
                "peek tiktok_sending read must not rewrite extension files"
            );
            let _ = std::fs::remove_dir_all(&dir);
        });
    }

    #[test]
    fn tiktok_room_uses_cached_channel_avatar_and_preserves_handle() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let engine = engine();
            engine.change(|c| c.tiktok.channel = ".z_o_n_g_a".into());
            let url = "https://p16-sign-va.tiktokcdn.com/zonga-test.webp";
            // Seed a tiny valid PNG on disk under the image cache stem for `url`.
            let dir = crate::config_path().with_file_name("cache").join("img");
            std::fs::create_dir_all(&dir).unwrap();
            let stem = crate::fmt::hex(&<sha2::Sha256 as sha2::Digest>::digest(url.as_bytes())[..12]);
            let img_path = dir.join(format!("{stem}.png"));
            std::fs::write(&img_path, b"\x89PNG\r\n\x1a\n1234").unwrap();

            remember_channel_profile("tiktok", ".z_o_n_g_a", Some(url), Some("Z O N G A"));
            let room = room_with(&engine, "tiktok", false);
            assert_eq!(room["name"], ".z_o_n_g_a", "TikTok room keeps the clean handle");
            assert_eq!(room["picture"], img_path.to_string_lossy().as_ref());

            let row = channel_row(&engine, P::TikTok, &engine.config(), false);
            assert_eq!(row["value"], ".z_o_n_g_a");
            assert_eq!(row["picture"], img_path.to_string_lossy().as_ref());

            let _ = std::fs::remove_file(&img_path);
        });
    }

    #[test]
    fn prune_avatars_bounds_size_and_keeps_browser_entry() {
        let now = 10_000_000u64;
        let mut map = serde_json::Map::new();
        map.insert(
            "tiktok:browser".into(),
            json!(["https://cdn.example/me.webp", 1, "myacct"]),
        );
        for i in 0..(MAX_AVATAR_ENTRIES + 40) {
            map.insert(
                format!("twitch:chan:u{i}"),
                json!([
                    format!("https://cdn.example/{i}.png"),
                    now - (i as u64) * 10,
                    format!("U{i}")
                ]),
            );
        }
        let mut val = Value::Object(map);
        prune_avatars(&mut val, now);
        let obj = val.as_object().unwrap();
        assert_eq!(obj.len(), MAX_AVATAR_ENTRIES);
        assert!(obj.contains_key("tiktok:browser"), "browser avatar must be preserved");
        assert!(obj.contains_key("twitch:chan:u0"), "newest entries must stay");
        assert!(
            !obj.contains_key(&format!("twitch:chan:u{}", MAX_AVATAR_ENTRIES + 39)),
            "oldest entries must be pruned"
        );
    }
}

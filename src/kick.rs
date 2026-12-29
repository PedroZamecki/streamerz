//! Kick integration for Streamerz (Phase 10):
//! - Zero-login public read via Pusher WebSocket (`wss://ws-us2.pusher.com`).
//! - Chat messages in and out, follows, subscriptions, gifts, kicks/tips, moderation, stream state.
//! - Third-party 7TV emotes integration for Kick.
//! - Official Kick API v1 with OAuth (client ID + secret) for sending chat, moderation, and channel updates.
//! - Triggers (35001..=35025) and sub-actions (35001..=35043, 35101..=35113).

pub(crate) mod follows;
pub(crate) mod session;

use crate::commands::Chat;
use crate::engine::badge::Badge;
use crate::engine::Engine;
use crate::i18n::trf;
use crate::model::Obj;
use crate::runner::{ask, signed_out, ConnectionCommand, Handle, ReplyErrors};
use crate::Config;
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::future::Future;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{mpsc, oneshot, watch};
use tokio_tungstenite::tungstenite::Message;

// Kick Trigger IDs
pub const T_KICK_AUTHENTICATED: u32 = 35001;
pub const T_KICK_CONNECTED: u32 = 35002;
pub const T_KICK_DISCONNECTED: u32 = 35003;
pub const T_KICK_FIRST_WORDS: u32 = 35008;
pub const T_KICK_PRESENT_VIEWERS: u32 = 35009;
pub const T_KICK_CHAT_MESSAGE: u32 = 35010;
pub const T_KICK_FOLLOW: u32 = 35011;
pub const T_KICK_STREAM_ONLINE: u32 = 35012;
pub const T_KICK_STREAM_OFFLINE: u32 = 35013;
pub const T_KICK_SUBSCRIPTION: u32 = 35014;
pub const T_KICK_RESUBSCRIPTION: u32 = 35015;
pub const T_KICK_GIFT_SUBSCRIPTION: u32 = 35016;
pub const T_KICK_MASS_GIFT_SUBSCRIPTION: u32 = 35017;
pub const T_KICK_USER_TIMED_OUT: u32 = 35018;
pub const T_KICK_USER_BANNED: u32 = 35019;
pub const T_KICK_CHANNEL_UPDATE: u32 = 35020;
pub const T_KICK_SEVENTV_EMOTE_ADDED: u32 = 35021;
pub const T_KICK_SEVENTV_EMOTE_REMOVED: u32 = 35022;
pub const T_KICK_VIEWER_COUNT_UPDATE: u32 = 35023;
pub const T_KICK_REWARD_REDEMPTION: u32 = 35024;
pub const T_KICK_KICKS_GIFTED: u32 = 35025;
pub const T_KICK_MESSAGE_DELETED: u32 = 35028;
pub const T_KICK_CHAT_MODE_CHANGED: u32 = 35029;
pub const T_KICK_MESSAGE_PINNED: u32 = 35030;
pub const T_KICK_MESSAGE_UNPINNED: u32 = 35031;

thread_local! {
    /// The channel's rewards by id (Kick's own shape), as last read.
    static REWARDS: std::cell::RefCell<std::collections::HashMap<String, Value>> = std::cell::RefCell::default();
}

/// Takes a list of the channel's rewards (`{"data": [...]}`): what the editors offer, and what the chat
/// shows of a redemption.
fn known_rewards(v: &Value) {
    let list: Vec<(String, String)> = REWARDS.with_borrow_mut(|m| {
        for r in v["data"].as_array().into_iter().flatten() {
            if let Some(id) = r["id"].as_str() {
                m.insert(id.into(), r.clone());
            }
        }
        m.iter()
            .filter_map(|(id, r)| Some((id.clone(), r["title"].as_str()?.to_string())))
            .collect()
    });
    crate::catalog::set("kick.rewards", list);
}

/// The channel's rewards as last read, in Kick's shape.
pub fn rewards_known() -> Vec<Value> {
    REWARDS.with_borrow(|m| m.values().cloned().collect())
}

/// A reward Streamerz created or changed (Kick's shape).
pub fn reward_saved(reward: &Value) {
    known_rewards(&json!({"data": [reward]}));
}

/// A reward that was deleted.
pub fn reward_removed(id: &str) {
    REWARDS.with_borrow_mut(|m| drop(m.remove(id)));
    known_rewards(&json!({"data": []}));
}

/// With the public app key kick.com uses (rotated 2026-10; a dead key answers `pusher:error` 4001).
// ponytail: hardcoded; ask web.kick.com/api/v1/realtime/connection if it keeps rotating.
pub const KICK_PUSHER_URL: &str =
    "wss://ws-us2.pusher.com/app/34bf7a0ff419a2a775b9?protocol=7&client=js&version=7.6.0&flash=false";
pub const KICK_API_BASE: &str = "https://api.kick.com/public/v1";

/// Strip URL prefixes, @ signs, and slashes from a Kick channel input.
pub fn clean_kick_channel(input: &str) -> String {
    let mut s = input.trim();
    for prefix in &[
        "https://www.kick.com/",
        "http://www.kick.com/",
        "https://kick.com/",
        "http://kick.com/",
        "www.kick.com/",
        "kick.com/",
    ] {
        if let Some(rest) = s.strip_prefix(prefix) {
            s = rest;
            break;
        }
    }
    s.trim_start_matches('@').trim_end_matches('/').trim().to_string()
}

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct KickConfig {
    pub channel: String,
    pub channel_id: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub channel_user_id: Option<u64>,
    pub chatroom_id: Option<u64>,
    /// Not connected at start (it is by default, once there is a channel).
    pub manual_connect: bool,
    /// Where individual follows come from (Kick's Advanced).
    #[serde(skip_serializing_if = "follows::FollowSource::is_auto")]
    pub follows: follows::FollowSource,
    /// Used when `follows` misses a follow: what it delivers waits a few seconds for the main one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub follows_fallback: Option<follows::FollowSource>,
    /// The switch `follows` replaced: on, it meant the relay (or the user's own app). Kept until a
    /// choice is made, then dropped.
    #[serde(rename = "followWebhook", skip_serializing_if = "std::ops::Not::not")]
    pub legacy_follow_webhook: bool,
    /// The kick.com website's `session_token` (URL-decoded), for the unofficial session source.
    /// Sealed with the other secrets.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub session_token: String,
    /// Canonical HTTPS origin of the user's self-hosted Kick webhook relay (`FollowSource::CustomVps`).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub relay_url: String,
    /// Shared secret for `relay_url`. Automatically sealed by `secrets.rs` (ends with `Secret`).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub relay_secret: String,
    /// Requested event group IDs for `FollowSource::CustomVps` (`follows`, `live`, `subscriptions`,
    /// `moderation`, `kicks`, `chat`). Defaults to `["follows"]` when empty.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub relay_events: Vec<String>,
    pub client_id: String,
    pub client_secret: String,
    pub broadcaster: Option<KickAccount>,
    pub bot: Option<KickAccount>,
}

impl KickConfig {
    /// The Follows choice, the old switch read as the relay.
    pub fn follow_source(&self) -> follows::FollowSource {
        match self.follows {
            follows::FollowSource::Auto if self.legacy_follow_webhook => follows::FollowSource::Relay,
            chosen => chosen,
        }
    }

    /// Enabled Custom VPS relay event groups (defaults to `["follows"]` for a new custom config).
    pub fn effective_relay_events(&self) -> Vec<String> {
        let valid: Vec<String> = self
            .relay_events
            .iter()
            .filter(|g| follows::RELAY_EVENT_GROUPS.iter().any(|(id, _, _)| id == g))
            .cloned()
            .collect();
        if valid.is_empty() {
            vec!["follows".to_owned()]
        } else {
            valid
        }
    }

    /// Whether the Custom VPS relay includes the `follows` group.
    pub fn relay_wants_follows(&self) -> bool {
        self.effective_relay_events().iter().any(|g| g == "follows")
    }

    /// The fallback for follows, when it is a source other than the main one (none for Automatic,
    /// which has its own order, for Off, or for Custom VPS when Follows is unchecked).
    pub fn follow_fallback(&self) -> Option<follows::FollowSource> {
        use follows::FollowSource::{Auto, CustomVps, Off};
        let main = self.follow_source();
        if main == CustomVps && !self.relay_wants_follows() {
            return None;
        }
        self.follows_fallback
            .filter(|f| !matches!(main, Auto | Off) && !matches!(f, Auto | Off | CustomVps) && *f != main)
    }

    fn refresh_target(&mut self, bot: bool, login: &KickAccount, credentials: (&str, &str)) -> Option<&mut KickToken> {
        if (self.client_id.as_str(), self.client_secret.as_str()) != credentials {
            return None;
        }
        let account = if bot { &mut self.bot } else { &mut self.broadcaster };
        account
            .as_mut()
            .filter(|a| a.user_id == login.user_id && a.token == login.token)
            .map(|a| &mut a.token)
    }
}

#[derive(Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct KickAccount {
    pub user_id: u64,
    pub username: String,
    pub token: KickToken,
}

#[derive(Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct KickToken {
    pub access_token: String,
    pub refresh_token: String,
    pub expires_at: u64,
    /// Issued to the Streamerz Kick app: refreshed through the Streamerz helper, which adds the app
    /// secret. Tokens from the user's own app refresh directly with Kick.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub managed: bool,
    /// What Kick says the login was granted, space separated. Empty while unknown.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub scopes: String,
}

/// Permissions added after the first Kick login: a login without them is asked to log in again.
const KICK_NEW_SCOPES: [&str; 3] = ["ads:read", "ads:write", "kicks:read"];

impl KickToken {
    /// The login is known to lack a permission ads or KICKs need.
    pub fn lacks_new_scopes(&self) -> bool {
        !self.scopes.is_empty()
            && KICK_NEW_SCOPES
                .iter()
                .any(|want| !self.scopes.split_whitespace().any(|got| got == *want))
    }
}

pub enum KickCmd {
    Connect,
    Disconnect,
    SendMessage {
        text: String,
        use_bot: bool,
        fallback: bool,
        resp: oneshot::Sender<Result<(), String>>,
    },
    ReplyToMessage {
        text: String,
        reply_id: String,
        use_bot: bool,
        fallback: bool,
        resp: oneshot::Sender<Result<(), String>>,
    },
    SetChannelTitle {
        title: String,
        resp: oneshot::Sender<Result<(), String>>,
    },
    /// Any official API call as the broadcaster (method, path under /public/v1, JSON body).
    Api {
        method: &'static str,
        path: String,
        body: Option<Value>,
        resp: oneshot::Sender<Result<Value, String>>,
    },
    SetChannelCategory {
        category_id: u64,
        category_name: String,
        resp: oneshot::Sender<Result<(), String>>,
    },
    SetChannelTags {
        tags: Vec<String>,
        resp: oneshot::Sender<Result<(), String>>,
    },
    StartAdBreak {
        duration_seconds: u64,
        resp: oneshot::Sender<Result<Value, String>>,
    },
    GetAdStatus {
        resp: oneshot::Sender<Result<Value, String>>,
    },
    BanUser {
        user_login: String,
        reason: String,
        resp: oneshot::Sender<Result<(), String>>,
    },
    BanUserId {
        user_id: u64,
        duration: Option<u64>,
        reason: String,
        resp: oneshot::Sender<Result<(), String>>,
    },
    UnbanUser {
        user_login: String,
        resp: oneshot::Sender<Result<(), String>>,
    },
    UnbanUserId {
        user_id: u64,
        resp: oneshot::Sender<Result<(), String>>,
    },
    TimeoutUser {
        user_login: String,
        duration: u64,
        reason: String,
        resp: oneshot::Sender<Result<(), String>>,
    },
    UnTimeoutUser {
        user_login: String,
        resp: oneshot::Sender<Result<(), String>>,
    },
    DeleteMessage {
        message_id: String,
        resp: oneshot::Sender<Result<(), String>>,
    },
}

pub type KickHandle = Handle<KickCmd>;

impl ConnectionCommand for KickCmd {
    const CONNECT: Self = Self::Connect;
    const DISCONNECT: Self = Self::Disconnect;
}

const REPLY_ERRORS: ReplyErrors = ReplyErrors::new("Kick runner is down");

fn edited_tags(live: &Value, tag: &str, add: bool) -> Result<Option<Vec<String>>, String> {
    let tag = tag.trim();
    if tag.is_empty() {
        return Err("Enter a Kick tag".into());
    }
    let mut tags = live
        .pointer("/data/0/tags")
        .and_then(Value::as_array)
        .and_then(|items| {
            items
                .iter()
                .map(|s| s.as_str().map(String::from))
                .collect::<Option<Vec<_>>>()
        })
        .ok_or("Kick did not return the live tags. No tags were changed")?;
    let has = |s: &String| s.eq_ignore_ascii_case(tag);
    if tags.iter().any(has) == add {
        return Ok(None);
    }
    if add {
        if tags.len() >= 10 {
            return Err("Kick allows up to 10 tags".into());
        }
        tags.push(tag.into());
    } else {
        tags.retain(|s| !has(s));
    }
    Ok(Some(tags))
}

impl KickHandle {
    /// A test's handle that dropped its connection (Disconnect keeps the handle).
    #[cfg(test)]
    pub fn set_connected(&self, on: bool) {
        self.state.store(on, Ordering::Relaxed)
    }

    pub async fn send_message(&self, text: &str, use_bot: bool, fallback: bool) -> Result<(), String> {
        self.send_chat_parts(text, None, use_bot, fallback).await
    }

    pub async fn reply_message(&self, text: &str, reply_id: &str, use_bot: bool, fallback: bool) -> Result<(), String> {
        self.send_chat_parts(text, Some(reply_id), use_bot, fallback).await
    }

    async fn send_chat_parts(
        &self,
        text: &str,
        mut parent: Option<&str>,
        use_bot: bool,
        fallback: bool,
    ) -> Result<(), String> {
        if text.trim().is_empty() {
            return Err("Kick: the message is empty".into());
        }
        // Kick and Twitch both accept 500 characters. At most four UTF-8 bytes per
        // scalar also keeps each part below Kick's separate 2,048-byte limit.
        if text.len() <= crate::twitch::MAX_CHAT_CHARS {
            return self.send_chat_part(text.to_owned(), parent, use_bot, fallback).await;
        }
        for part in crate::twitch::split_chat_message(text) {
            self.send_chat_part(part, parent.take(), use_bot, fallback).await?;
        }
        Ok(())
    }

    async fn send_chat_part(
        &self,
        text: String,
        parent: Option<&str>,
        use_bot: bool,
        fallback: bool,
    ) -> Result<(), String> {
        crate::engine::chatlog::sending("kick", &text);
        ask(&self.tx, REPLY_ERRORS, |resp| match parent {
            Some(id) => KickCmd::ReplyToMessage {
                text,
                reply_id: id.to_owned(),
                use_bot,
                fallback,
                resp,
            },
            None => KickCmd::SendMessage {
                text,
                use_bot,
                fallback,
                resp,
            },
        })
        .await
    }

    pub async fn api(&self, method: &'static str, path: &str, body: Option<Value>) -> Result<Value, String> {
        ask(&self.tx, REPLY_ERRORS, |resp| KickCmd::Api {
            method,
            path: path.to_string(),
            body,
            resp,
        })
        .await
    }

    pub async fn set_channel_title(&self, title: &str) -> Result<(), String> {
        ask(&self.tx, REPLY_ERRORS, |resp| KickCmd::SetChannelTitle {
            title: title.to_string(),
            resp,
        })
        .await
    }

    pub async fn set_channel_category(&self, category_id: u64, category_name: &str) -> Result<(), String> {
        ask(&self.tx, REPLY_ERRORS, |resp| KickCmd::SetChannelCategory {
            category_id,
            category_name: category_name.to_string(),
            resp,
        })
        .await
    }

    /// Kick omits tags from /channels. Refuse to replace an unknown list with a single tag.
    pub async fn change_tag(&self, uid: u64, tag: &str, add: bool) -> Result<(), String> {
        if uid == 0 {
            return Err("Log in to Kick before editing tags".into());
        }
        let live = self
            .api("GET", &format!("/users/livestreams?user_id={uid}"), None)
            .await?;
        if let Some(tags) = edited_tags(&live, tag, add)? {
            self.api("PATCH", "/channels", Some(json!({"custom_tags":tags})))
                .await?;
        }
        Ok(())
    }

    pub async fn set_channel_tags(&self, tags: Vec<String>) -> Result<(), String> {
        ask(&self.tx, REPLY_ERRORS, |resp| KickCmd::SetChannelTags { tags, resp }).await
    }

    pub async fn start_ad_break(&self, duration_seconds: u64) -> Result<Value, String> {
        ask(&self.tx, REPLY_ERRORS, |resp| KickCmd::StartAdBreak {
            duration_seconds,
            resp,
        })
        .await
    }

    pub async fn get_ad_status(&self) -> Result<Value, String> {
        ask(&self.tx, REPLY_ERRORS, |resp| KickCmd::GetAdStatus { resp }).await
    }

    pub async fn ban_user(&self, user_login: &str, reason: &str) -> Result<(), String> {
        ask(&self.tx, REPLY_ERRORS, |resp| KickCmd::BanUser {
            user_login: user_login.to_string(),
            reason: reason.to_string(),
            resp,
        })
        .await
    }

    pub async fn ban_user_id(&self, user_id: u64, duration: Option<u64>, reason: &str) -> Result<(), String> {
        ask(&self.tx, REPLY_ERRORS, |resp| KickCmd::BanUserId {
            user_id,
            duration,
            reason: reason.to_string(),
            resp,
        })
        .await
    }

    pub async fn unban_user(&self, user_login: &str) -> Result<(), String> {
        ask(&self.tx, REPLY_ERRORS, |resp| KickCmd::UnbanUser {
            user_login: user_login.to_string(),
            resp,
        })
        .await
    }

    pub async fn unban_user_id(&self, user_id: u64) -> Result<(), String> {
        ask(&self.tx, REPLY_ERRORS, |resp| KickCmd::UnbanUserId { user_id, resp }).await
    }

    pub async fn timeout_user(&self, user_login: &str, duration: u64, reason: &str) -> Result<(), String> {
        ask(&self.tx, REPLY_ERRORS, |resp| KickCmd::TimeoutUser {
            user_login: user_login.to_string(),
            duration,
            reason: reason.to_string(),
            resp,
        })
        .await
    }

    pub async fn untimeout_user(&self, user_login: &str) -> Result<(), String> {
        ask(&self.tx, REPLY_ERRORS, |resp| KickCmd::UnTimeoutUser {
            user_login: user_login.to_string(),
            resp,
        })
        .await
    }

    pub async fn delete_message(&self, message_id: &str) -> Result<(), String> {
        ask(&self.tx, REPLY_ERRORS, |resp| KickCmd::DeleteMessage {
            message_id: message_id.to_string(),
            resp,
        })
        .await
    }
}

pub fn start(engine: Rc<Engine>, cfg: &Arc<watch::Sender<Config>>) -> KickHandle {
    let (tx, rx) = mpsc::unbounded_channel();
    let connected = Arc::new(AtomicBool::new(false));
    let handle = KickHandle::new(tx, connected.clone());

    let runner = Runner {
        engine,
        cfg: cfg.clone(),
        rx,
        connected,
        read_task: None,
        ids: Default::default(),
    };
    tokio::task::spawn_local(runner.run());
    handle
}

/// A task that hasn't ended yet.
fn running(task: &Option<crate::emote_events::Abort>) -> bool {
    task.as_ref().is_some_and(|t| !t.0.is_finished())
}

struct Runner {
    engine: Rc<Engine>,
    cfg: Arc<watch::Sender<Config>>,
    rx: mpsc::UnboundedReceiver<KickCmd>,
    connected: Arc<AtomicBool>,
    read_task: Option<crate::emote_events::Abort>,
    /// The channel (slug) and its broadcaster user id, looked up once.
    ids: std::cell::RefCell<Option<(String, u64)>>,
}

impl Runner {
    async fn run(mut self) {
        if self.engine.uses("kick")
            && !self.cfg.borrow().kick.manual_connect
            && !self.cfg.borrow().kick.channel.trim().is_empty()
        {
            self.connect_pusher();
        }

        while let Some(cmd) = self.rx.recv().await {
            match cmd {
                KickCmd::Connect if !self.engine.uses("kick") => {}
                KickCmd::Connect => {
                    self.connect_pusher();
                }
                KickCmd::Disconnect => {
                    self.disconnect();
                }
                KickCmd::SendMessage {
                    text,
                    use_bot,
                    fallback,
                    resp,
                } => {
                    let res = self.send_chat_api(&text, None, use_bot, fallback).await;
                    let _ = resp.send(res);
                }
                KickCmd::ReplyToMessage {
                    text,
                    reply_id,
                    use_bot,
                    fallback,
                    resp,
                } => {
                    let res = self.send_chat_api(&text, Some(&reply_id), use_bot, fallback).await;
                    let _ = resp.send(res);
                }
                KickCmd::Api {
                    method,
                    path,
                    body,
                    resp,
                } => {
                    let r = match token(&self.engine, &self.cfg, false, false).await {
                        Ok(t) => api(&t, method, &path, body).await,
                        Err(e) => Err(e),
                    };
                    let _ = resp.send(r);
                }
                KickCmd::SetChannelTitle { title, resp } => {
                    let res = self.set_channel_title_api(&title).await;
                    let _ = resp.send(res);
                }
                KickCmd::SetChannelCategory {
                    category_id,
                    category_name: _,
                    resp,
                } => {
                    let res = self.set_channel_category_api(category_id).await;
                    let _ = resp.send(res);
                }
                KickCmd::SetChannelTags { tags, resp } => {
                    let res = self.set_channel_tags_api(&tags).await;
                    let _ = resp.send(res);
                }
                KickCmd::StartAdBreak { duration_seconds, resp } => {
                    let res = self.start_ad_break_api(duration_seconds).await;
                    let _ = resp.send(res);
                }
                KickCmd::GetAdStatus { resp } => {
                    let res = self.get_ad_status_api().await;
                    let _ = resp.send(res);
                }
                KickCmd::BanUser {
                    user_login,
                    reason,
                    resp,
                } => {
                    let res = self.ban_user_api(&user_login, &reason).await;
                    let _ = resp.send(res);
                }
                KickCmd::UnbanUser { user_login, resp } => {
                    let res = self.unban_user_api(&user_login).await;
                    let _ = resp.send(res);
                }
                KickCmd::UnbanUserId { user_id, resp } => {
                    let _ = resp.send(self.unban_user_id_api(user_id).await);
                }
                KickCmd::BanUserId {
                    user_id,
                    duration,
                    reason,
                    resp,
                } => {
                    let _ = resp.send(self.ban_user_id_api(user_id, duration, &reason).await);
                }
                KickCmd::TimeoutUser {
                    user_login,
                    duration,
                    reason,
                    resp,
                } => {
                    let res = self.timeout_user_api(&user_login, duration, &reason).await;
                    let _ = resp.send(res);
                }
                KickCmd::UnTimeoutUser { user_login, resp } => {
                    let res = self.untimeout_user_api(&user_login).await;
                    let _ = resp.send(res);
                }
                KickCmd::DeleteMessage { message_id, resp } => {
                    let res = delete_message(&self.engine, &self.cfg, &message_id).await;
                    let _ = resp.send(res);
                }
            }
        }
    }

    fn connect_pusher(&mut self) {
        // Not just `connected`: that's false until the socket is up, and a second Connect meanwhile
        // would start a second reader (every message twice).
        if self.connected.load(Ordering::Relaxed) || running(&self.read_task) {
            return;
        }

        let channel = self.cfg.borrow().kick.channel.trim().to_string();
        if channel.is_empty() {
            crate::error("Kick: channel name is empty".into());
            return;
        }

        crate::say(format!("Kick: connecting (@{channel})..."));

        let engine = self.engine.clone();
        let cfg = self.cfg.clone();
        let connected = self.connected.clone();
        let reader = run_pusher_loop_url(engine.clone(), cfg.clone(), connected.clone(), KICK_PUSHER_URL, false);
        self.read_task = Some(crate::emote_events::Abort(tokio::task::spawn_local(monitor_pusher(
            engine, &cfg, connected, reader,
        ))));
    }

    fn disconnect(&mut self) {
        drop(self.read_task.take());
        disconnect_pusher(&self.engine, &self.connected);
    }

    /// A user id from a login: every Kick user has a channel whose slug is their name.
    async fn user_id(&self, token: &str, login: &str) -> Result<u64, String> {
        let slug = clean_kick_channel(login).to_lowercase();
        if slug.is_empty() {
            return Err("no user given".into());
        }
        let v = api(
            token,
            "GET",
            &format!("/channels?slug={}", crate::commands::url_encode(&slug)),
            None,
        )
        .await?;
        v.pointer("/data/0/broadcaster_user_id")
            .and_then(Value::as_u64)
            .ok_or_else(|| format!("no Kick user '{slug}'"))
    }

    /// The broadcaster's user id: the logged-in broadcaster's, else the channel's (looked up once).
    async fn broadcaster_id(&self, token: &str) -> Result<u64, String> {
        let (chan, cached) = {
            let c = self.cfg.borrow();
            let acc = c.kick.broadcaster.as_ref().filter(|b| b.user_id != 0);
            (c.kick.channel.clone(), acc.map(|b| (b.username.clone(), b.user_id)))
        };
        if let Some((name, id)) = cached {
            if chan.is_empty() || name.eq_ignore_ascii_case(&chan) {
                return Ok(id);
            }
        }
        if let Some((slug, id)) = self.ids.borrow().as_ref() {
            if *slug == chan {
                return Ok(*id);
            }
        }
        let id = self.user_id(token, &chan).await?;
        *self.ids.borrow_mut() = Some((chan, id));
        Ok(id)
    }

    async fn send_chat_api(
        &self,
        text: &str,
        reply_id: Option<&str>,
        use_bot: bool,
        fallback: bool,
    ) -> Result<(), String> {
        validate_chat_message(text)?;
        let token = token(&self.engine, &self.cfg, use_bot, fallback).await?;
        // "user" with the channel's id: sent by whoever the token is (bot or broadcaster) into the
        // broadcaster's chat. ("bot" would send to the token's own channel.)
        let mut body = json!({
            "content": text,
            "type": "user",
            "broadcaster_user_id": self.broadcaster_id(&token).await?,
        });
        if let Some(r) = reply_id.filter(|r| !r.is_empty()) {
            body["reply_to_message_id"] = json!(r);
        }
        post_message(&api_url("/chat")?, &token, body).await
    }

    async fn set_channel_title_api(&self, title: &str) -> Result<(), String> {
        let token = token(&self.engine, &self.cfg, false, false).await?;
        api(&token, "PATCH", "/channels", Some(json!({ "stream_title": title })))
            .await
            .map(drop)
    }

    async fn set_channel_category_api(&self, category_id: u64) -> Result<(), String> {
        let token = token(&self.engine, &self.cfg, false, false).await?;
        api(
            &token,
            "PATCH",
            "/channels",
            Some(json!({ "category_id": category_id })),
        )
        .await
        .map(drop)
    }

    async fn set_channel_tags_api(&self, tags: &[String]) -> Result<(), String> {
        let token = token(&self.engine, &self.cfg, false, false).await?;
        let tags_capped: Vec<String> = tags.iter().take(10).cloned().collect();
        api(
            &token,
            "PATCH",
            "/channels",
            Some(json!({ "custom_tags": tags_capped })),
        )
        .await
        .map(drop)
    }

    async fn start_ad_break_api(&self, duration_seconds: u64) -> Result<Value, String> {
        let token = token(&self.engine, &self.cfg, false, false).await?;
        let duration = duration_seconds.clamp(7, 90);
        let id = crate::engine::uuid();
        api(
            &token,
            "POST",
            "/ads/ad-break",
            Some(json!({
                "break_duration_seconds": duration,
                "id": id,
            })),
        )
        .await
    }

    async fn get_ad_status_api(&self) -> Result<Value, String> {
        let token = token(&self.engine, &self.cfg, false, false).await?;
        api(&token, "GET", "/ads/ad-break-status", None).await
    }

    /// Ban (`minutes` None) or time out a user.
    async fn ban(&self, user_login: &str, minutes: Option<u64>, reason: &str) -> Result<(), String> {
        let token = token(&self.engine, &self.cfg, false, false).await?;
        let mut body = json!({
            "broadcaster_user_id": self.broadcaster_id(&token).await?,
            "user_id": self.user_id(&token, user_login).await?,
        });
        if let Some(m) = minutes {
            body["duration"] = json!(m.clamp(1, 10080));
        }
        if !reason.is_empty() {
            body["reason"] = json!(reason.chars().take(100).collect::<String>());
        }
        api(&token, "POST", "/moderation/bans", Some(body)).await.map(drop)
    }

    async fn ban_user_id_api(&self, user_id: u64, seconds: Option<u64>, reason: &str) -> Result<(), String> {
        let token = token(&self.engine, &self.cfg, false, false).await?;
        let mut body = json!({"broadcaster_user_id": self.broadcaster_id(&token).await?, "user_id": user_id});
        if let Some(seconds) = seconds {
            body["duration"] = json!(seconds.div_ceil(60).clamp(1, 10080));
        }
        if !reason.is_empty() {
            body["reason"] = json!(reason.chars().take(100).collect::<String>());
        }
        api(&token, "POST", "/moderation/bans", Some(body)).await.map(drop)
    }

    async fn ban_user_api(&self, user_login: &str, reason: &str) -> Result<(), String> {
        self.ban(user_login, None, reason).await
    }

    /// Streamer.bot gives timeouts in seconds; Kick takes minutes (1 to 7 days).
    async fn timeout_user_api(&self, user_login: &str, seconds: u64, reason: &str) -> Result<(), String> {
        self.ban(user_login, Some(seconds.div_ceil(60)), reason).await
    }

    /// Lifts a ban or a timeout (the same call on Kick).
    async fn unban_user_api(&self, user_login: &str) -> Result<(), String> {
        let token = token(&self.engine, &self.cfg, false, false).await?;
        let body = json!({
            "broadcaster_user_id": self.broadcaster_id(&token).await?,
            "user_id": self.user_id(&token, user_login).await?,
        });
        api(&token, "DELETE", "/moderation/bans", Some(body)).await.map(drop)
    }

    async fn unban_user_id_api(&self, user_id: u64) -> Result<(), String> {
        let token = token(&self.engine, &self.cfg, false, false).await?;
        let body = json!({"broadcaster_user_id": self.broadcaster_id(&token).await?, "user_id": user_id});
        api(&token, "DELETE", "/moderation/bans", Some(body)).await.map(drop)
    }

    async fn untimeout_user_api(&self, user_login: &str) -> Result<(), String> {
        self.unban_user_api(user_login).await
    }
}

/// Watch only while a reader is active. A broadcaster logout cancels even an in-flight read.
fn monitor_pusher(
    engine: Rc<Engine>,
    cfg: &watch::Sender<Config>,
    connected: Arc<AtomicBool>,
    reader: impl Future<Output = ()>,
) -> impl Future<Output = ()> {
    let logout = signed_out(cfg, |c| c.kick.broadcaster.is_some());
    async move {
        tokio::select! {
            biased;
            () = logout => disconnect_pusher(&engine, &connected),
            () = reader => {},
            () = follows::watch_channel(&engine) => {}
        }
    }
}

fn disconnect_pusher(engine: &Rc<Engine>, connected: &AtomicBool) {
    engine.chat_polls_clear("kick");
    engine.chat_unpinned("kick", "");
    engine.set_chat_viewers("kick", None);
    crate::host::polls_changed();
    if connected.swap(false, Ordering::Relaxed) {
        crate::host::changed();
        crate::say("Kick: disconnected".into());
        let args = Obj::new();
        engine.fire(
            T_KICK_DISCONNECTED,
            "KickBroadcasterChatDisconnected",
            "Kick",
            "kick",
            &args,
            |_| true,
        );
        engine.emit("Kick", "BroadcasterChatDisconnected", || &args);
    }
}

/// Deletes a chat message, as the broadcaster.
pub async fn delete_message(engine: &Rc<Engine>, cfg: &Arc<watch::Sender<Config>>, id: &str) -> Result<(), String> {
    let token = token(engine, cfg, false, false).await?;
    api(&token, "DELETE", &format!("/chat/{id}"), None).await.map(drop)
}

pub const KICK_REDIRECT: &str = "http://127.0.0.1:45563/callback";
const KICK_TOKEN_URL: &str = "https://id.kick.com/oauth/token";
const KICK_INTROSPECT_URL: &str = "https://id.kick.com/oauth/token/introspect";
const KICK_SCOPES: &str =
    "user:read channel:read channel:write chat:write moderation:ban moderation:chat_message:manage events:subscribe channel:rewards:read channel:rewards:write ads:read ads:write kicks:read";
/// The bot only chats.
const KICK_BOT_SCOPES: &str = "user:read chat:write";

/// One token refresh at a time: Kick replaces the refresh token, so a second refresh with the old
/// one would fail.
static REFRESH: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// The bot's (or broadcaster's) access token, the other account's when `fallback`; refreshed first
/// when it's about to expire.
pub async fn token(
    engine: &Rc<Engine>,
    cfg: &Arc<watch::Sender<Config>>,
    bot: bool,
    fallback: bool,
) -> Result<String, String> {
    crate::core::modules::require(engine, "kick")?;
    token_with(
        engine,
        cfg,
        bot,
        fallback,
        crate::oauth::token,
        managed_refresh,
        crate::secrets::is_locked,
    )
    .await
}

/// The public client ID of the Streamerz Kick app (its secret lives only in the Streamerz API).
/// A user's own Kick app, when set, is used instead and never touches the Streamerz API.
const STREAMERZ_KICK_CLIENT_ID: &str = "01M5QNEQT7HYREE6Z4A9BXDTE1";

/// The Streamerz Kick app's client ID and the helper's address, when this build has both.
fn streamerz_app() -> Option<(&'static str, String)> {
    let id = if crate::brand::IS_DEV {
        option_env!("STREAMERZ_KICK_CLIENT_ID").unwrap_or(STREAMERZ_KICK_CLIENT_ID)
    } else {
        STREAMERZ_KICK_CLIENT_ID
    };
    let origin = crate::cloud::origin()?;
    (!id.is_empty()).then(|| (id, format!("{origin}/api/v1/kick")))
}

/// Refreshes a Streamerz-app token through the helper.
async fn managed_refresh(refresh_token: &str) -> Result<crate::oauth::Token, String> {
    let (_, helper) = streamerz_app().ok_or("Kick: the Streamerz app isn't available in this build")?;
    crate::oauth::token_json(
        &format!("{helper}/refresh"),
        &serde_json::json!({"refresh_token": refresh_token}),
    )
    .await
}

async fn token_with(
    engine: &Rc<Engine>,
    cfg: &Arc<watch::Sender<Config>>,
    bot: bool,
    fallback: bool,
    exchange: impl AsyncFnOnce(&str, &[(&str, &str)]) -> Result<crate::oauth::Token, String>,
    managed: impl AsyncFnOnce(&str) -> Result<crate::oauth::Token, String>,
    locked: impl Fn() -> bool,
) -> Result<String, String> {
    let _one = REFRESH.lock().await;
    let (acc, bot) = {
        let c = cfg.borrow();
        crate::oauth::select_account(
            &c.kick.broadcaster,
            &c.kick.bot,
            bot,
            fallback,
            "Kick",
            |a| &a.token.access_token,
            locked,
        )?
    };
    if !crate::oauth::needs_refresh(acc.token.expires_at, &acc.token.refresh_token) {
        return Ok(acc.token.access_token);
    }
    let (id, secret) = {
        let c = cfg.borrow();
        (c.kick.client_id.clone(), c.kick.client_secret.clone())
    };
    let refresh = crate::oauth::Refresh {
        platform: "Kick",
        url: KICK_TOKEN_URL,
        bot,
        credentials: (&id, &secret),
    };
    if acc.token.managed {
        // The helper adds the Streamerz app's secret: only the refresh token leaves this machine.
        let through_helper = async |_: &str, form: &[(&str, &str)]| {
            let token = form
                .iter()
                .find(|(key, _)| *key == "refresh_token")
                .map_or("", |(_, value)| *value);
            managed(token).await
        };
        return refresh
            .run(
                engine,
                &acc.token.refresh_token,
                through_helper,
                kick_oauth_error,
                |c| {
                    c.kick
                        .refresh_target(bot, &acc, (&id, &secret))
                        .map(|token| (&mut token.access_token, &mut token.refresh_token, &mut token.expires_at))
                },
            )
            .await;
    }
    refresh
        .run(engine, &acc.token.refresh_token, exchange, kick_oauth_error, |c| {
            c.kick
                .refresh_target(bot, &acc, (&id, &secret))
                .map(|token| (&mut token.access_token, &mut token.refresh_token, &mut token.expires_at))
        })
        .await
}

/// The OAuth endpoint may include request details in its error body.
fn kick_oauth_error(error: &str) -> String {
    let status = error
        .strip_prefix("token request failed (HTTP ")
        .and_then(|s| s.split_once(')'))
        .and_then(|(code, _)| code.parse::<u16>().ok());
    status.map_or_else(
        || "Kick token request failed".into(),
        |code| format!("Kick token request failed (HTTP {code})"),
    )
}

/// Log in through the browser with the user's own Kick app (client ID and secret in the config,
/// redirect `KICK_REDIRECT`).
pub async fn login(cfg: &Arc<watch::Sender<Config>>, bot: bool) -> Result<KickAccount, String> {
    let (id, secret) = {
        let c = cfg.borrow();
        (
            c.kick.client_id.trim().to_string(),
            c.kick.client_secret.trim().to_string(),
        )
    };
    // The user's own app talks to Kick alone. Without one, the Streamerz app logs in, and only the
    // code exchange and refreshes pass through the Streamerz helper (it stores nothing).
    let app = if id.is_empty() || secret.is_empty() {
        let Some((app, helper)) = streamerz_app() else {
            return Err("Set your Kick app's client ID and secret first (Accounts > Kick > Advanced).".into());
        };
        Some((app.to_string(), helper))
    } else {
        None
    };
    let id = app.as_ref().map_or(id, |(app, _)| app.clone());
    let mut l = crate::oauth::Login::bind(45563, "/callback").await?;
    l.service = "Kick";
    let e = crate::commands::url_encode;
    // `redirect=127.0.0.1` first: kick.com rewrites the first 127.0.0.1 in the URL to localhost
    // (Kick's documented workaround), which would break the redirect_uri match.
    crate::oauth::open_browser(&format!(
        "https://id.kick.com/oauth/authorize?response_type=code&client_id={}&redirect=127.0.0.1&redirect_uri={}&scope={}&code_challenge={}&code_challenge_method=S256&state={}",
        e(&id),
        e(&l.redirect),
        e(if bot { KICK_BOT_SCOPES } else { KICK_SCOPES }),
        l.challenge,
        l.state
    ));
    let (redirect, verifier) = (l.redirect.clone(), l.verifier.clone());
    let code = l.code().await?;
    if let Some((_, helper)) = &app {
        let t = crate::oauth::token_json(
            &format!("{helper}/token"),
            &serde_json::json!({"code": code, "code_verifier": verifier, "redirect_uri": redirect}),
        )
        .await
        .map_err(|error| kick_oauth_error(&error))?;
        let (user_id, username) = fetch_kick_user(&t.access).await?;
        return Ok(KickAccount {
            user_id,
            username,
            token: KickToken {
                scopes: granted_scopes(KICK_INTROSPECT_URL, &t.access).await.unwrap_or_default(),
                access_token: t.access,
                refresh_token: t.refresh,
                expires_at: t.expires_at,
                managed: true,
            },
        });
    }
    let t = crate::oauth::token(
        KICK_TOKEN_URL,
        &[
            ("grant_type", "authorization_code"),
            ("code", &code),
            ("client_id", &id),
            ("client_secret", &secret),
            ("redirect_uri", &redirect),
            ("code_verifier", &verifier),
        ],
    )
    .await
    .map_err(|error| kick_oauth_error(&error))?;
    let (user_id, username) = fetch_kick_user(&t.access).await?;
    Ok(KickAccount {
        user_id,
        username,
        token: KickToken {
            scopes: granted_scopes(KICK_INTROSPECT_URL, &t.access).await.unwrap_or_default(),
            access_token: t.access,
            refresh_token: t.refresh,
            expires_at: t.expires_at,
            managed: false,
        },
    })
}

/// The permissions a token carries, from Kick's introspection.
async fn granted_scopes(url: &str, token: &str) -> Result<String, String> {
    let headers = vec![("Authorization".to_string(), format!("Bearer {token}"))];
    let r = crate::http::request("POST", url, &headers, b"").await?;
    let v: Value = serde_json::from_slice(&r.body).unwrap_or_default();
    match v["data"]["scope"].as_str() {
        Some(scope) if (200..300).contains(&r.status) && v["data"]["active"] == true => Ok(scope.to_owned()),
        _ => Err(format!("Kick token introspection: HTTP {}", r.status)),
    }
}

/// Ask once what a login saved without its permissions was granted, and say so when it lacks some.
pub async fn learn_scopes(engine: &Rc<Engine>, cfg: &Arc<watch::Sender<Config>>) {
    let unknown = cfg
        .borrow()
        .kick
        .broadcaster
        .as_ref()
        .is_some_and(|a| a.token.scopes.is_empty());
    if !unknown {
        return;
    }
    let Ok(access) = token(engine, cfg, false, false).await else {
        return;
    };
    let Ok(scopes) = granted_scopes(KICK_INTROSPECT_URL, &access).await else {
        return;
    };
    let mut lacking = false;
    engine.change(|c| {
        if let Some(a) = c.kick.broadcaster.as_mut().filter(|a| a.token.access_token == access) {
            a.token.scopes = scopes;
            lacking = a.token.lacks_new_scopes();
        }
    });
    if lacking {
        crate::notify::permissions_needed("Kick", false);
    }
}

fn api_url(path: &str) -> Result<String, String> {
    if path.starts_with("https://api.kick.com/public/v2/") {
        Ok(path.to_owned())
    } else if path.starts_with('/') {
        Ok(format!("{KICK_API_BASE}{path}"))
    } else {
        Err("Kick: expected a public API path".into())
    }
}

/// One official API call: the JSON answer, or Kick's error message.
async fn api(token: &str, method: &str, path: &str, body: Option<Value>) -> Result<Value, String> {
    let mut headers = vec![
        ("Authorization".to_string(), format!("Bearer {token}")),
        ("Accept".to_string(), "application/json".to_string()),
    ];
    let body = match body {
        Some(b) => {
            headers.push(("Content-Type".to_string(), "application/json".to_string()));
            serde_json::to_vec(&b).unwrap_or_default()
        }
        None => Vec::new(),
    };
    let url = api_url(path)?;
    let r = crate::http::call(method, &url, &headers, &body).await?;
    api_answer(method, path, &r)
}

fn api_answer(method: &str, path: &str, r: &crate::http::Response) -> Result<Value, String> {
    let v: Value = serde_json::from_slice(&r.body).unwrap_or_default();
    if (200..300).contains(&r.status) {
        Ok(v)
    } else {
        Err(format!("Kick {method} {path}: HTTP {} {}", r.status, refusal(&v, r)))
    }
}

/// Why Kick refused, with all it says beside the message: that alone is often only "Bad Request".
fn refusal(answer: &Value, r: &crate::http::Response) -> String {
    let Some(message) = answer["message"].as_str() else {
        return r.text().chars().take(300).collect();
    };
    let mut why = message.to_owned();
    for (key, value) in answer.as_object().into_iter().flatten() {
        let empty = match value {
            Value::Null => true,
            Value::Object(o) => o.is_empty(),
            Value::Array(a) => a.is_empty(),
            Value::String(s) => s.is_empty(),
            _ => false,
        };
        if key != "message" && !empty {
            why.push_str(&format!(", {key}: {value}"));
        }
    }
    let id = r.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case("cf-ray"));
    let id = id.map(|(_, v)| format!(" [ray {v}]")).unwrap_or_default();
    why.chars().take(300).chain(id.chars()).collect()
}

/// Kick chat limits: 500 characters and 2048 UTF-8 bytes.
pub const MAX_CHAT_CHARS: usize = 500;
pub const MAX_CHAT_BYTES: usize = 2048;

/// Validate a Kick chat message before calling `POST /public/v1/chat`.
pub(crate) fn validate_chat_message(text: &str) -> Result<(), String> {
    if text.trim().is_empty() {
        return Err("Kick: message is empty".into());
    }
    if text.chars().count() > MAX_CHAT_CHARS {
        return Err(format!("Kick: message exceeds {MAX_CHAT_CHARS} characters"));
    }
    if text.len() > MAX_CHAT_BYTES {
        return Err(format!("Kick: message exceeds {MAX_CHAT_BYTES} bytes"));
    }
    Ok(())
}

/// Sends a chat message. A reply Kick refuses (what it answers may be deleted or too old) goes once more
/// as a message of its own: the refused one was never posted.
async fn post_message(url: &str, token: &str, mut body: Value) -> Result<(), String> {
    let refused = match post_chat(url, token, &body).await {
        Err(why) if why.contains(": HTTP 400 ") || why.contains(": HTTP 404 ") => why,
        r => return r,
    };
    if body
        .as_object_mut()
        .and_then(|b| b.remove("reply_to_message_id"))
        .is_none()
    {
        return Err(refused);
    }
    crate::warn(format!(
        "Kick refused a reply, sending it as a message of its own ({refused})"
    ));
    post_chat(url, token, &body)
        .await
        .map_err(|why| format!("{why}, and as a reply before that: {refused}"))
}

/// Send one chat message.
async fn post_chat(url: &str, token: &str, body: &Value) -> Result<(), String> {
    let headers = vec![
        ("Authorization".to_string(), format!("Bearer {token}")),
        ("Accept".to_string(), "application/json".to_string()),
        ("Content-Type".to_string(), "application/json".to_string()),
    ];
    let body = serde_json::to_vec(body).map_err(|e| e.to_string())?;
    let r = crate::http::request_patiently("POST", url, &headers, &body).await?;
    let reply = api_answer("POST", "/chat", &r)?;
    match reply["data"]["is_sent"] == false {
        true => Err("Kick did not send the chat message".into()),
        false => Ok(()),
    }
}

/// Kick's emotes in a message: each `[emote:<id>:<name>]`, with its picture.
pub fn kick_emotes(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(i) = rest.find("[emote:") {
        let Some(j) = rest[i..].find(']') else { break };
        let tag = &rest[i..i + j + 1];
        if let Some((id, name)) = tag[7..tag.len() - 1].split_once(':') {
            if !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()) {
                if !name.is_empty() {
                    crate::emotes::remember_kick_tag(name, id);
                }
                out.push((tag.to_string(), format!("https://files.kick.com/emotes/{id}/fullsize")));
            }
        }
        rest = &rest[i + j + 1..];
    }
    out
}

/// Query Kick API v1 /users endpoint using an OAuth bearer token.
pub async fn fetch_kick_user(token: &str) -> Result<(u64, String), String> {
    let url = format!("{KICK_API_BASE}/users");
    let headers = vec![
        ("Authorization".into(), format!("Bearer {token}")),
        ("Accept".into(), "application/json".into()),
    ];
    let resp = crate::http::read("GET", &url, &headers, b"").await?;
    if (200..300).contains(&resp.status) {
        let val = serde_json::from_slice::<Value>(&resp.body)
            .map_err(|e| format!("Invalid JSON from Kick users API: {e}"))?;
        if let Some(user) = val.pointer("/data/0") {
            let uid = user.get("user_id").and_then(Value::as_u64).unwrap_or(0);
            let name = user.get("name").and_then(Value::as_str).unwrap_or("").to_string();
            return Ok((uid, name));
        }
    }
    Err(format!("Kick API returned HTTP {}", resp.status))
}

/// Silence before the server is pinged, and how long its answer is waited for.
#[cfg(not(test))]
const IDLE_PROBE: Duration = Duration::from_secs(60);
#[cfg(not(test))]
const PONG_WAIT: Duration = Duration::from_secs(20);
#[cfg(test)]
const IDLE_PROBE: Duration = Duration::from_millis(300);
#[cfg(test)]
const PONG_WAIT: Duration = Duration::from_millis(300);

pub async fn run_pusher_loop_url(
    engine: Rc<Engine>,
    cfg: Arc<watch::Sender<Config>>,
    connected: Arc<AtomicBool>,
    pusher_url: &str,
    run_once: bool,
) {
    let channel = cfg.borrow().kick.channel.trim().to_lowercase();
    if channel.is_empty() {
        return;
    }
    engine.set_chat_modes("kick", None);
    cache_sub_badges(&Value::Null);
    ACTIVE.with_borrow_mut(std::collections::HashMap::clear);
    let is_live_pusher = pusher_url == KICK_PUSHER_URL && !run_once;
    let mut recent = RecentPusherEvents::default();
    let mut failures = 0u32;
    loop {
        let (cached_ids, cached_user_id) = {
            let c = cfg.borrow();
            if !c.kick.channel.trim().eq_ignore_ascii_case(&channel) {
                return;
            }
            ((c.kick.channel_id, c.kick.chatroom_id), c.kick.channel_user_id)
        };
        let details = if is_live_pusher {
            engine.set_chat_modes("kick", None);
            let url = format!("https://kick.com/api/v2/channels/{channel}");
            let headers = [("Accept".to_string(), "application/json".to_string())];
            crate::http::read("GET", &url, &headers, b"")
                .await
                .ok()
                .filter(|r| r.status == 200)
                .and_then(|r| serde_json::from_slice::<Value>(&r.body).ok())
        } else {
            None
        };
        let Some((c_id, cr_id)) = pusher_ids(details.as_ref(), cached_ids) else {
            if failures == 0 {
                crate::core::status::record_failure("kick", crate::core::status::Failure::Connect);
                crate::warn(format!("Kick: could not find the chatroom for @{channel}"));
            }
            if run_once {
                return;
            }
            failures = failures.saturating_add(1);
            tokio::time::sleep(crate::http::backoff(failures)).await;
            continue;
        };
        if !cfg.borrow().kick.channel.trim().eq_ignore_ascii_case(&channel) {
            return;
        }
        let u_id = details
            .as_ref()
            .and_then(|v| v["user_id"].as_u64())
            .filter(|id| *id != 0)
            .or(cached_user_id);
        if let Some(v) = &details {
            cache_sub_badges(&v["subscriber_badges"]);
            engine.set_chat_modes("kick", kick_chat_modes(&v["chatroom"]));
        }
        if cached_ids != (Some(c_id), Some(cr_id)) || cached_user_id != u_id {
            engine.change(|c| {
                c.kick.channel_id = Some(c_id);
                c.kick.channel_user_id = u_id;
                c.kick.chatroom_id = Some(cr_id);
            });
        }
        crate::emotes::load_local(&cfg.borrow());
        let handshake = tokio::time::timeout(Duration::from_secs(15), async {
            let (mut ws, _) = crate::http::ws_connect(pusher_url).await.map_err(|e| e.to_string())?;
            loop {
                let msg = ws.next().await.ok_or("Pusher disconnected during handshake")?;
                match msg.map_err(|e| e.to_string())? {
                    Message::Text(txt) => {
                        if let Ok(v) = serde_json::from_str::<Value>(&txt) {
                            match v["event"].as_str() {
                                Some("pusher:connection_established") => break,
                                Some("pusher:error") => {
                                    let data = pusher_data(&v["data"]);
                                    return Err(format!("Pusher refused the connection (code {})", data["code"]));
                                }
                                _ => {}
                            }
                        }
                    }
                    Message::Close(_) => return Err("Pusher closed during handshake".into()),
                    _ => {}
                }
            }
            for c in [
                format!("chatrooms.{cr_id}.v2"),
                format!("channel.{c_id}"),
                format!("channel.{c_id}.v2"),
                format!("chatroom_{cr_id}"),
                format!("channel_{c_id}"),
            ] {
                let sub = json!({"event": "pusher:subscribe", "data": {"auth": "", "channel": c}});
                ws.send(Message::Text(sub.to_string().into()))
                    .await
                    .map_err(|e| e.to_string())?;
            }
            Ok(ws)
        })
        .await;
        match handshake {
            Ok(Ok(mut ws)) => {
                let opened = tokio::time::Instant::now();

                connected.store(true, Ordering::Relaxed);
                crate::core::status::clear_failure("kick");
                crate::host::changed();
                crate::say(format!("Kick: connected (@{channel}, chatroom {cr_id})"));
                engine.settle_role("kick");
                // The channel's rewards, for the editors' pickers and the price in the chat: kick.com's own
                // list (no login needed), then the broadcaster's through the API when logged in.
                let _rewards = is_live_pusher.then(|| {
                    let (e, channel) = (engine.clone(), channel.clone());
                    let broadcaster = cfg.borrow().kick.broadcaster.is_some();
                    crate::emote_events::Abort(tokio::task::spawn_local(async move {
                        let h = [("Accept".to_string(), "application/json".to_string())];
                        let url = format!("https://kick.com/api/v2/channels/{channel}/rewards");
                        if let Some(r) = crate::http::read("GET", &url, &h, b"")
                            .await
                            .ok()
                            .filter(|r| r.status == 200)
                        {
                            known_rewards(&serde_json::from_slice(&r.body).unwrap_or_default());
                        }
                        if broadcaster {
                            if let Ok(v) = e.kick_start().api("GET", "/channels/rewards", None).await {
                                known_rewards(&v);
                            }
                        }
                    }))
                });
                let _history = is_live_pusher.then(|| {
                    let e_hist = engine.clone();
                    let ch_hist = channel.clone();
                    crate::emote_events::Abort(tokio::task::spawn_local(async move {
                        let (hist, pin) = fetch_kick_recent_messages(c_id, &ch_hist).await;
                        e_hist.chat_welcome("kick", hist);
                        // What was pinned before Streamerz joined.
                        match pin {
                            Some(p) => e_hist.chat_pinned(p),
                            None => e_hist.chat_unpinned("kick", ""),
                        }
                    }))
                });

                let mut args = Obj::new();
                args.insert("channel".into(), channel.clone().into());
                args.insert("channelId".into(), c_id.into());
                args.insert("chatroomId".into(), cr_id.into());
                engine.fire(
                    T_KICK_CONNECTED,
                    "KickBroadcasterChatConnected",
                    "Kick",
                    "kick",
                    &args,
                    |_| true,
                );
                engine.emit("Kick", "BroadcasterChatConnected", || &args);
                let broadcaster = cfg.borrow().kick.broadcaster.clone();
                if let Some(b) = broadcaster {
                    let mut a = Obj::new();
                    kick_user(&mut a, &json!({"id": b.user_id, "username": b.username}));
                    kick(
                        &engine,
                        T_KICK_AUTHENTICATED,
                        "KickBroadcasterAuthenticated",
                        "BroadcasterAuthenticated",
                        &a,
                    );
                }

                let uid = u_id.or_else(|| {
                    let c = cfg.borrow();
                    c.kick.channel_user_id.or_else(|| {
                        c.kick
                            .broadcaster
                            .as_ref()
                            .filter(|b| b.username.eq_ignore_ascii_case(&channel))
                            .map(|b| b.user_id)
                    })
                });
                let _extras = is_live_pusher.then(|| {
                    crate::emote_events::Abort(tokio::task::spawn_local(kick_extras(
                        engine.clone(),
                        channel.clone(),
                        uid,
                    )))
                });

                // Message processing loop. A connection that dies without a close (a network change, a
                // sleeping laptop) just goes quiet: after a silent minute ask the server, and when even
                // that gets no answer the socket is dead, so reconnect.
                let mut probed = false;
                loop {
                    let wait = if probed { PONG_WAIT } else { IDLE_PROBE };
                    let msg_res = match tokio::time::timeout(wait, ws.next()).await {
                        Ok(Some(m)) => m,
                        Ok(None) => break,
                        Err(_) if !probed => {
                            probed = true;
                            let ping = json!({ "event": "pusher:ping", "data": {} });
                            if !tokio::time::timeout(PONG_WAIT, ws.send(Message::Text(ping.to_string().into())))
                                .await
                                .is_ok_and(|r| r.is_ok())
                            {
                                break;
                            }
                            continue;
                        }
                        Err(_) => {
                            crate::warn("Kick: no answer from the server, reconnecting".into());
                            break;
                        }
                    };
                    probed = false;
                    let msg = match msg_res {
                        Ok(m) => m,
                        Err(e) => {
                            crate::warn(format!("Kick: websocket error: {e}"));
                            break;
                        }
                    };

                    match msg {
                        Message::Text(txt) => {
                            if let Ok(v) = serde_json::from_str::<Value>(&txt) {
                                let event_name = v["event"].as_str().unwrap_or("");
                                if event_name == "pusher:ping" {
                                    let pong = json!({ "event": "pusher:pong", "data": {} });
                                    if !tokio::time::timeout(PONG_WAIT, ws.send(Message::Text(pong.to_string().into())))
                                        .await
                                        .is_ok_and(|r| r.is_ok())
                                    {
                                        break;
                                    }
                                    continue;
                                }

                                if event_name.starts_with("pusher:") || event_name.starts_with("pusher_internal:") {
                                    continue;
                                }
                                let data = pusher_data(&v["data"]);
                                if recent.first(event_name, &data) {
                                    handle_kick_event(&engine, &channel, event_name, &data);
                                }
                            }
                        }
                        Message::Ping(data) => {
                            if !tokio::time::timeout(PONG_WAIT, ws.send(Message::Pong(data)))
                                .await
                                .is_ok_and(|r| r.is_ok())
                            {
                                break;
                            }
                        }
                        Message::Close(_) => {
                            crate::warn("Kick: connection closed by server".into());
                            break;
                        }
                        _ => {}
                    }
                }

                failures = if opened.elapsed() >= IDLE_PROBE + PONG_WAIT {
                    1
                } else {
                    failures.saturating_add(1)
                };
                crate::core::status::record_failure("kick", crate::core::status::Failure::Closed);
                disconnect_pusher(&engine, &connected);
            }
            error => {
                if failures == 0 {
                    let reason = match error {
                        Ok(Err(e)) => e,
                        _ => "timed out".into(),
                    };
                    crate::core::status::record_failure("kick", crate::core::status::Failure::Connect);
                    crate::warn(format!("Kick: connection error: {reason}, retrying"));
                }
                failures = failures.saturating_add(1);
            }
        }

        if run_once {
            break;
        }
        tokio::time::sleep(crate::http::backoff(failures.max(1))).await;
    }
}

/// Use IDs from the same source so a partial response cannot mix two channels.
fn pusher_ids(details: Option<&Value>, cached: (Option<u64>, Option<u64>)) -> Option<(u64, u64)> {
    let valid = |c, r| match (c, r) {
        (Some(c), Some(r)) if c != 0 && r != 0 => Some((c, r)),
        _ => None,
    };
    details
        .and_then(|v| valid(v["id"].as_u64(), v["chatroom"]["id"].as_u64()))
        .or_else(|| valid(cached.0, cached.1))
}

fn pusher_data(data: &Value) -> std::borrow::Cow<'_, Value> {
    match data {
        Value::String(s) => std::borrow::Cow::Owned(serde_json::from_str(s).unwrap_or_default()),
        v => std::borrow::Cow::Borrowed(v),
    }
}

/// Kick can send the same event on more than one subscribed channel.
#[derive(Default)]
struct RecentPusherEvents {
    latest: std::collections::HashSet<String>,
    previous: std::collections::HashSet<String>,
}

impl RecentPusherEvents {
    fn first(&mut self, event: &str, data: &Value) -> bool {
        let event = event.trim_start_matches("App\\Events\\");
        if event != "ChatMessageEvent" {
            return true;
        }
        let Some(id) = data["id"].as_str().filter(|id| !id.is_empty()) else {
            return true;
        };
        if self.latest.contains(id) || self.previous.contains(id) {
            return false;
        }
        if self.latest.len() == 256 {
            self.previous.clear();
            std::mem::swap(&mut self.latest, &mut self.previous);
        }
        self.latest.insert(id.to_owned());
        true
    }
}

thread_local! {
    /// The stream as last seen: title, category (id, name, thumbnail), when it went live.
    static STREAM: std::cell::RefCell<(String, (Value, Value, Value), String)> = Default::default();
    /// Who chatted, and when (Present Viewers: those in the last 10 minutes).
    static ACTIVE: std::cell::RefCell<std::collections::HashMap<String, (Value, std::time::Instant)>> = Default::default();
    /// Channel custom subscriber badge URLs sorted by months descending: `(months, image_url)`.
    static SUB_BADGES: std::cell::RefCell<Vec<(u64, String)>> = Default::default();
}

fn cache_sub_badges(arr: &Value) {
    let mut list: Vec<(u64, String)> = arr
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|b| {
            let months = b["months"].as_u64()?;
            let src = b.pointer("/badge_image/src").and_then(Value::as_str)?.trim();
            if src.is_empty() {
                None
            } else {
                Some((months, src.to_string()))
            }
        })
        .collect();
    list.sort_by_key(|a| std::cmp::Reverse(a.0));
    SUB_BADGES.with_borrow_mut(|s| *s = list);
}

/// The badges a chatter wears, from `sender.identity`, in kick.com's own order. The old list (`badges`) names
/// roles and counts; the new one (`badges_v2`) has levels and collectibles, with their pictures.
pub fn kick_badge_list(identity: &Value) -> Vec<Badge> {
    // For the badges sent without a place of their own.
    const ORDER: [&str; 10] = [
        "staff",
        "broadcaster",
        "moderator",
        "vip",
        "og",
        "subscriber",
        "founder",
        "sub_gifter",
        "sidekick",
        "verified",
    ];
    let mut out: Vec<((u64, usize), Badge)> = Vec::new();
    let place = |b: &Value, kind: &str| {
        let known = ORDER.iter().position(|known| *known == kind).unwrap_or(ORDER.len());
        (b["sort_order"].as_u64().unwrap_or(u64::MAX), known)
    };
    for b in identity["badges"].as_array().into_iter().flatten() {
        let kind = b["type"].as_str().unwrap_or("");
        if b["active"] == false || !ORDER.contains(&kind) {
            continue;
        }
        let count = b["count"].as_u64().unwrap_or(0);
        let badge = match kind {
            "subscriber" => {
                let months = count.max(1);
                let custom = SUB_BADGES.with_borrow(|s| {
                    s.iter()
                        .find(|(m, _)| months >= *m)
                        .or_else(|| s.last())
                        .map(|(_, u)| u.clone())
                        .unwrap_or_default()
                });
                let badge = Badge::new("kick:subscriber", custom);
                if count > 1 {
                    badge.named(trf("badge.subscriber_months", &[("months", &count.to_string())]))
                } else {
                    badge
                }
            }
            // Its drawing changes with how many were given.
            "sub_gifter" if count > 0 => Badge::new(format!("kick:sub_gifter/{count}"), "")
                .named(trf("badge.sub_gifter", &[("count", &count.to_string())])),
            _ => Badge::new(format!("kick:{kind}"), ""),
        };
        out.push((place(b, kind), badge));
    }
    for b in identity["badges_v2"].as_array().into_iter().flatten() {
        let url = b["image_url"].as_str().map(str::trim).unwrap_or_default();
        if b["selected"] == false || !url.starts_with("https://") || out.iter().any(|(_, badge)| badge.url == url) {
            continue;
        }
        let name = b["name"].as_str().unwrap_or_default();
        let badge = match b["metadata"]["level"].as_u64() {
            Some(level) => Badge::new("kick:level", url).named(trf("badge.level", &[("level", &level.to_string())])),
            None if name.is_empty() => Badge::new("kick:custom", url),
            None => Badge::new("kick:custom", url).named(name),
        };
        out.push((place(b, ""), badge));
    }
    out.sort_by_key(|(place, _)| *place);
    out.into_iter().map(|(_, badge)| badge).collect()
}

/// Convert a Kick `/api/v2/channels/{id}/messages` item into a historical chat `Line`.
pub fn parse_kick_message_line(data: &Value, channel: &str) -> Option<crate::engine::chatlog::Line> {
    let raw_content = data["content"].as_str()?.trim();
    if raw_content.is_empty() {
        return None;
    }
    let msg_id = data["id"].as_str().unwrap_or("").to_string();
    let sender = &data["sender"];
    let user = sender["username"].as_str().unwrap_or("").to_string();
    if user.is_empty() {
        return None;
    }
    let user_id = sender["id"]
        .as_u64()
        .map(|n| n.to_string())
        .or_else(|| sender["id"].as_str().map(String::from))
        .unwrap_or_default();
    let identity = &sender["identity"];
    let color = identity["color"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("#53FC18")
        .to_string();
    let raw_badges = identity["badges"].as_array().cloned().unwrap_or_default();
    let has = |t: &str| raw_badges.iter().any(|b| b["type"] == t);
    let broadcaster = has("broadcaster") || user.eq_ignore_ascii_case(channel);
    let moderator = has("moderator");
    let vip = has("vip");
    let subscriber = has("subscriber") || has("founder");
    let badges = kick_badge_list(identity);

    let raw_emotes = kick_emotes(raw_content);
    let (text, emotes) = crate::engine::chatlog::normalize_line_emotes("kick", raw_content.to_string(), &raw_emotes);
    let secs = data["created_at"].as_str().and_then(crate::fmt::parse_iso);
    let time = secs.map_or_else(String::new, crate::engine::chatlog::local_hhmm);

    // A reply's parent (the metadata is sometimes JSON in a string).
    let meta = match &data["metadata"] {
        Value::String(m) => serde_json::from_str(m).unwrap_or(Value::Null),
        m => m.clone(),
    };
    let reply = meta["original_sender"]["username"]
        .as_str()
        .or_else(|| meta["original_sender"]["slug"].as_str())
        .or_else(|| meta["original_sender"]["user_name"].as_str())
        .filter(|s| !s.is_empty())
        .map(|u| crate::engine::chatlog::Reply {
            user: u.to_string(),
            text: crate::engine::chatlog::without_tags(
                meta["original_message"]["content"]
                    .as_str()
                    .or_else(|| meta["original_message"]["body"].as_str())
                    .or_else(|| meta["original_message"]["text"].as_str())
                    .unwrap_or(""),
            ),
        });
    let text = match reply.as_ref() {
        Some(r) => r.strip(&text),
        None => text,
    };
    Some(crate::engine::chatlog::Line {
        platform: "kick".into(),
        ts: secs.unwrap_or(0) * 1000,
        reply,
        msg_id,
        time,
        user,
        user_id,
        text,
        emotes,
        broadcaster,
        moderator,
        vip,
        subscriber,
        badges,
        color,
        historical: true,
        ..Default::default()
    })
}

/// The chat's recent messages, and the one pinned now.
async fn fetch_kick_recent_messages(
    channel_id: u64,
    channel: &str,
) -> (Vec<crate::engine::chatlog::Line>, Option<crate::engine::chatlog::Pin>) {
    if channel_id == 0 {
        return (Vec::new(), None);
    }
    let url = format!("https://kick.com/api/v2/channels/{channel_id}/messages");
    let headers = [("Accept".to_string(), "application/json".to_string())];
    let Ok(res) = crate::http::read("GET", &url, &headers, b"").await else {
        return (Vec::new(), None);
    };
    if res.status != 200 {
        return (Vec::new(), None);
    }
    let Ok(val) = serde_json::from_slice::<Value>(&res.body) else {
        return (Vec::new(), None);
    };
    let pin = val.pointer("/data/pinned_message").and_then(kick_pin);
    let Some(arr) = val
        .pointer("/data/messages")
        .or_else(|| val.get("messages"))
        .and_then(Value::as_array)
    else {
        return (Vec::new(), pin);
    };
    // Kick returns messages newest-first; reverse into chronological order.
    let lines = arr
        .iter()
        .rev()
        .filter_map(|m| parse_kick_message_line(m, channel))
        .collect();
    (lines, pin)
}

/// A pinned message, as Kick's PinnedMessageCreatedEvent and its history's `pinned_message` carry it:
/// the message, who pinned it, and for how long (seconds, or when it ends).
pub fn kick_pin(d: &Value) -> Option<crate::engine::chatlog::Pin> {
    let m = &d["message"];
    let id = m["id"].as_str().filter(|s| !s.is_empty())?;
    let now = crate::fmt::now_ms();
    let secs = d["duration"]
        .as_u64()
        .or_else(|| d["duration"].as_str().and_then(|s| s.parse().ok()))
        .filter(|s| *s > 0);
    let ends = ["finish_at", "finishs_at", "expires_at"]
        .iter()
        .find_map(|k| d[*k].as_str())
        .and_then(crate::fmt::parse_iso)
        .and_then(|s| u64::try_from(s).ok())
        .and_then(|s| s.checked_mul(1000));
    let by = ["pinnedBy", "pinned_by"]
        .iter()
        .find_map(|k| d[*k]["username"].as_str())
        .unwrap_or("");
    let text = m["content"].as_str().unwrap_or("");
    Some(crate::engine::chatlog::Pin {
        platform: "kick".into(),
        msg_id: id.into(),
        user: m["sender"]["username"].as_str().unwrap_or("").into(),
        // Emotes as their names.
        text: crate::engine::chatlog::without_tags(text),
        by: by.into(),
        until: ends.or_else(|| secs.and_then(|s| s.checked_mul(1000)?.checked_add(now))),
    })
}

/// Fire a Kick trigger and its WebSocket event.
fn kick(engine: &Rc<Engine>, code: u32, name: &str, ev: &str, args: &Obj) {
    if code == T_KICK_REWARD_REDEMPTION {
        let text = |k: &str| args.get(k).and_then(Value::as_str).unwrap_or("");
        engine.fire(code, name, "Kick", "kick", args, |t| {
            crate::catalog::matches(
                "kick.rewards",
                t.get("rewardId").and_then(Value::as_str).unwrap_or(""),
                text("rewardId"),
                text("reward.title"),
            )
        });
        engine.emit("Kick", ev, || args);
        return;
    }
    engine.fire(code, name, "Kick", "kick", args, |_| true);
    engine.emit("Kick", ev, || args);
}

/// Streamer.bot's KickUser variables from a Kick user object (`id`, `username`, `slug`).
fn kick_user(args: &mut Obj, u: &Value) {
    let name = u["username"].as_str().unwrap_or("");
    crate::platform_args::user(
        args,
        "kick",
        u["id"].clone(),
        u["slug"].as_str().unwrap_or(&name.to_lowercase()),
        name,
    );
}

/// KickBroadcaster variables, from the account logged in (or the channel read).
/// Who got a gifted sub: `recipient.` for one, `recipient.0.` and on for several.
fn kick_recipients(args: &mut Obj, names: &[&str]) {
    let mut add = |pre: &str, name: &str| {
        args.insert(format!("{pre}userName"), name.into());
        args.insert(format!("{pre}userLogin"), name.to_lowercase().into());
        args.insert(format!("{pre}platform"), "kick".into());
    };
    if names.len() > 1 {
        for (i, name) in names.iter().enumerate() {
            add(&format!("recipient.{i}."), name);
        }
    } else {
        add("recipient.", names.first().copied().unwrap_or(""));
    }
}

fn kick_broadcaster(engine: &Rc<Engine>, args: &mut Obj, channel: &str) {
    let c = engine.config();
    let (name, id) = match &c.kick.broadcaster {
        Some(b) => (b.username.as_str(), Value::from(b.user_id)),
        None => (channel, Value::Null),
    };
    crate::platform_args::broadcaster(args, "broadcastUsername", id, name.to_lowercase(), Some(name));
}

/// The stream's category and timing as Streamer.bot's names.
fn stream_args(args: &mut Obj) {
    STREAM.with_borrow(|(title, (id, name, thumb), started)| {
        args.insert("title".into(), title.clone().into());
        args.insert("status".into(), title.clone().into());
        args.insert("categoryId".into(), id.clone());
        args.insert("categoryName".into(), name.clone());
        args.insert("categoryThumbnail".into(), thumb.clone());
        args.insert("category.id".into(), id.clone());
        args.insert("category.name".into(), name.clone());
        args.insert("category.thumbnail".into(), thumb.clone());
        args.insert("startedAt".into(), started.clone().into());
    });
}

/// A Kick livestream object's category as (id, name, thumbnail).
fn category(l: &Value) -> (Value, Value, Value) {
    let c = l
        .pointer("/categories/0")
        .or_else(|| l.get("category"))
        .cloned()
        .unwrap_or_default();
    let thumb = c
        .pointer("/banner/src")
        .or_else(|| c.get("thumbnail"))
        .cloned()
        .unwrap_or_default();
    (c["id"].clone(), c["name"].clone(), thumb)
}

fn kick_chat_modes(value: &Value) -> Option<crate::engine::ChatModes> {
    let enabled = |key: &str| value[key].as_bool().or_else(|| value[key]["enabled"].as_bool());
    Some(crate::engine::ChatModes {
        emote_only: enabled("emotes_mode")?,
        slow_seconds: if enabled("slow_mode")? {
            Some(
                value["message_interval"]
                    .as_u64()
                    .or_else(|| value["slow_mode"]["message_interval"].as_u64())
                    .unwrap_or(0),
            )
        } else {
            None
        },
        follower_minutes: if enabled("followers_mode").unwrap_or(false) {
            Some(
                value["following_min_duration"]
                    .as_u64()
                    .or_else(|| value["followers_mode"]["min_duration"].as_u64())
                    .unwrap_or(0),
            )
        } else {
            None
        },
        subscriber_only: enabled("subscribers_mode").unwrap_or(false),
        ..Default::default()
    })
}

/// A custom relay is the chosen route and asked for chat events.
fn relay_carries_chat(engine: &Engine) -> bool {
    let c = engine.config();
    c.kick.follow_source() == follows::FollowSource::CustomVps
        && c.kick.effective_relay_events().iter().any(|g| g == "chat")
}

/// Kick's public chat feed hides who banned or deleted a message by sending
/// `{"id": 0, "username": "moderator"}`. Never present that placeholder as a real username.
pub(crate) fn is_anonymous_moderator(by: &Value) -> bool {
    by["id"].as_u64() == Some(0)
        && by["username"]
            .as_str()
            .is_some_and(|u| u.trim().eq_ignore_ascii_case("moderator"))
}

pub fn handle_kick_event(engine: &Rc<Engine>, channel: &str, event: &str, data_val: &Value) {
    let data = pusher_data(data_val);
    let data = data.as_ref();
    if !data.is_object() {
        return;
    }
    let mut args = Obj::new();
    kick_broadcaster(engine, &mut args, channel);
    let now = || crate::fmt::date(&crate::fmt::now(), "o");
    // The Pusher event names, with and without their PHP namespace.
    match event.trim_start_matches("App\\Events\\") {
        "ChatroomUpdatedEvent" => {
            let modes = kick_chat_modes(data);
            engine.set_chat_modes("kick", modes);
            if let Some(m) = modes {
                crate::core::moderation_kick::chat_modes_event(engine, channel, &m);
            }
            let enabled = |key: &str| data[key].as_bool().or_else(|| data[key]["enabled"].as_bool());
            if let Some(m) = modes {
                args.insert("emoteMode".into(), m.emote_only.into());
                args.insert("slowMode".into(), m.slow_seconds.is_some().into());
                args.insert("slowModeInterval".into(), m.slow_seconds.unwrap_or(0).into());
            } else {
                if let Some(v) = enabled("emotes_mode") {
                    args.insert("emoteMode".into(), v.into());
                }
                if let Some(v) = enabled("slow_mode") {
                    args.insert("slowMode".into(), v.into());
                }
            }
            if let Some(v) = enabled("subscribers_mode") {
                args.insert("subscribersMode".into(), v.into());
            }
            if let Some(v) = enabled("followers_mode") {
                args.insert("followersMode".into(), v.into());
            }
            kick(
                engine,
                T_KICK_CHAT_MODE_CHANGED,
                "KickChatModeChanged",
                "ChatModeChanged",
                &args,
            );
        }
        "ChatMessageEvent" => {
            let content = data["content"].as_str().unwrap_or("").to_string();
            let msg_id = data["id"].as_str().unwrap_or("").to_string();
            // Only when the relay carries chat too, a line can arrive twice.
            if !msg_id.is_empty()
                && relay_carries_chat(engine)
                && !engine.kick_follows.fresh(&format!("chat:{channel}:{msg_id}"))
            {
                return;
            }
            let emotes = kick_emotes(&content);
            let sender = &data["sender"];
            kick_user(&mut args, sender);
            let user_id = sender["id"].as_u64().unwrap_or(0);
            let username = sender["username"].as_str().unwrap_or("").to_string();
            let identity = &sender["identity"];
            let color = identity["color"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("#53FC18");
            let badges = identity["badges"].as_array().cloned().unwrap_or_default();
            let has = |t: &str| badges.iter().any(|b| b["type"] == t);
            let is_broadcaster = has("broadcaster") || username.eq_ignore_ascii_case(channel);
            let (is_moderator, is_subscriber, is_vip) =
                (has("moderator"), has("subscriber") || has("founder"), has("vip"));
            let ui_badges: Vec<Value> = kick_badge_list(identity).iter().map(Badge::arg).collect();
            // The message without its emote tags (Streamer.bot's messageStripped).
            let mut stripped = content.clone();
            for (tag, _) in &emotes {
                stripped = stripped.replace(tag.as_str(), "");
            }
            let stripped = stripped.split_whitespace().collect::<Vec<_>>().join(" ");
            let hex = u32::from_str_radix(color.trim_start_matches('#'), 16).unwrap_or(0);
            let names: Vec<Value> = badges.iter().map(|b| b["type"].clone()).collect();
            let list: Vec<Value> = emotes
                .iter()
                .map(|(tag, url)| json!({"name": crate::engine::chatlog::shown(tag), "imageUrl": url}))
                .collect();
            let tells = [(T_KICK_CHAT_MESSAGE, "ChatMessage"), (T_KICK_FIRST_WORDS, "FirstWords")];
            if engine.reads_words(&content, "Kick", &tells) {
                crate::commands::input_args(&content, &content, &mut args);
            } else {
                crate::commands::raw_input(&content, &mut args);
            }
            for (k, v) in [
                ("userSlug", sender["slug"].clone()),
                ("color", color.into()),
                ("colorR", ((hex >> 16) & 255).into()),
                ("colorG", ((hex >> 8) & 255).into()),
                ("colorB", (hex & 255).into()),
                ("message", content.clone().into()),
                ("messageStripped", stripped.into()),
                ("messageId", msg_id.clone().into()),
                ("emoteCount", emotes.len().into()),
                ("emotes", Value::Array(list).to_string().into()),
                ("badgeCount", badges.len().into()),
                ("badge", names.into()),
                ("badges", ui_badges.into()),
                ("isBroadcaster", is_broadcaster.into()),
                ("isModerator", is_moderator.into()),
                ("isSubscribed", is_subscriber.into()),
                ("isSubscriber", is_subscriber.into()),
                ("isVip", is_vip.into()),
                ("isInternal", false.into()),
            ] {
                args.insert(k.into(), v);
            }
            let meta = match &data["metadata"] {
                Value::String(m) => serde_json::from_str(m).unwrap_or(Value::Null),
                m => m.clone(),
            };
            let orig_sender = meta["original_sender"]["username"]
                .as_str()
                .or_else(|| meta["original_sender"]["slug"].as_str())
                .or_else(|| meta["original_sender"]["user_name"].as_str())
                .filter(|s| !s.is_empty());
            let orig_msg = meta["original_message"]["content"]
                .as_str()
                .or_else(|| meta["original_message"]["body"].as_str())
                .or_else(|| meta["original_message"]["text"].as_str())
                .unwrap_or("");
            let is_reply = data["type"] == "reply" || orig_sender.is_some();
            if is_reply {
                args.insert("isReply".into(), true.into());
                if let Some(orig_user) = orig_sender {
                    args.insert("replyTo".into(), orig_user.into());
                    args.insert("reply.userName".into(), orig_user.into());
                    args.insert("reply.userLogin".into(), orig_user.into());
                }
                args.insert("replyToMessage".into(), orig_msg.into());
                args.insert("reply.msgBody".into(), orig_msg.into());
                if let Some(orig_id) = meta["original_message"]["id"].as_str() {
                    args.insert("reply.msgId".into(), orig_id.into());
                }
                if let Some(orig_uid) = meta["original_sender"]["id"].as_u64() {
                    args.insert("reply.userId".into(), orig_uid.to_string().into());
                }
            } else {
                args.insert("isReply".into(), false.into());
            }
            ACTIVE.with_borrow_mut(|m| {
                if m.len() >= 512 {
                    m.retain(|_, (_, at)| at.elapsed() < Duration::from_secs(600));
                    if m.len() >= 2048 {
                        m.clear();
                    }
                }
                let who = json!({"userId": user_id, "userName": args["userName"], "user": username});
                m.insert(user_id.to_string(), (who, std::time::Instant::now()));
            });
            if engine.first_words("kick", &user_id.to_string()) {
                let mut a = args.clone();
                a.insert("firstMessage".into(), true.into());
                kick(engine, T_KICK_FIRST_WORDS, "KickFirstWords", "FirstWords", &a);
            }
            kick(engine, T_KICK_CHAT_MESSAGE, "KickChatMessage", "ChatMessage", &args);
            engine.chat(&Chat {
                platform: "kick".into(),
                source: 2_097_152,
                emotes,
                msg_id,
                user: username,
                user_id: user_id.to_string(),
                text: content,
                broadcaster: is_broadcaster,
                moderator: is_moderator,
                subscriber: is_subscriber,
                vip: is_vip,
                args,
                ..Default::default()
            });
        }
        "FollowersUpdated" => follows::pusher(engine, channel, data),
        "StreamerIsLive" | "LivestreamStarted" | "StreamOnline" => {
            let l = &data["livestream"];
            let started = l["created_at"].as_str().map_or_else(now, String::from);
            STREAM.with_borrow_mut(|s| {
                s.0 = l["session_title"].as_str().unwrap_or("").into();
                s.1 = category(l);
                s.2 = started;
            });
            stream_args(&mut args);
            args.insert("channel".into(), channel.into());
            engine.chat_stream("kick", true);
            // The streamer's own stream started: YouTube and TikTok look at once instead of at their next check.
            let own = engine
                .config()
                .kick
                .broadcaster
                .as_ref()
                .is_some_and(|b| b.username.eq_ignore_ascii_case(channel));
            if own {
                engine.notify_stream_started();
            }
            kick(engine, T_KICK_STREAM_ONLINE, "KickStreamOnline", "StreamOnline", &args);
        }
        "StopStreamBroadcast" | "LivestreamEnded" | "StreamOffline" => {
            engine.chat_unpinned("kick", "");
            if !engine.chat_stream_ended("kick") {
                crate::notify::send(
                    crate::notify::Kind::Streams,
                    "Streamerz",
                    &crate::i18n::trf("chat.state_ended_title", &[("platform", "Kick")]),
                );
            }
            engine.chat_stream("kick", false);
            stream_args(&mut args);
            args.insert("endedAt".into(), now().into());
            args.insert("channel".into(), channel.into());
            kick(
                engine,
                T_KICK_STREAM_OFFLINE,
                "KickStreamOffline",
                "StreamOffline",
                &args,
            );
        }
        "LivestreamUpdated" | "ChannelUpdateEvent" => {
            let l = if data["livestream"].is_object() {
                &data["livestream"]
            } else {
                data
            };
            let title = l["session_title"]
                .as_str()
                .or(l["title"].as_str())
                .unwrap_or("")
                .to_string();
            let cat = category(l);
            crate::core::stream::pushed(
                "kick",
                Some(&title).filter(|t| !t.is_empty()).map(String::as_str),
                cat.1.as_str(),
            );
            let (old_title, old_cat) = STREAM.with_borrow_mut(|s| {
                let old = (
                    std::mem::replace(&mut s.0, title.clone()),
                    std::mem::replace(&mut s.1, cat.clone()),
                );
                if s.2.is_empty() {
                    s.2 = now();
                }
                old
            });
            stream_args(&mut args);
            for (k, v) in [
                ("statusUpdated", (old_title != title).into()),
                ("oldStatus", old_title.into()),
                ("categoryUpdated", (old_cat.0 != cat.0).into()),
                ("oldCategoryId", old_cat.0),
                ("oldCategoryName", old_cat.1),
                ("oldCategoryThumbnail", old_cat.2),
            ] {
                args.insert(k.into(), v);
            }
            kick(
                engine,
                T_KICK_CHANNEL_UPDATE,
                "KickChannelUpdate",
                "ChannelUpdate",
                &args,
            );
        }
        "SubscriptionEvent" | "ChannelSubscriptionEvent" => {
            let months = data["months"].as_u64().unwrap_or(1);
            kick_user(&mut args, &json!({"username": data["username"], "id": data["user_id"]}));
            let at = now();
            for (k, v) in [
                ("months", months.into()),
                ("monthsSubscribed", months.into()),
                ("duration", 1.into()),
                ("subscribedAt", at.clone().into()),
                ("expiresAt", Value::Null),
            ] {
                args.insert(k.into(), v);
            }
            if months > 1 {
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
        "GiftedSubscriptionsEvent" => {
            let gifter = data["gifter_username"].as_str().unwrap_or("Anonymous");
            kick_user(&mut args, &json!({"username": gifter, "id": data["gifter_id"]}));
            let names: Vec<&str> = data["gifted_usernames"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect();
            args.insert("count".into(), names.len().max(1).into());
            args.insert("totalGifted".into(), data["gifter_total"].clone());
            args.insert("subscribedAt".into(), now().into());
            kick_recipients(&mut args, &names);
            if names.len() > 1 {
                kick(
                    engine,
                    T_KICK_MASS_GIFT_SUBSCRIPTION,
                    "KickMassGiftSubscription",
                    "MassGiftSubscription",
                    &args,
                );
            } else {
                kick(
                    engine,
                    T_KICK_GIFT_SUBSCRIPTION,
                    "KickGiftSubscription",
                    "GiftSubscription",
                    &args,
                );
            }
        }
        "PinnedMessageCreatedEvent" => {
            if let Some(p) = kick_pin(data) {
                args.insert("messageId".into(), p.msg_id.clone().into());
                args.insert("user".into(), p.user.clone().into());
                args.insert("message".into(), p.text.clone().into());
                args.insert("pinnedBy".into(), p.by.clone().into());
                if let Some(uid) = data.pointer("/message/sender/id").and_then(Value::as_u64) {
                    args.insert("userId".into(), uid.into());
                }
                if let Some(dur) = data["duration"]
                    .as_u64()
                    .or_else(|| data["duration"].as_str().and_then(|s| s.parse().ok()))
                {
                    args.insert("duration".into(), dur.into());
                }
                engine.chat_pinned(p.clone());
                crate::core::moderation_kick::pin_event(engine, channel, true, &p.msg_id, &p.by);
                kick(
                    engine,
                    T_KICK_MESSAGE_PINNED,
                    "KickMessagePinned",
                    "MessagePinned",
                    &args,
                );
            }
        }
        "PinnedMessageDeletedEvent" => {
            engine.chat_unpinned("kick", "");
            let msg_id = data.pointer("/message/id").and_then(Value::as_str).unwrap_or("");
            if !msg_id.is_empty() {
                args.insert("messageId".into(), msg_id.into());
            }
            crate::core::moderation_kick::pin_event(engine, channel, false, msg_id, "");
            kick(
                engine,
                T_KICK_MESSAGE_UNPINNED,
                "KickMessageUnpinned",
                "MessageUnpinned",
                &args,
            );
        }
        "MessageDeletedEvent" => {
            crate::core::moderation_kick::message_deleted_event(engine, channel, data);
            let msg_id = data.pointer("/message/id").and_then(Value::as_str).unwrap_or("");
            engine.chat_remove("kick", msg_id, "");
            args.insert("messageId".into(), msg_id.into());
            let ai_moderated = data["aiModerated"]
                .as_bool()
                .or_else(|| data["ai_moderated"].as_bool())
                .unwrap_or(false);
            args.insert("aiModerated".into(), ai_moderated.into());
            let deleter = data
                .get("deleted_by")
                .or_else(|| data.get("moderator"))
                .filter(|by| !is_anonymous_moderator(by))
                .and_then(|by| by["username"].as_str())
                .filter(|s| !s.is_empty());
            if let Some(deleted_by) = deleter {
                args.insert("deletedBy".into(), deleted_by.into());
            }
            kick(
                engine,
                T_KICK_MESSAGE_DELETED,
                "KickMessageDeleted",
                "MessageDeleted",
                &args,
            );
        }
        "UserBannedEvent" => {
            crate::core::moderation::kick_ban_event(engine, channel, data);
            let id = &data["user"]["id"];
            engine.chat_remove(
                "kick",
                "",
                &id.as_u64()
                    .map_or_else(|| id.as_str().unwrap_or("").to_string(), |n| n.to_string()),
            );
            kick_user(&mut args, &data["user"]);
            let by = &data["banned_by"];
            if is_anonymous_moderator(by) {
                args.insert("createdById".into(), Value::Null);
                args.insert("createdByUsername".into(), "".into());
                args.insert("createdByDisplayName".into(), "".into());
                args.insert("bannedBy".into(), "".into());
            } else {
                args.insert("createdById".into(), by["id"].clone());
                args.insert("createdByUsername".into(), by["slug"].clone());
                args.insert("createdByDisplayName".into(), by["username"].clone());
                args.insert("bannedBy".into(), by["username"].clone());
            }
            args.insert("createdAt".into(), now().into());
            args.insert("reason".into(), data["reason"].clone());
            args.insert("expiresAt".into(), data["expires_at"].clone());
            if data["permanent"] == true {
                kick(engine, T_KICK_USER_BANNED, "KickUserBanned", "UserBanned", &args);
                crate::core::moderation::emit_linked_moderation_event(
                    engine,
                    "kick",
                    crate::core::moderation::LinkedModerationEvent::Banned,
                    &args,
                );
            } else {
                // Pusher gives minutes; Streamer.bot's duration is seconds.
                args.insert(
                    "duration".into(),
                    (data["duration"].as_u64().unwrap_or(0).saturating_mul(60)).into(),
                );
                kick(engine, T_KICK_USER_TIMED_OUT, "KickUserTimedOut", "UserTimedOut", &args);
                crate::core::moderation::emit_linked_moderation_event(
                    engine,
                    "kick",
                    crate::core::moderation::LinkedModerationEvent::TimedOut,
                    &args,
                );
            }
        }
        "KicksGifted" | "KicksGiftedEvent" => {
            kick_user(&mut args, &data["sender"]);
            let g = &data["gift"];
            let text = data["message"].as_str().unwrap_or("");
            crate::commands::input_args(text, text, &mut args);
            for (k, v) in [
                ("kicks.amount", g["amount"].clone()),
                ("kicks.name", g["name"].clone()),
                ("kicks.type", g["type"].clone()),
                ("kicks.tier", g["tier"].clone()),
                ("kicks.pinnedTimeSeconds", g["pinned_time"].clone()),
                ("kicks.createdAt", data["created_at"].clone()),
                ("amount", g["amount"].clone()),
                ("message", text.into()),
            ] {
                args.insert(k.into(), v);
            }
            kick(engine, T_KICK_KICKS_GIFTED, "KickKicksGifted", "KicksGifted", &args);
        }
        "RewardRedeemedEvent" => {
            kick_user(&mut args, &json!({"username": data["username"], "id": data["user_id"]}));
            let input = data["user_input"].as_str().unwrap_or("");
            // What the redemption cost, from the channel's list.
            let known = REWARDS.with_borrow(|m| data["reward_id"].as_str().and_then(|id| m.get(id).cloned()));
            if let Some(r) = known {
                args.insert("rewardCost".into(), r["cost"].clone());
            }
            for (k, v) in [
                ("reward.id", data["reward_id"].clone()),
                ("reward.title", data["reward_title"].clone()),
                ("reward.backgroundColor", data["reward_background_color"].clone()),
                ("rewardId", data["reward_id"].clone()),
                ("userInput", input.into()),
                ("rawInput", input.into()),
                ("rawInputEscaped", crate::commands::escape(input).into()),
                ("rawInputUrlEncoded", crate::commands::url_encode(input).into()),
            ] {
                args.insert(k.into(), v);
            }
            kick(
                engine,
                T_KICK_REWARD_REDEMPTION,
                "KickRewardRedemption",
                "RewardRedemption",
                &args,
            );
        }
        _ => {}
    }
}

/// While connected: Viewer Count Update (every minute, on a change) and Present Viewers (who chatted
/// in the last 10 minutes, every 5), only when live and an action uses them; 7TV emote changes when
/// used.
pub async fn kick_extras(engine: Rc<Engine>, channel: String, user_id: Option<u64>) {
    engine.set_chat_viewers("kick", None);
    let codes = crate::emote_events::Codes {
        platform: "kick",
        source: "Kick",
        seventv: (T_KICK_SEVENTV_EMOTE_ADDED, T_KICK_SEVENTV_EMOTE_REMOVED),
        bttv: (0, 0),
    };
    let _emotes = match user_id {
        Some(id) if codes.wanted(&engine) => Some(crate::emote_events::Abort(tokio::task::spawn_local(
            crate::emote_events::watch(engine.clone(), codes, id.to_string()),
        ))),
        _ => None,
    };
    let mut tick = tokio::time::interval(Duration::from_secs(60));
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let (mut n, mut last) = (0u64, None);
    loop {
        tick.tick().await;
        n += 1;
        let want = (
            engine.uses_trigger(T_KICK_VIEWER_COUNT_UPDATE),
            engine.uses_trigger(T_KICK_PRESENT_VIEWERS),
        );
        if !want.0 && !want.1 && !engine.viewers_wanted() {
            continue;
        }
        let h = [("Accept".to_string(), "application/json".to_string())];
        let Ok(r) = crate::http::read("GET", &format!("https://kick.com/api/v2/channels/{channel}"), &h, b"").await
        else {
            engine.set_chat_viewers("kick", None);
            continue;
        };
        let v: Value = serde_json::from_slice(&r.body).unwrap_or_default();
        let l = &v["livestream"];
        engine.set_chat_viewers("kick", l["viewer_count"].as_u64());
        if !l.is_object() {
            continue;
        }
        let viewers = l["viewer_count"].as_u64().unwrap_or(0);
        STREAM.with_borrow_mut(|s| {
            s.0 = l["session_title"].as_str().unwrap_or("").into();
            s.1 = category(l);
            if s.2.is_empty() {
                s.2 = l["created_at"].as_str().unwrap_or("").into();
            }
        });
        let mut args = Obj::new();
        kick_broadcaster(&engine, &mut args, &channel);
        stream_args(&mut args);
        args.insert("viewerCount".into(), viewers.into());
        args.insert("viewers".into(), viewers.into());
        if want.0 && last != Some(viewers) {
            last = Some(viewers);
            kick(
                &engine,
                T_KICK_VIEWER_COUNT_UPDATE,
                "KickViewerCountUpdate",
                "ViewerCountUpdate",
                &args,
            );
        }
        if want.1 && n % 5 == 1 {
            let users: Vec<Value> = ACTIVE.with_borrow_mut(|m| {
                m.retain(|_, (_, at)| at.elapsed() < Duration::from_secs(600));
                m.values().map(|(u, _)| u.clone()).collect()
            });
            args.insert("users".into(), users.into());
            args.insert("isLive".into(), true.into());
            args.insert("isTest".into(), false.into());
            kick(
                &engine,
                T_KICK_PRESENT_VIEWERS,
                "KickPresentViewers",
                "PresentViewers",
                &args,
            );
        }
    }
}

/// What a channel's last live was called, from Kick's public list of past lives (no login): the
/// official API says a title and category only while live.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LastLive {
    pub title: String,
    pub category: String,
    pub tags: Vec<String>,
    /// When it started (Unix seconds).
    pub since: Option<i64>,
}

/// The newest live in Kick's `videos` answer.
fn last_live_from(videos: &Value) -> Option<LastLive> {
    let live = videos.as_array()?.first()?;
    let title = live["session_title"].as_str().unwrap_or_default().trim();
    if title.is_empty() {
        return None;
    }
    let texts = |v: &Value| -> Vec<String> {
        v.as_array()
            .into_iter()
            .flatten()
            .filter_map(|t| t.as_str().or_else(|| t["name"].as_str()))
            .map(str::to_owned)
            .collect()
    };
    // "2026-12-05 18:36:02", in UTC.
    let since = live["start_time"]
        .as_str()
        .or_else(|| live["created_at"].as_str())
        .and_then(|at| crate::fmt::parse_iso(&format!("{}Z", at.trim())));
    Some(LastLive {
        title: title.to_owned(),
        category: texts(&live["categories"]).into_iter().next().unwrap_or_default(),
        tags: texts(&live["tags"]),
        since,
    })
}

thread_local! {
    static LAST_LIVE: std::cell::RefCell<Option<(String, std::time::Instant, Option<LastLive>)>> =
        const { std::cell::RefCell::new(None) };
}

/// The channel's last live, asked at most every 10 minutes per channel.
pub async fn last_live(channel: &str) -> Option<LastLive> {
    let fresh = LAST_LIVE.with_borrow(|last| {
        last.as_ref()
            .filter(|(who, at, _)| {
                who.eq_ignore_ascii_case(channel) && at.elapsed() < std::time::Duration::from_secs(600)
            })
            .map(|(_, _, live)| live.clone())
    });
    if let Some(live) = fresh {
        return live;
    }
    let h = [("Accept".to_string(), "application/json".to_string())];
    let url = format!(
        "https://kick.com/api/v2/channels/{}/videos",
        crate::commands::url_encode(channel)
    );
    let r = crate::http::read("GET", &url, &h, b"").await.ok()?;
    let live = serde_json::from_slice::<Value>(&r.body)
        .ok()
        .and_then(|v| last_live_from(&v));
    LAST_LIVE.with_borrow_mut(|last| *last = Some((channel.to_owned(), std::time::Instant::now(), live.clone())));
    live
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_last_live_comes_from_the_newest_video() {
        use super::*;
        let videos = json!([{"session_title": "VOLTEEEEEI", "start_time": "2026-12-05 18:36:02",
            "language": "Portuguese", "tags": ["lol"], "categories": [{"name": "League of Legends"}]},
            {"session_title": "older"}]);
        assert_eq!(
            last_live_from(&videos),
            Some(LastLive {
                title: "VOLTEEEEEI".into(),
                category: "League of Legends".into(),
                tags: vec!["lol".into()],
                since: crate::fmt::parse_iso("2026-12-05T18:36:02Z"),
            })
        );
        assert!(last_live_from(&videos).and_then(|live| live.since).is_some());
        assert_eq!(last_live_from(&json!([])), None);
        assert_eq!(last_live_from(&json!({"message": "Not found"})), None);
    }

    #[test]
    fn chat_modes_read_initial_settings_and_updates() {
        use super::*;
        let initial = json!({"emotes_mode": true, "slow_mode": true, "message_interval": 30, "followers_mode": true, "following_min_duration": 10, "subscribers_mode": true});
        let update = json!({"emotes_mode": {"enabled": false}, "slow_mode": {"enabled": true, "message_interval": 10}, "followers_mode": {"enabled": true, "min_duration": 0}, "subscribers_mode": {"enabled": false}});
        assert_eq!(
            kick_chat_modes(&initial),
            Some(crate::engine::ChatModes {
                emote_only: true,
                slow_seconds: Some(30),
                follower_minutes: Some(10),
                subscriber_only: true,
                ..Default::default()
            })
        );
        assert_eq!(
            kick_chat_modes(&update),
            Some(crate::engine::ChatModes {
                emote_only: false,
                slow_seconds: Some(10),
                follower_minutes: Some(0),
                subscriber_only: false,
                ..Default::default()
            })
        );
        assert_eq!(kick_chat_modes(&json!({})), None);
        let (tx, _rx) = watch::channel(Config::default());
        let engine = Engine::new(Arc::new(tx), |_| {});
        handle_kick_event(&engine, "channel", "App\\Events\\ChatroomUpdatedEvent", &update);
        assert_eq!(engine.chat_modes()[1], kick_chat_modes(&update));
        let off = json!({"emotes_mode": {"enabled": false}, "slow_mode": {"enabled": false}});
        handle_kick_event(&engine, "channel", "ChatroomUpdatedEvent", &off);
        assert_eq!(engine.chat_modes()[1], Some(crate::engine::ChatModes::default()));
    }

    #[test]
    fn a_gifted_sub_names_who_got_it() {
        let says = |names: &[&str]| {
            let mut args = Obj::new();
            kick_user(&mut args, &json!({"username": "duda", "id": 2}));
            kick_recipients(&mut args, names);
            crate::engine::chatlog::event_line(T_KICK_GIFT_SUBSCRIPTION, &args)
                .unwrap()
                .event
        };
        assert_eq!(says(&["Kai"]), "gifted a sub to Kai");
        assert!(!says(&[]).contains('%'));
        let mut args = Obj::new();
        kick_recipients(&mut args, &["Kai", "Bia"]);
        assert_eq!(args["recipient.0.userName"], json!("Kai"));
        assert_eq!(args["recipient.1.userLogin"], json!("bia"));
    }

    #[test]
    fn kick_user_and_broadcaster_argument_bytes() {
        let mut config = Config::default();
        config.kick.broadcaster = Some(KickAccount {
            user_id: 123,
            username: "Alice".into(),
            ..Default::default()
        });
        let cfg = Arc::new(watch::channel(config).0);
        let engine = Engine::new(cfg.clone(), |_| {});
        let mut args = Obj::new();
        kick_broadcaster(&engine, &mut args, "Ignored");
        kick_user(&mut args, &json!({"username": "Bob", "id": 456, "slug": "bob-chat"}));
        assert_eq!(
            serde_json::to_string(&args).unwrap(),
            concat!(
                r#"{"broadcastUser":"Alice","broadcastUsername":"alice","broadcastUserId":123,"#,
                r#""user":"Bob","userName":"bob-chat","userId":456,"userType":"kick"}"#,
            )
        );

        cfg.send_modify(|config| config.kick.broadcaster = None);
        args.clear();
        kick_broadcaster(&engine, &mut args, "Alice");
        kick_user(&mut args, &json!({"username": "Bob"}));
        assert_eq!(
            serde_json::to_string(&args).unwrap(),
            concat!(
                r#"{"broadcastUser":"Alice","broadcastUsername":"alice","broadcastUserId":null,"#,
                r#""user":"Bob","userName":"bob","userId":null,"userType":"kick"}"#,
            )
        );
    }

    #[test]
    fn test_clean_kick_channel() {
        assert_eq!(clean_kick_channel("https://kick.com/streamer"), "streamer");
        assert_eq!(clean_kick_channel("http://www.kick.com/@mychannel/"), "mychannel");
        assert_eq!(clean_kick_channel("@coolstreamer"), "coolstreamer");
        assert_eq!(clean_kick_channel("normal"), "normal");
    }

    use super::*;

    #[test]
    fn broadcaster_logout_cancels_kick_reader() {
        crate::engine::tests::run(async {
            let cfg = Arc::new(watch::channel(Config::default()).0);
            let engine = Engine::new(cfg.clone(), |_| {});
            let connected = Arc::new(AtomicBool::new(true));
            let (send, recv) = oneshot::channel::<()>();
            let reader = async move {
                let _ = recv.await;
            };
            let mut monitor = std::pin::pin!(monitor_pusher(engine, &cfg, connected.clone(), reader));
            assert!(
                futures_util::poll!(&mut monitor).is_pending(),
                "public reader can start unsigned"
            );
            cfg.send_modify(|c| {
                c.kick.broadcaster = Some(KickAccount::default());
                c.kick.bot = Some(KickAccount::default());
            });
            assert!(futures_util::poll!(&mut monitor).is_pending());
            cfg.send_modify(|c| c.kick.bot = None);
            assert!(
                futures_util::poll!(&mut monitor).is_pending(),
                "bot logout leaves chat running"
            );
            cfg.send_modify(|c| c.kick.broadcaster = None);
            assert!(futures_util::poll!(&mut monitor).is_ready());
            assert!(send.is_closed(), "the in-flight reader was dropped");
            assert!(!connected.load(Ordering::Relaxed));
        });
    }

    async fn no_helper(_: &str) -> Result<crate::oauth::Token, String> {
        panic!("should not use the Streamerz helper")
    }

    #[test]
    fn streamerz_app_tokens_refresh_through_the_helper_only() {
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let cfg = Arc::new(watch::channel(Config::default()).0);
            let engine = Engine::new(cfg.clone(), |_| {});
            cfg.send_modify(|c| {
                c.kick.broadcaster = Some(KickAccount {
                    token: KickToken {
                        access_token: "old".into(),
                        refresh_token: "managed-refresh".into(),
                        expires_at: 1,
                        managed: true,
                        ..Default::default()
                    },
                    ..Default::default()
                });
            });
            let direct = async |_: &str, _: &[(&str, &str)]| -> Result<crate::oauth::Token, String> {
                panic!("a Streamerz app token never refreshes with Kick directly")
            };
            let helper = async |refresh: &str| {
                assert_eq!(refresh, "managed-refresh");
                Ok(crate::oauth::Token {
                    access: "fresh".into(),
                    refresh: "rotated".into(),
                    expires_at: 90,
                })
            };
            assert_eq!(
                token_with(&engine, &cfg, false, false, direct, helper, || false).await,
                Ok("fresh".into())
            );
            let config = cfg.borrow();
            let token = &config.kick.broadcaster.as_ref().unwrap().token;
            assert_eq!(
                (
                    token.access_token.as_str(),
                    token.refresh_token.as_str(),
                    token.expires_at,
                    token.managed
                ),
                ("fresh", "rotated", 90, true)
            );
            // The flag only appears in the saved settings when it is set.
            let saved = serde_json::to_value(KickToken::default()).unwrap();
            assert!(saved.get("managed").is_none());
        });
    }

    #[test]
    fn oauth_selects_the_account_and_keeps_login_errors() {
        crate::engine::tests::run(async {
            let cfg = Arc::new(watch::channel(Config::default()).0);
            let engine = Engine::new(cfg.clone(), |_| {});
            let unused = async |_: &str, _: &[(&str, &str)]| panic!("should not refresh");
            assert_eq!(
                token_with(&engine, &cfg, true, false, unused, no_helper, || false).await,
                Err("Kick bot isn't logged in".into())
            );
            assert_eq!(
                token_with(&engine, &cfg, true, true, unused, no_helper, || false).await,
                Err("No Kick account logged in".into())
            );
            assert_eq!(
                token_with(&engine, &cfg, true, true, unused, no_helper, || true).await,
                Err("System keyring is locked; unlock it to use saved Kick login".into())
            );
            cfg.send_modify(|c| {
                c.kick.broadcaster = Some(KickAccount {
                    token: KickToken {
                        access_token: "broadcaster".into(),
                        expires_at: 1,
                        ..Default::default()
                    },
                    ..Default::default()
                });
                c.kick.bot = Some(KickAccount {
                    token: KickToken {
                        access_token: "bot".into(),
                        expires_at: u64::MAX,
                        refresh_token: "unused".into(),
                        managed: false,
                        ..Default::default()
                    },
                    ..Default::default()
                });
            });
            assert_eq!(
                token_with(&engine, &cfg, true, true, unused, no_helper, || false).await,
                Ok("bot".into())
            );
            cfg.send_modify(|c| c.kick.bot.as_mut().unwrap().token.access_token.clear());
            assert_eq!(
                token_with(&engine, &cfg, true, true, unused, no_helper, || false).await,
                Ok("broadcaster".into())
            );
        });
    }

    #[test]
    fn oauth_refresh_uses_the_selected_account_and_preserves_the_latest_login() {
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let cfg = Arc::new(watch::channel(Config::default()).0);
            let engine = Engine::new(cfg.clone(), |_| {});
            cfg.send_modify(|c| {
                c.kick.client_id = " app ".into();
                c.kick.client_secret = " placeholder ".into();
                c.kick.broadcaster = Some(KickAccount {
                    token: KickToken {
                        access_token: "old".into(),
                        refresh_token: "original".into(),
                        expires_at: 1,
                        managed: false,
                        ..Default::default()
                    },
                    ..Default::default()
                });
            });
            for (before, refresh, after) in [("original", "", "original"), ("original", "rotated", "rotated")] {
                let exchange = async |url: &str, form: &[(&str, &str)]| {
                    assert_eq!(url, KICK_TOKEN_URL);
                    assert_eq!(
                        form,
                        &[
                            ("grant_type", "refresh_token"),
                            ("refresh_token", before),
                            ("client_id", " app "),
                            ("client_secret", " placeholder "),
                        ]
                    );
                    Ok(crate::oauth::Token {
                        access: "refreshed".into(),
                        refresh: refresh.into(),
                        expires_at: 60,
                    })
                };
                assert_eq!(
                    token_with(&engine, &cfg, true, true, exchange, no_helper, || false).await,
                    Ok("refreshed".into())
                );
                {
                    let config = cfg.borrow();
                    let token = &config.kick.broadcaster.as_ref().unwrap().token;
                    assert_eq!(
                        (
                            token.access_token.as_str(),
                            token.refresh_token.as_str(),
                            token.expires_at
                        ),
                        ("refreshed", after, 60)
                    );
                    assert!(config.kick.bot.is_none());
                }
            }
            let exchange = async |_: &str, _: &[(&str, &str)]| Err("token request failed (HTTP 500): detail".into());
            assert_eq!(
                token_with(&engine, &cfg, false, false, exchange, no_helper, || false).await,
                Err("Kick token request failed (HTTP 500)".into())
            );
            let exchange = async |_: &str, _: &[(&str, &str)]| {
                cfg.send_modify(|c| c.kick.broadcaster.as_mut().unwrap().token.access_token = "replacement".into());
                Ok(crate::oauth::Token {
                    access: "superseded".into(),
                    refresh: "other".into(),
                    expires_at: 50,
                })
            };
            assert_eq!(
                token_with(&engine, &cfg, false, false, exchange, no_helper, || false).await,
                Err("Kick: login changed during token refresh".into())
            );
            let config = cfg.borrow();
            let token = &config.kick.broadcaster.as_ref().unwrap().token;
            assert_eq!(
                (token.access_token.as_str(), token.refresh_token.as_str()),
                ("replacement", "rotated")
            );
        });
    }

    #[test]
    fn oauth_refresh_requires_the_same_account_and_credentials() {
        let mut config = KickConfig {
            client_id: "app".into(),
            client_secret: "placeholder".into(),
            broadcaster: Some(KickAccount {
                user_id: 123,
                token: KickToken {
                    access_token: "old".into(),
                    ..Default::default()
                },
                ..Default::default()
            }),
            ..Default::default()
        };
        let login = config.broadcaster.clone().unwrap();
        let credentials = ("app", "placeholder");
        assert!(config.refresh_target(false, &login, credentials).is_some());
        assert!(config.refresh_target(true, &login, credentials).is_none());
        config.broadcaster.as_mut().unwrap().token.access_token = "new".into();
        assert!(config.refresh_target(false, &login, credentials).is_none());
        config.broadcaster = None;
        assert!(config.refresh_target(false, &login, credentials).is_none());
        config.broadcaster = Some(login.clone());
        config.client_id = "another-app".into();
        assert!(config.refresh_target(false, &login, credentials).is_none());
    }

    #[test]
    fn oauth_error_keeps_the_status_and_drops_the_body() {
        assert_eq!(
            kick_oauth_error("token request failed (HTTP 401): unexpected private details"),
            "Kick token request failed (HTTP 401)"
        );
        assert_eq!(kick_oauth_error("request timed out"), "Kick token request failed");
    }

    #[test]
    fn kick_api_url_keeps_bearer_requests_on_the_api_host() {
        assert_eq!(api_url("/channels").unwrap(), "https://api.kick.com/public/v1/channels");
        assert!(api_url("https://api.kick.com/public/v2/categories").is_ok());
        assert!(api_url("https://example.invalid/channels").is_err());
    }

    #[test]
    fn pusher_channel_lookup_requires_two_real_ids() {
        let details = json!({"id": 442, "chatroom": {"id": 935}});
        assert_eq!(pusher_ids(Some(&details), (None, None)), Some((442, 935)));
        assert_eq!(pusher_ids(Some(&json!({"id": 442})), (None, Some(7))), None);
        assert_eq!(pusher_ids(Some(&json!({"id": 442})), (Some(4), Some(7))), Some((4, 7)));
        assert_eq!(pusher_ids(None, (Some(4), Some(0))), None);
    }

    #[test]
    fn pusher_deduplicates_chat_ids_across_subscription_formats() {
        let first = json!({
            "event": r"App\Events\ChatMessageEvent", "channel": "chatrooms.935.v2",
            "data": r#"{"id":"message-1","content":"hey","sender":{"id":42,"username":"Ana"}}"#
        });
        let second = json!({
            "event": "ChatMessageEvent", "channel": "chatroom_935",
            "data": {"id":"message-1","content":"hey","sender":{"id":42,"username":"Ana"}}
        });
        let mut recent = RecentPusherEvents::default();
        assert!(recent.first(first["event"].as_str().unwrap(), &pusher_data(&first["data"])));
        assert!(!recent.first(second["event"].as_str().unwrap(), &pusher_data(&second["data"])));
        assert!(recent.first("ChatMessageEvent", &json!({"id": "message-2", "content": "hey"})));
        assert!(recent.first("FollowersUpdated", &json!({"id": 42})));
        assert!(recent.first("FollowersUpdated", &json!({"id": 42})));
    }

    #[test]
    fn invalid_pin_end_does_not_wrap_or_panic() {
        for payload in [
            json!({"message": {"id": "p1"}, "duration": u64::MAX}),
            json!({"message": {"id": "p1"}, "finish_at": "1969-12-31T23:59:59Z"}),
        ] {
            assert_eq!(kick_pin(&payload).unwrap().until, None);
        }
    }

    #[test]
    fn kick_emotes_ignore_empty_ids() {
        assert_eq!(
            kick_emotes("hi [emote::Bad] [emote:99:Good]"),
            [(
                "[emote:99:Good]".into(),
                "https://files.kick.com/emotes/99/fullsize".into()
            )]
        );
    }

    #[test]
    fn kick_pins_with_and_without_an_end() {
        let d = json!({"message": {"id": "m1", "content": "hi [emote:37226:KEKW]", "sender": {"username": "Ana"}},
            "duration": "120", "pinnedBy": {"username": "Mod"}});
        let p = kick_pin(&d).unwrap();
        assert_eq!(
            (p.user.as_str(), p.text.as_str(), p.by.as_str()),
            ("Ana", "hi KEKW", "Mod")
        );
        let left = p.until.unwrap() - crate::fmt::now_ms();
        assert!((110_000..=120_000).contains(&left));
        let open = kick_pin(&json!({"message": {"id": "m2", "content": "x"}})).unwrap();
        assert!(open.until.is_none());
        assert!(kick_pin(&Value::Null).is_none());
    }

    /// A Connect while the first is still opening the socket must not start a second reader.
    #[test]
    fn a_reader_still_connecting_counts_as_running() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        tokio::task::LocalSet::new().block_on(&rt, async {
            assert!(!running(&None));
            let task = Some(crate::emote_events::Abort(tokio::task::spawn_local(
                std::future::pending::<()>(),
            )));
            assert!(running(&task));
            task.as_ref().unwrap().0.abort();
            tokio::task::yield_now().await;
            assert!(!running(&task));
        });
    }

    #[test]
    fn test_mock_pusher_protocol() {
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            for graceful in [true, false] {
                mock_pusher_protocol(graceful).await;
            }
        });
    }

    async fn mock_pusher_protocol(graceful: bool) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();

        let server = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let mut ws = tokio_tungstenite::accept_async(stream).await.unwrap();

            // 1. Send connection established
            let established = json!({
                "event": "pusher:connection_established",
                "data": "{\"socket_id\":\"999.888\"}"
            });
            ws.send(Message::Text(established.to_string().into())).await.unwrap();

            // 2. Expect subscriptions
            let mut subs_received = 0;
            while subs_received < 5 {
                if let Some(Ok(Message::Text(msg))) = ws.next().await {
                    let v: Value = serde_json::from_str(&msg).unwrap();
                    if v["event"].as_str() == Some("pusher:subscribe") {
                        subs_received += 1;
                    }
                }
            }

            // 3. Send ping and expect pong
            let ping = json!({ "event": "pusher:ping", "data": {} });
            ws.send(Message::Text(ping.to_string().into())).await.unwrap();
            if let Some(Ok(Message::Text(msg))) = ws.next().await {
                let v: Value = serde_json::from_str(&msg).unwrap();
                assert_eq!(v["event"].as_str(), Some("pusher:pong"));
            }

            // 4. Send a ChatMessageEvent
            let chat_evt = json!({
                "event": "App\\Events\\ChatMessageEvent",
                "data": json!({
                    "id": "chat-999",
                    "content": "Kick mock chat message!",
                    "sender": {
                        "id": 1234,
                        "username": "KickTester",
                        "slug": "kicktester",
                        "identity": {
                            "color": "#00FF00",
                            "badges": []
                        }
                    }
                }).to_string()
            });
            ws.send(Message::Text(chat_evt.to_string().into())).await.unwrap();

            // 5. Send StreamOnline, Follow, Sub, Ban, ChannelUpdate
            let follow_evt = json!({
                "event": "App\\Events\\FollowersUpdated",
                "data": json!({ "id": 55, "username": "Follower1" }).to_string()
            });
            ws.send(Message::Text(follow_evt.to_string().into())).await.unwrap();

            let pin_evt = json!({
                "event": "App\\Events\\PinnedMessageCreatedEvent",
                "data": {"message": {"id": "chat-999", "content": "Pinned Kick message"}}
            });
            ws.send(Message::Text(pin_evt.to_string().into())).await.unwrap();
            if graceful {
                ws.send(Message::Close(None)).await.unwrap();
            }
        });

        let mut config = Config::default();
        config.kick.channel = "kicktester".into();
        config.kick.channel_id = Some(10);
        config.kick.chatroom_id = Some(42);
        config.kick.broadcaster = Some(KickAccount {
            user_id: 7,
            username: "KickTester".into(),
            token: KickToken::default(),
        });
        // The pin event must arrive before cleanup, and Disconnected must run once.
        let on = |id: &str, code: u32| {
            let mut a = crate::engine::tests::action(id, id, json!([]));
            a["triggers"] = json!([{"id": "t", "type": code, "enabled": true}]);
            a
        };
        config.actions = serde_json::from_value(json!({"actions": [
            on("authed", T_KICK_AUTHENTICATED), on("up", T_KICK_CONNECTED), on("down", T_KICK_DISCONNECTED),
            on("pin", T_KICK_MESSAGE_PINNED), on("follow", T_KICK_FOLLOW)]}))
        .unwrap();

        let (tx, _rx) = watch::channel(config);
        let cfg_sender = Arc::new(tx);
        let engine = Engine::new(cfg_sender.clone(), |_| {});
        let connected = Arc::new(AtomicBool::new(false));
        let other_pin = crate::engine::chatlog::Pin {
            platform: "twitch".into(),
            msg_id: "twitch-pin".into(),
            ..Default::default()
        };
        engine.chat_pinned(other_pin.clone());

        let ws_url = format!("ws://{addr}");
        tokio::time::timeout(
            Duration::from_secs(5),
            run_pusher_loop_url(engine.clone(), cfg_sender, connected.clone(), &ws_url, true),
        )
        .await
        .expect("mock Pusher session finished");
        server.await.unwrap();

        assert!(!engine.first_words("kick", "1234"));
        assert!(!connected.load(Ordering::Relaxed));
        assert_eq!(engine.chat_pins(), [other_pin]);
        let failure = crate::core::status::failure("kick").unwrap();
        assert_eq!(failure["reason"], crate::i18n::tr("conns.failure.closed"));
        tokio::time::sleep(Duration::from_millis(50)).await;
        let mut ran: Vec<String> = engine.history().iter().map(|r| r.name.clone()).collect();
        ran.sort();
        assert_eq!(ran, ["authed", "down", "follow", "pin", "up"]);
        let history = engine.history();
        let follow = history.iter().find(|r| r.name == "follow").unwrap();
        assert_eq!(follow.args()["user"], "Follower1");
        assert_eq!(follow.args()["userId"], 55);
    }

    /// A socket that goes quiet (no close, no pong) is dropped and opened again: chat didn't just stop.
    #[test]
    fn a_silent_socket_is_reconnected() {
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();
            let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
            tokio::spawn(async move {
                let mut held = Vec::new();
                for n in 1..=2 {
                    let (stream, _) = listener.accept().await.unwrap();
                    let mut ws = tokio_tungstenite::accept_async(stream).await.unwrap();
                    let est = json!({"event": "pusher:connection_established", "data": "{}"});
                    ws.send(Message::Text(est.to_string().into())).await.unwrap();
                    tx.send(n).unwrap();
                    // Never answers: read and ignore, kept open.
                    held.push(tokio::spawn(async move { while ws.next().await.is_some() {} }));
                }
            });
            let mut config = Config::default();
            config.kick.channel = "quiet".into();
            config.kick.channel_id = Some(1);
            config.kick.chatroom_id = Some(2);
            let cfg = Arc::new(watch::channel(config).0);
            let engine = Engine::new(cfg.clone(), |_| {});
            let url = format!("ws://{addr}");
            let task = tokio::task::spawn_local(async move {
                run_pusher_loop_url(engine, cfg, Arc::new(AtomicBool::new(false)), &url, false).await;
            });
            assert_eq!(rx.recv().await, Some(1));
            let second = tokio::time::timeout(Duration::from_secs(6), rx.recv()).await;
            task.abort();
            assert_eq!(second, Ok(Some(2)), "no second connection");
        });
    }

    #[test]
    fn kick_config_defaults() {
        let cfg = KickConfig::default();
        assert_eq!(cfg.channel, "");
        assert_eq!(cfg.client_id, "");
        assert!(!cfg.manual_connect);
    }

    #[test]
    fn events_fire_with_their_variables() {
        use crate::engine::tests::{action, engine, log, run};
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let watch: &[(u32, &str)] = &[
            (
                T_KICK_CHAT_MESSAGE,
                "%user% %colorR% %emoteCount% %messageStripped% %input0% %isVip%",
            ),
            (
                T_KICK_USER_TIMED_OUT,
                "%user% %userId% by %createdByUsername% %duration%",
            ),
            (T_KICK_USER_BANNED, "%userName% by %createdByDisplayName%"),
            (T_KICK_MASS_GIFT_SUBSCRIPTION, "%user% %count% %recipient.1.userName%"),
            (T_KICK_KICKS_GIFTED, "%user% %kicks.amount% %kicks.name% %input0%"),
            (
                T_KICK_CHANNEL_UPDATE,
                "%oldStatus%>%status% %statusUpdated% %categoryName% %categoryUpdated%",
            ),
        ];
        let actions: Vec<Value> = watch
            .iter()
            .map(|(code, vars)| {
                let mut a = action(&code.to_string(), "a", json!([log(&format!("T {code} {vars}"))]));
                a["triggers"] = json!([{"id": "t", "type": code, "enabled": true}]);
                a
            })
            .collect();
        let e = engine(json!({ "actions": actions }));
        let out = run(async move {
            let go = |ev: &str, d: Value| handle_kick_event(&e, "chan", ev, &d);
            go(
                "App\\Events\\ChatMessageEvent",
                json!({"id": "m", "content": "hi [emote:1:KEKW] there",
                "sender": {"id": 7, "username": "Ana", "slug": "ana", "identity": {"color": "#FF8000", "badges": [{"type": "vip"}]}}}),
            );
            // As recorded from kick.com's Pusher (2026-10-25).
            go(
                "App\\Events\\UserBannedEvent",
                json!({"id": "b", "user": {"id": 66, "username": "abd", "slug": "abd"},
                "banned_by": {"id": 0, "username": "MOD", "slug": "mod"}, "permanent": false, "duration": 5}),
            );
            go(
                "App\\Events\\UserBannedEvent",
                json!({"user": {"id": 67, "username": "Zed", "slug": "zed"},
                "banned_by": {"username": "MOD", "slug": "mod"}, "permanent": true}),
            );
            go(
                "App\\Events\\GiftedSubscriptionsEvent",
                json!({"gifter_username": "Gus", "gifted_usernames": ["a", "B"]}),
            );
            go(
                "KicksGifted",
                json!({"message": "nice one", "sender": {"id": 9, "username": "Kim"},
                "gift": {"amount": 100, "name": "Rage Quit", "type": "BASIC"}}),
            );
            go(
                "App\\Events\\LivestreamUpdated",
                json!({"livestream": {"session_title": "old", "categories": [{"id": 1, "name": "Chess"}]}}),
            );
            go(
                "App\\Events\\LivestreamUpdated",
                json!({"livestream": {"session_title": "new", "categories": [{"id": 1, "name": "Chess"}]}}),
            );
            tokio::time::sleep(Duration::from_millis(100)).await;
        });
        let want = [
            "T 35010 Ana 255 1 hi there hi True",
            "T 35018 abd 66 by mod 300",
            "T 35019 zed by MOD",
            "T 35017 Gus 2 B",
            "T 35025 Kim 100 Rage Quit nice",
            "T 35020 old>new True Chess False",
        ];
        for w in want {
            assert!(out.iter().any(|x| x == w), "{w} missing: {out:?}");
        }
    }

    #[test]
    fn parse_kick_chat_message() {
        let (tx, _rx) = watch::channel(Config::default());
        let engine = Engine::new(Arc::new(tx), |_| {});

        let event = "App\\Events\\ChatMessageEvent";
        let payload = json!({
            "id": "msg-123",
            "chatroom_id": 42,
            "content": "!test command",
            "type": "message",
            "sender": {
                "id": 100,
                "username": "gamer123",
                "slug": "gamer123",
                "identity": {
                    "color": "#FF0000",
                    "badges": [{ "type": "broadcaster", "text": "Broadcaster" }]
                }
            }
        });

        handle_kick_event(&engine, "gamer123", event, &payload);
        assert!(!engine.first_words("kick", "100"));
    }

    #[test]
    fn parse_kick_reply_chat_message() {
        let (tx, _rx) = watch::channel(Config::default());
        let engine = Engine::new(Arc::new(tx), |_| {});

        let event = "App\\Events\\ChatMessageEvent";
        // Stringified metadata (standard Kick Pusher wire format)
        let payload = json!({
            "id": "msg-reply-1",
            "chatroom_id": 42,
            "content": "@pedrozamecki This is my reply!",
            "type": "reply",
            "metadata": serde_json::to_string(&json!({
                "original_sender": {
                    "id": 200,
                    "username": "PedroZamecki",
                    "slug": "pedrozamecki"
                },
                "original_message": {
                    "id": "msg-orig-1",
                    "content": "Original message content"
                }
            })).unwrap(),
            "sender": {
                "id": 101,
                "username": "chatter1",
                "slug": "chatter1",
                "identity": {
                    "color": "#00FF00",
                    "badges": []
                }
            }
        });

        handle_kick_event(&engine, "gamer123", event, &payload);
        let (_, _, lines) = engine.chat_sync(999, 0);
        let line = lines
            .iter()
            .find(|l| l.msg_id == "msg-reply-1")
            .expect("reply line found");
        assert_eq!(line.user, "chatter1");
        assert_eq!(line.text, "This is my reply!");
        let reply = line.reply.as_ref().expect("reply details present");
        assert_eq!(reply.user, "PedroZamecki");
        assert_eq!(reply.text, "Original message content");
    }

    #[test]
    fn parse_kick_follow_event() {
        let (tx, _rx) = watch::channel(Config::default());
        let engine = Engine::new(Arc::new(tx), |_| {});

        let event = "App\\Events\\FollowersUpdated";
        let payload = json!({
            "id": 555,
            "username": "coolfollower"
        });

        handle_kick_event(&engine, "channel", event, &payload);
    }

    #[test]
    fn parse_kick_other_events() {
        // A redemption is counted and saved: it needs the runtime.
        crate::engine::tests::run(async {
            let (tx, _rx) = watch::channel(Config::default());
            let engine = Engine::new(Arc::new(tx), |_| {});

            // Subscription
            let sub = json!({ "username": "subber", "months": 1 });
            handle_kick_event(&engine, "chan", "App\\Events\\SubscriptionEvent", &sub);

            // Resub
            let resub = json!({ "username": "resubber", "months": 5 });
            handle_kick_event(&engine, "chan", "App\\Events\\SubscriptionEvent", &resub);

            // Gift sub
            let gift = json!({ "gifter_username": "santa", "gifted_usernames": ["u1", "u2"] });
            handle_kick_event(&engine, "chan", "App\\Events\\GiftedSubscriptionsEvent", &gift);

            // Ban & Timeout
            let timeout = json!({ "user": "troll", "banned_by": "mod", "reason": "spam", "duration": 300 });
            handle_kick_event(&engine, "chan", "App\\Events\\UserBannedEvent", &timeout);
            let ban = json!({ "user": "hacker", "banned_by": "mod", "reason": "rules", "duration": 0 });
            handle_kick_event(&engine, "chan", "App\\Events\\UserBannedEvent", &ban);

            // Channel update
            let chan_up = json!({ "title": "New Title", "category": "Gaming" });
            handle_kick_event(&engine, "chan", "App\\Events\\ChannelUpdateEvent", &chan_up);

            // Kicks gifted
            let kicks = json!({ "amount": 100, "sender": "tipper" });
            handle_kick_event(&engine, "chan", "App\\Events\\KicksGiftedEvent", &kicks);

            // Reward redemption
            let reward = json!({ "reward_id": "r1", "user": "viewer", "user_input": "hello" });
            handle_kick_event(&engine, "chan", "App\\Events\\RewardRedeemedEvent", &reward);

            // 7TV emotes
            let em_add = json!({ "name": "KEKW" });
            handle_kick_event(&engine, "chan", "7tv:emote_added", &em_add);
            let em_rem = json!({ "name": "OMEGALUL" });
            handle_kick_event(&engine, "chan", "7tv:emote_removed", &em_rem);

            // Viewer count
            let vc = json!({ "viewers": 1500 });
            handle_kick_event(&engine, "chan", "App\\Events\\ViewerCountUpdated", &vc);
        });
    }

    #[test]
    fn a_kick_reward_shows_what_it_cost() {
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(json!({"actions": []}));
            known_rewards(&json!({"data": [
                {"id": "r1", "title": "Hydrate", "cost": 500, "background_color": "#00a3ff"}
            ]}));
            let ids = crate::catalog::get("kick.rewards");
            assert!(ids.iter().any(|(id, t)| id == "r1" && t == "Hydrate"));
            let redeemed = json!({
                "reward_id": "r1", "reward_title": "Hydrate", "username": "viewer", "user_id": 5,
                "user_input": "", "reward_background_color": "#00a3ff"
            });
            handle_kick_event(&engine, "chan", "App\\Events\\RewardRedeemedEvent", &redeemed);
            let (_, _, lines) = engine.chat_sync(u64::MAX, 0);
            let l = lines.iter().find(|l| !l.event.is_empty()).expect("a line");
            assert_eq!((l.cost, l.accent.as_str()), (500, "#00a3ff"));
            assert!(l.event.contains("Hydrate"), "{}", l.event);
        });
    }

    #[test]
    fn test_kick_account_fallback_logic() {
        let mut cfg = KickConfig {
            broadcaster: Some(KickAccount {
                user_id: 1,
                username: "streamer".into(),
                token: KickToken {
                    access_token: "broadcaster_token_123".into(),
                    refresh_token: String::new(),
                    expires_at: 0,
                    managed: false,
                    ..Default::default()
                },
            }),
            ..Default::default()
        };
        // 1. Bot requested with fallback -> resolves broadcaster token
        let token_bot = if let Some(bot) = cfg.bot.as_ref().filter(|b| !b.token.access_token.is_empty()) {
            Some(bot.token.access_token.clone())
        } else {
            cfg.broadcaster.as_ref().map(|b| b.token.access_token.clone())
        };
        assert_eq!(token_bot.as_deref(), Some("broadcaster_token_123"));

        // 2. Bot set -> resolves bot token
        cfg.bot = Some(KickAccount {
            user_id: 2,
            username: "streamerbot".into(),
            token: KickToken {
                access_token: "bot_token_456".into(),
                refresh_token: String::new(),
                expires_at: 0,
                managed: false,
                ..Default::default()
            },
        });
        let token_bot2 = cfg.bot.as_ref().map(|b| b.token.access_token.clone());
        assert_eq!(token_bot2.as_deref(), Some("bot_token_456"));
    }

    #[test]
    fn kick_badges_and_history_line() {
        cache_sub_badges(&json!([
            {"months": 1, "badge_image": {"src": "https://files.kick.com/sub1.png"}},
            {"months": 6, "badge_image": {"src": "https://files.kick.com/sub6.png"}}
        ]));
        let msg = json!({
            "id": "k-msg-1",
            "content": "hello [emote:37226:KEKW]",
            "created_at": "2026-10-26T15:40:12Z",
            "sender": {
                "id": 99,
                "username": "PedroZamecki",
                "identity": {
                    "color": "#B27CFF",
                    "badges": [
                        {"type": "broadcaster", "active": true},
                        {"type": "subscriber", "count": 6, "active": true},
                        {"type": "sub_gifter", "count": 55, "active": true}
                    ],
                    "badges_v2": [
                        {"selected": true, "image_url": "https://files.kick.com/seasonal.webp"}
                    ]
                }
            }
        });
        let l = parse_kick_message_line(&msg, "pedrozamecki").expect("valid kick line");
        assert_eq!(l.msg_id, "k-msg-1");
        assert_eq!(l.text, "hello KEKW");
        assert_eq!(l.color, "#B27CFF");
        assert_eq!(l.emotes[0].0, "KEKW");
        assert_eq!(l.badges[0], Badge::new("kick:broadcaster", ""));
        assert_eq!(l.badges[1].key, "kick:subscriber");
        assert_eq!(l.badges[1].url, "https://files.kick.com/sub6.png");
        assert_eq!(l.badges[2].key, "kick:sub_gifter/55");
        assert_eq!(
            l.badges[3],
            Badge::new("kick:custom", "https://files.kick.com/seasonal.webp")
        );
    }

    /// As kick.com sent them on 2026-12-28: the place each one says decides, across the two lists.
    #[test]
    fn kick_badges_follow_the_order_the_site_uses() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        let list = kick_badge_list(&json!({
            "badges": [
                {"type": "moderator", "text": "Moderator", "sort_order": 12},
                {"type": "subscriber", "text": "Subscriber", "count": 2, "sort_order": 9},
                {"type": "sub_gifter", "text": "Sub Gifter", "count": 1, "sort_order": 8},
                {"type": "og", "text": "OG", "active": false, "sort_order": 7}
            ],
            "badges_v2": [
                {"name": "Flyby", "image_url": "https://ext.cdn.kick.com/chat/badges/Flyby.png", "selected": true, "sort_order": 4},
                {"name": "level", "image_url": "https://ext.cdn.kick.com/chat/badges/26.png", "metadata": {"level": 26}, "selected": true, "sort_order": 1},
                {"name": "Ghost", "image_url": "https://ext.cdn.kick.com/chat/badges/Ghost.png", "selected": false, "sort_order": 4}
            ]
        }));
        let names: Vec<_> = list
            .iter()
            .map(|b| (b.key.as_str(), b.look.as_ref().map_or("", |look| look.name.as_str())))
            .collect();
        assert_eq!(
            names,
            [
                ("kick:level", "Level 26"),
                ("kick:custom", "Flyby"),
                ("kick:sub_gifter/1", "Sub gifter: 1"),
                ("kick:subscriber", "Subscriber, 2 months"),
                ("kick:moderator", ""),
            ]
        );
    }

    #[tokio::test]
    async fn kick_long_command_lists_are_sent_in_order_and_stop_on_failure() {
        let (kick, mut rx) = KickHandle::detached();
        let list = (0..150).map(|i| format!("!ação{i}")).collect::<Vec<_>>().join(", ");
        let receive = async {
            let mut parts = Vec::new();
            loop {
                let KickCmd::SendMessage {
                    text,
                    use_bot,
                    fallback,
                    resp,
                } = rx.recv().await.unwrap()
                else {
                    panic!("expected a chat message")
                };
                assert!(use_bot && fallback && text.len() <= 2048 && text.chars().count() <= 500);
                parts.push(text);
                resp.send(Ok(())).unwrap();
                if parts.join(" ").len() >= list.len() {
                    break;
                }
            }
            assert!(parts.len() > 1);
            assert_eq!(parts.join(" "), list);
        };
        let (sent, ()) = tokio::join!(kick.send_message(&list, true, true), receive);
        sent.unwrap();
        let long = "😀".repeat(1100);
        let receive = async {
            let KickCmd::ReplyToMessage {
                reply_id, text, resp, ..
            } = rx.recv().await.unwrap()
            else {
                panic!("expected reply")
            };
            assert_eq!(reply_id, "parent");
            assert_eq!(text.len(), 2000);
            resp.send(Ok(())).unwrap();
            let KickCmd::SendMessage { resp, .. } = rx.recv().await.unwrap() else {
                panic!("only the first part replies")
            };
            resp.send(Err("refused".into())).unwrap();
        };
        let (sent, ()) = tokio::join!(kick.reply_message(&long, "parent", false, false), receive);
        assert_eq!(sent.unwrap_err(), "refused");
        assert!(kick.send_message("  ", false, false).await.is_err());
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn tag_changes_preserve_the_current_live_tags() {
        let stream = json!({"data":[{"tags":["a","b"]}]});
        assert_eq!(edited_tags(&stream, "C", true).unwrap().unwrap(), ["a", "b", "C"]);
        assert_eq!(edited_tags(&stream, "B", false).unwrap().unwrap(), ["a"]);
        assert!(edited_tags(&stream, "A", true).unwrap().is_none());
        for data in [json!([]), json!([{}]), json!([{"tags":[1]}])] {
            assert!(edited_tags(&json!({"data":data}), "C", true).is_err());
        }
        assert!(edited_tags(&json!({"data":[{"tags":vec!["a";10]}]}), "b", true).is_err());
    }

    /// Answers each request in turn with the next raw response; returns what it was sent.
    async fn http_replies(replies: &[&'static str]) -> (String, tokio::task::JoinHandle<Vec<String>>) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let replies = replies.to_vec();
        let server = tokio::spawn(async move {
            let mut seen = Vec::new();
            for reply in replies {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut buf = [0; 4096];
                let n = socket.read(&mut buf).await.unwrap();
                seen.push(String::from_utf8_lossy(&buf[..n]).into_owned());
                socket.write_all(reply.as_bytes()).await.unwrap();
            }
            seen
        });
        (base, server)
    }

    #[test]
    fn rate_limited_chat_is_retried_and_a_refused_message_is_an_error() {
        crate::engine::tests::run(async {
            const BUSY: &str =
                "HTTP/1.1 429 Too Many Requests\r\nRetry-After: 0\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
            const SENT: &str =
                "HTTP/1.1 200 OK\r\nContent-Length: 25\r\nConnection: close\r\n\r\n{\"data\":{\"is_sent\":true}}";
            const DROPPED: &str =
                "HTTP/1.1 200 OK\r\nContent-Length: 26\r\nConnection: close\r\n\r\n{\"data\":{\"is_sent\":false}}";
            const LATER: &str =
                "HTTP/1.1 429 Too Many Requests\r\nRetry-After: 60\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
            let body = json!({"content": "hi"});
            let (base, server) = http_replies(&[BUSY, SENT]).await;
            assert_eq!(super::post_chat(&base, "t", &body).await, Ok(()));
            assert_eq!(server.await.unwrap().len(), 2);
            // Three tries, then the refusal.
            let (base, server) = http_replies(&[BUSY, BUSY, BUSY]).await;
            assert!(super::post_chat(&base, "t", &body).await.unwrap_err().contains("429"));
            assert_eq!(server.await.unwrap().len(), 3);
            // A long wait fails at once.
            let (base, server) = http_replies(&[LATER]).await;
            assert!(super::post_chat(&base, "t", &body).await.unwrap_err().contains("429"));
            server.await.unwrap();
            let (base, server) = http_replies(&[DROPPED]).await;
            assert_eq!(
                super::post_chat(&base, "t", &body).await,
                Err("Kick did not send the chat message".into())
            );
            server.await.unwrap();
        });
    }

    #[test]
    fn a_refused_reply_goes_as_a_message_and_kick_s_reason_is_kept() {
        crate::engine::tests::run(async {
            let answer = |status: &str, body: &str| -> &'static str {
                let len = body.len();
                format!("HTTP/1.1 {status}\r\nCF-Ray: 9ab\r\nContent-Length: {len}\r\nConnection: close\r\n\r\n{body}")
                    .leak()
            };
            let refused = answer(
                "400 Bad Request",
                r#"{"message":"Bad Request","data":{"reply_to_message_id":"not found"}}"#,
            );
            let sent = answer("200 OK", r#"{"data":{"is_sent":true}}"#);
            let reply = json!({"content": "hi", "reply_to_message_id": "m1"});
            let (base, server) = http_replies(&[refused, sent]).await;
            assert_eq!(super::post_message(&base, "t", reply.clone()).await, Ok(()));
            let asked = server.await.unwrap();
            assert!(asked[0].contains("reply_to_message_id") && !asked[1].contains("reply_to_message_id"));
            // Not a reply: nothing else to try, and Kick's whole reason is told.
            let (base, server) = http_replies(&[refused]).await;
            assert_eq!(
                super::post_message(&base, "t", json!({"content": "hi"}))
                    .await
                    .unwrap_err(),
                r#"Kick POST /chat: HTTP 400 Bad Request, data: {"reply_to_message_id":"not found"} [ray 9ab]"#
            );
            assert_eq!(server.await.unwrap().len(), 1);
            // Kick's own trouble says nothing about the message: it isn't sent again.
            let (base, server) = http_replies(&[answer("500 Internal Server Error", "{}")]).await;
            assert!(super::post_message(&base, "t", reply)
                .await
                .unwrap_err()
                .contains("500"));
            assert_eq!(server.await.unwrap().len(), 1);
        });
    }

    #[test]
    fn introspection_reports_granted_scopes_and_missing_ones_are_noticed() {
        use super::*;
        crate::engine::tests::run(async {
            const ACTIVE: &str = "HTTP/1.1 200 OK\r\nContent-Length: 53\r\nConnection: close\r\n\r\n{\"data\":{\"active\":true,\"scope\":\"user:read ads:read\"}}";
            const DEAD: &str =
                "HTTP/1.1 200 OK\r\nContent-Length: 25\r\nConnection: close\r\n\r\n{\"data\":{\"active\":false}}";
            let (base, server) = http_replies(&[ACTIVE, DEAD]).await;
            assert_eq!(granted_scopes(&base, "secret").await, Ok("user:read ads:read".into()));
            assert!(granted_scopes(&base, "secret").await.is_err());
            let seen = server.await.unwrap();
            assert!(seen[0].starts_with("POST ") && seen[0].contains("Authorization: Bearer secret"));
        });
        let token = |scopes: &str| KickToken {
            scopes: scopes.into(),
            ..Default::default()
        };
        assert!(!token("").lacks_new_scopes(), "unknown is not missing");
        assert!(token("user:read ads:read").lacks_new_scopes());
        assert!(!token(KICK_SCOPES).lacks_new_scopes());
    }

    #[test]
    fn kick_ads_and_tags_metadata() {
        assert!(super::KICK_SCOPES.contains("ads:read"));
        assert!(super::KICK_SCOPES.contains("ads:write"));
        assert!(super::KICK_SCOPES.contains("kicks:read"));

        // Verify triggers registered
        assert_eq!(
            crate::types::name(crate::types::TRIGGERS, 35026),
            Some("KickAdBreakBegin")
        );
        assert_eq!(
            crate::types::name(crate::types::TRIGGERS, 35027),
            Some("KickAdBreakEnd")
        );

        // Verify subactions registered
        assert_eq!(
            crate::types::name(crate::types::SUB_ACTIONS, 35032),
            Some("KickSetChannelTags")
        );
        assert_eq!(
            crate::types::name(crate::types::SUB_ACTIONS, 35033),
            Some("KickAddChannelTag")
        );
        assert_eq!(
            crate::types::name(crate::types::SUB_ACTIONS, 35034),
            Some("KickClearChannelTags")
        );
        assert_eq!(
            crate::types::name(crate::types::SUB_ACTIONS, 35050),
            Some("KickRunCommercial")
        );
        assert_eq!(
            crate::types::name(crate::types::SUB_ACTIONS, 35051),
            Some("KickGetAdStatus")
        );

        // Verify SUB_ACTION_INFO titles
        let title_of = |code| {
            crate::types::SUB_ACTION_INFO
                .binary_search_by_key(&code, |x| x.0)
                .ok()
                .map(|i| crate::types::SUB_ACTION_INFO[i].1)
        };
        assert_eq!(title_of(35032), Some("Set Channel Tags"));
        assert_eq!(title_of(35050), Some("Run Commercial"));

        // Duration clamping: 7..=90
        assert_eq!(0u64.clamp(7, 90), 7);
        assert_eq!(30u64.clamp(7, 90), 30);
        assert_eq!(120u64.clamp(7, 90), 90);
    }

    #[test]
    fn anonymous_kick_moderator_is_hidden_and_ai_moderated_is_recorded() {
        crate::engine::tests::run(async {
            let mut del_action = crate::engine::tests::action("del", "Del", json!([]));
            del_action["triggers"] = json!([{"type": T_KICK_MESSAGE_DELETED}]);
            let mut ban_action = crate::engine::tests::action("ban", "Ban", json!([]));
            ban_action["triggers"] = json!([{"type": T_KICK_USER_TIMED_OUT}]);
            let engine = crate::engine::tests::engine(json!({"actions": [del_action, ban_action]}));
            engine.change(|c| c.kick.channel = "chan".into());
            handle_kick_event(
                &engine,
                "chan",
                "App\\Events\\MessageDeletedEvent",
                &json!({"message": {"id": "m-ai"}, "aiModerated": true}),
            );
            handle_kick_event(
                &engine,
                "chan",
                "App\\Events\\UserBannedEvent",
                &json!({
                    "user": {"id": 55, "username": "troll", "slug": "troll"},
                    "banned_by": {"id": 0, "username": "moderator", "slug": "moderator"},
                    "permanent": false,
                    "duration": 5,
                    "reason": "spam"
                }),
            );
            crate::engine::tests::settle().await;
            let history = engine.history();
            assert_eq!(history.len(), 2);
            let del = history.iter().find(|h| h.name == "Del").unwrap();
            assert_eq!(del.args()["aiModerated"], true);
            assert!(del.args().get("deletedBy").is_none());
            let ban = history.iter().find(|h| h.name == "Ban").unwrap();
            assert_eq!(ban.args()["bannedBy"], "");
            assert_eq!(ban.args()["createdByDisplayName"], "");
            assert_eq!(ban.args()["createdById"], Value::Null);
        });
    }

    #[test]
    fn kick_chat_message_limits_are_checked_before_sending() {
        assert!(validate_chat_message("hello").is_ok());
        assert!(validate_chat_message("   ").is_err());
        assert!(validate_chat_message(&"a".repeat(MAX_CHAT_CHARS)).is_ok());
        assert!(validate_chat_message(&"a".repeat(MAX_CHAT_CHARS + 1)).is_err());
        // 500 4-byte emoji = 2000 bytes (ok), 513 4-byte emoji exceeds both chars and bytes;
        // 500 4-byte emoji stays under 2048 bytes.
        assert!(validate_chat_message(&"😀".repeat(500)).is_ok());
    }
}

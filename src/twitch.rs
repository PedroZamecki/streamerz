//! Twitch integration for Streamerz (Phase 6):
//! - Login via Device Code OAuth (broadcaster + optional bot account).
//! - EventSub WebSocket session (`wss://eventsub.wss.twitch.tv/ws`).
//! - Chat messages in and out, whispers, announcements, raids.
//! - Triggers: Follow, Cheer, Sub, Resub, Gift Sub, Gift Bomb, Raid, Chat Message,
//!   Whisper, Bot Whisper, Announcement, First Words, Stream Online, Stream Offline,
//!   and connection lifecycle triggers.
//! - Sub-actions: Send Message (10), Send Announcement (23), Start Raid (500),
//!   Cancel Raid (501), Reply to Message (560).

use crate::commands::{self, Chat};
use crate::emote_events::Abort;
use crate::engine::Engine;
use crate::model::Obj;
use crate::runner::{ask, ConnectionCommand, Handle, ReplyErrors};
use crate::Config;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{mpsc, oneshot, watch};

/// Public Client ID from the registered Twitch Developer application.
pub const CLIENT_ID: &str = "u1ojrkynb7b8fwcvs8ve3l3c2o838l";

/// The user's own Twitch app (Advanced), empty for the Streamerz one: logins and every call use it.
static OWN_APP: std::sync::RwLock<String> = std::sync::RwLock::new(String::new());

/// The Twitch app logins and calls go through: the user's own when set, else the Streamerz one.
pub fn client_id() -> String {
    let own = OWN_APP.read().unwrap_or_else(|e| e.into_inner());
    if own.is_empty() {
        CLIENT_ID.to_owned()
    } else {
        own.clone()
    }
}

/// Follows `c`'s choice of app (on start and after every change).
pub fn use_app(c: &Config) {
    let wanted = c.twitch.client_id.trim();
    let mut own = OWN_APP.write().unwrap_or_else(|e| e.into_inner());
    if own.as_str() != wanted {
        *own = wanted.to_owned();
    }
}
pub const DEFAULT_EVENTSUB_URL: &str = "wss://eventsub.wss.twitch.tv/ws";
pub const HELIX_URL: &str = "https://api.twitch.tv/helix";
pub const OAUTH_DEVICE_URL: &str = "https://id.twitch.tv/oauth2/device";
pub const OAUTH_TOKEN_URL: &str = "https://id.twitch.tv/oauth2/token";
/// Twitch's per-message chat character limit (Unicode scalar values).
pub const MAX_CHAT_CHARS: usize = 500;

/// Checks a message being sent from the Chat page against Twitch's 500-character limit.
pub fn validate_chat_message(text: &str) -> Result<(), String> {
    if text.chars().count() > MAX_CHAT_CHARS {
        Err(crate::i18n::tr("chat.twitch_too_long").to_owned())
    } else {
        Ok(())
    }
}

/// Splits a Twitch chat message for automation sub-actions into chunks of at most `MAX_CHAT_CHARS`
/// characters, preferring whitespace boundaries so words stay whole when possible.
pub fn split_chat_message(text: &str) -> Vec<String> {
    split_chat_message_at(text, MAX_CHAT_CHARS)
}

/// The same, at another platform's limit (YouTube takes 200).
pub(crate) fn split_chat_message_at(text: &str, max_chars: usize) -> Vec<String> {
    if max_chars == 0 || text.chars().count() <= max_chars {
        return vec![text.to_owned()];
    }
    let mut out = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        if rest.chars().count() <= max_chars {
            out.push(rest.to_owned());
            break;
        }
        let hard = rest.char_indices().nth(max_chars).map_or(rest.len(), |(idx, _)| idx);
        if rest[hard..].chars().next().is_some_and(char::is_whitespace) {
            let chunk = rest[..hard].trim_end();
            if !chunk.is_empty() {
                out.push(chunk.to_owned());
            }
            rest = rest[hard..].trim_start();
            continue;
        }
        let window = &rest[..hard];
        let split_at = window
            .char_indices()
            .rev()
            .find(|(_, c)| c.is_whitespace())
            .map(|(idx, _)| idx)
            .filter(|&idx| !rest[..idx].trim_end().is_empty());
        match split_at {
            Some(idx) => {
                out.push(rest[..idx].trim_end().to_owned());
                rest = rest[idx..].trim_start();
            }
            None => {
                out.push(window.to_owned());
                rest = &rest[hard..];
            }
        }
    }
    out
}

pub const BROADCASTER_SCOPES: &[&str] = &[
    "user:read:chat",
    "user:write:chat",
    "user:read:emotes",
    "user:bot",
    "channel:bot",
    "channel:read:subscriptions",
    "bits:read",
    "moderator:read:followers",
    "channel:manage:raids",
    "moderator:manage:announcements",
    "user:read:whispers",
    "user:manage:whispers",
    "channel:read:redemptions",
    "channel:manage:redemptions",
    "channel:read:polls",
    "channel:manage:polls",
    "channel:read:predictions",
    "channel:manage:predictions",
    "channel:read:hype_train",
    "channel:read:goals",
    "channel:edit:commercial",
    "channel:read:ads",
    "channel:manage:ads",
    "channel:manage:broadcast",
    "clips:edit",
    "moderation:read",
    "channel:moderate",
    "moderator:manage:banned_users",
    "moderator:read:banned_users",
    "moderator:manage:chat_messages",
    "moderator:read:chat_settings",
    "moderator:manage:chat_settings",
    "moderator:manage:shield_mode",
    "moderator:read:shield_mode",
    "moderator:manage:warnings",
    "moderator:read:warnings",
    "moderator:manage:unban_requests",
    "moderator:read:unban_requests",
    "moderator:manage:automod",
    "moderator:read:automod_settings",
    "moderator:manage:automod_settings",
    "moderator:manage:shoutouts",
    "moderator:read:shoutouts",
    "moderator:read:suspicious_users",
    "moderator:manage:suspicious_users",
    "moderator:read:chatters",
    // channel.moderate (shared chat bans and deletes) wants these too.
    "moderator:read:blocked_terms",
    "moderator:manage:blocked_terms",
    "moderator:read:moderators",
    "moderator:read:vips",
    "channel:manage:moderators",
    "channel:manage:vips",
    "channel:read:vips",
    "channel:read:charity",
    "channel:read:guest_star",
    "channel:manage:guest_star",
];

pub const BOT_SCOPES: &[&str] = &[
    "user:read:chat",
    "user:write:chat",
    "user:read:emotes",
    "user:bot",
    "user:read:whispers",
    "user:manage:whispers",
];

// Trigger codes from types.rs TRIGGERS
pub const T_FOLLOW: u32 = 101;
pub const T_CHEER: u32 = 102;
pub const T_SUB: u32 = 103;
pub const T_RESUB: u32 = 104;
pub const T_GIFT_SUB: u32 = 105;
pub const T_GIFT_BOMB: u32 = 106;
pub const T_RAID: u32 = 107;
pub const T_WHISPER: u32 = 119;
pub const T_FIRST_WORDS: u32 = 120;
pub const T_CHAT_MESSAGE: u32 = 133;
pub const T_ANNOUNCEMENT: u32 = 138;
pub const T_BOT_WHISPER: u32 = 140;
pub const T_STREAM_ONLINE: u32 = 154;
pub const T_STREAM_OFFLINE: u32 = 155;
pub const T_RAID_START: u32 = 158;
pub const T_RAID_SEND: u32 = 159;
pub const T_RAID_CANCELLED: u32 = 160;
pub const T_AUTHED: u32 = 173;
pub const T_CHAT_CONNECTED: u32 = 174;
pub const T_CHAT_DISCONNECTED: u32 = 175;
pub const T_EVENTSUB_CONNECTED: u32 = 178;
pub const T_EVENTSUB_DISCONNECTED: u32 = 179;
pub const T_BOT_EVENTSUB_CONNECTED: u32 = 184;
pub const T_BOT_EVENTSUB_DISCONNECTED: u32 = 185;

// Phase 7 (Twitch B) Trigger codes
pub const T_HYPE_TRAIN_START: u32 = 108;
pub const T_HYPE_TRAIN_UPDATE: u32 = 109;
pub const T_HYPE_TRAIN_LEVEL_UP: u32 = 110;
pub const T_HYPE_TRAIN_END: u32 = 111;
pub const T_REWARD_REDEMPTION: u32 = 112;
pub const T_REWARD_CREATED: u32 = 113;
pub const T_REWARD_UPDATED: u32 = 114;
pub const T_REWARD_DELETED: u32 = 115;
pub const T_STREAM_UPDATE: u32 = 118;
pub const T_POLL_CREATED: u32 = 125;
pub const T_POLL_UPDATED: u32 = 126;
pub const T_POLL_COMPLETED: u32 = 127;
pub const T_PREDICTION_CREATED: u32 = 128;
pub const T_PREDICTION_UPDATED: u32 = 129;
pub const T_PREDICTION_COMPLETED: u32 = 130;
pub const T_PREDICTION_CANCELED: u32 = 131;
pub const T_PREDICTION_LOCKED: u32 = 132;
pub const T_AD_RUN: u32 = 139;
pub const T_GOAL_BEGIN: u32 = 148;
pub const T_GOAL_PROGRESS: u32 = 149;
pub const T_GOAL_END: u32 = 150;
pub const T_POLL_TERMINATED: u32 = 161;
pub const T_VIEWER_COUNT_UPDATE: u32 = 164;
pub const T_REWARD_REDEMPTION_UPDATED: u32 = 171;
pub const T_UPCOMING_AD: u32 = 186;
pub const T_AUTOMATIC_REWARD_REDEMPTION: u32 = 194;
pub const T_POWER_UP_REDEMPTION: u32 = 196;
pub const T_POLL_ARCHIVED: u32 = 473;
pub const T_CUSTOM_POWER_UP_REDEMPTION: u32 = 496;

// Phase 8 (Twitch C) Trigger codes
pub const T_SUB_COUNTER_ROLLOVER: u32 = 121;
pub const T_PRESENT_VIEWERS: u32 = 124;
pub const T_CHAT_MESSAGE_DELETED: u32 = 135;
pub const T_USER_TIMED_OUT: u32 = 136;
pub const T_USER_BANNED: u32 = 137;
pub const T_CHARITY_DONATION: u32 = 141;
pub const T_CHARITY_COMPLETED: u32 = 142;
pub const T_SHOUTOUT_CREATED: u32 = 144;
pub const T_USER_UNTIMED_OUT: u32 = 145;
pub const T_CHARITY_STARTED: u32 = 146;
pub const T_CHARITY_PROGRESS: u32 = 147;
pub const T_SHIELD_MODE_BEGIN: u32 = 151;
pub const T_SHIELD_MODE_END: u32 = 152;
pub const T_SHOUTOUT_RECEIVED: u32 = 156;
pub const T_CHAT_CLEARED: u32 = 157;
pub const T_PYRAMID_SUCCESS: u32 = 162;
pub const T_PYRAMID_BROKEN: u32 = 163;
pub const T_GUEST_STAR_SESSION_BEGIN: u32 = 165;
pub const T_GUEST_STAR_SESSION_END: u32 = 166;
pub const T_GUEST_STAR_GUEST_UPDATE: u32 = 167;
pub const T_GUEST_STAR_SETTINGS_UPDATE: u32 = 169;
pub const T_SEVEN_TV_EMOTE_ADDED: u32 = 180;
pub const T_SEVEN_TV_EMOTE_REMOVED: u32 = 181;
pub const T_BETTER_TTV_EMOTE_ADDED: u32 = 182;
pub const T_BETTER_TTV_EMOTE_REMOVED: u32 = 183;
pub const T_MODERATOR_ADDED: u32 = 187;
pub const T_MODERATOR_REMOVED: u32 = 188;
pub const T_VIP_ADDED: u32 = 189;
pub const T_VIP_REMOVED: u32 = 190;
pub const T_USER_UNBANNED: u32 = 191;
pub const T_UNBAN_REQUEST_APPROVED: u32 = 192;
pub const T_UNBAN_REQUEST_DENIED: u32 = 193;
pub const T_UNBAN_REQUEST_CREATED: u32 = 195;
pub const T_CHAT_MODE_EMOTE_ON: u32 = 451;
pub const T_CHAT_MODE_EMOTE_OFF: u32 = 452;
pub const T_CHAT_MODE_FOLLOWER_ON: u32 = 453;
pub const T_CHAT_MODE_FOLLOWER_OFF: u32 = 454;
pub const T_CHAT_MODE_FOLLOWER_CHANGED: u32 = 455;
pub const T_CHAT_MODE_SLOW_ON: u32 = 456;
pub const T_CHAT_MODE_SLOW_OFF: u32 = 457;
pub const T_CHAT_MODE_SLOW_CHANGED: u32 = 458;
pub const T_CHAT_MODE_SUBSCRIBER_ON: u32 = 459;
pub const T_CHAT_MODE_SUBSCRIBER_OFF: u32 = 460;
pub const T_CHAT_MODE_UNIQUE_ON: u32 = 461;
pub const T_CHAT_MODE_UNIQUE_OFF: u32 = 462;
pub const T_AUTOMOD_MESSAGE_HELD: u32 = 463;
pub const T_AUTOMOD_MESSAGE_UPDATED: u32 = 464;
pub const T_BLOCKED_TERMS_ADDED: u32 = 465;
pub const T_BLOCKED_TERMS_DELETED: u32 = 466;
pub const T_WARNED_USER: u32 = 467;
pub const T_SUSPICIOUS_USER_UPDATE: u32 = 468;
pub const T_PERMITTED_TERMS_ADDED: u32 = 469;
pub const T_PERMITTED_TERMS_DELETED: u32 = 470;
pub const T_WARNING_ACKNOWLEDGED: u32 = 471;
pub const T_WATCH_STREAK: u32 = 472;
pub const T_SHARED_CHAT_SESSION_BEGIN: u32 = 474;
pub const T_SHARED_CHAT_SESSION_UPDATE: u32 = 475;
pub const T_SHARED_CHAT_SESSION_END: u32 = 476;
pub const T_PRIME_PAID_UPGRADE: u32 = 477;
pub const T_PAY_IT_FORWARD: u32 = 478;
pub const T_GIFT_PAID_UPGRADE: u32 = 479;
pub const T_BITS_BADGE_TIER: u32 = 480;
pub const T_SHARED_CHAT_ANNOUNCEMENT: u32 = 481;
pub const T_SHARED_CHAT_RAID: u32 = 482;
pub const T_SHARED_CHAT_PRIME_PAID_UPGRADE: u32 = 483;
pub const T_SHARED_CHAT_GIFT_PAID_UPGRADE: u32 = 484;
pub const T_SHARED_CHAT_PAY_IT_FORWARD: u32 = 485;
pub const T_SHARED_CHAT_SUB: u32 = 486;
pub const T_SHARED_CHAT_RESUB: u32 = 487;
pub const T_SHARED_CHAT_SUB_GIFT: u32 = 488;
pub const T_SHARED_CHAT_COMMUNITY_SUB_GIFT: u32 = 489;
pub const T_SHARED_CHAT_USER_BANNED: u32 = 490;
pub const T_SHARED_CHAT_USER_UNBANNED: u32 = 491;
pub const T_SHARED_CHAT_USER_TIMED_OUT: u32 = 492;
pub const T_SHARED_CHAT_USER_UNTIMED_OUT: u32 = 493;
pub const T_SHARED_CHAT_MESSAGE_DELETED: u32 = 494;
pub const T_SUSPICIOUS_USER_MESSAGE: u32 = 495;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct TwitchConfig {
    /// Not connected at start (it is by default, once logged in).
    pub manual_connect: bool,
    pub broadcaster: Option<TwitchAccount>,
    pub bot: Option<TwitchAccount>,
    pub first_words_auto_reset: bool,
    /// The sub counter starts again at this (and Sub Counter Rollover fires); 0 never.
    pub sub_counter_rollover: u64,
    pub ignore_bot_internal: bool,
    /// Overrides the EventSub WebSocket URL (for testing or proxying).
    pub eventsub_url: Option<String>,
    /// The channel to read and moderate (its login); empty: the logged-in account's own. Someone else's
    /// works for a moderator: what needs the owner's login (channel points, bits, polls...) is left out.
    pub channel: String,
    /// `channel`'s user id, looked up on connecting.
    pub channel_id: String,
    /// The broadcaster's login also asks for the permissions a few tools need (blocked terms, AutoMod
    /// level, chat colour, blocking, the schedule), once the user chose to give them.
    pub more_permissions: bool,
    /// The user's own Twitch app (a public client with the device flow); empty: the Streamerz app.
    /// Logins belong to the app that made them, so changing it signs both accounts out.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub client_id: String,
    /// The latest subscriber Streamerz saw (a Sub, Resub or Gift Sub): Twitch has no call for it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub latest_subscriber: Option<Value>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// Whether `c` reads someone else's channel (set, and not the logged-in account's).
pub fn other_channel(c: &Config) -> bool {
    let ch = c.twitch.channel.trim();
    !ch.is_empty()
        && c.twitch
            .broadcaster
            .as_ref()
            .is_none_or(|b| !b.login.eq_ignore_ascii_case(ch))
}

/// A Twitch error (as `helix` and the logins return it) in a person's words: what happened, not the
/// HTTP status and JSON. The raw text stays in the Log.
pub fn plain_error(error: &str) -> String {
    let message = error
        .find('{')
        .and_then(|at| serde_json::from_str::<Value>(&error[at..]).ok())
        .and_then(|v| v.get("message").and_then(Value::as_str).map(str::to_string))
        .unwrap_or_default();
    let status = error
        .split("HTTP ")
        .nth(1)
        .and_then(|rest| rest.split_whitespace().next())
        .and_then(|code| code.parse::<u16>().ok());
    let lower = message.to_lowercase();
    let key = if lower.contains("broadcaster_id must match") || lower.contains("must be the broadcaster") {
        "twitch.error.owner_only"
    } else if lower.contains("missing scope") || lower.contains("scope") && status == Some(401) {
        "twitch.error.scope"
    } else {
        match status {
            Some(401) => "twitch.error.login",
            Some(403) if lower.contains("affiliate") || lower.contains("partner") => "twitch.error.affiliate",
            Some(403) => "twitch.error.forbidden",
            Some(404) => "twitch.error.not_found",
            Some(429) => "twitch.error.busy",
            Some(500..=599) => "twitch.error.down",
            _ if error.contains("No broadcaster account") => "twitch.error.no_login",
            _ if message.is_empty() => return error.to_string(),
            _ => return message,
        }
    };
    crate::i18n::tr(key).to_string()
}

/// The id of the channel read: the one set, else the logged-in account's.
pub fn channel_id(c: &Config) -> String {
    if other_channel(c) {
        c.twitch.channel_id.clone()
    } else {
        c.twitch
            .broadcaster
            .as_ref()
            .map(|b| b.user_id.clone())
            .unwrap_or_default()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct TwitchAccount {
    pub user_id: String,
    pub login: String,
    pub display_name: String,
    pub token: TwitchToken,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct TwitchToken {
    pub access_token: String,
    pub refresh_token: String,
    pub scope: Vec<String>,
    pub expires_at: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DeviceCodeResp {
    pub device_code: String,
    pub user_code: String,
    pub verification_uri: String,
    pub expires_in: u64,
    pub interval: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TokenResp {
    pub access_token: String,
    pub refresh_token: String,
    pub expires_in: u64,
    pub scope: Vec<String>,
    pub token_type: String,
}

/// Commands sent to the Twitch background runner.
pub enum TwitchCmd {
    SendMessage {
        text: String,
        reply_id: Option<String>,
        use_bot: bool,
        fallback: bool,
        resp: oneshot::Sender<Result<(), String>>,
    },
    SendAnnouncement {
        text: String,
        color: String,
        use_bot: bool,
        fallback: bool,
        resp: oneshot::Sender<Result<(), String>>,
    },
    StartRaid {
        target_login: String,
        resp: oneshot::Sender<Result<bool, String>>,
    },
    CancelRaid {
        resp: oneshot::Sender<Result<(), String>>,
    },
    Helix {
        method: &'static str,
        path: String,
        query: Vec<(String, String)>,
        body: Option<Value>,
        use_bot: bool,
        fallback: bool,
        resp: oneshot::Sender<Result<Value, String>>,
    },
    ResolveUserId {
        login: String,
        resp: oneshot::Sender<Result<String, String>>,
    },
    Connect,
    Disconnect,
}

/// A cloneable handle to communicate with the Twitch task.
pub type TwitchHandle = Handle<TwitchCmd>;

impl ConnectionCommand for TwitchCmd {
    const CONNECT: Self = Self::Connect;
    const DISCONNECT: Self = Self::Disconnect;
}

const REPLY_ERRORS: ReplyErrors = ReplyErrors {
    down: "Twitch task stopped",
    cancelled: "Twitch task stopped",
    timeout: None,
};

impl TwitchHandle {
    pub async fn send_message(
        &self,
        text: String,
        reply_id: Option<String>,
        use_bot: bool,
        fallback: bool,
    ) -> Result<(), String> {
        ask(&self.tx, REPLY_ERRORS, |resp| TwitchCmd::SendMessage {
            text,
            reply_id,
            use_bot,
            fallback,
            resp,
        })
        .await
    }

    pub async fn send_announcement(
        &self,
        text: String,
        color: String,
        use_bot: bool,
        fallback: bool,
    ) -> Result<(), String> {
        ask(&self.tx, REPLY_ERRORS, |resp| TwitchCmd::SendAnnouncement {
            text,
            color,
            use_bot,
            fallback,
            resp,
        })
        .await
    }

    pub async fn start_raid(&self, target_login: String) -> Result<bool, String> {
        ask(&self.tx, REPLY_ERRORS, |resp| TwitchCmd::StartRaid {
            target_login,
            resp,
        })
        .await
    }

    pub async fn cancel_raid(&self) -> Result<(), String> {
        ask(&self.tx, REPLY_ERRORS, |resp| TwitchCmd::CancelRaid { resp }).await
    }

    pub async fn helix(
        &self,
        method: &'static str,
        path: &str,
        query: Vec<(&str, &str)>,
        body: Option<Value>,
        use_bot: bool,
        fallback: bool,
    ) -> Result<Value, String> {
        ask(&self.tx, REPLY_ERRORS, |resp| TwitchCmd::Helix {
            method,
            path: path.to_string(),
            query: query.into_iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(),
            body,
            use_bot,
            fallback,
            resp,
        })
        .await
    }

    pub async fn resolve_user_id(&self, login: &str) -> Result<String, String> {
        ask(&self.tx, REPLY_ERRORS, |resp| TwitchCmd::ResolveUserId {
            login: login.to_string(),
            resp,
        })
        .await
    }
}

/// Start Device Code OAuth flow.
pub async fn device_flow_start(client_id: &str, scopes: &[&str]) -> Result<DeviceCodeResp, String> {
    let scope_str = scopes.join(" ");
    let body = format!(
        "client_id={}&scopes={}",
        commands::url_encode(client_id),
        commands::url_encode(&scope_str)
    );
    let headers = vec![("Content-Type".into(), "application/x-www-form-urlencoded".into())];
    let res = crate::http::request("POST", OAUTH_DEVICE_URL, &headers, body.as_bytes()).await?;
    if res.status != 200 {
        return Err(format!("Device flow start failed: HTTP {} {}", res.status, res.text()));
    }
    serde_json::from_slice(&res.body).map_err(|e| format!("Failed to parse device response: {e}"))
}

/// Poll Device Code OAuth token endpoint. Returns Ok(None) while authorization is pending.
pub async fn device_flow_poll(client_id: &str, device_code: &str) -> Result<Option<TokenResp>, String> {
    let body = format!(
        "client_id={}&device_code={}&grant_type=urn:ietf:params:oauth:grant-type:device_code",
        commands::url_encode(client_id),
        commands::url_encode(device_code)
    );
    let headers = vec![("Content-Type".into(), "application/x-www-form-urlencoded".into())];
    let res = crate::http::request("POST", OAUTH_TOKEN_URL, &headers, body.as_bytes()).await?;
    if res.status == 200 {
        let token: TokenResp = serde_json::from_slice(&res.body).map_err(|e| format!("Bad token response: {e}"))?;
        Ok(Some(token))
    } else {
        let text = res.text();
        if text.contains("authorization_pending") {
            Ok(None)
        } else {
            Err(format!("Token poll failed: HTTP {} {}", res.status, text))
        }
    }
}

/// Refresh an OAuth token.
pub async fn refresh_token(client_id: &str, refresh_token: &str) -> Result<TokenResp, String> {
    let body = format!(
        "client_id={}&grant_type=refresh_token&refresh_token={}",
        commands::url_encode(client_id),
        commands::url_encode(refresh_token)
    );
    let headers = vec![("Content-Type".into(), "application/x-www-form-urlencoded".into())];
    let res = crate::http::request("POST", OAUTH_TOKEN_URL, &headers, body.as_bytes()).await?;
    if res.status != 200 {
        return Err(format!("Refresh token failed: HTTP {} {}", res.status, res.text()));
    }
    serde_json::from_slice(&res.body).map_err(|e| format!("Bad refresh response: {e}"))
}

/// Fetch user details from Helix `/users`.
pub async fn fetch_user(client_id: &str, access_token: &str, login: Option<&str>) -> Result<TwitchAccount, String> {
    let url = match login {
        Some(l) => format!("{HELIX_URL}/users?login={}", commands::url_encode(l)),
        None => format!("{HELIX_URL}/users"),
    };
    let headers = vec![
        ("Client-Id".into(), client_id.into()),
        ("Authorization".into(), format!("Bearer {access_token}")),
    ];
    let res = crate::http::read("GET", &url, &headers, b"").await?;
    if res.status != 200 {
        return Err(format!("Helix users failed: HTTP {} {}", res.status, res.text()));
    }
    let val: Value = serde_json::from_slice(&res.body).map_err(|e| format!("Bad users JSON: {e}"))?;
    let data = val.get("data").and_then(Value::as_array).ok_or("No user data array")?;
    let user = data.first().ok_or("No user found")?;
    Ok(TwitchAccount {
        user_id: user.get("id").and_then(Value::as_str).unwrap_or("").into(),
        login: user.get("login").and_then(Value::as_str).unwrap_or("").into(),
        display_name: user.get("display_name").and_then(Value::as_str).unwrap_or("").into(),
        token: TwitchToken {
            access_token: access_token.into(),
            ..Default::default()
        },
    })
}

/// Helper to parse hex colors like `#e5e5e5` into RGB.
pub fn parse_hex_color(hex: &str) -> (i64, i64, i64) {
    let s = hex.trim_start_matches('#');
    // Two hex digits, nothing else (from_str_radix alone takes a sign: "+F").
    let part = |at: usize| {
        s.get(at..at + 2)
            .filter(|h| h.bytes().all(|b| b.is_ascii_hexdigit()))
            .and_then(|h| i64::from_str_radix(h, 16).ok())
            .unwrap_or(255)
    };
    if s.len() >= 6 && s.is_ascii() {
        (part(0), part(2), part(4))
    } else {
        (255, 255, 255)
    }
}

pub fn populate_broadcaster_vars(args: &mut Obj, broadcaster: &TwitchAccount) {
    crate::platform_args::broadcaster(
        args,
        "broadcastUserName",
        broadcaster.user_id.as_str().into(),
        broadcaster.login.as_str(),
        Some(&broadcaster.display_name),
    );
    args.insert("broadcastIsAffiliate".into(), false.into());
    args.insert("broadcastIsPartner".into(), false.into());
}

pub fn populate_user_vars(args: &mut Obj, user_id: &str, login: &str, display: &str, role: u8, sub: bool) {
    crate::platform_args::user(args, "twitch", user_id.into(), login, display);
    args.insert("isSubscribed".into(), sub.into());
    args.insert("isModerator".into(), (role == 3 || role == 4).into());
    args.insert("isVip".into(), (role == 2).into());
    args.insert("badges".into(), Value::Array(vec![]));
    args.insert("badgeCount".into(), 0.into());
}

/// Twitch's official 15-color default username palette (used when a chatter hasn't set a custom color).
pub const DEFAULT_COLORS: [&str; 15] = [
    "#FF0000", "#0000FF", "#008000", "#B22222", "#FF7F50", "#9ACD32", "#FF4500", "#2E8B57", "#DAA520", "#D2691E",
    "#5F9EA0", "#1E90FF", "#FF69B4", "#8A2BE2", "#00FF7F",
];

/// Deterministic default Twitch chat color for `login_or_name`.
pub fn default_user_color(login_or_name: &str) -> &'static str {
    let s = login_or_name.trim();
    if s.is_empty() {
        return "#ADADB8";
    }
    let sum = s
        .bytes()
        .fold(0usize, |acc, b| acc.wrapping_add(b.to_ascii_lowercase() as usize));
    DEFAULT_COLORS[sum % DEFAULT_COLORS.len()]
}

/// Streamer.bot's `badges` (Name, Version, ImageUrl) and `badgeCount`, from a message's badges.
fn set_badges(args: &mut Obj, badges: &[Value], global_only: bool) {
    let list: Vec<Value> = badges
        .iter()
        .map(|b| {
            let (set, v) = (b["set_id"].as_str().unwrap_or(""), b["id"].as_str().unwrap_or(""));
            let key = format!("{set}/{v}");
            let url = if global_only {
                global_badge_url(&key)
                    .or_else(|| global_badge_url(&format!("{set}/0")))
                    .unwrap_or_default()
            } else {
                badge_url(&key).unwrap_or_default()
            };
            json!({"name": set, "version": v.parse::<i64>().unwrap_or(0), "key": key, "imageUrl": url})
        })
        .collect();
    args.insert("badgeCount".into(), list.len().into());
    args.insert("badges".into(), list.into());
}

#[derive(Default)]
pub struct ReplyInfo {
    pub msg_id: String,
    pub user_id: String,
    pub user_login: String,
    pub user_name: String,
    pub msg_body: String,
}

#[derive(Default)]
pub struct ChatContext<'a> {
    pub text: &'a str,
    pub msg_id: &'a str,
    pub bits: u64,
    pub role: u8,
    pub color: &'a str,
    pub reply: Option<&'a ReplyInfo>,
    pub internal: bool,
    /// Nobody reads its words (`Engine::reads_words`): they are left out.
    pub unread: bool,
}

pub fn populate_chat_vars(args: &mut Obj, ctx: &ChatContext) {
    let text = ctx.text;
    args.insert("message".into(), text.into());
    args.insert("messageStripped".into(), text.into());
    args.insert("messageCheermotesStripped".into(), text.into());
    args.insert("msgId".into(), ctx.msg_id.into());
    args.insert("bits".into(), ctx.bits.into());
    args.insert("role".into(), (ctx.role as i64).into());
    let fallback_color = args
        .get("userName")
        .or_else(|| args.get("user"))
        .and_then(Value::as_str)
        .map_or("#ADADB8", default_user_color);
    let color_str = if ctx.color.is_empty() {
        fallback_color
    } else {
        ctx.color
    };
    args.insert("color".into(), color_str.into());
    let (r, g, b) = parse_hex_color(color_str);
    args.insert("colorR".into(), r.into());
    args.insert("colorG".into(), g.into());
    args.insert("colorB".into(), b.into());
    args.insert("emoteCount".into(), 0.into());
    args.insert("emotes".into(), Value::Array(vec![]));
    args.insert("isHighlight".into(), false.into());
    args.insert("isAction".into(), false.into());
    args.insert("internal".into(), ctx.internal.into());
    if ctx.unread {
        commands::raw_input(text, args);
    } else {
        commands::input_args(text, text, args);
    }
    if let Some(rep) = ctx.reply {
        args.insert("isReply".into(), true.into());
        args.insert("reply.msgId".into(), rep.msg_id.as_str().into());
        args.insert("reply.userId".into(), rep.user_id.as_str().into());
        args.insert("reply.userLogin".into(), rep.user_login.as_str().into());
        args.insert("reply.userName".into(), rep.user_name.as_str().into());
        args.insert("reply.msgBody".into(), rep.msg_body.replace(' ', r"\s").into());
        args.insert("reply.threadMsgId".into(), rep.msg_id.as_str().into());
        args.insert("reply.threadUserLogin".into(), rep.user_login.as_str().into());
    } else {
        args.insert("isReply".into(), false.into());
    }
}

/// What Helix's Send Chat Message answered with a 200: an error when Twitch dropped the message anyway
/// (AutoMod, a duplicate, too long...), with its reason.
fn chat_sent(body: &[u8]) -> Result<(), String> {
    let v: Value = serde_json::from_slice(body).unwrap_or_default();
    let d = &v["data"][0];
    if d["is_sent"] != false {
        return Ok(());
    }
    let reason = &d["drop_reason"];
    let why = [&reason["message"], &reason["code"]]
        .into_iter()
        .find_map(|r| r.as_str().filter(|r| !r.is_empty()))
        .unwrap_or("no reason given");
    Err(format!("Twitch didn't send the message: {why}"))
}

/// The message this one replies to, if it is a reply (`"reply": null` on a message that isn't one).
fn reply_of(event: &Value) -> Option<ReplyInfo> {
    let r = event.get("reply").filter(|r| r.is_object())?;
    let field = |k: &str| r.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    Some(ReplyInfo {
        msg_id: field("parent_message_id"),
        user_id: field("parent_user_id"),
        user_login: field("parent_user_login"),
        user_name: field("parent_user_name"),
        msg_body: field("parent_message_body"),
    })
}

/// Helper to parse role and subscriber status from Twitch badges array.
pub fn parse_badges(badges: &[Value], is_broadcaster: bool) -> (u8, bool) {
    if is_broadcaster {
        return (4, false);
    }
    let mut role = 1;
    let mut sub = false;
    for b in badges {
        let set_id = b.get("set_id").and_then(Value::as_str).unwrap_or("");
        match set_id {
            "broadcaster" => role = 4,
            "moderator" | "lead_moderator" if role < 3 => role = 3,
            "vip" if role < 2 => role = 2,
            "subscriber" | "founder" => sub = true,
            _ => {}
        }
    }
    (role, sub)
}

/// Start the Twitch runner and return the communication handle.
pub fn start(engine: Rc<Engine>, cfg: &Arc<watch::Sender<Config>>) -> TwitchHandle {
    let (tx, rx) = mpsc::unbounded_channel();
    let is_connected = Arc::new(AtomicBool::new(false));
    let handle = TwitchHandle::new(tx, is_connected.clone());
    let runner = Runner {
        engine,
        cfg: cfg.clone(),
        rx,
        session_id: None,
        is_connected,
        wanted: Arc::new(AtomicBool::new(false)),
        read_task: None,
        read_anonymous: false,
    };
    tokio::task::spawn_local(runner.run());
    handle
}

struct Runner {
    engine: Rc<Engine>,
    cfg: Arc<watch::Sender<Config>>,
    rx: mpsc::UnboundedReceiver<TwitchCmd>,
    session_id: Option<String>,
    is_connected: Arc<AtomicBool>,
    wanted: Arc<AtomicBool>,
    /// The EventSub supervisor + read loop; aborted on Disconnect, which closes the socket and stops
    /// the session's other tasks (they are `Abort` guards inside it).
    read_task: Option<tokio::task::JoinHandle<()>>,
    /// `read_task` is the chat read without a login (irc.rs), not the logged-in EventSub session.
    read_anonymous: bool,
}

/// How long an EventSub socket may say nothing: its keepalive time (10 s unless it says) and a margin.
fn stale_after(welcome: &Value) -> Duration {
    let keep = welcome
        .pointer("/payload/session/keepalive_timeout_seconds")
        .and_then(Value::as_u64)
        .unwrap_or(10);
    Duration::from_secs(keep + 20)
}

/// A token is refreshed 5 minutes before it expires (or when its expiry is unknown).
pub fn needs_refresh(t: &TwitchToken, now: u64) -> bool {
    !t.refresh_token.is_empty() && (t.expires_at == 0 || now + 300 >= t.expires_at)
}

thread_local! {
    /// One refresh at a time: a refresh token is good once, so two at once make the second one fail and
    /// wipe the login the first just renewed.
    static REFRESHING: Rc<tokio::sync::Mutex<()>> = Rc::default();
}

/// Renew the logins about to run out, outside a connection (the check at start): a refused one asks
/// for a new login.
pub async fn renew_logins(engine: &Rc<Engine>, cfg: &Arc<watch::Sender<Config>>) {
    refresh_accounts(engine, cfg, false).await;
}

/// Refresh broadcaster and/or bot tokens when about to expire (or unconditionally if `force`).
async fn refresh_accounts(engine: &Rc<Engine>, cfg: &Arc<watch::Sender<Config>>, force: bool) {
    if !engine.uses("twitch") {
        return;
    }
    refresh_with(engine, cfg, force, &[false, true], |rt| async move {
        refresh_token(&client_id(), &rt).await
    })
    .await;
}

/// Renew one account's token now (Twitch refused it): the bot's (`bot`) or the broadcaster's.
async fn refresh_one(engine: &Rc<Engine>, cfg: &Arc<watch::Sender<Config>>, bot: bool) {
    refresh_with(engine, cfg, true, &[bot], |rt| async move {
        refresh_token(&client_id(), &rt).await
    })
    .await;
}

/// Renew the tokens of `accounts` (false the broadcaster, true the bot) that need it, or all of them (`force`).
async fn refresh_with<F, Fut>(
    engine: &Rc<Engine>,
    cfg: &Arc<watch::Sender<Config>>,
    force: bool,
    accounts: &[bool],
    ask: F,
) where
    F: Fn(String) -> Fut,
    Fut: std::future::Future<Output = Result<TokenResp, String>>,
{
    let lock = REFRESHING.with(Rc::clone);
    let _one_at_a_time = lock.lock().await;
    let now = crate::fmt::now_secs();
    for &bot in accounts {
        let rt = {
            let c = cfg.borrow();
            let a = if bot { &c.twitch.bot } else { &c.twitch.broadcaster };
            match a {
                Some(a) if !a.token.refresh_token.is_empty() && (force || needs_refresh(&a.token, now)) => {
                    a.token.refresh_token.clone()
                }
                _ => continue,
            }
        };
        let who = if bot { "bot" } else { "broadcaster" };
        match ask(rt.clone()).await {
            Ok(t) => {
                let token = TwitchToken {
                    access_token: t.access_token,
                    refresh_token: t.refresh_token,
                    scope: t.scope,
                    expires_at: now + t.expires_in,
                };
                engine.change(move |c| {
                    let a = if bot {
                        &mut c.twitch.bot
                    } else {
                        &mut c.twitch.broadcaster
                    };
                    if let Some(a) = a {
                        a.token = token;
                    }
                });
                crate::say(format!("Twitch: refreshed {who} token"));
            }
            // A refresh token is good once: refused, it never works again. Forget it so nothing
            // retries it and Accounts shows that re-login is needed (unless the account got a newer one).
            Err(e) if e.contains("Invalid refresh token") => {
                engine.change(move |c| {
                    let a = if bot {
                        &mut c.twitch.bot
                    } else {
                        &mut c.twitch.broadcaster
                    };
                    if let Some(a) = a.as_mut().filter(|a| a.token.refresh_token == rt) {
                        a.token = TwitchToken::default();
                    }
                });
                crate::error(format!("Twitch: {who} login expired; log in again in Accounts"));
                crate::notify::login_needed("Twitch", bot);
            }
            Err(e) => crate::warn(format!("Twitch: token refresh failed for {who} ({e}); will retry")),
        }
    }
}

impl Runner {
    async fn run(mut self) {
        let start = {
            let t = &self.cfg.borrow().twitch;
            self.engine.uses("twitch") && !t.manual_connect && (t.broadcaster.is_some() || !t.channel.trim().is_empty())
        };
        if start {
            self.connect_eventsub().await;
        }

        while let Some(cmd) = self.rx.recv().await {
            self.handle_cmd(cmd).await;
        }
    }

    async fn refresh_if_needed(&self) {
        refresh_accounts(&self.engine, &self.cfg, false).await;
    }

    async fn handle_cmd(&mut self, cmd: TwitchCmd) {
        if !matches!(cmd, TwitchCmd::Connect | TwitchCmd::Disconnect) {
            self.refresh_if_needed().await;
        }
        match cmd {
            TwitchCmd::Connect if !self.engine.uses("twitch") => {}
            TwitchCmd::Connect => {
                self.connect_eventsub().await;
            }
            TwitchCmd::Disconnect => {
                self.disconnect();
            }
            TwitchCmd::SendMessage {
                text,
                reply_id,
                use_bot,
                fallback,
                resp,
            } => {
                let res = self
                    .send_chat_message(&text, reply_id.as_deref(), use_bot, fallback)
                    .await;
                let _ = resp.send(res);
            }
            TwitchCmd::SendAnnouncement {
                text,
                color,
                use_bot,
                fallback,
                resp,
            } => {
                let res = self.send_announcement(&text, &color, use_bot, fallback).await;
                let _ = resp.send(res);
            }
            TwitchCmd::StartRaid { target_login, resp } => {
                let res = self.start_raid(&target_login).await;
                let _ = resp.send(res);
            }
            TwitchCmd::CancelRaid { resp } => {
                let res = self.cancel_raid().await;
                let _ = resp.send(res);
            }
            TwitchCmd::Helix {
                method,
                path,
                query,
                body,
                use_bot,
                fallback,
                resp,
            } => {
                let res = self
                    .run_helix(method, &path, &query, body.as_ref(), use_bot, fallback)
                    .await;
                let _ = resp.send(res);
            }
            TwitchCmd::ResolveUserId { login, resp } => {
                let res = self.resolve_user_id(&login).await;
                let _ = resp.send(res);
            }
        }
    }

    fn disconnect(&mut self) {
        self.wanted.store(false, Ordering::Relaxed);
        if let Some(t) = self.read_task.take() {
            t.abort();
        }
        self.session_id = None;
        clear_channel_badges();
        self.engine.chat_polls_clear("twitch");
        self.engine.chat_unpinned("twitch", "");
        crate::host::polls_changed();
        if self.is_connected.swap(false, Ordering::Relaxed) {
            crate::host::changed();
            self.engine.fire(
                T_EVENTSUB_DISCONNECTED,
                "Broadcaster EventSub Disconnected",
                "Twitch/Connections",
                "twitch",
                &Obj::new(),
                |_| true,
            );
            self.engine.fire(
                T_CHAT_DISCONNECTED,
                "Broadcaster Chat Disconnected",
                "Twitch/Connections",
                "twitch",
                &Obj::new(),
                |_| true,
            );
            self.engine
                .emit("Twitch", "BroadcasterEventSubDisconnected", || json!({}));
            self.engine.emit("Twitch", "BroadcasterChatDisconnected", || json!({}));
            if self.cfg.borrow().twitch.bot.is_some() {
                self.engine.fire(
                    T_BOT_EVENTSUB_DISCONNECTED,
                    "Bot EventSub Disconnected",
                    "Twitch/Connections",
                    "twitch",
                    &Obj::new(),
                    |_| true,
                );
                self.engine.emit("Twitch", "BotEventSubDisconnected", || json!({}));
                self.engine.emit("Twitch", "BotChatDisconnected", || json!({}));
            }
            crate::say("Twitch: disconnected".into());
            crate::roles::clear("twitch");
            crate::host::changed();
        }
    }

    async fn connect_eventsub(&mut self) {
        let (anonymous, channel) = {
            let c = self.cfg.borrow();
            (c.twitch.broadcaster.is_none(), !c.twitch.channel.trim().is_empty())
        };
        // Already connected the way the logins ask for. A login made while the chat is read without one
        // goes on: the logged-in session takes that read's place.
        if self.is_connected.load(Ordering::Relaxed)
            && self.read_task.as_ref().is_some_and(|t| !t.is_finished())
            && self.read_anonymous == anonymous
        {
            return;
        }
        if anonymous && !channel {
            crate::error("Twitch: no account logged in and no channel set".into());
            return;
        }
        if self.is_connected.load(Ordering::Relaxed) && !self.read_anonymous {
            self.disconnect();
        }
        if let Some(t) = self.read_task.take() {
            t.abort();
        }
        // The read without a login said no "connected" trigger, so it leaves without a "disconnected" one.
        if self.is_connected.swap(false, Ordering::Relaxed) {
            self.engine.set_chat_viewers("twitch", None);
            crate::roles::clear("twitch");
            crate::host::changed();
        }
        self.read_anonymous = anonymous;
        // A channel and no login: its chat, read only.
        if anonymous {
            self.wanted.store(true, Ordering::Relaxed);
            let (engine, cfg) = (self.engine.clone(), self.cfg.clone());
            let (is_conn, wanted) = (self.is_connected.clone(), self.wanted.clone());
            self.read_task = Some(tokio::task::spawn_local(crate::irc::read(engine, cfg, is_conn, wanted)));
            return;
        }
        self.wanted.store(true, Ordering::Relaxed);
        let engine = self.engine.clone();
        let cfg = self.cfg.clone();
        let is_conn = self.is_connected.clone();
        let wanted = self.wanted.clone();
        self.read_task = Some(tokio::task::spawn_local(async move {
            supervise_eventsub(engine, cfg, is_conn, wanted).await;
        }));
    }

    async fn send_chat_message(
        &self,
        text: &str,
        reply_id: Option<&str>,
        use_bot: bool,
        fallback: bool,
    ) -> Result<(), String> {
        let (token, broadcaster_id, sender_id) = self.pick_account(use_bot, fallback)?;
        let url = format!("{HELIX_URL}/chat/messages");
        let headers = vec![
            ("Client-Id".into(), client_id()),
            ("Authorization".into(), format!("Bearer {token}")),
            ("Content-Type".into(), "application/json".into()),
        ];
        let mut body_map = json!({
            "broadcaster_id": broadcaster_id,
            "sender_id": sender_id,
            "message": text,
        });
        if let Some(r) = reply_id {
            if !r.is_empty() {
                body_map["reply_parent_message_id"] = r.into();
            }
        }
        let body = serde_json::to_vec(&body_map).unwrap();
        let res = crate::http::request_patiently("POST", &url, &headers, &body).await?;
        if res.status != 200 {
            return Err(format!("Send chat message failed: HTTP {} {}", res.status, res.text()));
        }
        chat_sent(&res.body)
    }

    async fn send_announcement(&self, text: &str, color: &str, use_bot: bool, fallback: bool) -> Result<(), String> {
        let (token, broadcaster_id, sender_id) = self.pick_account(use_bot, fallback)?;
        let color_norm = match color.to_ascii_lowercase().as_str() {
            "blue" => "blue",
            "green" => "green",
            "orange" => "orange",
            "purple" => "purple",
            _ => "primary",
        };
        let url = format!("{HELIX_URL}/chat/announcements?broadcaster_id={broadcaster_id}&moderator_id={sender_id}");
        let headers = vec![
            ("Client-Id".into(), client_id()),
            ("Authorization".into(), format!("Bearer {token}")),
            ("Content-Type".into(), "application/json".into()),
        ];
        let body = serde_json::to_vec(&json!({
            "message": text,
            "color": color_norm,
        }))
        .unwrap();
        let res = crate::http::request("POST", &url, &headers, &body).await?;
        if res.status != 200 && res.status != 204 {
            return Err(format!("Send announcement failed: HTTP {} {}", res.status, res.text()));
        }
        Ok(())
    }

    async fn start_raid(&self, target_login: &str) -> Result<bool, String> {
        let broadcaster = self.cfg.borrow().twitch.broadcaster.clone();
        let broadcaster = broadcaster.as_ref().ok_or("No broadcaster account")?;
        let token = &broadcaster.token.access_token;
        let from_id = &broadcaster.user_id;

        // Resolve target user (and their picture, for the raid triggers)
        let url = format!("{HELIX_URL}/users?login={}", commands::url_encode(target_login));
        let headers = vec![
            ("Client-Id".into(), client_id()),
            ("Authorization".into(), format!("Bearer {token}")),
        ];
        let r = crate::http::read("GET", &url, &headers, b"").await?;
        let user = serde_json::from_slice::<Value>(&r.body).unwrap_or_default()["data"][0].clone();
        let to_id = user["id"]
            .as_str()
            .ok_or_else(|| format!("no Twitch user {target_login}"))?;

        let url = format!("{HELIX_URL}/raids?from_broadcaster_id={from_id}&to_broadcaster_id={to_id}");
        let res = crate::http::request("POST", &url, &headers, b"").await?;
        if res.status == 200 || res.status == 204 {
            let mut args = Obj::new();
            populate_broadcaster_vars(&mut args, broadcaster);
            let raided = raid_target(&user);
            args.extend(raided.clone());
            // Who goes along: the live count when it's known, else asked once.
            let viewers = match self.engine.chat_viewers()[0] {
                Some(n) => n,
                None => {
                    let url = format!("{HELIX_URL}/streams?user_id={from_id}");
                    match crate::http::read("GET", &url, &headers, b"").await {
                        Ok(r) => live_viewers(&serde_json::from_slice(&r.body).unwrap_or_default()).unwrap_or(0),
                        Err(_) => 0,
                    }
                }
            };
            args.insert("viewers".into(), viewers.into());
            // Raid Send and Raid Cancelled say who too.
            SEEN.with_borrow_mut(|s| s.raid = Some(raided));
            go(
                &self.engine,
                T_RAID_START,
                "Raid Start",
                "Twitch/Raid",
                "RaidStart",
                &args,
            );
            Ok(true)
        } else {
            crate::error(format!("Start raid failed: HTTP {} {}", res.status, res.text()));
            Ok(false)
        }
    }

    async fn cancel_raid(&self) -> Result<(), String> {
        let broadcaster = self.cfg.borrow().twitch.broadcaster.clone();
        let broadcaster = broadcaster.as_ref().ok_or("No broadcaster account")?;
        let token = &broadcaster.token.access_token;
        let from_id = &broadcaster.user_id;

        let url = format!("{HELIX_URL}/raids?broadcaster_id={from_id}");
        let headers = vec![
            ("Client-Id".into(), client_id()),
            ("Authorization".into(), format!("Bearer {token}")),
        ];
        let res = crate::http::request("DELETE", &url, &headers, b"").await?;
        if res.status == 200 || res.status == 204 {
            let mut args = Obj::new();
            populate_broadcaster_vars(&mut args, broadcaster);
            args.extend(SEEN.with_borrow_mut(|s| s.raid.take()).unwrap_or_default());
            self.engine.fire(
                T_RAID_CANCELLED,
                "Raid Cancelled",
                "Twitch/Raid",
                "twitch",
                &args,
                |_| true,
            );
            self.engine.emit("Twitch", "RaidCancelled", || &args);
            Ok(())
        } else {
            Err(format!("Cancel raid failed: HTTP {} {}", res.status, res.text()))
        }
    }

    async fn resolve_user_id(&self, login: &str) -> Result<String, String> {
        if login.is_empty() {
            return Err("Empty login".into());
        }
        let broadcaster = self.cfg.borrow().twitch.broadcaster.clone();
        let broadcaster = broadcaster.as_ref().ok_or("No broadcaster account")?;
        let token = &broadcaster.token.access_token;
        match fetch_user(&client_id(), token, Some(login)).await {
            Ok(u) => Ok(u.user_id),
            Err(e) => {
                if login.chars().all(|c| c.is_ascii_digit()) {
                    Ok(login.to_string())
                } else {
                    Err(e)
                }
            }
        }
    }

    async fn run_helix(
        &self,
        method: &'static str,
        path: &str,
        query: &[(String, String)],
        body: Option<&Value>,
        use_bot: bool,
        fallback: bool,
    ) -> Result<Value, String> {
        let (token, broadcaster_id, sender_id) = self.pick_account(use_bot, fallback)?;
        // Who moderates: the logged-in account (on someone else's channel, a moderator there).
        let moderator_id = {
            let c = self.cfg.borrow();
            c.twitch
                .broadcaster
                .as_ref()
                .map(|b| b.user_id.clone())
                .unwrap_or_default()
        };
        let mut qs = Vec::new();
        for (k, v) in query {
            let val = match v.as_str() {
                "{broadcaster_id}" => broadcaster_id.as_str(),
                "{sender_id}" => sender_id.as_str(),
                "{moderator_id}" => moderator_id.as_str(),
                _ => v.as_str(),
            };
            qs.push(format!("{}={}", commands::url_encode(k), commands::url_encode(val)));
        }
        let url = if qs.is_empty() {
            format!("{HELIX_URL}/{path}")
        } else {
            format!("{HELIX_URL}/{path}?{}", qs.join("&"))
        };
        let mut headers = vec![
            ("Client-Id".into(), client_id()),
            ("Authorization".into(), format!("Bearer {token}")),
        ];
        let bytes = if let Some(b) = body {
            headers.push(("Content-Type".into(), "application/json".into()));
            // The same placeholders as the query, as whole JSON strings in the body.
            let ids = |x: &str| serde_json::to_string(x).unwrap_or_default();
            serde_json::to_string(b)
                .unwrap_or_default()
                .replace("\"{broadcaster_id}\"", &ids(&broadcaster_id))
                .replace("\"{sender_id}\"", &ids(&sender_id))
                .replace("\"{moderator_id}\"", &ids(&moderator_id))
                .into_bytes()
        } else {
            Vec::new()
        };
        let res = crate::http::call(method, &url, &headers, &bytes).await?;
        if res.status >= 200 && res.status < 300 {
            if res.body.is_empty() {
                Ok(Value::Null)
            } else {
                serde_json::from_slice(&res.body).map_err(|e| format!("Invalid JSON from Helix: {e}"))
            }
        } else {
            Err(format!(
                "Helix {method} {path} failed: HTTP {} {}",
                res.status,
                res.text()
            ))
        }
    }

    fn pick_account(&self, use_bot: bool, fallback: bool) -> Result<(String, String, String), String> {
        let c = self.cfg.borrow();
        let broadcaster = c.twitch.broadcaster.as_ref().ok_or("No broadcaster account")?;
        // The channel acted on: the one read (someone else's for a moderator), else the account's own.
        let chan = channel_id(&c);
        if broadcaster.token.access_token.is_empty() {
            if crate::secrets::is_locked() {
                return Err("System keyring is locked; unlock it to use saved Twitch login".into());
            }
            crate::notify::login_needed("Twitch", false);
            return Err("Twitch broadcaster login expired; log in again in Accounts".into());
        }
        if use_bot {
            if let Some(bot) = &c.twitch.bot {
                if !bot.token.access_token.is_empty() {
                    return Ok((bot.token.access_token.clone(), chan.clone(), bot.user_id.clone()));
                } else if fallback {
                    return Ok((
                        broadcaster.token.access_token.clone(),
                        chan.clone(),
                        broadcaster.user_id.clone(),
                    ));
                } else {
                    crate::notify::login_needed("Twitch", true);
                    return Err("Twitch bot login expired and fallback disabled".into());
                }
            } else if fallback {
                return Ok((
                    broadcaster.token.access_token.clone(),
                    chan.clone(),
                    broadcaster.user_id.clone(),
                ));
            } else {
                return Err("Bot account not configured and fallback disabled".into());
            }
        }
        Ok((
            broadcaster.token.access_token.clone(),
            chan.clone(),
            broadcaster.user_id.clone(),
        ))
    }
}

/// The logged-in account as the channel read: itself, or (someone else's channel) the channel's id and
/// names with this account's login.
async fn channel_view(cfg: &Arc<watch::Sender<Config>>, me: TwitchAccount) -> Result<TwitchAccount, String> {
    let (other, login, known) = {
        let c = cfg.borrow();
        let login = c.twitch.channel.trim().trim_start_matches('@').to_lowercase();
        (other_channel(&c), login, c.twitch.channel_id.clone())
    };
    if !other {
        return Ok(me);
    }
    let found = fetch_user(&client_id(), &me.token.access_token, Some(&login))
        .await
        .map_err(|e| format!("no channel @{login} ({e})"))?;
    if found.user_id != known {
        let id = found.user_id.clone();
        cfg.send_modify(|c| c.twitch.channel_id = id);
        let _ = crate::save(&cfg.borrow());
    }
    crate::emotes::load_local(&cfg.borrow());
    Ok(TwitchAccount {
        user_id: found.user_id,
        login: found.login,
        display_name: found.display_name,
        token: me.token,
    })
}

/// After the channel read could not be looked up: the failure is shown and the wait before the next try is
/// returned, or None when there is no such channel (trying again won't find it). A refused login is
/// renewed first; one that can't be is found gone at the next try.
async fn view_retry(
    error: &str,
    engine: &Rc<Engine>,
    cfg: &Arc<watch::Sender<Config>>,
    retries: &mut u32,
) -> Option<Duration> {
    use crate::core::status::{record_failure, Failure};
    if error.contains("No user found") {
        record_failure("twitch", Failure::NotFound);
        return None;
    }
    if error.contains("HTTP 401") {
        record_failure("twitch", Failure::Handshake);
        refresh_one(engine, cfg, false).await;
    } else {
        record_failure("twitch", Failure::Connect);
    }
    Some(crate::http::reconnect_delay(retries, 30))
}

async fn supervise_eventsub(
    engine: Rc<Engine>,
    cfg: Arc<watch::Sender<Config>>,
    is_connected: Arc<AtomicBool>,
    wanted: Arc<AtomicBool>,
) {
    let mut retries = 0;
    let mut logged_locked = false;
    let mut first_connect_log = true;
    // When Twitch was last heard, once a session was lost (or Streamerz itself was, a moment ago).
    let mut last_heard = crate::comeback::took_over().then(|| crate::fmt::now_secs() as i64);

    while wanted.load(Ordering::Relaxed) {
        refresh_accounts(&engine, &cfg, false).await;

        let (broadcaster, url, custom_url) = {
            let c = cfg.borrow();
            let Some(b) = c.twitch.broadcaster.clone() else {
                wanted.store(false, Ordering::Relaxed);
                break;
            };
            if b.token.access_token.is_empty() {
                if crate::secrets::is_locked() {
                    if !logged_locked {
                        crate::warn("Twitch: waiting for system keyring to unlock saved login...".into());
                        logged_locked = true;
                        crate::host::changed();
                    }
                    drop(c);
                    tokio::time::sleep(Duration::from_secs(3)).await;
                    continue;
                }
                crate::error(format!(
                    "Twitch: @{} login missing or expired; log in again in Accounts",
                    b.login
                ));
                crate::notify::login_needed("Twitch", false);
                wanted.store(false, Ordering::Relaxed);
                crate::host::changed();
                break;
            }
            logged_locked = false;
            let custom = c
                .twitch
                .eventsub_url
                .as_deref()
                .is_some_and(|u| !u.is_empty() && u != DEFAULT_EVENTSUB_URL);
            let u = c
                .twitch
                .eventsub_url
                .clone()
                .unwrap_or_else(|| DEFAULT_EVENTSUB_URL.into());
            (b, u, custom)
        };

        // Someone else's channel (a moderator's use): the session is about that channel, with this
        // account's login. Its id is looked up once.
        let broadcaster = match channel_view(&cfg, broadcaster).await {
            Ok(b) => b,
            Err(e) => match view_retry(&e, &engine, &cfg, &mut retries).await {
                Some(delay) => {
                    crate::warn(format!("Twitch: {e}; retrying in {}s", delay.as_secs()));
                    tokio::time::sleep(delay).await;
                    continue;
                }
                None => {
                    crate::error(format!("Twitch: {e}"));
                    wanted.store(false, Ordering::Relaxed);
                    crate::host::changed();
                    break;
                }
            },
        };
        SUBS_URL.with_borrow_mut(|s| *s = subs_url(&url));
        if first_connect_log {
            crate::say(format!("Twitch: connecting to EventSub (@{})...", broadcaster.login));
            first_connect_log = false;
        }
        let ws = match crate::http::ws_connect(&url).await {
            Ok((ws, _)) => ws,
            Err(e) => {
                crate::core::status::record_failure("twitch", crate::core::status::Failure::Connect);
                let delay = crate::http::reconnect_delay(&mut retries, 30);
                crate::warn(format!(
                    "Twitch: EventSub connect failed for @{} ({e}); retrying in {}s",
                    broadcaster.login,
                    delay.as_secs()
                ));
                tokio::time::sleep(delay).await;
                continue;
            }
        };

        is_connected.store(true, Ordering::Relaxed);
        crate::core::status::clear_failure("twitch");
        crate::host::changed();

        // Stops with this session, and with this task when Disconnect aborts it.
        let bot_task = Abort(tokio::task::spawn_local(bot_sessions(
            engine.clone(),
            cfg.clone(),
            url.clone(),
            broadcaster.clone(),
        )));

        let started = std::time::Instant::now();
        let auth_refused = Arc::new(AtomicBool::new(false));
        let heard = run_eventsub_loop(
            ws,
            engine.clone(),
            cfg.clone(),
            broadcaster.clone(),
            is_connected.clone(),
            custom_url,
            auth_refused.clone(),
            last_heard,
        )
        .await;
        last_heard = heard.or(last_heard);

        drop(bot_task);

        if !wanted.load(Ordering::Relaxed) {
            break;
        }
        crate::core::status::record_failure(
            "twitch",
            if auth_refused.load(Ordering::Relaxed) {
                crate::core::status::Failure::Handshake
            } else {
                crate::core::status::Failure::Closed
            },
        );
        if started.elapsed() >= Duration::from_secs(15) {
            retries = 0;
        }
        if auth_refused.load(Ordering::Relaxed) {
            refresh_accounts(&engine, &cfg, true).await;
            let still_has_token = cfg
                .borrow()
                .twitch
                .broadcaster
                .as_ref()
                .is_some_and(|b| !b.token.access_token.is_empty());
            if !still_has_token {
                wanted.store(false, Ordering::Relaxed);
                crate::host::changed();
                break;
            }
        }
        let delay = crate::http::reconnect_delay(&mut retries, 30);
        crate::say(format!(
            "Twitch: reconnecting @{} in {}s...",
            broadcaster.login,
            delay.as_secs()
        ));
        tokio::time::sleep(delay).await;
    }
}

/// Runs one session to its end. The Unix time Twitch was last heard, once it welcomed us. `missed`: the same
/// from the session before, for what happened in between.
#[allow(clippy::too_many_arguments)]
async fn run_eventsub_loop(
    mut ws: tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>,
    engine: Rc<Engine>,
    cfg: Arc<watch::Sender<Config>>,
    broadcaster: TwitchAccount,
    is_connected: Arc<AtomicBool>,
    custom_eventsub: bool,
    auth_refused: Arc<AtomicBool>,
    missed: Option<i64>,
) -> Option<i64> {
    use futures_util::StreamExt;
    let mut reconnecting = false;
    let mut heard = None;
    // The session's own tasks: each stops when dropped, so they end with the session, also when the
    // task running it is aborted (Disconnect, a channel change).
    let mut poll_task: Option<Abort> = None;
    let mut emote_task: Option<Abort> = None;
    let mut setup_task: Option<Abort> = None;
    // A viewer isn't told of timeouts and bans: the chat's own lines are listened to for them (irc.rs).
    let bans_task: Rc<RefCell<Option<Abort>>> = Rc::default();

    // Twitch sends something every `keepalive_timeout_seconds` (10 by default): a socket that says nothing
    // for a good while longer is dead, though nothing closed it, and is opened again.
    let mut quiet = Duration::from_secs(30);
    while let Ok(Some(msg)) = tokio::time::timeout(quiet, ws.next()).await {
        let raw = match msg {
            Ok(tokio_tungstenite::tungstenite::Message::Text(t)) => t,
            Ok(tokio_tungstenite::tungstenite::Message::Close(_)) => break,
            Err(_) => break,
            _ => continue,
        };

        let val: Value = match serde_json::from_str(&raw) {
            Ok(v) => v,
            Err(_) => continue,
        };

        let mtype = val
            .pointer("/metadata/message_type")
            .and_then(Value::as_str)
            .unwrap_or("");
        if heard.is_some() || mtype == "session_welcome" {
            heard = Some(crate::fmt::now_secs() as i64);
        }
        match mtype {
            "session_welcome" => {
                quiet = stale_after(&val);
                let sid = val.pointer("/payload/session/id").and_then(Value::as_str).unwrap_or("");
                if std::mem::take(&mut reconnecting) {
                    crate::say(format!("Twitch: EventSub reconnected (@{}, {sid})", broadcaster.login));
                    continue;
                }
                crate::say(format!("Twitch: connected (@{}, session {sid})", broadcaster.login));
                let mut args = Obj::new();
                populate_broadcaster_vars(&mut args, &broadcaster);
                engine.fire(
                    T_AUTHED,
                    "Broadcaster Authenticated",
                    "Twitch/Connections",
                    "twitch",
                    &args,
                    |_| true,
                );
                engine.fire(
                    T_EVENTSUB_CONNECTED,
                    "Broadcaster EventSub Connected",
                    "Twitch/Connections",
                    "twitch",
                    &args,
                    |_| true,
                );
                engine.fire(
                    T_CHAT_CONNECTED,
                    "Broadcaster Chat Connected",
                    "Twitch/Connections",
                    "twitch",
                    &args,
                    |_| true,
                );
                engine.emit("Twitch", "BroadcasterAuthenticated", || &args);
                engine.emit("Twitch", "BroadcasterEventSubConnected", || &args);
                engine.emit("Twitch", "BroadcasterChatConnected", || &args);

                // Create subscriptions via Helix, seed channel metadata + badges, and load pre-join history.
                let token = broadcaster.token.access_token.clone();
                let bid = broadcaster.user_id.clone();
                // Who's logged in: the channel's owner, or a moderator of someone else's channel.
                let me = cfg
                    .borrow()
                    .twitch
                    .broadcaster
                    .as_ref()
                    .map_or_else(|| bid.clone(), |b| b.user_id.clone());
                let login = broadcaster.login.clone();
                let sid = sid.to_string();
                let e = engine.clone();
                let refused = auth_refused.clone();
                let (bans, cfg_c, channel) = (bans_task.clone(), cfg.clone(), broadcaster.clone());
                let (cfg_s, owner) = (cfg.clone(), broadcaster.clone());
                // The welcome waits only for the history: the ~40 subscriptions take seconds.
                engine.set_chat_modes("twitch", None);
                let again = (sid.clone(), token.clone(), refused.clone());
                let setup = tokio::task::spawn_local(async move {
                    let hist_fut = async {
                        if custom_eventsub || login.is_empty() {
                            Vec::new()
                        } else {
                            fetch_recent_messages(&login, &bid).await
                        }
                    };
                    let subs = async {
                        let role = channel_role(&token, &bid, &me, &login).await;
                        // Those who moderate are told of timeouts and bans; the rest listen for them.
                        let watcher = (!role.moderates() && !custom_eventsub && !login.is_empty()).then(|| {
                            Abort(tokio::task::spawn_local(crate::irc::watch_bans(
                                e.clone(),
                                cfg_c.clone(),
                                channel,
                            )))
                        });
                        // The one it replaces stops as it is dropped.
                        let old = std::mem::replace(&mut *bans.borrow_mut(), watcher);
                        drop(old);
                        let failed = create_all_subscriptions(&sid, &token, &bid, &me, role, &refused).await;
                        if let Some(since) = missed.filter(|_| role.moderates() && !custom_eventsub) {
                            missed_follows(&e, &cfg_s, &owner, &token, since).await;
                        }
                        failed
                    };
                    let welcome = async {
                        let mut hist = hist_fut.await;
                        for l in &mut hist {
                            for (k, u) in &mut l.badges {
                                if u.is_empty() {
                                    if let Some(found) = badge_url(k) {
                                        *u = found;
                                    }
                                }
                            }
                        }
                        e.chat_welcome("twitch", hist);
                    };
                    let (failed, ..) = tokio::join!(subs, seed(&e), welcome);
                    e.refresh_chat_badges("twitch", badge_url);
                    e.twitch_check_pin();
                    ask_again(&again.0, &again.1, failed, &again.2).await;
                });
                // A channel change closes this session: its setup must not go on (nor its history land
                // in the new channel's chat).
                setup_task = Some(Abort(setup));
                poll_task = Some(Abort(tokio::task::spawn_local(poll(
                    engine.clone(),
                    broadcaster.clone(),
                ))));
                let codes = crate::emote_events::Codes {
                    platform: "twitch",
                    source: "Twitch",
                    seventv: (T_SEVEN_TV_EMOTE_ADDED, T_SEVEN_TV_EMOTE_REMOVED),
                    bttv: (T_BETTER_TTV_EMOTE_ADDED, T_BETTER_TTV_EMOTE_REMOVED),
                };
                if codes.wanted(&engine) && emote_task.is_none() {
                    let watch = crate::emote_events::watch(engine.clone(), codes, broadcaster.user_id.clone());
                    emote_task = Some(Abort(tokio::task::spawn_local(watch)));
                }
            }
            "notification" => {
                let sub_type = val
                    .pointer("/metadata/subscription_type")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let event = val.pointer("/payload/event").unwrap_or(&Value::Null);
                handle_notification(&engine, &broadcaster, &cfg, sub_type, event);
            }
            "session_reconnect" => {
                let url = val
                    .pointer("/payload/session/reconnect_url")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                crate::debug(format!("Twitch: EventSub session handoff (@{})", broadcaster.login));
                match crate::http::ws_connect(url).await {
                    Ok((new_ws, _)) => {
                        ws = new_ws;
                        reconnecting = true;
                    }
                    Err(e) => {
                        crate::warn(format!("Twitch: EventSub handoff failed ({e})"));
                        break;
                    }
                }
            }
            "revocation" => {
                let sub_type = val
                    .pointer("/payload/subscription/type")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                crate::warn(format!("Twitch: subscription revoked ({sub_type})"));
            }
            _ => {}
        }
    }

    drop((poll_task, emote_task, setup_task));
    let bans = bans_task.borrow_mut().take();
    drop(bans);
    if !is_connected.swap(false, Ordering::Relaxed) {
        return heard;
    }
    crate::warn(format!("Twitch: EventSub connection lost (@{})", broadcaster.login));
    let mut args = Obj::new();
    populate_broadcaster_vars(&mut args, &broadcaster);
    engine.fire(
        T_EVENTSUB_DISCONNECTED,
        "Broadcaster EventSub Disconnected",
        "Twitch/Connections",
        "twitch",
        &args,
        |_| true,
    );
    engine.fire(
        T_CHAT_DISCONNECTED,
        "Broadcaster Chat Disconnected",
        "Twitch/Connections",
        "twitch",
        &args,
        |_| true,
    );
    engine.emit("Twitch", "BroadcasterEventSubDisconnected", || &args);
    engine.emit("Twitch", "BroadcasterChatDisconnected", || &args);
    if cfg.borrow().twitch.bot.is_some() {
        engine.fire(
            T_BOT_EVENTSUB_DISCONNECTED,
            "Bot EventSub Disconnected",
            "Twitch/Connections",
            "twitch",
            &args,
            |_| true,
        );
        engine.emit("Twitch", "BotEventSubDisconnected", || &args);
        engine.emit("Twitch", "BotChatDisconnected", || &args);
    }
    crate::host::changed();
    heard
}

/// The bot's sessions while the broadcaster's lasts: one for each bot that logs in, so a bot logged in,
/// changed or logged in again while Twitch is connected gets its whispers without a reconnect. A session
/// that ended waits for another login (a new token), never retries the one that ended it.
async fn bot_sessions(engine: Rc<Engine>, cfg: Arc<watch::Sender<Config>>, url: String, broadcaster: TwitchAccount) {
    let mut settings = cfg.subscribe();
    let mut ended: Option<String> = None;
    loop {
        let token = live_bot(&settings.borrow_and_update()).map(|b| b.token.access_token);
        match token {
            Some(token) if ended.as_ref() != Some(&token) => {
                bot_eventsub(engine.clone(), cfg.clone(), url.clone(), broadcaster.clone()).await;
                ended = Some(token);
                // Another login while it ran: its session starts now.
                settings.mark_changed();
            }
            _ => {
                if settings.changed().await.is_err() {
                    return;
                }
            }
        }
    }
}

/// The bot's EventSub session (its whispers) while the broadcaster's lasts: opened again when it drops on
/// its own, waiting longer each time it fails soon. Ends when the bot has no login left: logged out, or
/// its token refused and not renewed.
async fn bot_eventsub(engine: Rc<Engine>, cfg: Arc<watch::Sender<Config>>, url: String, broadcaster: TwitchAccount) {
    let mut fails = 0u32;
    loop {
        refresh_accounts(&engine, &cfg, false).await;
        let Some(bot) = live_bot(&cfg.borrow()) else {
            return;
        };
        let started = std::time::Instant::now();
        let end = match crate::http::ws_connect(&url).await {
            Ok((ws, _)) => {
                run_bot_eventsub_loop(ws, engine.clone(), cfg.clone(), broadcaster.clone(), bot.clone()).await
            }
            Err(e) => {
                crate::warn(format!("Twitch: bot EventSub connect failed ({e})"));
                BotEnd::Dropped
            }
        };
        match end {
            BotEnd::Dropped => {}
            BotEnd::LoggedOut => return,
            BotEnd::Refused => {
                refresh_one(&engine, &cfg, true).await;
                // A refused renewal forgot the token (and asked for a login).
                let Some(now) = live_bot(&cfg.borrow()) else {
                    return;
                };
                // Nothing to renew it with: the same token would be refused again.
                if now.token.access_token == bot.token.access_token && now.token.refresh_token.is_empty() {
                    crate::error(format!(
                        "Twitch: bot @{} login refused; log in again in Accounts",
                        bot.login
                    ));
                    crate::notify::login_needed("Twitch", true);
                    return;
                }
            }
        }
        fails = if started.elapsed() >= Duration::from_secs(60) {
            1
        } else {
            fails.saturating_add(1)
        };
        tokio::time::sleep(bot_retry(fails)).await;
    }
}

/// The bot account, if it has a token to connect with.
fn live_bot(c: &Config) -> Option<TwitchAccount> {
    c.twitch.bot.clone().filter(|b| !b.token.access_token.is_empty())
}

/// Whether `bot` no longer is the logged-in bot (logged out, its login gone, or another account).
fn bot_gone(c: &Config, bot: &TwitchAccount) -> bool {
    c.twitch
        .bot
        .as_ref()
        .is_none_or(|b| b.user_id != bot.user_id || b.token.access_token.is_empty())
}

/// How a bot session ended.
#[derive(Debug, PartialEq)]
enum BotEnd {
    /// The socket closed or went quiet: opened again.
    Dropped,
    /// The bot logged out: nothing to open again.
    LoggedOut,
    /// Twitch refused the token.
    Refused,
}

/// The wait before the bot's session is opened again after `fails` short ones: 2 s, doubling, 5 minutes at
/// most (a session Twitch keeps closing isn't asked for every few seconds).
fn bot_retry(fails: u32) -> Duration {
    Duration::from_secs((1u64 << fails.clamp(1, 9)).min(300))
}

async fn run_bot_eventsub_loop(
    mut ws: tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>,
    engine: Rc<Engine>,
    cfg: Arc<watch::Sender<Config>>,
    broadcaster: TwitchAccount,
    bot: TwitchAccount,
) -> BotEnd {
    use futures_util::StreamExt;
    let mut reconnecting = false;
    let mut end = BotEnd::Dropped;
    // A logout closes the session at once: the settings say when they change.
    let mut settings = cfg.subscribe();

    // Twitch sends something every `keepalive_timeout_seconds` (10 by default): a socket that says nothing
    // for a good while longer is dead, though nothing closed it, and is opened again.
    let mut quiet = Duration::from_secs(30);
    let mut heard = tokio::time::Instant::now();
    loop {
        let next = tokio::select! {
            next = tokio::time::timeout_at(heard + quiet, ws.next()) => next,
            changed = settings.changed() => {
                if changed.is_err() || bot_gone(&settings.borrow_and_update(), &bot) {
                    crate::say(format!("Twitch: bot @{} logged out; its EventSub closed", bot.login));
                    end = BotEnd::LoggedOut;
                    break;
                }
                continue;
            }
        };
        let Ok(Some(msg)) = next else { break };
        heard = tokio::time::Instant::now();
        let raw = match msg {
            Ok(tokio_tungstenite::tungstenite::Message::Text(t)) => t,
            Ok(tokio_tungstenite::tungstenite::Message::Close(_)) | Err(_) => break,
            _ => continue,
        };
        let val: Value = match serde_json::from_str(&raw) {
            Ok(v) => v,
            Err(_) => continue,
        };
        let mtype = val
            .pointer("/metadata/message_type")
            .and_then(Value::as_str)
            .unwrap_or("");
        match mtype {
            "session_welcome" => {
                quiet = stale_after(&val);
                let sid = val.pointer("/payload/session/id").and_then(Value::as_str).unwrap_or("");
                if std::mem::take(&mut reconnecting) {
                    crate::say(format!("Twitch: bot EventSub reconnected (@{})", bot.login));
                    continue;
                }
                crate::say(format!("Twitch: bot connected (@{}, session {sid})", bot.login));
                let mut args = Obj::new();
                populate_broadcaster_vars(&mut args, &broadcaster);
                populate_user_vars(&mut args, &bot.user_id, &bot.login, &bot.display_name, 1, false);
                engine.fire(
                    T_BOT_EVENTSUB_CONNECTED,
                    "Bot EventSub Connected",
                    "Twitch/Connections",
                    "twitch",
                    &args,
                    |_| true,
                );
                engine.emit("Twitch", "BotEventSubConnected", || &args);
                engine.emit("Twitch", "BotChatConnected", || &args);

                // One subscription, asked here: a refused token ends the session (renewed, or the bot is
                // asked to log in again) instead of opening it again and again with the same token.
                let refused = AtomicBool::new(false);
                let made = create_sub(
                    sid,
                    &bot.token.access_token,
                    "user.whisper.message",
                    "1",
                    json!({"user_id": bot.user_id}),
                    &refused,
                )
                .await;
                match made {
                    Sub::Stop if refused.load(Ordering::Relaxed) => {
                        end = BotEnd::Refused;
                        break;
                    }
                    // A session with nothing to hear is no use: opened again, after a while.
                    Sub::Failed(why) => {
                        crate::warn(format!("Twitch: the bot's whispers couldn't be asked for ({why})"));
                        break;
                    }
                    _ => {}
                }
                heard = tokio::time::Instant::now();
            }
            "notification" => {
                let sub_type = val
                    .pointer("/metadata/subscription_type")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let event = val.pointer("/payload/event").unwrap_or(&Value::Null);
                handle_notification(&engine, &broadcaster, &cfg, sub_type, event);
            }
            "session_reconnect" => {
                let url = val
                    .pointer("/payload/session/reconnect_url")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                match crate::http::ws_connect(url).await {
                    Ok((new_ws, _)) => {
                        ws = new_ws;
                        reconnecting = true;
                        heard = tokio::time::Instant::now();
                    }
                    Err(e) => {
                        crate::warn(format!("Twitch: bot EventSub handoff failed ({e})"));
                        break;
                    }
                }
            }
            "revocation" => {
                let sub_type = val
                    .pointer("/payload/subscription/type")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                crate::warn(format!("Twitch: bot subscription revoked ({sub_type})"));
            }
            _ => {}
        }
    }

    let mut args = Obj::new();
    populate_broadcaster_vars(&mut args, &broadcaster);
    populate_user_vars(&mut args, &bot.user_id, &bot.login, &bot.display_name, 1, false);
    engine.fire(
        T_BOT_EVENTSUB_DISCONNECTED,
        "Bot EventSub Disconnected",
        "Twitch/Connections",
        "twitch",
        &args,
        |_| true,
    );
    engine.emit("Twitch", "BotEventSubDisconnected", || &args);
    engine.emit("Twitch", "BotChatDisconnected", || &args);
    end
}

thread_local! {
    /// The last followers told of: `missed_follows` leaves them out.
    static FOLLOWED: RefCell<VecDeque<String>> = const { RefCell::new(VecDeque::new()) };
}

/// Notes a follower. False when they were told of lately.
fn new_follower(id: &str) -> bool {
    FOLLOWED.with_borrow_mut(|known| {
        if known.iter().any(|k| k == id) {
            return false;
        }
        if known.len() >= 100 {
            known.pop_front();
        }
        known.push_back(id.to_owned());
        true
    })
}

/// How far back follows are looked for: an alert for an older one would only confuse.
const MISSED: i64 = 3_600;

/// The follows since `since` in Twitch's list (newest first), oldest first, as their events.
fn follows_since(list: &Value, since: i64) -> Vec<Value> {
    let mut found: Vec<Value> = list["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|f| {
            f["followed_at"]
                .as_str()
                .and_then(crate::fmt::parse_iso)
                .is_some_and(|at| at >= since)
        })
        .cloned()
        .collect();
    found.reverse();
    found
}

/// Twitch doesn't say again what happened while the connection was lost, but it lists the followers: those
/// who followed meanwhile are told now.
async fn missed_follows(
    engine: &Rc<Engine>,
    cfg: &Arc<watch::Sender<Config>>,
    broadcaster: &TwitchAccount,
    token: &str,
    since: i64,
) {
    let since = since.max(crate::fmt::now_secs() as i64 - MISSED);
    let headers = vec![
        ("Client-Id".into(), client_id()),
        ("Authorization".into(), format!("Bearer {token}")),
    ];
    let url = format!(
        "{HELIX_URL}/channels/followers?broadcaster_id={}&first=100",
        broadcaster.user_id
    );
    let list = match crate::http::read("GET", &url, &headers, &[]).await {
        Ok(r) if r.status == 200 => serde_json::from_slice::<Value>(&r.body).unwrap_or_default(),
        _ => return,
    };
    let mut missed = follows_since(&list, since);
    missed.retain(|follow| follow["user_id"].as_str().is_some_and(new_follower));
    if !missed.is_empty() {
        crate::say(format!(
            "Twitch: {} follows came while it was disconnected",
            missed.len()
        ));
    }
    for follow in missed {
        handle_notification(engine, broadcaster, cfg, "channel.follow", &follow);
    }
}

/// Our role in the channel read: its owner, else a moderator if Twitch lets us list its chatters (only
/// moderators may), else a viewer. Said in the log, with what a viewer misses.
async fn channel_role(token: &str, bid: &str, me: &str, login: &str) -> crate::roles::Role {
    use crate::roles::Role;
    let role = if bid == me {
        Role::Broadcaster
    } else {
        let headers = vec![
            ("Client-Id".into(), client_id()),
            ("Authorization".into(), format!("Bearer {token}")),
        ];
        // Twitch's own list of the channel's moderators, asked for us: a yes or no from Twitch.
        let url = format!("{HELIX_URL}/moderation/moderators?broadcaster_id={bid}&user_id={me}");
        let listed = match crate::http::read("GET", &url, &headers, &[]).await {
            Ok(r) if r.status == 200 => serde_json::from_slice::<Value>(&r.body)
                .ok()
                .map(|v| v["data"].as_array().is_some_and(|d| !d.is_empty())),
            _ => None,
        };
        match listed {
            Some(true) => Role::Moderator,
            Some(false) => Role::Viewer,
            // The list refused us (a scope the login lacks): only moderators may list the chatters.
            None => {
                let url = format!("{HELIX_URL}/chat/chatters?broadcaster_id={bid}&moderator_id={me}&first=1");
                match crate::http::read("GET", &url, &headers, &[]).await {
                    Ok(r) if r.status == 200 => Role::Moderator,
                    _ => Role::Viewer,
                }
            }
        }
    };
    // A lead moderator's badge (seen on our messages) says more than the probe.
    let (known, _) = crate::roles::get("twitch");
    let role = if role == Role::Moderator && known == Role::LeadModerator {
        known
    } else {
        role
    };
    if crate::roles::set("twitch", role, me) {
        crate::host::changed();
    }
    match role {
        Role::Broadcaster => {}
        Role::Moderator | Role::LeadModerator => {
            crate::say(format!("Twitch: reading #{login} as a {}", role.name()));
        }
        _ => crate::warn(format!(
            "Twitch: this account isn't a moderator of #{login}: chat is read and sent, but moderation and the channel's events need a moderator (ask the channel to /mod you) or its owner's login"
        )),
    }
    role
}

async fn create_all_subscriptions(
    sid: &str,
    token: &str,
    bid: &str,
    me: &str,
    role: crate::roles::Role,
    auth_refused: &AtomicBool,
) -> Vec<Event> {
    use futures_util::StreamExt;
    let subs = [
        (
            "channel.chat.message",
            "1",
            json!({"broadcaster_user_id": bid, "user_id": me}),
        ),
        (
            "channel.chat.notification",
            "1",
            json!({"broadcaster_user_id": bid, "user_id": me}),
        ),
        (
            "channel.follow",
            "2",
            json!({"broadcaster_user_id": bid, "moderator_user_id": me}),
        ),
        ("channel.raid", "1", json!({"from_broadcaster_user_id": bid})),
        // Subs, resubs, gifts and incoming raids come as chat notifications; cheers with the message.
        (
            "channel.chat.message_delete",
            "1",
            json!({"broadcaster_user_id": bid, "user_id": me}),
        ),
        (
            "channel.moderate",
            "2",
            json!({"broadcaster_user_id": bid, "moderator_user_id": me}),
        ),
        (
            "automod.message.hold",
            "2",
            json!({"broadcaster_user_id": bid, "moderator_user_id": me}),
        ),
        (
            "automod.message.update",
            "2",
            json!({"broadcaster_user_id": bid, "moderator_user_id": me}),
        ),
        (
            "automod.terms.update",
            "1",
            json!({"broadcaster_user_id": bid, "moderator_user_id": me}),
        ),
        (
            "channel.unban_request.create",
            "1",
            json!({"broadcaster_user_id": bid, "moderator_user_id": me}),
        ),
        (
            "channel.unban_request.resolve",
            "1",
            json!({"broadcaster_user_id": bid, "moderator_user_id": me}),
        ),
        (
            "channel.warning.send",
            "1",
            json!({"broadcaster_user_id": bid, "moderator_user_id": me}),
        ),
        (
            "channel.warning.acknowledge",
            "1",
            json!({"broadcaster_user_id": bid, "moderator_user_id": me}),
        ),
        (
            "channel.suspicious_user.update",
            "1",
            json!({"broadcaster_user_id": bid, "moderator_user_id": me}),
        ),
        (
            "channel.suspicious_user.message",
            "1",
            json!({"broadcaster_user_id": bid, "moderator_user_id": me}),
        ),
        (
            "channel.channel_points_automatic_reward_redemption.add",
            "2",
            json!({"broadcaster_user_id": bid}),
        ),
        ("channel.bits.use", "1", json!({"broadcaster_user_id": bid})),
        ("stream.online", "1", json!({"broadcaster_user_id": bid})),
        ("stream.offline", "1", json!({"broadcaster_user_id": bid})),
        ("user.whisper.message", "1", json!({"user_id": me})),
        (
            "channel.channel_points_custom_reward.add",
            "1",
            json!({"broadcaster_user_id": bid}),
        ),
        (
            "channel.channel_points_custom_reward.update",
            "1",
            json!({"broadcaster_user_id": bid}),
        ),
        (
            "channel.channel_points_custom_reward.remove",
            "1",
            json!({"broadcaster_user_id": bid}),
        ),
        (
            "channel.channel_points_custom_reward_redemption.add",
            "1",
            json!({"broadcaster_user_id": bid}),
        ),
        (
            "channel.channel_points_custom_reward_redemption.update",
            "1",
            json!({"broadcaster_user_id": bid}),
        ),
        ("channel.poll.begin", "1", json!({"broadcaster_user_id": bid})),
        ("channel.poll.progress", "1", json!({"broadcaster_user_id": bid})),
        ("channel.poll.end", "1", json!({"broadcaster_user_id": bid})),
        ("channel.prediction.begin", "1", json!({"broadcaster_user_id": bid})),
        ("channel.prediction.progress", "1", json!({"broadcaster_user_id": bid})),
        ("channel.prediction.lock", "1", json!({"broadcaster_user_id": bid})),
        ("channel.prediction.end", "1", json!({"broadcaster_user_id": bid})),
        ("channel.hype_train.begin", "2", json!({"broadcaster_user_id": bid})),
        ("channel.hype_train.progress", "2", json!({"broadcaster_user_id": bid})),
        ("channel.hype_train.end", "2", json!({"broadcaster_user_id": bid})),
        ("channel.goal.begin", "1", json!({"broadcaster_user_id": bid})),
        ("channel.goal.progress", "1", json!({"broadcaster_user_id": bid})),
        ("channel.goal.end", "1", json!({"broadcaster_user_id": bid})),
        ("channel.update", "2", json!({"broadcaster_user_id": bid})),
        ("channel.ad_break.begin", "1", json!({"broadcaster_user_id": bid})),
        ("channel.ban", "1", json!({"broadcaster_user_id": bid})),
        ("channel.unban", "1", json!({"broadcaster_user_id": bid})),
        ("channel.moderator.add", "1", json!({"broadcaster_user_id": bid})),
        ("channel.moderator.remove", "1", json!({"broadcaster_user_id": bid})),
        ("channel.vip.add", "1", json!({"broadcaster_user_id": bid})),
        ("channel.vip.remove", "1", json!({"broadcaster_user_id": bid})),
        (
            "channel.shield_mode.begin",
            "1",
            json!({"broadcaster_user_id": bid, "moderator_user_id": me}),
        ),
        (
            "channel.shield_mode.end",
            "1",
            json!({"broadcaster_user_id": bid, "moderator_user_id": me}),
        ),
        (
            "channel.shoutout.create",
            "1",
            json!({"broadcaster_user_id": bid, "moderator_user_id": me}),
        ),
        (
            "channel.shoutout.receive",
            "1",
            json!({"broadcaster_user_id": bid, "moderator_user_id": me}),
        ),
        (
            "channel.chat.clear",
            "1",
            json!({"broadcaster_user_id": bid, "user_id": me}),
        ),
        (
            "channel.chat.clear_user_messages",
            "1",
            json!({"broadcaster_user_id": bid, "user_id": me}),
        ),
        (
            "channel.chat_settings.update",
            "1",
            json!({"broadcaster_user_id": bid, "user_id": me}),
        ),
        (
            "channel.charity_campaign.donate",
            "1",
            json!({"broadcaster_user_id": bid}),
        ),
        (
            "channel.charity_campaign.start",
            "1",
            json!({"broadcaster_user_id": bid}),
        ),
        (
            "channel.charity_campaign.progress",
            "1",
            json!({"broadcaster_user_id": bid}),
        ),
        (
            "channel.charity_campaign.stop",
            "1",
            json!({"broadcaster_user_id": bid}),
        ),
        (
            "channel.guest_star_session.begin",
            "beta",
            json!({"broadcaster_user_id": bid, "moderator_user_id": me}),
        ),
        (
            "channel.guest_star_session.end",
            "beta",
            json!({"broadcaster_user_id": bid, "moderator_user_id": me}),
        ),
        (
            "channel.guest_star_guest.update",
            "beta",
            json!({"broadcaster_user_id": bid, "moderator_user_id": me}),
        ),
        (
            "channel.guest_star_settings.update",
            "beta",
            json!({"broadcaster_user_id": bid, "moderator_user_id": me}),
        ),
        ("channel.shared_chat.begin", "1", json!({"broadcaster_user_id": bid})),
        ("channel.shared_chat.update", "1", json!({"broadcaster_user_id": bid})),
        ("channel.shared_chat.end", "1", json!({"broadcaster_user_id": bid})),
    ];

    // Twitch says what this account may have: nothing is assumed. What it refuses is told once, below.
    let mut refused = Vec::new();
    MODERATE_ON.set(false);
    let mut failed = Vec::new();
    let mut why = String::new();
    let make = |(stype, ver, cond): Event| async move {
        let sub = create_sub(sid, token, stype, ver, cond.clone(), auth_refused).await;
        ((stype, ver, cond), sub)
    };
    // The chat's messages first, on their own; the rest a few at a time, told in this order.
    let mut subs = subs.into_iter();
    let chat = subs.next().map(make);
    let rest = futures_util::stream::iter(subs).map(make).buffered(SUBS_AT_ONCE);
    let mut made = std::pin::pin!(futures_util::stream::iter(chat).then(|chat| chat).chain(rest));
    while let Some((event, sub)) = made.next().await {
        match sub {
            Sub::Made => MODERATE_ON.set(MODERATE_ON.get() || event.0 == "channel.moderate"),
            Sub::Refused => refused.push(event.0),
            Sub::Failed(e) => {
                why = e;
                failed.push(event);
            }
            Sub::Stop => return Vec::new(),
        }
    }
    if !failed.is_empty() {
        crate::warn(format!(
            "Twitch: {} of this channel's events couldn't be asked for ({why}); trying again",
            failed.len()
        ));
    }
    if !refused.is_empty() {
        crate::say(format!(
            "Twitch: {} of this channel's events aren't open to this account (as {}), so Twitch refused them: {}",
            refused.len(),
            role.name(),
            refused.join(", ")
        ));
    }
    failed
}

/// Asks again for the events that failed, with growing waits, for as long as the session lasts.
async fn ask_again(sid: &str, token: &str, mut failed: Vec<Event>, auth_refused: &AtomicBool) {
    let mut retries = 0;
    while !failed.is_empty() {
        tokio::time::sleep(crate::http::reconnect_delay(&mut retries, 300)).await;
        for (stype, ver, cond) in std::mem::take(&mut failed) {
            match create_sub(sid, token, stype, ver, cond.clone(), auth_refused).await {
                Sub::Made if stype == "channel.moderate" => MODERATE_ON.set(true),
                Sub::Made | Sub::Refused => {}
                Sub::Failed(_) => failed.push((stype, ver, cond)),
                Sub::Stop => return,
            }
        }
        if failed.is_empty() {
            crate::say("Twitch: every event of this channel is on again".into());
        }
    }
}

/// An event to ask for: its type, version and condition.
type Event = (&'static str, &'static str, Value);

/// Subscriptions asked for together: each takes Twitch a tenth of a second or two, and there are over 60.
const SUBS_AT_ONCE: usize = 4;

/// How a subscription went.
enum Sub {
    Made,
    /// Twitch said this account can't have it.
    Refused,
    /// No answer, or Twitch had a problem: worth asking again.
    Failed(String),
    /// The rest shouldn't be tried (the token or the session is gone).
    Stop,
}

thread_local! {
    /// Where subscriptions are made: Helix, or the mock server when `eventsub_url` points to one
    /// (the Twitch CLI's `twitch event websocket start-server`: ws://127.0.0.1:PORT/ws).
    static SUBS_URL: RefCell<String> = RefCell::new(format!("{HELIX_URL}/eventsub/subscriptions"));
}

/// The subscriptions endpoint that goes with an EventSub WebSocket URL.
fn subs_url(ws: &str) -> String {
    match ws.strip_prefix("ws://").or_else(|| ws.strip_prefix("wss://")) {
        Some(rest) if ws != DEFAULT_EVENTSUB_URL => {
            let host = rest.split('/').next().unwrap_or(rest);
            let scheme = if ws.starts_with("wss") { "https" } else { "http" };
            format!("{scheme}://{host}/eventsub/subscriptions")
        }
        _ => format!("{HELIX_URL}/eventsub/subscriptions"),
    }
}

/// Makes one subscription. `Stop` when the rest should not be tried: the token was refused (every other one
/// would be too) or the session is gone.
async fn create_sub(
    sid: &str,
    token: &str,
    sub_type: &str,
    version: &str,
    condition: Value,
    auth_refused: &AtomicBool,
) -> Sub {
    let url = SUBS_URL.with_borrow(Clone::clone);
    let headers = vec![
        ("Client-Id".into(), client_id()),
        ("Authorization".into(), format!("Bearer {token}")),
        ("Content-Type".into(), "application/json".into()),
    ];
    let body = serde_json::to_vec(&json!({
        "type": sub_type,
        "version": version,
        "condition": condition,
        "transport": {
            "method": "websocket",
            "session_id": sid,
        }
    }))
    .unwrap();
    // Asked twice, it is there once (409).
    let res = match crate::http::read("POST", &url, &headers, &body).await {
        Ok(r) => r,
        Err(e) => return Sub::Failed(e),
    };
    if matches!(res.status, 429 | 500..) {
        return Sub::Failed(format!("HTTP {}", res.status));
    }
    if res.status == 401 {
        auth_refused.store(true, Ordering::Relaxed);
        crate::warn("Twitch: token rejected (HTTP 401); refreshing...".into());
        return Sub::Stop;
    }
    // The session closed under us (a channel change, a drop): the rest would be refused the same way.
    if res.status == 400 && res.text().contains("already disconnected") {
        crate::debug(format!("Twitch: session closed before {sub_type}; setup stopped"));
        return Sub::Stop;
    }
    // 403: this account isn't allowed that one (a moderator asking for the owner's).
    if res.status == 403 {
        crate::debug(format!("Twitch: {sub_type} refused: {}", res.text()));
        return Sub::Refused;
    }
    if !matches!(res.status, 200 | 202 | 409) {
        crate::error(format!(
            "Twitch: create sub {sub_type} HTTP {}: {}",
            res.status,
            res.text()
        ));
    }
    Sub::Made
}

/// Parse an IRCv3 `PRIVMSG` line (e.g. from `recent-messages.robotty.de`) into a historical chat `Line`.
fn standalone_gif<'a>(event: &'a Value, text: &str) -> Option<&'a str> {
    let fragments = event.pointer("/message/fragments")?.as_array()?;
    if fragments.len() != 1 || fragments[0]["type"] != "gif" || fragments[0]["text"].as_str()? != text {
        return None;
    }
    fragments[0]
        .pointer("/gif/url")?
        .as_str()
        .filter(|url| url.starts_with("https://"))
}

pub fn parse_irc_recent_message(raw: &str, broadcaster_id: &str) -> Option<crate::engine::chatlog::Line> {
    let m = crate::irc::parse(raw)?;
    // Deleted by a moderator since: not shown again.
    if m.command != "PRIVMSG" || m.text.is_empty() || m.tag("rm-deleted") == "1" {
        return None;
    }
    let login = m.login.as_str();
    let (text, action) = crate::irc::split_action(&m.text);
    let text = text.to_string();
    let msg_id = m.tag("id").to_string();
    let user_id = m.tag("user-id").to_string();
    let display_name = m.tag("display-name").to_string();
    let mut color = m.tag("color").to_string();
    let (badges_raw, emotes_raw, gifs_raw) = (m.tag("badges"), m.tag("emotes"), m.tag("gifs"));
    let sent_ts = m.tag("tmi-sent-ts").parse::<i64>().ok();
    let reply = crate::engine::chatlog::Reply {
        user: m.tag("reply-parent-display-name").to_string(),
        text: m.tag("reply-parent-msg-body").to_string(),
    };

    let user = if display_name.is_empty() {
        login.to_string()
    } else {
        display_name
    };
    if color.is_empty() {
        color = default_user_color(if !login.is_empty() { login } else { &user }).to_string();
    }
    let time = sent_ts.map_or_else(String::new, |ms| crate::engine::chatlog::local_hhmm(ms / 1000));

    let mut broadcaster = !broadcaster_id.is_empty() && user_id == broadcaster_id;
    let mut moderator = false;
    let mut vip = false;
    let mut subscriber = false;
    let mut badges = Vec::new();
    for b in badges_raw.split(',').filter(|s| !s.is_empty()) {
        let Some((set, ver)) = b.split_once('/') else { continue };
        match set {
            "broadcaster" => broadcaster = true,
            "moderator" | "lead_moderator" => moderator = true,
            "vip" => vip = true,
            "subscriber" | "founder" => subscriber = true,
            _ => {}
        }
        let key = format!("{set}/{ver}");
        let url = badge_url(&key).unwrap_or_default();
        badges.push((key, url));
    }

    let chars: Vec<char> = text.chars().collect();
    let mut emotes = Vec::new();
    for spec in emotes_raw.split('/').filter(|s| !s.is_empty()) {
        let Some((id, ranges)) = spec.split_once(':') else {
            continue;
        };
        let Some(first_range) = ranges.split(',').next() else {
            continue;
        };
        let Some((a, b)) = first_range.split_once('-') else {
            continue;
        };
        let (Ok(start), Ok(end)) = (a.parse::<usize>(), b.parse::<usize>()) else {
            continue;
        };
        if start <= end && end < chars.len() {
            let name: String = chars[start..=end].iter().collect();
            let url = format!("https://static-cdn.jtvnw.net/emoticons/v2/{id}/default/dark/2.0");
            if !emotes.iter().any(|(n, _): &(String, String)| n == &name) {
                emotes.push((name, url));
            }
        }
    }
    let mut remaining_bits = m.tag("bits").parse::<u64>().unwrap_or(0);
    if remaining_bits > 0 {
        for word in text.split(' ') {
            if let Some((_, bits, url)) = crate::emotes::match_cheermote(word).filter(|(_, b, _)| *b <= remaining_bits)
            {
                remaining_bits -= bits;
                if !emotes.iter().any(|(n, _): &(String, String)| n == word) {
                    emotes.push((word.to_string(), url));
                }
            }
        }
    }

    let gif_event = json!({"message": {"fragments": crate::irc::message_fragments(&text, emotes_raw, gifs_raw)}});
    let gif = standalone_gif(&gif_event, &text).unwrap_or("").to_string();
    let reply = (!reply.user.is_empty()).then_some(reply);
    let text = reply.as_ref().map_or(text.clone(), |r| r.strip(&text));
    Some(crate::engine::chatlog::Line {
        platform: "twitch".into(),
        action,
        reply,
        msg_id,
        time,
        ts: sent_ts.unwrap_or(0),
        user,
        user_id,
        text,
        emotes,
        gif,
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

async fn fetch_recent_messages(login: &str, broadcaster_id: &str) -> Vec<crate::engine::chatlog::Line> {
    let ch = login.trim().to_ascii_lowercase();
    if ch.is_empty() {
        return Vec::new();
    }
    let url = format!(
        "https://recent-messages.robotty.de/api/v2/recent-messages/{}?limit=100&hide_moderation_messages=true&hide_moderated_messages=true",
        commands::url_encode(&ch)
    );
    let Ok(res) = crate::http::request("GET", &url, &[], b"").await else {
        return Vec::new();
    };
    if res.status != 200 {
        return Vec::new();
    }
    let Ok(val) = serde_json::from_slice::<Value>(&res.body) else {
        return Vec::new();
    };
    val["messages"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|m| parse_irc_recent_message(m.as_str()?, broadcaster_id))
        .collect()
}

/// An EventSub event from elsewhere (the anonymous chat reader, irc.rs), handled as if EventSub sent it.
pub(crate) fn notify(
    engine: &Rc<Engine>,
    broadcaster: &TwitchAccount,
    cfg: &Arc<watch::Sender<Config>>,
    kind: &str,
    event: &Value,
) {
    handle_notification(engine, broadcaster, cfg, kind, event);
}

/// The channel's last messages, from before we joined.
pub(crate) async fn recent_messages(login: &str, broadcaster_id: &str) -> Vec<crate::engine::chatlog::Line> {
    fetch_recent_messages(login, broadcaster_id).await
}

pub(crate) fn handle_notification(
    engine: &Rc<Engine>,
    broadcaster: &TwitchAccount,
    cfg: &Arc<watch::Sender<Config>>,
    sub_type: &str,
    event: &Value,
) {
    match sub_type {
        "channel.chat.message" => {
            let chatter_id = event.pointer("/chatter_user_id").and_then(Value::as_str).unwrap_or("");
            let chatter_login = event
                .pointer("/chatter_user_login")
                .and_then(Value::as_str)
                .unwrap_or("");
            let chatter_name = event
                .pointer("/chatter_user_name")
                .and_then(Value::as_str)
                .unwrap_or("");
            let text = event.pointer("/message/text").and_then(Value::as_str).unwrap_or("");
            let msg_id = event.pointer("/message_id").and_then(Value::as_str).unwrap_or("");
            let color = event.pointer("/color").and_then(Value::as_str).unwrap_or("");
            let local_broadcaster_id = if !broadcaster.user_id.is_empty() {
                broadcaster.user_id.as_str()
            } else {
                es(event, "/broadcaster_user_id")
            };
            let source_id = event
                .pointer("/source_broadcaster_user_id")
                .and_then(Value::as_str)
                .filter(|id| !id.is_empty() && *id != local_broadcaster_id);
            let is_shared = source_id.is_some();
            let local_badges = event
                .pointer("/badges")
                .and_then(Value::as_array)
                .map(|a| a.as_slice())
                .unwrap_or(&[]);
            let source_badges = is_shared
                .then(|| event.pointer("/source_badges").and_then(Value::as_array))
                .flatten()
                .map(|a| a.as_slice());
            let (role, sub) = parse_badges(local_badges, chatter_id == broadcaster.user_id);
            let cheer_bits = event.pointer("/cheer/bits").and_then(Value::as_u64).unwrap_or(0);

            let reply_info = reply_of(event);

            let mut args = Obj::new();
            populate_broadcaster_vars(&mut args, broadcaster);
            populate_user_vars(&mut args, chatter_id, chatter_login, chatter_name, role, sub);
            set_badges(&mut args, source_badges.unwrap_or(local_badges), is_shared);
            if is_shared {
                args.insert("fromSharedChat".into(), true.into());
                event_by(&mut args, event, "source_broadcaster", "sourceBroadcaster");
                let source_msg_id = es(event, "/source_message_id");
                if !source_msg_id.is_empty() {
                    args.insert("sourceMessageId".into(), source_msg_id.into());
                }
            }
            // A cheer is kept with its arguments, to be played again (overlay_test.rs).
            let unread = cheer_bits == 0
                && !engine.reads_words(
                    text,
                    "Twitch",
                    &[
                        (T_CHAT_MESSAGE, "ChatMessage"),
                        (T_FIRST_WORDS, "FirstWord"),
                        (T_PYRAMID_SUCCESS, "PyramidSuccess"),
                        (T_PYRAMID_BROKEN, "PyramidBroken"),
                    ],
                );
            populate_chat_vars(
                &mut args,
                &ChatContext {
                    text,
                    msg_id,
                    bits: cheer_bits,
                    role,
                    color,
                    reply: reply_info.as_ref(),
                    internal: false,
                    unread,
                },
            );

            if let Some(url) = standalone_gif(event, text) {
                args.insert("messageGifUrl".into(), url.into());
            }

            // Highlighted with channel points, a first message, a power-up: the chat marks it.
            let kind = event.pointer("/message_type").and_then(Value::as_str).unwrap_or("text");
            args.insert("messageType".into(), kind.into());
            let action =
                event["is_action"].as_bool().unwrap_or(false) || crate::engine::chatlog::action_of(text).is_some();
            args.insert("isAction".into(), action.into());
            args.insert("isHighlight".into(), (kind == "channel_points_highlighted").into());
            // A message sent with a channel reward: the chat shows the reward above it.
            let reward = es(event, "/channel_points_custom_reward_id");
            if !reward.is_empty() {
                args.insert("messageRewardId".into(), reward.into());
                match reward_look(reward) {
                    Some(r) => {
                        args.insert("messageRewardTitle".into(), r.title.into());
                        args.insert("messageRewardCost".into(), r.cost.into());
                        args.insert("messageRewardImage".into(), r.image.into());
                        args.insert("messageRewardColor".into(), r.color.into());
                        args.insert("messageRewardPoints".into(), points_icon().into());
                    }
                    None => reward_unknown(channel_id(&engine.config())),
                }
            }

            SEEN.with_borrow_mut(|s| {
                if s.messages.len() == 200 {
                    s.messages.pop_front();
                }
                s.messages.push_back((msg_id.to_string(), text.to_string()));
            });
            if let Some((ok, owner, word, width)) = pyramid((chatter_id, chatter_login, chatter_name), text) {
                let mut p = args.clone();
                p.insert("pyramidWidth".into(), width.into());
                p.insert("pyramidEmote".into(), word.into());
                if ok {
                    let n = SEEN.with_borrow_mut(|s| {
                        let c = s.pyramids.entry(owner.0.clone()).or_default();
                        c.0 += 1;
                        c.0
                    });
                    populate_user_vars(&mut p, &owner.0, &owner.1, &owner.2, 1, false);
                    p.insert("totalPyramids".into(), n.into());
                    go(
                        engine,
                        T_PYRAMID_SUCCESS,
                        "Pyramid Success",
                        "Twitch/Chat",
                        "PyramidSuccess",
                        &p,
                    );
                } else {
                    let n = SEEN.with_borrow_mut(|s| {
                        let c = s.pyramids.entry(chatter_id.to_string()).or_default();
                        c.1 += 1;
                        c.1
                    });
                    p.insert("totalPyramidsBroken".into(), n.into());
                    p.insert("pyramidOwnerId".into(), owner.0.into());
                    p.insert("pyramidOwnerUsername".into(), owner.1.into());
                    p.insert("pyramidOwnerDisplayName".into(), owner.2.into());
                    go(
                        engine,
                        T_PYRAMID_BROKEN,
                        "Pyramid Broken",
                        "Twitch/Chat",
                        "PyramidBroken",
                        &p,
                    );
                }
            }

            // First Words detection
            let norm_login = chatter_login.to_lowercase();
            if engine.first_words("twitch", &norm_login) {
                let mut fw_args = args.clone();
                fw_args.insert("firstMessage".into(), true.into());
                fw_args.insert("first_words".into(), true.into());
                engine.fire(T_FIRST_WORDS, "First Words", "Twitch/Chat", "twitch", &fw_args, |t| {
                    let user_filter = t.get("userLogon").and_then(Value::as_str).unwrap_or("");
                    user_filter.is_empty() || user_filter.eq_ignore_ascii_case(chatter_login)
                });
                engine.emit("Twitch", "FirstWord", || &fw_args);
            }

            // Command runner
            let is_bot = cfg
                .borrow()
                .twitch
                .bot
                .as_ref()
                .is_some_and(|b| b.user_id == chatter_id);
            let chat_cmd = Chat {
                platform: "twitch".into(),
                source: 1, // 1 = Twitch message
                user_id: chatter_id.into(),
                user: chatter_name.into(),
                broadcaster: role == 4,
                moderator: role >= 3,
                vip: role == 2,
                subscriber: sub,
                bot: is_bot,
                internal: false,
                msg_id: msg_id.into(),
                text: text.into(),
                emotes: event
                    .pointer("/message/fragments")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(|f| match f["type"].as_str() {
                        Some("emote") => {
                            let url = format!(
                                "https://static-cdn.jtvnw.net/emoticons/v2/{}/default/dark/2.0",
                                f.pointer("/emote/id")?.as_str()?
                            );
                            Some((f["text"].as_str()?.to_string(), url))
                        }
                        Some("cheermote") => {
                            let prefix = f.pointer("/cheermote/prefix")?.as_str()?;
                            let bits = f
                                .pointer("/cheermote/bits")
                                .and_then(Value::as_u64)
                                .or_else(|| f.pointer("/cheermote/tier").and_then(Value::as_u64))
                                .unwrap_or(1);
                            Some((f["text"].as_str()?.to_string(), crate::emotes::cheermote(prefix, bits)))
                        }
                        _ => None,
                    })
                    .collect(),
                args,
            };
            engine.chat(&chat_cmd);
            let args = &chat_cmd.args;

            // Fire Twitch Chat Message trigger
            engine.fire(T_CHAT_MESSAGE, "Chat Message", "Twitch/Chat", "twitch", args, |t| {
                let contains = t.get("contains").and_then(Value::as_str).unwrap_or("");
                contains.is_empty() || text.to_lowercase().contains(&contains.to_lowercase())
            });
            engine.emit("Twitch", "ChatMessage", || args);

            // If bits cheer
            if cheer_bits > 0 {
                engine.fire(T_CHEER, "Cheer", "Twitch/Chat", "twitch", args, |t| {
                    let min = t.get("bitsMin").and_then(Value::as_u64).unwrap_or(0);
                    let max = t.get("bitsMax").and_then(Value::as_u64).unwrap_or(0);
                    cheer_bits >= min && (max == 0 || cheer_bits <= max)
                });
                engine.emit("Twitch", "Cheer", || args);
            }
        }
        "channel.chat.notification" => {
            let ntype = es(event, "/notice_type");
            let chatter_id = es(event, "/chatter_user_id");
            let badges = event
                .pointer("/badges")
                .and_then(Value::as_array)
                .map_or(&[][..], |a| a.as_slice());
            let (role, sub) = parse_badges(badges, chatter_id == broadcaster.user_id);
            let sys_msg = es(event, "/system_message");
            let mut args = Obj::new();
            populate_broadcaster_vars(&mut args, broadcaster);
            populate_user_vars(
                &mut args,
                chatter_id,
                es(event, "/chatter_user_login"),
                es(event, "/chatter_user_name"),
                role,
                sub,
            );
            populate_chat_vars(
                &mut args,
                &ChatContext {
                    text: es(event, "/message/text"),
                    role,
                    ..Default::default()
                },
            );
            let emotes: Vec<_> = event
                .pointer("/message/fragments")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter(|f| f["type"] == "emote")
                .filter_map(|f| {
                    Some((
                        f["text"].as_str()?.to_string(),
                        format!(
                            "https://static-cdn.jtvnw.net/emoticons/v2/{}/default/dark/2.0",
                            f.pointer("/emote/id")?.as_str()?
                        ),
                    ))
                })
                .collect();
            if !emotes.is_empty() {
                args.insert("chatEmotes".into(), json!(emotes));
            }
            args.insert("systemMessage".into(), sys_msg.into());
            let anonymous = event["chatter_is_anonymous"].as_bool().unwrap_or(false);
            args.insert("anonymous".into(), anonymous.into());
            // Shared chat: the same notices, from another channel in the session.
            let (shared, kind) = match ntype.strip_prefix("shared_chat_") {
                Some(k) => (true, k),
                None => (false, ntype),
            };
            if shared {
                args.insert("fromSharedChat".into(), true.into());
                event_by(&mut args, event, "source_broadcaster", "sourceBroadcaster");
            }
            let d = &event[ntype];
            let pick = |own: u32, other: u32| if shared { other } else { own };
            let gifter = |args: &mut Obj| {
                args.insert(
                    "anonymous".into(),
                    d["gifter_is_anonymous"].as_bool().unwrap_or(false).into(),
                );
                for (k, f) in [
                    ("gifterUser", "name"),
                    ("gifterUserName", "login"),
                    ("gifterUserId", "id"),
                ] {
                    args.insert(k.into(), d[format!("gifter_user_{f}")].clone());
                }
            };
            let months = |args: &mut Obj| {
                let duration = d["duration_months"].as_u64().unwrap_or(1);
                args.insert(
                    "tier".into(),
                    tier_name(es(d, "/sub_tier"), d["is_prime"].as_bool() == Some(true)).into(),
                );
                args.insert("isMultiMonth".into(), (duration > 1).into());
                args.insert("multiMonthDuration".into(), duration.into());
                // ponytail: EventSub doesn't say how far into a multi-month sub this is.
                args.insert("multiMonthTenure".into(), 0.into());
            };
            match kind {
                "watch_streak" => {
                    let w = &event["watch_streak"];
                    // Streamer.bot's names, and the ones Streamerz used before.
                    for k in ["watchStreak", "streak"] {
                        args.insert(k.into(), w["streak_count"].clone());
                    }
                    for k in ["channelPointsAwarded", "pointsAwarded"] {
                        args.insert(k.into(), w["channel_points_awarded"].clone());
                    }
                    args.insert("watchStreakId".into(), event["message_id"].clone());
                    go(
                        engine,
                        T_WATCH_STREAK,
                        "Watch Streak",
                        "Twitch/Community",
                        "WatchStreak",
                        &args,
                    );
                }
                "announcement" => {
                    let color = d["color"].as_str().unwrap_or("PRIMARY");
                    args.insert("announceColor".into(), color.into());
                    let chan_col = SEEN.with_borrow(|s| s.primary_color.clone());
                    if !chan_col.is_empty() {
                        args.insert("channelColor".into(), chan_col.into());
                    }
                    let (code, name) = (pick(T_ANNOUNCEMENT, T_SHARED_CHAT_ANNOUNCEMENT), "Announcement");
                    go(engine, code, name, "Twitch/General", "Announcement", &args);
                }
                "sub" => {
                    months(&mut args);
                    if !shared {
                        count_subs(engine, cfg, broadcaster, 1);
                    }
                    let code = pick(T_SUB, T_SHARED_CHAT_SUB);
                    go(engine, code, "Subscription", "Twitch/Subscriptions", "Sub", &args);
                }
                "resub" => {
                    months(&mut args);
                    args.insert("cumulative".into(), d["cumulative_months"].as_u64().unwrap_or(1).into());
                    args.insert("monthStreak".into(), d["streak_months"].as_u64().unwrap_or(0).into());
                    args.insert("streakShared".into(), d["streak_months"].is_u64().into());
                    args.insert("isGift".into(), d["is_gift"].as_bool().unwrap_or(false).into());
                    if d["is_gift"] == true {
                        gifter(&mut args);
                    }
                    if !shared {
                        count_subs(engine, cfg, broadcaster, 1);
                    }
                    let code = pick(T_RESUB, T_SHARED_CHAT_RESUB);
                    go(engine, code, "Resubscription", "Twitch/Subscriptions", "ReSub", &args);
                }
                "sub_gift" => {
                    let bomb = es(d, "/community_gift_id").to_string();
                    let count = SEEN.with_borrow(|s| s.bombs.get(&bomb).copied().unwrap_or(0));
                    args.insert("tier".into(), tier_name(es(d, "/sub_tier"), false).into());
                    args.insert("recipientId".into(), d["recipient_user_id"].clone());
                    args.insert("recipientUserName".into(), d["recipient_user_login"].clone());
                    args.insert("recipientUser".into(), d["recipient_user_name"].clone());
                    args.insert("monthsGifted".into(), d["duration_months"].as_u64().unwrap_or(1).into());
                    args.insert(
                        "totalSubsGifted".into(),
                        d["cumulative_total"].as_u64().unwrap_or(0).into(),
                    );
                    args.insert("totalSubsGiftedShared".into(), d["cumulative_total"].is_u64().into());
                    args.insert("fromGiftBomb".into(), (!bomb.is_empty()).into());
                    args.insert("subBombCount".into(), count.into());
                    // ponytail: EventSub doesn't give the recipient's months; Streamer.bot reads IRC's.
                    args.insert("cumulativeMonths".into(), 0.into());
                    if !shared {
                        count_subs(engine, cfg, broadcaster, 1);
                    }
                    let code = pick(T_GIFT_SUB, T_SHARED_CHAT_SUB_GIFT);
                    go(
                        engine,
                        code,
                        "Gift Subscription",
                        "Twitch/Subscriptions",
                        "GiftSub",
                        &args,
                    );
                    let who = [
                        &d["recipient_user_name"],
                        &d["recipient_user_login"],
                        &d["recipient_user_id"],
                    ]
                    .map(Clone::clone);
                    let complete = SEEN.with_borrow_mut(|s| {
                        s.pending.get_mut(&bomb).is_some_and(|p| {
                            p.3.push(who);
                            p.3.len() as u64 >= p.2
                        })
                    });
                    if complete {
                        gift_bomb(engine, &bomb);
                    }
                }
                "community_sub_gift" => {
                    let total = d["total"].as_u64().unwrap_or(1);
                    SEEN.with_borrow_mut(|s| {
                        if s.bombs.len() > 50 {
                            s.bombs.clear();
                        }
                        s.bombs.insert(es(d, "/id").into(), total);
                    });
                    args.insert("tier".into(), tier_name(es(d, "/sub_tier"), false).into());
                    args.insert("gifts".into(), total.into());
                    args.insert("totalGifts".into(), d["cumulative_total"].as_u64().unwrap_or(0).into());
                    args.insert("totalGiftsShared".into(), d["cumulative_total"].is_u64().into());
                    args.insert("bonusGifts".into(), false.into());
                    let code = pick(T_GIFT_BOMB, T_SHARED_CHAT_COMMUNITY_SUB_GIFT);
                    // It fires once its gifts have come (each a sub_gift), to list who got them; or
                    // after 5 seconds with those that came.
                    let id = es(d, "/id").to_string();
                    SEEN.with_borrow_mut(|s| s.pending.insert(id.clone(), (code, args, total, Vec::new())));
                    let engine = engine.clone();
                    tokio::task::spawn_local(async move {
                        tokio::time::sleep(Duration::from_secs(5)).await;
                        gift_bomb(&engine, &id);
                    });
                }
                "gift_paid_upgrade" => {
                    gifter(&mut args);
                    let code = pick(T_GIFT_PAID_UPGRADE, T_SHARED_CHAT_GIFT_PAID_UPGRADE);
                    go(
                        engine,
                        code,
                        "Gift Paid Upgrade",
                        "Twitch/Subscriptions",
                        "GiftPaidUpgrade",
                        &args,
                    );
                }
                "prime_paid_upgrade" => {
                    args.insert("upgradeTier".into(), es(d, "/sub_tier").into());
                    args.insert("upgradeTierString".into(), tier_name(es(d, "/sub_tier"), false).into());
                    let code = pick(T_PRIME_PAID_UPGRADE, T_SHARED_CHAT_PRIME_PAID_UPGRADE);
                    go(
                        engine,
                        code,
                        "Prime Paid Upgrade",
                        "Twitch/Subscriptions",
                        "PrimePaidUpgrade",
                        &args,
                    );
                }
                "pay_it_forward" => {
                    gifter(&mut args);
                    let code = pick(T_PAY_IT_FORWARD, T_SHARED_CHAT_PAY_IT_FORWARD);
                    go(
                        engine,
                        code,
                        "Pay It Forward",
                        "Twitch/Subscriptions",
                        "PayItForward",
                        &args,
                    );
                }
                "raid" => {
                    engine
                        .moderator_bridge
                        .remember_raid_channel(es(d, "/user_id"), es(d, "/user_name"));
                    populate_user_vars(
                        &mut args,
                        es(d, "/user_id"),
                        es(d, "/user_login"),
                        es(d, "/user_name"),
                        1,
                        false,
                    );
                    args.insert("viewers".into(), d["viewer_count"].as_u64().unwrap_or(0).into());
                    args.insert("profileImageUrl".into(), d["profile_image_url"].clone());
                    let code = pick(T_RAID, T_SHARED_CHAT_RAID);
                    go(engine, code, "Raid", "Twitch/Raid", "Raid", &args);
                }
                "bits_badge_tier" if !shared => {
                    args.insert("tier".into(), d["tier"].clone());
                    go(
                        engine,
                        T_BITS_BADGE_TIER,
                        "Bits Badge Tier",
                        "Twitch/Chat",
                        "BitsBadgeTier",
                        &args,
                    );
                }
                _ => {}
            }
        }
        "channel.follow" => {
            let uid = event.pointer("/user_id").and_then(Value::as_str).unwrap_or("");
            let ulogin = event.pointer("/user_login").and_then(Value::as_str).unwrap_or("");
            let uname = event.pointer("/user_name").and_then(Value::as_str).unwrap_or("");
            new_follower(uid);
            let mut args = Obj::new();
            populate_broadcaster_vars(&mut args, broadcaster);
            populate_user_vars(&mut args, uid, ulogin, uname, 1, false);
            engine.fire(T_FOLLOW, "Follow", "Twitch/Channel", "twitch", &args, |_| true);
            engine.emit("Twitch", "Follow", || &args);
        }
        "channel.raid" => {
            // Raids sent: incoming ones come as chat notifications (with more in them).
            if es(event, "/from_broadcaster_user_id") != broadcaster.user_id {
                return;
            }
            let mut args = Obj::new();
            populate_broadcaster_vars(&mut args, broadcaster);
            args.insert("raidUser".into(), es(event, "/to_broadcaster_user_name").into());
            args.insert("raidUserName".into(), es(event, "/to_broadcaster_user_login").into());
            args.insert("raidUserId".into(), es(event, "/to_broadcaster_user_id").into());
            args.insert("viewers".into(), event["viewers"].as_u64().unwrap_or(0).into());
            let to = es(event, "/to_broadcaster_user_id").to_string();
            let known = SEEN
                .with_borrow_mut(|s| s.raid.take())
                .filter(|r| r["raidUserId"] == to.as_str());
            let engine = engine.clone();
            // The raided channel's picture: from Raid Start, else looked up.
            tokio::task::spawn_local(async move {
                let raided = match known {
                    Some(r) => r,
                    None => match engine.twitch() {
                        Some(tw) => tw
                            .helix("GET", "users", vec![("id", to.as_str())], None, false, false)
                            .await
                            .map(|v| raid_target(&v["data"][0]))
                            .unwrap_or_default(),
                        None => Obj::new(),
                    },
                };
                args.extend(raided);
                go(&engine, T_RAID_SEND, "Raid Send", "Twitch/Raid", "RaidSend", &args);
            });
        }
        "stream.online" => {
            if cfg.borrow().twitch.first_words_auto_reset {
                engine.reset_first_words(Some("twitch"));
            }
            let started_at = event.pointer("/started_at").and_then(Value::as_str).unwrap_or("");
            let mut args = Obj::new();
            populate_broadcaster_vars(&mut args, broadcaster);
            args.insert("startedAt".into(), started_at.into());
            args.insert("game".into(), "".into());
            args.insert("gameId".into(), 0.into());
            args.insert("tagCount".into(), 0.into());
            args.insert("tags".into(), Value::Array(vec![]));
            engine.chat_stream("twitch", true);
            // The streamer's own stream started: YouTube and TikTok look at once instead of at their next check.
            if !other_channel(&cfg.borrow()) {
                engine.notify_stream_started();
            }
            engine.fire(
                T_STREAM_ONLINE,
                "Stream Online",
                "Twitch/Channel",
                "twitch",
                &args,
                |_| true,
            );
            engine.emit("Twitch", "StreamOnline", || &args);
        }
        "stream.offline" => {
            // A pin "until the stream ends" ends here.
            engine.chat_unpinned("twitch", "");
            if !engine.chat_stream_ended("twitch") {
                crate::notify::send(
                    crate::notify::Kind::Streams,
                    "Streamerz",
                    &crate::i18n::trf("chat.state_ended_title", &[("platform", "Twitch")]),
                );
            }
            engine.chat_stream("twitch", false);
            let mut args = Obj::new();
            populate_broadcaster_vars(&mut args, broadcaster);
            args.insert("endedAt".into(), crate::engine::globals::iso_now().into());
            engine.fire(
                T_STREAM_OFFLINE,
                "Stream Offline",
                "Twitch/Channel",
                "twitch",
                &args,
                |_| true,
            );
            engine.emit("Twitch", "StreamOffline", || &args);
        }
        "user.whisper.message" => {
            let from_id = event.pointer("/from_user_id").and_then(Value::as_str).unwrap_or("");
            let from_login = event.pointer("/from_user_login").and_then(Value::as_str).unwrap_or("");
            let from_name = event.pointer("/from_user_name").and_then(Value::as_str).unwrap_or("");
            let to_id = event.pointer("/to_user_id").and_then(Value::as_str).unwrap_or("");
            let text = event.pointer("/whisper/text").and_then(Value::as_str).unwrap_or("");

            let is_bot = cfg.borrow().twitch.bot.as_ref().is_some_and(|b| b.user_id == to_id);
            let mut args = Obj::new();
            populate_broadcaster_vars(&mut args, broadcaster);
            populate_user_vars(&mut args, from_id, from_login, from_name, 1, false);
            populate_chat_vars(
                &mut args,
                &ChatContext {
                    text,
                    role: 1,
                    ..Default::default()
                },
            );

            if is_bot {
                engine.fire(T_BOT_WHISPER, "Bot Whisper", "Twitch/Chat", "twitch", &args, |_| true);
                engine.emit("Twitch", "BotWhisper", || &args);
            } else {
                engine.fire(T_WHISPER, "Whisper", "Twitch/Chat", "twitch", &args, |_| true);
                engine.emit("Twitch", "Whisper", || &args);
            }
        }
        "channel.channel_points_custom_reward_redemption.add"
        | "channel.channel_points_custom_reward_redemption.update" => {
            let mut args = Obj::new();
            populate_broadcaster_vars(&mut args, broadcaster);
            event_user(&mut args, event, "user");
            let input = es(event, "/user_input");
            let rid = es(event, "/reward/id");
            for (k, v) in [
                ("id", event["id"].clone()),
                ("redemptionId", event["id"].clone()),
                ("rewardId", rid.into()),
                ("rewardTitle", event["reward"]["title"].clone()),
                ("rewardName", event["reward"]["title"].clone()),
                ("rewardPrompt", event["reward"]["prompt"].clone()),
                ("rewardCost", event["reward"]["cost"].clone()),
                ("userInput", input.into()),
                ("rawInput", input.into()),
                ("rawInputEscaped", commands::escape(input).into()),
                ("rawInputUrlEncoded", commands::url_encode(input).into()),
                ("status", event["status"].clone()),
                ("rewardStatus", event["status"].clone()),
                ("redeemedAt", event["redeemed_at"].clone()),
            ] {
                args.insert(k.into(), v);
            }
            // The rest of the reward's settings, from its last known state.
            if let Some(r) = SEEN.with_borrow(|s| s.rewards.get(rid).cloned()) {
                for (k, v) in [
                    ("skipsQueue", r["should_redemptions_skip_request_queue"].clone()),
                    ("requiresUserInput", r["is_user_input_required"].clone()),
                    ("maxPerStream", r["max_per_stream_setting"]["max_per_stream"].clone()),
                    (
                        "maxPerUserPerStream",
                        r["max_per_user_per_stream_setting"]["max_per_user_per_stream"].clone(),
                    ),
                    (
                        "globalCooldown",
                        r["global_cooldown_setting"]["global_cooldown_seconds"].clone(),
                    ),
                    ("backgroundColor", r["background_color"].clone()),
                ] {
                    args.insert(k.into(), v);
                }
            }
            // How the chat shows it: the reward's picture, colour and channel points coin.
            let (img, col) = match reward_look(rid) {
                Some(r) => (r.image, r.color),
                None => {
                    let image = [
                        "/image/url_4x",
                        "/default_image/url_4x",
                        "/image/url_2x",
                        "/default_image/url_2x",
                        "/image/url_1x",
                        "/default_image/url_1x",
                    ]
                    .iter()
                    .find_map(|p| {
                        event["reward"]
                            .pointer(p)
                            .and_then(Value::as_str)
                            .filter(|u| !u.is_empty())
                    })
                    .unwrap_or("");
                    let color = event["reward"]["background_color"].as_str().unwrap_or("");
                    (image.to_string(), color.to_string())
                }
            };
            if !img.is_empty() {
                args.insert("rewardImage".into(), img.into());
            }
            if !col.is_empty() {
                args.insert("rewardColor".into(), col.into());
            }
            let points = points_icon();
            if !points.is_empty() {
                args.insert("rewardPoints".into(), points.into());
            }
            if sub_type.ends_with(".add") {
                go(
                    engine,
                    T_REWARD_REDEMPTION,
                    "Reward Redemption",
                    "Twitch/Channel Points",
                    "RewardRedemption",
                    &args,
                );
            } else {
                go(
                    engine,
                    T_REWARD_REDEMPTION_UPDATED,
                    "Reward Redemption Updated",
                    "Twitch/Channel Points",
                    "RewardRedemptionUpdated",
                    &args,
                );
            }
        }
        "channel.channel_points_custom_reward.add"
        | "channel.channel_points_custom_reward.update"
        | "channel.channel_points_custom_reward.remove" => {
            let mut args = Obj::new();
            populate_broadcaster_vars(&mut args, broadcaster);
            let id = es(event, "/id").to_string();
            for (k, f) in [
                ("rewardId", "id"),
                ("rewardTitle", "title"),
                ("rewardCost", "cost"),
                ("rewardPrompt", "prompt"),
            ] {
                args.insert(k.into(), event[f].clone());
            }
            SEEN.with_borrow_mut(|s| {
                if sub_type.ends_with("remove") {
                    s.rewards.remove(&id);
                } else {
                    s.rewards.insert(id, event.clone());
                }
            });
            publish_rewards();
            let (code, name, ev) = match sub_type {
                "channel.channel_points_custom_reward.add" => (T_REWARD_CREATED, "Reward Created", "RewardCreated"),
                "channel.channel_points_custom_reward.update" => (T_REWARD_UPDATED, "Reward Updated", "RewardUpdated"),
                _ => (T_REWARD_DELETED, "Reward Deleted", "RewardDeleted"),
            };
            go(engine, code, name, "Twitch/Channel Points", ev, &args);
        }
        "channel.poll.begin" | "channel.poll.progress" | "channel.poll.end" => {
            crate::host::polls_changed();
            let mut args = Obj::new();
            populate_broadcaster_vars(&mut args, broadcaster);
            // EventSub has no duration: it's from the start to the end.
            let mut p = event.clone();
            let start = crate::fmt::parse_iso(es(event, "/started_at"));
            let end =
                crate::fmt::parse_iso(es(event, "/ends_at")).or_else(|| crate::fmt::parse_iso(es(event, "/ended_at")));
            if let (Some(a), Some(b)) = (start, end) {
                p["duration"] = (b - a).into();
            }
            crate::engine::poll_args(&p, &mut args);
            engine.chat_poll(crate::engine::chatlog::Poll {
                platform: "twitch".into(),
                id: es(event, "/id").into(),
                title: es(event, "/title").into(),
                prediction: false,
                choices: event["choices"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|c| {
                        (
                            c["title"].as_str().unwrap_or("").to_string(),
                            c["votes"].as_u64().unwrap_or(0),
                        )
                    })
                    .collect(),
                ends: end.map(|e| e as u64 * 1000).filter(|_| sub_type != "channel.poll.end"),
                over: (sub_type == "channel.poll.end").then(crate::fmt::now_ms),
            });
            args.insert("pollId".into(), event["id"].clone());
            args.insert("pollTitle".into(), event["title"].clone());
            let status = es(event, "/status");
            args.insert(
                "status".into(),
                if status.is_empty() { "active" } else { status }.into(),
            );
            if sub_type == "channel.poll.end" {
                args.insert("active".into(), false.into());
                args.insert("poll.endedAt".into(), event["ended_at"].clone());
                let choices = event["choices"].as_array().cloned().unwrap_or_default();
                let total = |c: &Value| c["votes"].as_i64().unwrap_or(0);
                if let Some((i, c)) = choices.iter().enumerate().max_by_key(|(_, c)| total(c)) {
                    let points = c["channel_points_votes"].as_i64().unwrap_or(0);
                    args.insert("poll.winningIndex".into(), i.into());
                    args.insert("poll.winningChoice.id".into(), c["id"].clone());
                    args.insert("poll.winningChoice.title".into(), c["title"].clone());
                    args.insert("poll.winningChoice.votes".into(), (total(c) - points).into());
                    args.insert("poll.winningChoice.rewardVotes".into(), points.into());
                    args.insert("poll.winningChoice.totalVotes".into(), total(c).into());
                }
            }
            args.insert("poll._json".into(), Value::Object(args.clone()).to_string().into());
            let (code, name, ev) = match (sub_type, status) {
                ("channel.poll.begin", _) => (T_POLL_CREATED, "Poll Created", "PollCreated"),
                ("channel.poll.progress", _) => (T_POLL_UPDATED, "Poll Updated", "PollUpdated"),
                (_, "terminated") => (T_POLL_TERMINATED, "Poll Terminated", "PollTerminated"),
                (_, "archived") => (T_POLL_ARCHIVED, "Poll Archived", "PollArchived"),
                _ => (T_POLL_COMPLETED, "Poll Completed", "PollCompleted"),
            };
            go(engine, code, name, "Twitch/Polls", ev, &args);
        }
        "channel.prediction.begin"
        | "channel.prediction.progress"
        | "channel.prediction.lock"
        | "channel.prediction.end" => {
            crate::host::polls_changed();
            let mut args = Obj::new();
            populate_broadcaster_vars(&mut args, broadcaster);
            let mut p = event.clone();
            p["created_at"] = event["started_at"].clone();
            if let (Some(a), Some(b)) = (
                crate::fmt::parse_iso(es(event, "/started_at")),
                crate::fmt::parse_iso(es(event, "/locks_at")),
            ) {
                p["prediction_window"] = (b - a).into();
            }
            let status = es(event, "/status");
            p["status"] = if status.is_empty() { "ACTIVE" } else { status }.into();
            crate::engine::prediction_args(&p, &mut args);
            engine.chat_poll(crate::engine::chatlog::Poll {
                platform: "twitch".into(),
                id: es(event, "/id").into(),
                title: es(event, "/title").into(),
                prediction: true,
                choices: event["outcomes"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|o| {
                        (
                            o["title"].as_str().unwrap_or("").to_string(),
                            o["channel_points"].as_u64().unwrap_or(0),
                        )
                    })
                    .collect(),
                ends: crate::fmt::parse_iso(es(event, "/locks_at"))
                    .map(|e| e as u64 * 1000)
                    .filter(|_| sub_type != "channel.prediction.end" && sub_type != "channel.prediction.lock"),
                over: matches!(sub_type, "channel.prediction.end" | "channel.prediction.lock").then(crate::fmt::now_ms),
            });
            args.insert("prediction.LockedAt".into(), event["locked_at"].clone());
            args.insert("prediction.EndedAt".into(), event["ended_at"].clone());
            args.insert("predictionId".into(), event["id"].clone());
            args.insert("predictionTitle".into(), event["title"].clone());
            args.insert("status".into(), status.into());
            let won = es(event, "/winning_outcome_id");
            args.insert("winningOutcomeId".into(), won.into());
            let outcomes = event["outcomes"].as_array().cloned().unwrap_or_default();
            if let Some((i, o)) = outcomes.iter().enumerate().find(|(_, o)| o["id"] == won) {
                args.insert("prediction.winningIndex".into(), i.into());
                for (k, f) in [
                    ("id", "id"),
                    ("title", "title"),
                    ("users", "users"),
                    ("points", "channel_points"),
                    ("color", "color"),
                ] {
                    args.insert(format!("prediction.winningOutcome.{k}"), o[f].clone());
                }
            }
            args.insert(
                "prediction._json".into(),
                Value::Object(args.clone()).to_string().into(),
            );
            let (code, name, ev) = match (sub_type, status) {
                ("channel.prediction.begin", _) => (T_PREDICTION_CREATED, "Prediction Created", "PredictionCreated"),
                ("channel.prediction.progress", _) => (T_PREDICTION_UPDATED, "Prediction Updated", "PredictionUpdated"),
                ("channel.prediction.lock", _) => (T_PREDICTION_LOCKED, "Prediction Locked", "PredictionLocked"),
                (_, "canceled") => (T_PREDICTION_CANCELED, "Prediction Canceled", "PredictionCanceled"),
                _ => (T_PREDICTION_COMPLETED, "Prediction Completed", "PredictionCompleted"),
            };
            go(engine, code, name, "Twitch/Predictions", ev, &args);
        }
        "channel.hype_train.begin" => {
            let mut args = Obj::new();
            populate_broadcaster_vars(&mut args, broadcaster);
            hype_args(&mut args, event);
            SEEN.with_borrow_mut(|s| s.hype_level = event["level"].as_u64().unwrap_or(1));
            go(
                engine,
                T_HYPE_TRAIN_START,
                "Hype Train Starts",
                "Twitch/Hype Train",
                "HypeTrainStart",
                &args,
            );
        }
        "channel.hype_train.progress" => {
            let mut args = Obj::new();
            populate_broadcaster_vars(&mut args, broadcaster);
            hype_args(&mut args, event);
            let level = event["level"].as_u64().unwrap_or(1);
            let prev = SEEN.with_borrow_mut(|s| std::mem::replace(&mut s.hype_level, level));
            go(
                engine,
                T_HYPE_TRAIN_UPDATE,
                "Hype Train Update",
                "Twitch/Hype Train",
                "HypeTrainUpdate",
                &args,
            );
            if level > prev && prev > 0 {
                args.insert("prevLevel".into(), prev.into());
                go(
                    engine,
                    T_HYPE_TRAIN_LEVEL_UP,
                    "Hype Train Level Up",
                    "Twitch/Hype Train",
                    "HypeTrainLevelUp",
                    &args,
                );
            }
        }
        "channel.hype_train.end" => {
            let mut args = Obj::new();
            populate_broadcaster_vars(&mut args, broadcaster);
            hype_args(&mut args, event);
            SEEN.with_borrow_mut(|s| s.hype_level = 0);
            go(
                engine,
                T_HYPE_TRAIN_END,
                "Hype Train End",
                "Twitch/Hype Train",
                "HypeTrainEnd",
                &args,
            );
        }
        "channel.goal.begin" | "channel.goal.progress" | "channel.goal.end" => {
            let mut args = Obj::new();
            populate_broadcaster_vars(&mut args, broadcaster);
            for (old, new, f) in [
                ("goalId", "id", "id"),
                ("goalType", "type", "type"),
                ("goalDescription", "description", "description"),
                ("currentAmount", "currentAmount", "current_amount"),
                ("targetAmount", "targetAmount", "target_amount"),
                ("startedAt", "startedAt", "started_at"),
                ("endedAt", "endedAt", "ended_at"),
            ] {
                if let Some(v) = event.get(f) {
                    args.insert(old.into(), v.clone());
                    args.insert(format!("goal.{new}"), v.clone());
                }
            }
            let (code, name, ev) = match sub_type {
                "channel.goal.begin" => (T_GOAL_BEGIN, "Goal Begin", "GoalBegin"),
                "channel.goal.progress" => (T_GOAL_PROGRESS, "Goal Progress", "GoalProgress"),
                _ => (T_GOAL_END, "Goal End", "GoalEnd"),
            };
            go(engine, code, name, "Twitch/Goals", ev, &args);
        }
        "channel.update" => {
            let mut args = Obj::new();
            populate_broadcaster_vars(&mut args, broadcaster);
            let (title, game_id, game, language) = (
                es(event, "/title"),
                es(event, "/category_id"),
                es(event, "/category_name"),
                es(event, "/language"),
            );
            let labels: Option<Vec<String>> = event.get("content_classification_labels").and_then(|v| {
                v.as_array().map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect()
                })
            });
            let art = |id: &str| format!("https://static-cdn.jtvnw.net/ttv-boxart/{id}-144x192.jpg");
            crate::core::stream::pushed_twitch(
                Some(title),
                Some(game),
                (!language.is_empty()).then_some(language),
                labels,
            );
            let (old_title, (old_id, old_game)) = SEEN.with_borrow_mut(|s| {
                let old = (s.title.clone(), s.game.clone());
                s.title = title.into();
                s.game = (game_id.into(), game.into());
                old
            });
            for (k, v) in [
                ("status", title.to_string()),
                ("game", game.into()),
                ("gameName", game.into()),
                ("gameId", game_id.into()),
                ("gameBoxArt", art(game_id)),
                ("oldStatus", old_title.clone()),
                ("oldGameId", old_id.clone()),
                ("oldGameName", old_game),
                ("oldGameBoxArt", art(&old_id)),
            ] {
                args.insert(k.into(), v.into());
            }
            args.insert("statusUpdate".into(), (old_title != title).into());
            args.insert("gameUpdate".into(), (old_id != game_id).into());
            go(
                engine,
                T_STREAM_UPDATE,
                "Stream Update",
                "Twitch/Channel",
                "StreamUpdate",
                &args,
            );
        }
        "channel.ad_break.begin" => {
            let mut args = Obj::new();
            populate_broadcaster_vars(&mut args, broadcaster);
            let length = event["duration_seconds"].as_u64().unwrap_or(0);
            let auto = event["is_automatic"].as_bool().unwrap_or(false);
            crate::core::stream::ad_started("twitch", length);
            for (k, v) in [
                ("duration", length.into()),
                ("length", length.into()),
                ("adLength", length.into()),
                ("adLengthMs", (length * 1000).into()),
                ("isAutomatic", auto.into()),
                ("adScheduled", auto.into()),
                ("startedAt", event["started_at"].clone()),
            ] {
                args.insert(k.into(), v);
            }
            go(engine, T_AD_RUN, "Ad Run", "Twitch/Ads", "AdRun", &args);
            engine.overlay_ad(length, auto, event["started_at"].as_str().unwrap_or_default());
        }
        "channel.ban" => {
            engine.chat_remove("twitch", "", es(event, "/user_id"));
            let mut args = Obj::new();
            populate_broadcaster_vars(&mut args, broadcaster);
            event_user(&mut args, event, "user");
            event_by(&mut args, event, "moderator", "createdBy");
            let perm = event["is_permanent"].as_bool().unwrap_or(true);
            args.insert("reason".into(), es(event, "/reason").into());
            args.insert("createdAt".into(), created_at(es(event, "/banned_at")).into());
            args.insert("isPermanent".into(), perm.into());
            if perm {
                go(
                    engine,
                    T_USER_BANNED,
                    "User Banned",
                    "Twitch/Moderation",
                    "UserBanned",
                    &args,
                );
                crate::core::moderation::emit_linked_moderation_event(
                    engine,
                    "twitch",
                    crate::core::moderation::LinkedModerationEvent::Banned,
                    &args,
                );
            } else {
                let (from, to) = (es(event, "/banned_at"), es(event, "/ends_at"));
                args.insert("endsAt".into(), to.into());
                if let (Some(a), Some(b)) = (crate::fmt::parse_iso(from), crate::fmt::parse_iso(to)) {
                    args.insert("duration".into(), (b - a).into());
                }
                // What the chat's own line said (a viewer hears no more than that).
                if let Some(d) = event["duration"].as_i64() {
                    args.insert("duration".into(), d.into());
                }
                go(
                    engine,
                    T_USER_TIMED_OUT,
                    "User Timed Out",
                    "Twitch/Moderation",
                    "UserTimedOut",
                    &args,
                );
                crate::core::moderation::emit_linked_moderation_event(
                    engine,
                    "twitch",
                    crate::core::moderation::LinkedModerationEvent::TimedOut,
                    &args,
                );
            }
        }
        "channel.unban" => {
            let args = unban_args(broadcaster, event, event);
            // channel.unban is one event for both: channel.moderate says which it was. Without it, both.
            if !MODERATE_ON.get() {
                unbanned(engine, &args, true);
                unbanned(engine, &args, false);
            }
            crate::core::moderation::emit_linked_moderation_event(
                engine,
                "twitch",
                crate::core::moderation::LinkedModerationEvent::Unbanned,
                &args,
            );
        }
        "channel.moderator.add" => {
            let mut args = Obj::new();
            populate_broadcaster_vars(&mut args, broadcaster);
            let uid = event.pointer("/user_id").and_then(Value::as_str).unwrap_or("");
            let ulogin = event.pointer("/user_login").and_then(Value::as_str).unwrap_or("");
            let uname = event.pointer("/user_name").and_then(Value::as_str).unwrap_or("");
            populate_user_vars(&mut args, uid, ulogin, uname, 3, false);
            engine.fire(
                T_MODERATOR_ADDED,
                "Moderator Added",
                "Twitch/Moderation",
                "twitch",
                &args,
                |_| true,
            );
            engine.emit("Twitch", "ModeratorAdded", || &args);
        }
        "channel.moderator.remove" => {
            let mut args = Obj::new();
            populate_broadcaster_vars(&mut args, broadcaster);
            let uid = event.pointer("/user_id").and_then(Value::as_str).unwrap_or("");
            let ulogin = event.pointer("/user_login").and_then(Value::as_str).unwrap_or("");
            let uname = event.pointer("/user_name").and_then(Value::as_str).unwrap_or("");
            populate_user_vars(&mut args, uid, ulogin, uname, 1, false);
            engine.fire(
                T_MODERATOR_REMOVED,
                "Moderator Removed",
                "Twitch/Moderation",
                "twitch",
                &args,
                |_| true,
            );
            engine.emit("Twitch", "ModeratorRemoved", || &args);
        }
        "channel.vip.add" => {
            let mut args = Obj::new();
            populate_broadcaster_vars(&mut args, broadcaster);
            let uid = event.pointer("/user_id").and_then(Value::as_str).unwrap_or("");
            let ulogin = event.pointer("/user_login").and_then(Value::as_str).unwrap_or("");
            let uname = event.pointer("/user_name").and_then(Value::as_str).unwrap_or("");
            populate_user_vars(&mut args, uid, ulogin, uname, 2, false);
            engine.fire(T_VIP_ADDED, "VIP Added", "Twitch/Moderation", "twitch", &args, |_| true);
            engine.emit("Twitch", "VipAdded", || &args);
        }
        "channel.vip.remove" => {
            let mut args = Obj::new();
            populate_broadcaster_vars(&mut args, broadcaster);
            let uid = event.pointer("/user_id").and_then(Value::as_str).unwrap_or("");
            let ulogin = event.pointer("/user_login").and_then(Value::as_str).unwrap_or("");
            let uname = event.pointer("/user_name").and_then(Value::as_str).unwrap_or("");
            populate_user_vars(&mut args, uid, ulogin, uname, 1, false);
            engine.fire(
                T_VIP_REMOVED,
                "VIP Removed",
                "Twitch/Moderation",
                "twitch",
                &args,
                |_| true,
            );
            engine.emit("Twitch", "VipRemoved", || &args);
        }
        "channel.shield_mode.begin" => {
            engine.set_twitch_shield_mode(true);
            crate::core::moderation::shield_event(engine, event, true);
            let mut args = Obj::new();
            populate_broadcaster_vars(&mut args, broadcaster);
            engine.fire(
                T_SHIELD_MODE_BEGIN,
                "Shield Mode Begin",
                "Twitch/Moderation",
                "twitch",
                &args,
                |_| true,
            );
            engine.emit("Twitch", "ShieldModeBegin", || &args);
        }
        "channel.shield_mode.end" => {
            engine.set_twitch_shield_mode(false);
            crate::core::moderation::shield_event(engine, event, false);
            let mut args = Obj::new();
            populate_broadcaster_vars(&mut args, broadcaster);
            engine.fire(
                T_SHIELD_MODE_END,
                "Shield Mode End",
                "Twitch/Moderation",
                "twitch",
                &args,
                |_| true,
            );
            engine.emit("Twitch", "ShieldModeEnd", || &args);
        }
        "channel.shoutout.create" => {
            let mut args = Obj::new();
            populate_broadcaster_vars(&mut args, broadcaster);
            let (login, name, id) = (
                es(event, "/to_broadcaster_user_login"),
                es(event, "/to_broadcaster_user_name"),
                es(event, "/to_broadcaster_user_id"),
            );
            for (k, v) in [
                ("targetUser", name),
                ("targetUserName", login),
                ("targetUserLogin", login),
                ("targetUserDisplayName", name),
                ("targetUserId", id),
                ("cooldownEndsAt", es(event, "/cooldown_ends_at")),
                ("targetCooldownEndsAt", es(event, "/target_cooldown_ends_at")),
            ] {
                args.insert(k.into(), v.into());
            }
            args.insert("viewerCount".into(), event["viewer_count"].as_u64().unwrap_or(0).into());
            event_moderator(&mut args, event);
            go(
                engine,
                T_SHOUTOUT_CREATED,
                "Shoutout Created",
                "Twitch/Moderation",
                "ShoutoutCreated",
                &args,
            );
        }
        "channel.shoutout.receive" => {
            let mut args = Obj::new();
            populate_broadcaster_vars(&mut args, broadcaster);
            let from_login = event
                .pointer("/from_broadcaster_user_login")
                .and_then(Value::as_str)
                .unwrap_or("");
            let from_name = event
                .pointer("/from_broadcaster_user_name")
                .and_then(Value::as_str)
                .unwrap_or("");
            let from_id = event
                .pointer("/from_broadcaster_user_id")
                .and_then(Value::as_str)
                .unwrap_or("");
            let viewers = event.pointer("/viewer_count").and_then(Value::as_u64).unwrap_or(0);
            args.insert("fromUser".into(), from_name.into());
            args.insert("fromUserName".into(), from_login.into());
            args.insert("fromUserId".into(), from_id.into());
            args.insert("viewerCount".into(), viewers.into());
            engine.fire(
                T_SHOUTOUT_RECEIVED,
                "Shoutout Received",
                "Twitch/General",
                "twitch",
                &args,
                |_| true,
            );
            engine.emit("Twitch", "ShoutoutReceived", || &args);
        }
        "channel.chat.clear_user_messages" => engine.chat_remove("twitch", "", es(event, "/target_user_id")),
        "channel.chat.clear" => {
            engine.chat_clear("twitch");
            let mut args = Obj::new();
            populate_broadcaster_vars(&mut args, broadcaster);
            engine.fire(
                T_CHAT_CLEARED,
                "Chat Cleared",
                "Twitch/Moderation",
                "twitch",
                &args,
                |_| true,
            );
            engine.emit("Twitch", "ChatCleared", || &args);
        }
        "channel.chat_settings.update" => {
            if let Some(modes) = twitch_chat_modes(event) {
                let has_delay = event["non_moderator_chat_delay"].as_bool().is_some();
                engine.update_twitch_chat_settings(modes, has_delay);
            }
            let mut args = Obj::new();
            populate_broadcaster_vars(&mut args, broadcaster);
            let f = |k: &str| event[k].as_bool().unwrap_or(false);
            let n = |k: &str| event[k].as_u64().unwrap_or(0);
            for (k, v) in [
                ("emoteMode", f("emote_mode").into()),
                ("followerMode", f("follower_mode").into()),
                ("followerModeDuration", n("follower_mode_duration_minutes").into()),
                ("slowMode", f("slow_mode").into()),
                ("slowModeWaitTime", n("slow_mode_wait_time_seconds").into()),
                ("subscriberOnly", f("subscriber_mode").into()),
                ("uniqueMode", f("unique_chat_mode").into()),
            ] {
                args.insert(k.into(), v);
            }
            // Only what changed since the last update (or since connecting) fires.
            let old = SEEN
                .with_borrow_mut(|s| s.settings.replace(event.clone()))
                .unwrap_or_default();
            let was = |k: &str| old[k].as_bool().unwrap_or(false);
            let modes = [
                (
                    "emote_mode",
                    T_CHAT_MODE_EMOTE_ON,
                    T_CHAT_MODE_EMOTE_OFF,
                    "Emote Mode",
                    "EmoteMode",
                ),
                (
                    "subscriber_mode",
                    T_CHAT_MODE_SUBSCRIBER_ON,
                    T_CHAT_MODE_SUBSCRIBER_OFF,
                    "Subscriber Mode",
                    "SubscriberMode",
                ),
                (
                    "unique_chat_mode",
                    T_CHAT_MODE_UNIQUE_ON,
                    T_CHAT_MODE_UNIQUE_OFF,
                    "Unique Mode",
                    "UniqueMode",
                ),
                (
                    "slow_mode",
                    T_CHAT_MODE_SLOW_ON,
                    T_CHAT_MODE_SLOW_OFF,
                    "Slow Mode",
                    "SlowMode",
                ),
                (
                    "follower_mode",
                    T_CHAT_MODE_FOLLOWER_ON,
                    T_CHAT_MODE_FOLLOWER_OFF,
                    "Follower Mode",
                    "FollowerMode",
                ),
            ];
            for (k, on, off, name, ev) in modes {
                if f(k) != was(k) {
                    let (code, state) = if f(k) { (on, "On") } else { (off, "Off") };
                    go(
                        engine,
                        code,
                        &format!("{name} {state}"),
                        "Twitch/Chat Modes",
                        &format!("{ev}{state}"),
                        &args,
                    );
                }
            }
            for (k, length, code, name, ev) in [
                (
                    "slow_mode",
                    "slow_mode_wait_time_seconds",
                    T_CHAT_MODE_SLOW_CHANGED,
                    "Slow Mode Changed",
                    "SlowModeChanged",
                ),
                (
                    "follower_mode",
                    "follower_mode_duration_minutes",
                    T_CHAT_MODE_FOLLOWER_CHANGED,
                    "Follower Mode Changed",
                    "FollowerModeChanged",
                ),
            ] {
                if f(k) != was(k) || (f(k) && old[length] != event[length]) {
                    go(engine, code, name, "Twitch/Chat Modes", ev, &args);
                }
            }
        }
        "channel.charity_campaign.donate" => {
            let mut args = Obj::new();
            populate_broadcaster_vars(&mut args, broadcaster);
            event_user(&mut args, event, "user");
            charity_args(&mut args, event);
            args.insert("amount".into(), event["amount"]["value"].clone());
            go(
                engine,
                T_CHARITY_DONATION,
                "Charity Donation",
                "Twitch/Charity",
                "CharityDonation",
                &args,
            );
        }
        "channel.charity_campaign.start" => {
            let mut args = Obj::new();
            populate_broadcaster_vars(&mut args, broadcaster);
            charity_args(&mut args, event);
            args.insert("charityName".into(), es(event, "/charity_name").into());
            go(
                engine,
                T_CHARITY_STARTED,
                "Charity Started",
                "Twitch/Charity",
                "CharityStarted",
                &args,
            );
        }
        "channel.charity_campaign.progress" => {
            let mut args = Obj::new();
            populate_broadcaster_vars(&mut args, broadcaster);
            charity_args(&mut args, event);
            args.insert("currentAmount".into(), event["current_amount"]["value"].clone());
            args.insert("targetAmount".into(), event["target_amount"]["value"].clone());
            go(
                engine,
                T_CHARITY_PROGRESS,
                "Charity Progress",
                "Twitch/Charity",
                "CharityProgress",
                &args,
            );
        }
        "channel.charity_campaign.stop" => {
            let mut args = Obj::new();
            populate_broadcaster_vars(&mut args, broadcaster);
            charity_args(&mut args, event);
            go(
                engine,
                T_CHARITY_COMPLETED,
                "Charity Completed",
                "Twitch/Charity",
                "CharityCompleted",
                &args,
            );
        }
        "channel.guest_star_session.begin" | "channel.guest_star_session.end" => {
            let mut args = Obj::new();
            populate_broadcaster_vars(&mut args, broadcaster);
            args.insert("sessionId".into(), event["session_id"].clone());
            if sub_type.ends_with("begin") {
                go(
                    engine,
                    T_GUEST_STAR_SESSION_BEGIN,
                    "Guest Star Session Begin",
                    "Twitch/Guest Star",
                    "GuestStarSessionBegin",
                    &args,
                );
            } else {
                go(
                    engine,
                    T_GUEST_STAR_SESSION_END,
                    "Guest Star Session End",
                    "Twitch/Guest Star",
                    "GuestStarSessionEnd",
                    &args,
                );
            }
        }
        "channel.guest_star_guest.update" => {
            let mut args = Obj::new();
            populate_broadcaster_vars(&mut args, broadcaster);
            for (k, f) in [
                ("sessionId", "session_id"),
                ("moderatorUserName", "moderator_user_name"),
                ("moderatorUserLogin", "moderator_user_login"),
                ("moderatorUserId", "moderator_user_id"),
                ("guestUserName", "guest_user_name"),
                ("guestUserLogin", "guest_user_login"),
                ("guestUserId", "guest_user_id"),
                ("slotId", "slot_id"),
                ("state", "state"),
                ("hostVideoEnabled", "host_video_enabled"),
                ("hostAudioEnabled", "host_audio_enabled"),
                ("hostVolume", "host_volume"),
            ] {
                args.insert(k.into(), event[f].clone());
            }
            go(
                engine,
                T_GUEST_STAR_GUEST_UPDATE,
                "Guest Star Guest Update",
                "Twitch/Guest Star",
                "GuestStarGuestUpdate",
                &args,
            );
        }
        "channel.guest_star_settings.update" => {
            let mut args = Obj::new();
            populate_broadcaster_vars(&mut args, broadcaster);
            for (k, f) in [
                ("isModeratorSendLiveEnabled", "is_moderator_send_live_enabled"),
                ("slotCount", "slot_count"),
                ("isBrowserSourceAudioEnabled", "is_browser_source_audio_enabled"),
                ("groupLayout", "group_layout"),
            ] {
                args.insert(k.into(), event[f].clone());
            }
            go(
                engine,
                T_GUEST_STAR_SETTINGS_UPDATE,
                "Guest Star Settings Update",
                "Twitch/Guest Star",
                "GuestStarSettingsUpdate",
                &args,
            );
        }
        "channel.shared_chat.begin" | "channel.shared_chat.update" | "channel.shared_chat.end" => {
            let mut args = Obj::new();
            populate_broadcaster_vars(&mut args, broadcaster);
            for (k, f) in [("userId", "id"), ("userLogin", "login"), ("userName", "name")] {
                args.insert(
                    format!("host.{k}"),
                    es(event, &format!("/host_broadcaster_user_{f}")).into(),
                );
            }
            for k in ["isSubscribed", "isModerator", "isVip"] {
                args.insert(format!("host.{k}"), false.into());
            }
            args.insert("sessionId".into(), event["session_id"].clone());
            let (code, name, ev) = match sub_type {
                "channel.shared_chat.begin" => (
                    T_SHARED_CHAT_SESSION_BEGIN,
                    "Twitch Shared Chat Session Begin",
                    "SharedChatSessionBegin",
                ),
                "channel.shared_chat.update" => (
                    T_SHARED_CHAT_SESSION_UPDATE,
                    "Twitch Shared Chat Session Update",
                    "SharedChatSessionUpdate",
                ),
                _ => (
                    T_SHARED_CHAT_SESSION_END,
                    "Twitch Shared Chat Session End",
                    "SharedChatSessionEnd",
                ),
            };
            go(engine, code, name, "Twitch/Shared Chat", ev, &args);
        }
        "channel.chat.message_delete" => {
            let mut args = Obj::new();
            populate_broadcaster_vars(&mut args, broadcaster);
            event_user(&mut args, event, "target");
            let id = es(event, "/message_id");
            engine.chat_remove("twitch", id, "");
            let text = SEEN.with_borrow(|s| s.messages.iter().find(|m| m.0 == id).map(|m| m.1.clone()));
            args.insert("targetMessageId".into(), id.into());
            args.insert("message".into(), text.unwrap_or_default().into());
            go(
                engine,
                T_CHAT_MESSAGE_DELETED,
                "Chat Message Deleted",
                "Twitch/Moderation",
                "ChatMessageDeleted",
                &args,
            );
        }
        "channel.moderate" => {
            crate::core::moderation_activity::event(engine, event);
            // Only shared chat's and unbans: this channel's others come as their own events.
            let source = es(event, "/source_broadcaster_user_id");
            if source.is_empty() || source == broadcaster.user_id {
                let action = es(event, "/action");
                if matches!(action, "unban" | "untimeout") {
                    let args = unban_args(broadcaster, event, &event[action]);
                    unbanned(engine, &args, action == "unban");
                }
                return;
            }
            let action = es(event, "/action");
            // Twitch sends the details under `shared_chat_ban` and so on; the plain name is the fallback.
            let d = match &event[action] {
                Value::Object(_) => &event[action],
                _ => &event[action.strip_prefix("shared_chat_").unwrap_or(action)],
            };
            let mut args = Obj::new();
            populate_broadcaster_vars(&mut args, broadcaster);
            event_by(&mut args, event, "moderator", "createdBy");
            event_by(&mut args, event, "source_broadcaster", "sourceBroadcaster");
            populate_user_vars(
                &mut args,
                es(d, "/user_id"),
                es(d, "/user_login"),
                es(d, "/user_name"),
                1,
                false,
            );
            args.insert("reason".into(), d["reason"].clone());
            args.insert("fromSharedChat".into(), true.into());
            let (code, name, ev) = match action {
                "shared_chat_ban" => (
                    T_SHARED_CHAT_USER_BANNED,
                    "Shared Chat User Banned",
                    "SharedChatUserBanned",
                ),
                "shared_chat_timeout" => (
                    T_SHARED_CHAT_USER_TIMED_OUT,
                    "Shared Chat User Timed Out",
                    "SharedChatUserTimedOut",
                ),
                "shared_chat_unban" => (
                    T_SHARED_CHAT_USER_UNBANNED,
                    "Shared Chat User Unbanned",
                    "SharedChatUserUnbanned",
                ),
                "shared_chat_untimeout" => (
                    T_SHARED_CHAT_USER_UNTIMED_OUT,
                    "Shared Chat User Untimed Out",
                    "SharedChatUserUntimedOut",
                ),
                "shared_chat_delete" => {
                    if let Some(id) = d["message_id"].as_str().filter(|id| !id.is_empty()) {
                        engine.chat_remove("twitch", id, "");
                    }
                    args.insert("targetMessageId".into(), d["message_id"].clone());
                    args.insert("message".into(), d["message_body"].clone());
                    (
                        T_SHARED_CHAT_MESSAGE_DELETED,
                        "Shared Chat Message Deleted",
                        "SharedChatMessageDeleted",
                    )
                }
                _ => return,
            };
            if let Some(t) = d["expires_at"].as_str() {
                args.insert("endsAt".into(), t.into());
            }
            go(engine, code, name, "Twitch/Shared Chat", ev, &args);
            match action {
                "shared_chat_ban" => crate::core::moderation::emit_linked_moderation_event(
                    engine,
                    "twitch",
                    crate::core::moderation::LinkedModerationEvent::Banned,
                    &args,
                ),
                "shared_chat_timeout" => crate::core::moderation::emit_linked_moderation_event(
                    engine,
                    "twitch",
                    crate::core::moderation::LinkedModerationEvent::TimedOut,
                    &args,
                ),
                "shared_chat_unban" | "shared_chat_untimeout" => {
                    crate::core::moderation::emit_linked_moderation_event(
                        engine,
                        "twitch",
                        crate::core::moderation::LinkedModerationEvent::Unbanned,
                        &args,
                    );
                }
                _ => {}
            }
        }
        "automod.message.hold" | "automod.message.update" => {
            crate::core::moderation::automod_event(engine, event, sub_type.ends_with("hold"));
            let mut args = Obj::new();
            populate_broadcaster_vars(&mut args, broadcaster);
            event_user(&mut args, event, "user");
            let text = es(event, "/message/text");
            commands::input_args(text, text, &mut args);
            args.insert("messageId".into(), event["message_id"].clone());
            args.insert("rawInput".into(), text.into());
            args.insert("category".into(), event["automod"]["category"].clone());
            args.insert("level".into(), event["automod"]["level"].clone());
            args.insert("reason".into(), event["reason"].clone());
            args.insert("heldAt".into(), event["held_at"].clone());
            if sub_type.ends_with("hold") {
                go(
                    engine,
                    T_AUTOMOD_MESSAGE_HELD,
                    "AutoMod Message Held",
                    "Twitch/Moderation",
                    "AutomodMessageHeld",
                    &args,
                );
            } else {
                args.insert("status".into(), event["status"].clone());
                event_moderator(&mut args, event);
                go(
                    engine,
                    T_AUTOMOD_MESSAGE_UPDATED,
                    "AutoMod Message Updated",
                    "Twitch/Moderation",
                    "AutomodMessageUpdated",
                    &args,
                );
            }
        }
        "automod.terms.update" => {
            let mut args = Obj::new();
            populate_broadcaster_vars(&mut args, broadcaster);
            event_by(&mut args, event, "moderator", "moderator");
            // Streamer.bot's names: moderatorUsername is the display name, moderatorDisplayName the login.
            args.insert("moderatorUsername".into(), es(event, "/moderator_user_name").into());
            args.insert("moderatorDisplayName".into(), es(event, "/moderator_user_login").into());
            let terms = event["terms"].as_array().cloned().unwrap_or_default();
            args.insert("termCount".into(), terms.len().into());
            for (i, t) in terms.iter().enumerate() {
                args.insert(format!("term.[{i}]"), t.clone());
            }
            args.insert(
                "fromAutomod".into(),
                event["from_automod"].as_bool().unwrap_or(false).into(),
            );
            args.insert("createdAt".into(), crate::fmt::date(&crate::fmt::now(), "o").into());
            let (code, name, ev) = match es(event, "/action") {
                "add_blocked" => (T_BLOCKED_TERMS_ADDED, "Blocked Terms Added", "BlockedTermsAdded"),
                "remove_blocked" => (T_BLOCKED_TERMS_DELETED, "Blocked Terms Deleted", "BlockedTermsDeleted"),
                "add_permitted" => (T_PERMITTED_TERMS_ADDED, "Permitted Terms Added", "PermittedTermsAdded"),
                "remove_permitted" => (
                    T_PERMITTED_TERMS_DELETED,
                    "Permitted Terms Deleted",
                    "PermittedTermsDeleted",
                ),
                _ => return,
            };
            go(engine, code, name, "Twitch/Moderation", ev, &args);
        }
        "channel.unban_request.create" => {
            let mut args = Obj::new();
            populate_broadcaster_vars(&mut args, broadcaster);
            event_user(&mut args, event, "user");
            args.insert("requestId".into(), event["id"].clone());
            args.insert("text".into(), event["text"].clone());
            args.insert("createdAt".into(), event["created_at"].clone());
            go(
                engine,
                T_UNBAN_REQUEST_CREATED,
                "Unban Request Created",
                "Twitch/Moderation",
                "UnbanRequestCreated",
                &args,
            );
        }
        "channel.unban_request.resolve" => {
            let mut args = Obj::new();
            populate_broadcaster_vars(&mut args, broadcaster);
            event_user(&mut args, event, "user");
            event_moderator(&mut args, event);
            args.insert("requestId".into(), event["id"].clone());
            args.insert("message".into(), event["resolution_text"].clone());
            args.insert("createdAt".into(), crate::fmt::date(&crate::fmt::now(), "o").into());
            if es(event, "/status") == "approved" {
                go(
                    engine,
                    T_UNBAN_REQUEST_APPROVED,
                    "Unban Request Approved",
                    "Twitch/Moderation",
                    "UnbanRequestApproved",
                    &args,
                );
            } else {
                go(
                    engine,
                    T_UNBAN_REQUEST_DENIED,
                    "Unban Request Denied",
                    "Twitch/Moderation",
                    "UnbanRequestDenied",
                    &args,
                );
            }
        }
        "channel.warning.send" => {
            let mut args = Obj::new();
            populate_broadcaster_vars(&mut args, broadcaster);
            event_user(&mut args, event, "user");
            event_moderator(&mut args, event);
            args.insert("reason".into(), event["reason"].clone());
            go(
                engine,
                T_WARNED_USER,
                "Warned User",
                "Twitch/Moderation",
                "WarnedUser",
                &args,
            );
        }
        "channel.warning.acknowledge" => {
            let mut args = Obj::new();
            populate_broadcaster_vars(&mut args, broadcaster);
            event_user(&mut args, event, "user");
            go(
                engine,
                T_WARNING_ACKNOWLEDGED,
                "Warning Acknowledged",
                "Twitch/Moderation",
                "WarningAcknowledged",
                &args,
            );
        }
        "channel.suspicious_user.update" => {
            crate::core::moderation_suspicious::event(engine, event, false);
            let mut args = Obj::new();
            populate_broadcaster_vars(&mut args, broadcaster);
            event_user(&mut args, event, "user");
            event_moderator(&mut args, event);
            args.insert("lowTrustStatus".into(), event["low_trust_status"].clone());
            go(
                engine,
                T_SUSPICIOUS_USER_UPDATE,
                "Suspicious User Update",
                "Twitch/Moderation",
                "SuspiciousUserUpdate",
                &args,
            );
        }
        "channel.suspicious_user.message" => {
            crate::core::moderation_suspicious::event(engine, event, true);
            let mut args = Obj::new();
            populate_broadcaster_vars(&mut args, broadcaster);
            event_user(&mut args, event, "user");
            let text = es(event, "/message/text");
            populate_chat_vars(
                &mut args,
                &ChatContext {
                    text,
                    msg_id: es(event, "/message/message_id"),
                    ..Default::default()
                },
            );
            args.insert("lowTrustStatus".into(), event["low_trust_status"].clone());
            args.insert("banEvasionEvaluation".into(), event["ban_evasion_evaluation"].clone());
            args.insert("sharedBanChannelIds".into(), event["shared_ban_channel_ids"].clone());
            go(
                engine,
                T_SUSPICIOUS_USER_MESSAGE,
                "Suspicious User Message",
                "Twitch/Moderation",
                "SuspiciousUserMessage",
                &args,
            );
        }
        "channel.channel_points_automatic_reward_redemption.add" => {
            let mut args = Obj::new();
            populate_broadcaster_vars(&mut args, broadcaster);
            event_user(&mut args, event, "user");
            let r = &event["reward"];
            let kind = es(r, "/type");
            args.insert("redemptionId".into(), event["id"].clone());
            args.insert("rewardType".into(), kind.into());
            args.insert("rewardCost".into(), r["channel_points"].clone());
            args.insert("userInput".into(), event["message"]["text"].clone());
            let (id, name) = (es(r, "/emote/id"), es(r, "/emote/name"));
            if kind == "gigantify_an_emote" {
                args.insert("gigantifiedEmoteId".into(), id.into());
                args.insert("gigantifiedEmoteName".into(), name.into());
                let url = format!("https://static-cdn.jtvnw.net/emoticons/v2/{id}/default/dark/3.0");
                args.insert("gigantifiedEmoteUrl".into(), url.into());
            } else if !id.is_empty() {
                args.insert("unlockedEmoteId".into(), id.into());
                args.insert("unlockedEmoteName".into(), name.into());
                let url = format!("https://static-cdn.jtvnw.net/emoticons/v2/{id}/default/dark/2.0");
                args.insert("unlockedEmoteUrl".into(), url.into());
            }
            go(
                engine,
                T_AUTOMATIC_REWARD_REDEMPTION,
                "Automatic Reward Redemption",
                "Twitch/Channel Points",
                "AutomaticRewardRedemption",
                &args,
            );
        }
        "channel.bits.use" => {
            // Cheers come with the chat message; this is for power-ups.
            let custom = es(event, "/type") == "custom_power_up";
            if es(event, "/type") != "power_up" && !custom {
                return;
            }
            let mut args = Obj::new();
            populate_broadcaster_vars(&mut args, broadcaster);
            event_user(&mut args, event, "user");
            let p = &event["power_up"];
            args.insert("bits".into(), event["bits"].clone());
            args.insert("powerUpType".into(), p["type"].clone());
            args.insert("emoteId".into(), p["emote"]["id"].clone());
            args.insert("emoteName".into(), p["emote"]["name"].clone());
            if let Some(id) = p["emote"]["id"].as_str().filter(|i| !i.is_empty()) {
                let url = format!("https://static-cdn.jtvnw.net/emoticons/v2/{id}/default/dark/3.0");
                args.insert("emoteUrl".into(), url.into());
            }
            args.insert("messageEffectId".into(), p["message_effect_id"].clone());
            args.insert("message".into(), event["message"]["text"].clone());
            if custom {
                let c = &event["custom_power_up"];
                args.insert("powerUpTitle".into(), c["title"].clone());
                args.insert("rewardId".into(), c["reward_id"].clone());
            }
            let (code, name, id) = if custom {
                (
                    T_CUSTOM_POWER_UP_REDEMPTION,
                    "Custom Power Up Redemption",
                    "CustomPowerUpRedemption",
                )
            } else {
                (T_POWER_UP_REDEMPTION, "Power Up Redemption", "PowerUpRedemption")
            };
            go(engine, code, name, "Twitch/Channel Points", id, &args);
        }
        _ => {}
    }
}

/// When a moderation happened, as Streamer.bot's `createdAt`: the event's own time, else now.
fn created_at(at: &str) -> String {
    if at.is_empty() {
        crate::fmt::date(&crate::fmt::now(), "o")
    } else {
        at.to_string()
    }
}

/// A string field of an EventSub event ("" when missing).
fn es<'a>(e: &'a Value, p: &str) -> &'a str {
    e.pointer(p).and_then(Value::as_str).unwrap_or("")
}

/// Fire a Twitch trigger and send its WebSocket event, with the same arguments.
fn go(engine: &Rc<Engine>, code: u32, name: &str, cat: &str, ev: &str, args: &Obj) {
    // A reward trigger may name the one reward it is for (empty: any).
    let reward = matches!(
        code,
        T_REWARD_REDEMPTION | T_REWARD_CREATED | T_REWARD_UPDATED | T_REWARD_DELETED | T_REWARD_REDEMPTION_UPDATED
    );
    let text = |k: &str| args.get(k).and_then(Value::as_str).unwrap_or("");
    let title = Some(text("rewardTitle")).filter(|t| !t.is_empty());
    engine.fire(code, name, cat, "twitch", args, |t| {
        !reward
            || crate::catalog::matches(
                "twitch.rewards",
                t.get("rewardId").and_then(Value::as_str).unwrap_or(""),
                text("rewardId"),
                title.unwrap_or_else(|| text("rewardName")),
            )
    });
    engine.emit("Twitch", ev, || args);
}

/// The event's `user_*` (or `{who}_user_*`) as the user arguments.
/// The viewer count in a Helix `streams` answer (none when the channel is offline).
fn live_viewers(streams: &Value) -> Option<u64> {
    streams["data"][0]["viewer_count"].as_u64()
}

/// The arguments of User Unbanned and User Untimed Out: who (from `user`) and by whom.
fn unban_args(broadcaster: &TwitchAccount, event: &Value, user: &Value) -> Obj {
    let mut args = Obj::new();
    populate_broadcaster_vars(&mut args, broadcaster);
    event_user(&mut args, user, "user");
    event_by(&mut args, event, "moderator", "createdBy");
    args.insert("createdAt".into(), created_at("").into());
    args
}

/// User Unbanned (`ban`) or User Untimed Out.
fn unbanned(engine: &Rc<Engine>, args: &Obj, ban: bool) {
    let (kind, name, event) = if ban {
        (T_USER_UNBANNED, "User Unbanned", "UserUnbanned")
    } else {
        (T_USER_UNTIMED_OUT, "User Untimed Out", "UserUntimedOut")
    };
    go(engine, kind, name, "Twitch/Moderation", event, args);
}

thread_local! {
    /// Whether this session has channel.moderate, which tells an unban from a timeout's end.
    static MODERATE_ON: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn event_user(args: &mut Obj, e: &Value, who: &str) {
    // The user is `user_id`; the others are `target_user_id`, `moderator_user_id`...
    let pre = if who == "user" {
        String::new()
    } else {
        format!("{who}_")
    };
    let f = |k: &str| es(e, &format!("/{pre}user_{k}")).to_string();
    populate_user_vars(args, &f("id"), &f("login"), &f("name"), 1, false);
}

/// The event's `{who}_user_*` as `{prefix}Id`, `{prefix}Username`, `{prefix}DisplayName` (createdBy,
/// moderator...).
fn event_by(args: &mut Obj, e: &Value, who: &str, prefix: &str) {
    for (k, f) in [("Id", "id"), ("Username", "login"), ("DisplayName", "name")] {
        args.insert(format!("{prefix}{k}"), es(e, &format!("/{who}_user_{f}")).into());
    }
}

/// The moderator as Streamer.bot's `moderator.userName/login/id`.
fn event_moderator(args: &mut Obj, e: &Value) {
    for (k, f) in [("userName", "name"), ("login", "login"), ("id", "id")] {
        args.insert(format!("moderator.{k}"), es(e, &format!("/moderator_user_{f}")).into());
    }
}

/// "tier 1", "tier 2", "tier 3" or "prime".
fn tier_name(tier: &str, prime: bool) -> &'static str {
    match tier {
        _ if prime => "prime",
        "2000" => "tier 2",
        "3000" => "tier 3",
        _ => "tier 1",
    }
}

/// A Twitch money amount (`value` in minor units, `decimal_places`) as `{key}.value/.valueMinor/.currency`.
fn money(args: &mut Obj, key: &str, m: &Value) {
    let minor = m["value"].as_i64().unwrap_or(0);
    let places = m["decimal_places"].as_i64().unwrap_or(2) as i32;
    args.insert(format!("{key}.value"), (minor as f64 / 10f64.powi(places)).into());
    args.insert(format!("{key}.valueMinor"), minor.into());
    args.insert(format!("{key}.currency"), m["currency"].clone());
}

/// A charity campaign event as `charity.*`.
fn charity_args(args: &mut Obj, e: &Value) {
    for (k, f) in [
        ("id", "id"),
        ("campaignId", "campaign_id"),
        ("name", "charity_name"),
        ("description", "charity_description"),
        ("logo", "charity_logo"),
        ("website", "charity_website"),
        ("startedAt", "started_at"),
        ("stoppedAt", "stopped_at"),
    ] {
        if let Some(v) = e.get(f) {
            args.insert(format!("charity.{k}"), v.clone());
        }
    }
    for (k, f) in [
        ("currentAmount", "current_amount"),
        ("targetAmount", "target_amount"),
        ("amount", "amount"),
    ] {
        if e.get(f).is_some() {
            money(args, &format!("charity.{k}"), &e[f]);
        }
    }
}

/// A hype train (EventSub v2) as Streamer.bot's arguments.
fn hype_args(args: &mut Obj, e: &Value) {
    let (level, total, progress, goal) = (
        e["level"].as_u64().unwrap_or(1),
        e["total"].as_u64().unwrap_or(0),
        e["progress"].as_u64().unwrap_or(0),
        e["goal"].as_u64().unwrap_or(0),
    );
    let pct = if goal > 0 { progress as f64 / goal as f64 } else { 0.0 };
    let kind = es(e, "/type");
    for (k, v) in [
        ("id", e["id"].clone()),
        ("level", level.into()),
        ("total", total.into()),
        ("progress", progress.into()),
        ("goal", goal.into()),
        ("percent", format!("{}%", (pct * 100.0).round()).into()),
        ("percentDecimal", ((pct * 100.0).round() / 100.0).into()),
        ("startedAt", e["started_at"].clone()),
        ("trainType", kind.into()),
        ("isGoldenKappaTrain", (kind == "golden_kappa").into()),
        ("isTreasureTrain", (kind == "treasure").into()),
        ("isSharedTrain", e["is_shared_train"].as_bool().unwrap_or(false).into()),
        ("isInSharedChat", e["is_shared_train"].as_bool().unwrap_or(false).into()),
        ("isSharedChatHost", false.into()),
    ] {
        args.insert(k.into(), v);
    }
    for (k, f) in [
        ("expiresAt", "expires_at"),
        ("endedAt", "ended_at"),
        ("cooldownEndsAt", "cooldown_ends_at"),
    ] {
        if let Some(v) = e.get(f) {
            args.insert(k.into(), v.clone());
        }
    }
    if let (Some(a), Some(b)) = (e["started_at"].as_str(), e["expires_at"].as_str()) {
        if let (Some(a), Some(b)) = (crate::fmt::parse_iso(a), crate::fmt::parse_iso(b)) {
            args.insert("duration".into(), (b - a).into());
        }
    }
    for (k, f) in [
        ("allTimeHighLevel", "all_time_high_level"),
        ("allTimeHighTotal", "all_time_high_total"),
    ] {
        if let Some(v) = e.get(f) {
            args.insert(k.into(), v.clone());
        }
    }
    for c in e["top_contributions"].as_array().into_iter().flatten() {
        let t = format!("top.{}", c["type"].as_str().unwrap_or("other"));
        for (k, f) in [
            ("user", "user_name"),
            ("userName", "user_login"),
            ("userId", "user_id"),
            ("total", "total"),
        ] {
            args.insert(format!("{t}.{k}"), c[f].clone());
        }
    }
}

/// Count `n` subs on the sub counter; at the rollover it starts again and Sub Counter Rollover fires.
fn count_subs(engine: &Rc<Engine>, cfg: &Arc<watch::Sender<Config>>, broadcaster: &TwitchAccount, n: u64) {
    let rollover = cfg.borrow().twitch.sub_counter_rollover;
    let get = |c: &Config, k: &str| c.counters.get(k).and_then(Value::as_u64).unwrap_or(0);
    let mut hit = None;
    engine.change_values(|c| {
        let (mut count, mut times) = (get(c, "twitch:subCounter") + n, get(c, "twitch:subCounterRollovers"));
        if rollover > 0 && count >= rollover {
            count %= rollover;
            times += 1;
            hit = Some((count, times));
        }
        c.counters.insert("twitch:subCounter".into(), count.into());
        c.counters.insert("twitch:subCounterRollovers".into(), times.into());
    });
    if let Some((count, times)) = hit {
        let mut args = Obj::new();
        populate_broadcaster_vars(&mut args, broadcaster);
        args.insert("subCounter".into(), count.into());
        args.insert("rollover".into(), rollover.into());
        args.insert("rolloverCount".into(), times.into());
        go(
            engine,
            T_SUB_COUNTER_ROLLOVER,
            "Sub Counter Rollover",
            "Twitch/Subscriptions",
            "SubCounterRollover",
            &args,
        );
    }
}

/// What the event stream remembers between events: the hype train's level, gift bombs (for each
/// gift's subBombCount), the chat settings, title and game (for the Changed triggers and old*
/// arguments), the custom rewards' settings, recent messages (for Chat Message Deleted) and the
/// pyramid being built.
#[derive(Default)]
struct Seen {
    hype_level: u64,
    bombs: HashMap<String, u64>,
    settings: Option<Value>,
    title: String,
    game: (String, String),
    rewards: HashMap<String, Value>,
    /// The channel's primary brand colour (#RRGGBB).
    primary_color: String,
    /// The picture of the channel's points (each channel can name and draw its own).
    points_icon: String,
    /// When the channel's rewards were last asked for without a login (they change; not asked too often).
    rewards_asked: Option<std::time::Instant>,
    messages: std::collections::VecDeque<(String, String)>,
    pyramid: Pyramid,
    pyramids: HashMap<String, (u64, u64)>,
    raid: Option<Obj>,
    pending: HashMap<String, Bomb>,
    /// Twitch global badge pictures by "set/version".
    global_badges: HashMap<String, String>,
    /// Channel-specific badge pictures by "set/version" (takes precedence over `global_badges` locally).
    channel_badges: HashMap<String, String>,
    /// Broadcaster ID whose custom badges currently populate `channel_badges`.
    channel_badges_for: String,
    /// Their names ("Moderator", "1-Year Subscriber"), by "set/version".
    badge_titles: HashMap<String, String>,
    /// How many times the badges above changed.
    badge_changes: u64,
}

/// A gift bomb waiting for its gifts: trigger, arguments, how many, recipients so far.
type Bomb = (u32, Obj, u64, Vec<[Value; 3]>);

/// Fire a waiting gift bomb (if it's still waiting) with its recipients as `gift.recipient*#`.
fn gift_bomb(engine: &Rc<Engine>, id: &str) {
    let Some((code, mut args, _, who)) = SEEN.with_borrow_mut(|s| s.pending.remove(id)) else {
        return;
    };
    for (i, [name, login, uid]) in who.into_iter().enumerate() {
        args.insert(format!("gift.recipientUser{i}"), name);
        args.insert(format!("gift.recipientUserName{i}"), login);
        args.insert(format!("gift.recipientId{i}"), uid);
    }
    go(engine, code, "Gift Bomb", "Twitch/Subscriptions", "GiftBomb", &args);
}

/// A Helix chatter as one of Present Viewers' `users`: Streamer.bot's `id`, `userName` and `display`
/// (`login` too, as Streamerz said before). The chatters list doesn't say their roles.
fn present_viewer(u: &Value) -> Value {
    json!({"id": u["user_id"], "userName": u["user_login"], "login": u["user_login"], "display": u["user_name"]})
}

/// A Helix user as the raid triggers' raidUser* arguments.
fn raid_target(u: &Value) -> Obj {
    let pic = u["profile_image_url"].as_str().unwrap_or("");
    let mut a = Obj::new();
    for (k, v) in [
        ("raidUser", u["display_name"].clone()),
        ("raidUserName", u["login"].clone()),
        ("raidUserId", u["id"].clone()),
        ("raidUserProfileImageURL", pic.into()),
        ("raidUserProfileImageEscaped", commands::escape(pic).into()),
    ] {
        a.insert(k.into(), v);
    }
    a
}

#[derive(Default)]
struct Pyramid {
    owner: Who,
    word: String,
    at: usize,
    top: usize,
    falling: bool,
}

thread_local!(static SEEN: RefCell<Seen> = RefCell::default());

/// The channel's category (id, name), as the last channel update said.
pub fn current_game() -> (String, String) {
    SEEN.with_borrow(|s| s.game.clone())
}

/// A user's id, login and display name.
type Who = (String, String, String);

/// Pyramids: one user sends "X", "X X", "X X X"... then back down to "X" (at least 3 wide). Another
/// user's message in the middle breaks it. What happened, if anything: (success, owner, word, width).
fn pyramid(user: (&str, &str, &str), text: &str) -> Option<(bool, Who, String, usize)> {
    let words: Vec<&str> = text.split_whitespace().collect();
    let same = !words.is_empty() && words.iter().all(|w| *w == words[0]);
    SEEN.with_borrow_mut(|s| {
        let p = &mut s.pyramid;
        let mine = p.at > 0 && p.owner.0 == user.0;
        let mut out = None;
        if p.at > 0 && !mine {
            if p.top >= 2 {
                out = Some((false, p.owner.clone(), p.word.clone(), p.top));
            }
            *p = Pyramid::default();
        }
        let n = words.len();
        if p.at > 0 && same && words[0] == p.word {
            if !p.falling && n == p.at + 1 {
                p.at = n;
                p.top = n;
                return out;
            }
            if n + 1 == p.at && p.top >= 2 {
                p.falling = true;
                p.at = n;
                if n == 1 {
                    let done = (p.top >= 3).then(|| (true, p.owner.clone(), p.word.clone(), p.top));
                    *p = Pyramid::default();
                    return done.or(out);
                }
                return out;
            }
        }
        *p = Pyramid::default();
        if same && n == 1 {
            *p = Pyramid {
                owner: (user.0.into(), user.1.into(), user.2.into()),
                word: words[0].into(),
                at: 1,
                top: 1,
                falling: false,
            };
        }
        out
    })
}

/// Clears channel-specific Twitch badges when disconnecting or switching rooms, keeping globals.
fn clear_channel_badges() {
    SEEN.with_borrow_mut(|s| {
        if !s.channel_badges.is_empty() {
            s.badge_changes += 1;
        }
        s.channel_badges.clear();
        s.channel_badges_for.clear();
    });
}

/// Resets channel-specific badges whenever switching to a different Twitch channel ID.
fn prepare_channel_badges(channel_id: &str) {
    SEEN.with_borrow_mut(|s| {
        if s.channel_badges_for != channel_id {
            if !s.channel_badges.is_empty() {
                s.badge_changes += 1;
            }
            s.channel_badges.clear();
            s.channel_badges_for.clear();
            s.channel_badges_for.push_str(channel_id);
        }
    });
}

/// The badge sets (global, and the channel's when `channel_id` is given) from Twitch's public web API (the
/// one twitch.tv's own chat asks): no login needed, so a chat read anonymously has its badge pictures too.
pub async fn load_public_badges(channel_id: &str) {
    prepare_channel_badges(channel_id);
    if crate::memory_saver() {
        return;
    }
    let headers = [
        ("Client-Id".to_string(), "kimne78kx3ncx6brgo4mv6wki5h1ko".to_string()),
        ("Content-Type".to_string(), "application/json".to_string()),
    ];
    let fields = "imageURL(size: QUADRUPLE) setID title version";
    let mut queries = vec![(format!("{{ badges {{ {fields} }} }}"), "/data/badges", false)];
    if !channel_id.is_empty() && channel_id.bytes().all(|b| b.is_ascii_digit()) {
        queries.push((
            format!("{{ user(id: \"{channel_id}\") {{ broadcastBadges {{ {fields} }} }} }}"),
            "/data/user/broadcastBadges",
            true,
        ));
    }
    for (q, at, is_channel) in queries {
        let body = json!({ "query": q }).to_string();
        let Ok(r) = crate::http::read("POST", "https://gql.twitch.tv/gql", &headers, body.as_bytes()).await else {
            continue;
        };
        let Ok(v) = serde_json::from_slice::<Value>(&r.body) else {
            continue;
        };
        SEEN.with_borrow_mut(|s| {
            s.badge_changes += 1;
            let map = if is_channel {
                &mut s.channel_badges
            } else {
                &mut s.global_badges
            };
            for b in v.pointer(at).and_then(Value::as_array).into_iter().flatten() {
                let key = format!(
                    "{}/{}",
                    b["setID"].as_str().unwrap_or(""),
                    b["version"].as_str().unwrap_or("")
                );
                if let Some(url) = b["imageURL"].as_str().filter(|u| !u.is_empty()) {
                    map.insert(key.clone(), url.into());
                }
                if let Some(t) = b["title"].as_str().filter(|t| !t.is_empty()) {
                    s.badge_titles.insert(key, t.into());
                }
            }
        });
    }
}

/// A badge's picture by its "set/version", once the badge sets are read.
pub fn badge_url(key: &str) -> Option<String> {
    SEEN.with_borrow(|s| {
        s.channel_badges
            .get(key)
            .or_else(|| s.global_badges.get(key))
            .filter(|u| !u.is_empty())
            .cloned()
    })
}

/// A Twitch global badge's picture by its "set/version" (used for partner channels in Shared Chat).
pub fn global_badge_url(key: &str) -> Option<String> {
    SEEN.with_borrow(|s| s.global_badges.get(key).filter(|u| !u.is_empty()).cloned())
}

/// A badge's name ("1-Year Subscriber") by its "set/version", once the badge sets are read.
pub fn badge_title(key: &str) -> Option<String> {
    SEEN.with_borrow(|s| s.badge_titles.get(key).cloned())
}

/// How many times the badges' pictures and names changed: what was drawn with them is made again.
pub fn badge_changes() -> u64 {
    SEEN.with_borrow(|s| s.badge_changes)
}

/// What twitch.tv's viewer card shows of a user, read without a login: their profile banner (the
/// picture behind the card, which the Helix API doesn't have), picture and account age. From Twitch's
/// public web API, asked anonymously with its web client id, as twitch.tv does.
pub async fn public_profile(user_id: &str) -> Option<Value> {
    if !user_id.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let headers = [
        ("Client-Id".to_string(), "kimne78kx3ncx6brgo4mv6wki5h1ko".to_string()),
        ("Content-Type".to_string(), "application/json".to_string()),
    ];
    let q = json!({
        "query": format!("{{ user(id: \"{user_id}\") {{ bannerImageURL createdAt profileImageURL(width: 150) }} }}")
    });
    let r = crate::http::read("POST", "https://gql.twitch.tv/gql", &headers, q.to_string().as_bytes())
        .await
        .ok()?;
    let v: Value = serde_json::from_slice(&r.body).ok()?;
    Some(v["data"]["user"].clone()).filter(Value::is_object)
}

/// What the channel's owner is on Twitch: "partner", "affiliate" or "" (neither). Read at connect.
static CHANNEL_TYPE: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// What the channel's owner is on Twitch: `Some("partner")`, `Some("affiliate")`, `Some("")` (neither), or
/// `None` while it isn't read yet (before the first connect).
pub fn channel_type() -> Option<String> {
    CHANNEL_TYPE.lock().ok().and_then(|t| t.clone())
}

/// Whether the channel may run commercials (only affiliates and partners can); true when not known yet.
pub fn commercials_possible() -> bool {
    CHANNEL_TYPE
        .lock()
        .ok()
        .and_then(|t| t.clone())
        .is_none_or(|t| t == "partner" || t == "affiliate")
}

/// Whether the channel is a Twitch Partner (e.g. stream delay setting).
pub fn is_partner() -> bool {
    CHANNEL_TYPE
        .lock()
        .ok()
        .and_then(|t| t.clone())
        .is_some_and(|t| t == "partner")
}

/// How a custom reward is drawn in the chat.
pub struct RewardLook {
    pub title: String,
    pub cost: u64,
    pub image: String,
    pub color: String,
}

/// A custom reward's look by its id, once the channel's rewards are known.
pub fn reward_look(id: &str) -> Option<RewardLook> {
    SEEN.with_borrow(|s| {
        let r = s.rewards.get(id)?;
        let image = ["/image/url_4x", "/default_image/url_4x"]
            .iter()
            .find_map(|p| r.pointer(p).and_then(Value::as_str).filter(|u| !u.is_empty()));
        Some(RewardLook {
            title: r["title"].as_str().unwrap_or("").into(),
            cost: r["cost"].as_u64().unwrap_or(0),
            image: image.unwrap_or("").into(),
            color: r["background_color"].as_str().unwrap_or("").into(),
        })
    })
}

/// The picture of the channel's points, if known.
pub fn points_icon() -> String {
    SEEN.with_borrow(|s| s.points_icon.clone())
}

/// Sets the channel's primary brand colour.
pub fn set_channel_primary_color(hex: &str) {
    let clean = hex.trim().trim_start_matches('#');
    if clean.len() == 6 && clean.bytes().all(|b| b.is_ascii_hexdigit()) {
        SEEN.with_borrow_mut(|s| s.primary_color = format!("#{clean}"));
    }
}

/// The channel's rewards and its points' picture from Twitch's public web API (what twitch.tv's own
/// chat reads, no login needed): a moderator or a viewer sees a reward's name, price and picture
/// too. What the broadcaster's Helix list already gave is kept (it knows more).
pub async fn load_public_rewards(channel_id: &str) {
    if channel_id.is_empty() || !channel_id.bytes().all(|b| b.is_ascii_digit()) {
        return;
    }
    let headers = [
        ("Client-Id".to_string(), "kimne78kx3ncx6brgo4mv6wki5h1ko".to_string()),
        ("Content-Type".to_string(), "application/json".to_string()),
    ];
    let q = format!(
        "{{ user(id: \"{channel_id}\") {{ primaryColorHex }} channel(id: \"{channel_id}\") {{ communityPointsSettings {{ image {{ url }} customRewards {{ id title cost prompt backgroundColor isEnabled isUserInputRequired image {{ url }} defaultImage {{ url }} }} }} }} }}"
    );
    let body = json!({ "query": q }).to_string();
    SEEN.with_borrow_mut(|s| s.rewards_asked = Some(std::time::Instant::now()));
    let Ok(r) = crate::http::read("POST", "https://gql.twitch.tv/gql", &headers, body.as_bytes()).await else {
        return;
    };
    if let Ok(v) = serde_json::from_slice::<Value>(&r.body) {
        if let Some(col) = v["data"]["user"]["primaryColorHex"].as_str() {
            set_channel_primary_color(col);
        }
        absorb_public_rewards(&v["data"]["channel"]["communityPointsSettings"]);
    }
}

/// Takes what the public web API said of a channel's points (see `load_public_rewards`).
fn absorb_public_rewards(settings: &Value) {
    SEEN.with_borrow_mut(|s| {
        if let Some(u) = settings["image"]["url"].as_str() {
            s.points_icon = u.into();
        }
        for r in settings["customRewards"].as_array().into_iter().flatten() {
            let Some(id) = r["id"].as_str() else { continue };
            let pic = |k: &str| json!({ "url_4x": r[k]["url"] });
            s.rewards.entry(id.into()).or_insert_with(|| {
                json!({
                    "id": id,
                    "title": r["title"],
                    "cost": r["cost"],
                    "prompt": r["prompt"],
                    "background_color": r["backgroundColor"],
                    "is_enabled": r["isEnabled"],
                    "is_user_input_required": r["isUserInputRequired"],
                    "image": if r["image"].is_object() { pic("image") } else { Value::Null },
                    "default_image": if r["defaultImage"].is_object() { pic("defaultImage") } else { Value::Null },
                })
            });
        }
    });
    publish_rewards();
}

/// Asks for the channel's rewards again when a reward nobody knows shows up (at most once a minute).
fn reward_unknown(channel_id: String) {
    let due = SEEN.with_borrow(|s| s.rewards_asked.is_none_or(|t| t.elapsed() > Duration::from_secs(60)));
    if due && !channel_id.is_empty() {
        tokio::task::spawn_local(async move { load_public_rewards(&channel_id).await });
    }
}

thread_local! {
    /// The rewards Streamerz may change (Twitch lets an app change only those it made), once asked.
    static OURS: std::cell::RefCell<Option<std::collections::HashSet<String>>> = const { std::cell::RefCell::new(None) };
}

/// The channel's rewards as known, in Helix's shape.
pub fn rewards_known() -> Vec<Value> {
    SEEN.with_borrow(|s| s.rewards.values().cloned().collect())
}

/// Whether Streamerz may change the reward `id`; None until Twitch was asked.
pub fn reward_ours(id: &str) -> Option<bool> {
    OURS.with_borrow(|o| o.as_ref().map(|o| o.contains(id)))
}

/// Tests: the channel's rewards, and which of them are Streamerz's.
#[cfg(test)]
pub fn rewards_for_test(all: Vec<Value>, ours: &[&str]) {
    SEEN.with_borrow_mut(|s| {
        s.rewards.clear();
        for r in all {
            if let Some(id) = r["id"].as_str() {
                s.rewards.insert(id.into(), r.clone());
            }
        }
    });
    OURS.with_borrow_mut(|o| *o = Some(ours.iter().map(|id| id.to_string()).collect()));
}

/// Asks Twitch for the channel's rewards again, and which ones Streamerz may change.
pub async fn reload_rewards(engine: &Rc<Engine>) -> Result<(), String> {
    let Some(tw) = engine.twitch() else {
        return Err("Twitch isn't connected".into());
    };
    let b = vec![("broadcaster_id", "{broadcaster_id}")];
    let all = tw
        .helix("GET", "channel_points/custom_rewards", b.clone(), None, false, false)
        .await?;
    let mut mine = b;
    mine.push(("only_manageable_rewards", "true"));
    let ours = tw
        .helix("GET", "channel_points/custom_rewards", mine, None, false, false)
        .await?;
    sync_reward_list(&all);

    let ids = ours["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| r["id"].as_str().map(str::to_string))
        .collect();
    OURS.with_borrow_mut(|o| *o = Some(ids));
    publish_rewards();
    Ok(())
}

pub(crate) fn sync_reward_list(all: &Value) {
    let Some(rewards) = all["data"].as_array() else { return };
    SEEN.with_borrow_mut(|seen| {
        seen.rewards.clear();
        for reward in rewards {
            if let Some(id) = reward["id"].as_str() {
                seen.rewards.insert(id.into(), reward.clone());
            }
        }
    });
}

/// A reward Streamerz created or changed (Helix's shape): the editors offer it at once.
pub fn reward_saved(reward: &Value) {
    let Some(id) = reward["id"].as_str() else { return };
    OURS.with_borrow_mut(|o| {
        o.get_or_insert_with(Default::default).insert(id.to_string());
    });
    SEEN.with_borrow_mut(|s| drop(s.rewards.insert(id.into(), reward.clone())));
    publish_rewards();
}

/// A reward that was deleted.
pub fn reward_removed(id: &str) {
    SEEN.with_borrow_mut(|s| drop(s.rewards.remove(id)));
    publish_rewards();
}

/// Puts the channel's rewards (as known) where the editors offer them.
fn publish_rewards() {
    let list = SEEN.with_borrow(|s| {
        s.rewards
            .iter()
            .filter_map(|(id, r)| Some((id.clone(), r["title"].as_str()?.to_string())))
            .collect()
    });
    crate::catalog::set("twitch.rewards", list);
}

/// Remember what later events compare against (chat settings, title and game, the custom rewards).
pub fn twitch_chat_modes(settings: &Value) -> Option<crate::engine::ChatModes> {
    Some(crate::engine::ChatModes {
        emote_only: settings["emote_mode"].as_bool()?,
        slow_seconds: if settings["slow_mode"].as_bool()? {
            Some(
                settings["slow_mode_wait_time_seconds"]
                    .as_u64()
                    .or_else(|| settings["slow_mode_wait_time"].as_u64())
                    .unwrap_or(0),
            )
        } else {
            None
        },
        follower_minutes: if settings["follower_mode"].as_bool().unwrap_or(false) {
            Some(
                settings["follower_mode_duration_minutes"]
                    .as_u64()
                    .or_else(|| settings["follower_mode_duration"].as_u64())
                    .unwrap_or(0),
            )
        } else {
            None
        },
        subscriber_only: settings["subscriber_mode"].as_bool().unwrap_or(false),
        unique_chat: settings["unique_chat_mode"].as_bool().unwrap_or(false),
        delay_seconds: if settings["non_moderator_chat_delay"].as_bool().unwrap_or(false) {
            Some(settings["non_moderator_chat_delay_duration"].as_u64().unwrap_or(0))
        } else {
            None
        },
        shield_mode: false,
    })
}

async fn seed(engine: &Rc<Engine>) {
    let Some(tw) = engine.twitch() else { return };
    let b = vec![("broadcaster_id", "{broadcaster_id}")];
    let chan = channel_id(&engine.config());
    // The badge pictures first and without a login's help; Helix's below adds what it knows.
    load_public_badges(&chan).await;
    let moderates = crate::roles::get("twitch").0.moderates();
    let settings = if moderates {
        let with_mod = vec![
            ("broadcaster_id", "{broadcaster_id}"),
            ("moderator_id", "{moderator_id}"),
        ];
        match tw.helix("GET", "chat/settings", with_mod, None, false, true).await {
            Ok(v) => Ok(v),
            Err(_) => tw.helix("GET", "chat/settings", b.clone(), None, false, false).await,
        }
    } else {
        tw.helix("GET", "chat/settings", b.clone(), None, false, false).await
    };
    if let Ok(v) = &settings {
        if let Some(modes) = twitch_chat_modes(&v["data"][0]) {
            let has_delay = v["data"][0]["non_moderator_chat_delay"].as_bool().is_some();
            engine.update_twitch_chat_settings(modes, has_delay);
        }
    }
    if moderates {
        if let Ok(v) = tw
            .helix(
                "GET",
                "moderation/shield_mode",
                vec![
                    ("broadcaster_id", "{broadcaster_id}"),
                    ("moderator_id", "{moderator_id}"),
                ],
                None,
                false,
                true,
            )
            .await
        {
            if let Some(active) = v["data"][0]["is_active"].as_bool() {
                engine.set_twitch_shield_mode(active);
            }
        }
    }
    let channel = tw.helix("GET", "channels", b.clone(), None, false, false).await;
    let rewards = tw
        .helix("GET", "channel_points/custom_rewards", b.clone(), None, false, false)
        .await;
    // Affiliates and partners only can run commercials: the owner's account type says.
    let owner = chan.clone();
    if !owner.is_empty() {
        if let Ok(v) = tw
            .helix("GET", "users", vec![("id", owner.as_str())], None, false, false)
            .await
        {
            if let Ok(mut t) = CHANNEL_TYPE.lock() {
                *t = v["data"][0]["broadcaster_type"].as_str().map(String::from);
            }
        }
    }
    let (global, own) = if engine.memory_saver {
        (Err("Memory Saver".to_string()), Err("Memory Saver".to_string()))
    } else {
        (
            tw.helix("GET", "chat/badges/global", vec![], None, false, false).await,
            tw.helix("GET", "chat/badges", b, None, false, false).await,
        )
    };
    SEEN.with_borrow_mut(|s| {
        for (is_channel, sets) in [(false, global), (true, own)] {
            let Ok(sets) = sets else { continue };
            s.badge_changes += 1;
            let map = if is_channel {
                s.channel_badges_for.clone_from(&chan);
                &mut s.channel_badges
            } else {
                &mut s.global_badges
            };
            for set in sets["data"].as_array().into_iter().flatten() {
                for v in set["versions"].as_array().into_iter().flatten() {
                    // 72 px: sharp once shrunk, on any screen scale.
                    let url = v["image_url_4x"].as_str().or(v["image_url_1x"].as_str()).unwrap_or("");
                    let key = format!(
                        "{}/{}",
                        set["set_id"].as_str().unwrap_or(""),
                        v["id"].as_str().unwrap_or("")
                    );
                    if let Some(t) = v["title"].as_str().filter(|t| !t.is_empty()) {
                        s.badge_titles.insert(key.clone(), t.into());
                    }
                    map.insert(key, url.into());
                }
            }
        }
        if let Ok(v) = settings {
            s.settings = Some(v["data"][0].clone());
        }
        if let Ok(v) = channel {
            let c = &v["data"][0];
            s.title = c["title"].as_str().unwrap_or("").into();
            s.game = (
                c["game_id"].as_str().unwrap_or("").into(),
                c["game_name"].as_str().unwrap_or("").into(),
            );
        }
        if let Ok(v) = rewards {
            for r in v["data"].as_array().into_iter().flatten() {
                s.rewards.insert(r["id"].as_str().unwrap_or("").into(), r.clone());
            }
        }
    });
    publish_rewards();
    load_public_rewards(&chan).await;
}

/// While connected: viewer count (every minute), present viewers (every 5) and the next ad (every
/// minute, once 5 minutes before it), each only when an action uses its trigger and the stream is live.
async fn poll(engine: Rc<Engine>, broadcaster: TwitchAccount) {
    engine.set_chat_viewers("twitch", None);
    let mut tick = tokio::time::interval(Duration::from_secs(60));
    let (mut viewers, mut warned, mut n) = (None, String::new(), 0u64);
    loop {
        tick.tick().await;
        n += 1;
        let want = [T_VIEWER_COUNT_UPDATE, T_PRESENT_VIEWERS, T_UPCOMING_AD].map(|t| engine.uses_trigger(t));
        let Some(tw) = engine
            .twitch()
            .filter(|_| want.iter().any(|w| *w) || engine.viewers_wanted())
        else {
            continue;
        };
        let id = broadcaster.user_id.as_str();
        let Ok(s) = tw
            .helix("GET", "streams", vec![("user_id", id)], None, false, false)
            .await
        else {
            engine.set_chat_viewers("twitch", None);
            continue;
        };
        let live = s["data"][0]["type"] == "live";
        engine.set_chat_viewers("twitch", live_viewers(&s));
        let mut args = Obj::new();
        populate_broadcaster_vars(&mut args, &broadcaster);
        if want[0] && live {
            let count = live_viewers(&s).unwrap_or(0);
            if viewers != Some(count) {
                viewers = Some(count);
                let mut a = args.clone();
                a.insert("viewerCount".into(), count.into());
                go(
                    &engine,
                    T_VIEWER_COUNT_UPDATE,
                    "Viewer Count Update",
                    "Twitch/General",
                    "ViewerCountUpdate",
                    &a,
                );
            }
        }
        if want[1] && live && n % 5 == 1 {
            // Asked as who's logged in: on someone else's channel, its moderator, not its owner.
            let q = vec![
                ("broadcaster_id", id),
                ("moderator_id", "{moderator_id}"),
                ("first", "1000"),
            ];
            if let Ok(c) = tw.helix("GET", "chat/chatters", q, None, false, false).await {
                let users: Vec<Value> = c["data"].as_array().into_iter().flatten().map(present_viewer).collect();
                let mut a = args.clone();
                a.insert("users".into(), users.into());
                a.insert("isLive".into(), live.into());
                a.insert("isTest".into(), false.into());
                go(
                    &engine,
                    T_PRESENT_VIEWERS,
                    "Present Viewers",
                    "Twitch/General",
                    "PresentViewers",
                    &a,
                );
            }
        }
        if want[2] && live {
            if let Ok(ad) = tw
                .helix("GET", "channels/ads", vec![("broadcaster_id", id)], None, false, false)
                .await
            {
                let d = &ad["data"][0];
                let next = d["next_ad_at"].as_str().unwrap_or("");
                let at = crate::fmt::parse_iso(next).unwrap_or(0);
                let left = (at - crate::fmt::now_secs() as i64) / 60;
                if !next.is_empty() && (0..=5).contains(&left) && warned != next {
                    warned = next.to_string();
                    let mut a = args.clone();
                    a.insert("minutes".into(), left.into());
                    a.insert("nextAdAt".into(), next.into());
                    a.insert("snoozesLeft".into(), d["snooze_count"].clone());
                    a.insert("adLength".into(), d["duration"].clone());
                    go(&engine, T_UPCOMING_AD, "Upcoming Ad", "Twitch/Ads", "UpcomingAd", &a);
                }
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    #[test]
    fn full_reward_list_removes_deleted_rewards() {
        use super::*;
        rewards_for_test(vec![json!({"id": "a"}), json!({"id": "b"})], &[]);
        sync_reward_list(&json!({"data": [{"id": "a"}]}));
        assert_eq!(rewards_known(), vec![json!({"id": "a"})]);
        sync_reward_list(&json!({"data": null}));
        assert_eq!(rewards_known(), vec![json!({"id": "a"})]);
    }

    #[test]
    fn malformed_unicode_color_does_not_panic() {
        assert_eq!(super::parse_hex_color("aé123"), (255, 255, 255));
    }

    #[test]
    fn twitch_errors_read_as_plain_words() {
        let owner = r#"Helix GET predictions failed: HTTP 401 {"error":"Unauthorized","status":401,"message":"The ID in broadcaster_id must match the user ID found in the request's OAuth token."}"#;
        assert_eq!(plain_error(owner), crate::i18n::tr("twitch.error.owner_only"));
        assert_eq!(
            plain_error(r#"Helix GET x failed: HTTP 401 {"message":"Invalid OAuth token"}"#),
            crate::i18n::tr("twitch.error.login")
        );
        assert_eq!(
            plain_error("Helix GET x failed: HTTP 503 "),
            crate::i18n::tr("twitch.error.down")
        );
        assert_eq!(
            plain_error(r#"Helix POST x failed: HTTP 400 {"message":"Bad title"}"#),
            "Bad title"
        );
        assert_eq!(plain_error("timed out"), "timed out");
    }

    #[test]
    fn chat_modes_read_helix_and_eventsub_settings() {
        use super::*;
        let initial = json!({
            "broadcaster_id": "713936733",
            "emote_mode": true,
            "follower_mode": true,
            "follower_mode_duration": 10,
            "moderator_id": "713936733",
            "non_moderator_chat_delay": true,
            "non_moderator_chat_delay_duration": 4,
            "slow_mode": true,
            "slow_mode_wait_time": 30,
            "subscriber_mode": true,
            "unique_chat_mode": true
        });
        let update = json!({
            "broadcaster_user_id": "713936733",
            "broadcaster_user_login": "streamer",
            "broadcaster_user_name": "Streamer",
            "emote_mode": false,
            "follower_mode": true,
            "follower_mode_duration_minutes": 60,
            "slow_mode": true,
            "slow_mode_wait_time_seconds": 10,
            "subscriber_mode": false,
            "unique_chat_mode": true
        });
        assert_eq!(
            twitch_chat_modes(&initial),
            Some(crate::engine::ChatModes {
                emote_only: true,
                slow_seconds: Some(30),
                follower_minutes: Some(10),
                subscriber_only: true,
                unique_chat: true,
                delay_seconds: Some(4),
                shield_mode: false,
            })
        );
        assert_eq!(
            twitch_chat_modes(&update),
            Some(crate::engine::ChatModes {
                emote_only: false,
                slow_seconds: Some(10),
                follower_minutes: Some(60),
                subscriber_only: false,
                unique_chat: true,
                delay_seconds: None,
                shield_mode: false,
            })
        );
        assert_eq!(twitch_chat_modes(&json!({})), None);

        // Shield Mode begin/end and EventSub chat_settings.update preserve each other and chat delay.
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(json!({"actions": []}));
            let cfg = engine.cfg_tx();
            let b = TwitchAccount {
                user_id: "713936733".into(),
                login: "streamer".into(),
                ..Default::default()
            };
            engine.update_twitch_chat_settings(twitch_chat_modes(&initial).unwrap(), true);
            handle_notification(
                &engine,
                &b,
                cfg,
                "channel.shield_mode.begin",
                &json!({
                    "broadcaster_user_id": "713936733",
                    "moderator_user_id": "713936733",
                    "started_at": "2026-12-07T18:00:00Z"
                }),
            );
            assert!(engine.chat_modes()[0].unwrap().shield_mode);
            assert_eq!(engine.chat_modes()[0].unwrap().delay_seconds, Some(4));

            // EventSub chat_settings.update omits non_moderator_chat_delay and shield_mode: both stay intact.
            handle_notification(&engine, &b, cfg, "channel.chat_settings.update", &update);
            let m = engine.chat_modes()[0].unwrap();
            assert!(!m.emote_only);
            assert_eq!(m.slow_seconds, Some(10));
            assert_eq!(m.follower_minutes, Some(60));
            assert!(!m.subscriber_only);
            assert!(m.unique_chat);
            assert_eq!(m.delay_seconds, Some(4));
            assert!(m.shield_mode);

            handle_notification(
                &engine,
                &b,
                cfg,
                "channel.shield_mode.end",
                &json!({
                    "broadcaster_user_id": "713936733",
                    "moderator_user_id": "713936733",
                    "ended_at": "2026-12-07T18:05:00Z"
                }),
            );
            assert!(!engine.chat_modes()[0].unwrap().shield_mode);
            assert_eq!(engine.chat_modes()[0].unwrap().follower_minutes, Some(60));
        });
    }

    #[test]
    fn an_ad_break_tells_the_overlays() {
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        use super::*;
        use crate::engine::tests::{engine, run};
        let e = engine(json!({"actions": []}));
        let cfg = Arc::new(watch::channel(Config::default()).0);
        let b = TwitchAccount {
            user_id: "1".into(),
            login: "me".into(),
            ..Default::default()
        };
        run(async move {
            let ad = json!({"duration_seconds": 90, "is_automatic": true, "started_at": "2026-01-01T00:00:00Z"});
            handle_notification(&e, &b, &cfg, "channel.ad_break.begin", &ad);
            let v = e.overlay_value("ad").unwrap();
            assert_eq!(
                (v["running"].clone(), v["duration"].clone(), v["startedAt"].clone()),
                (json!(true), json!(90), json!("2026-01-01T00:00:00Z"))
            );
            assert!(v["endsAt"].as_u64().unwrap() > crate::templates::clock::now_ms() + 80_000);
        });
    }

    #[test]
    fn a_message_with_a_null_reply_is_not_a_reply() {
        use super::*;
        assert!(reply_of(&json!({"message_id": "m", "reply": null})).is_none());
        assert!(reply_of(&json!({"message_id": "m"})).is_none());
        let r = reply_of(&json!({"reply": {"parent_message_id": "p", "parent_user_login": "ann"}})).unwrap();
        assert_eq!((r.msg_id.as_str(), r.user_login.as_str()), ("p", "ann"));
    }

    #[test]
    fn two_refreshes_at_once_keep_the_login() {
        use super::*;
        use std::cell::Cell;
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        tokio::task::LocalSet::new().block_on(&rt, async {
            let mut c = Config::default();
            c.twitch.broadcaster = Some(TwitchAccount {
                user_id: "10".into(),
                token: TwitchToken {
                    access_token: "old".into(),
                    refresh_token: "r0".into(),
                    expires_at: 1,
                    ..Default::default()
                },
                ..Default::default()
            });
            let cfg = Arc::new(watch::channel(c).0);
            let e = Engine::new(cfg.clone(), |_| {});
            // Twitch's rule: a refresh token works once.
            let used = Rc::new(Cell::new(0u32));
            let ask = |u: Rc<Cell<u32>>| {
                move |rt: String| {
                    let u = u.clone();
                    async move {
                        tokio::task::yield_now().await;
                        if rt != format!("r{}", u.get()) {
                            return Err("Refresh token failed: HTTP 400 Invalid refresh token".to_string());
                        }
                        u.set(u.get() + 1);
                        Ok(TokenResp {
                            access_token: "new".into(),
                            refresh_token: format!("r{}", u.get()),
                            expires_in: 3600,
                            scope: vec![],
                            token_type: "bearer".into(),
                        })
                    }
                }
            };
            tokio::join!(
                refresh_with(&e, &cfg, false, &[false, true], ask(used.clone())),
                refresh_with(&e, &cfg, false, &[false, true], ask(used.clone()))
            );
            let t = cfg.borrow().twitch.broadcaster.clone().unwrap().token;
            assert_eq!((t.access_token.as_str(), t.refresh_token.as_str()), ("new", "r1"));
            assert_eq!(used.get(), 1, "the second one found it fresh and left it alone");
        });
    }

    #[test]
    fn another_channel_is_read_by_id_once_known() {
        use super::*;
        let mut c = Config::default();
        c.twitch.broadcaster = Some(TwitchAccount {
            user_id: "10".into(),
            login: "me".into(),
            ..Default::default()
        });
        assert!(!other_channel(&c) && channel_id(&c) == "10");
        c.twitch.channel = "Me".into();
        assert!(!other_channel(&c), "your own name is your own channel");
        c.twitch.channel = "someone".into();
        c.twitch.channel_id = "20".into();
        assert!(other_channel(&c) && channel_id(&c) == "20");
    }

    #[test]
    fn recent_messages_of_one_word_have_no_colon() {
        let one = "@display-name=Ana;user-id=7;tmi-sent-ts=1793151375247 :ana!ana@ana.tmi.twitch.tv PRIVMSG #pedro opa";
        assert_eq!(parse_irc_recent_message(one, "1").unwrap().text, "opa");
        let many = "@display-name=Ana;user-id=7 :ana!ana@ana.tmi.twitch.tv PRIVMSG #pedro :two words";
        assert_eq!(parse_irc_recent_message(many, "1").unwrap().text, "two words");
        let gone = "@display-name=Ana;rm-deleted=1 :ana!ana@ana.tmi.twitch.tv PRIVMSG #pedro :bye";
        assert!(parse_irc_recent_message(gone, "1").is_none());
    }
    use super::*;

    #[test]
    fn events_fire_once_with_their_variables() {
        use crate::engine::tests::{action, engine, log, run};
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let watch: &[(u32, &str)] = &[
            (T_SUB, "%tier% %isMultiMonth%"),
            (T_SHARED_CHAT_SUB, "%sourceBroadcasterUsername%"),
            (T_SHARED_CHAT_USER_BANNED, "%userId% %reason%"),
            (T_CHAT_MODE_EMOTE_ON, "%emoteMode%"),
            (T_CHAT_MODE_SLOW_ON, "%slowModeWaitTime%"),
            (T_CHAT_MODE_SLOW_CHANGED, "%slowModeWaitTime%"),
            (
                T_PYRAMID_SUCCESS,
                "%pyramidWidth% %pyramidEmote% %user% %totalPyramids%",
            ),
            (T_PYRAMID_BROKEN, "%pyramidOwnerUsername% %userName%"),
            (T_HYPE_TRAIN_LEVEL_UP, "%prevLevel% %level% %percent% %top.bits.user%"),
            (T_BLOCKED_TERMS_ADDED, "%termCount% %term.[0]%"),
            (T_USER_BANNED, "%createdByUsername%"),
            (T_STREAM_UPDATE, "%oldStatus%>%status% %statusUpdate% %gameUpdate%"),
            (T_SUB_COUNTER_ROLLOVER, "%subCounter% %rollover% %rolloverCount%"),
            (T_GIFT_BOMB, "%gifts% %gift.recipientUser0% %gift.recipientUser1%"),
            (T_GIFT_SUB, "%recipientUser% %subBombCount% %fromGiftBomb%"),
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
        let mut c = Config::default();
        c.twitch.sub_counter_rollover = 2;
        let cfg = Arc::new(watch::channel(c).0);
        let b = TwitchAccount {
            user_id: "1".into(),
            login: "me".into(),
            ..Default::default()
        };
        let out = run(async move {
            let go = |kind: &str, v: Value| handle_notification(&e, &b, &cfg, kind, &v);
            let note = |t: &str, d: Value| json!({"notice_type": t, "chatter_user_id": "5", "chatter_user_login": "ann", t: d});
            go(
                "channel.chat.notification",
                note("sub", json!({"sub_tier": "2000", "duration_months": 3})),
            );
            let mut shared = note("shared_chat_sub", json!({"sub_tier": "1000"}));
            shared["source_broadcaster_user_login"] = "other".into();
            go("channel.chat.notification", shared);
            go(
                "channel.chat.notification",
                note("resub", json!({"sub_tier": "1000", "cumulative_months": 4})),
            );
            let settings =
                |slow: u64| json!({"emote_mode": true, "slow_mode": slow > 0, "slow_mode_wait_time_seconds": slow});
            go(
                "channel.chat.notification",
                note("community_sub_gift", json!({"id": "b1", "total": 2})),
            );
            for r in ["R1", "R2"] {
                let gift = json!({"recipient_user_name": r, "community_gift_id": "b1"});
                go("channel.chat.notification", note("sub_gift", gift));
            }
            go("channel.chat_settings.update", settings(0));
            go("channel.chat_settings.update", settings(30));
            go("channel.chat_settings.update", settings(60));
            go("channel.chat_settings.update", settings(60));
            let say = |id: &str, text: &str| {
                json!({"chatter_user_id": id, "chatter_user_login": format!("u{id}"), "chatter_user_name": id,
                    "message_id": "m", "message": {"text": text}})
            };
            for t in ["Kappa", "Kappa Kappa", "Kappa Kappa Kappa", "Kappa Kappa", "Kappa"] {
                go("channel.chat.message", say("7", t));
            }
            go("channel.chat.message", say("7", "LUL"));
            go("channel.chat.message", say("7", "LUL LUL"));
            go("channel.chat.message", say("8", "nope"));
            let train = |level: u64| {
                json!({"level": level, "progress": 40, "goal": 100, "type": "regular",
                    "top_contributions": [{"type": "bits", "user_name": "Bitsy", "user_login": "bitsy", "user_id": "9", "total": 500}]})
            };
            go("channel.hype_train.begin", train(1));
            go("channel.hype_train.progress", train(1));
            go("channel.hype_train.progress", train(2));
            go(
                "automod.terms.update",
                json!({"action": "add_blocked", "terms": ["badword"], "moderator_user_login": "mod"}),
            );
            go(
                "channel.ban",
                json!({"user_id": "4", "is_permanent": true, "moderator_user_login": "boss"}),
            );
            go(
                "channel.moderate",
                json!({"action": "shared_chat_ban", "source_broadcaster_user_id": "2",
                    "shared_chat_ban": {"user_id": "6", "user_login": "sam", "reason": "spam"}}),
            );
            SEEN.with_borrow_mut(|s| s.title = "old".into());
            go("channel.update", json!({"title": "new", "category_id": ""}));
            tokio::time::sleep(Duration::from_millis(100)).await;
        });
        let want = [
            "T 103 tier 2 True",
            "T 486 other",
            "T 451 True",
            "T 456 30",
            "T 458 30",
            "T 458 60",
            "T 162 3 Kappa 7 1",
            "T 163 u7 u8",
            "T 110 1 2 40% Bitsy",
            "T 465 1 badword",
            "T 137 boss",
            "T 490 6 spam",
            "T 118 old>new True False",
            "T 121 0 2 1",
            "T 121 0 2 2",
            "T 106 2 R1 R2",
            "T 105 R1 2 True",
            "T 105 R2 2 True",
        ];
        for w in want {
            assert_eq!(out.iter().filter(|x| *x == w).count(), 1, "{w} once: {out:?}");
        }
        assert_eq!(out.len(), want.len(), "nothing else: {out:?}");
    }

    #[test]
    fn refresh_timing() {
        let t = |rt: &str, exp: u64| TwitchToken {
            refresh_token: rt.into(),
            expires_at: exp,
            ..Default::default()
        };
        assert!(!needs_refresh(&t("", 0), 1000));
        assert!(needs_refresh(&t("r", 0), 1000));
        assert!(!needs_refresh(&t("r", 2000), 1000));
        assert!(needs_refresh(&t("r", 1200), 1000));
    }

    #[test]
    fn parse_colors() {
        assert_eq!(parse_hex_color("#FF8000"), (255, 128, 0));
        // A sign isn't a digit, and one bad pair spoils only itself.
        assert_eq!(parse_hex_color("+F+F+F"), (255, 255, 255));
        assert_eq!(parse_hex_color("#GG0011"), (255, 0, 17));
        assert_eq!(parse_hex_color("1E90FF"), (30, 144, 255));
        assert_eq!(parse_hex_color(""), (255, 255, 255));
    }

    #[test]
    fn parse_roles() {
        let broadcaster = json!([{"set_id": "broadcaster", "id": "1"}]);
        assert_eq!(parse_badges(broadcaster.as_array().unwrap(), true), (4, false));

        let mod_sub = json!([{"set_id": "moderator", "id": "1"}, {"set_id": "subscriber", "id": "1"}]);
        assert_eq!(parse_badges(mod_sub.as_array().unwrap(), false), (3, true));

        let vip = json!([{"set_id": "vip", "id": "1"}]);
        assert_eq!(parse_badges(vip.as_array().unwrap(), false), (2, false));

        let viewer = json!([]);
        assert_eq!(parse_badges(viewer.as_array().unwrap(), false), (1, false));
    }

    #[test]
    fn populate_vars() {
        let b = TwitchAccount {
            user_id: "123".into(),
            login: "alice".into(),
            display_name: "Alice".into(),
            token: TwitchToken::default(),
        };
        let mut args = Obj::new();
        populate_broadcaster_vars(&mut args, &b);
        populate_user_vars(&mut args, "456", "bob", "Bob", 3, true);
        assert_eq!(
            serde_json::to_string(&args).unwrap(),
            concat!(
                r#"{"broadcastUser":"Alice","broadcastUserName":"alice","broadcastUserId":"123","#,
                r#""broadcastIsAffiliate":false,"broadcastIsPartner":false,"user":"Bob","userName":"bob","#,
                r#""userId":"456","userType":"twitch","isSubscribed":true,"isModerator":true,"isVip":false,"#,
                r#""badges":[],"badgeCount":0}"#,
            )
        );

        populate_chat_vars(
            &mut args,
            &ChatContext {
                text: "hello world",
                msg_id: "msg-1",
                bits: 100,
                role: 3,
                color: "#FF0000",
                ..Default::default()
            },
        );
        assert_eq!(args["message"], "hello world");
        assert_eq!(args["msgId"], "msg-1");
        assert_eq!(args["bits"], 100);
        assert_eq!(args["colorR"], 255);
        assert_eq!(args["colorG"], 0);
        assert_eq!(args["colorB"], 0);
        assert_eq!(args["input0"], "hello");
        assert_eq!(args["input1"], "world");
    }

    #[test]
    fn whisper_and_bot_whisper_notifications() {
        let mut cfg_data = Config::default();
        cfg_data.twitch.bot = Some(TwitchAccount {
            user_id: "999".into(),
            login: "botuser".into(),
            display_name: "BotUser".into(),
            ..Default::default()
        });
        let (tx, _rx) = watch::channel(cfg_data);
        let cfg = Arc::new(tx);
        let engine = Engine::new(cfg.clone(), |_| {});

        let broadcaster = TwitchAccount {
            user_id: "123".into(),
            login: "streamer".into(),
            display_name: "Streamer".into(),
            ..Default::default()
        };

        // Whisper to broadcaster
        let event = json!({
            "from_user_id": "456",
            "from_user_login": "chatter",
            "from_user_name": "Chatter",
            "to_user_id": "123",
            "whisper": { "text": "hello broadcaster" }
        });
        handle_notification(&engine, &broadcaster, &cfg, "user.whisper.message", &event);

        // Bot whisper to bot
        let bot_event = json!({
            "from_user_id": "456",
            "from_user_login": "chatter",
            "from_user_name": "Chatter",
            "to_user_id": "999",
            "whisper": { "text": "hello bot" }
        });
        handle_notification(&engine, &broadcaster, &cfg, "user.whisper.message", &bot_event);
    }

    #[test]
    fn raid_send_notification() {
        use crate::engine::tests::{action, engine, log, run};
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut a = action("a", "a", json!([log("T send %raidUserName% %viewers%")]));
        a["triggers"] = json!([{"id": "t", "type": T_RAID_SEND, "enabled": true}]);
        let e = engine(json!({ "actions": [a] }));
        let cfg = Arc::new(watch::channel(Config::default()).0);
        let b = TwitchAccount {
            user_id: "123".into(),
            ..Default::default()
        };
        let out = run(async move {
            let raid = |from: &str| {
                json!({"from_broadcaster_user_id": from, "to_broadcaster_user_id": "789",
                    "to_broadcaster_user_login": "target", "viewers": 42})
            };
            // Outgoing: Raid Send. Incoming ones come as chat notifications, so this one does nothing.
            handle_notification(&e, &b, &cfg, "channel.raid", &raid("123"));
            handle_notification(&e, &b, &cfg, "channel.raid", &raid("456"));
            tokio::time::sleep(Duration::from_millis(100)).await;
        });
        assert_eq!(out, ["T send target 42"]);
    }

    /// A reward trigger may name its reward (by name or id): only that one starts it.
    #[test]
    fn a_reward_trigger_can_name_its_reward() {
        use crate::engine::tests::{action, engine, log, run};
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::catalog::set(
            "twitch.rewards",
            vec![("r-1".into(), "Hydrate".into()), ("r-2".into(), "LED color".into())],
        );
        let mk = |id: &str, who: &str| {
            let mut a = action(id, id, json!([log(&format!("T ran {who}"))]));
            a["triggers"] = json!([{"id": id, "type": T_REWARD_REDEMPTION, "enabled": true, "rewardId": who}]);
            a
        };
        let e = engine(json!({"actions": [mk("any", ""), mk("by_name", "hydrate"), mk("by_id", "r-2")]}));
        let cfg = Arc::new(watch::channel(Config::default()).0);
        let b = TwitchAccount {
            user_id: "1".into(),
            ..Default::default()
        };
        let out = run(async move {
            let redeem = |rid: &str, title: &str| {
                json!({"id": "x", "user_id": "9", "user_login": "bo", "user_name": "Bo", "user_input": "",
                    "status": "unfulfilled", "reward": {"id": rid, "title": title, "cost": 100, "prompt": ""}})
            };
            handle_notification(
                &e,
                &b,
                &cfg,
                "channel.channel_points_custom_reward_redemption.add",
                &redeem("r-1", "Hydrate"),
            );
            tokio::time::sleep(Duration::from_millis(100)).await;
        });
        let mut out = out;
        out.sort();
        assert_eq!(out, ["T ran ", "T ran hydrate"]);
    }

    #[test]
    fn a_reward_is_known_from_the_public_list() {
        absorb_public_rewards(&json!({
            "image": {"url": "https://x/points.png"},
            "customRewards": [
                {"id": "r9", "title": "Hydrate", "cost": 500, "backgroundColor": "#112233", "image": null,
                 "defaultImage": {"url": "https://x/default.png"}},
                {"id": "r8", "title": "Mine", "cost": 7, "backgroundColor": "#FFFFFF",
                 "image": {"url": "https://x/mine.png"}, "defaultImage": {"url": "https://x/default.png"}}
            ]
        }));
        let r = reward_look("r9").expect("known");
        assert_eq!(
            (r.title.as_str(), r.cost, r.color.as_str()),
            ("Hydrate", 500, "#112233")
        );
        assert_eq!(r.image, "https://x/default.png");
        assert_eq!(reward_look("r8").unwrap().image, "https://x/mine.png");
        assert_eq!(points_icon(), "https://x/points.png");
        assert!(reward_look("nope").is_none());
        // What the broadcaster's own list said stays.
        SEEN.with_borrow_mut(|s| {
            s.rewards.insert("r7".into(), json!({"title": "Own", "cost": 1}));
        });
        absorb_public_rewards(&json!({"customRewards": [{"id": "r7", "title": "Public", "cost": 2}]}));
        assert_eq!(reward_look("r7").unwrap().title, "Own");
        set_channel_primary_color("FFB4CB");
        assert_eq!(SEEN.with_borrow(|s| s.primary_color.clone()), "#FFB4CB");
    }

    #[test]
    fn reward_redemption_notifications() {
        // A redemption is counted and saved: it needs the runtime.
        crate::engine::tests::run(async {
            let (tx, _rx) = watch::channel(Config::default());
            let cfg = Arc::new(tx);
            let engine = Engine::new(cfg.clone(), |_| {});

            let broadcaster = TwitchAccount {
                user_id: "123".into(),
                login: "streamer".into(),
                display_name: "Streamer".into(),
                ..Default::default()
            };

            let redemption = json!({
                "id": "red-1",
                "user_id": "456",
                "user_login": "viewer",
                "user_name": "Viewer",
                "user_input": "hydrate!",
                "status": "unfulfilled",
                "reward": {
                    "id": "rew-1",
                    "title": "Drink Water",
                    "cost": 500,
                    "prompt": "Stay hydrated"
                }
            });
            handle_notification(
                &engine,
                &broadcaster,
                &cfg,
                "channel.channel_points_custom_reward_redemption.add",
                &redemption,
            );

            let updated = json!({
                "id": "red-1",
                "user_id": "456",
                "user_login": "viewer",
                "user_name": "Viewer",
                "user_input": "hydrate!",
                "status": "fulfilled",
                "reward": {
                    "id": "rew-1",
                    "title": "Drink Water",
                    "cost": 500,
                    "prompt": "Stay hydrated"
                }
            });
            handle_notification(
                &engine,
                &broadcaster,
                &cfg,
                "channel.channel_points_custom_reward_redemption.update",
                &updated,
            );
        });
    }

    #[test]
    fn poll_and_prediction_notifications() {
        let (tx, _rx) = watch::channel(Config::default());
        let cfg = Arc::new(tx);
        let engine = Engine::new(cfg.clone(), |_| {});

        let broadcaster = TwitchAccount {
            user_id: "123".into(),
            login: "streamer".into(),
            display_name: "Streamer".into(),
            ..Default::default()
        };

        let poll = json!({
            "id": "poll-1",
            "title": "Favorite language?",
            "choices": [{"id": "c1", "title": "Rust", "votes": 10}, {"id": "c2", "title": "Other", "votes": 2}],
            "status": "completed"
        });
        handle_notification(&engine, &broadcaster, &cfg, "channel.poll.begin", &poll);
        handle_notification(&engine, &broadcaster, &cfg, "channel.poll.end", &poll);

        let pred = json!({
            "id": "pred-1",
            "title": "Will we win?",
            "winning_outcome_id": "o1",
            "outcomes": [{"id": "o1", "title": "Yes", "users": 5, "channel_points": 100}],
            "status": "resolved"
        });
        handle_notification(&engine, &broadcaster, &cfg, "channel.prediction.begin", &pred);
        handle_notification(&engine, &broadcaster, &cfg, "channel.prediction.end", &pred);
    }

    /// A viewer isn't told of timeouts by Twitch's events, but the chat's own line says it: it makes the
    /// same trigger, with how long.
    #[test]
    fn a_timeout_heard_in_the_chat_fires_the_trigger() {
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let lines = crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(json!({"actions": [{
                "id": "a1", "name": "timeouts", "enabled": true, "queue": "00000000-0000-0000-0000-000000000000",
                "triggers": [{"type": 136, "enabled": true}, {"type": 137, "enabled": true}],
                "subActions": [crate::engine::tests::log("T %user% %isPermanent% %duration%")]
            }]}));
            let cfg = Arc::new(watch::channel(Config::default()).0);
            let channel = TwitchAccount {
                user_id: "7".into(),
                login: "chan".into(),
                ..Default::default()
            };
            for raw in [
                "@ban-duration=600;target-user-id=9 :tmi.twitch.tv CLEARCHAT #chan :bob",
                "@target-user-id=10 :tmi.twitch.tv CLEARCHAT #chan :eve",
            ] {
                let m = crate::irc::parse(raw).unwrap();
                let e = crate::irc::ban_event(&m, &channel.user_id, 1_800_000_000).unwrap();
                handle_notification(&engine, &channel, &cfg, "channel.ban", &e);
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        });
        assert_eq!(lines, ["T bob False 600", "T eve True %duration%"], "{lines:?}");
    }

    #[test]
    fn a_raid_start_says_how_many_go_along() {
        assert_eq!(
            live_viewers(&json!({"data": [{"type": "live", "viewer_count": 42}]})),
            Some(42)
        );
        assert_eq!(live_viewers(&json!({"data": []})), None);
    }

    #[test]
    fn an_unban_and_a_timeout_s_end_fire_their_own_trigger() {
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let lines = crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(json!({"actions": [{
                "id": "a1", "name": "unbans", "enabled": true, "queue": "00000000-0000-0000-0000-000000000000",
                "triggers": [{"type": T_USER_UNBANNED, "enabled": true}, {"type": T_USER_UNTIMED_OUT, "enabled": true}],
                "subActions": [crate::engine::tests::log("T %triggerName% %user% %createdByUsername%")]
            }]}));
            let cfg = Arc::new(watch::channel(Config::default()).0);
            let b = TwitchAccount {
                user_id: "7".into(),
                login: "chan".into(),
                ..Default::default()
            };
            let moderate = |action: &str, login: &str| {
                json!({"broadcaster_user_id": "7", "moderator_user_login": "mod", "action": action,
                    action: {"user_id": "4", "user_login": login, "user_name": login}})
            };
            MODERATE_ON.set(true);
            handle_notification(&engine, &b, &cfg, "channel.moderate", &moderate("untimeout", "ana"));
            handle_notification(&engine, &b, &cfg, "channel.moderate", &moderate("unban", "bia"));
            // With channel.moderate, channel.unban fires nothing more.
            let unban = json!({"user_id": "4", "user_login": "bia", "moderator_user_login": "mod"});
            handle_notification(&engine, &b, &cfg, "channel.unban", &unban);
            tokio::time::sleep(Duration::from_millis(100)).await;
            MODERATE_ON.set(false);
        });
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert!(lines.contains(&"T User Untimed Out ana mod".to_owned()), "{lines:?}");
        assert!(lines.contains(&"T User Unbanned bia mod".to_owned()), "{lines:?}");
    }

    #[test]
    fn watch_streaks_and_bans_carry_streamer_bot_names() {
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let lines = crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(json!({"actions": [{
                "id": "a1", "name": "names", "enabled": true, "queue": "00000000-0000-0000-0000-000000000000",
                "triggers": [{"type": T_WATCH_STREAK, "enabled": true}, {"type": T_USER_BANNED, "enabled": true},
                    {"type": T_USER_UNBANNED, "enabled": true}],
                "subActions": [crate::engine::tests::log(
                    "T %watchStreak% %streak% %channelPointsAwarded% %watchStreakId% %createdAt%"
                )]
            }]}));
            let cfg = Arc::new(watch::channel(Config::default()).0);
            let b = TwitchAccount {
                user_id: "7".into(),
                login: "chan".into(),
                ..Default::default()
            };
            let raw = "@display-name=Vlad;id=n1;login=vlad;msg-id=viewermilestone;msg-param-category=watch-streak;msg-param-copoReward=350;msg-param-value=3;user-id=69 :tmi.twitch.tv USERNOTICE #chan :ty";
            let (kind, e) = crate::irc::event(&crate::irc::parse(raw).unwrap(), "7").unwrap();
            handle_notification(&engine, &b, &cfg, kind, &e);
            let ban = json!({"user_id": "4", "is_permanent": true, "banned_at": "2026-01-02T03:04:05Z"});
            handle_notification(&engine, &b, &cfg, "channel.ban", &ban);
            handle_notification(&engine, &b, &cfg, "channel.unban", &json!({"user_id": "4"}));
            tokio::time::sleep(Duration::from_millis(100)).await;
        });
        assert_eq!(lines.len(), 3, "{lines:?}");
        assert!(lines[0].starts_with("T 3 3 350 n1 %createdAt%"), "{lines:?}");
        assert!(lines[1].ends_with("%watchStreakId% 2026-01-02T03:04:05Z"), "{lines:?}");
        let unban = lines[2].rsplit(' ').next().unwrap();
        assert!(crate::fmt::parse_iso(unban).is_some(), "an unban says when: {lines:?}");
    }

    #[test]
    fn a_dropped_chat_message_is_an_error() {
        assert_eq!(chat_sent(br#"{"data":[{"message_id":"m1","is_sent":true}]}"#), Ok(()));
        let dropped = br#"{"data":[{"message_id":"","is_sent":false,"drop_reason":{"code":"msg_duplicate","message":"Your message is identical to the one you sent within the last 30 seconds."}}]}"#;
        let err = chat_sent(dropped).unwrap_err();
        assert!(err.contains("identical to the one you sent"), "{err}");
        let code_only = br#"{"data":[{"is_sent":false,"drop_reason":{"code":"automod_held","message":""}}]}"#;
        assert!(chat_sent(code_only).unwrap_err().ends_with("automod_held"));
        // Nothing to say it wasn't sent: it was.
        assert_eq!(chat_sent(b""), Ok(()));
    }

    #[test]
    fn the_bot_session_waits_longer_after_each_short_one() {
        let secs: Vec<u64> = (0..12).map(|n| bot_retry(n).as_secs()).collect();
        assert_eq!(secs, [2, 2, 4, 8, 16, 32, 64, 128, 256, 300, 300, 300]);
        assert_eq!(bot_retry(u32::MAX).as_secs(), 300);
    }

    #[test]
    fn present_viewers_use_streamer_bot_names() {
        let u = present_viewer(&json!({"user_id": "5", "user_login": "ann", "user_name": "Ann"}));
        assert_eq!(
            u,
            json!({"id": "5", "userName": "ann", "login": "ann", "display": "Ann"})
        );
    }

    #[test]
    fn recent_messages_keep_actions_replies_and_escapes() {
        let me =
            "@display-name=Ana\\sB;user-id=7;id=x1 :ana!ana@ana.tmi.twitch.tv PRIVMSG #pedro :\x01ACTION waves\x01";
        let l = parse_irc_recent_message(me, "1").unwrap();
        assert_eq!((l.user.as_str(), l.text.as_str(), l.action), ("Ana B", "waves", true));
        assert_eq!(l.msg_id, "x1");
        let reply = "@display-name=Bo;reply-parent-display-name=Ana;reply-parent-msg-body=hi\\sthere;user-id=8 :bo!bo@bo.tmi.twitch.tv PRIVMSG #pedro :@Ana yes";
        let l = parse_irc_recent_message(reply, "1").unwrap();
        let r = l.reply.as_ref().unwrap();
        assert_eq!((r.user.as_str(), r.text.as_str()), ("Ana", "hi there"));
        // The owner, from the id, and the badges.
        let own = "@badges=broadcaster/1,subscriber/12;user-id=1 :pedro!pedro@pedro.tmi.twitch.tv PRIVMSG #pedro :hey";
        let l = parse_irc_recent_message(own, "1").unwrap();
        assert!(l.broadcaster && l.subscriber && !l.moderator);
        assert_eq!(l.badges.len(), 2);
        // Only messages: notices and joins aren't.
        assert!(parse_irc_recent_message(":tmi.twitch.tv USERNOTICE #pedro :hi", "1").is_none());
        assert!(parse_irc_recent_message(":a!a@a JOIN #pedro", "1").is_none());
        assert!(parse_irc_recent_message("@id=1 :a!a@a PRIVMSG #pedro :", "1").is_none());
    }

    #[test]
    fn moderation_and_chat_modes_notifications() {
        let (tx, _rx) = watch::channel(Config::default());
        let cfg = Arc::new(tx);
        let engine = Engine::new(cfg.clone(), |_| {});

        let broadcaster = TwitchAccount {
            user_id: "123".into(),
            login: "streamer".into(),
            display_name: "Streamer".into(),
            ..Default::default()
        };

        // Ban
        let ban = json!({
            "user_id": "456",
            "user_login": "spammer",
            "user_name": "Spammer",
            "reason": "spamming",
            "is_permanent": true
        });
        handle_notification(&engine, &broadcaster, &cfg, "channel.ban", &ban);

        // Timeout
        let to = json!({
            "user_id": "456",
            "user_login": "spammer",
            "user_name": "Spammer",
            "reason": "caps",
            "is_permanent": false,
            "ends_at": "2026-10-12T22:00:00Z"
        });
        handle_notification(&engine, &broadcaster, &cfg, "channel.ban", &to);

        // Unban
        let unban = json!({
            "user_id": "456",
            "user_login": "spammer",
            "user_name": "Spammer"
        });
        handle_notification(&engine, &broadcaster, &cfg, "channel.unban", &unban);

        // Mod add / remove
        let mod_event = json!({
            "user_id": "789",
            "user_login": "moduser",
            "user_name": "ModUser"
        });
        handle_notification(&engine, &broadcaster, &cfg, "channel.moderator.add", &mod_event);
        handle_notification(&engine, &broadcaster, &cfg, "channel.moderator.remove", &mod_event);

        // VIP add / remove
        handle_notification(&engine, &broadcaster, &cfg, "channel.vip.add", &mod_event);
        handle_notification(&engine, &broadcaster, &cfg, "channel.vip.remove", &mod_event);

        // Shield mode
        handle_notification(&engine, &broadcaster, &cfg, "channel.shield_mode.begin", &json!({}));
        handle_notification(&engine, &broadcaster, &cfg, "channel.shield_mode.end", &json!({}));

        // Shoutout
        let shoutout = json!({
            "to_broadcaster_user_id": "999",
            "to_broadcaster_user_login": "friend",
            "to_broadcaster_user_name": "Friend"
        });
        handle_notification(&engine, &broadcaster, &cfg, "channel.shoutout.create", &shoutout);

        // Chat settings
        let settings = json!({
            "emote_mode": true,
            "subscriber_mode": true,
            "slow_mode": false,
            "follower_mode": false,
            "unique_chat_mode": true
        });
        handle_notification(&engine, &broadcaster, &cfg, "channel.chat_settings.update", &settings);
    }

    #[test]
    fn charity_and_guest_star_notifications() {
        let (tx, _rx) = watch::channel(Config::default());
        let cfg = Arc::new(tx);
        let engine = Engine::new(cfg.clone(), |_| {});

        let broadcaster = TwitchAccount {
            user_id: "123".into(),
            login: "streamer".into(),
            display_name: "Streamer".into(),
            ..Default::default()
        };

        // Charity
        let donation = json!({
            "user_id": "456",
            "user_login": "donor",
            "user_name": "Donor",
            "amount": { "value": 1000 }
        });
        handle_notification(
            &engine,
            &broadcaster,
            &cfg,
            "channel.charity_campaign.donate",
            &donation,
        );

        let charity_start = json!({ "charity_name": "Save the Whales" });
        handle_notification(
            &engine,
            &broadcaster,
            &cfg,
            "channel.charity_campaign.start",
            &charity_start,
        );
        handle_notification(&engine, &broadcaster, &cfg, "channel.charity_campaign.stop", &json!({}));

        // Guest star
        handle_notification(
            &engine,
            &broadcaster,
            &cfg,
            "channel.guest_star_session.begin",
            &json!({}),
        );
        handle_notification(
            &engine,
            &broadcaster,
            &cfg,
            "channel.guest_star_session.end",
            &json!({}),
        );

        // Shared chat
        handle_notification(&engine, &broadcaster, &cfg, "channel.shared_chat.begin", &json!({}));
        handle_notification(&engine, &broadcaster, &cfg, "channel.shared_chat.end", &json!({}));
    }

    #[test]
    fn default_palette_and_irc_history_parser() {
        let c1 = default_user_color("PedroZamecki");
        let c2 = default_user_color("pedrozamecki");
        assert_eq!(c1, c2);
        assert_ne!(c1, "#FFFFFF");
        assert!(DEFAULT_COLORS.contains(&c1));

        let raw = "@badge-info=;badges=broadcaster/1,subscriber/12;color=#00FF7F;display-name=PedroZamecki;emotes=25:4-8;id=abc-123;tmi-sent-ts=1700000000000;user-id=42 :pedrozamecki!pedrozamecki@pedrozamecki.tmi.twitch.tv PRIVMSG #pedrozamecki :hey Kappa";
        let line = parse_irc_recent_message(raw, "42").expect("valid PRIVMSG");
        assert_eq!(line.msg_id, "abc-123");
        assert_eq!(line.user, "PedroZamecki");
        assert_eq!(line.user_id, "42");
        assert_eq!(line.color, "#00FF7F");
        assert_eq!(line.text, "hey Kappa");
        assert!(line.broadcaster && line.subscriber && line.historical);
        assert_eq!(line.badges[0].0, "broadcaster/1");
        assert_eq!(line.emotes.len(), 1);
        assert_eq!(line.emotes[0].0, "Kappa");
    }

    fn account(id: &str, login: &str, token: &str) -> TwitchAccount {
        TwitchAccount {
            user_id: id.into(),
            login: login.into(),
            display_name: login.into(),
            token: TwitchToken {
                access_token: token.into(),
                ..Default::default()
            },
        }
    }

    /// A local EventSub socket: says `welcome` (if any) as it opens, then stays open and quiet.
    async fn mock_eventsub(welcome: Option<Value>) -> String {
        use futures_util::SinkExt;
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("ws://{}/ws", listener.local_addr().unwrap());
        tokio::task::spawn_local(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let mut ws = tokio_tungstenite::accept_async(stream).await.unwrap();
            if let Some(w) = welcome {
                ws.send(tokio_tungstenite::tungstenite::Message::Text(w.to_string().into()))
                    .await
                    .unwrap();
            }
            std::future::pending::<()>().await;
            drop(ws);
        });
        url
    }

    /// A local subscriptions endpoint: `status` answers each request, given how many came before it.
    async fn mock_subs(status: impl Fn(usize) -> u16 + 'static) -> String {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/eventsub/subscriptions", listener.local_addr().unwrap());
        tokio::task::spawn_local(async move {
            let mut asked = 0;
            while let Ok((mut stream, _)) = listener.accept().await {
                let mut buf = [0u8; 4096];
                let _ = stream.read(&mut buf).await;
                let status = status(asked);
                asked += 1;
                let reply = format!("HTTP/1.1 {status} X\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{{}}");
                let _ = stream.write_all(reply.as_bytes()).await;
            }
        });
        url
    }

    /// An event Twitch had no answer for is asked for again, and only that one.
    #[test]
    fn an_event_that_failed_is_asked_for_again() {
        crate::engine::tests::run(async {
            let asked = Rc::new(std::cell::Cell::new(0));
            let count = asked.clone();
            let url = mock_subs(move |n| {
                count.set(n + 1);
                match n {
                    0 => 503,
                    9 => 429,
                    _ => 202,
                }
            })
            .await;
            SUBS_URL.with_borrow_mut(|s| *s = url);
            let refused = AtomicBool::new(false);
            let failed = create_all_subscriptions("s", "t", "1", "1", crate::roles::Role::Broadcaster, &refused).await;
            let all = asked.get();
            assert_eq!(failed.len(), 2);
            assert_eq!(failed[0].0, "channel.chat.message");
            ask_again("s", "t", failed, &refused).await;
            assert_eq!(asked.get(), all + 2);
            SUBS_URL.with_borrow_mut(|s| *s = format!("{HELIX_URL}/eventsub/subscriptions"));
        });
    }

    /// The chat's messages first and alone, then the rest a few at a time; none after the login was refused.
    #[test]
    fn events_are_asked_for_a_few_at_a_time_and_stop_with_the_login() {
        use std::cell::Cell;
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        for (refused_at, asked) in [(usize::MAX, 64..=64), (0, 1..=1), (10, 11..=14)] {
            crate::engine::tests::run(async move {
                let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
                let url = format!("http://{}/eventsub/subscriptions", listener.local_addr().unwrap());
                let (kinds, now, most) = (
                    Rc::new(RefCell::new(Vec::new())),
                    Rc::new(Cell::new(0)),
                    Rc::new(Cell::new(0)),
                );
                let (seen, busy, peak) = (kinds.clone(), now.clone(), most.clone());
                tokio::task::spawn_local(async move {
                    while let Ok((mut stream, _)) = listener.accept().await {
                        let (seen, busy, peak) = (seen.clone(), busy.clone(), peak.clone());
                        tokio::task::spawn_local(async move {
                            let mut buf = [0u8; 4096];
                            while let Ok(n @ 1..) = stream.read(&mut buf).await {
                                let at = seen.borrow().len();
                                let text = String::from_utf8_lossy(&buf[..n]).into_owned();
                                let body: Value = serde_json::from_str(text.split("\r\n\r\n").nth(1).unwrap()).unwrap();
                                seen.borrow_mut().push(body["type"].as_str().unwrap().to_owned());
                                busy.set(busy.get() + 1);
                                if at > 0 {
                                    peak.set(peak.get().max(busy.get()));
                                } else {
                                    assert_eq!(busy.get(), 1);
                                }
                                tokio::time::sleep(Duration::from_millis(5)).await;
                                assert!(at > 0 || seen.borrow().len() == 1, "the chat waits for nothing else");
                                busy.set(busy.get() - 1);
                                let status = if at >= refused_at { 401 } else { 202 };
                                let reply = format!("HTTP/1.1 {status} X\r\nContent-Length: 2\r\n\r\n{{}}");
                                if stream.write_all(reply.as_bytes()).await.is_err() {
                                    return;
                                }
                            }
                        });
                    }
                });
                SUBS_URL.with_borrow_mut(|s| *s = url);
                let refused = AtomicBool::new(false);
                create_all_subscriptions("s", "t", "1", "1", crate::roles::Role::Broadcaster, &refused).await;
                SUBS_URL.with_borrow_mut(|s| *s = format!("{HELIX_URL}/eventsub/subscriptions"));
                let kinds = kinds.borrow();
                assert_eq!(kinds[0], "channel.chat.message");
                assert!(asked.contains(&kinds.len()), "{}", kinds.len());
                assert_eq!(refused.load(Ordering::Relaxed), refused_at < 64);
                assert!(most.get() <= SUBS_AT_ONCE && (refused_at == 0 || most.get() > 1));
            });
        }
    }

    #[test]
    fn a_login_takes_the_place_of_the_chat_read_without_one() {
        use std::cell::Cell;
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        struct Dropped(Rc<Cell<bool>>);
        impl Drop for Dropped {
            fn drop(&mut self) {
                self.0.set(true);
            }
        }
        crate::engine::tests::run(async {
            let mut c = Config::default();
            c.twitch.channel = "me".into();
            // Nothing listens on port 1: the logged-in session fails to connect, locally.
            c.twitch.eventsub_url = Some("ws://127.0.0.1:1/ws".into());
            let cfg = Arc::new(watch::channel(c).0);
            let engine = Engine::new(cfg.clone(), |_| {});
            let (_tx, rx) = mpsc::unbounded_channel();
            let mut runner = Runner {
                engine,
                cfg: cfg.clone(),
                rx,
                session_id: None,
                is_connected: Arc::new(AtomicBool::new(true)),
                wanted: Arc::new(AtomicBool::new(true)),
                read_task: None,
                read_anonymous: true,
            };
            // The chat read without a login, connected.
            let gone = Rc::new(Cell::new(false));
            let guard = Dropped(gone.clone());
            runner.read_task = Some(tokio::task::spawn_local(async move {
                let _guard = guard;
                std::future::pending::<()>().await;
            }));

            // Still no login: the read goes on.
            runner.connect_eventsub().await;
            tokio::task::yield_now().await;
            assert!(!gone.get() && runner.read_anonymous);
            assert!(runner.is_connected.load(Ordering::Relaxed));

            // The broadcaster logs in: the logged-in session replaces the read.
            cfg.send_modify(|c| c.twitch.broadcaster = Some(account("10", "me", "t")));
            runner.connect_eventsub().await;
            tokio::task::yield_now().await;
            assert!(gone.get(), "the read without a login was stopped");
            assert!(!runner.read_anonymous && runner.read_task.is_some());
            assert!(runner.wanted.load(Ordering::Relaxed));
            assert!(
                !runner.is_connected.load(Ordering::Relaxed),
                "not connected until EventSub is"
            );
            runner.disconnect();
        });
    }

    // The words of a message (`input0`...) are only made when something reads them, and a command's own then
    // take the place of the first ones: those past them are still the message's.
    #[test]
    fn the_words_of_a_message_are_there_for_whoever_reads_them() {
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let words = json!([{"type": 1020, "logLevel": 1, "message": "T %actionName% %input0% %input1% %input2% %inputEscaped3%"}]);
        let act = |name: &str, on: bool, trigger: Value| json!({"id": name, "name": name, "enabled": on, "triggers": [trigger], "subActions": words});
        let engine = crate::engine::tests::engine(json!({"actions": [
            act("command", true, json!({"type": 401, "commandId": "c", "enabled": true})),
            act("message", false, json!({"type": 133, "enabled": true}))]}));
        let said = |text: &str| {
            let event = json!({"chatter_user_id": "2", "chatter_user_login": "ana", "chatter_user_name": "Ana",
                "message_id": text, "message": {"text": text}});
            handle_notification(
                &engine,
                &Default::default(),
                engine.cfg_tx(),
                "channel.chat.message",
                &event,
            );
        };
        let tells = [(T_CHAT_MESSAGE, "ChatMessage")];
        let reads = |text: &str| engine.reads_words(text, "Twitch", &tells);
        let out = crate::engine::tests::run(async {
            assert!(!reads("!hi"));
            engine.change(|c| {
                c.commands = serde_json::from_value(json!([{"id": "c", "name": "hi", "enabled": true, "mode": 0,
                    "command": "!hi", "location": 0, "sources": 1}]))
                .unwrap();
            });
            assert!(reads("!hi") && !reads("hi"));
            said("!hi there my friend");
            crate::engine::tests::settle().await;
            let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
            let page = [("Twitch".to_owned(), ["ChatMessage".to_owned()].into())].into();
            engine.listen(1, &page, &tx);
            assert!(reads("hi"));
            said("hello page");
            let heard: Value = serde_json::from_str(&rx.try_recv().unwrap()).unwrap();
            assert_eq!(heard["data"]["input1"], "page");
            engine.unlisten(1);
            assert!(!reads("hi"));
            engine.change(|c| c.actions.actions[1].enabled = true);
            assert!(reads("hi"));
            said("a b c");
            crate::engine::tests::settle().await;
        });
        assert_eq!(
            out,
            ["T command there my friend friend", "T message a b c %inputEscaped3%"]
        );
    }

    #[test]
    fn a_failed_channel_look_up_is_shown_and_tried_again() {
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let cfg = Arc::new(watch::channel(Config::default()).0);
            let engine = Engine::new(cfg.clone(), |_| {});
            let mut retries = 0;
            crate::core::status::clear_failure("twitch");
            let down = "no channel @someone (api.twitch.tv: connection reset)";
            assert_eq!(
                view_retry(down, &engine, &cfg, &mut retries).await,
                Some(Duration::from_secs(2))
            );
            assert!(crate::core::status::failure("twitch").is_some());
            assert_eq!(
                view_retry(down, &engine, &cfg, &mut retries).await,
                Some(Duration::from_secs(4)),
                "the same backoff as a failed connect"
            );
            let refused = "no channel @someone (Helix users failed: HTTP 401 {})";
            assert!(view_retry(refused, &engine, &cfg, &mut retries).await.is_some());
            crate::core::status::clear_failure("twitch");
            let missing = "no channel @someone (No user found)";
            assert_eq!(view_retry(missing, &engine, &cfg, &mut retries).await, None);
            assert!(crate::core::status::failure("twitch").is_some());
            crate::core::status::clear_failure("twitch");
        });
    }

    #[test]
    fn a_bot_logout_closes_its_session_at_once() {
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let mut c = Config::default();
            c.twitch.bot = Some(account("20", "bot", "b"));
            let cfg = Arc::new(watch::channel(c).0);
            let engine = Engine::new(cfg.clone(), |_| {});
            // No welcome: the socket stays open and quiet for longer than the test waits.
            let url = mock_eventsub(None).await;
            let session =
                tokio::task::spawn_local(bot_eventsub(engine.clone(), cfg.clone(), url, account("10", "me", "t")));
            tokio::time::sleep(Duration::from_millis(200)).await;
            assert!(!session.is_finished(), "the session stays while the bot is logged in");
            // A renewed token is the same bot: it stays.
            cfg.send_modify(|c| c.twitch.bot.as_mut().unwrap().token.access_token = "b2".into());
            tokio::time::sleep(Duration::from_millis(100)).await;
            assert!(!session.is_finished());
            cfg.send_modify(|c| c.twitch.bot = None);
            tokio::time::timeout(Duration::from_secs(2), session)
                .await
                .expect("the session ended with the logout")
                .unwrap();
        });
    }

    #[test]
    fn a_bot_logged_in_or_changed_while_connected_gets_its_session() {
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let cfg = Arc::new(watch::channel(Config::default()).0);
            let engine = Engine::new(cfg.clone(), |_| {});
            // Counts the sessions opened; each stays open and quiet.
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let url = format!("ws://{}/ws", listener.local_addr().unwrap());
            let opened = Rc::new(std::cell::Cell::new(0));
            let count = opened.clone();
            tokio::task::spawn_local(async move {
                while let Ok((stream, _)) = listener.accept().await {
                    count.set(count.get() + 1);
                    tokio::task::spawn_local(async move {
                        let ws = tokio_tungstenite::accept_async(stream).await;
                        std::future::pending::<()>().await;
                        drop(ws);
                    });
                }
            });
            let wait = || tokio::time::sleep(Duration::from_millis(200));
            let sessions =
                tokio::task::spawn_local(bot_sessions(engine.clone(), cfg.clone(), url, account("10", "me", "t")));
            wait().await;
            assert_eq!(opened.get(), 0, "no bot, no session");
            cfg.send_modify(|c| c.twitch.bot = Some(account("20", "bot", "b")));
            wait().await;
            assert_eq!(opened.get(), 1, "a bot logged in while connected");
            cfg.send_modify(|c| c.twitch.bot = Some(account("30", "other", "o")));
            wait().await;
            assert_eq!(opened.get(), 2, "another bot account");
            cfg.send_modify(|c| c.twitch.bot = None);
            wait().await;
            cfg.send_modify(|c| c.twitch.channel = "x".into());
            wait().await;
            assert_eq!(opened.get(), 2, "no session while logged out");
            cfg.send_modify(|c| c.twitch.bot = Some(account("30", "other", "o2")));
            wait().await;
            assert_eq!(opened.get(), 3, "logged in again");
            assert!(!sessions.is_finished());
            sessions.abort();
        });
    }

    #[test]
    fn a_refused_bot_token_ends_its_session() {
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::notify::silence(true);
        crate::engine::tests::run(async {
            let mut c = Config::default();
            // No refresh token: nothing can renew it.
            c.twitch.bot = Some(account("20", "bot", "revoked"));
            let cfg = Arc::new(watch::channel(c).0);
            let engine = Engine::new(cfg.clone(), |_| {});
            let welcome = json!({
                "metadata": {"message_type": "session_welcome"},
                "payload": {"session": {"id": "s1", "keepalive_timeout_seconds": 10}},
            });
            let url = mock_eventsub(Some(welcome)).await;
            let subs = mock_subs(|_| 401).await;
            SUBS_URL.with_borrow_mut(|s| *s = subs);
            let session = bot_eventsub(engine.clone(), cfg.clone(), url, account("10", "me", "t"));
            let ended = tokio::time::timeout(Duration::from_secs(5), session).await;
            SUBS_URL.with_borrow_mut(|s| *s = format!("{HELIX_URL}/eventsub/subscriptions"));
            assert!(
                ended.is_ok(),
                "the session stopped instead of reconnecting with the same token"
            );
        });
        crate::host::relogin_done("Twitch", true);
        crate::notify::silence(false);
    }
}

#[cfg(test)]
mod gif_message_tests {
    use super::*;
    #[test]
    fn event_and_recent_history_keep_standalone_gif_url() {
        let url = "https://media.giphy.com/a.gif?x=1&y=2";
        let event = json!({"message": {"fragments": [{"type": "gif", "text": "[a gif]", "gif": {"url": url}}]}});
        assert_eq!(standalone_gif(&event, "[a gif]"), Some(url));
        assert_eq!(standalone_gif(&event, "other"), None);
        let raw = format!("@gifs=0-6|id|{url};id=msg :user!user@host PRIVMSG #channel :[a gif]");
        assert_eq!(parse_irc_recent_message(&raw, "").unwrap().gif, url);
    }

    #[test]
    fn chat_message_validation_and_word_boundary_splitting() {
        assert!(validate_chat_message(&"a".repeat(MAX_CHAT_CHARS)).is_ok());
        assert!(validate_chat_message(&"a".repeat(MAX_CHAT_CHARS + 1)).is_err());
        assert!(validate_chat_message(&"😀".repeat(MAX_CHAT_CHARS)).is_ok());
        assert!(validate_chat_message(&"😀".repeat(MAX_CHAT_CHARS + 1)).is_err());

        // Short and exact-length messages are returned verbatim.
        assert_eq!(split_chat_message(""), vec![""]);
        assert_eq!(split_chat_message("hello world"), vec!["hello world"]);
        let exact = "x".repeat(MAX_CHAT_CHARS);
        assert_eq!(split_chat_message(&exact), vec![exact]);

        // Splits cleanly on word boundaries, including when a space falls right at the limit.
        assert_eq!(split_chat_message_at("aaa bbb ccc", 7), vec!["aaa bbb", "ccc"]);
        assert_eq!(split_chat_message_at("aaa bbbccc", 7), vec!["aaa", "bbbccc"]);

        // Single overlong words and multi-byte emoji split on exact character boundaries.
        assert_eq!(split_chat_message_at("abcdefghij", 4), vec!["abcd", "efgh", "ij"]);
        assert_eq!(split_chat_message_at("😀😁😂😃😄😅", 4), vec!["😀😁😂😃", "😄😅"]);

        // Multi-chunk 500-char split keeps every chunk within Twitch's limit.
        let long = vec!["hello"; 250].join(" ");
        let chunks = split_chat_message(&long);
        assert!(chunks.len() >= 3, "{chunks:?}");
        assert!(chunks
            .iter()
            .all(|c| !c.is_empty() && c.chars().count() <= MAX_CHAT_CHARS));
        assert_eq!(chunks.join(" "), long);
    }

    #[test]
    fn shared_chat_message_uses_source_channel_and_source_badges() {
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(json!({"actions": []}));
            let cfg = engine.cfg_tx();
            let broadcaster = TwitchAccount {
                user_id: "1000".into(),
                login: "main_streamer".into(),
                display_name: "MainStreamer".into(),
                token: TwitchToken::default(),
            };
            SEEN.with_borrow_mut(|s| {
                s.global_badges.insert(
                    "moderator/1".into(),
                    "https://static-cdn.jtvnw.net/badges/v1/mod/3".into(),
                );
                s.global_badges.insert(
                    "subscriber/0".into(),
                    "https://static-cdn.jtvnw.net/badges/v1/global-sub/3".into(),
                );
                s.channel_badges.insert(
                    "subscriber/12".into(),
                    "https://static-cdn.jtvnw.net/badges/v1/local-sub-12/3".into(),
                );
            });
            // Partner channel message in Shared Chat (Twitch EventSub channel.chat.message shape).
            let partner_msg = json!({
                "broadcaster_user_id": "1000",
                "broadcaster_user_login": "main_streamer",
                "broadcaster_user_name": "MainStreamer",
                "chatter_user_id": "5555",
                "chatter_user_login": "guest_viewer",
                "chatter_user_name": "GuestViewer",
                "message_id": "local-copy-id-1",
                "message": { "text": "Hello from partner chat!", "fragments": [{ "type": "text", "text": "Hello from partner chat!" }] },
                "color": "#1E90FF",
                "badges": [{ "set_id": "vip", "id": "1", "info": "" }],
                "message_type": "text",
                "source_broadcaster_user_id": "2000",
                "source_broadcaster_user_login": "partner_chan",
                "source_broadcaster_user_name": "PartnerChan",
                "source_message_id": "partner-orig-id-1",
                "source_badges": [
                    { "set_id": "moderator", "id": "1", "info": "" },
                    { "set_id": "subscriber", "id": "12", "info": "12" }
                ]
            });
            handle_notification(&engine, &broadcaster, cfg, "channel.chat.message", &partner_msg);

            // Local message during Shared Chat (source_broadcaster_user_id == broadcaster_user_id).
            let local_msg = json!({
                "broadcaster_user_id": "1000",
                "broadcaster_user_login": "main_streamer",
                "broadcaster_user_name": "MainStreamer",
                "chatter_user_id": "6666",
                "chatter_user_login": "local_viewer",
                "chatter_user_name": "LocalViewer",
                "message_id": "local-own-id-2",
                "message": { "text": "Hello locally!", "fragments": [{ "type": "text", "text": "Hello locally!" }] },
                "badges": [{ "set_id": "subscriber", "id": "12", "info": "12" }],
                "message_type": "text",
                "source_broadcaster_user_id": "1000",
                "source_broadcaster_user_login": "main_streamer",
                "source_broadcaster_user_name": "MainStreamer",
                "source_message_id": "local-own-id-2",
                "source_badges": []
            });
            handle_notification(&engine, &broadcaster, cfg, "channel.chat.message", &local_msg);

            let (_, _, lines) = engine.chat_sync(u64::MAX, 0);
            assert_eq!(lines.len(), 2);
            let shared = &lines[0];
            let src = shared.source_channel.as_ref().expect("partner source channel");
            assert_eq!(src.id, "2000");
            assert_eq!(src.login, "partner_chan");
            assert_eq!(src.name, "PartnerChan");
            assert_eq!(src.msg_id, "partner-orig-id-1");
            // Source badges replace local badges, without using our own channel's custom sub badge.
            assert_eq!(
                shared.badges,
                vec![
                    (
                        "moderator/1".into(),
                        "https://static-cdn.jtvnw.net/badges/v1/mod/3".into()
                    ),
                    (
                        "subscriber/12".into(),
                        "https://static-cdn.jtvnw.net/badges/v1/global-sub/3".into()
                    ),
                ]
            );
            // Local role still reflects local badges (VIP locally, not local moderator).
            assert!(shared.vip && !shared.moderator && !shared.broadcaster);

            // Local message keeps no source_channel and uses local channel sub badge.
            let local = &lines[1];
            assert!(local.source_channel.is_none());
            assert_eq!(
                local.badges,
                vec![(
                    "subscriber/12".into(),
                    "https://static-cdn.jtvnw.net/badges/v1/local-sub-12/3".into()
                )]
            );

            // Partner-side deletion via channel.moderate shared_chat_delete strikes through the shared line.
            let del = json!({
                "broadcaster_user_id": "1000",
                "source_broadcaster_user_id": "2000",
                "source_broadcaster_user_login": "partner_chan",
                "source_broadcaster_user_name": "PartnerChan",
                "moderator_user_id": "2001",
                "moderator_user_login": "pmod",
                "moderator_user_name": "PMod",
                "action": "shared_chat_delete",
                "shared_chat_delete": {
                    "user_id": "5555",
                    "user_login": "guest_viewer",
                    "user_name": "GuestViewer",
                    "message_id": "partner-orig-id-1",
                    "message_body": "Hello from partner chat!"
                }
            });
            handle_notification(&engine, &broadcaster, cfg, "channel.moderate", &del);
            let (_, _, lines) = engine.chat_sync(u64::MAX, 0);
            assert!(lines[0].deleted);
            assert!(!lines[1].deleted);
        });
    }

    #[test]
    fn modified_twitch_emote_ids_and_cheermote_fragments_keep_their_pictures() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(json!({"actions": []}));
            engine.change(|c| c.window.chat.save_history = true);
            let cfg = engine.cfg_tx();
            let broadcaster = TwitchAccount {
                user_id: "1000".into(),
                login: "mainstreamer".into(),
                display_name: "MainStreamer".into(),
                token: Default::default(),
            };
            let msg = json!({
                "broadcaster_user_id": "1000",
                "chatter_user_id": "55",
                "chatter_user_login": "ana",
                "chatter_user_name": "Ana",
                "message_id": "mod-cheer-1",
                "message": {
                    "text": "Kappa PogChamp Cheer100",
                    "fragments": [
                        {"type": "emote", "text": "Kappa", "emote": {"id": "25_HF"}},
                        {"type": "text", "text": " "},
                        {"type": "emote", "text": "PogChamp", "emote": {"id": "emotesv2_abc123_BW"}},
                        {"type": "text", "text": " "},
                        {"type": "cheermote", "text": "Cheer100", "cheermote": {"prefix": "Cheer", "bits": 100, "tier": 100}}
                    ]
                },
                "cheer": {"bits": 100},
                "badges": []
            });
            handle_notification(&engine, &broadcaster, cfg, "channel.chat.message", &msg);
            let (_, _, lines) = engine.chat_sync(u64::MAX, 0);
            let line = lines.iter().find(|l| l.msg_id == "mod-cheer-1").expect("chat line");
            assert_eq!(
                line.emotes[0],
                (
                    "Kappa".into(),
                    "https://static-cdn.jtvnw.net/emoticons/v2/25_HF/default/dark/2.0".into()
                )
            );
            assert_eq!(
                line.emotes[1],
                (
                    "PogChamp".into(),
                    "https://static-cdn.jtvnw.net/emoticons/v2/emotesv2_abc123_BW/default/dark/2.0".into()
                )
            );
            assert_eq!(line.emotes[2].0, "Cheer100");
            assert!(line.emotes[2].1.contains("cheer") && line.emotes[2].1.contains("100"));

            for suffix in ["_HF", "_BW", "_SG", "_SQ", "_TK"] {
                let raw = format!(
                    "@badges=;color=#FF0000;display-name=Ana;emotes=25{suffix}:0-4;id=rec-{suffix};tmi-sent-ts=1700000000000;user-id=55;bits=100 :ana!ana@ana.tmi.twitch.tv PRIVMSG #mainstreamer :Kappa Cheer100"
                );
                let line = parse_irc_recent_message(&raw, "1000").expect("recent line");
                assert_eq!(
                    line.emotes[0],
                    (
                        "Kappa".into(),
                        format!("https://static-cdn.jtvnw.net/emoticons/v2/25{suffix}/default/dark/2.0")
                    )
                );
                assert_eq!(line.emotes[1].0, "Cheer100");
            }
        });
    }

    #[test]
    fn switching_or_disconnecting_twitch_clears_channel_badges_but_keeps_global_badges() {
        SEEN.with_borrow_mut(|s| {
            s.global_badges
                .insert("subscriber/12".into(), "https://global.example/sub12.png".into());
            s.channel_badges
                .insert("subscriber/12".into(), "https://chan-a.example/sub12.png".into());
            s.channel_badges_for = "1000".into();
        });
        assert_eq!(
            badge_url("subscriber/12").as_deref(),
            Some("https://chan-a.example/sub12.png")
        );
        prepare_channel_badges("2000");
        assert_eq!(
            badge_url("subscriber/12").as_deref(),
            Some("https://global.example/sub12.png")
        );
        SEEN.with_borrow_mut(|s| {
            s.channel_badges
                .insert("subscriber/12".into(), "https://chan-b.example/sub12.png".into());
        });
        clear_channel_badges();
        assert_eq!(
            badge_url("subscriber/12").as_deref(),
            Some("https://global.example/sub12.png")
        );
    }

    #[test]
    fn follows_made_while_disconnected_are_told_once_and_in_order() {
        let list = json!({"data": [
            {"user_id": "9003", "user_login": "c", "user_name": "C", "followed_at": "2026-12-23T10:05:00Z"},
            {"user_id": "9002", "user_login": "b", "user_name": "B", "followed_at": "2026-12-23T10:01:00Z"},
            {"user_id": "9001", "user_login": "a", "user_name": "A", "followed_at": "2026-12-23T09:59:00Z"},
        ]});
        let since = crate::fmt::parse_iso("2026-12-23T10:00:00Z").unwrap();
        let found = follows_since(&list, since);
        let ids: Vec<&str> = found.iter().filter_map(|f| f["user_id"].as_str()).collect();
        assert_eq!(ids, ["9002", "9003"]);
        // One told just before the connection was lost isn't told again.
        assert!(new_follower("9002"));
        assert!(!new_follower("9002") && new_follower("9003"));
        assert!(follows_since(&json!({}), since).is_empty());
    }
}

//! Kick moderation actions (official Public API) and locally observed session activity.
//!
//! Kick's public API documents `POST` / `DELETE /public/v1/moderation/bans` (`moderation:ban`)
//! and `DELETE /public/v1/chat/{message_id}` (`moderation:chat_message:manage`), while full ban
//! lists, blocked terms, chat settings and historical moderation logs remain dashboard-only.
//! Locally observed events and actions are always labeled as partial session data.

use super::{
    pages::{button, button_if},
    view::column,
};
use crate::{
    automation::schema::{F, W},
    engine::Engine,
    i18n::{tr, trf},
    model::Obj,
};
use serde_json::{json, Value};
use std::{cell::RefCell, rc::Rc};

const DOMAIN: &str = "moderation";
const KICK_DASHBOARD_URL: &str = "https://dashboard.kick.com/";
const MAX_OBSERVED: usize = 100;

const BAN_FIELDS: &[F] = &[
    ("user", "User", W::Text),
    ("duration", "Duration", W::Int),
    ("reason", "Reason", W::Text),
];
const DELETE_MESSAGE_FIELDS: &[F] = &[("message_id", "Message ID", W::Text)];

#[derive(Default)]
struct KickState {
    account: String,
    generation: u64,
    busy: bool,
    message: String,
    error: bool,
}

#[derive(Default)]
struct KickObserved {
    account: String,
    generation: u64,
    rows: Vec<Value>,
}

#[derive(Default)]
struct KickActivity {
    account: String,
    next_id: u64,
    rows: Vec<Value>,
}

thread_local! {
    static KICK: RefCell<KickState> = RefCell::default();
    static KICK_OBSERVED: RefCell<KickObserved> = RefCell::default();
    static KICK_ACTIVITY: RefCell<KickActivity> = RefCell::default();
}

pub(super) fn account(engine: &Engine) -> String {
    let config = engine.config();
    format!(
        "{}|{}",
        config.kick.channel,
        config.kick.broadcaster.as_ref().map_or(0, |a| a.user_id)
    )
}

fn form_fingerprint(engine: &Engine) -> String {
    use sha2::{Digest, Sha256};
    crate::fmt::hex(&Sha256::digest(account(engine).as_bytes()))
}

fn effective_timeout_minutes(seconds: u64) -> u64 {
    seconds.div_ceil(60).clamp(1, 10_080)
}

fn valid_message_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

fn matches_configured_channel(engine: &Engine, channel: &str) -> bool {
    let configured = crate::kick::clean_kick_channel(&engine.config().kick.channel);
    !configured.is_empty() && configured.eq_ignore_ascii_case(channel)
}

fn push_activity(engine: &Engine, action: &str, target: &str, moderator: &str, detail: &str, source: &str) {
    let key = account(engine);
    KICK_ACTIVITY.with_borrow_mut(|s| {
        if s.account != key {
            *s = KickActivity {
                account: key,
                ..KickActivity::default()
            };
        }
        if s.rows.len() >= MAX_OBSERVED {
            s.rows.remove(0);
        }
        s.next_id = s.next_id.wrapping_add(1);
        s.rows.push(json!({
            "id": s.next_id.to_string(),
            "action": action,
            "target": target,
            "moderator": moderator,
            "detail": detail,
            "source": source,
            "received": crate::fmt::now_secs()
        }));
    });
}

fn local_moderator_label(engine: &Engine) -> String {
    engine
        .config()
        .kick
        .broadcaster
        .as_ref()
        .map(|b| b.username.clone())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "Streamerz".into())
}

pub(super) fn record_local_action(engine: &Engine, action: &str, target: &str, detail: &str) {
    let actor = local_moderator_label(engine);
    push_activity(engine, action, target, &actor, detail, "local_action");
}

/// Kick's chat feed can report new bans, but cannot establish the complete current list.
pub fn ban_event(engine: &Rc<Engine>, channel: &str, data: &Value) {
    if !matches_configured_channel(engine, channel) {
        return;
    }
    let id = data["user"]["id"]
        .as_u64()
        .or_else(|| data["user"]["id"].as_str().and_then(|s| s.parse().ok()))
        .filter(|id| *id != 0);
    let Some(id) = id else {
        return;
    };
    let key = account(engine);
    KICK_OBSERVED.with_borrow_mut(|s| {
        if s.account != key {
            *s = KickObserved {
                account: key,
                ..KickObserved::default()
            };
        }
        s.generation = s.generation.wrapping_add(1);
        s.rows.retain(|row| row["id"].as_u64() != Some(id));
        if s.rows.len() >= MAX_OBSERVED {
            s.rows.remove(0);
        }
        let moderator = if crate::kick::is_anonymous_moderator(&data["banned_by"]) {
            ""
        } else {
            data["banned_by"]["username"].as_str().unwrap_or_default().trim()
        };
        s.rows.push(json!({
            "id": id,
            "generation": s.generation,
            "name": data["user"]["username"],
            "permanent": data["permanent"],
            "reason": data["reason"],
            "moderator": moderator,
            "expires": data["expires_at"]
        }));
    });
    let user_name = data["user"]["username"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| id.to_string());
    let moderator = if crate::kick::is_anonymous_moderator(&data["banned_by"]) {
        ""
    } else {
        data["banned_by"]["username"].as_str().unwrap_or_default().trim()
    };
    let reason = data["reason"].as_str().unwrap_or_default().trim();
    let is_permanent = data["permanent"].as_bool() != Some(false);
    let (kind, detail) = if is_permanent {
        ("ban", reason.to_owned())
    } else {
        let mins = data["duration"].as_u64().unwrap_or(0);
        let dur = if mins > 0 {
            trf("moderation.kick_minutes", &[("minutes", &mins.to_string())])
        } else {
            String::new()
        };
        let detail = match (dur.is_empty(), reason.is_empty()) {
            (true, _) => reason.to_owned(),
            (false, true) => dur,
            (false, false) => format!("{dur}: {reason}"),
        };
        ("timeout", detail)
    };
    push_activity(engine, kind, &user_name, moderator, &detail, "observed_live");
    crate::host::changed();
}

/// Locally observed Kick chat message deletion from Pusher.
pub fn message_deleted_event(engine: &Rc<Engine>, channel: &str, data: &Value) {
    if !matches_configured_channel(engine, channel) {
        return;
    }
    let msg_id = data.pointer("/message/id").and_then(Value::as_str).unwrap_or_default();
    if msg_id.is_empty() {
        return;
    }
    let ai_moderated = data["aiModerated"]
        .as_bool()
        .or_else(|| data["ai_moderated"].as_bool())
        .unwrap_or(false);
    let moderator = data
        .get("deleted_by")
        .or_else(|| data.get("moderator"))
        .filter(|by| !crate::kick::is_anonymous_moderator(by))
        .and_then(|by| by["username"].as_str())
        .map(str::trim)
        .unwrap_or_default();
    let detail = if ai_moderated {
        format!("{} ({msg_id})", tr("moderation.kick_ai_moderated"))
    } else {
        msg_id.to_owned()
    };
    push_activity(engine, "delete_message", msg_id, moderator, &detail, "observed_live");
    crate::host::changed();
}

/// Locally observed Kick chatroom mode update from Pusher.
pub fn chat_modes_event(engine: &Rc<Engine>, channel: &str, modes: &crate::engine::ChatModes) {
    if !matches_configured_channel(engine, channel) {
        return;
    }
    let mut parts = Vec::new();
    if modes.emote_only {
        parts.push(tr("moderation.chat_emote").to_string());
    }
    if modes.subscriber_only {
        parts.push(tr("moderation.chat_subscriber").to_string());
    }
    if let Some(mins) = modes.follower_minutes {
        parts.push(format!("{} ({mins}m)", tr("moderation.chat_follower")));
    }
    if let Some(secs) = modes.slow_seconds {
        parts.push(format!("{} ({secs}s)", tr("moderation.chat_slow")));
    }
    let detail = if parts.is_empty() {
        tr("moderation.kick_modes_normal").to_string()
    } else {
        parts.join(", ")
    };
    push_activity(engine, "chat_modes", channel, "", &detail, "observed_live");
    crate::host::changed();
}

/// Locally observed Kick message pin or unpin from Pusher.
pub fn pin_event(engine: &Rc<Engine>, channel: &str, pinned: bool, msg_id: &str, moderator: &str) {
    if !matches_configured_channel(engine, channel) {
        return;
    }
    let action = if pinned { "pin_message" } else { "unpin_message" };
    push_activity(engine, action, msg_id, moderator, msg_id, "observed_live");
    crate::host::changed();
}

fn kick_unban_observed(engine: &Rc<Engine>, id: &str) -> Result<Value, String> {
    let user_id = id
        .parse::<u64>()
        .ok()
        .filter(|id| *id != 0)
        .ok_or_else(|| tr("moderation.kick_select").to_string())?;
    let key = account(engine);
    let observed = KICK_OBSERVED.with_borrow(|s| {
        if s.account != key {
            return None;
        }
        let row = s.rows.iter().find(|row| row["id"] == user_id)?;
        let generation = row.get("generation")?.as_u64()?;
        let name = row["name"]
            .as_str()
            .filter(|n| !n.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| user_id.to_string());
        Some((generation, name))
    });
    let Some((observed_generation, user_name)) = observed else {
        return Err(tr("moderation.kick_select").into());
    };
    let kick = engine
        .kick()
        .ok_or_else(|| tr("moderation.kick_disconnected").to_string())?;
    if KICK.with_borrow(|s| s.busy && s.account == key) {
        return Err(tr("moderation.working").into());
    }
    let generation = KICK.with_borrow_mut(|s| {
        s.generation = s.generation.wrapping_add(1);
        s.account = key.clone();
        s.busy = true;
        s.error = false;
        s.message.clear();
        s.generation
    });
    let engine = engine.clone();
    crate::host::changed();
    tokio::task::spawn_local(async move {
        let result = kick.unban_user_id(user_id).await;
        if account(&engine) != key {
            return;
        }
        let ok = result.is_ok();
        KICK.with_borrow_mut(|s| {
            if s.account != key || s.generation != generation {
                return;
            }
            s.busy = false;
            match result {
                Ok(()) => s.message = tr("moderation.action_done").into(),
                Err(error) => {
                    s.error = true;
                    s.message = error;
                }
            }
        });
        if ok && KICK.with_borrow(|s| s.account == key && s.generation == generation) {
            KICK_OBSERVED.with_borrow_mut(|s| {
                if s.account == key {
                    s.rows
                        .retain(|row| row["id"] != user_id || row["generation"] != observed_generation);
                }
            });
            record_local_action(&engine, "unban", &user_name, &format!("ID {user_id}"));
        }
        crate::host::changed();
    });
    Ok(json!({"accepted": true}))
}

fn kick_action(engine: &Rc<Engine>, unban: bool, item: &Obj) -> Result<Value, String> {
    let user = item
        .get("user")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim()
        .trim_start_matches('@')
        .to_string();
    let duration = item.get("duration").and_then(Value::as_u64);
    let reason = item
        .get("reason")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim()
        .to_string();
    if user.is_empty() || (!unban && (duration.is_none_or(|d| d > 604_800) || reason.chars().count() > 100)) {
        return Err(tr("moderation.kick_invalid").into());
    }
    let duration = duration.unwrap_or_default();
    let kick = engine
        .kick()
        .ok_or_else(|| tr("moderation.kick_disconnected").to_string())?;
    let key = account(engine);
    if KICK.with_borrow(|s| s.busy && s.account == key) {
        return Err(tr("moderation.working").into());
    }
    let generation = KICK.with_borrow_mut(|s| {
        s.generation = s.generation.wrapping_add(1);
        s.account = key.clone();
        s.busy = true;
        s.message.clear();
        s.error = false;
        s.generation
    });
    let engine = engine.clone();
    crate::host::changed();
    tokio::task::spawn_local(async move {
        let result = if unban {
            kick.unban_user(&user).await
        } else if duration == 0 {
            kick.ban_user(&user, &reason).await
        } else {
            kick.timeout_user(&user, duration, &reason).await
        };
        if account(&engine) != key {
            return;
        }
        let ok = result.is_ok();
        KICK.with_borrow_mut(|s| {
            if s.account != key || s.generation != generation {
                return;
            }
            s.busy = false;
            match result {
                Ok(()) => s.message = tr("moderation.action_done").into(),
                Err(error) => {
                    s.error = true;
                    s.message = error;
                }
            }
        });
        if ok && KICK.with_borrow(|s| s.account == key && s.generation == generation) {
            if unban {
                record_local_action(&engine, "unban", &user, "");
            } else if duration == 0 {
                record_local_action(&engine, "ban", &user, &reason);
            } else {
                let mins = effective_timeout_minutes(duration);
                let dur = trf("moderation.kick_minutes", &[("minutes", &mins.to_string())]);
                let detail = if reason.is_empty() {
                    dur
                } else {
                    format!("{dur}: {reason}")
                };
                record_local_action(&engine, "timeout", &user, &detail);
            }
        }
        crate::host::changed();
    });
    Ok(json!({"accepted": true}))
}

fn kick_delete_message(engine: &Rc<Engine>, item: &Obj) -> Result<Value, String> {
    let message_id = item
        .get("message_id")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim()
        .to_string();
    if !valid_message_id(&message_id) {
        return Err(tr("moderation.kick_delete_invalid").into());
    }
    let kick = engine
        .kick()
        .ok_or_else(|| tr("moderation.kick_disconnected").to_string())?;
    let key = account(engine);
    if KICK.with_borrow(|s| s.busy && s.account == key) {
        return Err(tr("moderation.working").into());
    }
    let generation = KICK.with_borrow_mut(|s| {
        s.generation = s.generation.wrapping_add(1);
        s.account = key.clone();
        s.busy = true;
        s.message.clear();
        s.error = false;
        s.generation
    });
    let engine = engine.clone();
    crate::host::changed();
    tokio::task::spawn_local(async move {
        let result = kick.delete_message(&message_id).await;
        if account(&engine) != key {
            return;
        }
        let ok = result.is_ok();
        KICK.with_borrow_mut(|s| {
            if s.account != key || s.generation != generation {
                return;
            }
            s.busy = false;
            match result {
                Ok(()) => s.message = tr("moderation.action_done").into(),
                Err(error) => {
                    s.error = true;
                    s.message = error;
                }
            }
        });
        if ok && KICK.with_borrow(|s| s.account == key && s.generation == generation) {
            record_local_action(&engine, "delete_message", &message_id, &message_id);
        }
        crate::host::changed();
    });
    Ok(json!({"accepted": true}))
}

pub fn external_fields(kind: &str) -> Option<&'static [F]> {
    let base = kind.split_once(':').map_or(kind, |(base, _)| base);
    match base {
        "moderation_kick_ban" => Some(BAN_FIELDS),
        "moderation_kick_unban" => Some(&BAN_FIELDS[..1]),
        "moderation_kick_delete_message" => Some(DELETE_MESSAGE_FIELDS),
        _ => None,
    }
}

pub fn external_form(engine: &Rc<Engine>, kind: &str) -> Option<Result<Value, String>> {
    let (base, expected) = kind
        .split_once(':')
        .map_or((kind, None), |(base, hash)| (base, Some(hash)));
    let schema = external_fields(base)?;
    let hash = form_fingerprint(engine);
    if expected.is_some_and(|expected| expected != hash) {
        return Some(Err(tr("moderation.account_changed").into()));
    }
    let form_kind = format!("{base}:{hash}");
    if base == "moderation_kick_delete_message" {
        let item = json!({"message_id": ""});
        let widget = &DELETE_MESSAGE_FIELDS[0].2;
        return Some(Ok(json!({
            "kind": form_kind,
            "title": tr("moderation.kick_delete_title"),
            "okLabel": tr("btn.delete"),
            "json": false,
            "notes": [tr("moderation.kick_delete_note")],
            "new": item,
            "item": item,
            "fields": [{
                "key": "message_id",
                "label": tr("moderation.kick_message_id"),
                "widget": widget,
                "holds": widget.about(),
                "value": ""
            }]
        })));
    }
    let unban = base == "moderation_kick_unban";
    let item = json!({"user": "", "duration": 0, "reason": ""});
    let labels = [
        tr("moderation.kick_login"),
        tr("moderation.duration"),
        tr("moderation.reason"),
    ];
    let fields: Vec<Value> = schema
        .iter()
        .zip(labels)
        .map(|((key, _, widget), label)| {
            json!({
                "key": key,
                "label": label,
                "widget": widget,
                "holds": widget.about(),
                "value": crate::automation::edits::shown(widget, item.get(*key))
            })
        })
        .collect();
    Some(Ok(json!({
        "kind": form_kind,
        "title": if unban { tr("moderation.unban") } else { tr("moderation.ban_title") },
        "okLabel": tr("moderation.apply"),
        "json": false,
        "notes": if unban { vec![] } else { vec![tr("moderation.kick_duration_note")] },
        "new": item,
        "item": item,
        "fields": fields
    })))
}

pub fn save_external(engine: &Rc<Engine>, kind: &str, item: Obj) -> Option<Result<Value, String>> {
    let (base, hash) = kind
        .split_once(':')
        .map_or((kind, None), |(base, hash)| (base, Some(hash)));
    external_fields(base)?;
    if hash != Some(form_fingerprint(engine).as_str()) {
        return Some(Err(tr("moderation.account_changed").into()));
    }
    match base {
        "moderation_kick_ban" => Some(kick_action(engine, false, &item)),
        "moderation_kick_unban" => Some(kick_action(engine, true, &item)),
        "moderation_kick_delete_message" => Some(kick_delete_message(engine, &item)),
        _ => None,
    }
}

pub fn act(engine: &Rc<Engine>, action: &str, item_id: &str) -> Option<Result<Value, String>> {
    match action {
        "kick_open" => {
            let channel = crate::kick::clean_kick_channel(&engine.config().kick.channel);
            if channel.is_empty() {
                return Some(Err(tr("moderation.channel_missing").into()));
            }
            let url = format!("https://kick.com/{}", crate::commands::url_encode(&channel));
            crate::oauth::open_browser(&url);
            Some(Ok(json!({"opened": true, "url": url})))
        }
        "kick_dashboard" => {
            crate::oauth::open_browser(KICK_DASHBOARD_URL);
            Some(Ok(json!({"opened": true, "url": KICK_DASHBOARD_URL})))
        }
        "kick_unban_observed" => Some(kick_unban_observed(engine, item_id)),
        "kick_activity_clear" => {
            let key = account(engine);
            KICK_ACTIVITY.with_borrow_mut(|s| {
                s.account = key;
                s.rows.clear();
            });
            crate::host::changed();
            Some(Ok(json!({"cleared": true})))
        }
        _ => None,
    }
}

fn sync_account(engine: &Engine) {
    let kick_key = account(engine);
    KICK_OBSERVED.with_borrow_mut(|s| {
        if s.account != kick_key {
            *s = KickObserved {
                account: kick_key.clone(),
                ..KickObserved::default()
            };
        }
    });
    KICK.with_borrow_mut(|s| {
        if s.account != kick_key {
            let generation = s.generation.wrapping_add(1);
            *s = KickState {
                account: kick_key.clone(),
                generation,
                ..KickState::default()
            };
        }
    });
    KICK_ACTIVITY.with_borrow_mut(|s| {
        if s.account != kick_key {
            *s = KickActivity {
                account: kick_key,
                ..KickActivity::default()
            };
        }
    });
}

fn activity_label(action: &str) -> Option<&'static str> {
    Some(match action {
        "ban" => "moderation.activity_ban",
        "timeout" => "moderation.activity_timeout",
        "unban" => "moderation.activity_unban",
        "delete_message" => "moderation.activity_delete",
        "pin_message" => "moderation.kick_activity_pin",
        "unpin_message" => "moderation.kick_activity_unpin",
        "chat_modes" => "moderation.kick_activity_chat_modes",
        _ => return None,
    })
}

fn coverage_label(source: &str) -> &'static str {
    match source {
        "local_action" => tr("moderation.coverage_local_action"),
        _ => tr("moderation.coverage_observed_live"),
    }
}

pub fn table(engine: &Rc<Engine>) -> Value {
    sync_account(engine);
    let config = engine.config();
    let channel = crate::kick::clean_kick_channel(&config.kick.channel);
    let broadcaster_signed_in = config.kick.broadcaster.is_some();
    let connected = engine.kick().is_some();
    drop(config);

    let kick_rows = KICK_OBSERVED.with_borrow(|seen| {
        seen.rows
            .iter()
            .rev()
            .map(|row| {
                json!({
                    "id": row["id"].as_u64().unwrap_or_default().to_string(),
                    "name": row["name"],
                    "enabled": true,
                    "cells": [
                        row["name"],
                        match row["permanent"].as_bool() {
                            Some(true) => tr("moderation.banned"),
                            Some(false) => tr("moderation.timeout"),
                            None => tr("actions.unknown"),
                        },
                        crate::fmt::shown_iso(row["expires"].as_str().unwrap_or_default(), true),
                        row["reason"],
                        row["moderator"],
                        tr("moderation.coverage_observed_partial")
                    ]
                })
            })
            .collect::<Vec<_>>()
    });

    KICK.with_borrow(|kick| {
        json!({
            "kind": "moderation_kick",
            "domain": DOMAIN,
            "title": "Kick",
            "showTitle": true,
            "icon": "shield",
            "intro": tr("moderation.kick_partial"),
            "status": if kick.busy || !kick.message.is_empty() {
                json!({
                    "health": if kick.busy { "busy" } else if kick.error { "down" } else { "up" },
                    "text": if kick.busy { tr("moderation.working") } else { &kick.message }
                })
            } else {
                Value::Null
            },
            "coverage": {
                "list": "partial_observed",
                "authoritative": false,
                "maxEntries": MAX_OBSERVED,
                "channel": channel,
                "connected": connected,
                "broadcasterSignedIn": broadcaster_signed_in,
                "dashboardUrl": KICK_DASHBOARD_URL,
                "scopes": ["moderation:ban", "moderation:chat_message:manage"],
                "actions": {
                    "ban": "official_api",
                    "timeout": "official_api",
                    "unban": "official_api",
                    "deleteMessage": "official_api",
                    "banList": "dashboard_only",
                    "blockedTerms": "dashboard_only",
                    "chatSettings": "dashboard_only"
                }
            },
            "columns": [
                column("user", "moderation.user", 180),
                column("type", "moderation.type", 110),
                column("expires", "moderation.expires", 160),
                column("reason", "moderation.reason", 200),
                column("moderator", "moderation.moderator", 140),
                column("coverage", "moderation.coverage", 150)
            ],
            "rows": kick_rows,
            "empty": tr("moderation.kick_empty"),
            "search": true,
            "actions": [
                {
                    "entity": "moderation_kick_ban",
                    "id": "kick_ban",
                    "label": tr("moderation.ban_title"),
                    "icon": "plus",
                    "needs": "none",
                    "top": true,
                    "enabled": !kick.busy
                },
                {
                    "entity": "moderation_kick_unban",
                    "id": "kick_unban",
                    "label": tr("moderation.unban"),
                    "icon": "user",
                    "needs": "none",
                    "top": true,
                    "enabled": !kick.busy
                },
                {
                    "entity": "moderation_kick_delete_message",
                    "id": "kick_delete_message",
                    "label": tr("moderation.kick_delete_title"),
                    "icon": "trash-2",
                    "needs": "none",
                    "top": true,
                    "enabled": !kick.busy
                },
                {
                    "id": "kick_dashboard",
                    "label": tr("moderation.kick_dashboard"),
                    "icon": "external-link",
                    "needs": "none",
                    "top": true,
                    "enabled": true
                },
                {
                    "id": "kick_open",
                    "label": tr("moderation.kick_open"),
                    "icon": "globe",
                    "needs": "none",
                    "top": true,
                    "enabled": !channel.is_empty(),
                    "tip": channel.is_empty().then(|| tr("moderation.channel_missing"))
                },
                button_if(button("kick_unban_observed", "moderation.unban", "user", true), !kick.busy)
            ]
        })
    })
}

pub fn activity_table(engine: &Rc<Engine>) -> Value {
    sync_account(engine);
    KICK_ACTIVITY.with_borrow(|s| {
        let rows: Vec<Value> = s
            .rows
            .iter()
            .rev()
            .filter_map(|row| {
                let name = tr(activity_label(row["action"].as_str()?)?);
                let when =
                    crate::fmt::shown_when(row["received"].as_u64().unwrap_or_default().min(i64::MAX as u64) as i64);
                let coverage = coverage_label(row["source"].as_str().unwrap_or_default());
                Some(json!({
                    "id": row["id"],
                    "name": name,
                    "enabled": true,
                    "cells": [when, name, row["target"], row["moderator"], row["detail"], coverage]
                }))
            })
            .collect();
        let has_rows = !rows.is_empty();
        json!({
            "kind": "moderation_kick_activity",
            "domain": DOMAIN,
            "title": tr("moderation.kick_activity_title"),
            "showTitle": true,
            "icon": "history",
            "intro": tr("moderation.kick_activity_note"),
            "coverage": {
                "kind": "partial_session",
                "authoritative": false,
                "sources": ["pusher_live", "local_action"],
                "unavailable": ["historical_mod_log", "ban_list", "blocked_terms", "chat_settings"],
                "maxEntries": MAX_OBSERVED,
                "dashboardUrl": KICK_DASHBOARD_URL
            },
            "columns": [
                column("received", "moderation.activity_received", 160),
                column("action", "moderation.cross_action", 160),
                column("target", "moderation.user", 150),
                column("moderator", "moderation.moderator", 140),
                column("detail", "moderation.detail", 220),
                column("coverage", "moderation.coverage", 150)
            ],
            "rows": rows,
            "empty": tr("moderation.kick_activity_empty"),
            "search": true,
            "actions": [
                {
                    "id": "kick_activity_clear",
                    "label": tr("btn.clear"),
                    "icon": "eraser",
                    "needs": "none",
                    "top": true,
                    "enabled": has_rows
                },
                {
                    "id": "kick_dashboard",
                    "label": tr("moderation.kick_dashboard"),
                    "icon": "external-link",
                    "needs": "none",
                    "top": true,
                    "enabled": true
                }
            ]
        })
    })
}

#[cfg(test)]
pub(crate) fn reset_test_state() {
    KICK.with_borrow_mut(|s| *s = KickState::default());
    KICK_OBSERVED.with_borrow_mut(|s| *s = KickObserved::default());
    KICK_ACTIVITY.with_borrow_mut(|s| *s = KickActivity::default());
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TestGuard;
    impl TestGuard {
        fn new() -> Self {
            reset_test_state();
            Self
        }
    }
    impl Drop for TestGuard {
        fn drop(&mut self) {
            reset_test_state();
            crate::scenario::fakes::uninstall();
        }
    }

    #[test]
    fn kick_delete_message_validates_id_rejects_stale_channel_and_logs_local_action() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let _guard = TestGuard::new();
        crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(json!({"actions": []}));
            engine.change(|c| c.kick.channel = "owner".into());
            let fakes = crate::scenario::fakes::install(&engine, &json!({"kick": {}}), None);

            let form = external_form(&engine, "moderation_kick_delete_message")
                .unwrap()
                .unwrap();
            let kind = form["kind"].as_str().unwrap().to_string();

            // Invalid IDs (empty, path traversal, whitespace) are rejected.
            for bad in ["", "../other", "msg with space"] {
                let item = json!({"message_id": bad}).as_object().unwrap().clone();
                assert!(save_external(&engine, &kind, item).unwrap().is_err());
            }

            // Valid ID calls Kick's official delete_message endpoint and logs a local action.
            let valid = json!({"message_id": "msg-123_abc"}).as_object().unwrap().clone();
            save_external(&engine, &kind, valid).unwrap().unwrap();
            for _ in 0..10 {
                tokio::task::yield_now().await;
            }
            assert!(fakes
                .calls
                .borrow()
                .iter()
                .any(|c| c["call"] == "deleteMessage" && c["messageId"] == "msg-123_abc"));
            let activity = activity_table(&engine);
            assert_eq!(activity["coverage"]["authoritative"], false);
            assert_eq!(activity["rows"][0]["cells"][1], tr("moderation.activity_delete"));
            assert_eq!(activity["rows"][0]["cells"][2], "msg-123_abc");
            assert_eq!(activity["rows"][0]["cells"][5], tr("moderation.coverage_local_action"));

            // Channel change invalidates the previously opened form kind.
            engine.change(|c| c.kick.channel = "other".into());
            assert!(external_form(&engine, &kind).unwrap().is_err());
            assert!(save_external(
                &engine,
                &kind,
                json!({"message_id": "msg-456"}).as_object().unwrap().clone()
            )
            .unwrap()
            .is_err());
        });
    }

    #[test]
    fn kick_observed_events_and_local_actions_carry_explicit_coverage_labels_and_scope() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let _guard = TestGuard::new();
        crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(json!({"actions": []}));
            engine.change(|c| c.kick.channel = "owner".into());
            let _fakes = crate::scenario::fakes::install(&engine, &json!({"kick": {}}), None);

            // Events for another channel are ignored.
            ban_event(
                &engine,
                "other",
                &json!({"user": {"id": 1, "username": "No"}, "permanent": true}),
            );
            assert!(activity_table(&engine)["rows"].as_array().unwrap().is_empty());

            // Observed ban, message delete, chat mode update, and pin.
            ban_event(
                &engine,
                "owner",
                &json!({"user": {"id": 42, "username": "Spammer"}, "banned_by": {"username": "Mod"}, "permanent": false, "duration": 5, "reason": "Links"}),
            );
            message_deleted_event(
                &engine,
                "owner",
                &json!({"message": {"id": "m-9"}, "deleted_by": {"username": "Mod"}}),
            );
            chat_modes_event(
                &engine,
                "owner",
                &crate::engine::ChatModes {
                    emote_only: true,
                    slow_seconds: Some(15),
                    ..Default::default()
                },
            );
            pin_event(&engine, "owner", true, "m-10", "Mod");

            let kick_view = table(&engine);
            assert_eq!(kick_view["coverage"]["list"], "partial_observed");
            assert_eq!(kick_view["coverage"]["actions"]["deleteMessage"], "official_api");
            assert_eq!(kick_view["coverage"]["actions"]["banList"], "dashboard_only");
            assert_eq!(
                kick_view["rows"][0]["cells"][5],
                tr("moderation.coverage_observed_partial")
            );

            let act_view = activity_table(&engine);
            let rows = act_view["rows"].as_array().unwrap();
            assert_eq!(rows.len(), 4);
            assert_eq!(rows[0]["cells"][1], tr("moderation.kick_activity_pin"));
            assert_eq!(rows[0]["cells"][5], tr("moderation.coverage_observed_live"));
            assert_eq!(rows[1]["cells"][1], tr("moderation.kick_activity_chat_modes"));
            assert_eq!(rows[2]["cells"][1], tr("moderation.activity_delete"));
            assert_eq!(rows[3]["cells"][1], tr("moderation.activity_timeout"));

            // Timeout rounds seconds up to whole minutes in local activity detail.
            let ban_kind = external_form(&engine, "moderation_kick_ban").unwrap().unwrap()["kind"]
                .as_str()
                .unwrap()
                .to_string();
            save_external(
                &engine,
                &ban_kind,
                json!({"user": "@viewer", "duration": 70, "reason": "Caps"})
                    .as_object()
                    .unwrap()
                    .clone(),
            )
            .unwrap()
            .unwrap();
            for _ in 0..10 {
                tokio::task::yield_now().await;
            }
            let latest = &activity_table(&engine)["rows"][0]["cells"];
            assert_eq!(latest[1], tr("moderation.activity_timeout"));
            assert_eq!(latest[2], "viewer");
            assert!(latest[4].as_str().unwrap().contains("2"));
            assert_eq!(latest[5], tr("moderation.coverage_local_action"));

            // Clear resets session activity.
            act(&engine, "kick_activity_clear", "").unwrap().unwrap();
            assert!(activity_table(&engine)["rows"].as_array().unwrap().is_empty());
        });
    }
}

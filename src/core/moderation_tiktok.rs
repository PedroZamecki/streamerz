//! TikTok LIVE moderation capability state and explicit native browser handoff.
//!
//! TikTok does not expose a verified official moderation API for LIVE mute/block actions or lists.
//! This module reports the truthful capability state of the opt-in browser extension, signed-in
//! account, and active LIVE room, and offers an explicit native handoff to TikTok's own controls
//! without performing automated moderation, exporting cookies, or calling unverified private APIs.

use super::view::column;
use crate::{
    automation::schema::{F, W},
    engine::Engine,
    i18n::{tr, trf},
    model::Obj,
    tiktok_bridge::{validate_tiktok_handle, HandoffError, HandoffTarget},
};
use serde_json::{json, Value};
use std::{cell::RefCell, rc::Rc, time::Duration};

const DOMAIN: &str = "moderation";
const HANDOFF_TIMEOUT: Duration = Duration::from_secs(10);

const HANDOFF_FIELDS: &[F] = &[
    (
        "target",
        "Action",
        W::Pick(&["Open LIVE controls", "Open user profile"]),
    ),
    ("user", "TikTok handle", W::Text),
];

/// Truthful capability state for TikTok LIVE moderation handoff.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Capability {
    Disabled,
    Disconnected,
    Loading,
    LoginRequired,
    ChannelMissing,
    ExtensionOutdated,
    OfflineHandoff,
    ReadyHandoff,
}

impl Capability {
    pub fn id(self) -> &'static str {
        match self {
            Self::Disabled => "disabled",
            Self::Disconnected => "disconnected",
            Self::Loading => "loading",
            Self::LoginRequired => "login_required",
            Self::ChannelMissing => "channel_missing",
            Self::ExtensionOutdated => "extension_outdated",
            Self::OfflineHandoff => "offline_handoff",
            Self::ReadyHandoff => "ready_handoff",
        }
    }

    fn health(self) -> &'static str {
        match self {
            Self::ReadyHandoff => "up",
            Self::OfflineHandoff => "standby",
            Self::Loading => "busy",
            Self::LoginRequired | Self::ExtensionOutdated => "attention",
            Self::Disabled | Self::Disconnected | Self::ChannelMissing => "off",
        }
    }

    pub fn can_handoff(self) -> bool {
        matches!(self, Self::OfflineHandoff | Self::ReadyHandoff)
    }

    fn status_text(self) -> String {
        match self {
            Self::Disabled => tr("moderation.tiktok_state_disabled").into(),
            Self::Disconnected => tr("moderation.tiktok_state_disconnected").into(),
            Self::Loading => tr("moderation.tiktok_state_loading").into(),
            Self::LoginRequired => tr("moderation.tiktok_state_login_required").into(),
            Self::ChannelMissing => tr("moderation.channel_missing").into(),
            Self::ExtensionOutdated => tr("moderation.tiktok_state_outdated").into(),
            Self::OfflineHandoff => tr("moderation.tiktok_state_offline").into(),
            Self::ReadyHandoff => tr("moderation.tiktok_state_ready").into(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct ContextStamp {
    channel: String,
    live: bool,
    room_id: Option<String>,
    account: String,
    serial: u64,
    session_epoch: u64,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum OutcomeKind {
    Done,
    HandedOff,
    Stale,
    Timeout,
    Failed,
}

impl OutcomeKind {
    fn id(self) -> &'static str {
        match self {
            Self::Done => "done",
            Self::HandedOff => "handed_off",
            Self::Stale => "stale",
            Self::Timeout => "timeout",
            Self::Failed => "failed",
        }
    }

    fn health(self) -> &'static str {
        match self {
            Self::Done | Self::HandedOff => "up",
            Self::Stale | Self::Timeout => "attention",
            Self::Failed => "down",
        }
    }
}

#[derive(Clone, Debug)]
struct OutcomeRecord {
    kind: OutcomeKind,
    url: String,
    target_user: String,
    reused_tab: Option<bool>,
    message: String,
    at: i64,
}

#[derive(Default)]
struct State {
    stamp: ContextStamp,
    generation: u64,
    busy: bool,
    outcome: Option<OutcomeRecord>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::default();
    static RIGHTS: RefCell<Rights> = RefCell::default();
}

/// What the signed-in account may do in the live being read, as TikTok's profile card said.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Rights {
    /// The room and account the answer was for: another room or account asks again.
    room: String,
    me: String,
    pub mute: bool,
    pub block: bool,
}

/// Our rights from a profile card's `user_attr`: a moderator (`is_admin`) with permission 2 mutes,
/// with 3 blocks (TikTok's live page reads them the same way).
fn rights_from(attr: &Value) -> (bool, bool) {
    if attr["is_admin"] != true && attr["is_super_admin"] != true {
        return (false, false);
    }
    let granted = |key: &str| {
        let value = &attr["admin_permissions"][key];
        value
            .as_i64()
            .or_else(|| value.as_str().and_then(|v| v.parse().ok()))
            .unwrap_or(0)
            > 0
    };
    (granted("2"), granted("3"))
}

/// What we may do in this live from the chat: the owner everything, a moderator what TikTok granted.
pub fn rights(engine: &Engine) -> (bool, bool) {
    let (role, me) = crate::roles::get("tiktok");
    if role == crate::roles::Role::Broadcaster {
        return (true, true);
    }
    let room = engine.tiktok().and_then(|t| t.room_id()).unwrap_or_default();
    RIGHTS.with_borrow(|r| {
        if r.room == room && r.me == me && !room.is_empty() {
            (r.mute, r.block)
        } else {
            (false, false)
        }
    })
}

/// [`rights`] for the account the chat knows, without the room (the chat asks per line; a new live
/// asks TikTok again and replaces it).
pub fn chat_rights() -> (bool, bool) {
    let (role, me) = crate::roles::get("tiktok");
    if role == crate::roles::Role::Broadcaster {
        return (true, true);
    }
    RIGHTS.with_borrow(|r| {
        if r.me == me && !me.is_empty() {
            (r.mute, r.block)
        } else {
            (false, false)
        }
    })
}

/// Dev mode: rights as if TikTok had granted them to `me`, so the chat can be tried without a live.
pub fn simulate_rights(me: &str, mute: bool, block: bool) {
    RIGHTS.with_borrow_mut(|r| {
        *r = Rights {
            room: String::new(),
            me: me.to_owned(),
            mute,
            block,
        }
    });
}

#[cfg(test)]
pub(crate) fn set_test_rights(engine: &Engine, mute: bool, block: bool) {
    let room = engine.tiktok().and_then(|t| t.room_id()).unwrap_or_default();
    let me = crate::roles::get("tiktok").1;
    RIGHTS.with_borrow_mut(|r| *r = Rights { room, me, mute, block });
}

/// Asks TikTok whether the signed-in account moderates the live being read (a viewer until it says),
/// and sets our TikTok role from it. Called when the live or the extension's account changes.
pub async fn settle(engine: &Rc<Engine>) {
    let me = engine.tiktok_bridge.uid();
    let room = engine.tiktok().and_then(|t| t.room_id()).unwrap_or_default();
    if me.is_empty() || room.is_empty() || !engine.tiktok_connected() || !engine.tiktok_bridge.ready() {
        return;
    }
    RIGHTS.with_borrow_mut(|r| *r = Rights::default());
    let card = match crate::tiktok_bridge::profile_card(engine, &me).await {
        Ok(card) => card,
        Err(why) => {
            crate::say(format!(
                "TikTok: couldn't check this account's moderator rights ({why})"
            ));
            return;
        }
    };
    let (mute, block) = rights_from(&card["user_attr"]);
    RIGHTS.with_borrow_mut(|r| {
        *r = Rights {
            room,
            me: me.clone(),
            mute,
            block,
        }
    });
    let (known, id) = crate::roles::get("tiktok");
    if id == me && known != crate::roles::Role::Broadcaster {
        let role = if mute || block {
            crate::roles::Role::Moderator
        } else {
            crate::roles::Role::Viewer
        };
        if crate::roles::set("tiktok", role, &me) && role.moderates() {
            crate::say("TikTok: this account is a moderator here".to_owned());
        }
    }
    crate::host::changed();
}

/// A moderation done from the chat, kept as the tab's last outcome.
fn record(target: &str, result: &Result<(), String>, done: String) {
    let at = crate::fmt::now_secs().min(i64::MAX as u64) as i64;
    let (kind, message) = match result {
        Ok(()) => (OutcomeKind::Done, done),
        Err(why) => (OutcomeKind::Failed, why.clone()),
    };
    STATE.with_borrow_mut(|state| {
        state.outcome = Some(OutcomeRecord {
            kind,
            url: String::new(),
            target_user: target.to_owned(),
            reused_tab: None,
            message,
            at,
        })
    });
    crate::host::changed();
}

/// A viewer's `sec_uid`: what their messages said (kept with the chatter), else TikTok's profile card.
async fn sec_uid(engine: &Rc<Engine>, user_id: &str) -> Result<String, String> {
    let seen = engine
        .chatter("tiktok", user_id)
        .and_then(|c| c.args.get("secUid").and_then(Value::as_str).map(str::to_owned))
        .filter(|s| !s.is_empty());
    if let Some(sec) = seen {
        return Ok(sec);
    }
    let card = crate::tiktok_bridge::profile_card(engine, user_id).await?;
    Ok(card["sec_uid"].as_str().unwrap_or_default().to_owned())
}

/// TikTok's mute choices as the chat offers them: (seconds, label), 0 being the whole live.
pub fn mute_choices() -> Value {
    json!([5, 30, 60, 300, 0].map(|secs| json!([secs, mute_label(secs)])))
}

fn mute_label(secs: u64) -> String {
    tr(match secs {
        5 => "chat.timeout_5s",
        30 => "chat.timeout_30s",
        60 => "chat.timeout_1m",
        300 => "chat.timeout_5m",
        _ => "chat.timeout_live",
    })
    .to_owned()
}

/// What the chat does to a TikTok viewer: mute (`Some(seconds)`, 0 the whole live), unmute, block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChatAct {
    Mute(u64),
    Unmute,
    Block,
}

/// Mutes, unmutes or blocks `user` (shown as `name`) in the live being read, if TikTok lets us.
pub async fn chat_act(engine: &Rc<Engine>, user_id: &str, name: &str, act: ChatAct) -> Result<(), String> {
    let (mute, block) = rights(engine);
    let allowed = match act {
        ChatAct::Mute(_) | ChatAct::Unmute => mute,
        ChatAct::Block => block,
    };
    let result = if !allowed {
        Err(tr("moderation.tiktok_no_rights").to_string())
    } else if user_id.is_empty() {
        Err(tr("moderation.tiktok_select").to_string())
    } else {
        match sec_uid(engine, user_id).await {
            Err(why) => Err(why),
            Ok(sec) => match act {
                ChatAct::Mute(secs) => crate::tiktok_bridge::mute(engine, user_id, &sec, secs).await,
                ChatAct::Unmute => crate::tiktok_bridge::unmute(engine, user_id, &sec).await,
                ChatAct::Block => crate::tiktok_bridge::block(engine, user_id, &sec).await,
            },
        }
    };
    let done = match act {
        ChatAct::Mute(secs) => match crate::tiktok_bridge::mute_seconds(secs) {
            0 => trf("moderation.tiktok_done_mute_live", &[("user", name)]),
            secs => trf(
                "moderation.tiktok_done_mute",
                &[("user", name), ("time", &mute_label(secs))],
            ),
        },
        ChatAct::Unmute => trf("moderation.tiktok_done_unmute", &[("user", name)]),
        ChatAct::Block => trf("moderation.tiktok_done_block", &[("user", name)]),
    };
    record(name, &result, done);
    result
}

#[cfg(test)]
thread_local! {
    static TEST_ROOM: RefCell<Option<(bool, Option<String>)>> = const { RefCell::new(None) };
    static TEST_TIMEOUT: RefCell<Option<Duration>> = const { RefCell::new(None) };
}

fn live_room(engine: &Engine) -> (bool, Option<String>) {
    #[cfg(test)]
    if let Some(override_room) = TEST_ROOM.with_borrow(|r| r.clone()) {
        return override_room;
    }
    let room_id = engine.tiktok().and_then(|t| t.room_id());
    let live = engine.tiktok_connected() && room_id.is_some();
    (live, room_id)
}

fn handoff_timeout() -> Duration {
    #[cfg(test)]
    if let Some(timeout) = TEST_TIMEOUT.with_borrow(|t| *t) {
        return timeout;
    }
    HANDOFF_TIMEOUT
}

fn context_stamp(engine: &Engine) -> ContextStamp {
    let channel = crate::tiktok::clean_tiktok_channel(&engine.config().tiktok.channel);
    let (live, room_id) = live_room(engine);
    let bridge = &engine.tiktok_bridge;
    ContextStamp {
        channel,
        live,
        room_id,
        account: bridge.user(),
        serial: bridge.serial(),
        session_epoch: bridge.session_epoch(),
    }
}

fn fingerprint(stamp: &ContextStamp) -> String {
    use sha2::{Digest, Sha256};
    let bytes = serde_json::to_vec(&(
        &stamp.channel,
        stamp.live,
        &stamp.room_id,
        &stamp.account,
        stamp.serial,
        stamp.session_epoch,
    ))
    .unwrap_or_default();
    crate::fmt::hex(&Sha256::digest(bytes))
}

fn evaluate(engine: &Engine) -> (Capability, ContextStamp) {
    let stamp = context_stamp(engine);
    let set_up = crate::tiktok_bridge::set_up(&engine.config());
    let bridge = &engine.tiktok_bridge;
    let cap = if !set_up {
        Capability::Disabled
    } else if !bridge.is_connected() {
        Capability::Disconnected
    } else if bridge.login_required() || (bridge.ready() && stamp.account.is_empty()) {
        Capability::LoginRequired
    } else if !bridge.ready() {
        Capability::Loading
    } else if stamp.channel.is_empty() {
        Capability::ChannelMissing
    } else if !bridge.supports_moderation_handoff() {
        Capability::ExtensionOutdated
    } else if stamp.live {
        Capability::ReadyHandoff
    } else {
        Capability::OfflineHandoff
    };
    (cap, stamp)
}

fn sync_state(stamp: &ContextStamp) {
    STATE.with_borrow_mut(|state| {
        if state.stamp != *stamp {
            let was_busy = state.busy;
            state.stamp = stamp.clone();
            state.generation = state.generation.wrapping_add(1);
            state.busy = false;
            if was_busy {
                state.outcome = Some(OutcomeRecord {
                    kind: OutcomeKind::Stale,
                    url: String::new(),
                    target_user: String::new(),
                    reused_tab: None,
                    message: tr("moderation.tiktok_stale").into(),
                    at: crate::fmt::now_secs().min(i64::MAX as u64) as i64,
                });
            } else {
                state.outcome = None;
            }
        }
    });
}

fn finish_handoff(
    engine: &Engine,
    expected_stamp: &ContextStamp,
    generation: u64,
    target_user: String,
    result: Result<crate::tiktok_bridge::HandoffOutcome, HandoffError>,
) {
    let current = context_stamp(engine);
    let now = crate::fmt::now_secs().min(i64::MAX as u64) as i64;
    let record = if current != *expected_stamp {
        OutcomeRecord {
            kind: OutcomeKind::Stale,
            url: String::new(),
            target_user,
            reused_tab: None,
            message: tr("moderation.tiktok_stale").into(),
            at: now,
        }
    } else {
        match result {
            Ok(outcome) => OutcomeRecord {
                kind: OutcomeKind::HandedOff,
                url: outcome.url,
                target_user,
                reused_tab: Some(outcome.reused_tab),
                message: tr(if outcome.reused_tab {
                    "moderation.tiktok_handoff_focused"
                } else {
                    "moderation.tiktok_handoff_opened"
                })
                .into(),
                at: now,
            },
            Err(HandoffError::StaleSession) => OutcomeRecord {
                kind: OutcomeKind::Stale,
                url: String::new(),
                target_user,
                reused_tab: None,
                message: tr("moderation.tiktok_stale").into(),
                at: now,
            },
            Err(HandoffError::Timeout) => OutcomeRecord {
                kind: OutcomeKind::Timeout,
                url: String::new(),
                target_user,
                reused_tab: None,
                message: tr("moderation.tiktok_timeout").into(),
                at: now,
            },
            Err(HandoffError::NotConnected) => OutcomeRecord {
                kind: OutcomeKind::Failed,
                url: String::new(),
                target_user,
                reused_tab: None,
                message: tr("moderation.tiktok_state_disconnected").into(),
                at: now,
            },
            Err(HandoffError::UnsupportedExtension) => OutcomeRecord {
                kind: OutcomeKind::Failed,
                url: String::new(),
                target_user,
                reused_tab: None,
                message: tr("moderation.tiktok_state_outdated").into(),
                at: now,
            },
            Err(HandoffError::LoginRequired) => OutcomeRecord {
                kind: OutcomeKind::Failed,
                url: String::new(),
                target_user,
                reused_tab: None,
                message: tr("moderation.tiktok_state_login_required").into(),
                at: now,
            },
            Err(HandoffError::InvalidTarget) => OutcomeRecord {
                kind: OutcomeKind::Failed,
                url: String::new(),
                target_user,
                reused_tab: None,
                message: tr("moderation.tiktok_handoff_invalid").into(),
                at: now,
            },
            Err(HandoffError::Failed(error)) => OutcomeRecord {
                kind: OutcomeKind::Failed,
                url: String::new(),
                target_user,
                reused_tab: None,
                message: error,
                at: now,
            },
        }
    };
    STATE.with_borrow_mut(|state| {
        if state.stamp != current {
            state.stamp = current;
            state.generation = state.generation.wrapping_add(1);
            state.busy = false;
            state.outcome = Some(record);
            return;
        }
        if state.generation != generation {
            return;
        }
        state.busy = false;
        state.outcome = Some(record);
    });
    crate::host::changed();
}

fn trigger_handoff(engine: &Rc<Engine>, target: HandoffTarget) -> Result<Value, String> {
    let (cap, stamp) = evaluate(engine);
    sync_state(&stamp);
    if !cap.can_handoff() {
        return Err(cap.status_text());
    }
    let Some(clean_channel) = validate_tiktok_handle(&stamp.channel) else {
        return Err(tr("moderation.tiktok_handoff_invalid").into());
    };
    let target_user = match &target {
        HandoffTarget::Live => String::new(),
        HandoffTarget::UserProfile(raw) => match validate_tiktok_handle(raw) {
            Some(clean) => clean,
            None => return Err(tr("moderation.tiktok_handoff_invalid").into()),
        },
    };
    let target = match target {
        HandoffTarget::Live => HandoffTarget::Live,
        HandoffTarget::UserProfile(_) => HandoffTarget::UserProfile(target_user.clone()),
    };
    if STATE.with_borrow(|s| s.busy && s.stamp == stamp) {
        return Err(tr("moderation.working").into());
    }
    let generation = STATE.with_borrow_mut(|state| {
        state.stamp = stamp.clone();
        state.generation = state.generation.wrapping_add(1);
        state.busy = true;
        state.outcome = None;
        state.generation
    });
    let timeout = handoff_timeout();
    let engine = engine.clone();
    crate::host::changed();
    tokio::task::spawn_local(async move {
        let result = engine
            .tiktok_bridge
            .open_moderation_handoff(&clean_channel, target, timeout)
            .await;
        finish_handoff(&engine, &stamp, generation, target_user, result);
    });
    Ok(json!({"accepted": true}))
}

pub fn external_fields(kind: &str) -> Option<&'static [F]> {
    let base = kind.split_once(':').map_or(kind, |(base, _)| base);
    (base == "moderation_tiktok_handoff").then_some(HANDOFF_FIELDS)
}

pub fn external_form(engine: &Rc<Engine>, kind: &str) -> Option<Result<Value, String>> {
    let (base, expected) = kind
        .split_once(':')
        .map_or((kind, None), |(base, hash)| (base, Some(hash)));
    if base != "moderation_tiktok_handoff" {
        return None;
    }
    let (cap, stamp) = evaluate(engine);
    sync_state(&stamp);
    let hash = fingerprint(&stamp);
    if expected.is_some_and(|expected| expected != hash) {
        return Some(Err(tr("moderation.tiktok_stale").into()));
    }
    if !cap.can_handoff() {
        return Some(Err(cap.status_text()));
    }
    let item = json!({"target": 0, "user": ""});
    let labels = [
        tr("moderation.cross_action").to_string(),
        tr("moderation.tiktok_handle").to_string(),
    ];
    let fields: Vec<Value> = HANDOFF_FIELDS
        .iter()
        .zip(labels)
        .map(|((key, _, widget), label)| {
            let mut field = json!({
                "key": key,
                "label": label,
                "widget": widget,
                "holds": widget.about(),
                "value": crate::automation::edits::shown(widget, item.get(*key))
            });
            if *key == "target" {
                field["widget"]["options"] = json!([
                    tr("moderation.tiktok_target_live"),
                    tr("moderation.tiktok_target_profile")
                ]);
            }
            field
        })
        .collect();
    Some(Ok(json!({
        "kind": format!("moderation_tiktok_handoff:{hash}"),
        "title": tr("moderation.tiktok_handoff_target"),
        "okLabel": tr("moderation.tiktok_handoff"),
        "json": false,
        "notes": [
            tr("moderation.tiktok_handoff_form_note"),
            tr("moderation.tiktok_mute_detail")
        ],
        "new": item,
        "item": item,
        "fields": fields
    })))
}

pub fn save_external(engine: &Rc<Engine>, kind: &str, item: Obj) -> Option<Result<Value, String>> {
    let (base, expected) = kind
        .split_once(':')
        .map_or((kind, None), |(base, hash)| (base, Some(hash)));
    if base != "moderation_tiktok_handoff" {
        return None;
    }
    let (_, stamp) = evaluate(engine);
    sync_state(&stamp);
    if expected != Some(fingerprint(&stamp).as_str()) {
        return Some(Err(tr("moderation.tiktok_stale").into()));
    }
    let target_choice = item.get("target").and_then(Value::as_u64);
    let user = item
        .get("user")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim()
        .to_string();
    let target = match target_choice {
        Some(0) => HandoffTarget::Live,
        Some(1) => {
            let Some(clean) = validate_tiktok_handle(&user) else {
                return Some(Err(tr("moderation.tiktok_handoff_invalid").into()));
            };
            HandoffTarget::UserProfile(clean)
        }
        _ => return Some(Err(tr("moderation.tiktok_handoff_invalid").into())),
    };
    Some(trigger_handoff(engine, target))
}

pub fn act(engine: &Rc<Engine>, action: &str, _item_id: &str) -> Option<Result<Value, String>> {
    match action {
        "tiktok_handoff" => Some(trigger_handoff(engine, HandoffTarget::Live)),
        "tiktok_open" => {
            let channel = crate::tiktok::clean_tiktok_channel(&engine.config().tiktok.channel);
            if channel.is_empty() {
                return Some(Err(tr("moderation.channel_missing").into()));
            }
            let Some(clean) = validate_tiktok_handle(&channel) else {
                return Some(Err(tr("moderation.tiktok_handoff_invalid").into()));
            };
            let url = format!("https://www.tiktok.com/@{}/live", crate::commands::url_encode(&clean));
            crate::oauth::open_browser(&url);
            Some(Ok(json!({"opened": true, "url": url})))
        }
        _ => None,
    }
}

pub fn table(engine: &Rc<Engine>) -> Value {
    let (cap, stamp) = evaluate(engine);
    sync_state(&stamp);
    let set_up = crate::tiktok_bridge::set_up(&engine.config());
    let bridge = &engine.tiktok_bridge;
    let is_owner =
        !stamp.account.is_empty() && !stamp.channel.is_empty() && stamp.account.eq_ignore_ascii_case(&stamp.channel);
    let version = bridge.version();

    let (ext_health, ext_state, ext_detail) = if !set_up {
        (
            "off",
            tr("moderation.tiktok_state_disabled").to_string(),
            tr("moderation.tiktok_extension_setup").to_string(),
        )
    } else if !bridge.is_connected() {
        let detail = if !bridge.refused().is_empty() {
            bridge.refused()
        } else {
            tr("moderation.tiktok_extension_disconnected").to_string()
        };
        ("off", tr("moderation.tiktok_state_disconnected").to_string(), detail)
    } else if !bridge.supports_moderation_handoff() {
        (
            "attention",
            tr("moderation.tiktok_state_outdated").to_string(),
            if version.is_empty() {
                tr("moderation.tiktok_extension_outdated_detail").to_string()
            } else {
                trf("moderation.tiktok_extension_version", &[("version", &version)])
            },
        )
    } else if !bridge.ready() && !bridge.login_required() {
        (
            "busy",
            tr("moderation.tiktok_state_loading").to_string(),
            if version.is_empty() {
                tr("moderation.tiktok_state_loading").to_string()
            } else {
                trf("moderation.tiktok_extension_version", &[("version", &version)])
            },
        )
    } else {
        (
            "up",
            tr("moderation.tiktok_extension_connected").to_string(),
            if version.is_empty() {
                tr("moderation.tiktok_extension_connected").to_string()
            } else {
                trf("moderation.tiktok_extension_version", &[("version", &version)])
            },
        )
    };

    let (acct_health, acct_state, acct_detail) = if !bridge.is_connected() {
        (
            "off",
            tr("moderation.unavailable").to_string(),
            tr("moderation.tiktok_extension_disconnected").to_string(),
        )
    } else if bridge.login_required() || (bridge.ready() && stamp.account.is_empty()) {
        (
            "attention",
            tr("moderation.tiktok_state_login_required").to_string(),
            tr("moderation.tiktok_login_detail").to_string(),
        )
    } else if !bridge.ready() {
        (
            "busy",
            tr("moderation.tiktok_state_loading").to_string(),
            tr("moderation.tiktok_state_loading").to_string(),
        )
    } else if is_owner {
        (
            "up",
            format!("@{}", stamp.account),
            tr("moderation.tiktok_role_owner").to_string(),
        )
    } else {
        (
            "standby",
            format!("@{}", stamp.account),
            tr("moderation.tiktok_role_other").to_string(),
        )
    };

    let (room_health, room_state, room_detail) = if stamp.channel.is_empty() {
        (
            "off",
            tr("moderation.channel_missing").to_string(),
            tr("moderation.channel_missing").to_string(),
        )
    } else if stamp.live {
        let room = stamp.room_id.as_deref().unwrap_or_default();
        (
            "up",
            tr("moderation.tiktok_room_live").to_string(),
            trf(
                "moderation.tiktok_room_detail",
                &[("channel", &stamp.channel), ("room", room)],
            ),
        )
    } else {
        (
            "standby",
            tr("moderation.tiktok_room_offline").to_string(),
            trf("moderation.tiktok_room_offline_detail", &[("channel", &stamp.channel)]),
        )
    };

    let handoff_cell = json!({
        "health": if cap.can_handoff() { "standby" } else { "off" },
        "text": tr("moderation.native_handoff")
    });
    // From the chat when TikTok lets this account do it in the live being read, else in TikTok.
    let (can_mute, can_block) = if stamp.live { rights(engine) } else { (false, false) };
    let in_chat = |can: bool| {
        if can {
            (
                json!({"health": "up", "text": tr("moderation.tiktok_in_chat")}),
                tr("moderation.coverage_in_chat"),
            )
        } else {
            (handoff_cell.clone(), tr("moderation.coverage_native_handoff"))
        }
    };
    let (mute_cell, mute_coverage) = in_chat(can_mute);
    let (block_cell, block_coverage) = in_chat(can_block);

    let mut rows = vec![
        json!({
            "id": "browser_integration",
            "name": tr("moderation.tiktok_cap_extension"),
            "enabled": true,
            "cells": [
                tr("moderation.tiktok_cap_extension"),
                {"health": ext_health, "text": ext_state},
                tr("moderation.coverage_browser_opt_in"),
                ext_detail
            ]
        }),
        json!({
            "id": "signed_in_account",
            "name": tr("moderation.tiktok_cap_account"),
            "enabled": true,
            "cells": [
                tr("moderation.tiktok_cap_account"),
                {"health": acct_health, "text": acct_state},
                tr("moderation.coverage_browser_session"),
                acct_detail
            ]
        }),
        json!({
            "id": "live_room",
            "name": tr("moderation.tiktok_cap_room"),
            "enabled": true,
            "cells": [
                tr("moderation.tiktok_cap_room"),
                {"health": room_health, "text": room_state},
                tr("moderation.coverage_observed_session"),
                room_detail
            ]
        }),
        json!({
            "id": "mute_block_lists",
            "name": tr("moderation.tiktok_cap_lists"),
            "enabled": true,
            "cells": [
                tr("moderation.tiktok_cap_lists"),
                {"health": "off", "text": tr("moderation.unavailable")},
                tr("moderation.coverage_unavailable"),
                tr("moderation.tiktok_lists_detail")
            ]
        }),
        json!({
            "id": "mute_user",
            "name": tr("moderation.tiktok_cap_mute"),
            "enabled": true,
            "cells": [
                tr("moderation.tiktok_cap_mute"),
                mute_cell,
                mute_coverage,
                tr("moderation.tiktok_mute_detail")
            ]
        }),
        json!({
            "id": "block_user",
            "name": tr("moderation.tiktok_cap_block"),
            "enabled": true,
            "cells": [
                tr("moderation.tiktok_cap_block"),
                block_cell,
                block_coverage,
                tr("moderation.tiktok_block_detail")
            ]
        }),
    ];

    let (busy, outcome_json, status) = STATE.with_borrow(|state| {
        let outcome_json = state.outcome.as_ref().map(|o| {
            json!({
                "kind": o.kind.id(),
                "message": o.message,
                "url": o.url,
                "targetUser": o.target_user,
                "reusedTab": o.reused_tab,
                "at": o.at
            })
        });
        if let Some(o) = &state.outcome {
            let detail = if o.url.is_empty() {
                o.message.clone()
            } else {
                format!("{} ({})", o.message, o.url)
            };
            rows.push(json!({
                "id": "last_handoff",
                "name": tr("moderation.tiktok_cap_outcome"),
                "enabled": true,
                "cells": [
                    tr("moderation.tiktok_cap_outcome"),
                    {"health": o.kind.health(), "text": o.message},
                    crate::fmt::shown_when(o.at),
                    detail
                ]
            }));
        }
        let status = if state.busy {
            json!({"health": "busy", "text": tr("moderation.working")})
        } else if let Some(o) = &state.outcome {
            json!({"health": o.kind.health(), "text": o.message})
        } else {
            json!({"health": cap.health(), "text": cap.status_text()})
        };
        (state.busy, outcome_json.unwrap_or(Value::Null), status)
    });

    let handoff_enabled = cap.can_handoff() && !busy;
    let handoff_tip = if busy {
        Some(tr("moderation.working"))
    } else if !cap.can_handoff() {
        Some(match cap {
            Capability::Disabled => tr("moderation.tiktok_state_disabled"),
            Capability::Disconnected => tr("moderation.tiktok_state_disconnected"),
            Capability::Loading => tr("moderation.tiktok_state_loading"),
            Capability::LoginRequired => tr("moderation.tiktok_state_login_required"),
            Capability::ChannelMissing => tr("moderation.channel_missing"),
            Capability::ExtensionOutdated => tr("moderation.tiktok_state_outdated"),
            Capability::OfflineHandoff | Capability::ReadyHandoff => "",
        })
    } else {
        None
    };

    json!({
        "kind": "moderation_tiktok",
        "domain": DOMAIN,
        "title": "TikTok",
        "showTitle": true,
        "icon": "shield",
        "intro": tr("moderation.tiktok_note"),
        "status": status,
        "capability": {
            "state": cap.id(),
            "optInEnabled": set_up,
            "extensionConnected": bridge.is_connected(),
            "extensionReady": bridge.ready(),
            "extensionSupportsHandoff": bridge.supports_moderation_handoff(),
            "loginRequired": bridge.login_required(),
            "signedInAccount": stamp.account,
            "channel": stamp.channel,
            "isChannelOwner": is_owner,
            "live": stamp.live,
            "roomId": stamp.room_id,
            "automatedModeration": false,
            "chatMute": can_mute,
            "chatBlock": can_block,
            "listApiAvailable": false,
            "nativeHandoffAvailable": cap.can_handoff()
        },
        "outcome": outcome_json,
        "columns": [
            column("capability", "moderation.tiktok_capability", 210),
            column("state", "moderation.type", 170),
            column("coverage", "moderation.coverage", 170),
            column("detail", "moderation.detail", 320)
        ],
        "rows": rows,
        "empty": tr("moderation.tiktok_empty"),
        "search": false,
        "actions": [
            {
                "id": "tiktok_handoff",
                "label": tr("moderation.tiktok_handoff"),
                "icon": "external-link",
                "needs": "none",
                "top": true,
                "enabled": handoff_enabled,
                "tip": handoff_tip
            },
            {
                "id": "tiktok_handoff_form",
                "entity": "moderation_tiktok_handoff",
                "label": tr("moderation.tiktok_handoff_target"),
                "icon": "user",
                "needs": "none",
                "top": true,
                "enabled": handoff_enabled,
                "tip": handoff_tip
            },
            {
                "id": "tiktok_open",
                "label": tr("moderation.tiktok_open"),
                "icon": "globe",
                "needs": "none",
                "top": true,
                "enabled": !stamp.channel.is_empty(),
                "tip": stamp.channel.is_empty().then(|| tr("moderation.channel_missing"))
            }
        ]
    })
}

#[cfg(test)]
pub(crate) fn reset_test_state() {
    STATE.with_borrow_mut(|s| *s = State::default());
    TEST_ROOM.with_borrow_mut(|r| *r = None);
    TEST_TIMEOUT.with_borrow_mut(|t| *t = None);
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
        }
    }

    fn configured_engine(channel: &str) -> Rc<Engine> {
        let engine = crate::engine::tests::engine(json!({"actions": []}));
        engine.change(|c| {
            c.tiktok.bridge_token = "ab".repeat(32);
            c.tiktok.channel = channel.into();
        });
        engine
    }

    #[test]
    fn our_rights_are_read_the_way_tiktoks_live_page_reads_them() {
        assert_eq!(rights_from(&json!({})), (false, false), "not a moderator");
        assert_eq!(
            rights_from(&json!({"is_admin": true, "admin_permissions": {"2": 1, "3": 0}})),
            (true, false)
        );
        assert_eq!(
            rights_from(&json!({"is_admin": true, "admin_permissions": {"2": "1", "3": "1"}})),
            (true, true)
        );
        assert_eq!(
            rights_from(&json!({"is_admin": false, "admin_permissions": {"2": 1}})),
            (false, false),
            "permissions without the moderator mark count for nothing"
        );
    }

    #[test]
    fn capability_states_reflect_extension_account_and_room_honestly() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let _guard = TestGuard::new();
        crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(json!({"actions": []}));
            assert_eq!(table(&engine)["capability"]["state"], "disabled");
            assert_eq!(table(&engine)["capability"]["automatedModeration"], false);
            assert_eq!(table(&engine)["capability"]["listApiAvailable"], false);

            engine.change(|c| c.tiktok.bridge_token = "ab".repeat(32));
            assert_eq!(table(&engine)["capability"]["state"], "disconnected");

            let _rx = engine.tiktok_bridge.test_handoff_link(false, false, "", true);
            assert_eq!(table(&engine)["capability"]["state"], "loading");

            let _rx = engine.tiktok_bridge.test_handoff_link(true, true, "", true);
            assert_eq!(table(&engine)["capability"]["state"], "login_required");

            let _rx = engine.tiktok_bridge.test_handoff_link(true, false, "owner", true);
            assert_eq!(table(&engine)["capability"]["state"], "channel_missing");

            engine.change(|c| c.tiktok.channel = "owner".into());
            let _rx = engine.tiktok_bridge.test_handoff_link(true, false, "owner", false);
            assert_eq!(table(&engine)["capability"]["state"], "extension_outdated");

            let _rx = engine.tiktok_bridge.test_handoff_link(true, false, "owner", true);
            TEST_ROOM.with_borrow_mut(|r| *r = Some((false, None)));
            let offline = table(&engine);
            assert_eq!(offline["capability"]["state"], "offline_handoff");
            assert_eq!(offline["capability"]["nativeHandoffAvailable"], true);
            assert_eq!(offline["capability"]["isChannelOwner"], true);

            TEST_ROOM.with_borrow_mut(|r| *r = Some((true, Some("777".into()))));
            let live = table(&engine);
            assert_eq!(live["capability"]["state"], "ready_handoff");
            assert_eq!(live["capability"]["roomId"], "777");
            assert_eq!(live["capability"]["isChannelOwner"], true);

            let _rx = engine.tiktok_bridge.test_handoff_link(true, false, "moduser", true);
            let as_mod = table(&engine);
            assert_eq!(as_mod["capability"]["state"], "ready_handoff");
            assert_eq!(as_mod["capability"]["isChannelOwner"], false);
            assert_eq!(as_mod["capability"]["signedInAccount"], "moduser");
        });
    }

    #[test]
    fn native_handoff_reports_explicit_outcomes_and_reused_tabs() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let _guard = TestGuard::new();
        crate::engine::tests::run(async {
            let engine = configured_engine("creator");
            TEST_ROOM.with_borrow_mut(|r| *r = Some((true, Some("9001".into()))));
            let mut rx = engine.tiktok_bridge.test_handoff_link(true, false, "creator", true);

            assert_eq!(act(&engine, "tiktok_handoff", "").unwrap().unwrap()["accepted"], true);
            assert_eq!(table(&engine)["status"]["health"], "busy");
            assert!(
                act(&engine, "tiktok_handoff", "").unwrap().is_err(),
                "reject concurrent handoff"
            );

            let raw = rx.recv().await.unwrap();
            let req: Value = serde_json::from_str(&raw).unwrap();
            assert_eq!(req["op"], "moderation_handoff");
            assert_eq!(req["channel"], "creator");
            assert_eq!(req["target"], "live");
            let id = req["id"].as_u64().unwrap();
            assert!(engine.tiktok_bridge.test_reply(
                id,
                json!({"id": id, "ok": true, "reused": true, "url": "https://www.tiktok.com/@creator/live"})
            ));
            for _ in 0..10 {
                tokio::task::yield_now().await;
            }
            let view = table(&engine);
            assert_eq!(view["outcome"]["kind"], "handed_off");
            assert_eq!(view["outcome"]["reusedTab"], true);
            assert_eq!(view["outcome"]["url"], "https://www.tiktok.com/@creator/live");
            assert_eq!(view["status"]["health"], "up");
            assert_eq!(view["status"]["text"], tr("moderation.tiktok_handoff_focused"));
            assert!(view["rows"]
                .as_array()
                .unwrap()
                .iter()
                .any(|row| row["id"] == "last_handoff"));
        });
    }

    #[test]
    fn handoff_timeout_records_explicit_timeout_outcome_without_retry() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let _guard = TestGuard::new();
        crate::engine::tests::run(async {
            let engine = configured_engine("creator");
            TEST_ROOM.with_borrow_mut(|r| *r = Some((true, Some("9001".into()))));
            TEST_TIMEOUT.with_borrow_mut(|t| *t = Some(Duration::from_millis(20)));
            let mut rx = engine.tiktok_bridge.test_handoff_link(true, false, "creator", true);

            act(&engine, "tiktok_handoff", "").unwrap().unwrap();
            let _ = rx.recv().await.unwrap();
            tokio::time::sleep(Duration::from_millis(45)).await;
            for _ in 0..5 {
                tokio::task::yield_now().await;
            }
            let view = table(&engine);
            assert_eq!(view["outcome"]["kind"], "timeout");
            assert_eq!(view["status"]["health"], "attention");
            assert_eq!(view["status"]["text"], tr("moderation.tiktok_timeout"));
            assert!(rx.try_recv().is_err(), "timeout must never trigger an automatic retry");
        });
    }

    #[test]
    fn stale_session_room_account_and_channel_changes_invalidate_forms_and_inflight_handoffs() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let _guard = TestGuard::new();
        crate::engine::tests::run(async {
            let engine = configured_engine("creator");
            TEST_ROOM.with_borrow_mut(|r| *r = Some((true, Some("100".into()))));
            let mut rx = engine.tiktok_bridge.test_handoff_link(true, false, "creator", true);

            // 1. Room change invalidates an open handoff form fingerprint.
            let form = external_form(&engine, "moderation_tiktok_handoff").unwrap().unwrap();
            let kind = form["kind"].as_str().unwrap().to_string();
            TEST_ROOM.with_borrow_mut(|r| *r = Some((true, Some("200".into()))));
            assert!(external_form(&engine, &kind).unwrap().is_err());
            assert!(save_external(
                &engine,
                &kind,
                json!({"target": 0, "user": ""}).as_object().unwrap().clone()
            )
            .unwrap()
            .is_err());

            // 2. Session epoch change invalidates an open form fingerprint.
            let form = external_form(&engine, "moderation_tiktok_handoff").unwrap().unwrap();
            let kind = form["kind"].as_str().unwrap().to_string();
            engine.tiktok_bridge.test_bump_session_epoch();
            assert!(save_external(
                &engine,
                &kind,
                json!({"target": 0, "user": ""}).as_object().unwrap().clone()
            )
            .unwrap()
            .is_err());

            // 3. Account change invalidates an open form fingerprint.
            let form = external_form(&engine, "moderation_tiktok_handoff").unwrap().unwrap();
            let kind = form["kind"].as_str().unwrap().to_string();
            engine.tiktok_bridge.test_account("other_mod", "55");
            assert!(save_external(
                &engine,
                &kind,
                json!({"target": 0, "user": ""}).as_object().unwrap().clone()
            )
            .unwrap()
            .is_err());

            // 4. Channel change invalidates an open form fingerprint.
            let form = external_form(&engine, "moderation_tiktok_handoff").unwrap().unwrap();
            let kind = form["kind"].as_str().unwrap().to_string();
            engine.change(|c| c.tiktok.channel = "another_channel".into());
            assert!(save_external(
                &engine,
                &kind,
                json!({"target": 0, "user": ""}).as_object().unwrap().clone()
            )
            .unwrap()
            .is_err());

            // 5. In-flight handoff with room change mid-flight produces an explicit stale outcome.
            let form = external_form(&engine, "moderation_tiktok_handoff").unwrap().unwrap();
            let kind = form["kind"].as_str().unwrap().to_string();
            let valid_profile = json!({"target": 1, "user": "@viewer_1"}).as_object().unwrap().clone();
            assert!(save_external(&engine, &kind, valid_profile).unwrap().is_ok());
            let raw = rx.recv().await.unwrap();
            let req: Value = serde_json::from_str(&raw).unwrap();
            assert_eq!(req["target"], "user_profile");
            assert_eq!(req["user"], "viewer_1");
            let id = req["id"].as_u64().unwrap();
            TEST_ROOM.with_borrow_mut(|r| *r = Some((true, Some("300".into()))));
            assert!(engine.tiktok_bridge.test_reply(
                id,
                json!({"id": id, "ok": true, "reused": false, "url": "https://www.tiktok.com/@viewer_1"})
            ));
            for _ in 0..10 {
                tokio::task::yield_now().await;
            }
            let view = table(&engine);
            assert_eq!(view["outcome"]["kind"], "stale");
            assert_eq!(view["status"]["health"], "attention");
            assert_eq!(view["status"]["text"], tr("moderation.tiktok_stale"));

            // 6. Invalid user profile handle is rejected before contacting extension.
            let form = external_form(&engine, "moderation_tiktok_handoff").unwrap().unwrap();
            let kind = form["kind"].as_str().unwrap().to_string();
            assert!(save_external(
                &engine,
                &kind,
                json!({"target": 1, "user": "../evil"}).as_object().unwrap().clone()
            )
            .unwrap()
            .is_err());
            assert!(rx.try_recv().is_err());
        });
    }
}

//! Moderation rules: a phrase that deletes the message, times out or bans its sender by itself.
//!
//! The rules are off, previewed (each match is listed and nothing is done) or enforced. Off costs one
//! check per message. A match is acted on through the same requests as the chat's own buttons, at most
//! a few a second per platform, and once a minute per person, so a flood of the same spam doesn't turn
//! into a flood of requests.
use super::pages::{button, button_if, confirm, danger};
use super::view::column;
use crate::{
    automation::schema::{F, W},
    commands::Chat,
    engine::{
        chatlog::{Line, Moderate},
        Engine,
    },
    i18n::{tr, trf},
    model::Obj,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    cell::RefCell,
    collections::{HashMap, VecDeque},
    rc::Rc,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    #[default]
    Off,
    Preview,
    Enforce,
}

/// Where the phrase has to be.
pub const WHOLE: u8 = 0;
pub const ANYWHERE: u8 = 1;
pub const START: u8 = 2;
/// What a match does.
pub const DELETE: u8 = 0;
pub const TIMEOUT: u8 = 1;
pub const BAN: u8 = 2;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rule {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    pub text: String,
    /// WHOLE, ANYWHERE or START.
    pub matching: u8,
    /// DELETE, TIMEOUT or BAN.
    pub action: u8,
    /// A timeout's length, in seconds.
    pub duration: u64,
    pub twitch: bool,
    pub kick: bool,
    pub youtube: bool,
    /// TikTok can't delete a message: a rule there mutes (time out) or blocks (ban).
    pub tiktok: bool,
    pub exempt_vip: bool,
    pub exempt_subscribers: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rules {
    pub mode: Mode,
    pub rules: Vec<Rule>,
}

impl Rules {
    pub fn is_empty(&self) -> bool {
        self.mode == Mode::Off && self.rules.is_empty()
    }
}

/// Requests a platform may be sent in a burst, and how many more a second after it.
const BURST: f64 = 20.;
const PER_SECOND: f64 = 2.;
/// A person acted on isn't acted on again for this long (their next lines are the same spam).
const AGAIN: Duration = Duration::from_secs(60);
/// The people remembered for that, at most.
const REMEMBERED: usize = 1024;
/// The matches listed on the page, newest first.
const LOG: usize = 200;
/// Platform limits for a timeout, in seconds.
const TWITCH_MOST: u64 = 1_209_600;
const KICK_MOST: u64 = 604_800;
const YOUTUBE_MOST: u64 = crate::youtube::MAX_TIMEOUT;

#[derive(Default)]
struct State {
    next_id: u64,
    log: VecDeque<Value>,
    /// Per platform: tokens left and when they were last counted.
    budget: HashMap<&'static str, (f64, Instant)>,
    /// "platform:user id": when they were last acted on.
    acted: HashMap<String, Instant>,
    /// The same for what Preview listed (kept apart: a preview doesn't spare anyone from Enforce, and
    /// switching modes doesn't forget who was just timed out).
    previewed: HashMap<String, Instant>,
}
thread_local! { static STATE: RefCell<State> = RefCell::default(); }

fn record(platform: &str, user: &str, text: &str, rule: &str, outcome: &str) -> u64 {
    let id = STATE.with_borrow_mut(|state| {
        state.next_id = state.next_id.wrapping_add(1);
        if state.log.len() >= LOG {
            state.log.pop_back();
        }
        state
            .log
            .push_front(json!({"id": state.next_id.to_string(), "when": crate::fmt::now_secs(),
            "platform": platform, "user": user, "text": text, "rule": rule, "outcome": outcome}));
        state.next_id
    });
    crate::host::changed();
    id
}

pub(crate) fn browser_review(ban: bool) -> u64 {
    record(
        "youtube",
        "",
        "",
        tr(if ban { "chat.held_ban" } else { "chat.held_approve" }),
        "moderation.result_pending",
    )
}

pub(crate) fn browser_resolved_elsewhere() {
    record("youtube", "", "", tr("chat.held_approve"), "moderation.result_external");
}

pub(crate) fn complete(id: u64, result: Result<bool, &str>) {
    match result {
        Ok(true) => set_result(id, "moderation.result_succeeded", None),
        Ok(false) => set_result(id, "moderation.result_simulated", None),
        Err(error) => set_result(id, "moderation.result_failed", Some(error)),
    }
}

pub(crate) fn unknown(id: u64) {
    set_result(id, "moderation.result_unknown", None);
}

fn set_result(id: u64, outcome: &str, detail: Option<&str>) {
    let id = id.to_string();
    let changed = STATE.with_borrow_mut(|state| {
        let Some(row) = state.log.iter_mut().find(|row| row["id"] == id) else {
            return false;
        };
        row["outcome"] = outcome.into();
        if let Some(error) = detail {
            row["detail"] = error.chars().take(200).collect::<String>().into();
        }
        true
    });
    if changed {
        crate::host::changed();
    }
}

/// The words of a message as rules compare them: split on spaces, without the punctuation around them
/// (an emoji or a letter of any script stays).
fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split_whitespace()
        .map(|word| word.trim_matches(punctuation))
        .filter(|word| !word.is_empty())
}

/// Punctuation of any script that may stand around a word: quotes, dashes, ellipses, CJK and full width
/// marks (Rust has no Unicode categories; these blocks hold what chats use).
fn punctuation(c: char) -> bool {
    c.is_ascii_punctuation()
        || matches!(c,
            '\u{a1}' | '\u{a7}' | '\u{ab}' | '\u{b6}' | '\u{b7}' | '\u{bb}' | '\u{bf}'
            | '\u{2010}'..='\u{2027}' | '\u{2030}'..='\u{205e}' | '\u{2e00}'..='\u{2e7f}'
            | '\u{3000}'..='\u{303f}' | '\u{ff01}'..='\u{ff0f}' | '\u{ff1a}'..='\u{ff20}'
            | '\u{ff3b}'..='\u{ff40}' | '\u{ff5b}'..='\u{ff65}')
}

/// Characters that show nothing, put inside a word to slip it past filters.
fn invisible(c: char) -> bool {
    matches!(c, '\u{ad}' | '\u{200b}'..='\u{200f}' | '\u{2060}'..='\u{2064}' | '\u{feff}')
}

fn same(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
        || a.chars()
            .filter(|c| !invisible(*c))
            .flat_map(char::to_lowercase)
            .eq(b.chars().filter(|c| !invisible(*c)).flat_map(char::to_lowercase))
}

/// Whether `rule`'s phrase is in a message of these words.
pub fn matches(rule: &Rule, message: &[&str]) -> bool {
    let phrase: Vec<&str> = words(&rule.text).collect();
    if phrase.is_empty() || phrase.len() > message.len() {
        return false;
    }
    let at = |start: usize| phrase.iter().zip(&message[start..]).all(|(a, b)| same(a, b));
    match rule.matching {
        WHOLE => phrase.len() == message.len() && at(0),
        START => at(0),
        _ => (0..=message.len() - phrase.len()).any(at),
    }
}

fn on(rule: &Rule, platform: &str) -> bool {
    match platform {
        "twitch" => rule.twitch,
        "kick" => rule.kick,
        "youtube" => rule.youtube,
        "tiktok" => rule.tiktok && rule.action != DELETE,
        _ => false,
    }
}

/// Written by the channel's own accounts (the broadcaster or the bot), whatever badges the platform sent.
fn ours(config: &crate::Config, chat: &Chat) -> bool {
    let id = chat.user_id.as_str();
    !id.is_empty()
        && match chat.platform.as_str() {
            "twitch" => [&config.twitch.broadcaster, &config.twitch.bot]
                .into_iter()
                .flatten()
                .any(|account| account.user_id == id),
            "kick" => [&config.kick.broadcaster, &config.kick.bot]
                .into_iter()
                .flatten()
                .any(|account| account.user_id.to_string() == id),
            "youtube" => [&config.youtube.broadcaster, &config.youtube.bot]
                .into_iter()
                .flatten()
                .any(|account| account.channel_id == id),
            _ => false,
        }
}

/// The first enabled rule a chat line breaks, if it's one rules look at.
fn broken<'a>(rules: &'a Rules, chat: &Chat) -> Option<&'a Rule> {
    // The channel's own people, the bot, Streamerz itself and whispers are never moderated.
    if chat.broadcaster || chat.moderator || chat.bot || chat.internal || chat.source & 6 != 0 {
        return None;
    }
    let mut relevant = rules.rules.iter().filter(|rule| {
        rule.enabled
            && on(rule, &chat.platform)
            && !(rule.exempt_vip && chat.vip)
            && !(rule.exempt_subscribers && chat.subscriber)
    });
    let first = relevant.next()?;
    let message: Vec<&str> = words(&chat.text).collect();
    std::iter::once(first)
        .chain(relevant)
        .find(|rule| matches(rule, &message))
}

/// A chat line came in: list or act on the first rule it breaks.
pub fn check(engine: &Rc<Engine>, chat: &Chat) {
    let (mode, rule) = {
        let config = engine.config();
        let rules = &config.moderation_rules;
        if rules.mode == Mode::Off || ours(&config, chat) {
            return;
        }
        let Some(rule) = broken(rules, chat) else {
            return;
        };
        (rules.mode, rule.clone())
    };
    let from_shared_chat = chat.args.get("fromSharedChat").and_then(Value::as_bool) == Some(true)
        || chat
            .args
            .get("sourceBroadcasterId")
            .and_then(Value::as_str)
            .is_some_and(|id| !id.is_empty());
    let act = match rule.action {
        DELETE if !chat.msg_id.is_empty() && !from_shared_chat => Moderate::Delete,
        TIMEOUT if !chat.user_id.is_empty() => Moderate::Timeout(rule.duration.clamp(1, most(&chat.platform))),
        BAN if !chat.user_id.is_empty() => Moderate::Ban,
        _ => return,
    };
    let now = Instant::now();
    let outcome = STATE.with_borrow_mut(|state| decide(state, &chat.platform, &chat.user_id, act, mode, now));
    let Some(outcome) = outcome else {
        return;
    };
    let text: String = chat.text.chars().take(200).collect();
    let id = record(&chat.platform, &chat.user, &text, &rule.name, outcome);
    if outcome.starts_with("moderation.rule_sent") {
        let line = Line {
            platform: chat.platform.clone(),
            msg_id: chat.msg_id.clone(),
            user: chat.user.clone(),
            user_id: chat.user_id.clone(),
            ..Line::default()
        };
        engine.moderate_with(&line, act, move |result| {
            complete(id, result.as_ref().copied().map_err(String::as_str))
        });
    }
}

fn most(platform: &str) -> u64 {
    match platform {
        "kick" => KICK_MOST,
        "youtube" => YOUTUBE_MOST,
        _ => TWITCH_MOST,
    }
}

/// What happens to a match: the outcome's text key, or None when it isn't worth listing (the same person
/// again, already dealt with).
fn decide(
    state: &mut State,
    platform: &str,
    user_id: &str,
    act: Moderate,
    mode: Mode,
    now: Instant,
) -> Option<&'static str> {
    let key = format!("{platform}:{user_id}");
    // Every message is deleted; a person is timed out or banned once.
    let person = !matches!(act, Moderate::Delete);
    let preview = mode == Mode::Preview;
    let seen = if preview { &state.previewed } else { &state.acted };
    if person && seen.get(&key).is_some_and(|at| now.duration_since(*at) < AGAIN) {
        return None;
    }
    if preview {
        if person {
            remember(&mut state.previewed, key, now);
        }
        return Some(match act {
            Moderate::Delete => "moderation.rule_would_delete",
            Moderate::Timeout(_) => "moderation.rule_would_timeout",
            _ => "moderation.rule_would_ban",
        });
    }
    let platform: &'static str = match platform {
        "twitch" => "twitch",
        "kick" => "kick",
        "youtube" => "youtube",
        "tiktok" => "tiktok",
        _ => return None,
    };
    let (tokens, last) = state.budget.entry(platform).or_insert((BURST, now));
    *tokens = (*tokens + now.duration_since(*last).as_secs_f64() * PER_SECOND).min(BURST);
    *last = now;
    if *tokens < 1. {
        return Some("moderation.rule_skipped");
    }
    *tokens -= 1.;
    if person {
        remember(&mut state.acted, key, now);
    }
    Some(match act {
        Moderate::Delete => "moderation.rule_sent_delete",
        Moderate::Timeout(_) => "moderation.rule_sent_timeout",
        _ => "moderation.rule_sent_ban",
    })
}

fn remember(people: &mut HashMap<String, Instant>, key: String, now: Instant) {
    if people.len() >= REMEMBERED {
        people.retain(|_, at| now.duration_since(*at) < AGAIN);
        if people.len() >= REMEMBERED {
            people.clear();
        }
    }
    people.insert(key, now);
}

// ---------------------------------------------------------------- the page

const FIELDS: &[F] = &[
    ("name", "Name", W::Text),
    ("text", "Phrase", W::Text),
    (
        "matching",
        "Where",
        W::Pick(&["The whole message", "Anywhere, as whole words", "At the start"]),
    ),
    ("action", "Then", W::Pick(&["Delete the message", "Time out", "Ban"])),
    ("duration", "Timeout", W::Duration(1000)),
    ("twitch", "Twitch", W::Bool),
    ("kick", "Kick", W::Bool),
    ("youtube", "YouTube", W::Bool),
    ("tiktok", "TikTok", W::Bool),
    ("exempt_vip", "Not VIPs", W::Bool),
    ("exempt_subscribers", "Not subscribers", W::Bool),
    ("enabled", "On", W::Bool),
];
const LABELS: &[&str] = &[
    "moderation.rule_name",
    "moderation.rule_text",
    "moderation.rule_matching",
    "moderation.rule_action",
    "moderation.rule_duration",
    "Twitch",
    "Kick",
    "YouTube",
    "TikTok",
    "moderation.rule_exempt_vip",
    "moderation.rule_exempt_subscribers",
    "moderation.rule_enabled",
];
const MATCHING: &[&str] = &[
    "moderation.rule_whole",
    "moderation.rule_anywhere",
    "moderation.rule_start",
];
const ACTIONS: &[&str] = &[
    "moderation.rule_delete",
    "moderation.rule_timeout",
    "moderation.rule_ban",
];

pub fn external_fields(kind: &str) -> Option<&'static [F]> {
    kind.starts_with("moderation_rule:").then_some(FIELDS)
}

fn label(key: &str) -> String {
    if key.contains('.') {
        crate::i18n::lookup(key).unwrap_or(key).to_string()
    } else {
        key.to_string()
    }
}

pub fn external_form(engine: &Rc<Engine>, kind: &str) -> Option<Result<Value, String>> {
    let id = kind.strip_prefix("moderation_rule:")?;
    let rule = if id.is_empty() {
        Rule {
            enabled: true,
            matching: ANYWHERE,
            action: BAN,
            duration: 600,
            twitch: true,
            kick: true,
            youtube: true,
            tiktok: true,
            ..Rule::default()
        }
    } else {
        match engine.config().moderation_rules.rules.iter().find(|rule| rule.id == id) {
            Some(rule) => rule.clone(),
            None => return Some(Err(tr("moderation.rule_missing").into())),
        }
    };
    let item = json!(rule);
    let fields: Vec<_> = FIELDS
        .iter()
        .zip(LABELS)
        .map(|((key, _, widget), name)| {
            let mut field = json!({"key": key, "label": label(name), "widget": widget, "holds": widget.about(),
                "value": crate::automation::edits::shown(widget, item.get(*key))});
            let options = match *key {
                "matching" => MATCHING,
                "action" => ACTIONS,
                _ => &[][..],
            };
            if !options.is_empty() {
                field["widget"]["options"] = json!(options.iter().map(|key| tr(key)).collect::<Vec<_>>());
            }
            // How long only matters to a timeout.
            if *key == "duration" {
                let action = FIELDS
                    .iter()
                    .position(|(key, _, _)| *key == "action")
                    .unwrap_or_default();
                field["showIf"] = json!({"field": action, "equals": TIMEOUT});
            }
            field
        })
        .collect();
    Some(Ok(
        json!({"kind": kind, "title": tr(if id.is_empty() { "moderation.rule_add" } else { "moderation.rule_edit" }),
        "okLabel": tr("btn.save"), "json": false, "notes": [tr("moderation.rule_note")], "new": item, "item": item, "fields": fields}),
    ))
}

pub fn save_external(engine: &Rc<Engine>, kind: &str, item: Obj) -> Option<Result<Value, String>> {
    let id = kind.strip_prefix("moderation_rule:")?;
    Some(save(engine, id, &item))
}

fn save(engine: &Rc<Engine>, id: &str, item: &Obj) -> Result<Value, String> {
    let text = |key: &str| {
        item.get(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim()
            .to_string()
    };
    let flag = |key: &str| item.get(key).and_then(Value::as_bool).unwrap_or(false);
    let number = |key: &str| item.get(key).and_then(Value::as_u64).unwrap_or(0);
    let mut rule = Rule {
        id: id.to_string(),
        name: text("name"),
        enabled: flag("enabled"),
        text: text("text"),
        matching: number("matching").min(START as u64) as u8,
        action: number("action").min(BAN as u64) as u8,
        duration: number("duration"),
        twitch: flag("twitch"),
        kick: flag("kick"),
        youtube: flag("youtube"),
        tiktok: flag("tiktok"),
        exempt_vip: flag("exempt_vip"),
        exempt_subscribers: flag("exempt_subscribers"),
    };
    if words(&rule.text).next().is_none() {
        return Err(tr("moderation.rule_no_text").into());
    }
    if !(rule.twitch || rule.kick || rule.youtube || rule.tiktok) {
        return Err(tr("moderation.rule_no_platform").into());
    }
    if rule.action == TIMEOUT && !(1..=TWITCH_MOST).contains(&rule.duration) {
        return Err(tr("moderation.rule_bad_duration").into());
    }
    if rule.name.is_empty() {
        rule.name = rule.text.clone();
    }
    if !id.is_empty()
        && !engine
            .config()
            .moderation_rules
            .rules
            .iter()
            .any(|existing| existing.id == id)
    {
        return Err(tr("moderation.rule_missing").into());
    }
    if rule.id.is_empty() {
        rule.id = crate::engine::uuid();
    }
    let saved = rule.id.clone();
    engine.change(|config| {
        let rules = &mut config.moderation_rules.rules;
        match rules.iter_mut().find(|existing| existing.id == rule.id) {
            Some(existing) => *existing = rule,
            None => rules.push(rule),
        }
    });
    Ok(json!({"saved": true, "id": saved}))
}

/// The page's buttons for the rules.
pub fn act(engine: &Rc<Engine>, action: &str, item_id: &str) -> Option<Result<Value, String>> {
    let mode = match action {
        "rules_off" => Mode::Off,
        "rules_preview" => Mode::Preview,
        "rules_enforce" => Mode::Enforce,
        "rule_delete" => {
            if !engine
                .config()
                .moderation_rules
                .rules
                .iter()
                .any(|rule| rule.id == item_id)
            {
                return Some(Err(tr("moderation.rule_missing").into()));
            }
            engine.change(|config| config.moderation_rules.rules.retain(|rule| rule.id != item_id));
            return Some(Ok(json!({"removed": true})));
        }
        "rule_log_clear" => {
            STATE.with_borrow_mut(|state| state.log.clear());
            crate::host::changed();
            return Some(Ok(json!({"cleared": true})));
        }
        _ => return None,
    };
    engine.change(|config| config.moderation_rules.mode = mode);
    Some(Ok(json!({"mode": mode})))
}

fn where_label(rule: &Rule) -> String {
    trf(
        match rule.matching {
            WHOLE => "moderation.rule_is",
            START => "moderation.rule_starts",
            _ => "moderation.rule_has",
        },
        &[("text", &rule.text)],
    )
}

fn then_label(rule: &Rule) -> String {
    match rule.action {
        DELETE => tr("moderation.rule_delete").to_string(),
        TIMEOUT => trf(
            "moderation.rule_timeout_for",
            &[(
                "time",
                &crate::groups::format_duration(rule.duration.saturating_mul(1000)),
            )],
        ),
        _ => tr("moderation.rule_ban").to_string(),
    }
}

/// The rules and what they matched, as two of the Moderation page's tables.
pub fn tables(engine: &Rc<Engine>) -> [Value; 2] {
    let config = engine.config();
    let rules = &config.moderation_rules;
    let rows: Vec<Value> = rules
        .rules
        .iter()
        .map(|rule| {
            let platforms: Vec<&str> = [
                ("Twitch", rule.twitch),
                ("Kick", rule.kick),
                ("YouTube", rule.youtube),
                ("TikTok", rule.tiktok),
            ]
            .into_iter()
            .filter_map(|(name, on)| on.then_some(name))
            .collect();
            json!({"id": rule.id, "name": rule.name, "enabled": rule.enabled,
                "cells": [rule.name, where_label(rule), then_label(rule), platforms.join(", ")]})
        })
        .collect();
    let (health, status) = match rules.mode {
        Mode::Off => ("off", "moderation.rules_off"),
        Mode::Preview => ("busy", "moderation.rules_preview"),
        Mode::Enforce => ("up", "moderation.rules_enforce"),
    };
    let rules_table = json!({"kind": "moderation_rules", "domain": super::moderation::DOMAIN, "title": tr("moderation.rules"), "showTitle": true,
        "icon": "filter", "intro": tr("moderation.rules_note"), "status": {"health": health, "text": tr(status)},
        "columns": [column("name", "moderation.rule_name", 160), column("text", "moderation.rule_text", 260), column("action", "moderation.rule_action", 160), column("platforms", "moderation.platform", 160)],
        "rows": rows, "empty": tr("moderation.rules_empty"), "search": true,
        "actions": [{"id": "rule_new", "entity": "moderation_rule:", "label": tr("moderation.rule_add"), "icon": "plus", "needs": "none", "top": true},
            button_if(button("rules_preview", "moderation.rules_preview_button", "eye", false), rules.mode != Mode::Preview),
            button_if(confirm(button("rules_enforce", "moderation.rules_enforce_button", "shield", false), tr("moderation.rules_enforce_confirm").into(), "moderation.rules_enforce_button"), rules.mode != Mode::Enforce),
            button_if(button("rules_off", "moderation.rules_off_button", "power-off", false), rules.mode != Mode::Off),
            {"id": "rule_edit", "form": "moderation_rule:", "label": tr("btn.edit"), "icon": "pencil", "needs": "row"},
            danger(confirm(button("rule_delete", "btn.delete", "trash-2", true), tr("moderation.rule_delete_confirm").into(), "btn.delete"))]});
    drop(config);
    let log = STATE.with_borrow(|state| {
        let rows: Vec<Value> = state
            .log
            .iter()
            .map(|row| {
                let when = crate::fmt::shown_when(row["when"].as_u64().unwrap_or_default().min(i64::MAX as u64) as i64);
                let key = row["outcome"].as_str().unwrap_or_default();
                let outcome = crate::i18n::lookup(key).unwrap_or(key);
                json!({"id": row["id"], "name": row["user"], "enabled": true, "detail": row["detail"],
                    "cells": [when, platform_name(row["platform"].as_str().unwrap_or_default()), row["user"], row["text"], row["rule"], outcome]})
            })
            .collect();
        json!({"kind": "moderation_rule_log", "domain": super::moderation::DOMAIN, "title": tr("moderation.rule_log"), "showTitle": true,
            "icon": "history", "intro": tr("moderation.rule_log_note"),
            "columns": [column("when", "moderation.activity_received", 140), column("platform", "moderation.platform", 100), column("user", "moderation.user", 140),
                column("text", "moderation.message", 260), column("rule", "moderation.rule_name", 140), column("outcome", "moderation.result", 160)],
            "rows": rows, "empty": tr("moderation.rule_log_empty"), "search": true,
            "actions": [button_if(button("rule_log_clear", "moderation.rule_log_clear", "eraser", false), !state.log.is_empty())]})
    });
    [rules_table, log]
}

fn platform_name(platform: &str) -> &str {
    match platform {
        "twitch" => "Twitch",
        "kick" => "Kick",
        "youtube" => "YouTube",
        "tiktok" => "TikTok",
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(text: &str, matching: u8) -> Rule {
        Rule {
            id: "r".into(),
            name: "r".into(),
            enabled: true,
            text: text.into(),
            matching,
            action: BAN,
            twitch: true,
            kick: true,
            youtube: true,
            ..Rule::default()
        }
    }

    fn obj(value: Value) -> Obj {
        value.as_object().cloned().unwrap_or_default()
    }

    #[test]
    fn results_replace_pending_rows_and_external_approval_keeps_held_text_private() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        STATE.with_borrow_mut(|state| *state = State::default());
        let id = browser_review(false);
        assert_eq!(
            STATE.with_borrow(|state| state.log[0]["outcome"].clone()),
            "moderation.result_pending"
        );
        complete(id, Err("Approval unavailable"));
        assert_eq!(
            STATE.with_borrow(|state| state.log[0]["outcome"].clone()),
            "moderation.result_failed"
        );
        browser_resolved_elsewhere();
        STATE.with_borrow_mut(|state| {
            assert_eq!(state.log[0]["outcome"], "moderation.result_external");
            assert_eq!(state.log[0]["text"], "");
            assert_eq!(state.log[0]["user"], "");
            *state = State::default();
        });
    }

    fn hits(rule: &Rule, text: &str) -> bool {
        matches(rule, &words(text).collect::<Vec<_>>())
    }

    #[test]
    fn a_phrase_matches_as_whole_words_whatever_the_case_spaces_and_punctuation() {
        let anywhere = rule("Buy followers", ANYWHERE);
        assert!(hits(&anywhere, "hey BUY   followers at example dot com"));
        assert!(hits(&anywhere, "buy followers!"));
        assert!(hits(&anywhere, "\"buy, followers\""));
        assert!(!hits(&anywhere, "buyfollowers"));
        assert!(!hits(&anywhere, "buy more followers"));
        assert!(!hits(&anywhere, "buy follower"));
        let whole = rule("buy followers", WHOLE);
        assert!(hits(&whole, "Buy followers."));
        assert!(!hits(&whole, "buy followers now"));
        let start = rule("buy followers", START);
        assert!(hits(&start, "buy followers now"));
        assert!(!hits(&start, "please buy followers"));
        // Other scripts and emoji are words like any other.
        assert!(hits(&rule("ÇA VA", ANYWHERE), "oui ça va"));
        assert!(hits(&rule("🔥🔥", WHOLE), "🔥🔥"));
        // Any script's punctuation around a word, and invisible characters inside it, don't hide it.
        assert!(hits(&rule("spam", WHOLE), "\u{201c}spam\u{201d}"));
        assert!(hits(&rule("spam", WHOLE), "\u{ff01}spam\u{3002}"));
        assert!(hits(&rule("buy followers", ANYWHERE), "bu\u{200b}y fol\u{feff}lowers"));
        // A phrase with no words never matches.
        assert!(!hits(&rule(" !? ", ANYWHERE), "!?"));
    }

    fn chat(text: &str) -> Chat {
        Chat {
            platform: "kick".into(),
            source: 2097152,
            user_id: "42".into(),
            user: "spammer".into(),
            msg_id: "m1".into(),
            text: text.into(),
            ..Chat::default()
        }
    }

    #[test]
    fn the_channels_own_people_whispers_and_exempt_roles_are_never_matched() {
        let mut rules = Rules {
            mode: Mode::Enforce,
            rules: vec![rule("spam", ANYWHERE)],
        };
        assert!(broken(&rules, &chat("spam")).is_some());
        for change in [
            |c: &mut Chat| c.broadcaster = true,
            |c: &mut Chat| c.moderator = true,
            |c: &mut Chat| c.bot = true,
            |c: &mut Chat| c.internal = true,
            |c: &mut Chat| c.source = 2,
        ] {
            let mut line = chat("spam");
            change(&mut line);
            assert!(broken(&rules, &line).is_none());
        }
        let mut vip = chat("spam");
        vip.vip = true;
        assert!(broken(&rules, &vip).is_some());
        rules.rules[0].exempt_vip = true;
        assert!(broken(&rules, &vip).is_none());
        let mut tiktok = chat("spam");
        tiktok.platform = "tiktok".into();
        assert!(broken(&rules, &tiktok).is_none(), "TikTok not picked");
        rules.rules[0].tiktok = true;
        assert!(broken(&rules, &tiktok).is_some(), "a ban is a block on TikTok");
        rules.rules[0].action = DELETE;
        assert!(broken(&rules, &tiktok).is_none(), "TikTok can't delete a message");
        rules.rules[0].action = BAN;
        rules.rules[0].tiktok = false;
        rules.rules[0].kick = false;
        assert!(broken(&rules, &chat("spam")).is_none());
        rules.rules[0].kick = true;
        rules.rules[0].enabled = false;
        assert!(broken(&rules, &chat("spam")).is_none());
    }

    #[test]
    fn a_flood_is_acted_on_once_per_person_and_a_few_a_second() {
        let mut state = State::default();
        let t0 = Instant::now();
        // The same person again within a minute: nothing more, and not listed.
        assert_eq!(
            decide(&mut state, "kick", "1", Moderate::Ban, Mode::Enforce, t0),
            Some("moderation.rule_sent_ban")
        );
        assert_eq!(decide(&mut state, "kick", "1", Moderate::Ban, Mode::Enforce, t0), None);
        let later = t0 + AGAIN;
        assert_eq!(
            decide(&mut state, "kick", "1", Moderate::Ban, Mode::Enforce, later),
            Some("moderation.rule_sent_ban")
        );
        // Many people at once: the burst goes, then the rest are skipped until the budget fills again.
        let mut state = State::default();
        let sent = (0..100)
            .filter(|n| {
                decide(&mut state, "kick", &n.to_string(), Moderate::Ban, Mode::Enforce, t0)
                    == Some("moderation.rule_sent_ban")
            })
            .count();
        assert_eq!(sent, BURST as usize);
        assert_eq!(
            decide(&mut state, "twitch", "x", Moderate::Ban, Mode::Enforce, t0),
            Some("moderation.rule_sent_ban"),
            "each platform has its own"
        );
        let second = t0 + Duration::from_secs(1);
        let more = (100..110)
            .filter(|n| {
                decide(&mut state, "kick", &n.to_string(), Moderate::Ban, Mode::Enforce, second)
                    == Some("moderation.rule_sent_ban")
            })
            .count();
        assert_eq!(more, PER_SECOND as usize);
        // Deleting is per message: the same person's next line is deleted too.
        let mut state = State::default();
        assert_eq!(
            decide(&mut state, "kick", "1", Moderate::Delete, Mode::Enforce, t0),
            Some("moderation.rule_sent_delete")
        );
        assert_eq!(
            decide(&mut state, "kick", "1", Moderate::Delete, Mode::Enforce, t0),
            Some("moderation.rule_sent_delete")
        );
        // Preview sends nothing and spends no budget.
        let mut state = State::default();
        for n in 0..100 {
            assert_eq!(
                decide(&mut state, "kick", &n.to_string(), Moderate::Ban, Mode::Preview, t0),
                Some("moderation.rule_would_ban")
            );
        }
        assert!(state.budget.is_empty());
    }

    #[test]
    fn the_people_remembered_stay_bounded() {
        let mut state = State::default();
        let t0 = Instant::now();
        for n in 0..REMEMBERED * 3 {
            remember(&mut state.acted, n.to_string(), t0);
        }
        assert!(state.acted.len() <= REMEMBERED);
    }

    #[test]
    fn the_rule_form_asks_how_long_only_for_a_timeout() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(json!({"actions": []}));
            let form = external_form(&engine, "moderation_rule:").unwrap().unwrap();
            let fields = form["fields"].as_array().unwrap();
            let action = fields.iter().position(|field| field["key"] == "action").unwrap();
            let duration = fields.iter().find(|field| field["key"] == "duration").unwrap();
            assert_eq!(duration["showIf"], json!({"field": action, "equals": TIMEOUT}));
        });
    }

    #[test]
    fn preview_lists_a_match_and_sends_nothing_and_enforce_sends_it() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(json!({"actions": []}));
            STATE.with_borrow_mut(|state| *state = State::default());
            let saved = save(
                &engine,
                "",
                &obj(json!({"text": "buy followers", "matching": ANYWHERE, "action": BAN,
                "kick": true, "enabled": true})),
            )
            .unwrap();
            let id = saved["id"].as_str().unwrap().to_string();
            assert_eq!(engine.config().moderation_rules.rules[0].name, "buy followers");
            // Off: nothing at all.
            check(&engine, &chat("buy followers now"));
            assert!(STATE.with_borrow(|state| state.log.is_empty()));
            act(&engine, "rules_preview", "").unwrap().unwrap();
            check(&engine, &chat("buy followers now"));
            check(&engine, &chat("hello"));
            let log = STATE.with_borrow(|state| state.log.clone());
            assert_eq!(log.len(), 1);
            assert_eq!(log[0]["outcome"], "moderation.rule_would_ban");
            assert_eq!(log[0]["user"], "spammer");
            let [rules, matched] = tables(&engine);
            assert_eq!(rules["rows"][0]["id"], id.as_str());
            assert_eq!(matched["rows"].as_array().unwrap().len(), 1);
            // Enforcing forgets the preview: the same person is acted on now.
            act(&engine, "rules_enforce", "").unwrap().unwrap();
            check(&engine, &chat("buy followers now"));
            let log = STATE.with_borrow(|state| state.log.clone());
            assert_eq!(log[0]["outcome"], "moderation.rule_sent_ban");
            // Turning Preview on and Enforce back doesn't forget who was just banned.
            act(&engine, "rules_preview", "").unwrap().unwrap();
            act(&engine, "rules_enforce", "").unwrap().unwrap();
            check(&engine, &chat("buy followers again"));
            assert_eq!(STATE.with_borrow(|state| state.log.len()), 2, "not banned twice");
            // The channel's own bot is never caught, even with no badge from the platform.
            engine.change(|config| {
                config.kick.bot = Some(crate::kick::KickAccount {
                    user_id: 7,
                    ..Default::default()
                })
            });
            check(
                &engine,
                &Chat {
                    user_id: "7".into(),
                    ..chat("buy followers")
                },
            );
            assert_eq!(STATE.with_borrow(|state| state.log.len()), 2, "the bot is ours");
            // A rule needs a phrase and a platform.
            assert!(save(&engine, "", &obj(json!({"text": " !! ", "kick": true}))).is_err());
            assert!(save(&engine, "", &obj(json!({"text": "spam"}))).is_err());
            assert!(save(
                &engine,
                "",
                &obj(json!({"text": "spam", "kick": true, "action": TIMEOUT, "duration": 0}))
            )
            .is_err());
            act(&engine, "rule_delete", &id).unwrap().unwrap();
            assert!(engine.config().moderation_rules.rules.is_empty());
        });
    }

    #[test]
    fn delete_rule_skips_shared_chat_partner_messages_while_timeout_still_acts() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(json!({"actions": []}));
            STATE.with_borrow_mut(|state| *state = State::default());
            save(
                &engine,
                "",
                &obj(json!({"text": "partner delete", "matching": ANYWHERE, "action": DELETE,
                "twitch": true, "enabled": true})),
            )
            .unwrap();
            save(
                &engine,
                "",
                &obj(
                    json!({"text": "partner timeout", "matching": ANYWHERE, "action": TIMEOUT,
                "duration": 60, "twitch": true, "enabled": true}),
                ),
            )
            .unwrap();
            act(&engine, "rules_enforce", "").unwrap().unwrap();
            let mut shared_del = Chat {
                platform: "twitch".into(),
                msg_id: "m-shared-1".into(),
                user_id: "500".into(),
                user: "Guest".into(),
                text: "partner delete".into(),
                ..Default::default()
            };
            shared_del.args.insert("fromSharedChat".into(), true.into());
            shared_del.args.insert("sourceBroadcasterId".into(), "2000".into());
            check(&engine, &shared_del);
            assert!(
                STATE.with_borrow(|state| state.log.is_empty() && state.budget.is_empty()),
                "shared chat partner messages must not trigger failing deletes or spend budget"
            );

            let mut shared_timeout = Chat {
                platform: "twitch".into(),
                msg_id: "m-shared-2".into(),
                user_id: "501".into(),
                user: "Guest2".into(),
                text: "partner timeout".into(),
                ..Default::default()
            };
            shared_timeout.args.insert("fromSharedChat".into(), true.into());
            shared_timeout.args.insert("sourceBroadcasterId".into(), "2000".into());
            check(&engine, &shared_timeout);
            assert_eq!(STATE.with_borrow(|state| state.log.len()), 1);
            assert_eq!(
                STATE.with_borrow(|state| state.log[0]["outcome"].clone()),
                "moderation.rule_sent_timeout"
            );
        });
    }
}

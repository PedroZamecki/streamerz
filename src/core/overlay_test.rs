//! The Test tab of an overlay's page: one event of any platform (or any trigger) with made-up values
//! that can be changed, sent once or as a burst, to this overlay, to every overlay, or as a real event
//! (`isTest`, through the actions too); the ready-made test sets; a made-up song; any topic; the last
//! real events again; and what the pages logged.
//!
//! A burst is a task that ends with it: no timer is left behind.

use crate::engine::Engine;
use crate::i18n::{tr, trf};
use crate::model::Obj;
use serde_json::{json, Value};
use std::rc::Rc;

/// The events offered first, as chips: a trigger of each kind pages count with, on each platform.
pub const EVENTS: &[u32] = &[
    101, 103, 104, 105, 106, 102, 107, 112, // Twitch
    4006, 4007, 4008, 4018, 4014, // YouTube
    35011, 35014, 35016, 35017, 35025, // Kick
    41002, 41004, 41005, 41006, // TikTok
];

/// Who the made-up events come from, by platform.
fn person(code: u32, round: usize) -> (&'static str, &'static str) {
    let names: &[&str] = match code {
        4000..=4999 => &["Leo Martins", "Rafa Gomes"],
        35000..=35999 => &["duda", "kai_k"],
        41000..=41999 => &["bia.live", "joao.tt"],
        _ => &["ana_plays", "noobmaster69"],
    };
    (names[round % names.len()], ["test-0", "test-1"][round % 2])
}

/// Made-up arguments for a trigger, as its platform would send them.
pub fn made_up(code: u32, round: usize) -> Obj {
    let (user, id) = person(code, round);
    let mut a = json!({"user": user, "userName": user, "userId": id, "isTest": true});
    let extra = match code {
        102 => json!({"bits": 500, "message": "Take my bits!"}),
        35025 => json!({"kicks.amount": 500, "kicks.name": "Rocket", "amount": 500, "message": "To the moon!"}),
        104 | 4009 => json!({"cumulative": 12, "monthStreak": 3, "tier": "tier 1", "message": "A year already!"}),
        105 => json!({"recipientUser": "lucky_viewer", "recipientUserName": "lucky_viewer", "tier": "tier 1"}),
        35016 => json!({"recipient.userName": "lucky_viewer", "recipient.userLogin": "lucky_viewer"}),
        106 | 35017 | 4014 => json!({"gifts": 20, "totalGifts": 20, "count": 20, "tier": "tier 1"}),
        107 => json!({"viewers": 500, "viewerCount": 500}),
        112 => json!({"rewardName": "Hydrate", "rewardCost": 500, "rawInput": "Drink some water!"}),
        4006 => {
            json!({"amount": "$10.00", "microAmount": 10_000_000, "currencyCode": "USD", "message": "Love the stream!"})
        }
        4007 => json!({"amount": "$5.00", "microAmount": 5_000_000, "currencyCode": "USD"}),
        4008 => json!({"levelName": "Fan", "months": 6}),
        41002 => {
            json!({"giftName": "Rose", "giftId": 5655, "repeatCount": 5, "coins": 5, "diamondCount": 1, "repeatEnd": true})
        }
        41005 => json!({"shares": 1}),
        _ => json!({}),
    };
    if let (Some(a), Some(extra)) = (a.as_object_mut(), extra.as_object()) {
        a.extend(extra.clone());
    }
    a.as_object().cloned().unwrap_or_default().into_iter().collect()
}

/// `name=value` lines over the made-up arguments; numbers and true or false as typed.
pub fn with_values(mut args: Obj, lines: &str) -> Obj {
    for line in lines.lines() {
        if let Some((name, value)) = line.split_once('=') {
            let name = name.trim();
            if !name.is_empty() {
                args.insert(name.to_owned(), crate::vars::auto_type(value.trim()));
            }
        }
    }
    args
}

/// The test form of an overlay: which event, its values, how many, how often, and where it goes.
pub fn form(kind: String) -> Value {
    let mut events: Vec<String> = EVENTS
        .iter()
        .map(|code| crate::automation::labels::trigger_title(u64::from(*code)))
        .collect();
    events.push(tr("overlays.test.any").to_owned());
    let field = |key: &str, label: &str, widget: Value, value: Value| json!({"key": key, "label": label, "widget": widget, "value": value});
    json!({"kind": kind, "title": tr("overlays.tab.test"), "hint": tr("overlays.test.form_hint"),
    "okLabel": tr("overlays.test.send"), "json": false,
    "fields": [
        field("event", tr("overlays.test.event"), json!({"kind": "pick", "options": events}), json!(0)),
        field("code", tr("overlays.test.code"), json!({"kind": "text"}), json!("")),
        field("values", tr("overlays.test.values"), json!({"kind": "multi"}), json!("")),
        field("count", tr("overlays.test.count"), json!({"kind": "text"}), json!("1")),
        field("gap", tr("overlays.test.gap"), json!({"kind": "text"}), json!("1")),
        // The editor's preview is last, so the older targets keep their numbers; it is the default.
        field("target", tr("overlays.test.target"), json!({"kind": "pick", "options": [
            tr("overlays.test.this"), tr("overlays.test.every"), tr("overlays.test.real"), tr("overlays.preview.only")]}),
            json!(PREVIEW_TARGET)),
        field("confirm", tr("overlays.test.confirm"), json!({"kind": "bool"}), json!(false)),
    ]})
}

/// What the overlay's pages get for one event (`Chat.Alert`), if it is one a page shows.
fn alert_for(engine: &Rc<Engine>, code: u32, args: &Obj) -> Option<Value> {
    use crate::engine::chatlog::{alert_value, event_line};
    let line = event_line(code, args)?;
    let avatar = args.get("userProfileUrl").map(crate::vars::text).unwrap_or_default();
    Some(json!(["Chat.Alert", alert_value(engine, code, args, &line, &avatar)]))
}

/// The test form's target for the editor's preview alone (0 this overlay, 1 every overlay and 2 a
/// real event keep their numbers).
pub const PREVIEW_TARGET: u64 = 3;

/// Where a test goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dest {
    /// The editor's preview page alone.
    Preview,
    /// Every open page of the overlay (OBS, browsers, the preview).
    Pages,
    /// Every open page of every overlay.
    Every,
    /// A real event, through the actions too.
    Real,
}

impl Dest {
    /// A test form's target, by its number.
    pub fn from_target(target: u64) -> Self {
        match target {
            1 => Self::Every,
            2 => Self::Real,
            PREVIEW_TARGET => Self::Preview,
            _ => Self::Pages,
        }
    }

    /// Where a sample from the overlay's editor goes: its preview, or every open page of the
    /// overlay while Show on OBS while I edit is on.
    pub fn editor(group: &str) -> Self {
        if super::overlays::live_edit_on(group) {
            Self::Pages
        } else {
            Self::Preview
        }
    }
}

/// Hands one test (`{events, topics}`) to `dest`. A real event is not a payload: see `send_one`.
pub fn deliver(engine: &Rc<Engine>, group: &str, dest: Dest, payload: Value) -> Result<(), String> {
    match dest {
        Dest::Preview => {
            if !super::overlays::showing_group(group) {
                return Err(tr("overlays.preview.unavailable").into());
            }
            crate::overlay_preview::test(payload)
        }
        Dest::Pages => {
            if crate::overlays::open_pages(group) == 0 {
                return Err(tr("overlays.test.closed").into());
            }
            engine.emit("Test", group, || payload);
            Ok(())
        }
        Dest::Every => {
            let mut all: Vec<String> = crate::overlays::list(&engine.config())
                .into_iter()
                .map(|(g, _)| g)
                .collect();
            all.dedup();
            for g in all {
                let payload = payload.clone();
                engine.emit("Test", &g, || payload);
            }
            Ok(())
        }
        Dest::Real => Err("a real event is fired, not sent".into()),
    }
}

/// What a page gets for one made-up event, if it is one a page shows.
pub fn event_payload(engine: &Rc<Engine>, code: u32, args: &Obj) -> Result<Value, String> {
    let alert = alert_for(engine, code, args).ok_or_else(|| tr("overlays.test.not_shown").to_owned())?;
    if code == 41002 {
        let mut gift = json!(args);
        if !gift["giftPictureUrl"].is_string() {
            gift["giftPictureUrl"] = format!(
                "{}/overlays/-/icons/ff5c8a/gift.svg",
                crate::overlays::base(&engine.config())
            )
            .into();
        }
        return Ok(json!({"events":[alert,["TikTok.Gift",gift]]}));
    }
    Ok(json!({"events": [alert]}))
}

/// Sends one made-up event from the editor (Play this rule): to its preview, or to every open page
/// while Show on OBS while I edit is on.
pub fn play(engine: &Rc<Engine>, group: &str, code: u32, args: &Obj) -> Result<(), String> {
    cancel();
    send_one(engine, group, code, args, Dest::editor(group))
}

/// Sends `code` with `args` to `dest`.
fn send_one(engine: &Rc<Engine>, group: &str, code: u32, args: &Obj, dest: Dest) -> Result<(), String> {
    if dest == Dest::Real {
        let name = crate::types::name(crate::types::TRIGGERS, code).unwrap_or("Test");
        engine.fire(code, name, "Test", "test", args, |_| true);
        return Ok(());
    }
    deliver(engine, group, dest, event_payload(engine, code, args)?)
}

thread_local! {
    /// The running sample's number: a newer play, a change of destination or the editor closing
    /// ends the older one at its next step. One sequence at a time.
    static SEQUENCE: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Ends the running sample sequence, if any.
pub fn cancel() {
    SEQUENCE.set(SEQUENCE.get() + 1);
}

/// Plays `steps` (each after its pause, in ms) to `dest`: the first now, so a failure is told, the
/// rest in a task that stops when a newer sample starts or the sequence is cancelled.
pub fn play_steps(engine: &Rc<Engine>, group: &str, dest: Dest, steps: Vec<(u64, Value)>) -> Result<(), String> {
    cancel();
    let mine = SEQUENCE.get();
    let mut steps = steps.into_iter();
    let Some((_, first)) = steps.next() else {
        return Ok(());
    };
    deliver(engine, group, dest, first)?;
    if steps.len() == 0 {
        return Ok(());
    }
    let (engine, group) = (engine.clone(), group.to_owned());
    tokio::task::spawn_local(async move {
        for (pause, payload) in steps {
            tokio::time::sleep(std::time::Duration::from_millis(pause)).await;
            if SEQUENCE.get() != mine || deliver(&engine, &group, dest, payload).is_err() {
                break;
            }
        }
    });
    Ok(())
}

/// The samples a preset plays, each after its pause in ms: `test` (the overlay's own sample),
/// a ready-made set, `song` or a remembered event (`replay:<id>`).
pub fn steps(engine: &Rc<Engine>, group: &str, preset: &str) -> Result<Vec<(u64, Value)>, String> {
    let event = |code: u32, args: Obj| event_payload(engine, code, &args);
    Ok(match preset {
        "test" => vec![(0, super::overlays::sample(engine, group))],
        "song" => vec![(0, song_payload(true))],
        "set:each" => {
            let mut out = Vec::new();
            for (round, code) in EVENTS.iter().enumerate() {
                if let Ok(payload) = event(*code, made_up(*code, round)) {
                    out.push((if out.is_empty() { 0 } else { 1500 }, payload));
                }
            }
            out
        }
        "set:giftbomb" => vec![(
            0,
            event(106, with_values(made_up(106, 0), "gifts=20\ntotalGifts=20\ncount=20"))?,
        )],
        "set:raid" => vec![(
            0,
            event(107, with_values(made_up(107, 0), "viewers=500\nviewerCount=500"))?,
        )],
        "set:combo" => (1..=10)
            .map(|press| {
                let lines = format!("repeatCount={press}\ncoins={press}\nrepeatEnd={}", press == 10);
                event(41002, with_values(made_up(41002, 0), &lines)).map(|p| (if press == 1 { 0 } else { 300 }, p))
            })
            .collect::<Result<_, _>>()?,
        "set:flood" => (0..50usize)
            .map(|round| {
                let line = crate::engine::chatlog::Line {
                    platform: ["twitch", "youtube", "kick", "tiktok"][round % 4].into(),
                    msg_id: crate::engine::uuid(),
                    time: crate::fmt::shown_time(&crate::fmt::now()),
                    user: person(round as u32 * 1000, round).0.into(),
                    user_id: format!("test-{}", round % 2),
                    text: format!("{} {}", tr("overlays.test.chat"), round + 1),
                    ..Default::default()
                };
                let value = crate::core::chat::overlay_line(engine, &line, "");
                (
                    if round == 0 { 0 } else { 120 },
                    json!({"events": [["Chat.Line", value]]}),
                )
            })
            .collect(),
        replay if replay.starts_with("replay:") => {
            let (code, mut args) = remembered(replay)?;
            args.insert("isTest".into(), true.into());
            vec![(0, event(code, args)?)]
        }
        other => return Err(format!("no test preset {other}")),
    })
}

/// The actions a real `code` would run that send chat or change OBS, by name.
fn risky_actions(engine: &Rc<Engine>, code: u32) -> Vec<String> {
    fn risky(subs: &[Obj]) -> bool {
        subs.iter().any(|s| {
            let kind = s.get("type").and_then(Value::as_u64).unwrap_or(0) as u32;
            let category = crate::types::SUB_ACTION_INFO
                .binary_search_by_key(&kind, |e| e.0)
                .map(|at| crate::types::SUB_ACTION_INFO[at].2)
                .unwrap_or_default();
            let inner: Vec<Obj> = s
                .get("subActions")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|v| v.as_object().cloned())
                .collect();
            category.ends_with("/Chat") || category.starts_with("OBS") || risky(&inner)
        })
    }
    let config = engine.config();
    config
        .actions
        .actions
        .iter()
        .filter(|a| {
            a.triggers
                .iter()
                .any(|t| t.get("type").and_then(Value::as_u64) == Some(u64::from(code)))
        })
        .filter(|a| risky(&a.sub_actions))
        .map(|a| a.name.clone())
        .collect()
}

/// The test form's `changes` over its starting values, by field.
fn values_of(request: &Value) -> Vec<Value> {
    let start = form(String::new());
    let mut values: Vec<Value> = start["fields"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|f| f["value"].clone())
        .collect();
    for change in request["changes"].as_array().into_iter().flatten() {
        if let Some(slot) = change["field"].as_u64().and_then(|i| values.get_mut(i as usize)) {
            *slot = change["value"].clone();
        }
    }
    values
}

/// The event the test form picked: one of the chips, else the trigger code typed.
fn picked_code(values: &[Value]) -> Result<u32, String> {
    match EVENTS.get(values[0].as_u64().unwrap_or(0) as usize) {
        Some(code) => Ok(*code),
        None => crate::vars::text(&values[1])
            .trim()
            .parse::<u32>()
            .ok()
            .filter(|c| crate::types::name(crate::types::TRIGGERS, *c).is_some())
            .ok_or_else(|| tr("overlays.test.no_code").to_owned()),
    }
}

/// A draft of the test form: checked as Send checks it, and nothing is sent.
pub fn preview(request: &Value) -> Result<Value, String> {
    let values = values_of(request);
    picked_code(&values)?;
    let start = form(String::new());
    let item: serde_json::Map<String, Value> = start["fields"]
        .as_array()
        .into_iter()
        .flatten()
        .zip(values)
        .map(|(f, v)| (f["key"].as_str().unwrap_or_default().to_owned(), v))
        .collect();
    let text = serde_json::to_string_pretty(&item).map_err(|error| error.to_string())?;
    Ok(json!({"item": item, "json": text}))
}

/// Send from the test form: its `changes` over the form's starting values.
pub fn send(engine: &Rc<Engine>, group: &str, request: &Value) -> Result<Value, String> {
    let values = values_of(request);
    let text = |at: usize| crate::vars::text(&values[at]);
    let code = picked_code(&values)?;
    let count = text(3).trim().parse::<u64>().unwrap_or(1).clamp(1, 200);
    let gap = crate::fmt::parse_number(&text(4)).unwrap_or(1.0).clamp(0.0, 60.0);
    let target = values[5].as_u64().unwrap_or(0);
    if target == 2 && values[6] != true {
        let risky = risky_actions(engine, code);
        if !risky.is_empty() {
            return Err(trf("overlays.test.real_asks", &[("actions", &risky.join(", "))]));
        }
    }
    let lines = text(2);
    let dest = if target == PREVIEW_TARGET {
        Dest::editor(group)
    } else {
        Dest::from_target(target)
    };
    cancel();
    let first = with_values(made_up(code, 0), &lines);
    send_one(engine, group, code, &first, dest)?;
    if count > 1 {
        let mine = SEQUENCE.get();
        let (engine, group) = (engine.clone(), group.to_owned());
        tokio::task::spawn_local(async move {
            for round in 1..count as usize {
                tokio::time::sleep(std::time::Duration::from_secs_f64(gap)).await;
                let args = with_values(made_up(code, round), &lines);
                if SEQUENCE.get() != mine || send_one(&engine, &group, code, &args, dest).is_err() {
                    break;
                }
            }
        });
    }
    Ok(json!({"accepted": true, "message": trf("overlays.test.sent_count", &[("count", &count.to_string())])}))
}

/// The ready-made test sets: (id, label).
pub const SETS: &[(&str, &str)] = &[
    ("set:each", "overlays.test.set_each"),
    ("set:giftbomb", "overlays.test.set_giftbomb"),
    ("set:raid", "overlays.test.set_raid"),
    ("set:combo", "overlays.test.set_combo"),
    ("set:flood", "overlays.test.set_flood"),
];

/// Runs a ready-made test set from the editor: on its preview, or every open page while Show on OBS
/// while I edit is on.
pub fn run_set(engine: &Rc<Engine>, group: &str, id: &str) -> Result<Value, String> {
    play_steps(engine, group, Dest::editor(group), steps(engine, group, id)?)?;
    Ok(json!({"accepted": true, "message": tr("overlays.test.done")}))
}

/// A made-up song, playing or paused, for pages that show what plays.
fn song_payload(playing: bool) -> Value {
    let now = crate::fmt::now_ms();
    let song = json!({"title": tr("overlays.test.song"), "artist": "Streamerz", "album": tr("overlays.test.album"),
        "playing": playing, "durationMs": 215_000, "positionMs": 42_000, "at": now});
    json!({"events": [], "topics": {"song": song}})
}

/// A made-up song from the editor, playing or paused.
pub fn song(engine: &Rc<Engine>, group: &str, playing: bool) -> Result<Value, String> {
    cancel();
    deliver(engine, group, Dest::editor(group), song_payload(playing))?;
    Ok(json!({"accepted": true, "message": tr("overlays.test.done")}))
}

/// A real event kept for Replay: its own number (it keeps it while newer ones push older ones out),
/// its trigger, its arguments and when it came (seconds since 1970).
struct Remembered {
    id: u64,
    code: u32,
    args: Obj,
    at: u64,
}

thread_local! {
    /// The last real events that make an alert, newest last, for Replay.
    static RECENT: std::cell::RefCell<std::collections::VecDeque<Remembered>> = Default::default();
    static NEXT_EVENT: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// How many real events Replay keeps.
const KEPT: usize = 50;

/// Keeps a real event for Replay (made-up ones are left out). At most `KEPT`.
pub fn remember(code: u32, args: &Obj) {
    if args.get("isTest").is_some_and(|t| t == &Value::Bool(true)) {
        return;
    }
    let id = NEXT_EVENT.replace(NEXT_EVENT.get() + 1);
    RECENT.with_borrow_mut(|recent| {
        if recent.len() >= KEPT {
            recent.pop_front();
        }
        recent.push_back(Remembered {
            id,
            code,
            args: args.clone(),
            at: crate::fmt::now_secs(),
        });
    });
}

/// The last real events, newest first: `{id, title, who, at}`.
pub fn recent() -> Vec<Value> {
    RECENT.with_borrow(|recent| {
        recent
            .iter()
            .rev()
            .map(|e| {
                json!({"id": format!("replay:{}", e.id), "title": crate::automation::labels::trigger_title(u64::from(e.code)),
                    "who": e.args.get("user").map(crate::vars::text).unwrap_or_default(),
                    "at": crate::fmt::shown_clock(e.at as i64)})
            })
            .collect()
    })
}

/// The trigger and arguments of a remembered event, by the id `recent` gave it.
fn remembered(id: &str) -> Result<(u32, Obj), String> {
    let id = id
        .strip_prefix("replay:")
        .and_then(|n| n.parse::<u64>().ok())
        .ok_or("no such event")?;
    RECENT
        .with_borrow(|recent| recent.iter().find(|e| e.id == id).map(|e| (e.code, e.args.clone())))
        .ok_or_else(|| tr("overlays.test.replay_gone").to_owned())
}

/// Shows a remembered real event again from the editor (its stable id is looked up again now).
pub fn replay(engine: &Rc<Engine>, group: &str, id: &str) -> Result<Value, String> {
    play_steps(engine, group, Dest::editor(group), steps(engine, group, id)?)?;
    Ok(json!({"accepted": true, "message": tr("overlays.test.done")}))
}

/// The newest remembered event a page of `group` would show, for Replay last.
pub fn last_shown(engine: &Rc<Engine>, tiktok: bool, twitch: bool) -> Option<String> {
    RECENT.with_borrow(|recent| {
        recent
            .iter()
            .rev()
            .find(|e| {
                (tiktok && e.code == 41002 || twitch && EVENTS.contains(&e.code))
                    && alert_for(engine, e.code, &e.args).is_some()
            })
            .map(|e| format!("replay:{}", e.id))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_typed_in_go_over_the_made_up_ones() {
        let args = with_values(made_up(107, 0), "viewers=12\nuser = Zed\nbad line\nlive=true");
        assert_eq!(args["viewers"], json!(12));
        assert_eq!(args["user"], json!("Zed"));
        assert_eq!(args["live"], json!(true));
        assert_eq!(args["isTest"], json!(true));
    }

    #[test]
    fn every_offered_event_has_a_title() {
        for code in EVENTS {
            assert!(crate::types::name(crate::types::TRIGGERS, *code).is_some(), "{code}");
        }
    }

    #[test]
    fn a_made_up_event_never_shows_a_missing_value() {
        for code in EVENTS {
            let Some(line) = crate::engine::chatlog::event_line(*code, &made_up(*code, 0)) else {
                continue;
            };
            assert!(!line.event.contains('%'), "{code}: {}", line.event);
        }
    }

    #[test]
    fn replay_keeps_the_last_fifty_real_events_only() {
        for n in 0..60u32 {
            remember(101, &with_values(Obj::new(), &format!("user=u{n}")));
        }
        remember(101, &with_values(Obj::new(), "isTest=true"));
        let list = recent();
        assert_eq!(list.len(), 50);
        assert_eq!(list[0]["who"], "u59");
    }

    #[test]
    fn a_replay_finds_the_event_it_showed_even_after_newer_ones_came() {
        for n in 0..KEPT as u32 {
            remember(101, &with_values(Obj::new(), &format!("user=first{n}")));
        }
        let shown = recent();
        let oldest_shown = shown.last().unwrap();
        let id = oldest_shown["id"].as_str().unwrap().to_owned();
        let (_, args) = remembered(&id).unwrap();
        assert_eq!(args["user"], oldest_shown["who"]);
        // One more comes: the oldest goes, and the one after it is still found by its id.
        let next = shown[shown.len() - 2]["id"].as_str().unwrap().to_owned();
        remember(103, &with_values(Obj::new(), "user=late"));
        assert!(remembered(&id).is_err(), "pushed out: not another event in its place");
        let (code, args) = remembered(&next).unwrap();
        assert_eq!((code, &args["user"]), (101, &shown[shown.len() - 2]["who"]));
        assert!(remembered("replay:x").is_err() && remembered("other").is_err());
    }
}

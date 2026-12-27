//! Overlays: an HTML file kept in an action group (so it exports and imports with the group's actions),
//! served on the HTTP port at `/overlays/<group>/<file>`. Streamerz adds a small script to the page
//! (`window.streamerz`: the group's settings, and `on(topic)` / `event(name)` for live data over
//! server-sent events on the same port). Nothing listens until an overlay page asks.

use crate::commands::uri_component;
use crate::engine::events::{EventQueue, Subs};
use crate::engine::Engine;
use crate::fmt::escape_html;
use crate::groups;
use crate::Config;
use serde_json::{json, Value};
use std::borrow::Cow;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

/// What a group's pages may ask for, each granted in the group's `permissions`: the name and what
/// it lets a page do, as the person who imports it reads it. Reading what is on screen anyway
/// (viewers, ads, published topics, the group's settings) needs none.
pub const PERMISSIONS: &[(&str, &str)] = &[
    ("chat.read", "Read the chat of your channels"),
    ("alerts.read", "See follows, subscriptions, gifts, donations and raids"),
    ("chat.send", "Send chat messages as you"),
    ("actions.run", "Run the actions of its own group"),
    ("values.write", "Store values in its own group"),
    ("voice.speak", "Speak text aloud with the voices of this computer"),
];

/// The token a group's pages call back with: only a page Streamerz served (or saved) has it, and it
/// names the group, so a call can do what that group may and nothing else.
pub fn token(c: &Config, group: &str) -> String {
    token_with(&c.overlay_key, group)
}

/// `token` from the install's overlay key alone.
pub fn token_with(key: &str, group: &str) -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(key.as_bytes());
    h.update([0]);
    h.update(group.as_bytes());
    crate::fmt::hex(&h.finalize()[..16])
}

/// The mark an OBS browser source's address carries (`?streamerz=`) to say it shows one of this
/// install's overlays, wherever it is served from. Made from the overlay key, so another install's
/// address, or a made-up one, doesn't pass; short, and not the page's token (which can call back).
pub fn obs_mark(key: &str, group: &str) -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(key.as_bytes());
    h.update(b"\x01obs\x00");
    h.update(group.as_bytes());
    crate::fmt::hex(&h.finalize()[..6])
}

/// The group a page's call is from, when it carries that group's token; else the answer refusing it.
fn calling_group<'a>(c: &Config, req: &'a Value) -> Result<&'a str, (u16, Value)> {
    let text = |k: &str| req.get(k).and_then(Value::as_str).unwrap_or("");
    let group = text("group");
    if group.is_empty() || !groups::exists(c, group) || text("token") != token(c, group) {
        return Err((
            403,
            json!({"ok": false, "error": "this page is not one of Streamerz's overlays"}),
        ));
    }
    Ok(group)
}

fn has_permission(c: &Config, group: &str, permission: &str) -> bool {
    let Some(perms) = c
        .action_groups
        .get(group)
        .and_then(|v| v.get("permissions"))
        .and_then(Value::as_array)
    else {
        return false;
    };
    perms.iter().all(Value::is_string) && perms.iter().any(|p| p.as_str() == Some(permission))
}

fn allowed(c: &Config, group: &str, permission: &str) -> Result<(), String> {
    if has_permission(c, group, permission) {
        Ok(())
    } else {
        Err(format!("this overlay may not do that (it needs {permission})"))
    }
}

/// `POST /overlays/call`: parses the JSON body once and handles sync and async ops alike.
pub async fn handle_call(e: &Rc<Engine>, body: &[u8]) -> (u16, Value) {
    let Ok(req) = serde_json::from_slice::<Value>(body) else {
        return (400, json!({"ok": false, "error": "the request is not JSON"}));
    };
    match req.get("op").and_then(Value::as_str).unwrap_or("") {
        "avatar" => avatar_req(e, &req).await,
        "speak" => speak_req(e, &req).await,
        _ => call_req(e, &req),
    }
}

/// `POST /overlays/call`: what a page asks Streamerz to do, as `{group, token, op, ...}`. The answer
/// is `{ok: true, ...}` or `{ok: false, error}`.
///
/// | op | does | needs |
/// |---|---|---|
/// | `run` `{action, args?}` | queues an action of the page's group, by name or id | `actions.run` |
/// | `say` `{text, platform?, bot?}` | sends to chat (every connected platform by default) | `chat.send` |
/// | `set` `{name, value}` | stores a value of the group (`%group.name%` in actions) | `values.write` |
/// | `get` `{name}` | a value of the group | |
/// | `publish` `{topic, value}` | sets a topic for the pages listening | |
/// | `log` `{text, error?}` | a line in the log (a warning with `error`) | |
/// | `chat` `{count, lines?, alerts?}` | the newest chat lines and events, oldest first | `chat.read`, `alerts.read` |
/// | `countdown` `{id}` | a countdown's state now | |
#[cfg(test)]
pub fn call(e: &Rc<Engine>, body: &[u8]) -> (u16, Value) {
    let Ok(req) = serde_json::from_slice::<Value>(body) else {
        return (400, json!({"ok": false, "error": "the request is not JSON"}));
    };
    call_req(e, &req)
}

fn call_req(e: &Rc<Engine>, req: &Value) -> (u16, Value) {
    let no = |status: u16, error: &str| (status, json!({"ok": false, "error": error}));
    let text = |k: &str| req.get(k).and_then(Value::as_str).unwrap_or("");
    let c = e.config();
    let group = match calling_group(&c, req) {
        Ok(group) => group,
        Err(refused) => return refused,
    };
    let done = |r: Result<Value, String>| match r {
        Ok(mut v) => {
            v["ok"] = true.into();
            (200, v)
        }
        Err(error) => (403, json!({"ok": false, "error": error})),
    };
    match text("op") {
        "run" => done(allowed(&c, group, "actions.run").and_then(|_| {
            let wanted = text("action");
            let id = c
                .actions
                .actions
                .iter()
                .find(|a| a.group == group && !wanted.is_empty() && (a.id == wanted || a.name == wanted))
                .map(|a| a.id.clone())
                .ok_or_else(|| format!("the group has no action '{wanted}'"))?;
            let args = req.get("args").and_then(Value::as_object).cloned().unwrap_or_default();
            drop(c);
            e.queue(&id, args)
                .map(|_| json!({}))
                .ok_or_else(|| format!("the action '{wanted}' is off"))
        })),
        // The actions connected to the overlay, for a page that offers them (a dock of buttons).
        "actions" => done(allowed(&c, group, "actions.run").map(|_| {
            let list: Vec<Value> = c
                .actions
                .actions
                .iter()
                .filter(|a| a.group == group)
                .map(|a| json!({"id": a.id, "name": a.name, "enabled": a.enabled}))
                .collect();
            json!({"actions": list})
        })),
        "say" => done(allowed(&c, group, "chat.send").and_then(|_| {
            let (message, platform) = (text("text").trim(), text("platform").to_ascii_lowercase());
            let platform = if platform.is_empty() { "all" } else { platform.as_str() };
            if message.is_empty() || message.len() > 2000 {
                return Err("the message is empty or too long".into());
            }
            if platform != "all" && !crate::engine::chatlog::PLATFORMS.contains(&platform) {
                return Err(format!("unknown platform '{platform}'"));
            }
            if platform != "all" && !e.dev() {
                if !e.chat_connected(platform) {
                    return Err(format!("{platform} is not connected"));
                }
                if !crate::engine::chatlog::can_send(&c, platform) {
                    return Err(format!("{platform} is read only"));
                }
            }
            drop(c);
            let sent = e.send_chat(platform, message, req["bot"].as_bool().unwrap_or(false));
            if sent.is_empty() {
                return Err("no platform could send the message".into());
            }
            Ok(json!({"platforms": sent}))
        })),
        "set" => done(allowed(&c, group, "values.write").and_then(|_| {
            let name = text("name");
            let value = req.get("value").cloned().unwrap_or(Value::Null);
            if !groups::valid_variable_name(name) {
                return Err("a value's name is letters, digits and _".into());
            }
            if value.to_string().len() > 64 << 10 {
                return Err("the value is too large".into());
            }
            let mut values = groups::values(&c, group);
            values.insert(name.into(), value);
            drop(c);
            let mut result = Ok(());
            e.change(|c| result = groups::set_values(c, group, values));
            result.map(|_| json!({}))
        })),
        "get" => done(Ok(
            json!({"value": groups::values(&c, group).get(text("name")).cloned().unwrap_or(Value::Null)}),
        )),
        // A live control of its own overlay: from one of its pages, or its dock.
        "control" => {
            let from = if text("from") == "dock" { "dock" } else { "page" };
            let value = req.get("value").cloned().unwrap_or(Value::Null);
            let name = text("name").to_owned();
            let group = group.to_owned();
            drop(c);
            done(e.overlay_control_set(&group, &name, &value, from, false))
        }
        "publish" => {
            let topic = text("topic");
            if topic.is_empty() || topic.len() > 100 {
                return no(400, "a topic's name is 1 to 100 characters");
            }
            drop(c);
            if !e.overlay_publish(topic, req.get("value").cloned().unwrap_or(Value::Null)) {
                return no(409, "too many overlay topics");
            }
            done(Ok(json!({})))
        }
        "chat" => {
            let may = |p| allowed(&c, group, p).is_ok();
            let wants = |k: &str| req[k].as_bool().unwrap_or(true);
            let (lines, alerts) = (
                wants("lines") && may("chat.read"),
                wants("alerts") && may("alerts.read"),
            );
            if !lines && !alerts {
                return done(Err(
                    "this overlay may not read the chat (it needs chat.read or alerts.read)".into(),
                ));
            }
            let count = req["count"].as_u64().unwrap_or(50) as usize;
            done(Ok(json!({"lines": e.chat_recent(count, lines, alerts)})))
        }
        "countdown" => {
            let snapshot = crate::templates::clock::get(&c, text("id"), crate::templates::clock::now_ms());
            done(Ok(json!({"snapshot": snapshot})))
        }
        "log" => {
            let line: String = text("text").chars().take(500).collect();
            // What the page says, or an error of the page itself (the script reports those).
            let error = req["error"].as_bool() == Some(true);
            said(group, error, &line);
            if error {
                crate::warn(format!("Overlay {group}: {line}"));
            } else {
                crate::say(format!("Overlay {group}: {line}"));
            }
            done(Ok(json!({})))
        }
        _ => no(400, "unknown op"),
    }
}

/// How many lines the script Streamerz adds puts above a page's first line.
pub fn script_lines() -> u64 {
    CLIENT.matches('\n').count() as u64
}

/// The page a new overlay starts as: small, commented, and already using the settings and a feed.
pub const STARTER: &str = include_str!("../assets/overlays/starter.html");

/// `window.streamerz` in TypeScript's words, for an editor to offer names and types: put beside a new
/// overlay's page, and served at `/overlays/-/streamerz.d.ts`.
pub const TYPES: &str = include_str!("../assets/overlays/streamerz.d.ts");

/// The name the types file has in an overlay's folder.
pub const TYPES_FILE: &str = "streamerz.d.ts";

/// A page that is open and listening, as the inspector shows it.
struct OpenPage {
    id: u64,
    file: String,
    /// When it opened (ms since 1970).
    since: u64,
    /// The topics and events it asked for.
    topics: Vec<String>,
    events: Vec<String>,
}

/// What lately went to an overlay's open pages and what they said: kept only while one is open.
#[derive(Default)]
struct Trail {
    sent: std::collections::VecDeque<(u64, Arc<str>)>,
    said: std::collections::VecDeque<(u64, bool, String)>,
}

/// How much of each the inspector keeps.
const TRAIL: usize = 30;

thread_local! {
    /// The pages of each group that are open and listening now.
    static OPEN: std::cell::RefCell<std::collections::HashMap<String, Vec<OpenPage>>> = Default::default();
    /// The groups whose folder is watched, so their open pages load again when a file is saved.
    static WATCHED: std::cell::RefCell<std::collections::HashMap<String, tokio::task::AbortHandle>> = Default::default();
    static TRAILS: std::cell::RefCell<std::collections::HashMap<String, Trail>> = Default::default();
    /// Wakes whoever waits for a page to open (a test sent once OBS has loaded the overlay).
    static OPENED: std::rc::Rc<tokio::sync::Notify> = Default::default();
}

use crate::fmt::now_ms;

/// How many pages of the group are open now (the ones that listen to something).
pub fn open_pages(group: &str) -> usize {
    OPEN.with_borrow(|open| open.get(group).map_or(0, Vec::len))
}

/// Waits up to `limit` for a page of the group to open, woken by the page itself.
pub async fn wait_open(group: &str, limit: std::time::Duration) -> bool {
    let opened = OPENED.with(std::rc::Rc::clone);
    tokio::time::timeout(limit, async {
        loop {
            let next = opened.notified();
            if open_pages(group) > 0 {
                return;
            }
            next.await;
        }
    })
    .await
    .is_ok()
}

/// A message went to a page of the group. Several pages get the same one: it is kept once.
fn sent(group: &str, message: &Arc<str>) {
    TRAILS.with_borrow_mut(|trails| {
        let trail = match trails.get_mut(group) {
            Some(trail) => trail,
            None => trails.entry(group.to_string()).or_default(),
        };
        if trail.sent.iter().rev().take(4).any(|(_, m)| Arc::ptr_eq(m, message)) {
            return;
        }
        if trail.sent.len() == TRAIL {
            trail.sent.pop_front();
        }
        trail.sent.push_back((now_ms(), message.clone()));
    });
}

/// A page of the group said something (`streamerz.log`), or its script failed.
fn said(group: &str, error: bool, line: &str) {
    if open_pages(group) == 0 {
        return;
    }
    TRAILS.with_borrow_mut(|trails| {
        let trail = match trails.get_mut(group) {
            Some(trail) => trail,
            None => trails.entry(group.to_string()).or_default(),
        };
        if trail.said.len() == TRAIL {
            trail.said.pop_front();
        }
        trail.said.push_back((now_ms(), error, line.to_string()));
    });
}

/// What an overlay is doing now: its open pages with what each listens to, the last messages sent
/// to them (newest last, long ones cut), what they logged and the errors of their scripts, and the
/// topics that hold a value. Empty lists when no page is open.
pub fn inspect(e: &Rc<Engine>, group: &str) -> Value {
    let pages: Vec<Value> = OPEN.with_borrow(|open| {
        open.get(group)
            .into_iter()
            .flatten()
            .map(|p| json!({"file": p.file, "openedMs": p.since, "topics": p.topics, "events": p.events}))
            .collect()
    });
    let (sent, said) = TRAILS.with_borrow(|trails| {
        let Some(trail) = trails.get(group) else {
            return (Vec::new(), Vec::new());
        };
        let sent = trail
            .sent
            .iter()
            .map(|(at, m)| {
                let v: Value = serde_json::from_str(m).unwrap_or_default();
                let name = format!(
                    "{}.{}",
                    v["event"]["source"].as_str().unwrap_or_default(),
                    v["event"]["type"].as_str().unwrap_or_default()
                );
                let mut data = v["data"].to_string();
                if data.len() > 400 {
                    let cut = (0..=400).rev().find(|i| data.is_char_boundary(*i)).unwrap_or(0);
                    data.truncate(cut);
                    data.push_str("...");
                }
                json!({"atMs": at, "event": name, "about": about(&v["event"], &v["data"]), "data": data})
            })
            .collect();
        let said = trail
            .said
            .iter()
            .map(|(at, error, line)| json!({"atMs": at, "error": error, "text": line}))
            .collect();
        (sent, said)
    });
    let topics: serde_json::Map<String, Value> = e
        .overlay_topics()
        .into_iter()
        .filter_map(|t| Some((t.clone(), e.overlay_value(&t)?)))
        .collect();
    json!({"pages": pages, "sent": sent, "log": said, "topics": topics})
}

/// A message sent to a page, in a few words: who said what, what happened, which topic.
fn about(event: &Value, data: &Value) -> String {
    let text = |v: &Value| v.as_str().unwrap_or_default().to_owned();
    let short = |v: &Value| {
        let mut s = match v {
            Value::String(s) => s.clone(),
            v => v.to_string(),
        };
        if s.chars().count() > 120 {
            s = s.chars().take(117).collect::<String>() + "...";
        }
        s
    };
    match (
        event["source"].as_str().unwrap_or_default(),
        event["type"].as_str().unwrap_or_default(),
    ) {
        ("Chat", "Line") => format!("{}: {}", text(&data["user"]), short(&data["text"])),
        ("Chat", "Alert") => format!("{} {}", text(&data["user"]), text(&data["event"])),
        ("Chat", "Removed") => "A message was deleted".into(),
        ("Test", _) => {
            let mut parts: Vec<String> = data["events"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|e| match e[0].as_str().unwrap_or_default() {
                    "Chat.Line" => format!("{}: {}", text(&e[1]["user"]), short(&e[1]["text"])),
                    "Chat.Alert" => format!("{} {}", text(&e[1]["user"]), text(&e[1]["event"])),
                    name => name.to_owned(),
                })
                .collect();
            parts.extend(
                data["topics"]
                    .as_object()
                    .into_iter()
                    .flatten()
                    .map(|(k, _)| format!("topic {k}")),
            );
            format!("Test: {}", parts.join("; "))
        }
        ("Settings", _) => "Its settings changed".into(),
        ("Reload", _) => "A file was saved: the page loads again".into(),
        ("Play", _) => format!("Play the animation {}", text(&data["name"])),
        ("Control", _) => format!("{} = {}", text(&data["name"]), short(&data["value"])),
        ("Sound", _) => format!("Play {}", text(&data["url"])),
        ("SoundStop", _) => "Stop its sounds".into(),
        ("Overlay", topic) => format!("{topic} = {}", short(data)),
        _ => short(data),
    }
}

/// Counts a listening page of a group for as long as it lives.
struct Open(String, u64);

impl Open {
    fn new(group: String, file: String, subs: &Subs) -> Self {
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let list = |source: &str| {
            let mut names: Vec<String> = subs.get(source).into_iter().flatten().cloned().collect();
            names.sort();
            names
        };
        let mut events: Vec<String> = subs
            .iter()
            .filter(|(source, _)| {
                !matches!(
                    source.as_str(),
                    "Overlay" | "Test" | "Reload" | "Settings" | "Play" | "Control"
                )
            })
            .flat_map(|(source, kinds)| kinds.iter().map(move |kind| format!("{source}.{kind}")))
            .collect();
        events.sort();
        let page = OpenPage {
            id,
            file,
            since: now_ms(),
            topics: list("Overlay"),
            events,
        };
        OPEN.with_borrow_mut(|open| open.entry(group.clone()).or_default().push(page));
        OPENED.with(|n| n.notify_waiters());
        crate::host::changed();
        Open(group, id)
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        let last = OPEN.with_borrow_mut(|open| {
            let Some(pages) = open.get_mut(&self.0) else {
                return false;
            };
            pages.retain(|p| p.id != self.1);
            if pages.is_empty() {
                open.remove(&self.0);
            }
            !open.contains_key(&self.0)
        });
        // The last page of the group closed: its folder is watched no longer, and what the inspector
        // kept about it goes.
        if last {
            if let Some(watch) = WATCHED.with_borrow_mut(|w| w.remove(&self.0)) {
                watch.abort();
            }
            TRAILS.with_borrow_mut(|trails| trails.remove(&self.0));
        }
        crate::host::changed();
    }
}

/// How long after the last write a saved file counts as saved (an editor writes in several steps).
const SETTLE: std::time::Duration = std::time::Duration::from_millis(300);

/// Whether a change in a group's folder is a file of the overlay being saved: not an editor's
/// scratch file (`.page.html.swp`, `page.html~`, `4913`).
fn saved(change: &crate::fswatch::Change) -> bool {
    use crate::fswatch::Change;
    let path = match change {
        // Anything may have been saved while the folder was away.
        Change::Back => return true,
        #[cfg(target_os = "linux")]
        Change::WriteClosed(_) => return false,
        Change::Created(p) | Change::Modified(p) | Change::Deleted(p) | Change::Renamed(_, p) => p,
    };
    counts_as_saved(&crate::fswatch::name_of(path))
}

/// Whether a file of that name is one of the overlay's, not an editor's scratch file.
fn counts_as_saved(name: &str) -> bool {
    !(name.starts_with('.') || name.ends_with('~') || name.ends_with(".tmp") || !name.contains('.'))
}

/// Whether a file of the group's folder was saved after `served` (ms since 1970, the clock of this
/// computer): a page served before it missed the word to load again while it was not connected. A
/// time still to come (a clock put back) counts for nothing, or the page would load again forever.
fn saved_since(c: &Config, group: &str, served: u64) -> bool {
    fn newer(dir: &std::path::Path, served: u64, now: u64, depth: u8) -> bool {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return false;
        };
        entries.flatten().any(|entry| {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            match entry.file_type() {
                Ok(t) if t.is_dir() => {
                    depth > 0 && !name.starts_with('.') && newer(&entry.path(), served, now, depth - 1)
                }
                Ok(_) if counts_as_saved(&name) => entry
                    .metadata()
                    .and_then(|m| m.modified())
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .and_then(|d| u64::try_from(d.as_millis()).ok())
                    .is_some_and(|at| at > served && at <= now),
                _ => false,
            }
        })
    }
    groups::folder(c, group).is_some_and(|dir| newer(&dir, served, now_ms(), 8))
}

/// While a page of the group is open, its folder is watched (by the system, no timer): a file saved
/// there tells the group's open pages to load again, so an edit shows without touching OBS.
fn watch_folder(e: &Rc<Engine>, group: &str) {
    if WATCHED.with_borrow(|w| w.contains_key(group)) {
        return;
    }
    let Some(dir) = groups::folder(&e.config(), group).filter(|dir| dir.is_dir()) else {
        return;
    };
    let (engine, name) = (e.clone(), group.to_string());
    let task = tokio::task::spawn_local(async move {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let what = crate::fswatch::Follow::Folder { recursive: true };
        let watch = crate::fswatch::follow(dir, what, tx, |_| {});
        tokio::pin!(watch);
        let mut due: Option<tokio::time::Instant> = None;
        loop {
            tokio::select! {
                () = &mut watch => break,
                change = rx.recv() => match change {
                    None => break,
                    Some(change) if saved(&change) => due = Some(tokio::time::Instant::now() + SETTLE),
                    Some(_) => {}
                },
                _ = async { tokio::time::sleep_until(due.unwrap_or_else(tokio::time::Instant::now)).await }, if due.is_some() => {
                    due = None;
                    // A file added or deleted by hand is now one of the overlay's, or no longer is.
                    if groups::synced(&engine.config(), &name).is_some() {
                        engine.change(|c| {
                            groups::sync_files(c, &name);
                        });
                    }
                    engine.emit("Reload", &name, || json!({}));
                }
            }
        }
    });
    WATCHED.with_borrow_mut(|w| w.insert(group.to_string(), task.abort_handle()));
}

/// What a page says about itself (`Meta.template.pages`), or a plain page of that file.
pub fn page_of(c: &Config, group: &str, file: &str) -> groups::Page {
    groups::meta(c, group)
        .template
        .pages
        .into_iter()
        .find(|p| p.file == file)
        .unwrap_or_else(|| groups::Page {
            file: file.into(),
            ..Default::default()
        })
}

/// The name a page goes by: its title, else its file without the ending.
pub fn page_name(page: &groups::Page) -> String {
    if !page.title.trim().is_empty() {
        return page.title.trim().to_string();
    }
    let file = page.file.rsplit('/').next().unwrap_or(&page.file);
    file.rsplit_once('.').map_or(file, |x| x.0).to_string()
}

/// The OBS browser source of a page: its name there and its settings. The size is the page's own,
/// else a full 1920x1080 canvas (an overlay is drawn over the whole picture).
pub fn obs_source(c: &Config, group: &str, file: &str) -> (String, Value) {
    let page = page_of(c, group, file);
    let name = if page_name(&page).eq_ignore_ascii_case(group) {
        group.to_string()
    } else {
        format!("{group}: {}", page_name(&page))
    };
    let (width, height) = if page.width > 0 && page.height > 0 {
        (page.width, page.height)
    } else {
        (1920, 1080)
    };
    // Kept loaded while hidden: an overlay that reloads each time its scene shows loses its state.
    let address = format!("{}?streamerz={}", url(c, group, file), obs_mark(&c.overlay_key, group));
    let settings = json!({"url": address, "width": width, "height": height, "shutdown": false,
        "restart_when_active": false});
    (name, settings)
}

/// Put a page into OBS as a browser source of the scene on air. One made before (the same name) is
/// pointed at the page again and not doubled. Says what happened: "added" or "updated", and the name.
pub async fn add_to_obs(e: &Rc<Engine>, group: &str, file: &str) -> Result<(&'static str, String), String> {
    let (name, settings) = {
        let c = e.config();
        if groups::file_path(&c, group, file).is_none() {
            return Err("that page is gone".into());
        }
        if e.obs().is_none() && c.obs.connections.is_empty() {
            return Err("No OBS connection is set up".into());
        }
        obs_source(&c, group, file)
    };
    let obs = e.obs_start();
    put_obs_source(obs.as_ref(), None, &Default::default(), &name, settings).await
}

/// Add to the exact connection and scene disclosed by the setup form. Do not fall back to a
/// different running OBS connection or scene if the chosen destination disappears.
pub async fn add_to_obs_at(
    e: &Rc<Engine>,
    group: &str,
    file: &str,
    connection: &str,
    scene: &crate::obs::SceneDestination,
) -> Result<(&'static str, String), String> {
    if scene.name.trim().is_empty() || !e.obs_connected(Some(connection)) {
        return Err("The selected OBS connection or scene is unavailable".into());
    }
    let (name, settings) = {
        let config = e.config();
        if groups::file_path(&config, group, file).is_none() {
            return Err("that page is gone".into());
        }
        obs_source(&config, group, file)
    };
    let obs = e.obs().ok_or("The selected OBS connection is unavailable")?;
    put_obs_source(obs.as_ref(), Some(connection), scene, &name, settings).await
}

async fn put_obs_source(
    obs: &dyn crate::ports::ObsPort,
    connection: Option<&str>,
    scene: &crate::obs::SceneDestination,
    name: &str,
    settings: Value,
) -> Result<(&'static str, String), String> {
    let mut target = json!({});
    if scene.name.is_empty() {
        let current = obs
            .send_request(connection, "GetCurrentProgramScene", json!({}))
            .await?;
        target["sceneName"] = current["sceneName"]
            .as_str()
            .or(current["currentProgramSceneName"].as_str())
            .ok_or("OBS did not say which scene is on")?
            .into();
    } else {
        target["sceneName"] = scene.name.clone().into();
        if !scene.canvas.is_empty() {
            target["canvasUuid"] = scene.canvas.clone().into();
        }
        if !scene.uuid.is_empty() {
            target["sceneUuid"] = scene.uuid.clone().into();
        }
    }
    let inputs = obs
        .send_request(connection, "GetInputList", json!({"inputKind":"browser_source"}))
        .await?;
    if let Some(input) = inputs["inputs"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|i| i["inputName"] == name)
    {
        // A failed read is never evidence of absence. Reuse the input UUID
        // across canvases. Leave its settings alone on explicit placements.
        if !scene.name.is_empty() {
            let current = obs
                .send_request(connection, "GetInputSettings", json!({"inputName":name}))
                .await?;
            let page = |v: &Value| {
                v["url"]
                    .as_str()
                    .map(|url| url.split(['?', '#']).next().unwrap_or_default().to_owned())
            };
            if current["inputSettings"]["is_local_file"] == true || page(&current["inputSettings"]) != page(&settings) {
                return Err(crate::i18n::tr("studio.name_taken").into());
            }
        }
        let items = obs.send_request(connection, "GetSceneItemList", target.clone()).await?;
        let items = items["sceneItems"]
            .as_array()
            .ok_or("OBS did not return the selected scene")?;
        if !items.iter().any(|i| i["sourceName"] == name) {
            if input["inputUuid"].is_string() {
                target["sourceUuid"] = input["inputUuid"].clone();
            } else {
                target["sourceName"] = name.into();
            }
            target["sceneItemEnabled"] = true.into();
            obs.send_request(connection, "CreateSceneItem", target).await?;
        }
        if scene.name.is_empty() {
            obs.send_request(
                connection,
                "SetInputSettings",
                json!({"inputName":name,"inputSettings":settings,"overlay":true}),
            )
            .await?;
        }
        return Ok(("updated", name.to_owned()));
    }
    target["inputName"] = name.into();
    target["inputKind"] = "browser_source".into();
    target["inputSettings"] = settings;
    target["sceneItemEnabled"] = true.into();
    obs.send_request(connection, "CreateInput", target).await?;
    Ok(("added", name.to_owned()))
}

const CLIENT: &str = include_str!("../assets/overlays/client.js");

/// Listener ids above the WebSocket connections' (they count up from 1).
static NEXT: AtomicU64 = AtomicU64::new(1 << 62);

fn is_valid_raw_file(v: &Value) -> bool {
    let Some(obj) = v.as_object() else {
        return false;
    };
    obj.get("name").is_some_and(Value::is_string)
        && obj.get("content").is_none_or(Value::is_string)
        && obj.get("size").is_none_or(|s| s.as_u64().is_some())
}

fn raw_page_names(raw: &Value) -> impl Iterator<Item = &str> {
    let valid = raw
        .get("files")
        .and_then(Value::as_array)
        .filter(|files| files.iter().all(is_valid_raw_file));
    valid
        .into_iter()
        .flatten()
        .filter_map(|f| f.get("name").and_then(Value::as_str))
        .filter(|name| groups::is_page(name))
}

/// The first HTML page file of one group, without deserializing its metadata.
pub(crate) fn first_page_of(c: &Config, group: &str) -> Option<String> {
    c.action_groups
        .get(group)
        .and_then(|raw| raw_page_names(raw).next())
        .map(str::to_owned)
}

/// Whether one group has at least one HTML page file, without deserializing its metadata.
pub(crate) fn group_has_pages(c: &Config, group: &str) -> bool {
    c.action_groups
        .get(group)
        .is_some_and(|raw| raw_page_names(raw).next().is_some())
}
/// The overlay files of every group: (group, file name).
pub fn list(c: &Config) -> Vec<(String, String)> {
    let mut keys: Vec<(&str, &Value)> = c.action_groups.iter().map(|(k, v)| (k.as_str(), v)).collect();
    keys.sort_unstable_by_key(|(k, _)| *k);
    let mut out = Vec::new();
    for (g, raw) in keys {
        for name in raw_page_names(raw) {
            out.push((g.to_owned(), name.to_owned()));
        }
    }
    out
}

/// A group's settings as its pages get them: a `file` setting is the address the file is served at
/// (a web address stays as it is, none stays empty), so a page uses it in `src` or `url()` as it comes.
pub fn settings(c: &Config, group: &str) -> Value {
    settings_with(c, group, &serde_json::Map::new())
}

/// The settings as a preview page gets them: `draft` (unsaved values) over the saved ones.
pub fn settings_with(c: &Config, group: &str, draft: &serde_json::Map<String, Value>) -> Value {
    let mut values = groups::values(c, group);
    for (name, value) in draft {
        values.insert(name.clone(), value.clone());
    }
    let address = |file: &str| {
        (!file.is_empty() && !file.starts_with("https://") && !file.starts_with("http://"))
            .then(|| url_at("", group, file))
    };
    let meta = groups::meta(c, group);
    if meta.template.id == "streamerz.example.chat" {
        values.insert(
            "likeSummaryDefault".into(),
            crate::i18n::tr("overlay.likes.summary_default").into(),
        );
    }
    for d in meta.variables {
        match d.kind {
            groups::Kind::File => {
                if let Some(at) = values.get(&d.name).and_then(Value::as_str).and_then(address) {
                    values.insert(d.name.clone(), at.into());
                }
            }
            // A sound's file is its address too, and its volume from 0 to 1 as an <audio> takes it.
            groups::Kind::Sound => {
                if let Some(Value::Object(sound)) = values.get_mut(&d.name) {
                    if let Some(at) = sound.get("file").and_then(Value::as_str).and_then(address) {
                        sound.insert("file".into(), at.into());
                    }
                    let volume = sound.get("volume").and_then(Value::as_f64).unwrap_or(100.0);
                    sound.insert("volume".into(), json!(volume.clamp(0.0, 100.0) / 100.0));
                }
            }
            _ => {}
        }
    }
    Value::Object(values.into_iter().collect())
}

/// Where overlays are served, as a browser opens it.
pub fn base(c: &Config) -> String {
    let h = &c.http;
    let host = if h.address == "0.0.0.0" || h.address.is_empty() {
        "127.0.0.1"
    } else {
        &h.address
    };
    format!("http://{host}:{}", h.port)
}

pub fn url(c: &Config, group: &str, file: &str) -> String {
    url_at(&base(c), group, file)
}

thread_local! {
    /// Speeches made for overlay pages (Speak to an overlay, `streamerz.speak`): served at
    /// `/overlays/-/speech/<id>` for two minutes, then dropped.
    static SPEECHES: std::cell::RefCell<Vec<(u64, std::time::Instant, Vec<u8>)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// How long a speech made for the pages is served.
const SPEECH_KEPT: std::time::Duration = std::time::Duration::from_secs(120);

/// Keeps a speech for the overlay pages to load; its address. The first one kept starts a task that
/// drops each when its time is up and ends with the last, so no speech stays in memory for good.
pub fn keep_speech(_c: &Config, wav: Vec<u8>) -> String {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let first = SPEECHES.with_borrow_mut(|all| {
        let first = all.is_empty();
        all.push((id, std::time::Instant::now(), wav));
        first
    });
    if first {
        tokio::task::spawn_local(async {
            while let Some(oldest) = SPEECHES.with_borrow(|all| all.first().map(|s| s.1)) {
                tokio::time::sleep_until((oldest + SPEECH_KEPT).into()).await;
                forget_speeches(std::time::Instant::now());
            }
        });
    }
    format!("/overlays/-/speech/{id}")
}

/// Drops the speeches older than `SPEECH_KEPT` at `now`; how many are left.
fn forget_speeches(now: std::time::Instant) -> usize {
    SPEECHES.with_borrow_mut(|all| {
        all.retain(|(_, made, _)| now.saturating_duration_since(*made) < SPEECH_KEPT);
        all.len()
    })
}

thread_local! {
    /// Pages Streamerz draws for its own headless browser (a scene by `obs_stage_shot`), served once
    /// at `/overlays/-/stage/<random id>` so they share an origin with the overlays they frame:
    /// Chromium refuses a `data:` page framing the local network.
    static STAGES: std::cell::RefCell<Vec<(String, std::time::Instant, String)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Keeps a page for one load within two minutes; its path.
pub fn keep_page(html: String) -> String {
    let id = format!("{:016x}{:016x}", crate::math::secure_u64(), crate::math::secure_u64());
    STAGES.with_borrow_mut(|all| {
        all.retain(|(_, made, _)| made.elapsed() < SPEECH_KEPT);
        all.push((id.clone(), std::time::Instant::now(), html));
    });
    format!("/overlays/{BUILT_IN}/stage/{id}")
}

fn stage_page(name: &str) -> Option<Served> {
    let id = name.strip_prefix("stage/")?;
    STAGES.with_borrow_mut(|all| {
        let at = all
            .iter()
            .position(|(i, made, _)| i == id && made.elapsed() < SPEECH_KEPT)?;
        let (_, _, html) = all.remove(at);
        Some(Served::Bytes(
            200,
            "text/html; charset=utf-8",
            Cow::Owned(html.into_bytes()),
        ))
    })
}

fn speech(name: &str) -> Option<Served> {
    let id: u64 = name.strip_prefix("speech/")?.trim_end_matches(".wav").parse().ok()?;
    SPEECHES.with_borrow(|all| {
        all.iter()
            .find(|(i, made, _)| *i == id && made.elapsed() < SPEECH_KEPT)
            .map(|(_, _, wav)| Served::Bytes(200, "audio/wav", Cow::Owned(wav.clone())))
    })
}

/// Where an overlay's controls dock is served.
pub fn controls_url(c: &Config, group: &str) -> String {
    format!("{}/overlays/{}/-/controls", base(c), uri_component(group))
}

pub fn url_at(base: &str, group: &str, file: &str) -> String {
    // A file's folders stay as they are, so the page's relative links work.
    let file: Vec<String> = file.split('/').map(uri_component).collect();
    format!("{base}/overlays/{}/{}", uri_component(group), file.join("/"))
}

/// The page with Streamerz's script added at the top of its head. `server` is empty when the page is
/// served by Streamerz, and its address in a copy saved to disk.
#[cfg(test)]
pub fn page(html: &str, settings: &Value, group: &str, server: &str, token: &str) -> String {
    page_with(html, settings, &json!({}), group, server, token)
}

/// The same, with the overlay's live controls as they are now (`streamerz.control`).
pub fn page_with(html: &str, settings: &Value, controls: &Value, group: &str, server: &str, token: &str) -> String {
    let mut config = json!({"server": server, "settings": settings, "controls": controls, "group": group, "token": token,
            "lang": crate::i18n::active().replace('_', "-")});
    // When Streamerz served it: a page that connects again after a file was saved loads again
    // (`served=` in its feed's address). A copy saved to disk has none, as it can't be served anew.
    if server.is_empty() {
        config["served"] = json!(now_ms());
    }
    let config = config.to_string().replace("</", "<\\/");
    // The fonts that come with Streamerz, by name. Before the script and the page's own styles.
    let (before, after) = html.split_at(head_end(html));
    let (client, rest) = CLIENT.split_once("__STREAMERZ__").unwrap_or((CLIENT, ""));
    [
        before,
        "<link rel=\"stylesheet\" href=\"",
        server,
        "/overlays/-/fonts.css\"><script>",
        client,
        &config,
        rest,
        "</script>",
        after,
    ]
    .concat()
}

/// Where the script goes: just inside `<head>`, else after the doctype (before it, a browser would
/// fall into quirks mode), else at the start.
fn head_end(html: &str) -> usize {
    let bytes = html.as_bytes();
    let after = |tag: &[u8]| {
        if bytes.len() <= tag.len() {
            return None;
        }
        let mut i = 0;
        while i + tag.len() < bytes.len() {
            if bytes[i] == b'<'
                && bytes[i..i + tag.len()].eq_ignore_ascii_case(tag)
                && matches!(bytes[i + tag.len()], b'>' | b' ' | b'\t' | b'\r' | b'\n')
            {
                return bytes[i..].iter().position(|&b| b == b'>').map(|j| i + j + 1);
            }
            i += 1;
        }
        None
    };
    after(b"<head").or_else(|| after(b"<!doctype")).unwrap_or(0)
}

fn mime(name: &str) -> &'static str {
    match name.rsplit('.').next().unwrap_or("").to_ascii_lowercase().as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "apng" => "image/apng",
        "bmp" => "image/bmp",
        "ico" => "image/x-icon",
        "mp3" => "audio/mpeg",
        "ogg" | "oga" => "audio/ogg",
        "opus" => "audio/ogg; codecs=opus",
        "wav" => "audio/wav",
        "flac" => "audio/flac",
        "m4a" => "audio/mp4",
        "aac" => "audio/aac",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "mov" => "video/quicktime",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "wasm" => "application/wasm",
        "txt" | "ts" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

fn index(c: &Config) -> String {
    let mut rows = String::new();
    for (g, f) in list(c) {
        rows += &format!(
            "<li><a href=\"{}\">{} / {}</a></li>",
            url_at("", &g, &f),
            escape_html(&g),
            escape_html(&f)
        );
    }
    if rows.is_empty() {
        rows = "<li>No overlays yet. Add an .html file to an action group.</li>".into();
    }
    format!(
        "<!doctype html><meta charset=utf-8><title>Streamerz overlays</title>\
         <style>body{{font:15px sans-serif;background:#18181b;color:#e4e4e7;margin:2em}}a{{color:#a78bfa}}</style>\
         <h1>Streamerz overlays</h1><ul>{rows}</ul>"
    )
}

/// What `GET /overlays...` answers.
pub enum Served {
    /// Status, content type, body.
    Bytes(u16, &'static str, Cow<'static, [u8]>),
    /// A file sent from disk as it is, piece by piece: its content type and path.
    Disk(&'static str, std::path::PathBuf),
}

impl Served {
    /// Status, content type and body, read from disk when that is where it is.
    #[cfg(test)]
    pub fn read(self) -> (u16, &'static str, Vec<u8>) {
        match self {
            Served::Bytes(status, kind, body) => (status, kind, body.into_owned()),
            Served::Disk(kind, path) => (200, kind, std::fs::read(path).unwrap()),
        }
    }
}

/// The overlay a path under `/overlays/` belongs to (not the built-in pictures).
pub fn group_of(path: &str) -> Option<String> {
    let rest = path.trim_start_matches("/overlays").trim_matches('/');
    let group = crate::commands::url_decode(rest.split('/').next()?);
    (!group.is_empty() && group != BUILT_IN).then_some(group)
}

/// Whether a page was opened as a preview (`?preview` in its address): it shows the editor's draft.
pub fn is_preview(query: &str) -> bool {
    query.split('&').any(|p| p == "preview" || p.starts_with("preview="))
}

/// A page's address for the editor's preview: it shows the settings not saved yet.
pub fn preview_url(c: &Config, group: &str, file: &str) -> String {
    format!("{}?preview=1", url(c, group, file))
}

#[cfg(test)]
pub fn file(c: &Config, path: &str) -> Served {
    file_with(c, path, &serde_json::Map::new())
}

/// A file of an overlay; a page has `draft` over its saved settings (empty for a page that isn't a preview).
pub fn file_with(c: &Config, path: &str, draft: &serde_json::Map<String, Value>) -> Served {
    let rest = path.trim_start_matches("/overlays").trim_matches('/');
    if rest.is_empty() {
        return Served::Bytes(200, "text/html; charset=utf-8", Cow::Owned(index(c).into_bytes()));
    }
    let mut parts = rest.splitn(2, '/');
    let group = crate::commands::url_decode(parts.next().unwrap_or(""));
    let name = crate::commands::url_decode(parts.next().unwrap_or(""));
    let missing = || Served::Bytes(404, "text/plain; charset=utf-8", Cow::Borrowed(b"No such overlay file"));
    if group == BUILT_IN {
        return speech(&name)
            .or_else(|| stage_page(&name))
            .or_else(|| built_in(&name))
            .unwrap_or_else(missing);
    }
    // The overlay's live controls as a page for an OBS dock.
    if name == "-/controls" {
        if !groups::exists(c, &group) {
            return missing();
        }
        return Served::Bytes(
            200,
            "text/html; charset=utf-8",
            Cow::Owned(controls_dock(c, &group).into_bytes()),
        );
    }
    let kind = mime(&name);
    if !kind.starts_with("text/html") {
        if let Some(path) = groups::file_path(c, &group, &name) {
            return Served::Disk(kind, path);
        }
    }
    let Some(bytes) = groups::read_file(c, &group, &name) else {
        // Streamerz's own sounds are there for every overlay as `sounds/<name>.wav`, unless it has its own.
        return match crate::sound::pack::in_overlay(&name)
            .filter(|_| groups::exists(c, &group))
            .and_then(|made| crate::sound::pack::wav(made.id))
        {
            Some(wav) => Served::Bytes(200, kind, Cow::Owned(wav)),
            None => missing(),
        };
    };
    if kind.starts_with("text/html") {
        let html = String::from_utf8_lossy(&bytes);
        let settings = settings_with(c, &group, draft);
        let controls = groups::control_values(c, &group);
        return Served::Bytes(
            200,
            kind,
            Cow::Owned(page_with(&html, &settings, &controls, &group, "", &token(c, &group)).into_bytes()),
        );
    }
    Served::Bytes(200, kind, Cow::Owned(bytes))
}

/// The page of an overlay's live controls, for an OBS dock (`/overlays/<overlay>/-/controls`): a
/// control for each, drawn from their declarations, set as they are changed.
pub fn controls_dock(c: &Config, group: &str) -> String {
    let controls_list = groups::controls(c, group);
    let defs: Vec<Value> = controls_list
        .iter()
        .map(|(control, _)| {
            let mut def = serde_json::to_value(control).unwrap_or_default();
            def["label"] = control.shown_label().into();
            let (min, max, step) = control.range();
            def["min"] = json!(min);
            def["max"] = json!(max);
            def["step"] = json!(step);
            if !control.icon.is_empty() {
                def["iconUrl"] = format!("/overlays/-/icons/ffffff/{}.svg", control.icon).into();
            }
            def
        })
        .collect();
    let html = CONTROLS_DOCK.replace("__TITLE__", &escape_html(group)).replace(
        "__DEFS__",
        &serde_json::to_string(&defs).unwrap_or_default().replace("</", "<\\/"),
    );
    let controls = Value::Object(
        controls_list
            .into_iter()
            .filter(|(control, _)| control.kind != "button")
            .map(|(control, v)| (control.name, v))
            .collect(),
    );
    page_with(&html, &json!({}), &controls, group, "", &token(c, group))
}

const CONTROLS_DOCK: &str = include_str!("../assets/overlays/controls.html");

/// Where the pictures the window is drawn with come from (logos, badges, icons), by path. The program's
/// start hands it in, so they are in the program once and nothing here knows the window's toolkit.
pub type Pictures = fn(&str) -> Option<std::borrow::Cow<'static, [u8]>>;
static PICTURES: std::sync::OnceLock<Pictures> = std::sync::OnceLock::new();

pub fn pictures(from: Pictures) {
    let _ = PICTURES.set(from);
}

/// A picture the program has, by its address on the overlay server (`/overlays/-/emotes/...`).
pub fn bundled_picture(url: &str) -> Option<std::borrow::Cow<'static, [u8]>> {
    let path = url
        .strip_prefix("/overlays/")?
        .strip_prefix(BUILT_IN)?
        .strip_prefix('/')?;
    if path.contains("..")
        || !["brands/", "badges/", "emotes/"]
            .iter()
            .any(|folder| path.starts_with(folder))
    {
        return None;
    }
    PICTURES.get()?(path)
}

/// The folder of what every page can use, in place of a group's name: `/overlays/-/...`.
pub const BUILT_IN: &str = "-";

/// The fonts' style sheet, written once: it never changes while Streamerz runs.
static FONTS_CSS: OnceLock<Box<[u8]>> = OnceLock::new();

/// What Streamerz itself has for a page: the pictures the window is drawn with, and the cover of the
/// song when the player gave it as a picture.
///
/// | path | is |
/// |---|---|
/// | `brands/<name>.svg` | a platform's or an app's logo (twitch, youtube, kick, tiktok, spotify...) |
/// | `badges/<platform>-<role>.svg` | a chat badge the platform has no picture address for |
/// | `emotes/tiktok/<name>.png` | a TikTok chat smiley (`[laughcry]`), which TikTok sends as a word |
/// | `icons/<name>.svg` | a Lucide icon in white, `icons/<rrggbb>/<name>.svg` in that colour |
/// | `cover` | the cover of the song playing (the `song` topic gives its address) |
/// | `guide` | the guide to making overlays, as a page |
/// | `streamerz.d.ts` | `window.streamerz` as TypeScript types, for an editor |
fn built_in(name: &str) -> Option<Served> {
    // The guide (docs/OVERLAYS.md, as the MCP tool `guide` gives it), drawn as a page.
    if name == "guide" {
        let text = serde_json::to_string(&crate::docs::guide("OVERLAYS")?)
            .ok()?
            .replace("</", "<\\/");
        let page = include_str!("../assets/overlays/guide.html").replace("__GUIDE__", &text);
        return Some(Served::Bytes(
            200,
            "text/html; charset=utf-8",
            Cow::Owned(page.into_bytes()),
        ));
    }
    if name == TYPES_FILE {
        return Some(Served::Bytes(
            200,
            "text/plain; charset=utf-8",
            Cow::Borrowed(TYPES.as_bytes()),
        ));
    }
    if name == "cover" {
        let bytes = crate::spotify::local::cover()?;
        let kind = if bytes.starts_with(b"\x89PNG") {
            "image/png"
        } else {
            "image/jpeg"
        };
        return Some(Served::Bytes(200, kind, Cow::Owned(bytes)));
    }
    if name == "fonts.css" {
        let css = FONTS_CSS.get_or_init(|| crate::core::fonts::css().into_bytes().into_boxed_slice());
        return Some(Served::Bytes(200, "text/css; charset=utf-8", Cow::Borrowed(css)));
    }
    if let Some(font) = name.strip_prefix("fonts/") {
        return Some(Served::Bytes(
            200,
            "font/woff2",
            Cow::Borrowed(crate::core::fonts::file(font)?),
        ));
    }
    let (path, color) = match name.strip_prefix("icons/").and_then(|rest| rest.split_once('/')) {
        Some((hex, icon)) if groups::is_color(&format!("#{hex}")) => (format!("icons/{icon}"), hex),
        _ => (name.to_string(), "ffffff"),
    };
    if !["icons/", "brands/", "badges/", "emotes/"]
        .iter()
        .any(|folder| path.starts_with(folder))
    {
        return None;
    }
    let bytes = PICTURES.get()?(&path)?;
    let bytes = if path.starts_with("icons/") {
        Cow::Owned(
            String::from_utf8_lossy(&bytes)
                .replace("stroke=\"black\"", &format!("stroke=\"#{color}\""))
                .into_bytes(),
        )
    } else {
        bytes
    };
    Some(Served::Bytes(200, mime(&path), bytes))
}

/// `POST /overlays/call` with `op: "avatar"` `{platform, userId}`: the picture of someone in the chat,
/// asked from the platform once and remembered (the same lookup as the Chat page's user card). Needs
/// `chat.read` or `alerts.read`. None: the request is another op, for `call`.
/// `streamerz.speak(text, {voice})`: the speech as a WAV for the page to play (in step with its own
/// alert), at an address kept two minutes. Needs `voice.speak`.
#[cfg(test)]
pub async fn speak(e: &Rc<Engine>, body: &[u8]) -> Option<(u16, Value)> {
    let req = serde_json::from_slice::<Value>(body).ok()?;
    if req["op"] != "speak" {
        return None;
    }
    Some(speak_req(e, &req).await)
}

async fn speak_req(e: &Rc<Engine>, req: &Value) -> (u16, Value) {
    let text = |k: &str| req.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let said = text("text");
    let (voice, speed, pitch, voices_cfg) = {
        let c = e.config();
        let group = match calling_group(&c, req) {
            Ok(group) => group,
            Err(refused) => return refused,
        };
        if let Err(error) = allowed(&c, group, "voice.speak") {
            return (403, json!({"ok": false, "error": error}));
        }
        let voice = Some(text("voice"))
            .filter(|v| !v.trim().is_empty())
            .unwrap_or_else(|| c.voices.voice.clone());
        let num = |k: &str, d: f64| req[k].as_f64().filter(|n| n.is_finite()).unwrap_or(d);
        (
            voice,
            num("speed", c.voices.speed),
            num("pitch", c.voices.pitch),
            c.voices.clone(),
        )
    };
    let said: String = said.chars().take(1000).collect();
    if said.trim().is_empty() {
        return (400, json!({"ok": false, "error": "there is no text to say"}));
    }
    let spoken = crate::voice::speak_with(&said, &voice, speed, pitch, &voices_cfg).await;
    if crate::engine::speech::waiting() == 0 {
        crate::voice::neural::maybe_unload_idle(voices_cfg.keep_loaded).await;
    }
    match spoken {
        Ok(wav) => {
            let ms = crate::engine::wav_length_ms(&wav);
            let url = keep_speech(&e.config(), wav);
            (200, json!({"ok": true, "url": url, "durationMs": ms}))
        }
        Err(error) => (500, json!({"ok": false, "error": error})),
    }
}

#[cfg(test)]
pub async fn avatar(e: &Rc<Engine>, body: &[u8]) -> Option<(u16, Value)> {
    let req = serde_json::from_slice::<Value>(body).ok()?;
    if req["op"] != "avatar" {
        return None;
    }
    Some(avatar_req(e, &req).await)
}

async fn avatar_req(e: &Rc<Engine>, req: &Value) -> (u16, Value) {
    let text = |k: &str| req.get(k).and_then(Value::as_str).unwrap_or("");
    let (platform, user) = (text("platform"), text("userId"));
    {
        let c = e.config();
        let group = match calling_group(&c, req) {
            Ok(group) => group,
            Err(refused) => return refused,
        };
        if allowed(&c, group, "chat.read").is_err() && allowed(&c, group, "alerts.read").is_err() {
            return (
                403,
                json!({"ok": false, "error": "this overlay may not ask about chatters (it needs chat.read or alerts.read)"}),
            );
        }
    }
    if user.is_empty() || !crate::engine::chatlog::PLATFORMS.contains(&platform) {
        return (200, json!({"ok": true, "url": ""}));
    }
    let facts = e.chatter_lookup(platform, user, &|_| {}).await;
    let url = facts
        .iter()
        .find(|fact| fact.0 == "Picture")
        .map_or("", |fact| fact.1.as_str());
    (200, json!({"ok": true, "url": url}))
}

pub async fn respond(tcp: &mut TcpStream, status: u16, kind: &str, body: &[u8]) -> std::io::Result<()> {
    let reason = match status {
        200 => "OK",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        _ => "Internal Server Error",
    };
    let head = format!(
        "HTTP/1.1 {status} {reason}\r\nConnection: close\r\nContent-Type: {kind}\r\nContent-Length: {}\r\n\
         Cache-Control: no-store\r\nAccess-Control-Allow-Origin: *\r\n\r\n",
        body.len()
    );
    tcp.write_all(head.as_bytes()).await?;
    tcp.write_all(body).await?;
    tcp.shutdown().await
}

/// The bytes a `Range` header asks for, of a file of `len` bytes: first and last, inclusive. None: the
/// header isn't one range of bytes (the whole file is sent); Err: it starts past the end.
pub fn range(header: &str, len: u64) -> Option<Result<(u64, u64), ()>> {
    let (from, to) = header.trim().strip_prefix("bytes=")?.split_once('-')?;
    let (from, to) = (from.trim(), to.trim());
    let found = if from.is_empty() {
        let last: u64 = to.parse().ok()?;
        (len.saturating_sub(last), len.checked_sub(1)?)
    } else {
        let first: u64 = from.parse().ok()?;
        let last = if to.is_empty() { u64::MAX } else { to.parse().ok()? };
        (first, last.min(len.saturating_sub(1)))
    };
    Some(if found.0 > found.1 || found.0 >= len {
        Err(())
    } else {
        Ok(found)
    })
}

/// A file from disk, read and sent in pieces (a long video never sits in memory), with the part a
/// player asks for (`Range`) and nothing at all when the browser already has this version (`ETag`).
pub async fn respond_disk(
    tcp: &mut TcpStream,
    kind: &str,
    path: &std::path::Path,
    wanted: Option<&str>,
    have: Option<&str>,
) -> std::io::Result<()> {
    use tokio::io::AsyncSeekExt;
    let opened = async {
        let file = tokio::fs::File::open(path).await?;
        let meta = file.metadata().await?;
        std::io::Result::Ok((file, meta))
    };
    let Ok((mut file, meta)) = opened.await else {
        return respond(tcp, 404, "text/plain; charset=utf-8", b"No such overlay file").await;
    };
    let len = meta.len();
    let changed = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_millis());
    let tag = format!("\"{len:x}-{changed:x}\"");
    use std::fmt::Write as _;
    let mut head = String::with_capacity(256);
    let write_common = |out: &mut String| {
        let _ = write!(
            out,
            "Connection: close\r\nContent-Type: {kind}\r\nETag: {tag}\r\nAccept-Ranges: bytes\r\n\
             Cache-Control: no-cache\r\nAccess-Control-Allow-Origin: *\r\n"
        );
    };
    if have.is_some_and(|h| h.split(',').any(|t| t.trim() == tag)) {
        head.push_str("HTTP/1.1 304 Not Modified\r\n");
        write_common(&mut head);
        head.push_str("\r\n");
        tcp.write_all(head.as_bytes()).await?;
        return tcp.shutdown().await;
    }
    let (first, last) = match wanted.and_then(|w| range(w, len)) {
        Some(Err(())) => {
            head.push_str("HTTP/1.1 416 Range Not Satisfiable\r\n");
            write_common(&mut head);
            let _ = write!(head, "Content-Range: bytes */{len}\r\nContent-Length: 0\r\n\r\n");
            tcp.write_all(head.as_bytes()).await?;
            return tcp.shutdown().await;
        }
        Some(Ok((first, last))) => {
            head.push_str("HTTP/1.1 206 Partial Content\r\n");
            write_common(&mut head);
            let _ = write!(head, "Content-Range: bytes {first}-{last}/{len}\r\n");
            (first, last)
        }
        None => {
            head.push_str("HTTP/1.1 200 OK\r\n");
            write_common(&mut head);
            (0, len.saturating_sub(1))
        }
    };
    let mut left = if len == 0 { 0 } else { last - first + 1 };
    let _ = write!(head, "Content-Length: {left}\r\n\r\n");
    tcp.write_all(head.as_bytes()).await?;
    if left == 0 {
        return tcp.shutdown().await;
    }
    if first > 0 {
        file.seek(std::io::SeekFrom::Start(first)).await?;
    }
    let mut buf = vec![0u8; (left as usize).min(64 << 10)];
    while left > 0 {
        let want = left.min(buf.len() as u64) as usize;
        let n = file.read(&mut buf[..want]).await?;
        if n == 0 {
            break;
        }
        tcp.write_all(&buf[..n]).await?;
        left -= n as u64;
    }
    tcp.shutdown().await
}

/// A page sends one `topic` or `event` per value. Older pages send comma-separated lists.
pub fn subscriptions(query: &str) -> Subs {
    let mut subs = Subs::new();
    let group = query_value(query, "group");
    let legacy_settings = group.contains(',').then(|| format!("Settings.{group}"));
    for pair in query.split('&') {
        let Some((key, value)) = pair.split_once('=') else {
            continue;
        };
        if !matches!(key, "topic" | "event" | "topics" | "events") {
            continue;
        }
        let value = crate::commands::url_decode(value);
        let mut insert = |item: &str| {
            if item.is_empty() {
                return;
            }
            let (source, kind) = match key {
                "topic" | "topics" => ("Overlay", item),
                _ => item.split_once('.').unwrap_or((item, "*")),
            };
            let (source, kind) = match (source, kind) {
                ("ObsStudio", kind) => ("Obs", kind),
                ("StreamerbotRemote", kind) => ("StreamerBotRemote", kind),
                ("Inputs", "KeyPress") => ("Inputs", "InputKeyPress"),
                ("Inputs", "MouseClick") => ("Inputs", "InputMouseClick"),
                ("Twitch", "FirstWords") => ("Twitch", "FirstWord"),
                ("Misc", "ClipboardChanged") => ("System", "ClipboardChanged"),
                ("Webhook", "CustomWebhook") => ("StreamerBot", "CustomWebook"),
                pair => pair,
            };
            subs.entry(source.into()).or_default().insert(kind.into());
        };
        if matches!(key, "topic" | "event") {
            insert(&value);
            continue;
        }
        let mut list = value.as_str();
        // Older bundled clients appended Settings last, before encoding the list.
        if let Some(settings) = legacy_settings.as_deref().filter(|_| key == "events") {
            if let Some(rest) = list.strip_suffix(settings) {
                if rest.is_empty() || rest.ends_with(',') {
                    insert(settings);
                    list = rest;
                }
            }
        }
        for item in list.split(',').map(str::trim) {
            insert(item);
        }
    }
    subs
}

/// The group whose page asks, when the query carries its name and token (`group=` and `token=`).
fn caller(c: &Config, query: &str) -> Option<String> {
    let group = query_value(query, "group");
    (!group.is_empty() && groups::exists(c, &group) && query_value(query, "token") == token(c, &group)).then_some(group)
}

/// A value of an address's query, decoded (empty when it isn't there).
fn query_value(query: &str, key: &str) -> String {
    query
        .split('&')
        .filter_map(|p| p.split_once('='))
        .find(|(k, _)| *k == key)
        .map(|(_, v)| crate::commands::url_decode(v))
        .unwrap_or_default()
}

/// The file a listening page says it is (`page=` is its address's path), for the inspector.
fn page_file(query: &str, group: &str) -> String {
    let path = query_value(query, "page");
    match path.split_once(&format!("/overlays/{group}/")) {
        Some((_, file)) => file.to_string(),
        None => path.rsplit('/').next().unwrap_or_default().to_string(),
    }
}

/// Applies the group's permissions to chat and alerts, and scopes settings to the caller.
#[cfg(test)]
pub fn permitted(c: &Config, subs: Subs, query: &str) -> Subs {
    let who = caller(c, query);
    permitted_for(c, subs, query, who.as_deref())
}

fn permitted_for(c: &Config, mut subs: Subs, query: &str, group: Option<&str>) -> Subs {
    let may = |p: &str| group.is_some_and(|g| has_permission(c, g, p));
    if let Some(chat) = subs.get_mut("Chat") {
        let (lines, alerts) = (may("chat.read"), may("alerts.read"));
        let wildcard = chat.remove("*");
        for (kind, permitted) in [("Line", lines), ("Removed", lines), ("Alert", alerts)] {
            if wildcard && permitted {
                chat.insert(kind.into());
            }
        }
        chat.retain(|k| match k.as_str() {
            "Line" | "Removed" => lines,
            "Alert" => alerts,
            _ => false,
        });
    }
    if let Some(settings) = subs.get_mut("Settings") {
        settings.retain(|g| group == Some(g.as_str()));
    }
    subs.retain(|_, kinds| !kinds.is_empty());
    // What the Overlays page's Test sends reaches the pages of that overlay alone, and so does the
    // word that one of its files was saved.
    if let Some(group) = group.filter(|_| !subs.is_empty()) {
        if is_preview(query) {
            subs.insert("Draft".into(), std::iter::once(group.to_owned()).collect());
        }
        subs.insert("Test".into(), std::iter::once(group.to_owned()).collect());
        subs.insert("Play".into(), std::iter::once(group.to_owned()).collect());
        subs.insert("Control".into(), std::iter::once(group.to_owned()).collect());
        subs.insert("Sound".into(), std::iter::once(group.to_owned()).collect());
        subs.insert("SoundStop".into(), std::iter::once(group.to_owned()).collect());
        subs.insert("Reload".into(), std::iter::once(group.to_owned()).collect());
    }
    subs
}

/// Stops a page's listening however its feed ends, also when the server is stopped mid-way.
struct Listening<'a>(&'a Engine, u64);

impl Drop for Listening<'_> {
    fn drop(&mut self) {
        self.0.unlisten(self.1);
        self.0.spotify_local_idle();
    }
}

/// A page's live feed: what it starts with (the current value of each topic it asked for, marked
/// `replay` so a page that only acts on a change tells it apart), then every event as it happens.
struct Feed<'a> {
    first: Vec<String>,
    queue: Rc<EventQueue>,
    open: Option<Open>,
    _listening: Listening<'a>,
}

fn feed<'a>(e: &'a Rc<Engine>, query: &str) -> Feed<'a> {
    let (subs, who) = {
        let c = e.config();
        let who = caller(&c, query);
        let subs = permitted_for(&c, subscriptions(query), query, who.as_deref());
        (subs, who)
    };
    let open = who.map(|group| {
        let file = page_file(query, &group);
        Open::new(group, file, &subs)
    });
    if let Some(open) = &open {
        watch_folder(e, &open.0);
    }
    let wanted = subs.get("Overlay").cloned().unwrap_or_default();
    let topics = if wanted.contains("*") {
        e.overlay_topics()
    } else {
        wanted.into_iter().collect()
    };
    let replay = |source: &str, kind: &str, data: Value| {
        json!({"replay": true, "timeStamp": crate::engine::globals::iso_now(),
            "event": {"source": source, "type": kind}, "data": data})
        .to_string()
    };
    let mut first: Vec<String> = Vec::new();
    if let Some(Open(group, _)) = &open {
        let c = e.config();
        let served = query_value(query, "served").parse::<u64>().ok();
        let wants = |source: &str| subs.get(source).is_some_and(|g| g.contains(group));
        if served.is_some_and(|served| wants("Reload") && saved_since(&c, group, served)) {
            // A file was saved while it was away: it loads again, and what follows would be lost.
            first.push(replay("Reload", group, json!({})));
        } else {
            // What changed while it was away (Streamerz restarted, the network dropped) reaches it as
            // it is now: its settings and the values of its live controls. A button is only pressed,
            // never kept, so none is pressed again.
            if wants("Draft") {
                first.push(replay(
                    "Draft",
                    group,
                    settings_with(&c, group, &e.overlay_draft(group)),
                ));
            } else if wants("Settings") {
                first.push(replay("Settings", group, settings(&c, group)));
            }
            if wants("Control") {
                for (control, value) in groups::controls(&c, group) {
                    if control.kind != "button" {
                        first.push(replay("Control", group, json!({"name": control.name, "value": value})));
                    }
                }
            }
        }
    }
    first.extend(
        topics
            .into_iter()
            .filter_map(|t| Some(replay("Overlay", &t, e.overlay_value(&t)?))),
    );
    // Only clients waiting for the first drawing ask for the end of the snapshot.
    if query_value(query, "ready") == "1" {
        first.push(r#"{"ready":true}"#.to_owned());
    }
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let queue = Rc::new(EventQueue::default());
    e.listen_external(id, &subs, &queue);
    // A page that shows the song has the player watched for as long as it is open.
    if e.listening("Overlay", "song") || e.listening("Overlay", "songrequests.queue") {
        e.spotify_local_start();
    }
    Feed {
        first,
        queue,
        open,
        _listening: Listening(e, id),
    }
}

/// How long a page may take to take in one message. One that stops reading with its connection left
/// open (the computer of a remote OBS gone to sleep) is let go, or what waits for it would grow.
const STALLED: std::time::Duration = std::time::Duration::from_secs(30);

/// The live feed as server-sent events (`GET /overlays/events`), until the page closes. Pages use
/// the WebSocket (`events_ws`): a browser keeps at most six of these open to one address, so the
/// seventh page would wait forever. This one stays for tools that read a plain stream.
pub async fn events(e: &Rc<Engine>, mut tcp: TcpStream, query: &str) -> std::io::Result<()> {
    let mut feed = feed(e, query);
    let session = async {
        tcp.write_all(
            b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-store\r\nConnection: close\r\n\
          Access-Control-Allow-Origin: *\r\n\r\n",
        )
        .await?;
        // What the page missed goes first, in one write that may take as long as any other.
        let mut first = String::new();
        for m in std::mem::take(&mut feed.first) {
            first.push_str("data: ");
            first.push_str(&m);
            first.push_str("\n\n");
        }
        tokio::time::timeout(STALLED, tcp.write_all(first.as_bytes()))
            .await
            .map_err(|_| std::io::Error::from(std::io::ErrorKind::TimedOut))??;
        let mut buf = [0u8; 256];
        let mut frame = Vec::new();
        loop {
            tokio::select! {
                m = feed.queue.front() => {
                    if let Some(open) = &feed.open { sent(&open.0, &m); }
                    frame.clear();
                    frame.extend_from_slice(b"data: ");
                    frame.extend_from_slice(m.as_bytes());
                    frame.extend_from_slice(b"\n\n");
                    let wrote = tokio::time::timeout(STALLED, tcp.write_all(&frame)).await;
                    match wrote {
                        Ok(Ok(())) => feed.queue.sent(),
                        Ok(Err(err)) => break Err(err),
                        Err(_) => break Err(std::io::ErrorKind::TimedOut.into()),
                    }
                }
                n = tcp.read(&mut buf) => {
                    if !matches!(n, Ok(x) if x > 0) { break Ok(()) }
                }
            }
        }
    };
    tokio::select! {
        biased;
        _ = feed.queue.overloaded() => Err(std::io::ErrorKind::TimedOut.into()),
        result = session => result,
    }
}

/// The live feed over a WebSocket on the HTTP port (the same address with `Upgrade: websocket`): one
/// text message of JSON per event. Unlike server-sent events, a browser sets no small limit on how
/// many pages hold one, so every source in OBS and every tab stays live.
pub async fn events_ws(e: &Rc<Engine>, mut tcp: TcpStream, query: &str, key: &str) -> std::io::Result<()> {
    use futures_util::{SinkExt, StreamExt};
    use tokio_tungstenite::tungstenite::{handshake::derive_accept_key, protocol::Role, Message};
    let accept = derive_accept_key(key.as_bytes());
    tcp.write_all(
        format!(
            "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
             Sec-WebSocket-Accept: {accept}\r\n\r\n"
        )
        .as_bytes(),
    )
    .await?;
    let mut ws = tokio_tungstenite::WebSocketStream::from_raw_socket(tcp, Role::Server, None).await;
    let mut feed = feed(e, query);
    let gone = |_| std::io::Error::from(std::io::ErrorKind::BrokenPipe);
    let session = async {
        // What the page missed goes first, and may take as long as any other message: events wait meanwhile.
        let first = std::mem::take(&mut feed.first);
        tokio::time::timeout(STALLED, async {
            for m in first {
                ws.feed(Message::text(m)).await?;
            }
            ws.flush().await
        })
        .await
        .map_err(|_| std::io::Error::from(std::io::ErrorKind::TimedOut))?
        .map_err(gone)?;
        loop {
            tokio::select! {
                m = feed.queue.front() => {
                    if let Some(open) = &feed.open { sent(&open.0, &m); }
                    tokio::time::timeout(STALLED, ws.send(Message::text(m.to_string())))
                        .await
                        .map_err(|_| std::io::Error::from(std::io::ErrorKind::TimedOut))?
                        .map_err(gone)?;
                    feed.queue.sent();
                }
                // Reading also answers the browser's pings; a close or an error ends the feed.
                m = ws.next() => {
                    if !matches!(m, Some(Ok(m)) if !m.is_close()) { break Ok(()) }
                }
            }
        }
    };
    tokio::select! {
        biased;
        _ = feed.queue.overloaded() => {}
        result = session => return result,
    }
    crate::servers::close_overloaded(&mut ws).await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wait_for_an_overlay_page_ends_when_one_opens() {
        crate::engine::tests::run(async {
            assert!(!wait_open("Waited", std::time::Duration::from_millis(20)).await);
            let waiting = tokio::task::spawn_local(wait_open("Waited", std::time::Duration::from_secs(5)));
            tokio::task::yield_now().await;
            let page = Open::new("Waited".into(), "index.html".into(), &Subs::default());
            assert!(waiting.await.unwrap());
            drop(page);
            assert_eq!(open_pages("Waited"), 0);
        });
    }

    #[test]
    fn the_script_goes_into_the_head_with_the_settings() {
        let out = page(
            "<html><head><title>x</title></head><body></body></html>",
            &json!({"a": "</script>"}),
            "G",
            "",
            "t0k",
        );
        assert!(out.contains("\"token\":\"t0k\""));
        // As browsers want it: `toLocaleDateString("en_US")` throws.
        assert!(
            out.contains("\"lang\":\"en-US\"") || !out.contains("\"lang\":\"en_"),
            "{out}"
        );
        let fonts = r#"<link rel="stylesheet" href="/overlays/-/fonts.css"><script>"#;
        assert!(out.starts_with(&format!("<html><head>{fonts}")));
        assert!(out.contains("<title>x</title>"));
        assert!(!out.contains("\"</script>\""), "a setting can't close the script");
        assert!(page("<p>hi</p>", &json!({}), "G", "http://h:1", "")
            .starts_with(r#"<link rel="stylesheet" href="http://h:1/overlays/-/fonts.css"><script>"#));
        let header = page("<!DOCTYPE html><body><header>x</header>", &json!({}), "G", "", "");
        assert!(header.starts_with(&format!("<!DOCTYPE html>{fonts}")), "{header}");
        assert!(page("<html><HEAD lang=en><p>", &json!({}), "G", "", "")
            .starts_with(&format!("<html><HEAD lang=en>{fonts}")));
    }

    #[test]
    fn a_page_calls_back_only_with_its_token_and_what_its_group_may() {
        use crate::engine::tests::{action, engine, log, run};
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let lines = run(async {
            let log = json!([log("T spun %slice%")]);
            let mut mine = action("a1", "Spin", log.clone());
            mine["group"] = "Wheel".into();
            let e = engine(json!({"actions": [mine, action("a2", "Other", log)]}));
            e.dev_mode();
            e.change(|c| {
                groups::set_meta(
                    c,
                    "Wheel",
                    groups::Meta {
                        description: "w".into(),
                        ..Default::default()
                    },
                )
                .unwrap()
            });
            let token = token(&e.config(), "Wheel");
            assert_eq!(token.len(), 32);
            assert_ne!(token, super::token(&e.config(), "Other group"));
            let ask = |mut req: Value| {
                req["group"] = req.get("group").cloned().unwrap_or("Wheel".into());
                req["token"] = req.get("token").cloned().unwrap_or(token.clone().into());
                call(&e, req.to_string().as_bytes())
            };
            // Not a page of ours: no token, another group's token, a group that isn't there.
            assert_eq!(ask(json!({"op": "get", "name": "x", "token": ""})).0, 403);
            assert_eq!(ask(json!({"op": "get", "name": "x", "group": "Nope"})).0, 403);
            assert_eq!(call(&e, b"not json").0, 400);
            assert_eq!(ask(json!({"op": "fly"})).0, 400);
            // Nothing granted: reading and publishing work, the rest is refused with the permission named.
            for (op, needs) in [("run", "actions.run"), ("say", "chat.send"), ("set", "values.write")] {
                let (status, answer) = ask(json!({"op": op, "action": "Spin", "text": "hi", "name": "n", "value": 1}));
                assert_eq!(status, 403, "{op}");
                assert!(answer["error"].as_str().unwrap().contains(needs), "{answer}");
            }
            assert_eq!(
                ask(json!({"op": "get", "name": "n"})).1,
                json!({"ok": true, "value": null})
            );
            assert_eq!(
                ask(json!({"op": "publish", "topic": "score", "value": {"n": 2}})).0,
                200
            );
            assert_eq!(e.overlay_value("score"), Some(json!({"n": 2})));
            assert_eq!(ask(json!({"op": "publish", "topic": ""})).0, 400);
            assert_eq!(ask(json!({"op": "log", "text": "T page line"})).0, 200);
            // Granted: its own actions only, chat, and values actions read as %group.name%.
            e.change(|c| {
                let mut m = groups::meta(c, "Wheel");
                m.permissions = PERMISSIONS.iter().map(|(p, _)| p.to_string()).collect();
                groups::set_meta(c, "Wheel", m).unwrap();
            });
            assert_eq!(
                ask(json!({"op": "run", "action": "Spin", "args": {"slice": "red"}})).0,
                200
            );
            assert_eq!(ask(json!({"op": "run", "action": "a1"})).0, 200);
            let (status, answer) = ask(json!({"op": "run", "action": "Other"}));
            assert!(
                status == 403 && answer["error"].as_str().unwrap().contains("no action"),
                "{answer}"
            );
            assert_eq!(ask(json!({"op": "set", "name": "wins", "value": 3})).0, 200);
            assert_eq!(ask(json!({"op": "set", "name": "no good", "value": 3})).0, 403);
            assert_eq!(ask(json!({"op": "get", "name": "wins"})).1["value"], 3);
            assert_eq!(groups::resolve(&e.config(), "Wheel", "%group.wins%"), "3");
            assert_eq!(ask(json!({"op": "say", "text": " "})).0, 403);
            assert_eq!(ask(json!({"op": "say", "text": "hi", "platform": "myspace"})).0, 403);
            assert_eq!(
                ask(json!({"op": "say", "text": "hello chat", "platform": "twitch"})).0,
                200
            );
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            let out = e.dev_take().unwrap_or_default();
            assert!(out.iter().any(|l| l.to_string().contains("hello chat")), "{out:?}");
        });
        assert_eq!(lines, ["T spun red", "T spun %slice%"]);
    }

    #[test]
    fn a_page_reads_the_chat_alerts_song_and_settings_only_as_its_group_may() {
        use crate::engine::tests::{engine, run};
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        run(async {
            let e = engine(json!({"actions": []}));
            let grant = |group: &str, permissions: &[&str]| {
                e.change(|c| {
                    groups::create(c, group);
                    let m = groups::Meta {
                        description: "d".into(),
                        permissions: permissions.iter().map(|p| p.to_string()).collect(),
                        ..Default::default()
                    };
                    groups::set_meta(c, group, m).unwrap();
                });
                format!("group={group}&token={}", token(&e.config(), group))
            };
            let wanted = "topics=song,viewers&events=Chat.Line,Chat.Alert,Chat.Removed,Chat.*,Settings.Reader,Settings.Other,Twitch.Follow";
            let subs = |who: &str| permitted(&e.config(), subscriptions(wanted), &format!("{wanted}&{who}"));
            // No token: what was open before stays open, the rest is dropped.
            let s = subs("group=Reader&token=wrong");
            assert!(!s.contains_key("Chat") && !s.contains_key("Settings"), "{s:?}");
            assert!(
                s["Overlay"].contains("viewers") && s["Overlay"].contains("song"),
                "topics are open"
            );
            assert!(s["Twitch"].contains("Follow"));
            let s = subs(&grant("Reader", &["chat.read"]));
            assert!(s["Chat"].contains("Line") && s["Chat"].contains("Removed") && !s["Chat"].contains("Alert"));
            assert!(!s["Chat"].contains("*"));
            assert_eq!(
                s["Settings"].iter().collect::<Vec<_>>(),
                ["Reader"],
                "its own settings only"
            );
            let s = subs(&grant("Alerts", &["alerts.read"]));
            assert_eq!(s["Chat"].iter().collect::<Vec<_>>(), ["Alert"]);

            // What a listening page is sent: a chat line, an event, a deleted message, a changed setting.
            let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
            let all = "events=Chat.Line,Chat.Alert,Chat.Removed,Settings.Reader";
            e.change(|c| {
                let mut m = groups::meta(c, "Reader");
                m.permissions.push("alerts.read".into());
                groups::set_meta(c, "Reader", m).unwrap();
            });
            let who = format!("group=Reader&token={}", token(&e.config(), "Reader"));
            e.listen(
                9,
                &permitted(&e.config(), subscriptions(all), &format!("{all}&{who}")),
                &tx,
            );
            let mut next = move || serde_json::from_str::<Value>(&rx.try_recv().expect("an event")).unwrap();
            e.inject_chat("twitch", "ana", "", "viewer", "hello", &Value::Null)
                .unwrap();
            let m = next();
            assert_eq!(
                (m["event"]["type"].as_str(), m["data"]["text"].as_str()),
                (Some("Line"), Some("hello"))
            );
            e.chat_remove("twitch", "m1", "");
            assert_eq!(
                next()["data"],
                json!({"platform": "twitch", "msgId": "m1", "userId": ""})
            );
            e.change(|c| {
                let mut v = groups::values(c, "Reader");
                v.insert("color".into(), "#fff".into());
                groups::set_values(c, "Reader", v).unwrap();
            });
            let m = next();
            assert_eq!(
                (m["event"]["source"].as_str(), m["data"]["color"].as_str()),
                (Some("Settings"), Some("#fff"))
            );
            let (status, answer) = call(
                &e,
                json!({"op": "chat", "group": "Reader", "token": token(&e.config(), "Reader"), "count": 5})
                    .to_string()
                    .as_bytes(),
            );
            assert_eq!(status, 200);
            assert_eq!(answer["lines"][0]["text"], "hello");
            let (status, _) = call(
                &e,
                json!({"op": "chat", "group": "Alerts", "token": token(&e.config(), "Alerts"), "alerts": false})
                    .to_string()
                    .as_bytes(),
            );
            assert_eq!(status, 403, "it may read alerts, not lines");
        });
    }

    #[test]
    fn a_draft_reaches_preview_pages_only_until_it_is_saved() {
        use crate::engine::tests::{engine, run};
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        run(async {
            let e = engine(json!({"actions": []}));
            e.change(|c| {
                groups::create(c, "Box");
                let m = groups::Meta {
                    description: "d".into(),
                    variables: vec![
                        groups::Def {
                            name: "color".into(),
                            label: "Color".into(),
                            kind: groups::Kind::Color,
                            default: json!("#000000"),
                            ..Default::default()
                        },
                        groups::Def {
                            name: "size".into(),
                            label: "Size".into(),
                            kind: groups::Kind::Slider,
                            default: json!(10),
                            min: Some(0.0),
                            max: Some(100.0),
                            ..Default::default()
                        },
                    ],
                    files: vec![groups::File {
                        name: "index.html".into(),
                        ..Default::default()
                    }],
                    ..Default::default()
                };
                groups::set_meta(c, "Box", m).unwrap();
            });
            let who = format!("group=Box&token={}", token(&e.config(), "Box"));
            let wanted = "events=Settings.Box";
            let (obs_tx, mut obs) = tokio::sync::mpsc::unbounded_channel();
            let (preview_tx, mut preview) = tokio::sync::mpsc::unbounded_channel();
            e.listen(
                1,
                &permitted(&e.config(), subscriptions(wanted), &format!("{wanted}&{who}")),
                &obs_tx,
            );
            let q = format!("{wanted}&{who}&preview=1");
            e.listen(2, &permitted(&e.config(), subscriptions(&q), &q), &preview_tx);
            let next = |rx: &mut tokio::sync::mpsc::UnboundedReceiver<Arc<str>>| {
                rx.try_recv().ok().map(|m| serde_json::from_str::<Value>(&m).unwrap())
            };

            let mut values = serde_json::Map::new();
            values.insert("color".into(), json!("#ff0000"));
            e.overlay_draft_set("Box", &values).unwrap();
            let m = next(&mut preview).expect("the preview hears the draft");
            assert_eq!(
                (m["event"]["source"].as_str(), m["data"]["color"].as_str()),
                (Some("Draft"), Some("#ff0000"))
            );
            assert!(next(&mut obs).is_none(), "OBS doesn't");
            assert_eq!(settings(&e.config(), "Box")["color"], "#000000", "nothing is saved");

            // A page opened as a preview starts with the draft; one opened plainly with the saved values.
            let draft = e.overlay_draft("Box");
            let served =
                |d: &serde_json::Map<String, Value>| match file_with(&e.config(), "/overlays/Box/index.html", d) {
                    Served::Bytes(_, _, body) => String::from_utf8(body.into_owned()).unwrap(),
                    Served::Disk(..) => String::new(),
                };
            assert!(served(&draft).contains("#ff0000") && !served(&serde_json::Map::new()).contains("#ff0000"));
            assert!(is_preview("preview=1") && is_preview("a=b&preview") && !is_preview("previews=1"));
            assert_eq!(group_of("/overlays/Box/index.html").as_deref(), Some("Box"));
            assert_eq!(group_of("/overlays/-/guide"), None);

            // A value that isn't one of the setting's is refused; one put back as saved is no change.
            values.insert("size".into(), json!(500));
            assert!(e.overlay_draft_set("Box", &values).is_err());
            let mut back = serde_json::Map::new();
            back.insert("size".into(), json!(10));
            e.change(|c| {
                let mut v = groups::values(c, "Box");
                v.insert("size".into(), json!(10));
                groups::set_values(c, "Box", v).unwrap();
            });
            while next(&mut preview).is_some() {}
            while next(&mut obs).is_some() {}
            e.overlay_draft_set("Box", &back).unwrap();
            assert_eq!(e.overlay_draft("Box").len(), 1, "only the color is a change");
            let m = next(&mut preview).unwrap();
            assert_eq!(
                m["data"]["color"], "#ff0000",
                "the preview keeps the draft over saved values"
            );

            // Revert one setting, then save: every page has the saved value, and the draft is gone.
            e.overlay_draft_revert("Box", Some("color"));
            assert!(e.overlay_draft("Box").is_empty());
            assert_eq!(next(&mut preview).unwrap()["data"]["color"], "#000000");
            e.overlay_draft_set(
                "Box",
                &values.iter().take(1).map(|(k, v)| (k.clone(), v.clone())).collect(),
            )
            .unwrap();
            assert_eq!(e.overlay_draft_save("Box").unwrap(), 1);
            assert!(e.overlay_draft("Box").is_empty());
            assert_eq!(settings(&e.config(), "Box")["color"], "#ff0000");
            let heard: Vec<Value> = std::iter::from_fn(|| next(&mut obs)).collect();
            assert!(
                heard
                    .iter()
                    .any(|m| m["event"]["source"] == "Settings" && m["data"]["color"] == "#ff0000"),
                "{heard:?}"
            );
            assert!(
                !heard.iter().any(|m| m["event"]["source"] == "Draft"),
                "OBS never hears a draft"
            );
        });
    }

    #[test]
    fn pages_are_served_the_programs_own_pictures() {
        pictures(|path| match path {
            "icons/heart.svg" => Some(std::borrow::Cow::Borrowed(b"<svg stroke=\"black\"/>")),
            "brands/twitch.svg" => Some(std::borrow::Cow::Borrowed(b"<svg/>")),
            "emotes/tiktok/laughcry.png" => Some(std::borrow::Cow::Borrowed(b"\x89PNG")),
            _ => None,
        });
        let c = Config::default();
        let get = |path: &str| {
            let (status, kind, body) = file(&c, path).read();
            (status, kind, String::from_utf8_lossy(&body).into_owned())
        };
        // A TikTok smiley, for an overlay page and for the window's picture cache alike.
        assert_eq!(get("/overlays/-/emotes/tiktok/laughcry.png").1, "image/png");
        assert_eq!(
            bundled_picture(&crate::tiktok::smiley_url("laughcry")).as_deref(),
            Some(&b"\x89PNG"[..])
        );
        assert!(bundled_picture("/overlays/-/emotes/../icons/heart.svg").is_none());
        assert!(bundled_picture("/overlays/group/emotes/tiktok/laughcry.png").is_none());
        // An icon is white unless the address names a colour.
        let (status, kind, body) = get("/overlays/-/icons/heart.svg");
        assert_eq!((status, kind), (200, "image/svg+xml"));
        assert!(body.contains("stroke=\"#ffffff\""), "{body}");
        assert!(get("/overlays/-/icons/ff5c8a/heart.svg")
            .2
            .contains("stroke=\"#ff5c8a\""));
        assert_eq!(get("/overlays/-/brands/twitch.svg").0, 200);
        // Only the folders of pictures, and only what is in them.
        for path in [
            "/overlays/-/icons/nope.svg",
            "/overlays/-/icons/zzzzzz/heart.svg",
            "/overlays/-/locales/en_US.json",
            "/overlays/-/cover",
            "/overlays/-/",
        ] {
            assert_eq!(get(path).0, 404, "{path}");
        }
    }

    #[test]
    fn a_page_that_opens_gets_the_topics_values_marked_as_old_and_asks_for_pictures_only_as_it_may() {
        use crate::engine::tests::{engine, run};
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        run(async {
            let e = engine(json!({"actions": []}));
            e.overlay_publish("score", json!({"home": 1}));
            let page = feed(&e, "topics=score,none");
            assert_eq!(page.first.len(), 1);
            let first: Value = serde_json::from_str(&page.first[0]).unwrap();
            assert_eq!(
                (&first["replay"], &first["event"]["type"], &first["data"]["home"]),
                (&json!(true), &json!("score"), &json!(1))
            );
            e.overlay_publish("score", json!({"home": 2}));
            let event = tokio::time::timeout(STALLED, page.queue.front()).await.unwrap();
            let next: Value = serde_json::from_str(&event).unwrap();
            assert!(next.get("replay").is_none() && next["data"]["home"] == 2, "{next}");
            page.queue.sent();
            drop(page);
            assert!(!e.listening("Overlay", "score"), "a closed page listens no more");

            // The picture of a chatter: another op is left to `call`, and it needs a permission.
            e.change(|c| {
                groups::create(c, "Cards");
                groups::set_meta(
                    c,
                    "Cards",
                    groups::Meta {
                        description: "d".into(),
                        ..Default::default()
                    },
                )
                .unwrap();
            });
            let ask = |op: &str, platform: &str| {
                json!({"op": op, "group": "Cards", "token": token(&e.config(), "Cards"), "platform": platform, "userId": "1"})
                    .to_string()
            };
            assert!(avatar(&e, ask("get", "twitch").as_bytes()).await.is_none());
            let (status, answer) = avatar(&e, ask("avatar", "twitch").as_bytes()).await.unwrap();
            assert!(
                status == 403 && answer["error"].as_str().unwrap().contains("alerts.read"),
                "{answer}"
            );
            e.change(|c| {
                let mut m = groups::meta(c, "Cards");
                m.permissions = vec!["alerts.read".into()];
                groups::set_meta(c, "Cards", m).unwrap();
            });
            assert_eq!(
                avatar(&e, ask("avatar", "myspace").as_bytes()).await.unwrap(),
                (200, json!({"ok": true, "url": ""}))
            );
            let wrong = json!({"op": "avatar", "group": "Cards", "token": "no", "platform": "twitch", "userId": "1"});
            assert_eq!(avatar(&e, wrong.to_string().as_bytes()).await.unwrap().0, 403);
        });
    }

    #[test]
    fn an_overloaded_overlay_replays_the_latest_topic_value_on_reconnect() {
        use crate::engine::{
            events::MAX_PENDING_EVENTS,
            tests::{engine, run},
        };
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        run(async {
            let e = engine(json!({"actions": []}));
            let stalled = feed(&e, "topics=score");
            for score in 0..=MAX_PENDING_EVENTS {
                e.overlay_publish("score", json!(score));
            }
            assert!(!e.listening("Overlay", "score"));
            tokio::time::timeout(STALLED, stalled.queue.overloaded()).await.unwrap();
            drop(stalled);

            let page = feed(&e, "topics=score");
            assert_eq!(page.first.len(), 1);
            let replay: Value = serde_json::from_str(&page.first[0]).unwrap();
            assert_eq!(replay["replay"], true);
            assert_eq!(replay["data"], json!(MAX_PENDING_EVENTS));
            e.overlay_publish("score", json!("live"));
            let event = tokio::time::timeout(STALLED, page.queue.front()).await.unwrap();
            let live: Value = serde_json::from_str(&event).unwrap();
            assert_eq!(live["data"], "live");
            assert!(live.get("replay").is_none());
        });
    }

    #[test]
    fn a_saved_file_tells_the_groups_open_pages_to_load_again() {
        use crate::engine::tests::{engine, run};
        use crate::fswatch::Change;
        use base64::Engine as _;
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        // An editor's scratch files are not a save of the overlay.
        for (name, counts) in [
            ("index.html", true),
            ("css/look.css", true),
            (".index.html.swp", false),
            ("index.html~", false),
            ("4913", false),
            ("page.tmp", false),
        ] {
            assert_eq!(saved(&Change::Modified(name.into())), counts, "{name}");
        }
        assert!(saved(&Change::Back));
        run(async {
            let e = engine(json!({"actions": []}));
            e.change(|c| {
                groups::create(c, "Live edit");
                let meta = groups::Meta {
                    description: "d".into(),
                    files: vec![groups::File {
                        name: "index.html".into(),
                        content: base64::engine::general_purpose::STANDARD.encode("<p>one</p>"),
                        ..Default::default()
                    }],
                    ..Default::default()
                };
                groups::set_meta(c, "Live edit", meta).unwrap();
            });
            let path = groups::file_path(&e.config(), "Live edit", "index.html").expect("the file is on disk");
            let who = format!("group=Live%20edit&token={}", token(&e.config(), "Live edit"));
            let page = feed(&e, &format!("topics=score&{who}"));
            assert!(
                WATCHED.with_borrow(|w| w.contains_key("Live edit")),
                "its folder is watched"
            );
            // The watch needs a moment to start; then a save reaches the page once it has settled.
            tokio::time::sleep(std::time::Duration::from_millis(150)).await;
            std::fs::write(&path, "<p>two</p>").unwrap();
            let told = tokio::time::timeout(std::time::Duration::from_secs(5), page.queue.front())
                .await
                .expect("the page is told");
            let told: Value = serde_json::from_str(&told).unwrap();
            assert_eq!(
                (&told["event"]["source"], &told["event"]["type"]),
                (&json!("Reload"), &json!("Live edit"))
            );
            // A page of another group is not told, and the watch ends with the last page.
            drop(page);
            assert!(!WATCHED.with_borrow(|w| w.contains_key("Live edit")));
            let _ = groups::set_meta(&mut crate::Config::default(), "Live edit", groups::Meta::default());
        });
    }

    #[test]
    fn a_page_that_connects_again_gets_the_settings_and_controls_it_missed_or_loads_again() {
        use crate::engine::tests::{engine, run};
        use base64::Engine as _;
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        run(async {
            let e = engine(json!({"actions": []}));
            e.change(|c| {
                groups::create(c, "Comeback");
                let meta = groups::Meta {
                    description: "d".into(),
                    variables: vec![groups::Def {
                        name: "current".into(),
                        label: "Count now".into(),
                        kind: groups::Kind::Number,
                        default: json!(0),
                        ..Default::default()
                    }],
                    files: vec![groups::File {
                        name: "index.html".into(),
                        content: base64::engine::general_purpose::STANDARD.encode("<p>goal</p>"),
                        ..Default::default()
                    }],
                    template: groups::Template {
                        controls: vec![
                            groups::Control {
                                name: "show".into(),
                                kind: "toggle".into(),
                                default: json!(true),
                                ..Default::default()
                            },
                            groups::Control {
                                name: "pop".into(),
                                kind: "button".into(),
                                ..Default::default()
                            },
                        ],
                        ..Default::default()
                    },
                    ..Default::default()
                };
                groups::set_meta(c, "Comeback", meta).unwrap();
            });
            // The page as Streamerz serves it carries when that was.
            let served = match file(&e.config(), "/overlays/Comeback/index.html") {
                Served::Bytes(_, _, body) => String::from_utf8(body.into_owned()).unwrap(),
                Served::Disk(..) => String::new(),
            };
            let stamp: u64 = served
                .split("\"served\":")
                .nth(1)
                .unwrap()
                .split(|c: char| !c.is_ascii_digit())
                .next()
                .unwrap()
                .parse()
                .unwrap();
            assert!(
                !page("<p>x</p>", &json!({}), "Comeback", "http://h:1", "").contains("\"served\":"),
                "a copy has none"
            );
            let who = format!(
                "events=Settings.Comeback&group=Comeback&token={}",
                token(&e.config(), "Comeback")
            );
            let q = format!("{who}&served={stamp}");
            let first = |q: &str| -> Vec<Value> {
                let page = feed(&e, q);
                page.first.iter().map(|m| serde_json::from_str(m).unwrap()).collect()
            };
            let source = |m: &Value| m["event"]["source"].as_str().unwrap_or_default().to_string();

            // Connected: what it has now, never the button.
            let now = first(&q);
            assert_eq!(
                now.iter().map(source).collect::<Vec<_>>(),
                ["Settings", "Control"],
                "{now:?}"
            );
            assert_eq!(
                (&now[0]["data"]["current"], &now[0]["replay"]),
                (&json!(0), &json!(true))
            );
            assert_eq!(
                now[1]["data"],
                json!({"name": "show", "value": true}),
                "no old value: not a change"
            );

            // Away: the count is set again and the overlay hidden. Coming back, it has both.
            e.overlay_control_set("Comeback", "show", &json!(false), "window", true)
                .unwrap();
            e.overlay_control_set("Comeback", "pop", &Value::Null, "window", true)
                .unwrap();
            e.change(|c| {
                let mut v = groups::values(c, "Comeback");
                v.insert("current".into(), json!(7));
                groups::set_values(c, "Comeback", v).unwrap();
            });
            let back = first(&q);
            assert_eq!(
                back.iter().map(source).collect::<Vec<_>>(),
                ["Settings", "Control"],
                "{back:?}"
            );
            assert_eq!(back[0]["data"]["current"], 7);
            assert_eq!(back[1]["data"], json!({"name": "show", "value": false}));
            // A preview page gets the draft over them, not the saved settings.
            let mut draft = serde_json::Map::new();
            draft.insert("current".into(), json!(9));
            e.overlay_draft_set("Comeback", &draft).unwrap();
            let preview = first(&format!("{q}&preview=1"));
            assert_eq!(
                (source(&preview[0]), &preview[0]["data"]["current"]),
                ("Draft".into(), &json!(9))
            );
            e.overlay_draft_revert("Comeback", None);

            // A file saved while it was away: it loads again, and that is all it gets.
            let path = groups::file_path(&e.config(), "Comeback", "index.html").unwrap();
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            std::fs::write(&path, "<p>goal 2</p>").unwrap();
            let reload = first(&q);
            assert_eq!(reload.iter().map(source).collect::<Vec<_>>(), ["Reload"], "{reload:?}");
            // Served after it, with no stamp (an older page) or with a file dated in the future: no reload.
            assert_eq!(first(&format!("{who}&served={}", now_ms())).len(), 2);
            assert_eq!(first(&who).len(), 2);
            let later = std::time::SystemTime::now() + std::time::Duration::from_secs(3600);
            std::fs::File::options()
                .write(true)
                .open(&path)
                .unwrap()
                .set_modified(later)
                .unwrap();
            assert_eq!(first(&q).len(), 2, "a clock put back doesn't reload forever");
            e.change(|c| {
                groups::set_meta(c, "Comeback", groups::Meta::default()).unwrap();
            });
        });
    }

    #[test]
    fn the_guide_tells_of_everything_a_page_can_use() {
        let guide = crate::docs::guide("OVERLAYS").expect("docs/OVERLAYS.md is a guide");
        // Every call of `window.streamerz`: the names at the top of the object in the page script.
        let object = CLIENT.split_once("const streamerz = {").unwrap().1;
        let mut calls = Vec::new();
        for line in object.lines() {
            let Some(rest) = line.strip_prefix("    ") else {
                continue;
            };
            if rest.starts_with(' ') || rest.starts_with("//") || rest.starts_with('}') {
                continue;
            }
            let name: String = rest.chars().take_while(|c| c.is_alphanumeric()).collect();
            if !name.is_empty()
                && (rest[name.len()..].starts_with(':')
                    || rest[name.len()..].starts_with('(')
                    || rest[name.len()..].starts_with(','))
            {
                calls.push(name);
            }
        }
        for expected in [
            "settings", "on", "event", "chat", "line", "avatar", "song", "position", "say", "publish",
        ] {
            assert!(
                calls.iter().any(|c| c == expected),
                "{expected} was not read from the script: {calls:?}"
            );
        }
        for call in calls.iter().filter(|c| *c != "group" && *c != "state") {
            assert!(
                guide.contains(&format!("streamerz.{call}")),
                "the guide does not tell of streamerz.{call}"
            );
        }
        // The types file names every call too, so an editor offers them all.
        for call in &calls {
            let named = [format!("    {call}("), format!("    readonly {call}:")];
            assert!(
                named.iter().any(|n| TYPES.contains(n.as_str())),
                "streamerz.d.ts does not declare {call}"
            );
        }
        // Every permission, kind of setting, folder of pictures and example.
        for (permission, _) in PERMISSIONS {
            assert!(guide.contains(&format!("`{permission}`")), "{permission}");
        }
        for kind in groups::Kind::ALL {
            assert!(
                guide.contains(&format!("`{}`", kind.name())),
                "the kind {}",
                kind.name()
            );
        }
        for word in [
            "`section`",
            "`showIf`",
            "`min`",
            "`max`",
            "`step`",
            "`options`",
            "template.test",
        ] {
            assert!(guide.contains(word), "{word}");
        }
        for path in [
            "brands/<name>.svg",
            "badges/<platform>-<role>.svg",
            "icons/<name>.svg",
            "`cover`",
            "`guide`",
        ] {
            assert!(guide.contains(path), "{path}");
        }
        for example in crate::examples::ALL {
            let name = crate::examples::package(example.slug).unwrap().name;
            assert!(guide.contains(&format!("| {name} |")), "the example {name}");
        }
        // And the guide is served as a page that holds it.
        let (status, kind, page) = file(&Config::default(), "/overlays/-/guide").read();
        let page = String::from_utf8(page).unwrap();
        assert_eq!((status, kind), (200, "text/html; charset=utf-8"));
        assert!(page.contains("Work on a page") && !page.contains("__GUIDE__"));
    }

    #[test]
    fn a_page_speaks_only_with_its_permission() {
        use crate::engine::tests::{engine, run};
        run(async {
            let e = engine(json!({"actions": []}));
            e.change(|c| {
                groups::create(c, "Talk");
                let mut meta = groups::meta(c, "Talk");
                meta.files.push(groups::File {
                    name: "index.html".into(),
                    ..Default::default()
                });
                let _ = groups::set_meta(c, "Talk", meta);
            });
            let token = token(&e.config(), "Talk");
            let ask = |body: Value| body.to_string().into_bytes();
            assert!(
                speak(&e, &ask(json!({"op": "avatar"}))).await.is_none(),
                "another call goes on"
            );
            let (status, _) = speak(
                &e,
                &ask(json!({"op": "speak", "group": "Talk", "token": "x", "text": "hi"})),
            )
            .await
            .unwrap();
            assert_eq!(status, 403, "a page that isn't the overlay's");
            let (status, answer) = speak(
                &e,
                &ask(json!({"op": "speak", "group": "Talk", "token": token, "text": "hi"})),
            )
            .await
            .unwrap();
            assert_eq!(status, 403, "{answer}");
            assert!(answer["error"].as_str().unwrap().contains("voice.speak"), "{answer}");
            e.change(|c| {
                let mut meta = groups::meta(c, "Talk");
                meta.permissions = vec!["voice.speak".into()];
                let _ = groups::set_meta(c, "Talk", meta);
            });
            let (status, _) = speak(
                &e,
                &ask(json!({"op": "speak", "group": "Talk", "token": token, "text": "  "})),
            )
            .await
            .unwrap();
            assert_eq!(status, 400, "nothing to say");
            // A speech kept for the pages is served at its address for a while.
            let url = keep_speech(&e.config(), b"RIFFdata".to_vec());
            let path = url
                .split("/overlays/")
                .nth(1)
                .map(|p| format!("/overlays/{p}"))
                .unwrap();
            assert!(matches!(
                file_with(&e.config(), &path, &Default::default()),
                Served::Bytes(200, "audio/wav", _)
            ));
        });
    }

    #[test]
    fn unknown_permissions_are_refused() {
        let m = groups::Meta {
            permissions: vec!["chat.send".into(), "everything".into()],
            ..Default::default()
        };
        assert_eq!(m.validate(), Err("unknown permission: everything".into()));
    }

    #[test]
    fn pages_ask_for_topics_and_events() {
        let s = subscriptions("topics=viewers,ad&events=Spotify.TrackChanged%2CTwitch.*");
        assert!(s["Overlay"].contains("viewers") && s["Overlay"].contains("ad"));
        assert!(s["Spotify"].contains("TrackChanged") && s["Twitch"].contains("*"));
        assert!(subscriptions("topics=&events=").is_empty());
    }

    #[test]
    fn names_are_encoded_in_urls() {
        assert_eq!(uri_component("My group/1.html"), "My%20group%2F1.html");
        assert_eq!(
            url_at("http://h:1", "My/group", "img/a b.png"),
            "http://h:1/overlays/My%2Fgroup/img/a%20b.png"
        );
    }

    #[test]
    fn addresses_decode_as_utf8_text() {
        assert_eq!(crate::commands::url_decode("Doa%C3%A7%C3%A3o"), "Doação");
        assert_eq!(crate::commands::url_decode("My%20group%2F1.html"), "My group/1.html");
        assert_eq!(crate::commands::url_decode("a+b"), "a b", "a space as a form sends it");
        assert_eq!(crate::commands::url_decode("a%2Bb"), "a+b");
        assert_eq!(
            crate::commands::url_decode("100%"),
            "100%",
            "a % with no hex after it stays"
        );
        assert_eq!(crate::commands::url_decode("%zz%4"), "%zz%4");
        assert_eq!(crate::commands::url_decode("%+1"), "% 1", "a sign is not a hex digit");
        assert_eq!(
            crate::commands::url_decode("%FF"),
            "\u{FFFD}",
            "bytes that aren't UTF-8 don't panic"
        );
        for name in ["Doação", "Ünïcödé 🎉", "a b/c+d.png", "100% Hype"] {
            assert_eq!(crate::commands::url_decode(&uri_component(name)), name, "{name}");
        }
        assert_eq!(query_value("a=1&group=Doa%C3%A7%C3%A3o&token=x", "group"), "Doação");
        assert_eq!(query_value("a=1", "group"), "");
        assert_eq!(
            page_file("page=%2Foverlays%2FDoa%C3%A7%C3%A3o%2Fimg%2Fa.html", "Doação"),
            "img/a.html"
        );
    }

    #[test]
    fn an_overlay_with_an_accented_name_is_served_and_its_pages_known() {
        use base64::Engine as _;
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut c = Config::default();
        groups::create(&mut c, "Alertas de Doação");
        let meta = groups::Meta {
            description: "d".into(),
            files: vec![
                groups::File {
                    name: "index.html".into(),
                    content: base64::engine::general_purpose::STANDARD.encode("<p>oi</p>"),
                    ..Default::default()
                },
                groups::File {
                    name: "star.svg".into(),
                    content: base64::engine::general_purpose::STANDARD.encode("<svg/>"),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        groups::set_meta(&mut c, "Alertas de Doação", meta).unwrap();
        let page = url_at("", "Alertas de Doação", "index.html");
        assert_eq!(group_of(&page).as_deref(), Some("Alertas de Doação"));
        let (status, kind, body) = file(&c, &page).read();
        assert_eq!((status, kind), (200, "text/html; charset=utf-8"));
        assert!(String::from_utf8(body).unwrap().contains("<p>oi</p>"));
        let (status, kind, _) = file(&c, &url_at("", "Alertas de Doação", "star.svg")).read();
        assert_eq!((status, kind), (200, "image/svg+xml"));
        // Its pages listen with their group's name and token, encoded as a browser does.
        let query = format!(
            "topics=a&group={}&token={}",
            uri_component("Alertas de Doação"),
            token(&c, "Alertas de Doação")
        );
        assert_eq!(caller(&c, &query).as_deref(), Some("Alertas de Doação"));
        let _ = groups::set_meta(&mut c, "Alertas de Doação", groups::Meta::default());
    }

    #[test]
    fn overlay_calls_report_full_topics_and_chat_destinations() {
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let e = crate::engine::tests::engine(json!({"actions": []}));
            let group = "Overlay Call Limits";
            e.change(|c| {
                groups::create(c, group);
                groups::set_meta(
                    c,
                    group,
                    groups::Meta {
                        permissions: vec!["chat.send".into()],
                        ..Default::default()
                    },
                )
                .unwrap();
            });
            let token = token(&e.config(), group);
            let ask = |mut req: Value| {
                req["group"] = group.into();
                req["token"] = token.clone().into();
                call(&e, req.to_string().as_bytes())
            };
            assert_eq!(
                ask(json!({"op": "say", "text": "hi", "platform": "all"})).1["ok"],
                false
            );
            e.dev_mode();
            let (status, response) = ask(json!({"op": "say", "text": "hi", "platform": "tiktok"}));
            assert_eq!(status, 200, "{response}");
            assert_eq!(response["platforms"], json!(["tiktok"]));
            assert_eq!(e.dev_take().unwrap()[0]["platform"], "tiktok");
            assert_eq!(
                ask(json!({"op": "say", "text": "x".repeat(151), "platform": "tiktok"})).1["ok"],
                false
            );
            for i in 0..64 {
                assert!(e.overlay_publish(&format!("topic{i}"), json!(i)));
            }
            let (status, response) = ask(json!({"op": "publish", "topic": "overflow", "value": 1}));
            assert_eq!(status, 409);
            assert_eq!(response["ok"], false);
            assert_eq!(ask(json!({"op": "publish", "topic": "topic0", "value": 1})).0, 200);
            e.change(|c| groups::set_meta(c, group, groups::Meta::default()).unwrap());
        });
    }

    #[test]
    fn overlay_assets_use_the_page_origin_and_encoded_paths() {
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let e = crate::engine::tests::engine(json!({"actions": []}));
            let group = "LAN Overlay";
            e.change(|c| {
                c.http.address = "0.0.0.0".into();
                groups::create(c, group);
                groups::set_meta(
                    c,
                    group,
                    groups::Meta {
                        variables: vec![
                            groups::Def {
                                name: "picture".into(),
                                label: "Picture".into(),
                                kind: groups::Kind::File,
                                default: json!("img/a b.png"),
                                ..Default::default()
                            },
                            groups::Def {
                                name: "sound".into(),
                                label: "Sound".into(),
                                kind: groups::Kind::Sound,
                                default: json!({"file": "ping.ogg", "volume": 50}),
                                ..Default::default()
                            },
                        ],
                        files: vec![groups::File {
                            name: "ping.ogg".into(),
                            ..Default::default()
                        }],
                        ..Default::default()
                    },
                )
                .unwrap();
            });
            let config = e.config();
            let values = settings(&config, group);
            assert_eq!(values["picture"], "/overlays/LAN%20Overlay/img/a%20b.png");
            assert_eq!(
                values["sound"],
                json!({"file": "/overlays/LAN%20Overlay/ping.ogg", "volume": 0.5})
            );
            let draft = serde_json::Map::from_iter([("picture".into(), json!("https://example.com/picture.png"))]);
            assert_eq!(
                settings_with(&config, group, &draft)["picture"],
                "https://example.com/picture.png"
            );
            let speech = keep_speech(&config, b"RIFFtest".to_vec());
            assert!(speech.starts_with("/overlays/-/speech/"));
            assert!(matches!(file(&config, &speech), Served::Bytes(200, "audio/wav", _)));
            drop(config);

            let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
            e.listen(1, &Subs::from([("Sound".into(), [group.into()].into())]), &tx);
            e.overlay_sound(group, "ping.ogg", "ping", 0.5).unwrap();
            let sound: Value = serde_json::from_str(&rx.try_recv().unwrap()).unwrap();
            assert_eq!(sound["data"]["url"], "/overlays/LAN%20Overlay/ping.ogg");
            e.change(|c| groups::set_meta(c, group, groups::Meta::default()).unwrap());
        });
    }

    #[test]
    fn legacy_overlay_subscriptions_use_current_events() {
        let subs = subscriptions("events=ObsStudio.SceneChanged,Inputs.KeyPress,Inputs.MouseClick,Twitch.FirstWords,StreamerbotRemote.InstanceSignal,Misc.ClipboardChanged,Webhook.CustomWebhook");
        for (source, kind) in [
            ("Obs", "SceneChanged"),
            ("Inputs", "InputKeyPress"),
            ("Inputs", "InputMouseClick"),
            ("Twitch", "FirstWord"),
            ("StreamerBotRemote", "InstanceSignal"),
            ("System", "ClipboardChanged"),
            ("StreamerBot", "CustomWebook"),
        ] {
            assert!(subs.get(source).is_some_and(|kinds| kinds.contains(kind)));
        }
    }

    #[test]
    fn audited_wire_events_match_get_events() {
        let events: Value = serde_json::from_str(include_str!("events.json")).unwrap();
        let emit = regex_lite::Regex::new(r#"\.emit\(\s*"([^"]+)",\s*"([^"]+)""#).unwrap();
        let audited = |source: &str, kind: &str| {
            matches!(
                source,
                "Obs"
                    | "ObsStudio"
                    | "Inputs"
                    | "System"
                    | "StreamerBot"
                    | "Webhook"
                    | "StreamerBotRemote"
                    | "StreamerbotRemote"
            ) || matches!(
                (source, kind),
                ("Twitch", "FirstWord" | "FirstWords") | ("Misc", "ClipboardChanged")
            )
        };
        let mut missing = Vec::new();
        for source_code in [
            include_str!("obs.rs"),
            include_str!("hotkeys.rs"),
            include_str!("engine/rest.rs"),
            include_str!("twitch.rs"),
            include_str!("engine.rs"),
        ] {
            for pair in emit
                .captures_iter(source_code)
                .filter(|pair| audited(&pair[1], &pair[2]))
            {
                if !events[&pair[1]]
                    .as_array()
                    .is_some_and(|kinds| kinds.iter().any(|kind| kind == &pair[2]))
                {
                    missing.push(format!("{}.{}", &pair[1], &pair[2]));
                }
            }
        }
        assert!(missing.is_empty(), "Missing from GetEvents: {}", missing.join(", "));
    }

    #[test]
    fn chat_event_wildcards_keep_only_the_permitted_events() {
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut c = Config::default();
        let group = "Chat Wildcards";
        groups::create(&mut c, group);
        let who = format!("group={}&token={}&event=Chat.*", uri_component(group), token(&c, group));
        for (permissions, expected) in [
            (vec![], vec![]),
            (vec!["chat.read"], vec!["Line", "Removed"]),
            (vec!["alerts.read"], vec!["Alert"]),
            (vec!["chat.read", "alerts.read"], vec!["Alert", "Line", "Removed"]),
        ] {
            groups::set_meta(
                &mut c,
                group,
                groups::Meta {
                    permissions: permissions.into_iter().map(str::to_owned).collect(),
                    ..Default::default()
                },
            )
            .unwrap();
            let sub = permitted(&c, subscriptions(&who), &who);
            let mut kinds: Vec<_> = sub.get("Chat").into_iter().flatten().map(String::as_str).collect();
            kinds.sort_unstable();
            assert_eq!(kinds, expected);
        }
        let wrong = who.replace(&token(&c, group), "invalid");
        assert!(!permitted(&c, subscriptions(&wrong), &wrong).contains_key("Chat"));
        groups::set_meta(&mut c, group, groups::Meta::default()).unwrap();
    }

    #[test]
    fn overlay_group_commas_stay_inside_topics_and_events() {
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut c = Config::default();
        groups::create(&mut c, "Goals, subs");
        let meta = groups::Meta {
            description: "d".into(),
            ..Default::default()
        };
        groups::set_meta(&mut c, "Goals, subs", meta).unwrap();
        let who = format!(
            "group={}&token={}",
            uri_component("Goals, subs"),
            token(&c, "Goals, subs")
        );
        let query = format!("event=Twitch.Follow&event=Settings.Goals%2C+subs&topic=Goals%2C+subs.play&{who}");
        let subs = permitted(&c, subscriptions(&query), &query);
        assert_eq!(subs["Settings"].iter().collect::<Vec<_>>(), ["Goals, subs"]);
        assert!(subs["Twitch"].contains("Follow"));
        assert_eq!(subs["Overlay"].iter().collect::<Vec<_>>(), ["Goals, subs.play"]);
        assert!(!subs.contains_key("subs"));

        // A saved page with the old bundled client still hears its own settings.
        let legacy = format!("events={}&{who}", uri_component("Twitch.Follow,Settings.Goals, subs"));
        let subs = permitted(&c, subscriptions(&legacy), &legacy);
        assert_eq!(subs["Settings"].iter().collect::<Vec<_>>(), ["Goals, subs"]);
        assert!(!subs.contains_key("subs"));
        // Another group's settings stay closed to it.
        let other = format!(
            "events={}&group={}&token={}",
            uri_component("Settings.Other"),
            uri_component("Goals, subs"),
            token(&c, "Goals, subs")
        );
        assert!(!permitted(&c, subscriptions(&other), &other).contains_key("Settings"));
        let _ = groups::set_meta(&mut c, "Goals, subs", groups::Meta::default());
    }

    #[test]
    fn the_index_links_pages_in_folders_as_paths() {
        use base64::Engine as _;
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut c = Config::default();
        groups::create(&mut c, "My Box");
        let meta = groups::Meta {
            description: "d".into(),
            files: vec![groups::File {
                name: "pages/chat.html".into(),
                content: base64::engine::general_purpose::STANDARD.encode("<p>x</p>"),
                ..Default::default()
            }],
            ..Default::default()
        };
        groups::set_meta(&mut c, "My Box", meta).unwrap();
        let html = index(&c);
        assert!(html.contains("href=\"/overlays/My%20Box/pages/chat.html\""), "{html}");
        let _ = groups::set_meta(&mut c, "My Box", groups::Meta::default());
    }

    #[test]
    fn files_are_served_with_their_type() {
        for (name, kind) in [
            ("a.HTML", "text/html; charset=utf-8"),
            ("lib/x.mjs", "text/javascript; charset=utf-8"),
            ("p.avif", "image/avif"),
            ("clip.mov", "video/quicktime"),
            ("chime.flac", "audio/flac"),
            ("voice.m4a", "audio/mp4"),
            ("font.otf", "font/otf"),
            ("game.wasm", "application/wasm"),
            ("streamerz.d.ts", "text/plain; charset=utf-8"),
            ("README", "application/octet-stream"),
        ] {
            assert_eq!(mime(name), kind, "{name}");
        }
    }

    #[test]
    fn speeches_are_dropped_when_their_time_is_up() {
        let c = Config::default();
        SPEECHES.with_borrow_mut(Vec::clear);
        let now = std::time::Instant::now();
        let old = now.checked_sub(SPEECH_KEPT + std::time::Duration::from_secs(1));
        let Some(old) = old else { return };
        SPEECHES.with_borrow_mut(|all| all.push((0, old, vec![1, 2, 3])));
        crate::engine::tests::run(async {
            let url = keep_speech(&c, b"RIFF".to_vec());
            assert!(url.contains("/overlays/-/speech/"));
        });
        assert_eq!(forget_speeches(now), 1, "the old one goes, the new one stays");
        assert!(speech("speech/0").is_none());
        // A drawn scene is served once, at an address no one can guess.
        let path = keep_page("<p>scene</p>".into());
        let name = path.trim_start_matches("/overlays/-/");
        assert!(name.len() > 30);
        assert!(matches!(stage_page(name), Some(Served::Bytes(200, _, ref b)) if b.as_ref() == b"<p>scene</p>"));
        assert!(stage_page(name).is_none());
        assert!(stage_page("stage/nope").is_none());
        let later = now + SPEECH_KEPT + std::time::Duration::from_secs(1);
        assert_eq!(forget_speeches(later), 0, "and goes in its turn");
    }

    #[test]
    fn ranges_of_a_file() {
        assert_eq!(range("bytes=0-99", 1000), Some(Ok((0, 99))));
        assert_eq!(range("bytes=900-", 1000), Some(Ok((900, 999))));
        assert_eq!(range("bytes=-100", 1000), Some(Ok((900, 999))));
        assert_eq!(range("bytes=-5000", 1000), Some(Ok((0, 999))));
        assert_eq!(range("bytes=10-5000", 1000), Some(Ok((10, 999))));
        assert_eq!(range("bytes=1000-", 1000), Some(Err(())));
        assert_eq!(range("bytes=5-2", 1000), Some(Err(())));
        assert_eq!(range("bytes=0-", 0), Some(Err(())));
        assert_eq!(range("bytes=0-1,5-6", 1000), None);
        assert_eq!(range("items=0-1", 1000), None);
    }

    #[test]
    fn fast_paths_match_meta_and_avoid_static_copies() {
        // head_end: case-insensitive, skips <header>, handles doctype fallback and UTF-8.
        assert_eq!(head_end("<HEADER></HEADER><HeAd lang=\"en\"><title>x</title>"), 33);
        assert_eq!(head_end("<!DOCTYPE html><body>café</body>"), 15);
        assert_eq!(head_end("<body>café</body>"), 0);
        assert_eq!(head_end("<head"), 0);

        // Static built-in files and 404 responses borrow without copying.
        let c = Config::default();
        assert!(matches!(
            file(&c, "/overlays/-/fonts.css"),
            Served::Bytes(200, "text/css; charset=utf-8", Cow::Borrowed(_))
        ));
        assert!(matches!(
            file(&c, "/overlays/-/streamerz.d.ts"),
            Served::Bytes(200, "text/plain; charset=utf-8", Cow::Borrowed(_))
        ));
        assert!(matches!(
            file(&c, "/overlays/-/nope"),
            Served::Bytes(404, "text/plain; charset=utf-8", Cow::Borrowed(_))
        ));

        // allowed and list match groups::meta even when unrelated fields or entries are malformed.
        let mut c = Config::default();
        c.action_groups.insert(
            "Valid".into(),
            json!({
                "permissions": ["chat.read", "actions.run"],
                "files": [{"name": "a.css"}, {"name": "index.html"}, {"name": "dock.HTML", "size": 12}],
                "variables": "malformed"
            }),
        );
        c.action_groups.insert(
            "BadPerms".into(),
            json!({
                "permissions": ["chat.read", 123],
                "files": [{"name": "index.html"}, {"name": 42}]
            }),
        );
        assert!(allowed(&c, "Valid", "chat.read").is_ok());
        assert!(allowed(&c, "Valid", "chat.send").is_err());
        assert!(allowed(&c, "BadPerms", "chat.read").is_err());
        assert_eq!(
            list(&c),
            vec![
                ("Valid".into(), "index.html".into()),
                ("Valid".into(), "dock.HTML".into()),
            ]
        );
        assert_eq!(first_page_of(&c, "Valid").as_deref(), Some("index.html"));
        assert_eq!(first_page_of(&c, "BadPerms"), None);
        assert!(group_has_pages(&c, "Valid"));
        assert!(!group_has_pages(&c, "BadPerms"));

        // handle_call dispatches avatar, speak and normal ops in a single parse.
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let e = crate::engine::tests::engine(json!({"actions": []}));
            e.change(|c| {
                groups::create(c, "CallTest");
                groups::set_meta(
                    c,
                    "CallTest",
                    groups::Meta {
                        permissions: vec!["alerts.read".into()],
                        ..Default::default()
                    },
                )
                .unwrap();
            });
            let tok = token(&e.config(), "CallTest");
            assert_eq!(handle_call(&e, b"not json").await.0, 400);
            let av = json!({"op": "avatar", "group": "CallTest", "token": tok, "platform": "unknown", "userId": "1"});
            assert_eq!(
                handle_call(&e, av.to_string().as_bytes()).await,
                (200, json!({"ok": true, "url": ""}))
            );
            let get = json!({"op": "get", "group": "CallTest", "token": tok, "name": "missing"});
            assert_eq!(
                handle_call(&e, get.to_string().as_bytes()).await,
                (200, json!({"ok": true, "value": null}))
            );
        });
    }
}

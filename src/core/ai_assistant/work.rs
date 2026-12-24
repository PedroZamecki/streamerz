//! What a request did: how long it took, its steps, and every item of the setup it made, changed or
//! deleted, each with a way back. Kept with the chat while the request runs, so a crash loses none of
//! it, and put in the chat as one card when it ends.

use super::*;
use crate::groups;
use crate::model::{Action, Obj};

/// The most a change keeps to go back to, and all changes of a request together.
const KEEP: usize = 64 * 1024;
const KEEP_ALL: usize = 512 * 1024;
/// Changes listed for one request.
const CHANGES: usize = 200;

/// What the request under way did so far, over all its turns.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct Work {
    pub seconds: u64,
    pub steps: usize,
    pub changes: Vec<Value>,
}

/// The lists a call may change, as they were before it.
pub(super) struct Before {
    actions: Vec<Action>,
    lists: Vec<(&'static str, Vec<Obj>)>,
    /// Overlays and groups: what they declare, and their settings' values.
    groups: Obj,
    values: Obj,
    /// The code of the overlay the call names.
    code: Option<(String, Obj)>,
}

/// An edit let through, until it says how it went.
pub(super) struct Edit {
    pub call: String,
    pub tool: String,
    pub before: Before,
}

fn lists(config: &crate::Config) -> Vec<(&'static str, &Vec<Obj>)> {
    vec![
        ("queue", &config.actions.queues),
        ("command", &config.commands),
        ("timer", &config.timers),
        ("user_group", &config.groups),
        ("file_watcher", &config.file_watchers),
        ("file_tail", &config.file_tails),
    ]
}

fn list_mut<'a>(config: &'a mut crate::Config, kind: &str) -> Option<&'a mut Vec<Obj>> {
    Some(match kind {
        "queue" => &mut config.actions.queues,
        "command" => &mut config.commands,
        "timer" => &mut config.timers,
        "user_group" => &mut config.groups,
        "file_watcher" => &mut config.file_watchers,
        "file_tail" => &mut config.file_tails,
        _ => return None,
    })
}

/// The text of an overlay's own files, by name.
fn code_of(config: &crate::Config, group: &str) -> Obj {
    groups::meta(config, group)
        .files
        .iter()
        .filter(|file| crate::core::overlay_history::is_code_file(&file.name))
        .filter_map(|file| {
            let text = String::from_utf8(groups::read_file(config, group, &file.name)?).ok()?;
            Some((file.name.clone(), text.into()))
        })
        .collect()
}

/// The setup before a call.
pub(super) fn before(engine: &Rc<Engine>, args: &Value) -> Before {
    let config = engine.config();
    let overlay = args["overlay"].as_str().unwrap_or_default().trim();
    Before {
        actions: config.actions.actions.clone(),
        lists: lists(&config)
            .into_iter()
            .map(|(kind, list)| (kind, list.clone()))
            .collect(),
        groups: config.action_groups.clone(),
        values: config.action_group_variables.clone(),
        code: groups::exists(&config, overlay).then(|| (overlay.to_owned(), code_of(&config, overlay))),
    }
}

/// An item as it was and as it is now.
struct Moved {
    kind: &'static str,
    id: String,
    name: String,
    before: Option<Value>,
    after: Option<Value>,
}

fn text(item: &Obj, key: &str) -> String {
    item.get(key).and_then(Value::as_str).unwrap_or_default().to_owned()
}

/// Items by id: what is new, gone or different.
fn compare<T: PartialEq>(
    kind: &'static str,
    was: &[T],
    now: &[T],
    key: impl Fn(&T) -> (String, String),
    value: impl Fn(&T) -> Value,
    out: &mut Vec<Moved>,
) {
    // Most calls leave most lists alone.
    if was == now {
        return;
    }
    let old: std::collections::HashMap<String, &T> = was.iter().map(|item| (key(item).0, item)).collect();
    let mut seen = std::collections::HashSet::new();
    for item in now {
        let (id, name) = key(item);
        let before = old.get(&id).copied();
        if before != Some(item) {
            out.push(Moved {
                kind,
                id: id.clone(),
                name,
                before: before.map(&value),
                after: Some(value(item)),
            });
        }
        seen.insert(id);
    }
    for item in was {
        let (id, name) = key(item);
        if !seen.contains(&id) {
            out.push(Moved {
                kind,
                id,
                name,
                before: Some(value(item)),
                after: None,
            });
        }
    }
}

/// An overlay or group as a change remembers it.
fn group_value(meta: Option<&Value>, values: Option<&Value>, code: Option<&Obj>) -> Option<Value> {
    if meta.is_none() && values.is_none() {
        return None;
    }
    let mut value = json!({"meta": meta, "values": values});
    if let Some(code) = code {
        value["code"] = Value::Object(code.clone());
    }
    Some(value)
}

fn moved(config: &crate::Config, was: &Before) -> Vec<Moved> {
    let mut out = Vec::new();
    let named = |item: &Obj| (text(item, "id"), text(item, "name"));
    let whole = |item: &Obj| Value::Object(item.clone());
    compare(
        "action",
        &was.actions,
        &config.actions.actions,
        |action| (action.id.clone(), action.name.clone()),
        |action| serde_json::to_value(action).unwrap_or_default(),
        &mut out,
    );
    for ((kind, old), (_, now)) in was.lists.iter().zip(lists(config)) {
        compare(kind, old, now, named, whole, &mut out);
    }
    let code = |group: &str| {
        was.code
            .as_ref()
            .filter(|(name, _)| name == group)
            .map(|(_, code)| code)
    };
    let mut names: Vec<&String> = was.groups.keys().chain(was.values.keys()).collect();
    names.extend(config.action_groups.keys().chain(config.action_group_variables.keys()));
    names.extend(was.code.iter().map(|(name, _)| name));
    names.sort();
    names.dedup();
    for name in names {
        let (old, now) = (was.groups.get(name), config.action_groups.get(name));
        let (values, values_now) = (was.values.get(name), config.action_group_variables.get(name));
        let old_code = code(name);
        let new_code = old_code.map(|_| code_of(config, name));
        if old == now && values == values_now && old_code == new_code.as_ref() {
            continue;
        }
        let page = |meta: Option<&Value>| {
            meta.and_then(|meta| meta["files"].as_array())
                .is_some_and(|files| files.iter().filter_map(|f| f["name"].as_str()).any(groups::is_page))
        };
        out.push(Moved {
            kind: if page(old) || page(now) { "overlay" } else { "group" },
            id: name.clone(),
            name: name.clone(),
            before: group_value(old, values, old_code),
            after: group_value(now, values_now, new_code.as_ref()),
        });
    }
    out
}

/// Whether an overlay's pictures and sounds are all still there as they were: they aren't kept here, so
/// one that went away or was replaced can't come back.
fn media_is_whole(before: &Value, after: &Value) -> bool {
    let files = |value: &Value| value["meta"]["files"].as_array().cloned().unwrap_or_default();
    let now = files(after);
    files(before)
        .iter()
        .filter(|file| !crate::core::overlay_history::is_code_file(file["name"].as_str().unwrap_or_default()))
        .all(|file| now.contains(file))
}

/// Whether what `before` holds is enough to go back to it.
fn can_undo(kind: &str, before: Option<&Value>, after: Option<&Value>, kept: usize) -> bool {
    if before.is_some_and(|value| {
        let size = value.to_string().len();
        size > KEEP || kept + size > KEEP_ALL
    }) {
        return false;
    }
    match (kind, before, after) {
        // Its files went with it.
        ("overlay", Some(_), None) => false,
        ("overlay", Some(before), Some(after)) => before["code"].is_object() && media_is_whole(before, after),
        _ => true,
    }
}

/// Notes what a call did: the items it changed, or its own words when it changed something else (OBS, a
/// platform, a setting).
pub(super) fn note(assistant: &mut Assistant, config: &crate::Config, session: &str, edit: &Edit, title: &str) {
    // A new name reads as one overlay gone and another made: it says better what it did.
    let mut moved = if edit.tool == "overlay_rename" {
        Vec::new()
    } else {
        moved(config, &edit.before)
    };
    // A group's values follow its actions and commands: it is listed when it is what changed.
    if moved.iter().any(|one| one.kind != "group") {
        moved.retain(|one| one.kind != "group");
    }
    let mut ids: Vec<String> = (0..moved.len().max(1)).map(|_| assistant.id("change")).collect();
    let Some(chat) = assistant.session(session) else { return };
    let changes = &mut chat.work.changes;
    if moved.is_empty() {
        let known = changes
            .iter()
            .any(|change| change["kind"] == "other" && change["name"] == title);
        if !known && changes.len() < CHANGES {
            changes.push(json!({"id": ids.pop(), "kind": "other", "name": title, "what": "done", "undo": false}));
        }
        return;
    }
    for (one, id) in moved.into_iter().zip(ids) {
        let at = changes.iter().position(|change| {
            change["kind"] == one.kind && change["itemId"] == one.id.as_str() && change["state"].is_null()
        });
        let old = at.map(|at| changes.remove(at));
        // Changed twice: back means to how it was before the first.
        let before = match &old {
            Some(old) if old["what"] == "created" => None,
            Some(old) if old["undo"] == true => Some(old["before"].clone()),
            Some(_) | None => one.before.clone(),
        };
        let lost = old
            .as_ref()
            .is_some_and(|old| old["undo"] == false && old["what"] != "created");
        let created = old
            .as_ref()
            .map_or(one.before.is_none(), |old| old["what"] == "created");
        let what = match (created, &one.after) {
            // Made and taken away again: nothing is left of it.
            (true, None) => continue,
            (true, _) => "created",
            (_, None) => "deleted",
            _ => "changed",
        };
        if changes.len() >= CHANGES {
            continue;
        }
        let kept: usize = changes.iter().map(|change| change["before"].to_string().len()).sum();
        let undo = !lost && can_undo(one.kind, before.as_ref(), one.after.as_ref(), kept);
        changes.push(
            json!({"id": id, "kind": one.kind, "itemId": one.id, "name": one.name, "what": what, "undo": undo,
            "after": one.after.as_ref().map(ai_context::revision), "before": if undo { before } else { None }}),
        );
    }
}

/// The request is over: what it did goes into the chat as its last entry. A plain answer needs none.
pub(super) fn close(assistant: &mut Assistant, session: &str, turn: &str, state: &str, said: &str) {
    let id = assistant.id("m");
    let Some(chat) = assistant.session(session) else { return };
    let plan = state == "done" && chat.mode == Mode::Plan;
    let work = std::mem::take(&mut chat.work);
    if state == "done" && work.steps == 0 && work.changes.is_empty() && !plan {
        return;
    }
    let sign_in = state == "error" && recovery::wants_sign_in(said);
    let entry = json!({"id": id, "turnId": turn, "at": crate::engine::globals::iso_now(), "kind": "end", "state": state,
        "seconds": work.seconds, "steps": work.steps, "changes": work.changes, "text": said, "plan": plan, "signIn": sign_in});
    assistant.push(session, entry);
}

/// Where the window opens a changed item: its page, and what is open or picked there. None when it is gone.
fn place(engine: &Rc<Engine>, change: &Value) -> Option<Value> {
    let id = change["itemId"].as_str().filter(|id| !id.is_empty())?;
    let there = match change["state"].as_str() {
        Some("undone") => change["what"] != "created",
        _ => change["what"] != "deleted",
    };
    if !there {
        return None;
    }
    let page = |page: &str| json!({"page": page, "row": id});
    Some(match change["kind"].as_str()? {
        "action" => json!({"page": "Actions", "view": {"actionId": format!("a:{id}")}}),
        "group" => json!({"page": "Actions"}),
        "overlay" => {
            json!({"page": "Overlays", "view": {"overlay": crate::core::overlays::first_page(engine, id).ok()?}})
        }
        "command" => page("Commands"),
        "timer" => page("Timers"),
        "queue" => page("Queues"),
        "user_group" => page("Groups"),
        kind @ ("file_watcher" | "file_tail") => json!({"page": "Files", "view": {"tab": kind}, "row": id}),
        _ => return None,
    })
}

/// What the window gets of a closing entry: where each change opens, not what it keeps to go back to.
pub(super) fn strip(engine: &Rc<Engine>, entry: &mut Value) {
    for change in entry["changes"].as_array_mut().into_iter().flatten() {
        if let Some(place) = place(engine, change) {
            change["open"] = place;
        }
        if let Some(change) = change.as_object_mut() {
            change.remove("before");
            change.remove("after");
        }
    }
}

/// The item of a change as it is now.
fn now_of(config: &crate::Config, change: &Value) -> Option<Value> {
    let id = change["itemId"].as_str().unwrap_or_default();
    match change["kind"].as_str().unwrap_or_default() {
        "action" => {
            let action = config.actions.actions.iter().find(|action| action.id == id)?;
            serde_json::to_value(action).ok()
        }
        "overlay" | "group" => {
            let code = change["before"]["code"].is_object().then(|| code_of(config, id));
            group_value(
                config.action_groups.get(id),
                config.action_group_variables.get(id),
                code.as_ref(),
            )
        }
        kind => lists(config)
            .into_iter()
            .find(|(known, _)| *known == kind)?
            .1
            .iter()
            .find(|item| text(item, "id") == id)
            .map(|item| Value::Object(item.clone())),
    }
}

/// Puts an item back as it was. An item that is new goes.
fn put_back(config: &mut crate::Config, change: &Value) -> Result<(), String> {
    let id = change["itemId"].as_str().unwrap_or_default();
    let before = Some(&change["before"]).filter(|before| !before.is_null());
    match change["kind"].as_str().unwrap_or_default() {
        "action" => {
            let actions = &mut config.actions.actions;
            let Some(before) = before else {
                actions.retain(|action| action.id != id);
                return Ok(());
            };
            let action: Action = serde_json::from_value(before.clone()).map_err(|error| error.to_string())?;
            match actions.iter_mut().find(|action| action.id == id) {
                Some(now) => *now = action,
                None => actions.push(action),
            }
        }
        "overlay" | "group" => {
            let Some(before) = before else {
                groups::remove(config, id);
                return Ok(());
            };
            let mut meta: groups::Meta = serde_json::from_value(before["meta"].clone()).unwrap_or_default();
            for file in &mut meta.files {
                if let Some(code) = before["code"][&file.name].as_str() {
                    *file = groups::text_file(&file.name, code);
                }
            }
            groups::set_meta(config, id, meta)?;
            match &before["values"] {
                Value::Null => config.action_group_variables.remove(id),
                values => config.action_group_variables.insert(id.to_owned(), values.clone()),
            };
        }
        kind => {
            let list = list_mut(config, kind).ok_or("unknown item")?;
            match before.and_then(Value::as_object) {
                None => list.retain(|item| text(item, "id") != id),
                Some(before) => match list.iter_mut().find(|item| text(item, "id") == id) {
                    Some(now) => *now = before.clone(),
                    None => list.push(before.clone()),
                },
            }
        }
    }
    Ok(())
}

/// Takes back one change of a finished request, or all of them (`changeId` empty), newest first. What was
/// changed again since stays as it is, and is marked so.
pub(super) fn undo(engine: &Rc<Engine>, session: &str, entry: &str, change: &str) -> Result<Value, String> {
    let changes = with(engine, |assistant| {
        assistant
            .entry(session, entry)
            .and_then(|entry| entry["changes"].as_array().cloned())
    })
    .flatten()
    .ok_or(tr("ai.chat.gone"))?;
    let wanted =
        |one: &&Value| one["undo"] == true && one["state"].is_null() && (change.is_empty() || one["id"] == change);
    let mut done: Vec<(String, &str)> = Vec::new();
    let mut names = Vec::new();
    let mut failed = None;
    for one in changes.iter().rev().filter(wanted) {
        let id = one["id"].as_str().unwrap_or_default().to_owned();
        let now = now_of(&engine.config(), one).as_ref().map(ai_context::revision);
        if now != one["after"].as_u64() {
            done.push((id, "stale"));
            continue;
        }
        let mut result = Ok(());
        engine.change(|config| result = put_back(config, one));
        match result {
            Ok(()) => {
                done.push((id, "undone"));
                names.push(one["name"].as_str().unwrap_or_default().to_owned());
            }
            Err(error) => failed = Some(error),
        }
    }
    let undone = names.len();
    with(engine, |assistant| {
        if let Some(entry) = assistant.entry(session, entry) {
            for one in entry["changes"].as_array_mut().into_iter().flatten() {
                if let Some((_, state)) = done.iter().find(|(id, _)| one["id"] == id.as_str()) {
                    one["state"] = (*state).into();
                    one["before"] = Value::Null;
                }
            }
        }
        // The agent still thinks it is there.
        if let Some(chat) = assistant.session(session).filter(|_| undone > 0) {
            chat.news
                .push(format!("The streamer undid what you did to: {}.", names.join(", ")));
            chat.seq += 1;
        }
        store::save(assistant);
        assistant.changed();
    });
    match failed {
        Some(error) => Err(error),
        None if undone == 0 => Err(tr("ai.tool.undo_stale").into()),
        None => Ok(json!({"state": "done", "undone": undone, "left": done.len() - undone})),
    }
}

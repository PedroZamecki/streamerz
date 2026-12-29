//! Editing Streamer.bot's data, for the editor: sub-action trees addressed by paths (indexes down
//! the `subActions` lists), moves, new sub-actions and triggers, and import/export of whole sets.

use crate::engine::{uuid, DEFAULT_QUEUE};
use crate::model::{s, Action, Obj};
use crate::Config;
use serde_json::{json, Value};

/// Where a sub-action is: its index in the action's list, then in each container's `subActions`.
pub type Path = Vec<usize>;

pub fn kind(o: &Obj) -> u64 {
    o.get("type").and_then(Value::as_u64).unwrap_or(0)
}

/// If/Else and Switch hold only their branches; these hold any sub-action.
pub fn holds_any(kind: u64) -> bool {
    matches!(kind, 128 | 99342 | 99900..=99904)
}

/// Branches are fixed parts of their If/Else or Switch: not moved or deleted on their own (Switch
/// cases excepted).
pub fn fixed(kind: u64) -> bool {
    matches!(kind, 99901 | 99902 | 99904)
}

fn children(o: &Obj) -> Vec<Obj> {
    o.get("subActions")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(|x| x.as_object().cloned()).collect())
        .unwrap_or_default()
}

fn set_children(o: &mut Obj, list: Vec<Obj>) {
    o.insert("subActions".into(), list.into_iter().map(Value::Object).collect());
}

pub fn get<'a>(list: &'a [Obj], path: &[usize]) -> Option<&'a Obj> {
    let (first, rest) = path.split_first()?;
    let o = list.get(*first)?;
    if rest.is_empty() {
        return Some(o);
    }
    let kids = o.get("subActions")?.as_array()?;
    let mut cur = kids.get(rest[0])?.as_object()?;
    for &i in &rest[1..] {
        cur = cur.get("subActions")?.as_array()?.get(i)?.as_object()?;
    }
    Some(cur)
}

/// Run `f` on the list at `parent` (the action's own list for an empty path).
fn with_list<T>(list: &mut Vec<Obj>, parent: &[usize], f: impl FnOnce(&mut Vec<Obj>) -> T) -> Option<T> {
    let Some((first, rest)) = parent.split_first() else {
        return Some(f(list));
    };
    let o = list.get_mut(*first)?;
    let mut kids = children(o);
    let out = with_list(&mut kids, rest, f);
    set_children(o, kids);
    out
}

pub fn update(list: &mut Vec<Obj>, path: &[usize], f: impl FnOnce(&mut Obj)) -> bool {
    let Some((last, parent)) = path.split_last() else {
        return false;
    };
    with_list(list, parent, |l| l.get_mut(*last).map(f)).flatten().is_some()
}

pub fn remove(list: &mut Vec<Obj>, path: &[usize]) -> Option<Obj> {
    let (last, parent) = path.split_last()?;
    let out = with_list(list, parent, |l| (*last < l.len()).then(|| l.remove(*last))).flatten();
    renumber(list);
    out
}

/// Insert at `parent`, before index `at` (clamped to the end).
pub fn insert(list: &mut Vec<Obj>, parent: &[usize], at: usize, o: Obj) -> bool {
    let ok = with_list(list, parent, |l| l.insert(at.min(l.len()), o)).is_some();
    renumber(list);
    ok
}

/// Set every sub-action's `index` (its place in its list) and `parentId` (its container's id, null
/// at the top), recursively.
pub fn renumber(list: &mut [Obj]) {
    fn go(list: &mut [Obj], parent: Option<&str>) {
        for (i, o) in list.iter_mut().enumerate() {
            o.insert("index".into(), i.into());
            o.insert("parentId".into(), parent.map_or(Value::Null, Value::from));
            let id = o.get("id").and_then(Value::as_str).unwrap_or("").to_string();
            if o.contains_key("subActions") {
                let mut kids = children(o);
                go(&mut kids, Some(&id));
                set_children(o, kids);
            }
        }
    }
    go(list, None);
}

/// Move the sub-action at `from` to `parent`, before index `at`. Branches and moves into the item's
/// own subtree are refused.
pub fn move_to(list: &mut Vec<Obj>, from: &[usize], parent: &[usize], mut at: usize) -> bool {
    let Some(o) = get(list, from) else { return false };
    if fixed(kind(o)) || parent.starts_with(from) {
        return false;
    }
    // Removing first shifts later siblings (and anything under them) up by one.
    let (last, from_parent) = from.split_last().expect("checked");
    let mut parent = parent.to_vec();
    if parent.len() > from_parent.len() && parent.starts_with(from_parent) && parent[from_parent.len()] > *last {
        parent[from_parent.len()] -= 1;
    }
    if parent == from_parent && at > *last {
        at -= 1;
    }
    let Some(o) = remove(list, from) else { return false };
    insert(list, &parent, at, o)
}

/// Where a drop lands: into a container that holds anything (at its end), else before the target
/// in the target's list.
pub fn drop_target(list: &[Obj], target: &[usize]) -> Option<(Path, usize)> {
    let o = get(list, target)?;
    if holds_any(kind(o)) {
        return Some((target.to_vec(), children(o).len()));
    }
    let (last, parent) = target.split_last()?;
    Some((parent.to_vec(), *last))
}

/// A new sub-action of this type, with Streamer.bot's base fields (its own fields are left to the
/// form or the JSON editor) and the branches If/Else and Switch need.
pub fn new_sub(kind: u64) -> Obj {
    let mut o = Obj::new();
    let branch = |k: u64| {
        json!({"random": false, "subActions": [], "id": uuid(), "weight": 0.0, "type": k,
        "parentId": null, "enabled": true, "index": 0})
    };
    match kind {
        120 => {
            o.insert("subActions".into(), json!([branch(99901), branch(99902)]));
        }
        127 => {
            o.insert("subActions".into(), json!([branch(99904)]));
        }
        128 | 99900 => {
            o.insert("subActions".into(), json!([]));
        }
        99340 => {
            o.insert("minutes".into(), 5.into());
            o.insert("skipCommands".into(), true.into());
            o.insert("stopWithout".into(), true.into());
        }
        99341 => {
            o.insert("stopWithout".into(), true.into());
        }
        99342 => {
            o.insert("input".into(), "%aiAnswer%".into());
            o.insert("subActions".into(), json!([]));
        }
        99700 | 99702 => {
            o.insert("twitch".into(), true.into());
            o.insert("kick".into(), true.into());
            o.insert("youtube".into(), true.into());
        }
        99701 => {
            o.insert("duration".into(), 600.into());
            o.insert("twitch".into(), true.into());
            o.insert("kick".into(), true.into());
            o.insert("youtube".into(), true.into());
        }
        99845 => {
            o.insert("duration".into(), 3.into());
        }
        // Twitch's own clip length.
        18 | 99545 => {
            o.insert("duration".into(), 30.into());
        }
        // Sounds start at full volume and wait for their end, as Streamer.bot's do.
        1 | 7 => {
            o.insert("volume".into(), 100.into());
            o.insert("finishBeforeContinuing".into(), true.into());
            if kind == 7 {
                o.insert("avoidRepeats".into(), true.into());
            }
        }
        99300 | 99303 => {
            o.insert("volume".into(), 100.into());
        }
        // Each AutoMod level keeps its value until one is picked.
        592 => {
            for key in [
                "overallLevel",
                "aggression",
                "bullying",
                "disability",
                "misogyny",
                "raceEthnicityOrReligion",
                "sexBasedTerms",
                "sexualitySexOrGender",
                "swearing",
            ] {
                // The last choice, outside 0 to 4: kept as it is.
                o.insert(key.into(), 5.into());
            }
        }
        _ => {}
    }
    // A new one acts on whoever and whatever started the action, until told otherwise.
    for (key, _, widget) in crate::automation::schema::sub_fields(kind).unwrap_or_default() {
        let start = match widget {
            crate::automation::schema::W::Who if kind != 99514 => json!("%userName%"),
            crate::automation::schema::W::Message(from) => json!(from),
            crate::automation::schema::W::Checks(_) => json!([]),
            crate::automation::schema::W::Bool
                if matches!(*key, "fallback" | "enabled" | "approve" | "wait" | "persisted" | "all") =>
            {
                json!(true)
            }
            _ => continue,
        };
        o.insert((*key).into(), start);
    }
    if kind == 99514 {
        o.insert("userLogin".into(), "%targetUserName%".into());
    }
    for (k, v) in [
        ("id", Value::from(uuid())),
        ("weight", json!(0.0)),
        ("type", kind.into()),
        ("parentId", Value::Null),
        ("enabled", true.into()),
        ("index", 0.into()),
    ] {
        o.insert(k.into(), v);
    }
    let mut list = vec![o];
    renumber(&mut list);
    list.remove(0)
}

/// Chat Gathered as it is added: what is said to the streamer, once in a while.
fn gathering() -> Obj {
    let fresh = json!({"mentions": true, "wait": 15, "most": 20, "pause": 30, "viewerPause": 60, "skipCommands": true});
    fresh.as_object().cloned().unwrap_or_default()
}

pub fn new_trigger(kind: u32) -> Obj {
    match json!({"id": uuid(), "type": kind, "enabled": true, "exclusions": []}) {
        Value::Object(mut o) => {
            if kind == crate::tiktok::T_TIKTOK_GIFT {
                o.insert("giftDelivery".into(), 1.into());
            }
            if kind == 99343 {
                o.extend(gathering());
            }
            o
        }
        _ => Obj::new(),
    }
}

/// A new action, enabled, in the default queue.
pub fn new_action(name: &str, group: &str) -> Action {
    Action {
        id: uuid(),
        queue: Some(DEFAULT_QUEUE.into()),
        enabled: true,
        name: name.into(),
        group: group.into(),
        ..Default::default()
    }
}

/// Clones an action, giving it and its triggers and sub-actions fresh unique IDs.
pub fn duplicate_action(src: &Action, new_name: &str) -> Action {
    let mut dup = src.clone();
    dup.id = uuid();
    dup.name = new_name.to_string();
    // A copy is the user's own: it never stands for a template's action in an update.
    dup.rest.retain(|k, _| !k.starts_with("streamerz"));

    for t in &mut dup.triggers {
        t.insert("id".into(), Value::from(uuid()));
    }

    /// New ids all the way down, the old ones mapped to them (`renamed`).
    fn regenerate_sub_ids(subs: &mut [Value], renamed: &mut Vec<(Value, Value)>) {
        for s in subs.iter_mut().filter_map(Value::as_object_mut) {
            let id = Value::from(uuid());
            if let Some(old) = s.insert("id".into(), id.clone()) {
                renamed.push((old, id));
            }
            if let Some(Value::Array(kids)) = s.get_mut("subActions") {
                regenerate_sub_ids(kids, renamed);
            }
        }
    }

    let mut renamed = Vec::new();
    let mut subs: Vec<Value> = std::mem::take(&mut dup.sub_actions)
        .into_iter()
        .map(Value::Object)
        .collect();
    regenerate_sub_ids(&mut subs, &mut renamed);
    dup.sub_actions = subs.into_iter().filter_map(|v| v.as_object().cloned()).collect();
    // The groups folded in the editor are named by id: the copy's stay folded.
    for g in &mut dup.collapsed_groups {
        if let Some((_, new)) = renamed.iter().find(|(old, _)| old == g) {
            *g = new.clone();
        }
    }
    // The children's `parentId` still names the original's containers.
    renumber(&mut dup.sub_actions);
    dup
}

/// Whether `a` and `b` are the same item: the same id or name (an empty one names nothing).
fn same_item(a: (&str, &str), b: (&str, &str)) -> bool {
    (!a.0.is_empty() && a.0 == b.0) || (!a.1.is_empty() && a.1 == b.1)
}

/// Every id a set of actions refers to (commands, timers, queues, clients, servers in triggers;
/// queues of the actions).
fn referenced(actions: &[Action]) -> Vec<String> {
    let mut out = Vec::new();
    for a in actions {
        out.extend(a.queue.clone());
        for t in &a.triggers {
            for k in ["commandId", "timerId", "clientId", "serverId"] {
                if let Some(v) = t.get(k).and_then(Value::as_str) {
                    out.push(v.into());
                }
            }
        }
    }
    out
}

/// Export these actions (and the commands, timers, queues, WebSocket clients and servers their
/// triggers use) as Streamer.bot does: meta, then data, then versions.
pub fn export(c: &Config, ids: &[String], meta: [&str; 4]) -> Obj {
    export_groups(c, ids, &[], meta)
}

/// Why these actions or groups can't be exported: one of them is protected by its creator.
pub fn export_problem(c: &Config, ids: &[String], groups: &[String]) -> Option<String> {
    let protected = |g: &str| !g.is_empty() && crate::groups::is_protected(&crate::groups::meta(c, g));
    let hit = groups.iter().any(|g| protected(g))
        || c.actions
            .actions
            .iter()
            .any(|a| ids.contains(&a.id) && protected(&a.group));
    hit.then(|| crate::i18n::tr("templates.locked_export").into())
}

/// Export a whole group: its actions, commands, timers, settings, files and icon.
pub fn export_group(c: &Config, group: &str, meta: [&str; 4]) -> Obj {
    export_with(c, &[], &[group.to_string()], meta)
}

/// Export these actions and these whole groups (each with all its actions, settings, files and icon,
/// even a group that holds only files, such as an overlay).
pub fn export_with(c: &Config, ids: &[String], groups: &[String], meta: [&str; 4]) -> Obj {
    let mut all = ids.to_vec();
    for a in &c.actions.actions {
        if groups.contains(&a.group) && !all.contains(&a.id) {
            all.push(a.id.clone());
        }
    }
    export_groups(c, &all, groups, meta)
}

/// Like [`export`], and also these groups (besides those of the actions) with what they hold: their
/// settings, files, icon and the commands and timers they list.
pub fn export_groups(c: &Config, ids: &[String], extra: &[String], meta: [&str; 4]) -> Obj {
    // What a creator protects never leaves in an export, whatever asked for it.
    let protected = |g: &str| !g.is_empty() && crate::groups::is_protected(&crate::groups::meta(c, g));
    let actions: Vec<Action> = c
        .actions
        .actions
        .iter()
        .filter(|a| ids.contains(&a.id) && !protected(&a.group))
        .cloned()
        .collect();
    let extra: Vec<String> = extra.iter().filter(|g| !protected(g)).cloned().collect();
    let extra = extra.as_slice();
    let mut groups: Vec<String> = actions
        .iter()
        .map(|a| a.group.clone())
        .filter(|g| !g.is_empty())
        .collect();
    groups.extend(extra.iter().cloned());
    groups.sort();
    groups.dedup();
    let group_variables: Obj = groups
        .iter()
        .filter_map(|g| c.action_group_variables.get(g).map(|v| (g.clone(), v.clone())))
        .collect();
    let group_icons: Obj = groups
        .iter()
        .filter_map(|g| c.action_group_icons.get(g).map(|v| (g.clone(), v.clone())))
        .collect();
    let group_meta = crate::groups::export_meta(c, &groups);
    let mut refs = referenced(&actions);
    for g in &groups {
        let (commands, timers) = crate::groups::members(c, g);
        refs.extend(commands);
        refs.extend(timers);
    }
    let pick = |list: &[Obj]| -> Vec<Obj> {
        list.iter()
            .filter(|x| refs.iter().any(|r| r == s(x, "id")))
            .cloned()
            .collect()
    };
    let mut actions_json: Vec<Value> = Vec::new();
    for mut a in actions {
        // The default queue is null in exports.
        if a.queue.as_deref() == Some(DEFAULT_QUEUE) {
            a.queue = None;
        }
        actions_json.push(serde_json::to_value(&a).unwrap_or_default());
    }
    let v = json!({
        "meta": {"name": meta[0], "author": meta[1], "version": meta[2], "description": meta[3],
            "autoRunAction": null, "minimumVersion": null},
        "data": {"actions": actions_json, "queues": pick(&c.actions.queues), "commands": pick(&c.commands),
            "websocketServers": pick(&c.websockets.servers), "websocketClients": pick(&c.websockets.connections),
            "timers": pick(&c.timers)},
        "streamerz": {"groupVariables": group_variables, "groupIcons": group_icons, "groups": group_meta},
        "version": 23, "exportedFrom": crate::servers::API_VERSION, "minimumVersion": "1.0.0-alpha.1",
    });
    match v {
        Value::Object(o) => o,
        _ => Obj::new(),
    }
}

/// What an import holds, for the confirmation.
/// The programs an import would run ("action: program arguments"): Run a Program can do anything
/// the user can, so an import from someone else has to say so first.
pub fn programs(x: &Obj) -> Vec<String> {
    fn walk(list: Option<&Value>, action: &str, out: &mut Vec<String>) {
        for sub in list.and_then(Value::as_array).into_iter().flatten() {
            if sub.get("type").and_then(Value::as_u64) == Some(6) {
                let f = |k: &str| sub.get(k).and_then(Value::as_str).unwrap_or("");
                out.push(
                    format!("{action}: {} {}", f("command"), f("arguments"))
                        .trim_end()
                        .to_string(),
                );
            }
            walk(sub.get("subActions"), action, out);
        }
    }
    let mut out = Vec::new();
    let actions = x.get("data").and_then(|d| d.get("actions")).and_then(Value::as_array);
    for a in actions.into_iter().flatten() {
        let name = a.get("name").and_then(Value::as_str).unwrap_or("?");
        walk(a.get("subActions").or_else(|| a.get("actions")), name, &mut out);
    }
    out
}

pub fn summary(x: &Obj) -> String {
    let n = |k: &str| {
        x.get("data")
            .and_then(|d| d.get(k))
            .and_then(Value::as_array)
            .map_or(0, Vec::len)
    };
    let name = x
        .get("meta")
        .and_then(|m| m.get("name"))
        .and_then(Value::as_str)
        .unwrap_or("");
    let groups = x
        .get("streamerz")
        .and_then(|v| v.get("groups"))
        .and_then(Value::as_object);
    let files: usize = groups
        .into_iter()
        .flat_map(|g| g.values())
        .filter_map(|m| m.get("files").and_then(Value::as_array))
        .map(Vec::len)
        .sum();
    format!(
        "{name}\n{} groups, {} files, {} actions, {} commands, {} queues, {} timers, {} WebSocket clients, {} WebSocket servers",
        groups.map_or(0, |g| g.len()),
        files,
        n("actions"),
        n("commands"),
        n("queues"),
        n("timers"),
        n("websocketClients"),
        n("websocketServers")
    )
}

/// Bring an import into the config: items with the same name (or id) as existing ones replace
/// them. The names of the sub-action types that won't run here (kept as they are). Errors on older
/// export versions (sub-actions under `actions`), which need converting first.
pub fn import(c: &mut Config, x: &Obj) -> Result<Vec<&'static str>, String> {
    let data = x
        .get("data")
        .and_then(Value::as_object)
        .ok_or("no data in this import")?;
    let list = |k: &str| -> Vec<Obj> {
        data.get(k)
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(|v| v.as_object().cloned()).collect())
            .unwrap_or_default()
    };
    let raw = list("actions");
    if raw
        .iter()
        .any(|a| a.contains_key("actions") && !a.contains_key("subActions"))
    {
        let v = x.get("version").map(crate::vars::text).unwrap_or_default();
        return Err(format!(
            "this import is in an older format (version {v}), which isn't supported yet"
        ));
    }
    let mut unsupported = Vec::new();
    let mut actions = Vec::new();
    // Check the groups before changing anything, so a bad import leaves the configuration alone.
    let imported_groups = x
        .get("streamerz")
        .and_then(|v| v.get("groups"))
        .and_then(Value::as_object);
    if let Some(g) = imported_groups {
        crate::groups::validate_import_meta(g)?;
    }
    for a in raw {
        let mut a: Action = serde_json::from_value(Value::Object(a)).map_err(|e| format!("bad action: {e}"))?;
        if a.queue.as_deref().is_none_or(str::is_empty) {
            a.queue = Some(DEFAULT_QUEUE.into());
        }
        walk(&a.sub_actions, &mut |o| {
            let k = kind(o) as u32;
            if !crate::engine::supported(k) {
                let name = crate::types::name(crate::types::SUB_ACTIONS, k).unwrap_or("unknown");
                if !unsupported.contains(&name) {
                    unsupported.push(name);
                }
            }
        });
        actions.push(a);
    }
    fn merge(into: &mut Vec<Obj>, new: Vec<Obj>) {
        for n in new {
            into.retain(|o| !same_item((s(o, "id"), s(o, "name")), (s(&n, "id"), s(&n, "name"))));
            into.push(n);
        }
    }
    if let Some(g) = imported_groups {
        crate::groups::import_meta(c, g)?;
    }
    let started = actions.clone();
    for a in actions {
        if !a.group.is_empty() && !c.actions.groups.iter().any(|g| g.as_str() == Some(&a.group)) {
            c.actions.groups.push(a.group.clone().into());
        }
        c.actions
            .actions
            .retain(|o| !same_item((&o.id, &o.name), (&a.id, &a.name)));
        c.actions.actions.push(a);
    }
    if let Some(groups) = x
        .get("streamerz")
        .and_then(|v| v.get("groupVariables"))
        .and_then(Value::as_object)
    {
        for (group, values) in groups {
            if let Some(values) = values.as_object() {
                let entry = c
                    .action_group_variables
                    .entry(group.clone())
                    .or_insert_with(|| json!({}));
                if !entry.is_object() {
                    *entry = json!({});
                }
                if let Some(existing) = entry.as_object_mut() {
                    existing.extend(values.clone());
                }
            }
        }
    }
    if let Some(icons) = x
        .get("streamerz")
        .and_then(|v| v.get("groupIcons"))
        .and_then(Value::as_object)
    {
        for (group, icon) in icons {
            if crate::group_icons::decode(icon).is_some() {
                c.action_group_icons.insert(group.clone(), icon.clone());
            }
        }
    }
    merge(&mut c.actions.queues, list("queues"));
    // A command or a timer in a group makes it a group of actions too (an overlay of that name is then
    // connected to it).
    for item in list("commands").iter().chain(list("timers").iter()) {
        let group = s(item, "group");
        if !group.is_empty() && !crate::groups::listed(c, group) {
            c.actions.groups.push(group.into());
        }
    }
    merge(&mut c.commands, list("commands"));
    merge(&mut c.timers, list("timers"));
    merge(&mut c.websockets.connections, list("websocketClients"));
    merge(&mut c.websockets.servers, list("websocketServers"));
    crate::templates::clock::start_for(c, &started, crate::templates::clock::now_ms());
    Ok(unsupported)
}

/// Visit every sub-action of a tree.
pub fn walk(list: &[Obj], f: &mut dyn FnMut(&Obj)) {
    for o in list {
        f(o);
        walk(&children(o), f);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn lists_programs_an_import_runs() {
        let x = json!({"data": {"actions": [
            {"name": "safe", "subActions": [{"type": 1}]},
            {"name": "bad", "subActions": [{"type": 99900, "subActions": [{"type": 6, "command": "cmd.exe", "arguments": "/c del"}]}]},
            {"name": "old", "actions": [{"type": 6, "command": "x"}]}
        ]}});
        assert_eq!(programs(x.as_object().unwrap()), ["bad: cmd.exe /c del", "old: x"]);
    }

    #[test]
    fn duplicate_action_regenerates_ids() {
        let mut a = new_action("Original", "Group A");
        a.triggers.push(new_trigger(101));
        let mut sub = new_sub(1);
        sub.insert("subActions".into(), json!([new_sub(2)]));
        a.sub_actions.push(sub);

        let dup = duplicate_action(&a, "Original (Copy)");
        assert_eq!(dup.name, "Original (Copy)");
        assert_eq!(dup.group, "Group A");
        assert_ne!(dup.id, a.id);
        assert_eq!(dup.triggers.len(), 1);
        assert_ne!(dup.triggers[0]["id"], a.triggers[0]["id"]);
        assert_eq!(dup.sub_actions.len(), 1);
        assert_ne!(dup.sub_actions[0]["id"], a.sub_actions[0]["id"]);
        assert_ne!(
            dup.sub_actions[0]["subActions"][0]["id"],
            a.sub_actions[0]["subActions"][0]["id"]
        );
    }

    use super::*;

    #[test]
    fn a_duplicate_keeps_its_folded_groups_and_odd_entries() {
        let mut a = new_action("Original", "");
        let mut group = new_sub(99900);
        let mut inner = new_sub(99900);
        set_children(&mut inner, vec![new_sub(1020)]);
        set_children(&mut group, vec![inner]);
        a.sub_actions.push(group);
        renumber(&mut a.sub_actions);
        let inner_id = a.sub_actions[0]["subActions"][0]["id"].clone();
        a.collapsed_groups = vec![inner_id.clone(), json!("gone")];
        let dup = duplicate_action(&a, "Copy");
        let new_inner = &dup.sub_actions[0]["subActions"][0]["id"];
        assert_ne!(*new_inner, inner_id);
        assert_eq!(dup.collapsed_groups, [new_inner.clone(), json!("gone")]);
        assert_eq!(
            dup.sub_actions[0]["subActions"][0]["subActions"][0]["parentId"],
            *new_inner
        );
    }

    #[test]
    fn a_duplicate_points_its_children_at_the_new_containers() {
        let mut a = new_action("Original", "");
        let mut group = new_sub(99900);
        set_children(&mut group, vec![new_sub(1020)]);
        a.sub_actions.push(group);
        renumber(&mut a.sub_actions);
        let dup = duplicate_action(&a, "Copy");
        let (g, child) = (&dup.sub_actions[0], &dup.sub_actions[0]["subActions"][0]);
        assert_eq!(child["parentId"], g["id"]);
        assert_ne!(child["parentId"], a.sub_actions[0]["id"]);
        assert_eq!(g["parentId"], Value::Null);
    }

    #[test]
    fn an_import_with_empty_names_replaces_only_its_own() {
        let mut c = Config::default();
        for (id, name) in [("q1", ""), ("q2", ""), ("q3", "kept")] {
            c.actions
                .queues
                .push(json!({"id": id, "name": name}).as_object().unwrap().clone());
        }
        let x = json!({"data": {"actions": [], "queues": [{"id": "q1", "name": ""}, {"id": "", "name": "new"}]}});
        import(&mut c, x.as_object().unwrap()).unwrap();
        let ids: Vec<&str> = c.actions.queues.iter().map(|q| s(q, "id")).collect();
        assert_eq!(ids, ["q2", "q3", "q1", ""]);
        assert!(same_item(("a", ""), ("a", "x")) && same_item(("", "n"), ("b", "n")));
        assert!(!same_item(("", ""), ("", "")));
    }

    #[test]
    fn moves_keep_every_sub_action_once_with_consistent_indexes() {
        // Every move of every item to every place: nothing lost or doubled, indexes and parents right.
        let count = |l: &[Obj]| {
            let mut n = 0;
            walk(l, &mut |_| n += 1);
            n
        };
        let places: Vec<Path> = vec![vec![0], vec![1], vec![2], vec![1, 0], vec![1, 1]];
        for from in &places {
            for parent in [vec![], vec![1]] {
                for at in 0..4 {
                    let mut l = tree();
                    let before = msgs(&l);
                    let moved = move_to(&mut l, from, &parent, at);
                    assert_eq!(count(&l), 5, "{from:?} to {parent:?} {at}");
                    let mut sorted: Vec<char> = msgs(&l).chars().collect();
                    sorted.sort_unstable();
                    let mut want: Vec<char> = before.chars().collect();
                    want.sort_unstable();
                    assert_eq!(sorted, want);
                    if !moved {
                        assert_eq!(msgs(&l), before);
                    }
                    fn check(list: &[Obj], parent: &Value) {
                        for (i, o) in list.iter().enumerate() {
                            assert_eq!(o["index"], json!(i));
                            assert_eq!(&o["parentId"], parent);
                            check(&children(o), &o["id"]);
                        }
                    }
                    check(&l, &Value::Null);
                }
            }
        }
    }

    #[test]
    fn paths_out_of_range_change_nothing() {
        let mut l = tree();
        assert!(get(&l, &[]).is_none() && get(&l, &[9]).is_none() && get(&l, &[1, 9]).is_none());
        assert!(get(&l, &[0, 0]).is_none());
        assert!(remove(&mut l, &[9]).is_none());
        assert!(remove(&mut l, &[]).is_none());
        assert!(!update(&mut l, &[], |_| {}));
        assert!(!update(&mut l, &[1, 7], |_| {}));
        assert!(!move_to(&mut l, &[7], &[], 0));
        assert!(!insert(&mut l, &[9], 0, new_sub(1020)));
        assert_eq!(msgs(&l), "aGbcd");
        // Inserting past the end lands at the end.
        assert!(insert(&mut l, &[1], 99, new_sub(1020)));
        assert_eq!(get(&l, &[1, 2]).unwrap()["index"], json!(2));
        assert_eq!(drop_target(&l, &[1]), Some((vec![1], 3)));
        assert_eq!(drop_target(&l, &[1, 0]), Some((vec![1], 0)));
        assert_eq!(drop_target(&l, &[9]), None);
    }

    fn tree() -> Vec<Obj> {
        // [log a, group [log b, log c], log d]
        let log = |m: &str| {
            let mut o = new_sub(1020);
            o.insert("message".into(), m.into());
            o
        };
        let mut g = new_sub(99900);
        set_children(&mut g, vec![log("b"), log("c")]);
        let mut l = vec![log("a"), g, log("d")];
        renumber(&mut l);
        l
    }

    fn msgs(l: &[Obj]) -> String {
        let mut out = String::new();
        walk(l, &mut |o| out += if kind(o) == 99900 { "G" } else { s(o, "message") });
        out
    }

    #[test]
    fn moves() {
        let mut l = tree();
        assert_eq!(msgs(&l), "aGbcd");
        // d to the front.
        assert!(move_to(&mut l, &[2], &[], 0));
        assert_eq!(msgs(&l), "daGbc");
        // a into the group's end (drop on the group).
        let (p, at) = drop_target(&l, &[2]).unwrap();
        assert!(move_to(&mut l, &[1], &p, at));
        assert_eq!(msgs(&l), "dGbca");
        // The group into itself: refused.
        assert!(!move_to(&mut l, &[1], &[1], 0));
        // c out, before d.
        assert!(move_to(&mut l, &[1, 1], &[], 0));
        assert_eq!(msgs(&l), "cdGba");
        let g = get(&l, &[2]).unwrap();
        let b = get(&l, &[2, 0]).unwrap();
        assert_eq!(b["parentId"], g["id"]);
        assert_eq!(
            (b["index"].clone(), get(&l, &[2, 1]).unwrap()["index"].clone()),
            (json!(0), json!(1))
        );
        assert!(remove(&mut l, &[2, 0]).is_some());
        assert_eq!(msgs(&l), "cdGa");
        // If/Else comes with its branches, which don't move.
        let i = new_sub(120);
        assert_eq!(children(&i).iter().map(kind).collect::<Vec<_>>(), [99901, 99902]);
        let mut l = vec![i];
        assert!(!move_to(&mut l, &[0, 0], &[], 0));
    }

    #[test]
    fn export_import() {
        let mut c = Config::default();
        let mut a = new_action("hi", "Greetings");
        let mut t = new_trigger(401);
        t.insert("commandId".into(), "c1".into());
        a.triggers.push(t);
        a.sub_actions.push(new_sub(1020));
        a.sub_actions.push(new_sub(99999));
        let id = a.id.clone();
        c.actions.actions.push(a);
        c.commands
            .push(json!({"id": "c1", "name": "hi"}).as_object().unwrap().clone());
        c.commands
            .push(json!({"id": "c2", "name": "other"}).as_object().unwrap().clone());
        c.action_group_variables
            .insert("Greetings".into(), json!({"shared": 1, "replace": "new"}));
        c.action_group_variables
            .insert("Other".into(), json!({"private": true}));
        let icon = crate::group_icons::encode(b"\x89PNG\r\n\x1a\ntest").unwrap();
        c.action_group_icons.insert("Greetings".into(), icon.clone());
        let x = export(&c, std::slice::from_ref(&id), ["Hello", "me", "1.0.0", ""]);
        assert_eq!(x["streamerz"]["groupIcons"]["Greetings"], icon);
        assert_eq!(
            x["streamerz"]["groupVariables"],
            json!({"Greetings": {"shared": 1, "replace": "new"}})
        );
        assert_eq!(
            x.keys().collect::<Vec<_>>(),
            ["meta", "data", "streamerz", "version", "exportedFrom", "minimumVersion"]
        );
        assert_eq!(x["data"]["actions"][0]["queue"], Value::Null);
        assert_eq!(x["data"]["commands"].as_array().unwrap().len(), 1);
        // Round trip through an export string, into a config that has an older "hi".
        let x: Obj = crate::model::read_export(&crate::model::write_export(&x)).unwrap();
        let mut d = Config::default();
        d.actions.actions.push(new_action("hi", ""));
        d.action_group_variables
            .insert("Greetings".into(), json!({"keep": true, "replace": "old"}));
        let unsupported = import(&mut d, &x).unwrap();
        assert_eq!(unsupported, ["ExecuteCode"]);
        assert_eq!(
            d.action_group_variables["Greetings"],
            json!({"keep": true, "shared": 1, "replace": "new"})
        );
        assert_eq!(d.actions.actions.len(), 1);
        assert_eq!(
            (d.actions.actions[0].id.as_str(), d.actions.actions[0].queue.as_deref()),
            (id.as_str(), Some(DEFAULT_QUEUE))
        );
        assert_eq!(d.actions.groups, [json!("Greetings")]);
        assert_eq!(d.action_group_icons["Greetings"], icon);
        assert_eq!(d.commands.len(), 1);
        assert!(summary(&x).contains("1 actions, 1 commands"));
        // Importing again keeps actions that aren't in the import.
        d.actions.actions.push(new_action("mine", "Greetings"));
        import(&mut d, &x).unwrap();
        assert_eq!(
            d.actions.actions.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(),
            ["mine", "hi"]
        );
        let old = json!({"version": 10, "data": {"actions": [{"name": "x", "actions": []}]}});
        assert!(import(&mut d, old.as_object().unwrap())
            .unwrap_err()
            .contains("older format"));
    }
}

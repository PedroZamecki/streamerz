//! Grouped tables and their layout: the groups a table's rows fall in (commands and timers by
//! category, rewards by their local group, overlay pages by pack), what can be done to a whole group,
//! and how each table is laid out (grouped or flat, folded groups, column order), kept by stable id in
//! the window state. `StreamerzTable` is the one request for all of it, for the window and MCP alike.

use crate::engine::Engine;
use crate::i18n::{tr, trf};
use crate::model::Obj;
use crate::TableLayout;
use serde_json::{json, Value};
use std::rc::Rc;

/// The tables that keep a layout, and what their rows are.
pub const TABLES: &[&str] = &[
    "commands.command",
    "timers.timer",
    "rewards.reward",
    "overlays.overlay",
    "actions.tree",
];

/// The group id of rows with no group.
pub const UNGROUPED: &str = "none:";

/// A category's group id: its exact name, never a translated label.
pub fn category_id(label: &str) -> String {
    if label.is_empty() {
        UNGROUPED.to_owned()
    } else {
        format!("category:{label}")
    }
}

/// The category a group id names (empty for ungrouped), or none for another kind of id.
pub fn category_of(id: &str) -> Option<&str> {
    if id == UNGROUPED {
        return Some("");
    }
    id.strip_prefix("category:").filter(|name| !name.is_empty())
}

/// A pack's group id (an overlay group).
pub fn pack_id(group: &str) -> String {
    format!("pack:{group}")
}

/// A group of a table, before it is written into the model.
pub struct Group {
    pub id: String,
    pub label: String,
    pub icon: &'static str,
    pub total: usize,
    /// How many are on, for a table whose rows have a switch.
    pub on: Option<usize>,
    pub badge: Option<Value>,
    pub image: Option<Value>,
    /// A word in a pill after the count (Template).
    pub pill: Option<String>,
    pub buttons: Vec<Value>,
}

impl Group {
    fn into_json(self) -> Value {
        let mut group = json!({"id": self.id, "label": self.label, "icon": self.icon, "total": self.total,
            "buttons": self.buttons});
        if let Some(on) = self.on {
            group["on"] = on.into();
        }
        if let Some(badge) = self.badge {
            group["badge"] = badge;
        }
        if let Some(image) = self.image {
            group["image"] = image;
        }
        if let Some(pill) = self.pill {
            group["pill"] = pill.into();
        }
        group
    }
}

/// A group button: a core-issued id, its words and icon, and why it is off when it is.
fn button(id: &str, label: String, icon: &str, enabled: bool, tip: Option<String>) -> Value {
    let mut button = json!({"id": id, "label": label, "icon": icon, "enabled": enabled});
    if let Some(tip) = tip {
        button["tip"] = tip.into();
    }
    button
}

/// The layout the user left for `table` (defaults when none).
pub fn saved(engine: &Rc<Engine>, table: &str) -> TableLayout {
    engine
        .config()
        .window
        .table_layouts
        .get(table)
        .cloned()
        .unwrap_or_default()
}

/// Every column key in the saved order: unknown keys and repeats go, new keys follow in the
/// table's own order, and a leading switch stays first.
pub fn resolve_order(saved: &[String], keys: &[&str], switch_first: bool) -> Vec<String> {
    let mut order: Vec<String> = Vec::with_capacity(keys.len());
    for key in saved {
        if keys.contains(&key.as_str()) && !order.contains(key) {
            order.push(key.clone());
        }
    }
    for key in keys {
        if !order.iter().any(|k| k == key) {
            order.push((*key).to_owned());
        }
    }
    if switch_first {
        if let Some(first) = keys.first() {
            if let Some(at) = order.iter().position(|k| k == first) {
                let key = order.remove(at);
                order.insert(0, key);
            }
        }
    }
    order
}

/// Whether the model's first column is a switch (an explicit role, else booleans in its cells).
fn leading_switch(model: &Value) -> bool {
    let first = &model["columns"][0];
    first["role"] == "switch"
        || (first["role"].is_null()
            && model["rows"]
                .as_array()
                .and_then(|rows| rows.first())
                .is_some_and(|row| row["cells"][0].is_boolean()))
}

fn column_keys(model: &Value) -> Vec<&str> {
    model["columns"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|column| column["key"].as_str())
        .collect()
}

/// Writes a table's id, its groups and its resolved layout into `model`. A table without groups
/// (none of its rows has one) is drawn flat with no grouping controls; its columns still move.
pub fn decorate(engine: &Rc<Engine>, model: &mut Value, table: &str, groups: Option<(Vec<Group>, bool)>) {
    model["tableId"] = table.into();
    // The leading switch: always first, under its power icon, never moved.
    let switch = leading_switch(model);
    if switch {
        model["columns"][0]["role"] = "switch".into();
        model["columns"][0]["priority"] = 0.into();
        model["columns"][0]["width"] = 52.into();
    }
    let config = engine.config();
    let saved_layout = config.window.table_layouts.get(table);
    let saved_order = saved_layout.map_or(&[][..], |layout| layout.order.as_slice());
    let order = resolve_order(saved_order, &column_keys(model), switch);
    let mut mode = "flat";
    let mut collapsed: Vec<String> = Vec::new();
    if let Some((groups, default_grouped)) = groups.filter(|(groups, _)| !groups.is_empty()) {
        let default = if default_grouped { "grouped" } else { "flat" };
        mode = match saved_layout.and_then(|layout| layout.mode.as_deref()) {
            Some("grouped") => "grouped",
            Some("flat") => "flat",
            _ => default,
        };
        if let Some(saved_collapsed) = saved_layout.filter(|layout| !layout.collapsed.is_empty()) {
            let group_ids: std::collections::HashSet<&str> = groups.iter().map(|group| group.id.as_str()).collect();
            collapsed = saved_collapsed
                .collapsed
                .iter()
                .filter(|id| group_ids.contains(id.as_str()))
                .cloned()
                .collect();
        }
        drop(config);
        if mode == "grouped" {
            short_names(model, &groups);
        }
        model["grouping"] = json!({"column": "group", "defaultMode": default,
            "groups": groups.into_iter().map(Group::into_json).collect::<Vec<_>>()});
    } else {
        drop(config);
    }
    model["layout"] = json!({"mode": mode, "collapsed": collapsed, "order": order});
}

/// Under its group's band a row doesn't say the group again: "Song requests: skip" shows as "skip". The
/// row's own name, which questions and searches of the core use, stays whole.
fn short_names(model: &mut Value, groups: &[Group]) {
    let Some(name) = model["columns"]
        .as_array()
        .and_then(|columns| columns.iter().position(|column| column["key"] == "name"))
    else {
        return;
    };
    let labels: std::collections::HashMap<&str, &str> = groups
        .iter()
        .map(|group| (group.id.as_str(), group.label.as_str()))
        .collect();
    for row in model["rows"].as_array_mut().into_iter().flatten() {
        let Some(&label) = row["groupId"].as_str().and_then(|id| labels.get(id)) else {
            continue;
        };
        let cell = &mut row["cells"][name];
        let short = cell
            .as_str()
            .and_then(|text| text.strip_prefix(label)?.strip_prefix(": "))
            .map(str::trim)
            .filter(|short| !short.is_empty())
            .map(str::to_owned);
        if let Some(short) = short {
            *cell = short.into();
        }
    }
}

/// Groups of rows by category (commands and timers): named ones by name, then Ungrouped when some
/// rows have none. Each row gets its `groupId`. Whether grouped is the default: a named one exists.
pub fn categories(config: &crate::Config, rows: &mut [Value], what: &str, items: &[Obj]) -> Option<(Vec<Group>, bool)> {
    if rows.is_empty() {
        return None;
    }
    let mut order: Vec<&str> = Vec::new();
    let mut counts: std::collections::HashMap<&str, (String, usize, usize)> = std::collections::HashMap::new();
    let (mut ungrouped_total, mut ungrouped_on) = (0usize, 0usize);
    for (row, item) in rows.iter_mut().zip(items) {
        let label = item.get("group").and_then(Value::as_str).unwrap_or_default();
        let on = usize::from(enabled(item));
        if label.is_empty() {
            row["groupId"] = UNGROUPED.into();
            ungrouped_total += 1;
            ungrouped_on += on;
        } else {
            let entry = counts.entry(label).or_insert_with(|| {
                order.push(label);
                (category_id(label), 0, 0)
            });
            entry.1 += 1;
            entry.2 += on;
            row["groupId"] = entry.0.as_str().into();
        }
    }
    if order.is_empty() {
        return None;
    }
    let mut keyed: Vec<(String, &str)> = order.into_iter().map(|name| (name.to_lowercase(), name)).collect();
    keyed.sort_by(|a, b| a.0.cmp(&b.0));
    let mut groups: Vec<Group> = Vec::with_capacity(keyed.len() + usize::from(ungrouped_total > 0));
    for (_, name) in keyed {
        if let Some((id, total, on)) = counts.remove(name) {
            groups.push(category_group(config, id, name, what, total, on));
        }
    }
    if ungrouped_total > 0 {
        groups.push(category_group(
            config,
            UNGROUPED.to_owned(),
            "",
            what,
            ungrouped_total,
            ungrouped_on,
        ));
    }
    Some((groups, true))
}

fn in_category(item: &Obj, label: &str) -> bool {
    item.get("group").and_then(Value::as_str).unwrap_or_default() == label
}

fn enabled(item: &Obj) -> bool {
    item.get("enabled").and_then(Value::as_bool).unwrap_or(false)
}

fn category_group(config: &crate::Config, id: String, label: &str, what: &str, total: usize, on: usize) -> Group {
    let mut buttons = vec![
        button("enableAll", tr("lists.enable_all").into(), "power", on < total, None),
        button("disableAll", tr("lists.disable_all").into(), "power-off", on > 0, None),
        button("add", tr(keys(what).add).into(), "plus", true, None),
    ];
    if !label.is_empty() {
        buttons.push(button("rename", tr("lists.group_rename").into(), "pencil", true, None));
        let mut ungroup = button("ungroup", tr(keys(what).ungroup).into(), "folder", true, None);
        ungroup["confirm"] = ungroup_question(what, label, total).into();
        buttons.push(ungroup);
    }
    Group {
        id,
        label: if label.is_empty() {
            tr("lists.ungrouped").to_owned()
        } else {
            label.to_owned()
        },
        icon: "folder",
        total,
        on: Some(on),
        badge: None,
        // A template's commands and timers are in its group's name: the band wears that group's
        // picture and Template, as the Actions tree does.
        image: config
            .action_group_icons
            .get(label)
            .and_then(super::actions::group_icon_file)
            .map(Value::from),
        pill: (!label.is_empty() && super::actions::hidden_group(config, label).is_some())
            .then(|| tr("templates.pill").to_owned()),
        buttons,
    }
}

/// The words of a grouped table's actions, by what its rows are (`commands`, `timers`, `rewards`).
struct Keys {
    add: &'static str,
    ungroup: &'static str,
    confirm: &'static str,
    confirm_one: &'static str,
}

fn keys(what: &str) -> Keys {
    match what {
        "commands" => Keys {
            add: "lists.commands.add_group",
            ungroup: "lists.commands.ungroup",
            confirm: "lists.commands.ungroup_confirm",
            confirm_one: "lists.commands.ungroup_confirm_one",
        },
        "timers" => Keys {
            add: "lists.timers.add_group",
            ungroup: "lists.timers.ungroup",
            confirm: "lists.timers.ungroup_confirm",
            confirm_one: "lists.timers.ungroup_confirm_one",
        },
        // Rewards are made on the platforms: no Add to group.
        _ => Keys {
            add: "",
            ungroup: "rewards.ungroup",
            confirm: "rewards.ungroup_confirm",
            confirm_one: "rewards.ungroup_confirm_one",
        },
    }
}

/// The question Ungroup asks: what it touches and how many.
fn ungroup_question(what: &str, label: &str, count: usize) -> String {
    let keys = keys(what);
    let key = if count == 1 { keys.confirm_one } else { keys.confirm };
    trf(key, &[("name", label), ("count", &count.to_string())])
}

/// `StreamerzTable`: `layout` (a partial patch of mode, collapsed and order), `resetColumns`, or
/// `group` (an action on a whole group, by its id).
pub fn request(engine: &Rc<Engine>, request: &Value) -> Result<Value, String> {
    let table = request["tableId"].as_str().unwrap_or_default();
    if !TABLES.contains(&table) {
        return Err(format!("no table {table}"));
    }
    match request["op"].as_str().unwrap_or_default() {
        "layout" => layout(engine, table, request),
        "resetColumns" => {
            store(engine, table, |layout| layout.order.clear());
            Ok(json!({"accepted": true, "layout": resolved(engine, table)?}))
        }
        "group" => group_action(engine, table, request),
        other => Err(format!("no table operation {other}")),
    }
}

/// Changes the saved layout of `table` (an entry left at the defaults is dropped). Saves once.
fn store(engine: &Rc<Engine>, table: &str, change: impl FnOnce(&mut TableLayout)) {
    let changed = engine.change_window(|window| {
        let before = window.table_layouts.get(table).cloned().unwrap_or_default();
        let mut after = before.clone();
        change(&mut after);
        if after == before && (!after.is_default() || !window.table_layouts.contains_key(table)) {
            return false;
        }
        if after.is_default() {
            window.table_layouts.remove(table);
        } else {
            window.table_layouts.insert(table.to_owned(), after);
        }
        true
    });
    if changed {
        crate::host::changed();
    }
}

/// The table's model as the core reads it (for its columns and groups).
fn model_of(engine: &Rc<Engine>, table: &str) -> Result<Value, String> {
    if table == "actions.tree" {
        return Ok(json!({"columns": []}));
    }
    let (domain, kind) = table.split_once('.').unwrap_or_default();
    let read = super::view::read(engine, domain)?;
    read["tables"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|t| t["kind"] == kind)
        .cloned()
        .ok_or_else(|| format!("no table {table}"))
}

fn resolved(engine: &Rc<Engine>, table: &str) -> Result<Value, String> {
    Ok(model_of(engine, table)?["layout"].clone())
}

fn strings(value: &Value, what: &str) -> Result<Vec<String>, String> {
    let list = value.as_array().ok_or_else(|| format!("{what}: an array of texts"))?;
    let mut out: Vec<String> = Vec::with_capacity(list.len());
    for entry in list {
        let text = entry.as_str().ok_or_else(|| format!("{what}: an array of texts"))?;
        if out.iter().any(|t| t == text) {
            return Err(format!("{what}: {text} is there twice"));
        }
        out.push(text.to_owned());
    }
    Ok(out)
}

fn layout(engine: &Rc<Engine>, table: &str, request: &Value) -> Result<Value, String> {
    let mode = match request.get("mode").filter(|m| !m.is_null()) {
        None => None,
        Some(mode) => match mode.as_str() {
            Some(m @ ("grouped" | "flat")) => Some(m.to_owned()),
            _ => return Err("mode: grouped or flat".into()),
        },
    };
    let collapsed = match request.get("collapsed").filter(|c| !c.is_null()) {
        None => None,
        Some(list) => Some(strings(list, "collapsed")?),
    };
    if let Some(ids) = &collapsed {
        if !ids.is_empty() {
            let model = if table == "actions.tree" {
                super::actions::read(engine, &json!({}))?["actions"]["tree"]["nodes"].clone()
            } else {
                model_of(engine, table)?["grouping"]["groups"].clone()
            };
            if ids.iter().any(|id| {
                !model.as_array().is_some_and(|groups| {
                    groups
                        .iter()
                        .any(|g| g["id"] == *id && (table != "actions.tree" || g["kind"] == "group"))
                })
            }) {
                return Err(tr("lists.group_gone").into());
            }
        }
    }
    let order = match request.get("order").filter(|o| !o.is_null()) {
        None => None,
        Some(list) => {
            let order = strings(list, "order")?;
            let model = model_of(engine, table)?;
            let keys = column_keys(&model);
            if let Some(unknown) = order.iter().find(|key| !keys.contains(&key.as_str())) {
                return Err(format!("order: no column {unknown}"));
            }
            let switch = model["columns"][0]["role"] == "switch";
            if switch && order.first().map(String::as_str) != keys.first().copied() {
                return Err("order: the switch column stays first".into());
            }
            Some(resolve_order(&order, &keys, switch))
        }
    };
    if mode.is_none() && collapsed.is_none() && order.is_none() {
        return Err("layout: mode, collapsed or order".into());
    }
    store(engine, table, |layout| {
        if let Some(mode) = mode {
            layout.mode = Some(mode);
        }
        if let Some(collapsed) = collapsed {
            layout.collapsed = collapsed;
        }
        if let Some(order) = order {
            layout.order = order;
        }
    });
    let layout = if table == "actions.tree" {
        let saved = saved(engine, table);
        json!({"mode": "grouped", "collapsed": saved.collapsed, "order": []})
    } else {
        resolved(engine, table)?
    };
    Ok(json!({"accepted": true, "layout": layout}))
}

/// The items of a category table, by its kind.
fn category_items<'a>(config: &'a crate::Config, table: &str) -> Option<(&'a [Obj], &'static str, &'static str)> {
    match table {
        "commands.command" => Some((&config.commands, "command", "commands")),
        "timers.timer" => Some((&config.timers, "timer", "timers")),
        _ => None,
    }
}

fn group_action(engine: &Rc<Engine>, table: &str, request: &Value) -> Result<Value, String> {
    let group = request["groupId"].as_str().unwrap_or_default().to_owned();
    let action = request["action"].as_str().unwrap_or_default().to_owned();
    match table {
        "commands.command" | "timers.timer" => category_action(engine, table, &group, &action, request),
        "rewards.reward" => reward_action(engine, &group, &action, request),
        "actions.tree" => super::actions::group_enable(engine, &group, &action),
        _ => Err(format!("no group action {action} on {table}")),
    }
}

/// The ids of the items in a category, now.
fn members(items: &[Obj], label: &str) -> Vec<String> {
    items
        .iter()
        .filter(|item| in_category(item, label))
        .filter_map(|item| item.get("id").and_then(Value::as_str).map(str::to_owned))
        .collect()
}

fn category_action(
    engine: &Rc<Engine>,
    table: &str,
    group: &str,
    action: &str,
    request: &Value,
) -> Result<Value, String> {
    let label = category_of(group)
        .ok_or_else(|| format!("no group {group}"))?
        .to_owned();
    let config = engine.config();
    let (items, kind, what) = category_items(&config, table).ok_or("no categories here")?;
    let ids = members(items, &label);
    if ids.is_empty() {
        return Err(tr("lists.group_gone").into());
    }
    match action {
        "enableAll" | "disableAll" => {
            let on = action == "enableAll";
            // A timer runs actions: one with none can't be turned on (as its own form says).
            if on && kind == "timer" {
                if let Some(timer) = items.iter().filter(|t| in_category(t, &label)).find(|t| {
                    !enabled(t)
                        && super::timers::linked(&config, t.get("id").and_then(Value::as_str).unwrap_or_default())
                            .is_empty()
                }) {
                    let name = timer.get("name").and_then(Value::as_str).unwrap_or_default();
                    return Err(trf("lists.timers.enable_needs_action", &[("name", name)]));
                }
            }
            drop(config);
            let changed = set_enabled(engine, table, &ids, on);
            Ok(json!({"accepted": true, "changed": changed}))
        }
        "add" => {
            let mut form = crate::automation::entities::form(&config, kind, "")?;
            let at = form["fields"]
                .as_array()
                .and_then(|fields| fields.iter().position(|f| f["key"] == "group"))
                .ok_or("no group field")?;
            form["fields"][at]["value"] = label.clone().into();
            form["item"]["group"] = label.into();
            Ok(form)
        }
        "rename" => {
            if label.is_empty() {
                return Err(tr("lists.group_no_rename").into());
            }
            match request["name"].as_str() {
                Some(name) => {
                    drop(config);
                    rename_category(engine, table, &label, name, &ids)
                }
                None => {
                    drop(config);
                    let (engine, table) = (engine.clone(), table.to_owned());
                    let answer = super::prompts::input(
                        tr("lists.group_rename").into(),
                        tr("lists.group_name").into(),
                        label.clone(),
                    );
                    tokio::task::spawn_local(async move {
                        if let Ok(Some(name)) = answer.await {
                            if let Err(error) = rename_category(&engine, &table, &label, &name, &ids) {
                                super::prompts::notice(tr("lists.group_rename").into(), error);
                            }
                        }
                    });
                    Ok(json!({"accepted": true, "pending": true}))
                }
            }
        }
        "ungroup" => {
            if label.is_empty() {
                return Err(tr("lists.group_no_rename").into());
            }
            let count = ids.len();
            let question = ungroup_question(what, &label, count);
            drop(config);
            let answer = super::prompts::confirm(question, tr("dialogs.cancel"), tr(keys(what).ungroup));
            let (engine, table) = (engine.clone(), table.to_owned());
            tokio::task::spawn_local(async move {
                if answer.await == Ok(true) {
                    if let Err(error) = ungroup_category(&engine, &table, &label, &ids) {
                        super::prompts::notice(tr(keys(what).ungroup).into(), error);
                    }
                }
            });
            Ok(json!({"accepted": true, "pending": true, "count": count}))
        }
        other => Err(format!("no group action {other}")),
    }
}

/// Sets `enabled` on every item of `ids`, at once; how many changed.
fn set_enabled(engine: &Rc<Engine>, table: &str, ids: &[String], on: bool) -> usize {
    let mut changed = 0;
    engine.change(|config| {
        let items = if table == "timers.timer" {
            &mut config.timers
        } else {
            &mut config.commands
        };
        for item in items.iter_mut() {
            let id = item.get("id").and_then(Value::as_str).unwrap_or_default();
            if ids.iter().any(|i| i == id) && enabled(item) != on {
                item.insert("enabled".into(), on.into());
                changed += 1;
            }
        }
    });
    changed
}

/// Moves a folded group's id along with its new name.
fn migrate_fold(engine: &Rc<Engine>, table: &str, from: &str, to: &str) {
    store(engine, table, |layout| {
        for id in &mut layout.collapsed {
            if id == from {
                *id = to.to_owned();
            }
        }
        layout.collapsed.dedup();
    });
}

/// The membership a question was asked about is still the one there: nothing came or went.
fn same_members(engine: &Rc<Engine>, table: &str, label: &str, ids: &[String]) -> Result<(), String> {
    let config = engine.config();
    let (items, _, _) = category_items(&config, table).ok_or("no categories here")?;
    let mut now = members(items, label);
    let mut asked = ids.to_vec();
    now.sort();
    asked.sort();
    if now != asked {
        return Err(tr("lists.group_changed").into());
    }
    Ok(())
}

pub fn rename_category(
    engine: &Rc<Engine>,
    table: &str,
    from: &str,
    to: &str,
    ids: &[String],
) -> Result<Value, String> {
    let to = to.trim();
    if to.is_empty() {
        return Err(tr("lists.group_empty").into());
    }
    if to == from {
        return Ok(json!({"accepted": true, "groupId": category_id(from)}));
    }
    same_members(engine, table, from, ids)?;
    {
        let config = engine.config();
        let (items, _, _) = category_items(&config, table).ok_or("no categories here")?;
        let taken = items.iter().any(|item| {
            let name = item.get("group").and_then(Value::as_str).unwrap_or_default();
            !name.is_empty() && name != from && name.eq_ignore_ascii_case(to)
        });
        if taken {
            return Err(tr("lists.group_conflict").into());
        }
    }
    set_category(engine, table, ids, to);
    migrate_fold(engine, table, &category_id(from), &category_id(to));
    Ok(json!({"accepted": true, "groupId": category_id(to)}))
}

pub fn ungroup_category(engine: &Rc<Engine>, table: &str, label: &str, ids: &[String]) -> Result<Value, String> {
    same_members(engine, table, label, ids)?;
    set_category(engine, table, ids, "");
    store(engine, table, |layout| {
        layout.collapsed.retain(|id| *id != category_id(label))
    });
    Ok(json!({"accepted": true, "count": ids.len()}))
}

fn set_category(engine: &Rc<Engine>, table: &str, ids: &[String], name: &str) {
    engine.change(|config| {
        let items = if table == "timers.timer" {
            &mut config.timers
        } else {
            &mut config.commands
        };
        for item in items.iter_mut() {
            let id = item.get("id").and_then(Value::as_str).unwrap_or_default();
            if ids.iter().any(|i| i == id) {
                item.insert("group".into(), name.into());
            }
        }
    });
}

/// Rewards by their local group: renamed or taken apart here only (the platforms never hear of it).
pub fn reward_groups(rows: &mut [Value], book: &crate::rewards::Book) -> Option<(Vec<Group>, bool)> {
    if rows.is_empty() || book.groups.is_empty() {
        return None;
    }
    let mut named = 0usize;
    let mut counts: std::collections::HashMap<&str, (String, usize)> = std::collections::HashMap::new();
    for row in rows.iter_mut() {
        let group = row["id"]
            .as_str()
            .and_then(|key| book.group_of(key))
            .unwrap_or_default();
        if group.is_empty() {
            row["groupId"] = UNGROUPED.into();
        } else {
            named += 1;
            let entry = counts.entry(group).or_insert_with(|| (category_id(group), 0));
            entry.1 += 1;
            row["groupId"] = entry.0.as_str().into();
        }
    }
    if named == 0 {
        return None;
    }
    let mut groups: Vec<Group> = Vec::with_capacity(counts.len() + 1);
    for name in book.groups.keys() {
        let Some((id, total)) = counts.remove(name.as_str()) else {
            continue;
        };
        let mut ungroup = button("ungroup", tr("rewards.ungroup").into(), "folder", true, None);
        ungroup["confirm"] = ungroup_question("rewards", name, total).into();
        groups.push(Group {
            id,
            label: name.clone(),
            icon: "folder",
            total,
            on: None,
            badge: None,
            image: None,
            pill: None,
            buttons: vec![
                button("rename", tr("lists.group_rename").into(), "pencil", true, None),
                ungroup,
            ],
        });
    }
    groups.sort_by_key(|group| group.label.to_lowercase());
    let loose = rows.len() - named;
    if loose > 0 {
        groups.push(Group {
            id: UNGROUPED.into(),
            label: tr("lists.ungrouped").into(),
            icon: "folder",
            total: loose,
            on: None,
            badge: None,
            image: None,
            pill: None,
            buttons: Vec::new(),
        });
    }
    Some((groups, true))
}

fn reward_action(engine: &Rc<Engine>, group: &str, action: &str, request: &Value) -> Result<Value, String> {
    let label = category_of(group)
        .filter(|label| !label.is_empty())
        .ok_or_else(|| format!("no group {group}"))?
        .to_owned();
    let ids: Vec<String> = engine
        .config()
        .rewards
        .groups
        .get(&label)
        .cloned()
        .ok_or_else(|| tr("lists.group_gone").to_owned())?;
    match action {
        "rename" => match request["name"].as_str() {
            Some(name) => rename_rewards(engine, &label, name),
            None => {
                let answer = super::prompts::input(
                    tr("lists.group_rename").into(),
                    tr("lists.group_name").into(),
                    label.clone(),
                );
                let engine = engine.clone();
                tokio::task::spawn_local(async move {
                    if let Ok(Some(name)) = answer.await {
                        if let Err(error) = rename_rewards(&engine, &label, &name) {
                            super::prompts::notice(tr("lists.group_rename").into(), error);
                        }
                    }
                });
                Ok(json!({"accepted": true, "pending": true}))
            }
        },
        "ungroup" => {
            let count = ids.len();
            let answer = super::prompts::confirm(
                ungroup_question("rewards", &label, count),
                tr("dialogs.cancel"),
                tr("rewards.ungroup"),
            );
            let engine = engine.clone();
            tokio::task::spawn_local(async move {
                if answer.await == Ok(true) {
                    if let Err(error) = ungroup_rewards(&engine, &label, &ids) {
                        super::prompts::notice(tr("rewards.ungroup").into(), error);
                    }
                }
            });
            Ok(json!({"accepted": true, "pending": true, "count": count}))
        }
        other => Err(format!("no group action {other}")),
    }
}

pub fn rename_rewards(engine: &Rc<Engine>, from: &str, to: &str) -> Result<Value, String> {
    let to = to.trim();
    if to.is_empty() {
        return Err(tr("lists.group_empty").into());
    }
    let taken = engine
        .config()
        .rewards
        .groups
        .keys()
        .any(|name| name != from && name.eq_ignore_ascii_case(to));
    if taken {
        return Err(tr("lists.group_conflict").into());
    }
    engine.change(|config| {
        if let Some(rewards) = config.rewards.groups.remove(from) {
            config.rewards.groups.insert(to.to_owned(), rewards);
        }
    });
    migrate_fold(engine, "rewards.reward", &category_id(from), &category_id(to));
    Ok(json!({"accepted": true, "groupId": category_id(to)}))
}

pub fn ungroup_rewards(engine: &Rc<Engine>, label: &str, ids: &[String]) -> Result<Value, String> {
    let mut now = engine.config().rewards.groups.get(label).cloned().unwrap_or_default();
    let mut asked = ids.to_vec();
    now.sort();
    asked.sort();
    if now != asked {
        return Err(tr("lists.group_changed").into());
    }
    engine.change(|config| {
        config.rewards.groups.remove(label);
    });
    store(engine, "rewards.reward", |layout| {
        layout.collapsed.retain(|id| *id != category_id(label))
    });
    Ok(json!({"accepted": true, "count": ids.len()}))
}

/// Overlay pages by pack: each pack a group, with its chain when actions are connected to it. Only
/// folding applies to a pack here; its pages keep their own operations.
pub fn packs(rows: &mut [Value], config: &crate::Config) -> Option<(Vec<Group>, bool)> {
    if rows.is_empty() {
        return None;
    }
    let mut groups: Vec<Group> = Vec::new();
    for row in rows.iter_mut() {
        let pack = row["cells"][1].as_str().unwrap_or_default().to_owned();
        row["groupId"] = pack_id(&pack).into();
        match groups.iter_mut().find(|group| group.label == pack) {
            Some(group) => group.total += 1,
            None => groups.push(Group {
                id: pack_id(&pack),
                badge: crate::groups::listed(config, &pack)
                    .then(|| json!({"icon": "link", "tip": tr("overlays.connected_tip")})),
                label: pack,
                icon: "layers",
                total: 1,
                on: None,
                image: None,
                pill: None,
                buttons: Vec::new(),
            }),
        }
    }
    let default = groups.iter().any(|group| group.total > 1);
    Some((groups, default))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An engine with these commands, timers and nothing else.
    fn engine(config: Value) -> Rc<Engine> {
        let list = |key: &str| -> Vec<Obj> {
            config[key]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|v| v.as_object().cloned())
                .collect()
        };
        let config = crate::Config {
            commands: list("commands"),
            timers: list("timers"),
            ..Default::default()
        };
        Engine::new(std::sync::Arc::new(tokio::sync::watch::channel(config).0), |_| {})
    }

    fn lock() -> std::sync::MutexGuard<'static, ()> {
        crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner())
    }

    fn commands() -> Value {
        json!({"actions": [], "commands": [
            {"id": "c1", "name": "Roll", "enabled": true, "group": "Games", "command": "!roll"},
            {"id": "c2", "name": "Dice", "enabled": false, "group": "Games", "command": "!dice"},
            {"id": "c3", "name": "Socials", "enabled": true, "group": "", "command": "!socials"},
            {"id": "c4", "name": "Uptime", "enabled": true, "group": "Built-in", "command": "!uptime"}
        ]})
    }

    fn table_of(engine: &Rc<Engine>, domain: &str) -> Value {
        super::super::view::read(engine, domain).unwrap()["tables"][0].clone()
    }

    #[test]
    fn a_grouped_row_does_not_repeat_its_group() {
        let group = |label: &str| Group {
            id: category_id(label),
            label: label.into(),
            icon: "folder",
            total: 1,
            on: None,
            badge: None,
            image: None,
            pill: None,
            buttons: vec![],
        };
        let row = |label: &str, name: &str| json!({"groupId": category_id(label), "name": name, "cells": [true, name]});
        let mut model = json!({"columns": [{"key": "enabled"}, {"key": "name"}], "rows": [
            row("Songs", "Songs: skip"), row("Songs", "Songs"), row("Songs", "Songs: "), row("Other", "Songs: skip"),
        ]});
        short_names(&mut model, &[group("Songs"), group("Other")]);
        let shown: Vec<_> = (0..4).map(|i| model["rows"][i]["cells"][1].as_str().unwrap()).collect();
        assert_eq!(shown, ["skip", "Songs", "Songs: ", "Songs: skip"]);
        assert_eq!(model["rows"][0]["name"], "Songs: skip");
    }

    #[test]
    fn the_order_drops_unknown_keys_appends_new_ones_and_keeps_the_switch_first() {
        let keys = ["enabled", "name", "command", "group"];
        let saved: Vec<String> = ["group", "gone", "name", "group", "enabled"].map(String::from).to_vec();
        assert_eq!(
            resolve_order(&saved, &keys, true),
            ["enabled", "group", "name", "command"]
        );
        assert_eq!(
            resolve_order(&saved, &keys, false),
            ["group", "name", "enabled", "command"]
        );
        assert_eq!(resolve_order(&[], &keys, true), keys);
    }

    #[test]
    fn commands_come_in_groups_with_mixed_and_uniform_counts_and_ungrouped_last() {
        let _guard = lock();
        crate::engine::tests::run(async {
            let engine = engine(commands());
            let table = table_of(&engine, "commands");
            assert_eq!(table["tableId"], "commands.command");
            assert_eq!(table["columns"][0]["role"], "switch");
            assert_eq!(table["columns"][0]["priority"], 0);
            let groups = table["grouping"]["groups"].as_array().unwrap();
            let ids: Vec<&str> = groups.iter().map(|g| g["id"].as_str().unwrap()).collect();
            assert_eq!(ids, ["category:Built-in", "category:Games", "none:"]);
            assert_eq!(
                (groups[1]["on"].as_u64(), groups[1]["total"].as_u64()),
                (Some(1), Some(2))
            );
            assert_eq!(groups[2]["label"], tr("lists.ungrouped"));
            assert!(groups[2]["buttons"]
                .as_array()
                .unwrap()
                .iter()
                .all(|b| b["id"] != "rename"));
            assert_eq!(table["grouping"]["defaultMode"], "grouped");
            assert_eq!(table["layout"]["mode"], "grouped");
            assert_eq!(table["rows"][0]["groupId"], "category:Games");
            assert_eq!(table["rows"][2]["groupId"], "none:");
        });
    }

    #[test]
    fn a_template_s_commands_wear_its_picture_and_template_pill() {
        let _guard = lock();
        crate::engine::tests::run(async {
            let engine = engine(commands());
            engine.change(|c| crate::templates::pear_songs::made().add_to(c).unwrap());
            let table = table_of(&engine, "commands");
            let groups = table["grouping"]["groups"].as_array().unwrap();
            let named = |label: &str| groups.iter().find(|g| g["label"] == label).unwrap().clone();
            let pear = named(crate::templates::pear_songs::NAME);
            assert_eq!(pear["pill"], tr("templates.pill"));
            assert!(
                std::path::Path::new(pear["image"].as_str().unwrap()).is_file(),
                "{pear}"
            );
            let games = named("Games");
            assert!(games["pill"].is_null() && games["image"].is_null());
        });
    }

    #[test]
    fn a_table_with_no_named_group_stays_flat_with_no_grouping() {
        let _guard = lock();
        crate::engine::tests::run(async {
            let engine = engine(json!({"actions": [], "commands": [{"id": "c", "name": "A", "group": ""}]}));
            let table = table_of(&engine, "commands");
            assert!(table["grouping"].is_null());
            assert_eq!(table["layout"]["mode"], "flat");
            let empty = self::engine(json!({"actions": []}));
            assert!(table_of(&empty, "timers")["grouping"].is_null());
        });
    }

    #[test]
    fn layout_is_a_patch_kept_by_table_id_and_pruned_back_to_nothing() {
        let _guard = lock();
        crate::engine::tests::run(async {
            let engine = engine(commands());
            let ask = |patch: Value| {
                let mut req = json!({"request": "StreamerzTable", "tableId": "commands.command", "op": "layout"});
                req.as_object_mut().unwrap().extend(patch.as_object().unwrap().clone());
                request(&engine, &req)
            };
            let answer = ask(json!({"collapsed": ["category:Games"]})).unwrap();
            assert_eq!(answer["layout"]["collapsed"], json!(["category:Games"]));
            let answer = ask(json!({"mode": "flat"})).unwrap();
            assert_eq!(answer["layout"]["mode"], "flat");
            assert_eq!(
                answer["layout"]["collapsed"],
                json!(["category:Games"]),
                "a patch keeps the rest"
            );
            let order = ["enabled", "group", "name", "command", "who", "sources", "cooldown"];
            let answer = ask(json!({"order": order})).unwrap();
            assert_eq!(answer["layout"]["order"], json!(order));
            assert!(
                ask(json!({"order": ["name", "enabled"]})).is_err(),
                "the switch stays first"
            );
            assert!(ask(json!({"order": ["enabled", "nope"]})).is_err());
            assert!(ask(json!({"mode": "sideways"})).is_err());
            assert!(ask(json!({"collapsed": ["a", "a"]})).is_err());
            assert!(ask(json!({"collapsed":["category:gone"]})).is_err());
            assert!(ask(json!({})).is_err());
            let saved = engine.config().window.table_layouts["commands.command"].clone();
            assert_eq!(saved.mode.as_deref(), Some("flat"));
            // Reset puts back only the column order.
            let reset = request(&engine, &json!({"tableId": "commands.command", "op": "resetColumns"})).unwrap();
            assert_eq!(reset["layout"]["order"][1], "name");
            assert_eq!(reset["layout"]["mode"], "flat");
            ask(json!({"mode": null, "collapsed": []})).unwrap();
            engine.change_window(|w| {
                w.table_layouts.get_mut("commands.command").unwrap().mode = None;
                true
            });
            ask(json!({"collapsed": []})).unwrap();
            assert!(!engine.config().window.table_layouts.contains_key("commands.command"));
            assert!(request(&engine, &json!({"tableId": "nope", "op": "layout"})).is_err());
        });
    }

    #[test]
    fn the_window_state_keeps_table_layouts_and_drops_empty_ones() {
        let mut window = crate::WindowState::default();
        assert!(!serde_json::to_string(&window).unwrap().contains("tableLayouts"));
        window.table_layouts.insert(
            "timers.timer".into(),
            TableLayout {
                mode: Some("flat".into()),
                collapsed: vec!["category:A".into()],
                order: Vec::new(),
            },
        );
        let text = serde_json::to_string(&window).unwrap();
        assert!(
            text.contains(r#""tableLayouts":{"timers.timer":{"mode":"flat","collapsed":["category:A"]}}"#),
            "{text}"
        );
        let back: crate::WindowState = serde_json::from_str(&text).unwrap();
        assert_eq!(back.table_layouts, window.table_layouts);
        let old: crate::WindowState = serde_json::from_str(r#"{"tab":"Chat"}"#).unwrap();
        assert!(old.table_layouts.is_empty());
    }

    #[test]
    fn enable_all_sets_one_value_across_the_group_in_one_change() {
        let _guard = lock();
        crate::engine::tests::run(async {
            let engine = engine(commands());
            let act = |action: &str| {
                request(
                    &engine,
                    &json!({"tableId": "commands.command", "op": "group", "groupId": "category:Games", "action": action}),
                )
            };
            let before = crate::host::CHANGES.get();
            assert_eq!(act("enableAll").unwrap()["changed"], 1);
            assert_eq!(crate::host::CHANGES.get(), before + 1);
            assert!(engine
                .config()
                .commands
                .iter()
                .filter(|c| in_category(c, "Games"))
                .all(enabled));
            assert_eq!(act("enableAll").unwrap()["changed"], 0, "a desired value, not a flip");
            assert_eq!(act("disableAll").unwrap()["changed"], 2);
            assert!(engine
                .config()
                .commands
                .iter()
                .find(|c| c["id"] == "c3")
                .is_some_and(enabled));
            assert!(act("nothing").is_err());
            let gone = request(
                &engine,
                &json!({"tableId": "commands.command", "op": "group", "groupId": "category:Nope", "action": "enableAll"}),
            );
            assert!(gone.is_err());
        });
    }

    #[test]
    fn timers_with_nothing_to_run_are_not_turned_on_by_a_group() {
        let _guard = lock();
        crate::engine::tests::run(async {
            let engine = engine(json!({"actions": [], "timers": [
                {"id": "t1", "name": "Water", "enabled": false, "group": "Breaks", "interval": 60}
            ]}));
            let error = request(
                &engine,
                &json!({"tableId": "timers.timer", "op": "group", "groupId": "category:Breaks", "action": "enableAll"}),
            )
            .unwrap_err();
            assert!(error.contains("Water"), "{error}");
            assert!(!enabled(&engine.config().timers[0]));
        });
    }

    #[test]
    fn rename_checks_collisions_and_moves_the_fold_and_ungroup_keeps_the_items() {
        let _guard = lock();
        crate::engine::tests::run(async {
            let engine = engine(commands());
            store(&engine, "commands.command", |l| {
                l.collapsed = vec!["category:Games".into()]
            });
            let ids = vec!["c1".to_owned(), "c2".to_owned()];
            let table = "commands.command";
            assert_eq!(
                rename_category(&engine, table, "Games", "built-in", &ids).unwrap_err(),
                tr("lists.group_conflict")
            );
            assert_eq!(
                rename_category(&engine, table, "Games", "  ", &ids).unwrap_err(),
                tr("lists.group_empty")
            );
            assert!(
                rename_category(&engine, table, "Games", "Dice", &ids[..1]).is_err(),
                "membership changed"
            );
            let renamed = rename_category(&engine, table, "Games", " Dice ", &ids).unwrap();
            assert_eq!(renamed["groupId"], "category:Dice");
            assert_eq!(saved(&engine, table).collapsed, ["category:Dice"]);
            assert_eq!(
                engine
                    .config()
                    .commands
                    .iter()
                    .filter(|c| in_category(c, "Dice"))
                    .count(),
                2
            );
            ungroup_category(&engine, table, "Dice", &ids).unwrap();
            assert_eq!(engine.config().commands.len(), 4, "the commands stay");
            assert_eq!(
                engine.config().commands.iter().filter(|c| in_category(c, "")).count(),
                3
            );
            assert!(saved(&engine, table).collapsed.is_empty());
        });
    }

    #[test]
    fn ungroup_asks_first_naming_the_group_and_its_count() {
        let _guard = lock();
        crate::engine::tests::run(async {
            let engine = engine(commands());
            let answer = request(
                &engine,
                &json!({"tableId": "commands.command", "op": "group", "groupId": "category:Games", "action": "ungroup"}),
            )
            .unwrap();
            assert_eq!(answer["pending"], true);
            assert_eq!(answer["count"], 2);
            let prompt = super::super::prompts::list().into_iter().last().unwrap();
            let shown = serde_json::to_value(&prompt).unwrap();
            assert!(shown.to_string().contains("Games"), "{shown}");
            super::super::prompts::answer(shown["id"].as_u64().unwrap(), json!(true)).unwrap();
            tokio::task::yield_now().await;
            tokio::task::yield_now().await;
            assert_eq!(
                engine.config().commands.iter().filter(|c| in_category(c, "")).count(),
                3
            );
        });
    }

    #[test]
    fn add_to_group_returns_the_creation_form_with_the_group_filled_in() {
        let _guard = lock();
        crate::engine::tests::run(async {
            let engine = engine(commands());
            let form = request(
                &engine,
                &json!({"tableId": "commands.command", "op": "group", "groupId": "category:Games", "action": "add"}),
            )
            .unwrap();
            assert_eq!(form["kind"], "command");
            assert_eq!(form["item"]["group"], "Games");
            assert_eq!(form["item"]["id"], "");
        });
    }

    #[test]
    fn overlay_packs_group_by_default_only_when_one_has_several_pages() {
        let config = crate::Config::default();
        let mut rows = vec![
            json!({"id": "A:index.html", "cells": ["Chat", "Kit"]}),
            json!({"id": "B:index.html", "cells": ["Goal", "Solo"]}),
        ];
        let (groups, default) = packs(&mut rows, &config).unwrap();
        assert_eq!(groups.len(), 2);
        assert!(!default);
        rows.push(json!({"id": "A:goal.html", "cells": ["Goals", "Kit"]}));
        let (groups, default) = packs(&mut rows, &config).unwrap();
        assert!(default);
        assert_eq!(groups[0].total, 2);
        assert_eq!(rows[2]["groupId"], "pack:Kit");
        assert!(groups.iter().all(|g| g.buttons.is_empty() && g.on.is_none()));
    }

    #[test]
    fn rewards_rename_and_ungroup_only_their_local_groups() {
        let _guard = lock();
        crate::engine::tests::run(async {
            let engine = engine(json!({"actions": []}));
            engine.change(|c| {
                c.rewards.set_group("twitch:a", "Fun");
                c.rewards.set_group("twitch:b", "Fun");
                c.rewards.set_group("twitch:c", "Other");
            });
            assert!(rename_rewards(&engine, "Fun", "other").is_err());
            rename_rewards(&engine, "Fun", "Games").unwrap();
            assert_eq!(engine.config().rewards.group_of("twitch:a"), Some("Games"));
            let ids = vec!["twitch:a".to_owned(), "twitch:b".to_owned()];
            assert!(ungroup_rewards(&engine, "Games", &ids[..1]).is_err());
            ungroup_rewards(&engine, "Games", &ids).unwrap();
            assert_eq!(engine.config().rewards.group_of("twitch:a"), None);
            assert_eq!(engine.config().rewards.group_of("twitch:c"), Some("Other"));
        });
    }
}

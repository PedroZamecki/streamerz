//! The `.streamerz` file: a group packed to share, as a template (actions, commands, timers) or an
//! overlay alone (pages only). It is a zip anyone can open:
//!
//! | In the file | What |
//! |---|---|
//! | `template.json` | `{format, name, streamerz, meta}`: the group's name and its [`Meta`] (description, settings, permissions, what it says about itself) with its files listed by name |
//! | `actions.json` | the group's actions, commands and timers, as an export (`edit::export_group`) |
//! | `files/...` | the group's files as they are on disk: pages, pictures, sounds |
//!
//! Nothing here touches a window: [`open`] and [`describe`] say what a file holds before anything
//! changes, [`install`] brings it in, [`pack`] and [`checks`] are for the person sharing.

use crate::groups::{self, Meta};
use crate::model::Obj;
use crate::Config;
use base64::Engine as _;
use serde_json::{json, Value};

/// The file's own version: a file made by a newer Streamerz says so instead of half working.
const FORMAT: u64 = 1;
/// The most a package may unpack to in memory (128 MiB). A file that says less and holds more is refused.
const LIMIT: u64 = 128 << 20;
pub const EXTENSION: &str = "streamerz";
pub(crate) const MARKETPLACE_ID_PREFIX: &str = "streamerz-marketplace:";

/// Where an export named `file` goes: with the template extension added when it doesn't end in it.
pub fn export_path(file: &str) -> std::path::PathBuf {
    let mut path = std::path::PathBuf::from(file);
    if path.extension().is_none_or(|x| x != EXTENSION) {
        path.as_mut_os_string().push(format!(".{EXTENSION}"));
    }
    path
}

/// A template file, read and checked, not yet installed.
#[derive(Debug)]
pub struct Package {
    /// The group's name where it was made.
    pub name: String,
    /// The group's meta, each file with its contents.
    pub meta: Meta,
    /// Its actions, commands and timers, with the meta inside, as `edit::import` takes it.
    pub export: Obj,
    /// The bytes of its files.
    pub size: u64,
}

fn b64() -> base64::engine::general_purpose::GeneralPurpose {
    base64::engine::general_purpose::STANDARD
}

/// Give the group the id that says "the same template" in every version of its file.
pub fn ensure_id(c: &mut Config, group: &str) -> Result<(), String> {
    let mut m = groups::meta(c, group);
    if m.template.id.is_empty() {
        m.template.id = crate::engine::uuid();
        groups::set_meta(c, group, m)?;
    }
    Ok(())
}

/// The group as a `.streamerz` file. The values set here stay out unless `values` (a template is
/// shared with its defaults, not with the sharer's own texts and numbers).
pub fn pack(c: &Config, group: &str, values: bool) -> Result<Vec<u8>, String> {
    if !groups::exists(c, group) {
        return Err(format!("no group named {group}"));
    }
    let mut meta = groups::meta(c, group);
    if groups::is_protected(&meta) || meta.template.locked {
        return Err(crate::i18n::tr("cloud.pack_export_unavailable").into());
    }
    meta.store.clear();
    meta.template.installed.clear();
    let mut files = Vec::new();
    for f in &mut meta.files {
        let bytes = groups::read_file(c, group, &f.name).ok_or_else(|| format!("cannot read {}", f.name))?;
        f.size = bytes.len() as u64;
        f.content = String::new();
        files.push((format!("files/{}", f.name), bytes));
    }
    let t = &meta.template;
    let mut export = crate::edit::export_group(c, group, [group, &t.author, &t.version, &meta.description]);
    if let Some(ours) = export.get_mut("streamerz").and_then(Value::as_object_mut) {
        ours.remove("groups");
        if !values {
            ours.remove("groupVariables");
        }
    }
    let about = json!({"format": FORMAT, "name": group, "streamerz": crate::brand::VERSION, "meta": meta});
    let pretty = |v: &Value| serde_json::to_vec_pretty(v).map_err(|e| e.to_string());
    let mut all = vec![
        ("template.json".to_string(), pretty(&about)?),
        ("actions.json".to_string(), pretty(&Value::Object(export))?),
    ];
    all.extend(files);
    crate::zip::write(&all)
}

pub(crate) fn is_marketplace(meta: &Meta) -> bool {
    meta.template.id.starts_with(MARKETPLACE_ID_PREFIX)
}

/// Read a `.streamerz` file and check all of it. Nothing is changed.
/// A file from this computer or the web is never trusted to protect its actions: only the Streamerz
/// library's verified packs are (`cloud.rs`).
pub fn open(bytes: &[u8]) -> Result<Package, String> {
    let entries = crate::zip::read(bytes, LIMIT).map_err(|e| format!("this is not a template file ({e})"))?;
    let package = unpacked(&entries)?;
    if package.meta.template.locked || is_marketplace(&package.meta) {
        return Err(crate::i18n::tr("templates.lock_claim").into());
    }
    Ok(package)
}

/// A template from the files of its archive (name, contents), wherever they came from: a
/// `.streamerz` file, or the example folders built into Streamerz (`examples.rs`).
pub fn unpacked(entries: &[(String, Vec<u8>)]) -> Result<Package, String> {
    let entry = |name: &str| entries.iter().find(|(n, _)| n == name).map(|(_, b)| b.as_slice());
    let about: Value = serde_json::from_slice(entry("template.json").ok_or("this is not a template file")?)
        .map_err(|e| format!("its template.json is damaged ({e})"))?;
    if !about.is_object() {
        return Err("its template.json is damaged".into());
    }
    match about["format"].as_u64() {
        Some(1..=FORMAT) => {}
        Some(f) if f > FORMAT => {
            return Err("this template was made by a newer Streamerz: update to import it".into());
        }
        _ => return Err("its template.json is damaged (invalid format)".into()),
    }
    let name = about["name"].as_str().unwrap_or("").trim().to_string();
    if name.is_empty() || name.len() > 200 {
        return Err("the template has no name".into());
    }
    let mut meta: Meta =
        serde_json::from_value(about["meta"].clone()).map_err(|e| format!("its template.json is damaged ({e})"))?;
    meta.store.clear();
    meta.template.installed.clear();
    let mut size = 0u64;
    let mut seen_files = std::collections::HashSet::with_capacity(meta.files.len());
    for f in &mut meta.files {
        let bytes = entry(&format!("files/{}", f.name)).ok_or_else(|| format!("the file {} is missing", f.name))?;
        if !groups::valid_file_path(&f.name) || !seen_files.insert(f.name.to_ascii_lowercase()) {
            return Err(format!("invalid or duplicate file name: {}", f.name));
        }
        size = size
            .checked_add(bytes.len() as u64)
            .filter(|&s| s <= LIMIT)
            .ok_or_else(|| "the template files exceed the size limit".to_string())?;
        f.size = 0;
        f.content = b64().encode(bytes);
    }
    meta.validate()?;
    let mut export: Obj = match entry("actions.json") {
        Some(bytes) => serde_json::from_slice(bytes).map_err(|e| format!("its actions.json is damaged ({e})"))?,
        None => Obj::new(),
    };
    let data = export.entry("data").or_insert_with(|| json!({}));
    if !data.is_object() {
        return Err("its actions.json is damaged".into());
    }
    // Only this group comes in, under the name the file says: whatever else the export names is dropped.
    let ours = export.entry("streamerz").or_insert_with(|| json!({}));
    if !ours.is_object() {
        *ours = json!({});
    }
    ours["groups"] = json!({ name.clone(): meta });
    for key in ["groupVariables", "groupIcons"] {
        if let Some(map) = ours.get_mut(key).and_then(Value::as_object_mut) {
            map.retain(|group, _| *group == name);
        }
    }
    for list in ["actions", "commands", "timers"] {
        for item in export["data"][list].as_array_mut().into_iter().flatten() {
            if let Some(item) = item.as_object_mut() {
                item.insert("group".into(), name.clone().into());
            }
        }
    }
    Ok(Package {
        name,
        meta,
        export,
        size,
    })
}

/// The group here that a package would update: the one with its id (whatever it is named now).
fn installed(c: &Config, p: &Package) -> Option<String> {
    let id = &p.meta.template.id;
    if id.is_empty() {
        return None;
    }
    groups::all(c)
        .into_iter()
        .find(|g| groups::meta(c, g).template.id == *id)
}

/// The group a package goes into: the one it updates, else one of its own name.
pub fn target(c: &Config, p: &Package) -> String {
    installed(c, p).unwrap_or_else(|| p.name.clone())
}

/// What a package holds and what importing it would do, for whoever asks first (a dialog, an
/// assistant): its name and author, what is inside, what its pages may do, what it needs, the
/// programs it would run, and whether it is new here, an update, or replaces a group of the same name.
pub fn describe(c: &Config, p: &Package) -> Value {
    describe_with(c, p, Options::default())
}

/// [`describe`], with what importing it with `options` would do (`plan`).
pub fn describe_with(c: &Config, p: &Package, options: Options) -> Value {
    let count = |k: &str| p.export["data"][k].as_array().map_or(0, Vec::len);
    let t = &p.meta.template;
    let target = target(c, p);
    let state = match installed(c, p) {
        Some(group) => {
            let have = groups::meta(c, &group).template.version;
            json!({"state": classify(&have, &t.version).name(), "group": group, "version": have})
        }
        None if groups::exists(c, &p.name) => json!({"state": "replaces", "group": p.name}),
        None => json!({"state": "new", "group": p.name}),
    };
    let (plan, lines) = prepare(c, p, &target, false, options)
        .map_or((Value::Null, Vec::new()), |(_, plan)| (plan.to_value(), plan.lines()));
    let granted = groups::meta(c, &target).permissions;
    let permissions: Vec<Value> = crate::overlays::PERMISSIONS
        .iter()
        .filter(|(name, _)| p.meta.permissions.iter().any(|x| x == name))
        .map(|(name, says)| json!({"name": name, "says": says, "new": !granted.iter().any(|g| g == name)}))
        .collect();
    json!({
        "name": p.name, "about": p.meta.description, "author": t.author, "version": t.version, "link": t.link,
        "id": t.id, "picture": t.picture,
        "kind": if count("actions") + count("commands") + count("timers") == 0 { "overlay" } else { "template" },
        "actions": count("actions"), "commands": count("commands"), "timers": count("timers"),
        "settings": p.meta.variables.len(),
        "files": p.meta.files.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(),
        "pages": t.pages, "size": p.size,
        "permissions": permissions, "requires": t.requires,
        "programs": crate::edit::programs(&p.export),
        "installed": state,
        "plan": plan,
        "planLines": lines,
    })
}

/// Rename the group an export is about, everywhere it names it.
fn renamed(mut export: Obj, from: &str, to: &str) -> Obj {
    if from == to {
        return export;
    }
    for list in ["actions", "commands", "timers"] {
        for item in export["data"][list].as_array_mut().into_iter().flatten() {
            if item["group"].as_str() == Some(from) {
                item["group"] = to.into();
            }
        }
    }
    for key in ["groups", "groupVariables", "groupIcons"] {
        if let Some(map) = export["streamerz"].get_mut(key).and_then(Value::as_object_mut) {
            if let Some(v) = map.remove(from) {
                map.insert(to.into(), v);
            }
        }
    }
    export
}

/// Bring a package in: into the group it updates (kept under the name it has here) or a group of
/// its own name. The values set here stay; new settings start at their defaults. Gives the group
/// and the names of the sub-action types that won't run here.
#[cfg(test)]
pub fn install(c: &mut Config, p: &Package) -> Result<(String, Vec<&'static str>), String> {
    install_with(c, p, Options::default())
}

/// [`install`], choosing what an update may do.
pub fn install_with(c: &mut Config, p: &Package, options: Options) -> Result<(String, Vec<&'static str>), String> {
    let target = target(c, p);
    install_to(c, p, &target, false, options)
}

/// What installing `p` with `options` would do, changing nothing.
pub fn plan(c: &Config, p: &Package, options: Options) -> Result<Plan, String> {
    prepare(c, p, &target(c, p), false, options).map(|(_, plan)| plan)
}

/// Name an independent copy without claiming the original template's update ID.
pub fn copy_name(c: &Config, p: &Package) -> Result<String, String> {
    std::iter::once(p.name.clone())
        .chain((2..1000).map(|n| format!("{} {n}", p.name)))
        .find(|name| !groups::exists(c, name))
        .ok_or_else(|| "no free group name for the template copy".to_owned())
}

pub fn install_copy(c: &mut Config, p: &Package) -> Result<(String, Vec<&'static str>), String> {
    let group = copy_name(c, p)?;
    install_to(c, p, &group, true, Options::default())
}

/// Give incoming items fresh IDs and names whenever they collide with items belonging to another
/// group, so importing a package never silently overwrites unrelated actions, commands or timers.
fn isolate_conflicts(c: &Config, export: &mut Obj, group: &str) {
    use std::collections::{HashMap, HashSet};
    let (own_commands, own_timers) = groups::members(c, group);
    let own_commands: HashSet<&str> = own_commands.iter().map(String::as_str).collect();
    let own_timers: HashSet<&str> = own_timers.iter().map(String::as_str).collect();
    fn str_of<'a>(v: &'a Value, k: &str) -> &'a str {
        v.get(k).and_then(Value::as_str).unwrap_or("")
    }
    fn obj_str<'a>(o: &'a Obj, k: &str) -> &'a str {
        o.get(k).and_then(Value::as_str).unwrap_or("")
    }

    let mut ext_action_ids: HashSet<String> = c
        .actions
        .actions
        .iter()
        .filter(|a| a.group != group)
        .map(|a| a.id.clone())
        .collect();
    let mut ext_action_names: HashSet<String> = c
        .actions
        .actions
        .iter()
        .filter(|a| a.group != group)
        .map(|a| a.name.clone())
        .collect();
    let mut ext_command_ids: HashSet<String> = c
        .commands
        .iter()
        .filter(|o| obj_str(o, "group") != group && !own_commands.contains(obj_str(o, "id")))
        .map(|o| obj_str(o, "id").to_string())
        .collect();
    let mut ext_command_names: HashSet<String> = c
        .commands
        .iter()
        .filter(|o| obj_str(o, "group") != group && !own_commands.contains(obj_str(o, "id")))
        .map(|o| obj_str(o, "name").to_string())
        .collect();
    let mut ext_timer_ids: HashSet<String> = c
        .timers
        .iter()
        .filter(|o| obj_str(o, "group") != group && !own_timers.contains(obj_str(o, "id")))
        .map(|o| obj_str(o, "id").to_string())
        .collect();
    let mut ext_timer_names: HashSet<String> = c
        .timers
        .iter()
        .filter(|o| obj_str(o, "group") != group && !own_timers.contains(obj_str(o, "id")))
        .map(|o| obj_str(o, "name").to_string())
        .collect();

    let pick_name = |base: &str, taken: &mut HashSet<String>| -> String {
        let first = format!("{base} ({group})");
        if taken.insert(first.clone()) {
            return first;
        }
        for n in 2..1000 {
            let candidate = format!("{base} ({group} {n})");
            if taken.insert(candidate.clone()) {
                return candidate;
            }
        }
        let fallback = format!("{base} ({})", crate::engine::uuid());
        taken.insert(fallback.clone());
        fallback
    };

    let mut remap_list = |list: &str, taken_ids: &mut HashSet<String>, taken_names: &mut HashSet<String>| {
        let mut id_map = HashMap::new();
        if let Some(items) = export
            .get_mut("data")
            .and_then(|d| d.get_mut(list))
            .and_then(Value::as_array_mut)
        {
            for item in items {
                let id = str_of(item, "id").to_string();
                let name = str_of(item, "name").to_string();
                let Some(obj) = item.as_object_mut() else { continue };
                if !id.is_empty() && !taken_ids.insert(id.clone()) {
                    let fresh = crate::engine::uuid();
                    taken_ids.insert(fresh.clone());
                    obj.insert("id".into(), fresh.clone().into());
                    id_map.insert(id, fresh);
                }
                if !name.is_empty() && !taken_names.insert(name.clone()) {
                    let unique = pick_name(&name, taken_names);
                    obj.insert("name".into(), unique.into());
                }
            }
        }
        id_map
    };

    let cmd_map = remap_list("commands", &mut ext_command_ids, &mut ext_command_names);
    let timer_map = remap_list("timers", &mut ext_timer_ids, &mut ext_timer_names);
    let action_map = remap_list("actions", &mut ext_action_ids, &mut ext_action_names);

    if !cmd_map.is_empty() || !timer_map.is_empty() || !action_map.is_empty() {
        fn rewrite_subs(subs: &mut [Value], action_map: &HashMap<String, String>) {
            for sub in subs {
                if let Some(obj) = sub.as_object_mut() {
                    if let Some(old) = obj.get("actionId").and_then(Value::as_str) {
                        if let Some(new) = action_map.get(old) {
                            obj.insert("actionId".into(), new.clone().into());
                        }
                    }
                    if let Some(kids) = obj.get_mut("subActions").and_then(Value::as_array_mut) {
                        rewrite_subs(kids, action_map);
                    }
                }
            }
        }
        if let Some(actions) = export
            .get_mut("data")
            .and_then(|d| d.get_mut("actions"))
            .and_then(Value::as_array_mut)
        {
            for action in actions {
                if let Some(triggers) = action.get_mut("triggers").and_then(Value::as_array_mut) {
                    for tr in triggers {
                        if let Some(obj) = tr.as_object_mut() {
                            if let Some(old) = obj.get("commandId").and_then(Value::as_str) {
                                if let Some(new) = cmd_map.get(old) {
                                    obj.insert("commandId".into(), new.clone().into());
                                }
                            }
                            if let Some(old) = obj.get("timerId").and_then(Value::as_str) {
                                if let Some(new) = timer_map.get(old) {
                                    obj.insert("timerId".into(), new.clone().into());
                                }
                            }
                        }
                    }
                }
                if !action_map.is_empty() {
                    if let Some(subs) = action.get_mut("subActions").and_then(Value::as_array_mut) {
                        rewrite_subs(subs, &action_map);
                    }
                }
            }
        }
        if let Some(meta) = export
            .get_mut("streamerz")
            .and_then(|s| s.get_mut("groups"))
            .and_then(|g| g.get_mut(group))
            .and_then(Value::as_object_mut)
        {
            for (field, map) in [("commands", &cmd_map), ("timers", &timer_map)] {
                if !map.is_empty() {
                    if let Some(ids) = meta.get_mut(field).and_then(Value::as_array_mut) {
                        for id in ids {
                            if let Some(new) = id.as_str().and_then(|old| map.get(old)) {
                                *id = new.clone().into();
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Bring a package in under this group name, whatever it is called in the file.
pub fn install_as(c: &mut Config, p: &Package, group: &str) -> Result<(String, Vec<&'static str>), String> {
    install_to(c, p, group, false, Options::default())
}

fn install_to(
    c: &mut Config,
    p: &Package,
    group: &str,
    copy: bool,
    options: Options,
) -> Result<(String, Vec<&'static str>), String> {
    let (export, plan) = prepare(c, p, group, copy, options)?;
    if !plan.blocked.is_empty() {
        return Err(plan.blocked);
    }
    let group = plan.group.as_str();
    let unsupported = crate::edit::import(c, &export)?;
    record_origins(c, group, &export);
    // What comes with actions, commands or timers is a group of actions, connected to its overlay.
    let count = |k: &str| p.export["data"][k].as_array().map_or(0, Vec::len);
    if count("actions") + count("commands") + count("timers") > 0 && !groups::listed(c, group) {
        c.actions.groups.push(group.into());
    }
    Ok((group.to_owned(), unsupported))
}

/// The export to import into `group` and what it will do there, changing nothing. An update of the
/// same template keeps what was changed here (items, files, values), adds what is new turned off,
/// and is blocked when it would go back to an older version unless `options` allow it.
fn prepare(c: &Config, p: &Package, group: &str, copy: bool, options: Options) -> Result<(Obj, Plan), String> {
    let group = group.trim();
    if group.is_empty() {
        return Err("the group name cannot be empty".into());
    }
    let mut export = renamed(p.export.clone(), &p.name, group);
    let previous = groups::meta(c, group);
    let upgrade = !copy && !p.meta.template.id.is_empty() && previous.template.id == p.meta.template.id;
    let state = if copy {
        "copy"
    } else if upgrade {
        classify(&previous.template.version, &p.meta.template.version).name()
    } else if groups::exists(c, group) {
        "replaces"
    } else {
        "new"
    };
    let mut plan = Plan {
        state: state.into(),
        group: group.into(),
        have: if upgrade {
            previous.template.version.clone()
        } else {
            String::new()
        },
        version: p.meta.template.version.clone(),
        ..Plan::default()
    };
    if state == "downgrade" && !options.allow_downgrade {
        plan.blocked = crate::i18n::trf(
            "templates.plan.newer_here",
            &[("group", group), ("have", &plan.have), ("version", &plan.version)],
        );
    }
    if copy {
        export["streamerz"]["groups"][group]["template"]["id"] = crate::engine::uuid().into();
    } else if upgrade {
        // Import metadata will supply defaults. An exported value must never take the place of a
        // compatible value already here, including a translated reply.
        let stored = c.action_group_variables.get(group).and_then(Value::as_object);
        if let Some(stored) = stored {
            let mut incoming = export["streamerz"]["groupVariables"][group]
                .as_object()
                .cloned()
                .unwrap_or_default();
            incoming.retain(|key, _| {
                !stored.get(key).is_some_and(|value| {
                    p.meta
                        .variables
                        .iter()
                        .find(|def| def.name == *key)
                        .is_none_or(|def| def.accepts(value))
                })
            });
            if let Some(renames) = p.meta.template.migrations.get(&previous.template.version) {
                for (from, to) in renames {
                    let Some(def) = p.meta.variables.iter().find(|def| def.name == *to) else {
                        continue;
                    };
                    if let Some(value) = stored.get(from).filter(|value| def.accepts(value)) {
                        if !stored.get(to).is_some_and(|value| def.accepts(value)) {
                            incoming.insert(to.clone(), value.clone());
                        }
                    }
                }
            }
            export["streamerz"]["groupVariables"][group] = Value::Object(incoming);
        }
    }
    isolate_conflicts(c, &mut export, group);
    if upgrade {
        reconcile_items(c, &mut export, group, options, &mut plan);
    }
    reconcile_files(c, &mut export, group, upgrade.then_some(&previous), options, &mut plan);
    Ok((export, plan))
}

/// What an update may do besides the safe default (keep what was changed here, add new items turned
/// off, never go back to an older version).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Options {
    /// Install an older version over a newer one.
    pub allow_downgrade: bool,
    /// Put the template's own version over items and files changed here.
    pub replace_changed: bool,
    /// Leave what the update adds turned on, as the template has it.
    pub activate_new: bool,
}

impl Options {
    /// From a request or a form: `allowDowngrade`, `replaceChanged`, `activateNew`.
    pub fn from_request(v: Option<&Obj>) -> Self {
        let on = |k: &str| v.and_then(|v| v.get(k)).and_then(Value::as_bool) == Some(true);
        Self {
            allow_downgrade: on("allowDowngrade"),
            replace_changed: on("replaceChanged"),
            activate_new: on("activateNew"),
        }
    }
}

/// How the version offered compares with the one here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Same,
    Update,
    Downgrade,
}

impl Step {
    pub fn name(self) -> &'static str {
        match self {
            Step::Same => "same",
            Step::Update => "update",
            Step::Downgrade => "downgrade",
        }
    }
}

/// Compare numeric version parts, then prerelease identifiers. Build metadata has no effect.
pub fn classify(have: &str, offered: &str) -> Step {
    use std::cmp::Ordering;
    fn version(text: &str) -> (&str, Option<&str>) {
        let text = text.trim().trim_start_matches(['v', 'V']);
        let text = text.split_once('+').map_or(text, |(version, _)| version);
        text.split_once('-')
            .map_or((text, None), |(main, pre)| (main, Some(pre)))
    }
    fn identifier(a: &str, b: &str) -> Ordering {
        match (a.parse::<u64>(), b.parse::<u64>()) {
            (Ok(a), Ok(b)) => a.cmp(&b),
            (Ok(_), Err(_)) => Ordering::Less,
            (Err(_), Ok(_)) => Ordering::Greater,
            _ => a.cmp(b),
        }
    }
    let ((a, pre_a), (b, pre_b)) = (version(have), version(offered));
    let (a, b): (Vec<_>, Vec<_>) = (
        a.split('.').filter(|part| !part.is_empty()).collect(),
        b.split('.').filter(|part| !part.is_empty()).collect(),
    );
    let order = a
        .is_empty()
        .cmp(&b.is_empty())
        .reverse()
        .then_with(|| {
            (0..a.len().max(b.len()))
                .map(|i| identifier(a.get(i).copied().unwrap_or("0"), b.get(i).copied().unwrap_or("0")))
                .find(|order| *order != Ordering::Equal)
                .unwrap_or(Ordering::Equal)
        })
        .then_with(|| match (pre_a, pre_b) {
            (None, None) => Ordering::Equal,
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            (Some(a), Some(b)) => a
                .split('.')
                .zip(b.split('.'))
                .map(|(a, b)| identifier(a, b))
                .find(|order| *order != Ordering::Equal)
                .unwrap_or_else(|| a.split('.').count().cmp(&b.split('.').count())),
        });
    match order {
        Ordering::Equal => Step::Same,
        Ordering::Less => Step::Update,
        Ordering::Greater => Step::Downgrade,
    }
}

/// What an install or update does, item by item, by name. `blocked` says why it would not run.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    /// new, same, update, downgrade, replaces or copy.
    pub state: String,
    pub group: String,
    /// The version here (an update), and the one offered.
    pub have: String,
    pub version: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub blocked: String,
    /// The template's own version replaces them (nothing was changed here).
    pub updated: Vec<String>,
    /// Changed here: what was changed stays, and the new settings are wired in.
    pub merged: Vec<String>,
    /// Changed here, kept as they are.
    pub kept: Vec<String>,
    /// New (or missing here), added as the template has them.
    pub added: Vec<String>,
    /// New (or missing here), added turned off until someone turns them on.
    pub added_off: Vec<String>,
    /// Copies of the template's items (Duplicate), left as they are.
    pub copies: Vec<String>,
    pub files_updated: Vec<String>,
    /// Files changed here, kept.
    pub files_kept: Vec<String>,
    /// Files of this group the template doesn't have, kept.
    pub files_local: Vec<String>,
}

impl Plan {
    pub fn to_value(&self) -> Value {
        serde_json::to_value(self).unwrap_or_default()
    }

    /// The plan in sentences, for a dialog or a form.
    pub fn lines(&self) -> Vec<String> {
        use crate::i18n::trf;
        let mut out = Vec::new();
        if !self.blocked.is_empty() {
            out.push(self.blocked.clone());
        }
        for (key, list) in [
            ("templates.plan.updated", &self.updated),
            ("templates.plan.merged", &self.merged),
            ("templates.plan.kept", &self.kept),
            ("templates.plan.added", &self.added),
            ("templates.plan.added_off", &self.added_off),
            ("templates.plan.copies", &self.copies),
            ("templates.plan.files_updated", &self.files_updated),
            ("templates.plan.files_kept", &self.files_kept),
            ("templates.plan.files_local", &self.files_local),
        ] {
            if !list.is_empty() {
                out.push(trf(key, &[("list", &list.join(", "))]));
            }
        }
        out
    }
}

/// Where an action, command or timer came from: its [`fingerprint`] as a template last put it here.
/// One that no longer matches was changed here.
pub(crate) const ORIGIN: &str = "streamerzTemplateHash";

/// A short digest of some bytes, to tell whether they changed.
pub(crate) fn digest(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)[..12].iter().map(|b| format!("{b:02x}")).collect()
}

/// What an action, command or timer does, as a digest: without what is this computer's own (its
/// ids, name, whether it is on, its group, queue and counters, Streamerz's marks) so that turning it
/// off or renaming it is not a change to what it does.
pub(crate) fn fingerprint(item: &Value) -> String {
    fn clean(v: &Value, top: bool) -> Value {
        match v {
            Value::Object(m) => {
                let mut keys: Vec<&String> = m
                    .keys()
                    .filter(|k| {
                        let k = k.as_str();
                        k != "id"
                            && k != "parentId"
                            && !(top
                                && (["name", "enabled", "group", "queue", "counter", "collapsedGroups"].contains(&k)
                                    || k.starts_with("streamerz")))
                    })
                    .collect();
                keys.sort();
                Value::Object(keys.into_iter().map(|k| (k.clone(), clean(&m[k], false))).collect())
            }
            Value::Array(list) => Value::Array(list.iter().map(|x| clean(x, false)).collect()),
            _ => v.clone(),
        }
    }
    digest(&serde_json::to_vec(&clean(item, true)).unwrap_or_default())
}

/// The [`fingerprint`] of an action, as it is kept here (every field filled in).
pub(crate) fn action_fingerprint(a: &crate::model::Action) -> String {
    fingerprint(&serde_json::to_value(a).unwrap_or_default())
}

/// An incoming action's [`fingerprint`], read the way it will be kept.
fn incoming_fingerprint(list: &str, item: &Value) -> String {
    if list == "actions" {
        if let Ok(a) = serde_json::from_value::<crate::model::Action>(item.clone()) {
            return action_fingerprint(&a);
        }
    }
    fingerprint(item)
}

/// An update meets what is here, item by item (by id, in this group): what nothing changed here
/// takes the new version, keeping its name and whether it is on; what was changed here stays
/// (`kept`) unless `replace_changed`; what is new (or was deleted here) comes in turned off, unless
/// it only runs when called (an action without triggers) or `activate_new`.
fn reconcile_items(c: &Config, export: &mut Obj, group: &str, options: Options, plan: &mut Plan) {
    let (own_commands, own_timers) = groups::members(c, group);
    for list in ["actions", "commands", "timers"] {
        let Some(items) = export
            .get_mut("data")
            .and_then(|d| d.get_mut(list))
            .and_then(Value::as_array_mut)
        else {
            continue;
        };
        let mut keep = Vec::with_capacity(items.len());
        for mut item in items.drain(..) {
            let id = item["id"].as_str().unwrap_or_default().to_owned();
            let named = |o: &Obj| o.get("id").and_then(Value::as_str) == Some(id.as_str());
            let existing = match list {
                "actions" => c
                    .actions
                    .actions
                    .iter()
                    .find(|a| a.group == group && a.id == id)
                    .and_then(|a| serde_json::to_value(a).ok()),
                "commands" if own_commands.contains(&id) => {
                    c.commands.iter().find(|o| named(o)).cloned().map(Value::Object)
                }
                "timers" if own_timers.contains(&id) => c.timers.iter().find(|o| named(o)).cloned().map(Value::Object),
                _ => None,
            };
            let name = item["name"].as_str().unwrap_or_default().to_owned();
            if id.is_empty() || !item.is_object() {
                keep.push(item);
                continue;
            }
            match existing {
                Some(old) => {
                    let label = old["name"]
                        .as_str()
                        .filter(|n| !n.is_empty())
                        .unwrap_or(&name)
                        .to_owned();
                    let now = fingerprint(&old);
                    if now != incoming_fingerprint(list, &item) {
                        let untouched = old.get(ORIGIN).and_then(Value::as_str) == Some(now.as_str());
                        if !untouched && !options.replace_changed {
                            plan.kept.push(label);
                            continue;
                        }
                        plan.updated.push(label);
                    }
                    // What is set here stays: its name and whether it is on.
                    for key in ["name", "enabled"] {
                        if let Some(v) = old.get(key) {
                            item[key] = v.clone();
                        }
                    }
                    keep.push(item);
                }
                None => {
                    let runs_alone = list != "actions" || item["triggers"].as_array().is_some_and(|t| !t.is_empty());
                    if runs_alone && !options.activate_new && item["enabled"] != false {
                        item["enabled"] = false.into();
                        plan.added_off.push(name);
                    } else {
                        plan.added.push(name);
                    }
                    keep.push(item);
                }
            }
        }
        *items = keep;
    }
}

/// The files of an update: one changed here stays (`files_kept`) unless `replace_changed`, the
/// group's own files and their pages stay (one the template put here untouched and no longer has
/// goes), and every file written is recorded as the template put it. `previous` is the group's meta when this updates it.
fn reconcile_files(
    c: &Config,
    export: &mut Obj,
    group: &str,
    previous: Option<&Meta>,
    options: Options,
    plan: &mut Plan,
) {
    let Some(meta) = export
        .get_mut("streamerz")
        .and_then(|s| s.get_mut("groups"))
        .and_then(|g| g.get_mut(group))
        .and_then(Value::as_object_mut)
    else {
        return;
    };
    let mut record = serde_json::Map::new();
    let mut names = Vec::new();
    for f in meta
        .get_mut("files")
        .and_then(Value::as_array_mut)
        .into_iter()
        .flatten()
    {
        let name = f["name"].as_str().unwrap_or_default().to_owned();
        let Ok(bytes) = b64().decode(f["content"].as_str().unwrap_or_default()) else {
            continue;
        };
        names.push(name.clone());
        let new = digest(&bytes);
        if let Some(previous) = previous.filter(|m| m.files.iter().any(|x| x.name == name)) {
            if let Some(here) = groups::read_file(c, group, &name) {
                let recorded = previous.template.installed.get(&name);
                if here != bytes {
                    let digest = digest(&here);
                    let shipped =
                        crate::examples::prior_file_digest(&previous.template.id, &previous.template.version, &name);
                    let untouched = recorded.map(String::as_str).or(shipped) == Some(digest.as_str());
                    if !untouched && !options.replace_changed {
                        // Changed here: it stays on disk, with what was recorded of it.
                        f["content"] = "".into();
                        if let Some(recorded) = recorded {
                            record.insert(name.clone(), recorded.clone().into());
                        }
                        plan.files_kept.push(name);
                        continue;
                    }
                    plan.files_updated.push(name.clone());
                }
            }
        }
        record.insert(name, new.into());
    }
    if let Some(previous) = previous {
        let mut pages = meta
            .get("template")
            .and_then(|t| t["pages"].as_array())
            .cloned()
            .unwrap_or_default();
        let files = meta.entry("files").or_insert_with(|| json!([]));
        for local in previous.files.iter().filter(|f| !names.contains(&f.name)) {
            let recorded = previous.template.installed.get(&local.name);
            let here = groups::read_file(c, group, &local.name);
            if here.is_some_and(|here| recorded == Some(&digest(&here))) {
                // The template's own, as it put it: the new version dropped it.
                continue;
            }
            if let Some(files) = files.as_array_mut() {
                files.push(json!({"name": local.name}));
            }
            if let Some(recorded) = recorded {
                record.insert(local.name.clone(), recorded.clone().into());
            }
            for page in previous.template.pages.iter().filter(|p| p.file == local.name) {
                if !pages.iter().any(|p| p["file"] == page.file.as_str()) {
                    pages.push(serde_json::to_value(page).unwrap_or_default());
                }
            }
            plan.files_local.push(local.name.clone());
        }
        let template = meta.entry("template").or_insert_with(|| json!({}));
        if !template.is_object() {
            *template = json!({});
        }
        if !pages.is_empty() {
            template["pages"] = pages.into();
        }
    }
    if !record.is_empty() {
        let template = meta.entry("template").or_insert_with(|| json!({}));
        if !template.is_object() {
            *template = json!({});
        }
        template["installed"] = Value::Object(record);
    }
}

/// Mark every action, command and timer an import brought into `group` with its [`ORIGIN`].
fn record_origins(c: &mut Config, group: &str, export: &Obj) {
    let ids = |list: &str| -> std::collections::HashSet<String> {
        export["data"][list]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|i| i["id"].as_str().map(str::to_owned))
            .collect()
    };
    let actions = ids("actions");
    for a in c
        .actions
        .actions
        .iter_mut()
        .filter(|a| a.group == group && actions.contains(&a.id))
    {
        let origin = action_fingerprint(a);
        a.rest.insert(ORIGIN.into(), origin.into());
    }
    for (list, items) in [("commands", &mut c.commands), ("timers", &mut c.timers)] {
        let wanted = ids(list);
        for o in items.iter_mut() {
            if o.get("id")
                .and_then(Value::as_str)
                .is_some_and(|id| wanted.contains(id))
            {
                let origin = fingerprint(&Value::Object(o.clone()));
                o.insert(ORIGIN.into(), origin.into());
            }
        }
    }
}

/// The links of a page to other files of its group: what `src=`, `href=` and `url()` name, without
/// the ones that leave the group (a web address, a `data:` picture, a `#` anchor).
fn links(html: &str) -> Vec<String> {
    let mut out = Vec::new();
    for (open, close) in [
        ("src=\"", '"'),
        ("href=\"", '"'),
        ("src='", '\''),
        ("href='", '\''),
        ("url(", ')'),
    ] {
        for (at, _) in html.match_indices(open) {
            let rest = &html[at + open.len()..];
            let Some(end) = rest.find(close) else { continue };
            let link = rest[..end].trim().trim_matches(['"', '\'']);
            let link = link.split(['?', '#']).next().unwrap_or("");
            let outside = link.contains("://")
                || link.starts_with("//")
                || link.starts_with('/')
                || link.contains(['{', '$', '+', ' '])
                || ["data:", "mailto:", "javascript:", "blob:", "about:"]
                    .iter()
                    .any(|p| link.starts_with(p));
            if !link.is_empty() && !outside {
                out.push(link.to_string());
            }
        }
    }
    out
}

/// `link`, as a page in `folder` names it, as a file name of the group. None: it leaves the group.
fn resolve(folder: &str, link: &str) -> Option<String> {
    let mut parts: Vec<&str> = folder.split('/').filter(|p| !p.is_empty()).collect();
    for part in link.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            p => parts.push(p),
        }
    }
    Some(parts.join("/"))
}

/// What the person sharing a group should look at first, as sentences. Empty: nothing found.
pub fn checks(c: &Config, group: &str) -> Vec<String> {
    use crate::i18n::trf;
    let meta = groups::meta(c, group);
    let mut out = Vec::new();
    let t = &meta.template;
    if t.version.is_empty() {
        out.push(trf("templates.check.version", &[]));
    }
    if t.author.is_empty() {
        out.push(trf("templates.check.author", &[]));
    }
    if meta.description.trim().is_empty() {
        out.push(trf("templates.check.about", &[]));
    }
    let is_page = |name: &str| name.to_ascii_lowercase().ends_with(".html");
    for f in meta.files.iter().filter(|f| is_page(&f.name)) {
        if !t.pages.iter().any(|p| p.file == f.name) {
            out.push(trf("templates.check.unlisted", &[("file", &f.name)]));
        }
    }
    // What the pages call, against what the group lets them.
    let uses = [
        ("chat.read", "streamerz.chat("),
        ("alerts.read", "streamerz.alerts("),
        ("chat.send", "streamerz.say("),
        ("actions.run", "streamerz.run("),
        ("values.write", "streamerz.set("),
    ];
    let mut used = std::collections::HashSet::new();
    let secrets = [
        "oauth:",
        "client_secret",
        "access_token",
        "refresh_token",
        "Bearer ",
        "password=",
    ];
    for f in &meta.files {
        let lower = f.name.to_ascii_lowercase();
        if ![".html", ".htm", ".js", ".mjs", ".css", ".json", ".txt", ".md", ".svg"]
            .iter()
            .any(|e| lower.ends_with(e))
        {
            continue;
        }
        let Some(text) = groups::read_file(c, group, &f.name).and_then(|b| String::from_utf8(b).ok()) else {
            continue;
        };
        // A call in a comment (the starter page lists what to try) is not a call.
        let code: String = text
            .lines()
            .filter(|l| !l.trim_start().starts_with("//"))
            .collect::<Vec<_>>()
            .join("\n");
        for (permission, call) in uses {
            if code.contains(call) {
                used.insert(permission);
            }
        }
        if let Some(word) = secrets.iter().find(|s| text.contains(**s)) {
            out.push(trf(
                "templates.check.secret",
                &[("file", &f.name), ("word", word.trim())],
            ));
        }
        if is_page(&f.name) || lower.ends_with(".css") {
            let folder = f.name.rsplit_once('/').map_or("", |x| x.0);
            let mut missing: Vec<String> = links(&text)
                .into_iter()
                .filter(|l| resolve(folder, l).is_none_or(|name| !meta.files.iter().any(|f| f.name == name)))
                .collect();
            missing.sort();
            missing.dedup();
            for link in missing {
                out.push(trf("templates.check.missing", &[("file", &f.name), ("link", &link)]));
            }
        }
    }
    for (permission, _) in uses {
        let granted = meta.permissions.iter().any(|p| p == permission);
        if used.contains(permission) && !granted {
            out.push(trf("templates.check.needs", &[("permission", permission)]));
        } else if granted && !used.contains(permission) {
            out.push(trf("templates.check.unused", &[("permission", permission)]));
        }
    }
    let export = crate::edit::export_group(c, group, [group, "", "", ""]);
    for program in crate::edit::programs(&export) {
        out.push(trf("templates.check.program", &[("program", &program)]));
    }
    out
}

/// The bytes of the template file a request names: `path` (a file here), `content` (base64) or
/// `url` (a web address).
async fn source(req: &Value) -> Result<Vec<u8>, String> {
    let text = |k: &str| req.get(k).and_then(Value::as_str).filter(|s| !s.is_empty());
    if let Some(path) = text("path") {
        return std::fs::read(path).map_err(|e| format!("cannot read {path}: {e}"));
    }
    if let Some(content) = text("content") {
        return b64().decode(content).map_err(|_| "content is not base64".into());
    }
    match text("url") {
        Some(url) => download(url).await,
        None => Err("give the file as path, content (base64) or url".into()),
    }
}

/// The template requests, for a page, an assistant or a script:
///
/// | Request | Does |
/// |---|---|
/// | `StreamerzTemplateCheck` `{group}` | what to look at before sharing the group: `{checks}` |
/// | `StreamerzTemplateExport` `{group, path?, values?}` | packs the group into a `.streamerz` file at `path` (or gives it as base64 `content`), with `{size, checks}` |
/// | `StreamerzTemplateInspect` `{path \| content \| url, ...options}` | what a file holds and what importing it would do (`template.plan`), changing nothing: `{template}` |
/// | `StreamerzTemplateImport` `{path \| content \| url, allowPrograms?, ...options}` | installs it: `{group, unsupported, template}` |
///
/// The options of an update ([`Options`]): `allowDowngrade` (install an older version over a newer
/// one), `replaceChanged` (the template's version over items and files changed here), `activateNew`
/// (what it adds stays on).
pub(crate) async fn request(e: &std::rc::Rc<crate::engine::Engine>, req: &Value) -> Result<Value, String> {
    let text = |k: &str| req.get(k).and_then(Value::as_str).unwrap_or("");
    let group = text("group");
    let known = || {
        if groups::exists(&e.config(), group) {
            Ok(())
        } else {
            Err(format!("no group named {group}"))
        }
    };
    match text("request") {
        "StreamerzTemplateCheck" => {
            known()?;
            Ok(json!({"checks": checks(&e.config(), group)}))
        }
        "StreamerzTemplateExport" => {
            known()?;
            let mut result = Ok(());
            e.change(|c| result = ensure_id(c, group));
            result?;
            let c = e.config();
            let file = pack(&c, group, req["values"].as_bool().unwrap_or(false))?;
            let mut out = json!({"size": file.len(), "checks": checks(&c, group)});
            if text("path").is_empty() {
                out["content"] = b64().encode(&file).into();
            } else {
                let path = export_path(text("path"));
                crate::fileio::write_atomic(&path, &file)
                    .map_err(|err| format!("cannot write {}: {err}", path.display()))?;
                out["path"] = path.to_string_lossy().into_owned().into();
            }
            Ok(out)
        }
        "StreamerzTemplateInspect" => {
            let p = open(&source(req).await?)?;
            Ok(json!({"template": describe_with(&e.config(), &p, Options::from_request(req.as_object()))}))
        }
        "StreamerzTemplateImport" => {
            let p = open(&source(req).await?)?;
            let options = Options::from_request(req.as_object());
            let about = describe_with(&e.config(), &p, options);
            if about["programs"].as_array().is_some_and(|a| !a.is_empty()) && req["allowPrograms"] != true {
                return Err("The template runs programs; confirm them before setting allowPrograms".into());
            }
            let mut result = Err("not imported".to_string());
            e.change(|c| {
                result = if req["keepBoth"] == true {
                    install_copy(c, &p)
                } else {
                    install_with(c, &p, options)
                }
            });
            let (group, unsupported) = result?;
            Ok(json!({"group": group, "unsupported": unsupported, "template": about}))
        }
        _ => Err("unknown template request".into()),
    }
}

/// Whether `url` is an allowed template download address: `https://` or loopback `http://`.
fn allowed_download_url(url: &str) -> bool {
    if let Some(rest) = url.strip_prefix("https://") {
        let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
        return !authority.is_empty() && !authority.contains('@');
    }
    let Some(rest) = url.strip_prefix("http://") else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.contains('@') {
        return false;
    }
    let host = if let Some(bracketed) = authority.strip_prefix('[') {
        let Some((ipv6, after)) = bracketed.split_once(']') else {
            return false;
        };
        if !after.is_empty() && !after.starts_with(':') {
            return false;
        }
        ipv6
    } else {
        authority.split(':').next().unwrap_or("")
    };
    matches!(host, "127.0.0.1" | "localhost" | "::1")
}

/// A template file from a web address, whole. Only `https` (and `http` on this computer).
pub async fn download(url: &str) -> Result<Vec<u8>, String> {
    if !allowed_download_url(url) {
        return Err("a template is downloaded from an https address".into());
    }
    let answer = crate::http::request("GET", url, &[], &[]).await?;
    if answer.status != 200 {
        return Err(format!("the address answered {}", answer.status));
    }
    Ok(answer.body)
}

#[cfg(test)]
mod tests {
    #[test]
    fn an_export_ends_in_the_template_extension() {
        let p = |f: &str| super::export_path(f).to_string_lossy().into_owned();
        assert_eq!(p("a/wheel"), "a/wheel.streamerz");
        assert_eq!(p("a/wheel.streamerz"), "a/wheel.streamerz");
        assert_eq!(p("a/wheel.zip"), "a/wheel.zip.streamerz");
    }

    use super::*;
    use crate::groups::{text_file, Def, Kind, Page, Template};

    type Files = Vec<(String, Vec<u8>)>;

    fn wheel() -> Config {
        let mut c = Config::default();
        let mut a = crate::edit::new_action("Spin", "Wheel");
        a.sub_actions.push(crate::edit::new_sub(1020));
        c.actions.actions.push(a);
        let page = r#"<link rel=stylesheet href="css/look.css"><img src="img/wheel.png"><img src="https://x.example/a.png">
            <script>streamerz.run("Spin"); streamerz.alerts(a => a);</script>"#;
        let meta = Meta {
            description: "A wheel".into(),
            variables: vec![Def {
                name: "slices".into(),
                label: "Slices".into(),
                kind: Kind::Integer,
                default: json!(8),
                ..Default::default()
            }],
            files: vec![
                text_file("wheel.html", page),
                text_file("css/look.css", "body{background:url(../img/wheel.png)}"),
                text_file("img/wheel.png", "PNG"),
            ],
            permissions: vec!["actions.run".into(), "alerts.read".into()],
            template: Template {
                version: "1.0.0".into(),
                author: "ana".into(),
                pages: vec![Page {
                    file: "wheel.html".into(),
                    title: "Wheel".into(),
                    width: 800,
                    height: 800,
                    dock: false,
                }],
                requires: vec!["twitch".into()],
                ..Default::default()
            },
            ..Default::default()
        };
        groups::set_meta(&mut c, "Wheel", meta).unwrap();
        let mut v = groups::values(&c, "Wheel");
        v.insert("slices".into(), json!(12));
        groups::set_values(&mut c, "Wheel", v).unwrap();
        ensure_id(&mut c, "Wheel").unwrap();
        c
    }

    #[test]
    fn a_group_packs_into_a_file_that_installs_elsewhere() {
        let c = wheel();
        assert!(checks(&c, "Wheel").is_empty(), "{:?}", checks(&c, "Wheel"));
        let file = pack(&c, "Wheel", false).unwrap();
        let names: Vec<String> = crate::zip::read(&file, LIMIT)
            .unwrap()
            .into_iter()
            .map(|f| f.0)
            .collect();
        assert_eq!(
            names,
            [
                "template.json",
                "actions.json",
                "files/wheel.html",
                "files/css/look.css",
                "files/img/wheel.png"
            ]
        );
        let p = open(&file).unwrap();
        assert_eq!(
            (p.name.as_str(), p.size),
            ("Wheel", groups::meta(&c, "Wheel").files.iter().map(|f| f.size).sum())
        );
        let mut d = Config::default();
        let about = describe(&d, &p);
        assert_eq!(about["installed"]["state"], "new");
        assert_eq!(
            (about["kind"].as_str(), about["actions"].as_u64()),
            (Some("template"), Some(1))
        );
        assert_eq!(
            about["permissions"][0],
            json!({"name": "alerts.read", "says": "See follows, subscriptions, gifts, donations and raids", "new": true})
        );
        assert_eq!(about["requires"], json!(["twitch"]));
        assert_eq!(about["pages"][0]["width"], 800);
        let (group, unsupported) = install(&mut d, &p).unwrap();
        assert!(group == "Wheel" && unsupported.is_empty());
        let mut installed = groups::meta_with_files(&d, "Wheel");
        assert_eq!(
            installed.template.installed.len(),
            3,
            "every file is recorded as it came"
        );
        installed.template.installed.clear();
        assert_eq!(installed, groups::meta_with_files(&c, "Wheel"));
        assert!(d.actions.actions[0].rest.contains_key(ORIGIN));
        assert_eq!(
            groups::read_file(&d, "Wheel", "css/look.css").unwrap(),
            b"body{background:url(../img/wheel.png)}"
        );
        assert_eq!(d.actions.actions[0].name, "Spin");
        // The sharer's own values stay behind unless asked for.
        assert_eq!(groups::values(&d, "Wheel")["slices"], 8);
        let mut with = Config::default();
        install(&mut with, &open(&pack(&c, "Wheel", true).unwrap()).unwrap()).unwrap();
        assert_eq!(groups::values(&with, "Wheel")["slices"], 12);
        for config in [c, d, with] {
            let mut config = config;
            groups::remove(&mut config, "Wheel");
        }
    }

    #[test]
    fn a_newer_file_updates_the_group_it_came_from_and_keeps_what_was_set() {
        let mut maker = wheel();
        let mut user = Config::default();
        install(&mut user, &open(&pack(&maker, "Wheel", false).unwrap()).unwrap()).unwrap();
        // The user renames the group and sets a value; the maker ships version 2 with a new setting.
        assert!(groups::rename(&mut user, "Wheel", "My wheel"));
        let mut v = groups::values(&user, "My wheel");
        v.insert("slices".into(), json!(5));
        v.insert("oldReply".into(), json!("Pedido aprovado!"));
        groups::set_values(&mut user, "My wheel", v).unwrap();
        let mut m = groups::meta(&maker, "Wheel");
        m.template.version = "2.0.0".into();
        m.template
            .migrations
            .insert("1.0.0".into(), [("oldReply".into(), "reply".into())].into());
        m.variables.push(Def {
            name: "reply".into(),
            label: "Reply".into(),
            kind: Kind::Text,
            default: json!("Request approved!"),
            ..Default::default()
        });
        m.permissions.push("chat.send".into());
        m.variables.push(Def {
            name: "sound".into(),
            label: "Sound".into(),
            kind: Kind::Boolean,
            default: json!(true),
            ..Default::default()
        });
        m.files.retain(|f| f.name != "img/wheel.png");
        m.files.push(text_file("wheel.html", "<p>v2</p>"));
        m.files.remove(0);
        m.template.pages[0].file = "wheel.html".into();
        groups::set_meta(&mut maker, "Wheel", m).unwrap();
        let mut values = groups::values(&maker, "Wheel");
        values.insert("slices".into(), json!(9));
        values.insert("reply".into(), json!("Author example"));
        groups::set_values(&mut maker, "Wheel", values).unwrap();
        let p = open(&pack(&maker, "Wheel", true).unwrap()).unwrap();
        let about = describe(&user, &p);
        assert_eq!(
            about["installed"],
            json!({"state": "update", "group": "My wheel", "version": "1.0.0"})
        );
        let new: Vec<&str> = about["permissions"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|p| p["new"] == true)
            .filter_map(|p| p["name"].as_str())
            .collect();
        assert_eq!(new, ["chat.send"], "only what it did not have before is new");
        let (group, _) = install(&mut user, &p).unwrap();
        assert_eq!(group, "My wheel");
        assert!(!groups::exists(&user, "Wheel"), "no second group appears");
        let v = groups::values(&user, "My wheel");
        assert_eq!((v["slices"].clone(), v["sound"].clone()), (json!(5), json!(true)));
        assert_eq!(v["reply"], "Pedido aprovado!");
        install(&mut user, &p).unwrap();
        assert_eq!(groups::values(&user, "My wheel")["reply"], "Pedido aprovado!");
        assert_eq!(
            groups::read_file(&user, "My wheel", "wheel.html").unwrap(),
            b"<p>v2</p>"
        );
        assert_eq!(
            groups::read_file(&user, "My wheel", "img/wheel.png"),
            None,
            "a file it dropped is gone"
        );
        assert_eq!(user.actions.actions.len(), 1);
        assert_eq!(user.actions.actions[0].group, "My wheel");
        assert_eq!(describe(&user, &p)["installed"]["state"], "same");
        let (new, _) = install_copy(&mut user, &p).unwrap();
        assert_eq!(new, "Wheel");
        assert_ne!(groups::meta(&user, &new).template.id, p.meta.template.id);
        assert_eq!(target(&user, &p), "My wheel");
        assert_eq!(groups::values(&user, &new)["reply"], "Author example");
        groups::remove(&mut user, &new);
        // A group of the same name that isn't this template is said to be replaced.
        let mut other = Config::default();
        groups::create(&mut other, "Wheel");
        assert_eq!(
            describe(&other, &p)["installed"],
            json!({"state": "replaces", "group": "Wheel"})
        );
        groups::remove(&mut maker, "Wheel");
        groups::remove(&mut user, "My wheel");
    }

    #[test]
    fn an_update_keeps_what_was_changed_here_and_adds_new_items_turned_off() {
        let mut maker = wheel();
        let mut b = crate::edit::new_action("Reset", "Wheel");
        b.sub_actions.push(crate::edit::new_sub(1020));
        maker.actions.actions.push(b);
        let v1 = pack(&maker, "Wheel", false).unwrap();
        let mut user = Config::default();
        install(&mut user, &open(&v1).unwrap()).unwrap();
        // Here: Spin gets a step of the user's own and is renamed, Reset is turned off, the page is
        // changed, and a file of the user's own is added.
        let spin = user.actions.actions.iter_mut().find(|a| a.name == "Spin").unwrap();
        spin.name = "Girar".into();
        spin.sub_actions.push(crate::edit::new_sub(1));
        user.actions
            .actions
            .iter_mut()
            .find(|a| a.name == "Reset")
            .unwrap()
            .enabled = false;
        let mut m = groups::meta(&user, "Wheel");
        m.files.push(text_file("wheel.html", "<p>mine</p>"));
        m.files.remove(0);
        m.files.push(text_file("notes.txt", "my notes"));
        groups::set_meta(&mut user, "Wheel", m).unwrap();

        // Version 2 changes both actions and the page, and adds a command and the look.
        let v2 = &mut maker;
        for a in &mut v2.actions.actions {
            a.sub_actions.push(crate::edit::new_sub(2));
        }
        let mut cmd = Obj::new();
        cmd.insert("id".into(), crate::engine::uuid().into());
        cmd.insert("name".into(), "!spin".into());
        cmd.insert("enabled".into(), true.into());
        cmd.insert("group".into(), "Wheel".into());
        cmd.insert("command".into(), "!spin".into());
        v2.commands.push(cmd);
        let mut m = groups::meta(v2, "Wheel");
        m.template.version = "2.0.0".into();
        m.files.retain(|f| f.name != "wheel.html" && f.name != "css/look.css");
        m.files.push(text_file("wheel.html", "<p>v2</p>"));
        m.files.push(text_file("css/look.css", "body{color:red}"));
        groups::set_meta(v2, "Wheel", m).unwrap();
        let p = open(&pack(v2, "Wheel", false).unwrap()).unwrap();

        // The plan says it all before anything changes.
        let before = user.actions.actions.clone();
        let plan = plan(&user, &p, Options::default()).unwrap();
        assert_eq!(user.actions.actions, before);
        assert_eq!(plan.state, "update");
        assert_eq!(plan.kept, ["Girar"]);
        assert_eq!(plan.updated, ["Reset"]);
        assert_eq!(plan.added_off, ["!spin"]);
        assert_eq!(plan.files_kept, ["wheel.html"]);
        assert_eq!(plan.files_updated, ["css/look.css"]);
        assert_eq!(plan.files_local, ["notes.txt"]);
        assert!(!plan.lines().is_empty());

        install(&mut user, &p).unwrap();
        let spin = user.actions.actions.iter().find(|a| a.name == "Girar").unwrap();
        assert_eq!(spin.sub_actions.len(), 2, "the user's own step stays");
        assert_eq!(spin.sub_actions[1]["type"], 1);
        let reset = user.actions.actions.iter().find(|a| a.name == "Reset").unwrap();
        assert_eq!(reset.sub_actions.len(), 2, "untouched: it gets the new steps");
        assert!(!reset.enabled, "and stays off");
        let added = user.commands.iter().find(|c| c["name"] == "!spin").unwrap();
        assert_eq!(added["enabled"], false, "what is new waits to be turned on");
        assert_eq!(groups::read_file(&user, "Wheel", "wheel.html").unwrap(), b"<p>mine</p>");
        assert_eq!(
            groups::read_file(&user, "Wheel", "css/look.css").unwrap(),
            b"body{color:red}"
        );
        assert_eq!(groups::read_file(&user, "Wheel", "notes.txt").unwrap(), b"my notes");
        assert_eq!(groups::meta(&user, "Wheel").template.version, "2.0.0");

        // Recovery: the template's own version over what was changed, on request.
        let replace = Options {
            replace_changed: true,
            ..Default::default()
        };
        install_with(&mut user, &p, replace).unwrap();
        let spin = user.actions.actions.iter().find(|a| a.name == "Girar").unwrap();
        assert_eq!(spin.sub_actions.len(), 2);
        assert_eq!(
            spin.sub_actions[1]["type"], 2,
            "the template's steps, under the user's name"
        );
        assert_eq!(groups::read_file(&user, "Wheel", "wheel.html").unwrap(), b"<p>v2</p>");
        assert_eq!(groups::read_file(&user, "Wheel", "notes.txt").unwrap(), b"my notes");

        // A deleted item comes back off on the same version; a turned-off one is never turned on.
        user.commands.retain(|c| c["name"] != "!spin");
        let plan = super::plan(&user, &p, Options::default()).unwrap();
        assert_eq!(
            (plan.state.as_str(), plan.added_off.clone()),
            ("same", vec!["!spin".to_owned()])
        );
        install(&mut user, &p).unwrap();
        assert_eq!(
            user.commands.iter().find(|c| c["name"] == "!spin").unwrap()["enabled"],
            false
        );
        assert!(!user.actions.actions.iter().find(|a| a.name == "Reset").unwrap().enabled);

        // Version 1 over version 2 is refused unless asked for.
        let old = open(&v1).unwrap();
        assert_eq!(describe(&user, &old)["installed"]["state"], "downgrade");
        assert!(!plan_blocked(&user, &old).is_empty());
        let err = install(&mut user, &old).unwrap_err();
        assert!(err.contains("2.0.0"), "{err}");
        assert_eq!(groups::meta(&user, "Wheel").template.version, "2.0.0");
        let back = Options {
            allow_downgrade: true,
            ..Default::default()
        };
        install_with(&mut user, &old, back).unwrap();
        assert_eq!(groups::meta(&user, "Wheel").template.version, "1.0.0");
        groups::remove(&mut maker, "Wheel");
        groups::remove(&mut user, "Wheel");
    }

    fn plan_blocked(c: &Config, p: &Package) -> String {
        plan(c, p, Options::default()).unwrap().blocked
    }

    #[test]
    fn versions_compare_part_by_part() {
        assert_eq!(classify("1.9.2", "1.10.0"), Step::Update);
        assert_eq!(classify("2.0", "2.0.0"), Step::Same);
        assert_eq!(classify("v3.0.0", "2.9.9"), Step::Downgrade);
        assert_eq!(classify("", "1.0.0"), Step::Update);
        assert_eq!(classify("2.0.0-beta.2", "2.0.0"), Step::Update);
        assert_eq!(classify("2.0.0-beta.10", "2.0.0-beta.2"), Step::Downgrade);
        assert_eq!(classify("2.0.0+first", "2.0.0+second"), Step::Same);
    }

    #[test]
    fn an_overlay_alone_is_a_package_too() {
        let mut c = Config::default();
        install(&mut c, &crate::examples::package("viewers").unwrap()).unwrap();
        assert!(
            groups::names(&c).is_empty(),
            "an overlay alone makes no group of actions"
        );
        let p = open(&pack(&c, "Viewer counter", false).unwrap()).unwrap();
        let about = describe(&Config::default(), &p);
        assert_eq!(
            (about["kind"].as_str(), about["actions"].as_u64()),
            (Some("overlay"), Some(0))
        );
        assert_eq!(about["files"], json!(["index.html"]));
        groups::remove(&mut c, "Viewer counter");
    }

    #[test]
    fn bad_files_are_refused_whole() {
        let c = wheel();
        let good = crate::zip::read(&pack(&c, "Wheel", false).unwrap(), LIMIT).unwrap();
        let with = |change: &dyn Fn(&mut Files)| {
            let mut files = good.clone();
            change(&mut files);
            open(&crate::zip::write(&files).unwrap()).unwrap_err()
        };
        assert!(open(b"just text").unwrap_err().contains("not a template file"));
        assert!(with(&|f| f.retain(|x| x.0 != "template.json")).contains("not a template file"));
        assert!(with(&|f| f.retain(|x| x.0 != "files/img/wheel.png")).contains("img/wheel.png is missing"));
        let edit = |f: &mut Files, change: &dyn Fn(&mut Value)| {
            let mut v: Value = serde_json::from_slice(&f[0].1).unwrap();
            change(&mut v);
            f[0].1 = v.to_string().into_bytes();
        };
        assert!(with(&|f| edit(f, &|v| v["format"] = 99.into())).contains("newer Streamerz"));
        assert!(with(&|f| edit(f, &|v| v["name"] = "".into())).contains("no name"));
        assert!(
            with(&|f| edit(f, &|v| v["meta"]["permissions"] = json!(["everything"]))).contains("unknown permission")
        );
        assert!(with(&|f| edit(f, &|v| v["meta"]["files"][0]["name"] = "../../x.html".into())).contains("missing"));
        assert!(with(&|f| f[1].1 = b"[".to_vec()).contains("actions.json"));
        // What the export names besides this group is dropped: a file can't write into another group.
        let mut files = good.clone();
        let mut x: Value = serde_json::from_slice(&files[1].1).unwrap();
        x["data"]["actions"][0]["group"] = "Someone else's".into();
        x["streamerz"]["groupVariables"] = json!({"Someone else's": {"a": 1}});
        files[1].1 = x.to_string().into_bytes();
        let p = open(&crate::zip::write(&files).unwrap()).unwrap();
        assert_eq!(p.export["data"]["actions"][0]["group"], "Wheel");
        assert_eq!(p.export["streamerz"]["groupVariables"], json!({}));
        let mut c = c;
        groups::remove(&mut c, "Wheel");
    }

    #[test]
    fn the_checks_say_what_to_fix_before_sharing() {
        let mut c = wheel();
        let mut m = groups::meta(&c, "Wheel");
        m.template.version.clear();
        m.template.pages.clear();
        m.permissions = vec!["chat.send".into()];
        m.files.retain(|f| f.name != "img/wheel.png");
        m.files.push(text_file("notes.txt", "token oauth:abcdef"));
        groups::set_meta(&mut c, "Wheel", m).unwrap();
        c.actions.actions[0].sub_actions =
            vec![serde_json::from_value(json!({"type": 6, "command": "calc.exe"})).unwrap()].into();
        let found = checks(&c, "Wheel").join("\n");
        for part in [
            "version",
            "wheel.html is not listed",
            "wheel.html links img/wheel.png",
            "css/look.css links ../img/wheel.png",
            "notes.txt",
            "actions.run",
            "alerts.read",
            "chat.send",
            "calc.exe",
        ] {
            assert!(found.contains(part), "{part} in:\n{found}");
        }
        assert!(!found.contains("x.example"), "a web address is not a file of the group");
        // The starter page only mentions calls in comments: nothing to ask for, nothing to report.
        let mut fresh = Config::default();
        let group = crate::core::overlays::new_overlay(&mut fresh, "Fresh", false).unwrap();
        let found = checks(&fresh, &group).join("\n");
        assert!(!found.contains("chat.") && !found.contains("actions.run"), "{found}");
        groups::remove(&mut fresh, &group);
        groups::remove(&mut c, "Wheel");
    }

    #[test]
    fn the_requests_export_inspect_and_import_a_file() {
        use crate::engine::tests::{engine, run};
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let path = std::env::temp_dir().join(format!("streamerz-template-{}", std::process::id()));
        run(async {
            let e = engine(json!({"actions": []}));
            e.change(|c| *c = wheel());
            let id_before = groups::meta(&e.config(), "Wheel").template.id;
            let ask = async |req: Value| request(&e, &req).await;
            let out = ask(json!({"request": "StreamerzTemplateExport", "group": "Wheel", "path": path}))
                .await
                .unwrap();
            let file = out["path"].as_str().unwrap().to_string();
            assert!(file.ends_with(".streamerz") && out["checks"] == json!([]), "{out}");
            assert_eq!(std::fs::metadata(&file).unwrap().len(), out["size"].as_u64().unwrap());
            assert!(ask(json!({"request": "StreamerzTemplateExport", "group": "Nope"}))
                .await
                .is_err());
            let content = ask(json!({"request": "StreamerzTemplateExport", "group": "Wheel"}))
                .await
                .unwrap();
            assert_eq!(
                b64().decode(content["content"].as_str().unwrap()).unwrap(),
                std::fs::read(&file).unwrap()
            );
            // The same installation sees its own file as the template it already has.
            let seen = ask(json!({"request": "StreamerzTemplateInspect", "path": file}))
                .await
                .unwrap();
            assert_eq!(seen["template"]["installed"]["state"], "same");
            assert_eq!(seen["template"]["id"], id_before.as_str());
            // A program inside has to be confirmed.
            e.change(|c| {
                c.actions.actions[0].sub_actions =
                    vec![serde_json::from_value(json!({"type": 6, "command": "calc.exe"})).unwrap()].into()
            });
            let risky = ask(json!({"request": "StreamerzTemplateExport", "group": "Wheel"}))
                .await
                .unwrap();
            let risky = risky["content"].as_str().unwrap();
            e.change(|c| groups::remove(c, "Wheel"));
            let refused = ask(json!({"request": "StreamerzTemplateImport", "content": risky})).await;
            assert!(refused.unwrap_err().contains("allowPrograms") && !groups::exists(&e.config(), "Wheel"));
            let done = ask(json!({"request": "StreamerzTemplateImport", "content": risky, "allowPrograms": true}))
                .await
                .unwrap();
            assert_eq!(
                (done["group"].as_str(), done["template"]["installed"]["state"].as_str()),
                (Some("Wheel"), Some("new"))
            );
            assert_eq!(
                groups::read_file(&e.config(), "Wheel", "img/wheel.png").unwrap(),
                b"PNG"
            );
            assert!(ask(json!({"request": "StreamerzTemplateImport"})).await.is_err());
            assert!(
                ask(json!({"request": "StreamerzTemplateImport", "url": "http://example.com/x.streamerz"}))
                    .await
                    .unwrap_err()
                    .contains("https")
            );
            e.change(|c| groups::remove(c, "Wheel"));
            let _ = std::fs::remove_file(file);
        });
    }

    #[test]
    fn links_inside_the_group() {
        assert_eq!(resolve("a/b", "../c.png").as_deref(), Some("a/c.png"));
        assert_eq!(resolve("", "./x.css").as_deref(), Some("x.css"));
        assert_eq!(resolve("a", "../../x"), None);
        let html = r#"<a href="page2.html#top"></a><script src='js/a.js?v=2'></script><img src="data:image/png;base64,AA">
            <a href="/overlays"></a><a href="mailto:a@b.c"></a><div style="background:url('img/b.png')"></div>
            <img src="${dynamic}"><a href="//cdn.example/x.js"></a>"#;
        assert_eq!(links(html), ["page2.html", "js/a.js", "img/b.png"]);
    }

    #[test]
    fn download_url_checks_exact_loopback_host_and_rejects_spoofing() {
        assert!(allowed_download_url("https://example.com/a.streamerz"));
        assert!(allowed_download_url("http://127.0.0.1:8080/a.streamerz"));
        assert!(allowed_download_url("http://localhost/a.streamerz"));
        assert!(allowed_download_url("http://[::1]:9000/a.streamerz"));
        for bad in [
            "http://localhost.evil.com/a.streamerz",
            "http://127.0.0.1.evil.com/a.streamerz",
            "http://localhost@evil.com/a.streamerz",
            "https://user@example.com/a.streamerz",
            "http://example.com/a.streamerz",
            "file:///etc/passwd",
        ] {
            assert!(!allowed_download_url(bad), "{bad}");
        }
    }

    #[test]
    fn a_local_file_cannot_claim_protection() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        let mut c = wheel();
        let bytes = pack(&c, "Wheel", false).unwrap();
        assert!(open(&bytes).is_ok());
        let rewrite = |change: &dyn Fn(&mut Value)| {
            let mut entries = crate::zip::read(&bytes, LIMIT).unwrap();
            let about = entries.iter_mut().find(|(n, _)| n == "template.json").unwrap();
            let mut json: Value = serde_json::from_slice(&about.1).unwrap();
            change(&mut json);
            about.1 = serde_json::to_vec(&json).unwrap();
            crate::zip::write(&entries).unwrap()
        };
        let locked = rewrite(&|j| j["meta"]["template"]["locked"] = true.into());
        assert_eq!(open(&locked).unwrap_err(), crate::i18n::tr("templates.lock_claim"));
        let market = rewrite(&|j| j["meta"]["template"]["id"] = format!("{MARKETPLACE_ID_PREFIX}x").into());
        assert!(open(&market).is_err());
        // A group that claims it is not packed either.
        let mut m = groups::meta(&c, "Wheel");
        m.template.locked = true;
        groups::set_meta(&mut c, "Wheel", m).unwrap();
        assert!(pack(&c, "Wheel", false).is_err());
    }

    #[test]
    fn pack_fails_when_disk_file_missing_and_unpacked_rejects_duplicate_file_bomb() {
        let mut c = wheel();
        let path = groups::file_path(&c, "Wheel", "img/wheel.png").unwrap();
        std::fs::remove_file(&path).unwrap();
        assert!(pack(&c, "Wheel", false).unwrap_err().contains("cannot read"));
        groups::remove(&mut c, "Wheel");

        // Duplicate entries in template.json referencing one file must be rejected before encoding.
        let mut entries = vec![
            (
                "template.json".into(),
                json!({
                    "format": 1,
                    "name": "Dup",
                    "meta": {
                        "files": [
                            {"name": "a.html"},
                            {"name": "A.HTML"}
                        ]
                    }
                })
                .to_string()
                .into_bytes(),
            ),
            ("files/a.html".into(), b"<p>hi</p>".to_vec()),
            ("files/A.HTML".into(), b"<p>hi</p>".to_vec()),
        ];
        assert!(unpacked(&entries).unwrap_err().contains("duplicate"));

        // Format 0 is rejected as invalid format rather than accepted.
        entries[0].1 = json!({"format": 0, "name": "Zero", "meta": {}})
            .to_string()
            .into_bytes();
        assert!(unpacked(&entries).is_err());
    }

    #[test]
    fn install_as_never_overwrites_items_in_other_groups_and_rejects_empty_name() {
        let mut maker = wheel();
        let cmd_id = crate::engine::uuid();
        maker.commands.push(
            json!({"id": cmd_id, "name": "SpinCmd", "group": "Wheel"})
                .as_object()
                .unwrap()
                .clone(),
        );
        let mut trig = crate::edit::new_trigger(401);
        trig.insert("commandId".into(), cmd_id.clone().into());
        maker.actions.actions[0].triggers.push(trig);
        let action_id = maker.actions.actions[0].id.clone();
        let pkg = open(&pack(&maker, "Wheel", false).unwrap()).unwrap();

        let mut user = Config::default();
        assert!(install_as(&mut user, &pkg, "   ").is_err());
        // Pre-populate another group with the exact same action ID, action name, command ID and command name.
        let mut existing = crate::edit::new_action("Spin", "Other");
        existing.id = action_id.clone();
        user.actions.actions.push(existing);
        user.commands.push(
            json!({"id": cmd_id, "name": "SpinCmd", "group": "Other"})
                .as_object()
                .unwrap()
                .clone(),
        );
        let (group, _) = install_as(&mut user, &pkg, "Wheel Copy").unwrap();
        assert_eq!(group, "Wheel Copy");
        // Both the original "Other" action/command and the imported "Wheel Copy" ones exist intact.
        assert_eq!(user.actions.actions.len(), 2);
        assert_eq!(user.commands.len(), 2);
        assert!(user
            .actions
            .actions
            .iter()
            .any(|a| a.group == "Other" && a.id == action_id && a.name == "Spin"));
        let imported_action = user.actions.actions.iter().find(|a| a.group == "Wheel Copy").unwrap();
        assert_ne!(imported_action.id, action_id);
        assert_ne!(imported_action.name, "Spin");
        let imported_cmd = user.commands.iter().find(|c| c["group"] == "Wheel Copy").unwrap();
        assert_ne!(imported_cmd["id"].as_str(), Some(cmd_id.as_str()));
        // Trigger commandId was rewritten to the new command ID.
        assert_eq!(
            imported_action.triggers[0]["commandId"].as_str(),
            imported_cmd["id"].as_str()
        );
        groups::remove(&mut maker, "Wheel");
        groups::remove(&mut user, "Wheel Copy");
    }
}

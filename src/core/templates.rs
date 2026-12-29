//! The Templates page: the templates installed here (each a group that says which template it is) and
//! the library they come from, with the forms that configure, author and export them. Everything a
//! window or an assistant does here goes through the same policy: a template its creator protects
//! shows its settings and nothing of how its actions are made.
//!
//! Row ids are the group's name (Installed) or the built-in template's name (Library), encoded as the
//! Actions page encodes its form contexts, so a form kind is the prefix and the row id.

use super::actions::{dec, enc};
use super::pages::{button, confirm, danger, table};
use super::view::column;
use crate::engine::Engine;
use crate::groups::{self, Def, Kind, Meta};
use crate::i18n::{tr, trf};
use crate::model::Obj;
use serde_json::{json, Value};
use std::rc::Rc;

pub const DOMAIN: &str = "templates";
const INSTALLED: &str = "template_installed";
const LIBRARY: &str = "template_library";

pub fn supports(domain: &str) -> bool {
    domain == DOMAIN
}

/// Forms of this page: `template:create[:<group>]`, `template:edit:<group>`,
/// `template:configure:<group or built-in name>`, `template:export:<group>`.
pub fn handles(kind: &str) -> bool {
    kind.starts_with("template:")
}

fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or_default()
}

// What a template needs

/// A requirement's product name, its logo and the page that sets it up.
fn requirement_info(id: &str) -> (&'static str, &'static str, &'static str) {
    match id {
        "twitch" => ("Twitch", "twitch", "Accounts"),
        "youtube" => ("YouTube", "youtube", "Accounts"),
        "kick" => ("Kick", "kick", "Accounts"),
        "tiktok" => ("TikTok", "tiktok", "Accounts"),
        "obs" => ("OBS Studio", "obsstudio", "Stream Apps"),
        "spotify" => ("Spotify", "spotify", "Integrations"),
        "pear" => ("Pear Desktop", "peardesktop", "Integrations"),
        "ai" => (tr("templates.req_ai"), "", "MCP"),
        _ => ("", "", "Integrations"),
    }
}

/// Whether a requirement works now: (health, ready).
fn requirement_state(engine: &Rc<Engine>, id: &str) -> (&'static str, bool) {
    let up = match id {
        "twitch" => engine.twitch_connected(),
        "youtube" => engine.youtube_connected(),
        "kick" => engine.kick_connected(),
        "tiktok" => engine.tiktok_connected(),
        "obs" => engine.obs_connected(None),
        "spotify" => crate::spotify::state(&engine.config().spotify).api_ready,
        "pear" => engine.pear.connected(),
        // An AI service, or an agent of this computer.
        "ai" => !super::ai_assistant::once::agents(&engine.config()).is_empty(),
        _ => false,
    };
    if up {
        ("up", true)
    } else {
        ("attention", false)
    }
}

/// Each requirement, as the selected template's details list it.
fn requirements(engine: &Rc<Engine>, requires: &[String]) -> Vec<Value> {
    requires
        .iter()
        .map(|id| {
            let (name, brand, page) = requirement_info(id);
            let (health, ready) = requirement_state(engine, id);
            let text = if id == "ai" {
                tr(if ready {
                    "templates.req_ai_ready"
                } else {
                    "templates.req_ai_missing"
                })
                .to_owned()
            } else if ready {
                trf("templates.req_ready", &[("name", name)])
            } else {
                trf("templates.req_attention", &[("name", name)])
            };
            json!({"id": id, "name": name, "brand": brand, "health": health, "ready": ready, "text": text,
                "page": page, "action": (!ready).then(|| trf("templates.set_up", &[("name", name)]))})
        })
        .collect()
}

/// The icon cell of a template: its brand's logo, a Lucide icon, or the template icon.
fn icon_cell(meta: &Meta, name: &str) -> Value {
    let icon = meta.template.icon.as_str();
    if groups::is_protected(meta) {
        return json!({"icon": "lock", "text": name});
    }
    match icon.split_once(':') {
        Some(("brand", brand)) => json!({"brand": brand, "text": name}),
        Some(("lucide", lucide)) => json!({"icon": lucide, "text": name}),
        _ => json!({"icon": "layout-template", "text": name}),
    }
}

fn version_text(version: &str) -> String {
    if version.is_empty() {
        String::new()
    } else {
        format!("v{}", version.trim_start_matches('v'))
    }
}

// Installed

/// Every installed template, by group: the groups that say which template they are.
pub fn installed(config: &crate::Config) -> Vec<String> {
    groups::all(config)
        .into_iter()
        .filter(|group| groups::is_template(&groups::meta(config, group)))
        .collect()
}

/// What removing an installed template takes away: only what it owns. Shared commands and timers it
/// merely lists stay.
pub fn uninstall_plan(config: &crate::Config, group: &str) -> Value {
    let meta = groups::meta(config, group);
    let (actions, commands, timers) = groups::owned(config, group);
    let (listed_commands, listed_timers) = groups::members(config, group);
    let shared = listed_commands.iter().filter(|id| !commands.contains(id)).count()
        + listed_timers.iter().filter(|id| !timers.contains(id)).count();
    let pages = meta.files.iter().filter(|f| groups::is_page(&f.name)).count();
    let settings = groups::settings_defs(&meta).len();
    let question = trf(
        "templates.remove",
        &[
            ("name", group),
            ("actions", &actions.len().to_string()),
            ("commands", &commands.len().to_string()),
            ("timers", &timers.len().to_string()),
            ("files", &meta.files.len().to_string()),
            ("settings", &settings.to_string()),
        ],
    );
    let mut notes = Vec::new();
    if pages > 0 {
        notes.push(trf("templates.remove_overlay", &[("count", &pages.to_string())]));
    }
    if shared > 0 {
        notes.push(trf("templates.remove_shared", &[("count", &shared.to_string())]));
    }
    let text = std::iter::once(question).chain(notes).collect::<Vec<_>>().join(" ");
    json!({"group": group, "actions": actions, "commands": commands, "timers": timers,
        "files": meta.files.len(), "settings": settings, "overlayPages": pages, "sharedKept": shared, "text": text})
}

fn installed_table(engine: &Rc<Engine>) -> Value {
    let config = engine.config();
    let rows: Vec<Value> = installed(&config)
        .iter()
        .map(|group| {
            let meta = groups::meta(&config, group);
            let t = &meta.template;
            let protected = groups::is_protected(&meta);
            let runnable = config.actions.actions.iter().any(|a| a.group == *group);
            let on = !groups::template_off(&config, group);
            let needs = requirements(engine, &t.requires);
            let ready = needs.iter().all(|need| need["ready"] == true);
            let health = if needs.is_empty() {
                json!({"health": "up", "text": tr("templates.none_needed")})
            } else if ready {
                json!({"health": "up", "text": tr("templates.ready")})
            } else {
                let first = needs
                    .iter()
                    .find(|need| need["ready"] != true)
                    .cloned()
                    .unwrap_or_default();
                json!({"health": "attention", "text": first["name"]})
            };
            let description = crate::examples::description_shown(&meta.template.id, &meta.description);
            let mut detail = vec![description.trim().to_owned()];
            if !t.author.is_empty() {
                detail.push(trf("templates.by", &[("author", &t.author)]));
            }
            let (met, missing): (Vec<&Value>, Vec<&Value>) = needs.iter().partition(|need| need["ready"] == true);
            let lines = |needs: Vec<&Value>| -> Vec<String> {
                needs.iter().map(|need| text(need, "text").to_owned()).collect()
            };
            detail.extend(lines(met));
            detail.retain(|line| !line.is_empty());
            let missing = lines(missing).join("\n");
            let mut row = json!({"id": enc(group), "name": group, "enabled": on,
                "cells": [if runnable { Value::Bool(on) } else { Value::from("") }, icon_cell(&meta, group),
                    version_text(&t.version), t.author, health],
                "can": {"toggle": runnable, "inspect_actions": runnable && !protected, "edit_template": !protected,
                    "export": !protected, "setup": !ready, "configure": true, "uninstall": true},
                "confirm": {"uninstall": uninstall_plan(&config, group)["text"]},
                "detailTitle": group, "detailBadge": version_text(&t.version),
                "detail": detail.join("\n"), "detailMissing": missing, "requirements": needs,
                "protected": protected, "category": groups::category_of(&meta)});
            if protected {
                row["detailNote"] = tr("templates.locked_hint").into();
            }
            row
        })
        .collect();
    let mut configure = button("configure", "templates.configure", "settings", true);
    configure["form"] = "act:group_settings:".into();
    let inspect = button("inspect_actions", "templates.inspect", "eye", true);
    let mut edit = button("edit_template", "templates.edit", "pencil", true);
    edit["form"] = "template:edit:".into();
    let mut export = button("export", "btn.export", "upload", true);
    export["form"] = "template:export:".into();
    let setup = button("setup", "templates.setup", "plug", true);
    let mut uninstall = danger(confirm(
        button("uninstall", "templates.uninstall", "trash-2", true),
        tr("templates.uninstall").into(),
        "templates.uninstall",
    ));
    uninstall["hideDisabled"] = true.into();
    let mut import = button("import", "btn.import", "download", false);
    import["entity"] = "overlay:import".into();
    import["top"] = true.into();
    let mut create = button("create", "templates.create", "plus", false);
    create["entity"] = "template:create".into();
    create["top"] = true.into();
    let mut model = table(
        INSTALLED,
        "",
        tr("templates.empty_installed"),
        vec![
            column("on", "templates.on", 56),
            column("template", "templates.template", 260),
            column("version", "templates.version", 90),
            column("author", "templates.author", 140),
            column("requirements", "templates.requirements", 170),
        ],
        rows,
        vec![configure, inspect, edit, export, setup, uninstall, import, create],
    );
    model["switchToggle"] = true.into();
    model["search"] = true.into();
    model["searchHint"] = tr("templates.search").into();
    model["detailBelow"] = true.into();
    model["headerTop"] = true.into();
    model["strip"] = true.into();
    model["detail"] = tr("templates.pick").into();
    model["what"] = tr("templates.template").into();
    model
}

// Library

/// A built-in template's category, when it declares none (the simple recipes).
fn builtin_category(name: &str) -> &'static str {
    match name {
        "Welcome first chatters"
        | "!lurk command"
        | "!discord command"
        | "Socials every 20 minutes"
        | "Hydrate reminder" => "chat",
        "Thank follows"
        | "Thank subscriptions"
        | "Thank gifted subs"
        | "Thank cheers and Super Chats"
        | "Raid welcome and shoutout" => "alerts",
        "OBS scene on raid" => "tools",
        _ => "other",
    }
}

/// What a built-in template says about itself: its template meta (when it has one), its category and
/// the services it needs.
struct Entry {
    template: &'static crate::templates::Template,
    meta: Option<Meta>,
    category: &'static str,
    requires: Vec<String>,
}

fn library_entries() -> Vec<Entry> {
    crate::templates::TEMPLATES
        .iter()
        .map(|template| {
            let made = (template.make)();
            let meta = made.groups.into_iter().map(|(_, meta)| meta).find(groups::is_template);
            let category = meta
                .as_ref()
                .map_or_else(|| builtin_category(template.name), groups::category_of);
            let requires = meta.as_ref().map(|m| m.template.requires.clone()).unwrap_or_default();
            Entry {
                template,
                meta,
                category,
                requires,
            }
        })
        .collect()
}

/// The group a built-in template is installed as, by its template id.
fn installed_as(config: &crate::Config, meta: &Meta) -> Option<String> {
    installed(config)
        .into_iter()
        .find(|group| groups::meta(config, group).template.id == meta.template.id)
}

fn library_table(engine: &Rc<Engine>, view: &Value) -> Value {
    let config = engine.config();
    let hidden: Vec<&str> = view["hidden"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    let rows: Vec<Value> = library_entries()
        .iter()
        .filter(|entry| !hidden.contains(&entry.category))
        .map(|entry| {
            let title = entry.template.title();
            let group = entry.meta.as_ref().and_then(|meta| installed_as(&config, meta));
            let offered = entry
                .meta
                .as_ref()
                .map(|m| m.template.version.clone())
                .unwrap_or_default();
            let have = group
                .as_ref()
                .map(|group| groups::meta(&config, group).template.version)
                .unwrap_or_default();
            let newer =
                group.is_some() && matches!(crate::package::classify(&have, &offered), crate::package::Step::Update);
            let needs: Vec<&str> = entry.requires.iter().map(|r| requirement_info(r).0).collect();
            let icon = match &entry.meta {
                Some(meta) => icon_cell(meta, title),
                None => json!({"icon": "layout-template", "text": title}),
            };
            let state = if group.is_some() {
                json!({"icon": "circle-check", "text": tr("templates.installed_badge")})
            } else {
                Value::from(version_text(&offered))
            };
            let mut detail = vec![entry.template.description().to_owned()];
            if !needs.is_empty() {
                detail.push(trf("templates.needs", &[("list", &needs.join(", "))]));
            }
            json!({"id": enc(entry.template.name), "name": title, "enabled": true,
                "cells": [icon, needs.join(", "), state],
                "can": {"install": group.is_none(), "configure": group.is_some(), "update": newer},
                "detailTitle": title, "detailBadge": version_text(&offered), "detail": detail.join("\n"),
                "category": entry.category, "installed": group})
        })
        .collect();
    let mut install = button("install", "templates.install", "download", true);
    install["form"] = "act:template_add::".into();
    install["hideDisabled"] = true.into();
    let mut configure = button("configure", "templates.configure", "settings", true);
    configure["form"] = "template:configure:".into();
    configure["hideDisabled"] = true.into();
    let mut update = button("update", "templates.update", "refresh-cw", true);
    update["form"] = "act:template_add::".into();
    update["hideDisabled"] = true.into();
    let mut import = button("import", "btn.import", "download", false);
    import["entity"] = "overlay:import".into();
    import["top"] = true.into();
    let mut create = button("create", "templates.create", "plus", false);
    create["entity"] = "template:create".into();
    create["top"] = true.into();
    let mut packs = button("packs", "templates.packs", "layers", false);
    packs["navigate"] = "Overlays".into();
    let mut model = table(
        LIBRARY,
        "",
        tr("templates.empty_library"),
        vec![
            column("template", "templates.template", 300),
            column("needs", "templates.needs_column", 200),
            column("version", "templates.version", 110),
        ],
        rows,
        vec![install, configure, update, packs, import, create],
    );
    model["search"] = true.into();
    model["searchHint"] = tr("templates.search").into();
    model["detailBelow"] = true.into();
    model["headerTop"] = true.into();
    model["strip"] = true.into();
    model["detail"] = tr("templates.pick").into();
    model["filter"] = json!({"options": groups::CATEGORIES.iter().map(|category| json!({
        "id": category, "label": tr(category_key(category)), "icon": category_icon(category),
        "shown": !hidden.contains(category)})).collect::<Vec<_>>()});
    model
}

fn category_key(category: &str) -> &'static str {
    match category {
        "chat" => "templates.category.chat",
        "music" => "templates.category.music",
        "alerts" => "templates.category.alerts",
        "overlays" => "templates.category.overlays",
        "tools" => "templates.category.tools",
        _ => "templates.category.other",
    }
}

fn category_icon(category: &str) -> &'static str {
    match category {
        "chat" => "message-square",
        "music" => "music",
        "alerts" => "bell",
        "overlays" => "layers",
        "tools" => "settings",
        _ => "layout-template",
    }
}

thread_local! {
    /// The next window read of the page opens on the library (the Actions page's Templates button).
    static LIBRARY_NEXT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Open the page on its library next time it is read without a tab chosen.
pub fn open_library() {
    LIBRARY_NEXT.set(true);
}

/// `StreamerzCoreView` for `templates`: `view` is `{"tab": "template_installed" | "template_library",
/// "template_library": {"hidden": [categories]}}`. Only the shown tab is built.
pub fn read(engine: &Rc<Engine>, view: &Value) -> Result<Value, String> {
    let kinds = [(INSTALLED, "templates.installed"), (LIBRARY, "templates.library")];
    let library_next = view["tab"].is_null() && LIBRARY_NEXT.take();
    let selected = match view["tab"].as_str() {
        Some(LIBRARY) | Some("library") => LIBRARY,
        _ if library_next => LIBRARY,
        _ => INSTALLED,
    };
    let tabs = json!({"label": "", "selected": selected,
        "options": kinds.iter().map(|(id, label)| json!({"id": id, "label": tr(label)})).collect::<Vec<_>>()});
    let mut model = if selected == LIBRARY {
        library_table(engine, &view[LIBRARY])
    } else {
        installed_table(engine)
    };
    model["domain"] = DOMAIN.into();
    Ok(json!({"domain": DOMAIN, "tabs": tabs, "tables": [model]}))
}

// Operations

fn installed_group(engine: &Rc<Engine>, id: &str) -> Result<String, String> {
    let group = dec(id.strip_prefix("g:").unwrap_or(id));
    let config = engine.config();
    if groups::exists(&config, &group) && groups::is_template(&groups::meta(&config, &group)) {
        Ok(group)
    } else {
        Err(tr("actions.item_gone").into())
    }
}

/// Switch an installed template on or off. Its members keep their own switches; timers are
/// scheduled again so a template switched off runs none of its own.
pub fn set_enabled(engine: &Rc<Engine>, id: &str, on: Option<bool>) -> Result<Value, String> {
    let group = installed_group(engine, id)?;
    if !engine.config().actions.actions.iter().any(|a| a.group == group) {
        return Err(tr("templates.not_runnable").into());
    }
    let on = on.unwrap_or_else(|| groups::template_off(&engine.config(), &group));
    engine.change(|config| {
        groups::set_template_on(config, &group, on);
    });
    engine.timers();
    Ok(json!({"accepted": true, "enabled": on, "saved": enc(&group)}))
}

/// Remove an installed template and only what it owns, all at once.
pub fn uninstall(engine: &Rc<Engine>, id: &str) -> Result<Value, String> {
    let group = installed_group(engine, id)?;
    let plan = uninstall_plan(&engine.config(), &group);
    let ids = |key: &str| -> Vec<String> {
        plan[key]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|v| v.as_str().map(str::to_owned))
            .collect()
    };
    let (actions, commands, timers) = (ids("actions"), ids("commands"), ids("timers"));
    engine.change(|config| {
        config.actions.actions.retain(|a| !actions.contains(&a.id));
        let keep = |list: &[String], o: &Obj| !list.iter().any(|id| o.get("id").and_then(Value::as_str) == Some(id));
        config.commands.retain(|o| keep(&commands, o));
        config.timers.retain(|o| keep(&timers, o));
        groups::remove(config, &group);
    });
    engine.timers();
    Ok(json!({"accepted": true, "removed": plan}))
}

/// `StreamerzCoreAction` for `templates`.
pub fn act(engine: &Rc<Engine>, request: &Value) -> Result<Value, String> {
    let item = text(request, "itemId");
    match text(request, "action") {
        "refresh" => Ok(json!({"accepted": true})),
        "set_enabled" | "toggle" => set_enabled(engine, item, request["value"].as_bool()),
        "inspect_actions" => {
            let group = installed_group(engine, item)?;
            if groups::is_protected(&groups::meta(&engine.config(), &group)) {
                return Err(tr("templates.locked_inspect").into());
            }
            let focus = format!("g:{group}");
            super::actions::set_reveal(|reveal| {
                reveal.shown = true;
                reveal.back = true;
                reveal.focus = focus.clone();
            });
            Ok(json!({"accepted": true, "navigate": "Actions", "focus": focus,
                "view": {"showTemplateActions": true}}))
        }
        "setup" => {
            let group = installed_group(engine, item)?;
            let requires = groups::meta(&engine.config(), &group).template.requires;
            let first = requirements(engine, &requires)
                .into_iter()
                .find(|need| need["ready"] != true)
                .ok_or_else(|| tr("templates.ready").to_owned())?;
            Ok(json!({"accepted": true, "navigate": first["page"]}))
        }
        "uninstall_preview" => Ok(uninstall_plan(&engine.config(), &installed_group(engine, item)?)),
        "uninstall" => uninstall(engine, item),
        "install" => {
            let name = dec(item);
            let template = crate::templates::TEMPLATES
                .iter()
                .find(|t| t.name == name || t.title() == name)
                .ok_or_else(|| tr("actions.item_gone").to_owned())?;
            super::actions::add_template(engine, template, None)
        }
        "preview" => preview(engine, item, &request["value"]),
        "checks" => staged_checks(engine, item, &request["value"]),
        other => Err(format!("no templates operation {other}")),
    }
}

// Forms

/// The kinds of settings an author can give, by the name they are saved with.
fn kind_named(name: &str) -> Option<Kind> {
    Kind::ALL
        .into_iter()
        .find(|kind| kind.name().eq_ignore_ascii_case(name.trim()))
}

fn number_cell(value: Option<f64>) -> String {
    value.map(|n| n.to_string()).unwrap_or_default()
}

/// A setting as a line of the Settings box: `Label | key | kind | default | section | tip | options
/// | min | max | step` (the last ones only when given).
fn setting_line(def: &Def) -> String {
    let default = match &def.default {
        Value::String(text) => text.replace('\n', " "),
        Value::Null => String::new(),
        other => other.to_string(),
    };
    let mut cells = vec![
        def.label.clone(),
        def.name.clone(),
        def.kind.name().to_owned(),
        default,
        def.section.clone(),
        def.description.replace('\n', " "),
        def.options.join(", "),
        number_cell(def.min),
        number_cell(def.max),
        number_cell(def.step),
    ];
    while cells.len() > 4 && cells.last().is_some_and(String::is_empty) {
        cells.pop();
    }
    cells.join(" | ")
}

/// A key from a label: its letters and digits, joined in camel case (`Song limit` is `songLimit`).
fn key_from(label: &str, taken: &[String]) -> String {
    let mut key = String::new();
    for (at, word) in label
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .enumerate()
    {
        let mut chars = word.chars();
        if let Some(first) = chars.next() {
            if at == 0 {
                key.push(first.to_ascii_lowercase());
            } else {
                key.push(first.to_ascii_uppercase());
            }
            key.extend(chars);
        }
    }
    if key.is_empty() || key.starts_with(|c: char| c.is_ascii_digit()) {
        key.insert_str(0, "setting");
    }
    key.truncate(60);
    let mut unique = key.clone();
    let mut n = 2;
    while taken.contains(&unique) {
        unique = format!("{key}{n}");
        n += 1;
    }
    unique
}

/// The settings typed in the Settings box, each line kept on the setting it names: what the box does
/// not show (show-if, columns, accepted files, presets) stays as it was.
fn parse_settings(lines: &str, before: &[Def]) -> Result<Vec<Def>, String> {
    let mut out: Vec<Def> = Vec::new();
    for (at, line) in lines.lines().enumerate().filter(|(_, l)| !l.trim().is_empty()) {
        let cells: Vec<&str> = line.split('|').map(str::trim).collect();
        let cell = |i: usize| cells.get(i).copied().unwrap_or_default();
        let label = cell(0);
        if label.is_empty() {
            return Err(trf("templates.editor.line_label", &[("line", &(at + 1).to_string())]));
        }
        let taken: Vec<String> = out.iter().map(|d| d.name.clone()).collect();
        let name = if cell(1).is_empty() {
            key_from(label, &taken)
        } else {
            cell(1).to_owned()
        };
        let mut def = before.iter().find(|d| d.name == name).cloned().unwrap_or_default();
        let kind = if cell(2).is_empty() {
            if def.name.is_empty() {
                Kind::Text
            } else {
                def.kind
            }
        } else {
            kind_named(cell(2)).ok_or_else(|| {
                trf(
                    "templates.editor.line_kind",
                    &[("line", &(at + 1).to_string()), ("kind", cell(2))],
                )
            })?
        };
        let changed_kind = def.kind != kind || def.name.is_empty();
        def.name = name;
        def.label = label.to_owned();
        def.kind = kind;
        let typed = cell(3);
        if !typed.is_empty() {
            def.default = kind
                .parse(typed)
                .or_else(|_| serde_json::from_str::<Value>(typed).map_err(|e| e.to_string()))
                .map_err(|e| format!("{}: {e}", def.name))?;
        } else if changed_kind {
            def.default = kind.parse("").unwrap_or(match kind {
                Kind::Boolean => json!(false),
                Kind::Integer | Kind::Number | Kind::Slider | Kind::Percent | Kind::Duration | Kind::DateTime => {
                    json!(0)
                }
                Kind::List | Kind::Platforms | Kind::Event => json!([]),
                _ => json!(""),
            });
        }
        def.section = cell(4).to_owned();
        def.description = cell(5).to_owned();
        def.options = cell(6)
            .split(',')
            .map(str::trim)
            .filter(|o| !o.is_empty())
            .map(str::to_owned)
            .collect();
        let number = |i: usize| cell(i).parse::<f64>().ok();
        (def.min, def.max, def.step) = (number(7), number(8), number(9));
        if kind == Kind::Choice
            && !def.options.is_empty()
            && !def.default.as_str().is_some_and(|d| def.options.iter().any(|o| o == d))
        {
            def.default = json!(def.options[0]);
        }
        if out.iter().any(|d| d.name == def.name) {
            return Err(format!("duplicate variable: {}", def.name));
        }
        out.push(def);
    }
    Ok(out)
}

/// The keys of the authoring form's fields, in order (changes name them by index).
const AUTHOR_KEYS: &[&str] = &[
    "group",
    "name",
    "version",
    "author",
    "category",
    "description",
    "link",
    "icon",
    "requires",
    "hideActions",
    "settings",
    "previewNow",
    "preview",
    "checkNow",
    "checks",
    "enable",
];

/// Groups a template can be made from: plain groups of actions, not one already a template.
fn eligible(config: &crate::Config) -> Vec<String> {
    groups::names(config)
        .into_iter()
        .filter(|group| !groups::is_template(&groups::meta(config, group)))
        .collect()
}

/// The authoring form: Details, Settings, Preview and Checks, in one dialog.
fn author_form(config: &crate::Config, kind: &str, group: Option<&str>, editing: bool) -> Value {
    let meta = group.map(|g| groups::meta(config, g)).unwrap_or_default();
    let t = &meta.template;
    let group_name = group.unwrap_or_default();
    let category = groups::CATEGORIES
        .iter()
        .position(|c| *c == groups::category_of(&meta))
        .unwrap_or(5);
    let category = if t.category.is_empty() && !editing { 5 } else { category };
    let settings: Vec<String> = meta.variables.iter().map(setting_line).collect();
    let requires: Vec<Value> = groups::REQUIRES
        .iter()
        .map(|id| {
            let (name, brand, _) = requirement_info(id);
            json!({"id": id, "label": name, "brand": (!brand.is_empty()).then_some(brand)})
        })
        .collect();
    let mut choices: Vec<Value> = vec![json!({"id": "", "label": tr("templates.editor.new_group")})];
    let mut options = eligible(config);
    if editing {
        options = vec![group_name.to_owned()];
    }
    choices.extend(options.iter().map(|g| json!({"id": g, "label": g})));
    let icons: Vec<Value> = [
        "lucide:layout-template",
        "lucide:music",
        "lucide:message-square",
        "lucide:bell",
        "lucide:gift",
        "lucide:volume-2",
        "lucide:zap",
        "brand:twitch",
        "brand:youtube",
        "brand:kick",
        "brand:tiktok",
        "brand:obsstudio",
        "brand:spotify",
        "brand:peardesktop",
    ]
    .iter()
    .map(|icon| json!({"id": icon, "label": icon}))
    .chain(
        meta.files
            .iter()
            .filter(|f| {
                let lower = f.name.to_ascii_lowercase();
                [".png", ".jpg", ".jpeg"].iter().any(|x| lower.ends_with(x)) && groups::valid_file_name(&f.name)
            })
            .map(|f| json!({"id": format!("file:{}", f.name), "label": f.name})),
    )
    .collect();
    let press = |action: &str, fill: &str| {
        json!({"request": {"request": "StreamerzCoreAction", "domain": DOMAIN, "action": action, "itemId": kind},
            "withValue": true, "fillField": fill, "replyKey": "text"})
    };
    let name = if group_name.is_empty() {
        String::new()
    } else {
        group_name.to_owned()
    };
    let version = if t.version.is_empty() {
        "1.0.0".to_owned()
    } else {
        t.version.clone()
    };
    let hide = if editing { t.hide_actions } else { true };
    let fields = vec![
        json!({"key": "group", "label": tr("templates.editor.group"), "widget": {"kind": "text"}, "value": group_name,
            "choices": choices, "strict": true, "disabled": editing, "section": tr("templates.editor.details"),
            "tip": tr("templates.editor.group_tip")}),
        json!({"key": "name", "label": tr("dialogs.name"), "widget": {"kind": "text"}, "value": name,
            "tip": tr("templates.editor.name_tip")}),
        json!({"key": "version", "label": tr("templates.editor.version"), "widget": {"kind": "text"}, "value": version}),
        json!({"key": "author", "label": tr("templates.editor.author"), "widget": {"kind": "text"}, "value": t.author}),
        json!({"key": "category", "label": tr("templates.editor.category"), "widget": {"kind": "pick",
            "options": groups::CATEGORIES.iter().map(|c| tr(category_key(c))).collect::<Vec<_>>()}, "value": category}),
        json!({"key": "description", "label": tr("dialogs.export.description"), "widget": {"kind": "multi"},
            "value": meta.description}),
        json!({"key": "link", "label": tr("templates.editor.link"), "widget": {"kind": "text"}, "value": t.link,
            "placeholder": "https://"}),
        json!({"key": "icon", "label": tr("templates.editor.icon"), "widget": {"kind": "text"},
            "value": if t.icon.is_empty() { "lucide:layout-template".to_owned() } else { t.icon.clone() },
            "choices": icons, "strict": false, "tip": tr("templates.editor.icon_tip")}),
        json!({"key": "requires", "label": tr("templates.editor.requires"), "widget": {"kind": "checks", "options": requires},
            "value": t.requires}),
        json!({"key": "hideActions", "label": tr("templates.hide"), "widget": {"kind": "bool"}, "value": hide,
            "tip": tr("templates.hint")}),
        json!({"key": "settings", "label": tr("templates.editor.fields"), "widget": {"kind": "lines"},
            "value": settings.join("\n"), "section": tr("templates.editor.settings"),
            "tip": tr("templates.editor.fields_tip"), "placeholder": tr("templates.editor.fields_example")}),
        json!({"key": "previewNow", "label": tr("templates.editor.preview_now"), "widget": {"kind": "button", "icon": "eye"},
            "press": press("preview", "preview"), "section": tr("templates.editor.preview")}),
        json!({"key": "preview", "label": tr("templates.editor.preview"), "widget": {"kind": "multi"}, "value": "",
            "tip": tr("templates.editor.preview_tip")}),
        json!({"key": "checkNow", "label": tr("templates.editor.check_now"), "widget": {"kind": "button", "icon": "circle-check"},
            "press": press("checks", "checks"), "section": tr("templates.editor.checks")}),
        json!({"key": "checks", "label": tr("templates.editor.checks"), "widget": {"kind": "multi"}, "value": ""}),
        json!({"key": "enable", "label": "", "widget": {"kind": "bool"}, "value": false, "hidden": true}),
    ];
    let item = json!({"id": ""});
    let mut model = json!({"kind": kind, "title": tr(if editing { "templates.edit" } else { "templates.create" }),
        "hint": tr(if editing { "templates.editor.edit_hint" } else { "templates.editor.create_hint" }),
        "item": item, "new": item, "fields": fields});
    if !editing {
        let enable = AUTHOR_KEYS.iter().position(|k| *k == "enable").unwrap_or(0);
        model["okLabel"] = tr("templates.editor.create_enable").into();
        model["commitChanges"] = json!([{"field": enable, "value": true}]);
        model["alternateSubmit"] = json!({"label": tr("templates.editor.save_draft"),
            "changes": [{"field": enable, "value": false}]});
    } else {
        model["okLabel"] = tr("btn.save").into();
    }
    model
}

/// The values of an authoring form: the form as built, with the changes sent over it.
fn author_values(form: &Value, request: &Value) -> Result<Obj, String> {
    if let Some(json_text) = request["json"].as_str().filter(|t| !t.trim().is_empty()) {
        return serde_json::from_str::<Value>(json_text)
            .map_err(|e| e.to_string())?
            .as_object()
            .cloned()
            .ok_or_else(|| "the JSON must be an object".to_owned());
    }
    let mut values = Obj::new();
    for field in form["fields"].as_array().into_iter().flatten() {
        if let Some(key) = field["key"].as_str() {
            values.insert(key.to_owned(), field["value"].clone());
        }
    }
    for change in request["changes"].as_array().into_iter().flatten() {
        let at = change["field"].as_u64().ok_or("changes: field is an index")? as usize;
        let key = AUTHOR_KEYS.get(at).ok_or("changes: no such field")?;
        values.insert((*key).to_owned(), change["value"].clone());
    }
    Ok(values)
}

/// A draft of a template: its group (new or existing), its name and its meta, checked but not saved.
struct Staged {
    group: Option<String>,
    name: String,
    meta: Meta,
    enable: bool,
}

fn stage(config: &crate::Config, kind: &str, values: &Obj) -> Result<Staged, String> {
    let get = |key: &str| {
        values
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim()
            .to_owned()
    };
    let parts: Vec<String> = kind.split(':').map(dec).collect();
    let editing = parts.get(1).map(String::as_str) == Some("edit");
    let group = if editing {
        parts.get(2).cloned()
    } else {
        Some(get("group")).filter(|g| !g.is_empty())
    };
    if let Some(group) = &group {
        if !groups::exists(config, group) {
            return Err(tr("actions.item_gone").into());
        }
        if !editing && groups::is_template(&groups::meta(config, group)) {
            return Err(trf("templates.editor.already", &[("name", group)]));
        }
    }
    let was = group.as_ref().map(|g| groups::meta(config, g)).unwrap_or_default();
    if groups::is_protected(&was) {
        return Err(tr("templates.locked_edit").into());
    }
    let name = get("name");
    let name = if name.is_empty() {
        group.clone().unwrap_or_default()
    } else {
        name
    };
    if name.is_empty() {
        return Err(tr("lists.name_required").into());
    }
    if group.as_deref() != Some(name.as_str()) && groups::exists(config, &name) {
        return Err(trf("templates.editor.taken", &[("name", &name)]));
    }
    let mut meta = was.clone();
    meta.description = values
        .get("description")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim()
        .to_owned();
    meta.variables = parse_settings(
        values.get("settings").and_then(Value::as_str).unwrap_or_default(),
        &was.variables,
    )?;
    let t = &mut meta.template;
    t.version = get("version");
    if t.version.is_empty() {
        t.version = "1.0.0".into();
    }
    t.author = get("author");
    t.link = get("link");
    t.icon = get("icon");
    t.category = match values.get("category") {
        Some(Value::Number(at)) => groups::CATEGORIES
            .get(at.as_u64().unwrap_or(5) as usize)
            .copied()
            .unwrap_or("other")
            .to_owned(),
        Some(Value::String(category)) => category.clone(),
        _ => "other".into(),
    };
    t.requires = values
        .get("requires")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect();
    t.hide_actions = values.get("hideActions").and_then(Value::as_bool).unwrap_or(true);
    // Only a verified pack protects its actions: an author here never can.
    t.locked = false;
    if let Some(problem) = groups::claim_problem(&was, &meta) {
        return Err(problem);
    }
    meta.validate()?;
    Ok(Staged {
        group,
        name,
        meta,
        enable: values.get("enable").and_then(Value::as_bool).unwrap_or(false),
    })
}

/// Save a staged template: a new group made, a group renamed, its meta set, its id given once.
fn save_author(engine: &Rc<Engine>, kind: &str, staged: Staged) -> Result<Value, String> {
    let editing = kind.starts_with("template:edit:");
    let mut result = Ok(());
    let name = staged.name.clone();
    engine.change(|config| {
        result = (|| {
            match &staged.group {
                None => {
                    if !groups::create(config, &name) {
                        return Err(trf("templates.editor.taken", &[("name", &name)]));
                    }
                }
                Some(group) if *group != name => {
                    if !groups::rename(config, group, &name) {
                        return Err(trf("templates.editor.taken", &[("name", &name)]));
                    }
                }
                Some(_) => {}
            }
            groups::set_meta(config, &name, staged.meta)?;
            crate::package::ensure_id(config, &name)?;
            let values = groups::values(config, &name);
            groups::set_values(config, &name, values)?;
            if !editing {
                // Save draft keeps it off; Create and enable lets its members run as each is set.
                groups::set_template_on(config, &name, staged.enable);
            }
            Ok(())
        })();
    });
    result?;
    engine.timers();
    Ok(json!({"saved": enc(&name), "accepted": true}))
}

/// The settings a template would show, as text: the Configure form on its defaults. Nothing is saved
/// or started.
fn preview(engine: &Rc<Engine>, kind: &str, value: &Value) -> Result<Value, String> {
    let values = value.as_object().cloned().unwrap_or_default();
    let staged = stage(&engine.config(), kind, &values)?;
    let defs = groups::settings_defs(&staged.meta);
    if defs.is_empty() {
        return Ok(json!({"text": tr("templates.editor.no_settings")}));
    }
    let mut lines = Vec::new();
    for def in &defs {
        if !def.section.is_empty() && lines.last() != Some(&format!("[{}]", def.section)) {
            lines.push(format!("[{}]", def.section));
        }
        lines.push(format!("{}: {}", def.label, def.show(&def.default)));
    }
    Ok(json!({"text": lines.join("\n"), "fields": defs.len()}))
}

/// `package::checks` on a staged template: what the person sharing should look at first. Nothing is
/// saved: the checks run on a scratch copy of the group.
fn staged_checks(engine: &Rc<Engine>, kind: &str, value: &Value) -> Result<Value, String> {
    let values = value.as_object().cloned().unwrap_or_default();
    let config = engine.config();
    let staged = match stage(&config, kind, &values) {
        Ok(staged) => staged,
        Err(problem) => return Ok(json!({"text": problem, "findings": [problem], "ready": false})),
    };
    let mut scratch = crate::Config::default();
    let group = staged.group.clone().unwrap_or_else(|| staged.name.clone());
    scratch.actions.actions = config
        .actions
        .actions
        .iter()
        .filter(|a| a.group == group)
        .cloned()
        .collect();
    scratch.commands = config.commands.clone();
    scratch.timers = config.timers.clone();
    if let Ok(meta) = serde_json::to_value(&staged.meta) {
        scratch.action_groups.insert(group.clone(), meta);
    }
    drop(config);
    let findings = crate::package::checks(&scratch, &group);
    let text = if findings.is_empty() {
        tr("templates.ready_export").to_owned()
    } else {
        findings.iter().map(|f| format!("- {f}")).collect::<Vec<_>>().join("\n")
    };
    Ok(json!({"text": text, "findings": findings, "ready": findings.is_empty()}))
}

const EXPORT_KEYS: &[&str] = &["file", "values", "checks"];

fn export_form(config: &crate::Config, kind: &str, group: &str) -> Value {
    let findings = crate::package::checks(config, group);
    let checks = if findings.is_empty() {
        tr("templates.ready_export").to_owned()
    } else {
        findings.iter().map(|f| format!("- {f}")).collect::<Vec<_>>().join("\n")
    };
    let item = json!({"id": ""});
    json!({"kind": kind, "title": trf("templates.export_title", &[("name", group)]),
    "hint": tr("templates.export_hint"), "item": item, "new": item, "okLabel": tr("btn.export"),
    "fields": [
        {"key": "file", "label": tr("actions.export_file"), "widget": {"kind": "text"},
            "value": format!("{group}.{}", crate::package::EXTENSION)},
        {"key": "values", "label": tr("templates.export_values"), "widget": {"kind": "bool"}, "value": false},
        {"key": "checks", "label": tr("templates.editor.checks"), "widget": {"kind": "multi"}, "value": checks}
    ]})
}

/// `StreamerzEntityForm` for this page's kinds.
pub fn form_for(engine: &Rc<Engine>, request: &Value) -> Result<Value, String> {
    let kind = text(request, "kind");
    let parts: Vec<String> = kind.split(':').map(dec).collect();
    let part = |at: usize| parts.get(at).map(String::as_str).unwrap_or_default();
    // A group named by the row picked (the Actions page sends `g:<group>` as its item).
    let named = if part(2).is_empty() {
        text(request, "itemId")
            .strip_prefix("g:")
            .unwrap_or(text(request, "itemId"))
            .to_owned()
    } else {
        part(2).to_owned()
    };
    let config = engine.config();
    match part(1) {
        "create" => {
            let group = Some(named.as_str()).filter(|g| !g.is_empty());
            if let Some(group) = group {
                if !groups::exists(&config, group) {
                    return Err(tr("actions.item_gone").into());
                }
                if groups::is_template(&groups::meta(&config, group)) {
                    return Err(trf("templates.editor.already", &[("name", group)]));
                }
            }
            let kind = match group {
                Some(group) => format!("template:create:{}", enc(group)),
                None => "template:create".to_owned(),
            };
            Ok(author_form(&config, &kind, group, false))
        }
        "edit" => {
            let group = installed_group(engine, &named)?;
            if groups::is_protected(&groups::meta(&config, &group)) {
                return Err(tr("templates.locked_edit").into());
            }
            Ok(author_form(
                &config,
                &format!("template:edit:{}", enc(&group)),
                Some(&group),
                true,
            ))
        }
        "configure" => {
            // An installed group, or a built-in template by the group it is installed as.
            let group = if groups::exists(&config, &named) {
                named
            } else {
                library_entries()
                    .into_iter()
                    .find(|entry| entry.template.name == named || entry.template.title() == named)
                    .and_then(|entry| entry.meta.and_then(|meta| installed_as(&config, &meta)))
                    .ok_or_else(|| tr("actions.item_gone").to_owned())?
            };
            Ok(super::actions::group_settings_form(&config, &group))
        }
        "export" => {
            let group = installed_group(engine, &named)?;
            if let Some(problem) = crate::edit::export_problem(&config, &[], std::slice::from_ref(&group)) {
                return Err(problem);
            }
            Ok(export_form(
                &config,
                &format!("template:export:{}", enc(&group)),
                &group,
            ))
        }
        other => Err(format!("no form template:{other}")),
    }
}

/// `StreamerzEditEntity` / `StreamerzEntityDraft` for this page's kinds.
pub fn edit_form(engine: &Rc<Engine>, request: &Value, preview: bool) -> Result<Value, String> {
    let form = form_for(engine, request)?;
    let kind = form["kind"].as_str().unwrap_or_default().to_owned();
    if kind.starts_with("template:export:") {
        let mut values = Obj::new();
        for (at, change) in request["changes"].as_array().into_iter().flatten().enumerate() {
            let _ = at;
            if let Some(key) = change["field"].as_u64().and_then(|i| EXPORT_KEYS.get(i as usize)) {
                values.insert((*key).to_owned(), change["value"].clone());
            }
        }
        let file = values
            .get("file")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .unwrap_or_else(|| text(&form["fields"][0], "value").to_owned());
        if preview {
            return Ok(json!({"item": values, "json": serde_json::to_string_pretty(&values).unwrap_or_default()}));
        }
        let group = dec(kind.trim_start_matches("template:export:"));
        let bytes = crate::package::pack(
            &engine.config(),
            &group,
            values.get("values") == Some(&Value::Bool(true)),
        )?;
        let path = crate::package::export_path(file.trim());
        crate::fileio::write_atomic(&path, &bytes).map_err(|e| e.to_string())?;
        return Ok(json!({"saved": enc(&group), "path": path.to_string_lossy()}));
    }
    if kind.starts_with("template:configure:") {
        return Err("Configure saves with its own form kind (act:group_settings)".into());
    }
    let values = author_values(&form, request)?;
    if preview {
        let text = serde_json::to_string_pretty(&values).map_err(|e| e.to_string())?;
        return Ok(json!({"item": values, "json": text}));
    }
    let staged = stage(&engine.config(), &kind, &values)?;
    save_author(engine, &kind, staged)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn engine() -> Rc<Engine> {
        crate::engine::tests::engine(json!({"actions": []}))
    }

    fn add(engine: &Rc<Engine>, name: &str) {
        let template = crate::templates::TEMPLATES.iter().find(|t| t.name == name).unwrap();
        super::super::actions::add_template(engine, template, None).unwrap();
    }

    #[test]
    fn installed_and_library_list_templates_with_their_metadata() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let engine = engine();
            add(&engine, "Read chat aloud");
            let model = read(&engine, &Value::Null).unwrap();
            assert_eq!(model["tabs"]["selected"], INSTALLED);
            let table = &model["tables"][0];
            assert_eq!(table["kind"], INSTALLED);
            let row = &table["rows"][0];
            assert_eq!(row["name"], "Read chat aloud");
            assert_eq!(row["cells"][0], true, "a runnable template has a switch");
            assert_eq!(row["cells"][1]["icon"], "volume-2");
            assert_eq!(row["cells"][2], "v1.0.0");
            assert_eq!(row["cells"][3], "Streamerz");
            assert_eq!(row["can"]["inspect_actions"], true);
            assert!(row["confirm"]["uninstall"].as_str().unwrap().contains("4"));

            let library = read(&engine, &json!({"tab": LIBRARY})).unwrap();
            let rows = library["tables"][0]["rows"].as_array().unwrap().clone();
            let find = |name: &str| rows.iter().find(|r| r["id"] == enc(name)).cloned().unwrap();
            assert_eq!(find("Read chat aloud")["can"]["configure"], true);
            assert_eq!(find("Read chat aloud")["can"]["install"], false);
            let pear = find(crate::templates::pear_songs::NAME);
            assert_eq!(pear["cells"][1], "Pear Desktop");
            assert_eq!(pear["cells"][0]["brand"], "peardesktop");
            assert!(rows.iter().any(|r| r["id"] == enc("Song requests (Spotify)")));
            // A category hidden by the filter leaves the list.
            let music = read(&engine, &json!({"tab": LIBRARY, LIBRARY: {"hidden": ["music"]}})).unwrap();
            assert!(!music["tables"][0]["rows"]
                .as_array()
                .unwrap()
                .iter()
                .any(|r| r["category"] == "music"));
        });
    }

    #[test]
    fn a_template_that_asks_an_ai_says_so_and_a_service_is_one() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let engine = engine();
            for name in [crate::templates::answers::GROUP, "Nice or naughty (AI)"] {
                let library = read(&engine, &json!({"tab": LIBRARY})).unwrap();
                let rows = library["tables"][0]["rows"].as_array().unwrap();
                let row = rows.iter().find(|row| row["id"] == enc(name)).unwrap();
                assert_eq!(row["cells"][1], tr("templates.req_ai"));
            }
            add(&engine, crate::templates::answers::GROUP);
            let need = || read(&engine, &Value::Null).unwrap()["tables"][0]["rows"][0]["requirements"][0].clone();
            assert_eq!(need()["page"], "MCP");
            // This computer may have an agent, so only the ready side is the same everywhere.
            let service = json!({"op": "new", "settings": {"provider": "ollama", "name": "Local"}});
            crate::core::ai_service::page::request(&engine, &service).unwrap();
            assert_eq!(need()["text"], tr("templates.req_ai_ready"));
            let row = read(&engine, &Value::Null).unwrap()["tables"][0]["rows"][0].clone();
            assert_eq!(row["detailMissing"], "");
        });
    }

    #[test]
    fn the_master_switch_holds_members_back_without_changing_them() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let engine = engine();
            add(&engine, "Read chat aloud");
            let id = enc("Read chat aloud");
            let before: Vec<bool> = engine.config().actions.actions.iter().map(|a| a.enabled).collect();
            let first = engine.config().actions.actions[0].id.clone();
            set_enabled(&engine, &id, Some(false)).unwrap();
            assert!(groups::template_off(&engine.config(), "Read chat aloud"));
            assert!(
                engine.queue(&first, Obj::new()).is_none(),
                "nothing of an off template starts"
            );
            let after: Vec<bool> = engine.config().actions.actions.iter().map(|a| a.enabled).collect();
            assert_eq!(before, after, "each member keeps its own switch");
            let command = engine.config().commands[0].clone();
            assert!(groups::member_off(&engine.config(), &command));
            set_enabled(&engine, &id, None).unwrap();
            assert!(!groups::template_off(&engine.config(), "Read chat aloud"));
            assert!(engine.queue(&first, Obj::new()).is_some());
        });
    }

    #[test]
    fn uninstall_removes_only_what_the_template_owns() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let engine = engine();
            add(&engine, "Read chat aloud");
            // A shared command it lists, and an action of another group, stay.
            engine.change(|c| {
                c.commands.push(
                    json!({"id": "shared", "name": "Shared", "command": "!x"})
                        .as_object()
                        .cloned()
                        .unwrap(),
                );
                c.actions.actions.push(crate::edit::new_action("Mine", "Other"));
                let mut meta = groups::meta(c, "Read chat aloud");
                meta.commands.push("shared".into());
                groups::set_meta(c, "Read chat aloud", meta).unwrap();
            });
            let plan = act(
                &engine,
                &json!({"action": "uninstall_preview", "itemId": enc("Read chat aloud")}),
            )
            .unwrap();
            assert_eq!(plan["actions"].as_array().unwrap().len(), 4);
            assert_eq!(plan["commands"].as_array().unwrap().len(), 3);
            assert_eq!(plan["sharedKept"], 1);
            uninstall(&engine, &enc("Read chat aloud")).unwrap();
            let c = engine.config();
            assert!(!groups::exists(&c, "Read chat aloud"));
            assert_eq!(c.actions.actions.len(), 1);
            assert_eq!(c.commands.len(), 1);
            assert_eq!(c.commands[0]["id"], "shared");
        });
    }

    #[test]
    fn create_and_edit_round_trip_with_checks_and_no_lock_claim() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let engine = engine();
            engine.change(|c| {
                groups::create(c, "Viewer requests");
                c.actions
                    .actions
                    .push(crate::edit::new_action("Ask", "Viewer requests"));
            });
            let form = form_for(
                &engine,
                &json!({"kind": "template:create", "itemId": "g:Viewer requests"}),
            )
            .unwrap();
            assert_eq!(form["kind"], "template:create:Viewer requests");
            let field = |key: &str| AUTHOR_KEYS.iter().position(|k| *k == key).unwrap();
            assert_eq!(form["fields"][field("enable")]["key"], "enable");
            assert_eq!(form["fields"].as_array().unwrap().len(), AUTHOR_KEYS.len());
            let changes = json!([
                {"field": field("author"), "value": "Example"},
                {"field": field("category"), "value": 1},
                {"field": field("description"), "value": "Let viewers request songs."},
                {"field": field("icon"), "value": "lucide:music"},
                {"field": field("settings"), "value": "Song limit | limit | integer | 3 | Queue\nRequests open | | boolean | true"},
            ]);
            // Checks and Preview run on the staged values, and save nothing.
            let mut values = author_values(&form, &json!({"changes": changes})).unwrap();
            let checks = staged_checks(
                &engine,
                "template:create:Viewer requests",
                &Value::Object(values.clone()),
            )
            .unwrap();
            assert_eq!(checks["text"], tr("templates.ready_export"), "{checks}");
            let shown = preview(
                &engine,
                "template:create:Viewer requests",
                &Value::Object(values.clone()),
            )
            .unwrap();
            assert!(shown["text"].as_str().unwrap().contains("Song limit: 3"), "{shown}");
            assert!(!groups::is_template(&groups::meta(&engine.config(), "Viewer requests")));
            // A lock can't be claimed here.
            values.insert("settings".into(), "".into());
            let mut claim = stage(&engine.config(), "template:create:Viewer requests", &values)
                .unwrap()
                .meta;
            claim.template.locked = true;
            assert!(groups::claim_problem(&Meta::default(), &claim).is_some());
            // Save draft: made, with an id, switched off.
            let draft = json!({"kind": form["kind"], "changes": changes.as_array().unwrap().iter().cloned()
                .chain([json!({"field": field("enable"), "value": false})]).collect::<Vec<_>>()});
            edit_form(&engine, &draft, false).unwrap();
            let meta = groups::meta(&engine.config(), "Viewer requests");
            assert!(!meta.template.id.is_empty() && meta.template.hide_actions);
            assert_eq!(meta.template.category, "music");
            assert_eq!(
                meta.variables.iter().map(|d| d.name.as_str()).collect::<Vec<_>>(),
                ["limit", "requestsOpen"]
            );
            assert!(groups::template_off(&engine.config(), "Viewer requests"));
            // Edit keeps the id and the keys, and can rename.
            let id = meta.template.id.clone();
            let edit = form_for(
                &engine,
                &json!({"kind": format!("template:edit:{}", enc("Viewer requests"))}),
            )
            .unwrap();
            assert_eq!(
                edit["fields"][field("settings")]["value"],
                "Song limit | limit | integer | 3 | Queue\nRequests open | requestsOpen | boolean | true"
            );
            edit_form(
                &engine,
                &json!({"kind": edit["kind"], "changes": [{"field": field("name"), "value": "Requests"},
                {"field": field("version"), "value": "1.1.0"}]}),
                false,
            )
            .unwrap();
            let meta = groups::meta(&engine.config(), "Requests");
            assert_eq!(
                (meta.template.id.as_str(), meta.template.version.as_str()),
                (id.as_str(), "1.1.0")
            );
            assert!(
                groups::template_off(&engine.config(), "Requests"),
                "the switch follows the rename"
            );
        });
    }

    #[test]
    fn protected_templates_refuse_inspect_edit_export_and_reads() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let engine = engine();
            engine.change(|c| {
                groups::create(c, "Pack");
                let mut action = crate::edit::new_action("Secret", "Pack");
                action.sub_actions.push(crate::edit::new_sub(1002));
                c.actions.actions.push(action);
                let meta = Meta {
                    template: crate::groups::Template {
                        id: format!("{}abc", crate::package::MARKETPLACE_ID_PREFIX),
                        version: "1.0.0".into(),
                        ..Default::default()
                    },
                    ..Default::default()
                };
                c.action_groups
                    .insert("Pack".into(), serde_json::to_value(meta).unwrap());
            });
            let id = enc("Pack");
            let row = &read(&engine, &Value::Null).unwrap()["tables"][0]["rows"][0];
            assert_eq!(row["protected"], true);
            assert_eq!(row["can"]["inspect_actions"], false);
            assert_eq!(row["detailNote"], tr("templates.locked_hint"));
            assert!(act(&engine, &json!({"action": "inspect_actions", "itemId": id})).is_err());
            assert!(form_for(&engine, &json!({"kind": format!("template:edit:{id}")})).is_err());
            assert!(form_for(&engine, &json!({"kind": format!("template:export:{id}")})).is_err());
            assert!(form_for(&engine, &json!({"kind": format!("template:configure:{id}")})).is_ok());
            assert!(crate::package::pack(&engine.config(), "Pack", false).is_err());
            let c = engine.config();
            let action = c.actions.actions[0].id.clone();
            assert!(crate::edit::export_problem(&c, std::slice::from_ref(&action), &[]).is_some());
            let exported = crate::edit::export(&c, std::slice::from_ref(&action), ["", "", "", ""]);
            assert!(!serde_json::to_string(&exported).unwrap().contains("Secret"));
            assert!(super::super::actions::protected_problem(&c, &format!("a:{action}"), "").is_some());
            drop(c);
            let read = crate::core::read::read(&engine, "actions").unwrap();
            assert!(read.to_string().contains("\"protected\":true"));
            assert!(!read.to_string().contains("subActions"));
            // The Actions page never lists it, even when template actions are shown.
            super::super::actions::set_reveal(|r| r.shown = true);
            assert_eq!(super::super::actions::revealable(&engine.config()), 0);
            let tree = super::super::actions::read(&engine, &json!({"domain": "actions", "peek": true})).unwrap();
            assert!(!tree.to_string().contains("g:Pack"));
            super::super::actions::set_reveal(|r| *r = Default::default());
        });
    }

    #[test]
    fn hidden_template_actions_are_revealed_on_request_and_by_inspect() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let engine = engine();
            add(&engine, "Read chat aloud");
            let tree = |engine: &Rc<Engine>| {
                super::super::actions::read(engine, &json!({"domain": "actions"})).unwrap()["actions"]["tree"].clone()
            };
            let shown = tree(&engine);
            assert!(!shown.to_string().contains("g:Read chat aloud"));
            assert_eq!(shown["empty"], tr("actions.hidden_templates"));
            let reveal = shown["buttons"]
                .as_array()
                .unwrap()
                .iter()
                .find(|b| b["id"] == "templates_show")
                .cloned()
                .unwrap();
            assert!(reveal["label"].as_str().unwrap().contains('1'));
            super::super::actions::act(&engine, &json!({"action": "templates_show"})).unwrap();
            let shown = tree(&engine);
            let group = shown["nodes"]
                .as_array()
                .unwrap()
                .iter()
                .find(|n| n["id"] == "g:Read chat aloud")
                .cloned()
                .unwrap();
            assert_eq!(group["pill"], tr("templates.pill"));
            super::super::actions::act(&engine, &json!({"action": "templates_hide"})).unwrap();
            // Inspect actions from Templates: shown, focused once, with the way back.
            let out = act(
                &engine,
                &json!({"action": "inspect_actions", "itemId": enc("Read chat aloud")}),
            )
            .unwrap();
            assert_eq!(out["navigate"], "Actions");
            let shown = tree(&engine);
            assert_eq!(shown["focus"], "g:Read chat aloud");
            assert!(shown["buttons"]
                .as_array()
                .unwrap()
                .iter()
                .any(|b| b["id"] == "templates_back"));
            assert!(tree(&engine)["focus"].is_null(), "focused once");
            let back = super::super::actions::act(&engine, &json!({"action": "templates_back"})).unwrap();
            assert_eq!(back["navigate"], "Templates");
            assert!(!tree(&engine).to_string().contains("g:Read chat aloud"));
        });
    }

    #[test]
    fn settings_lines_keep_unshown_parts_and_make_keys() {
        let before = vec![Def {
            name: "pick".into(),
            label: "Pick".into(),
            kind: Kind::Choice,
            options: vec!["a".into(), "b".into()],
            default: json!("a"),
            presets: vec![],
            accept: String::new(),
            ..Default::default()
        }];
        let parsed = parse_settings(
            "Pick | pick | choice | b | | | a, b\nSong limit | | slider | 5 | | | | 0 | 10 | 1",
            &before,
        )
        .unwrap();
        assert_eq!(parsed[0].default, json!("b"));
        assert_eq!(parsed[1].name, "songLimit");
        assert_eq!(
            (parsed[1].min, parsed[1].max, parsed[1].step),
            (Some(0.0), Some(10.0), Some(1.0))
        );
        assert_eq!(
            setting_line(&parsed[1]),
            "Song limit | songLimit | slider | 5 |  |  |  | 0 | 10 | 1"
        );
        assert!(parse_settings("A | a | nonsense", &[]).is_err());
        assert!(parse_settings("A | a\nB | a", &[]).is_err());
        // Every kind of the registry can be typed.
        for kind in Kind::ALL {
            assert_eq!(kind_named(kind.name()), Some(kind));
        }
    }
}

//! Semantic list models. Presentation adapters choose how to draw cells, not what the values mean.

use crate::engine::Engine;
use crate::i18n::{tr, trf};
pub(super) use crate::model::s as text;
use crate::model::Obj;
use serde_json::{json, Value};
use std::rc::Rc;

fn number(item: &Obj, key: &str) -> u64 {
    item.get(key).and_then(Value::as_u64).unwrap_or(0)
}
fn signed(item: &Obj, key: &str) -> i64 {
    item.get(key).and_then(Value::as_i64).unwrap_or(0)
}
/// A row's or a section's state: how it goes (`Health`) and in words.
pub(super) fn state(health: &str, text: &str) -> Value {
    json!({"health": health, "text": text})
}
pub(super) fn button(id: &str, label: &str, icon: &str) -> Value {
    json!({"id": id, "label": label, "icon": icon})
}
/// A row's buttons, side by side.
pub(super) fn buttons(list: Vec<Value>) -> Value {
    json!({"type": "buttons", "buttons": list})
}
pub(super) fn flag(item: &Obj, key: &str) -> bool {
    item.get(key).and_then(Value::as_bool).unwrap_or(false)
}
pub(super) fn note(icon: &str, text: impl Into<String>) -> Value {
    json!({"icon": icon, "text": text.into()})
}
pub(super) fn column(key: &str, label: &'static str, width: u32) -> Value {
    json!({"key": key, "label": tr(label), "width": width})
}

/// Seconds as a person reads them: `45 s`, `20 min`, `1 h 30 min`.
fn span(seconds: i64) -> String {
    let parts = [(seconds / 3600, "h"), (seconds / 60 % 60, "min"), (seconds % 60, "s")];
    let text = parts
        .iter()
        .filter(|(count, _)| *count > 0)
        .map(|(count, unit)| format!("{count} {unit}"))
        .collect::<Vec<_>>()
        .join(" ");
    if text.is_empty() {
        format!("{seconds} s")
    } else {
        text
    }
}

/// Leaves out the columns no row has anything in, so the ones that say something get their room.
fn drop_empty(columns: &mut Vec<Value>, rows: &mut [Value], keys: &[&str]) {
    for key in keys {
        let Some(at) = columns.iter().position(|column| column["key"] == *key) else {
            continue;
        };
        let used = |row: &Value| !row["cells"][at]["text"].as_str().unwrap_or_default().is_empty();
        if rows.is_empty() || rows.iter().any(used) {
            continue;
        }
        columns.remove(at);
        for row in rows.iter_mut() {
            if let Some(cells) = row["cells"].as_array_mut() {
                cells.remove(at);
            }
        }
    }
}

fn audience(item: &Obj) -> Value {
    let groups = item
        .get("permittedGroups")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        // The built-in groups are saved by their English names.
        .map(|group| match group {
            "Moderators" => tr("lists.commands.mods"),
            "VIPs" => tr("lists.commands.vips"),
            "Subscribers" => tr("lists.commands.subs"),
            group => group,
        })
        .collect::<Vec<_>>()
        .join(", ");
    let users = item.get("permittedUsers").and_then(Value::as_array).map_or(0, Vec::len);
    let mut who = groups;
    if users > 0 {
        let people = trf("lists.commands.people", &[("count", &users.to_string())]);
        who = if who.is_empty() {
            people
        } else {
            format!("{who}, {people}")
        };
    }
    if who.is_empty() {
        note("users", tr("lists.commands.everyone"))
    } else if number(item, "grantType") == 1 {
        note("shield-off", trf("lists.commands.all_but", &[("who", &who)]))
    } else {
        note("shield", who)
    }
}

/// Whether the core has a list model for this page; others are read as raw domains.
pub fn supports(domain: &str) -> bool {
    matches!(
        domain,
        "commands" | "timers" | "files" | "stream_apps" | "servers" | "log"
    ) || super::accounts::supports(domain)
        || super::actions::supports(domain)
        || super::templates::supports(domain)
        || super::chat::supports(domain)
        || super::pages::supports(domain)
        || super::overlays::supports(domain)
        || super::overlay_generator::supports(domain)
        || super::polls::supports(domain)
        || super::moderation::supports(domain)
        || super::stream::supports(domain)
        || super::sections::supports(domain)
        || super::rewards::supports(domain)
        || super::sounds::supports(domain)
        || super::setup::supports(domain)
        || matches!(domain, "ai_assistant" | "command_palette")
}

/// The crash report's trail: the page the frontend opened last, noted when it changes. Whether the
/// page was just opened (it wasn't the one shown before).
fn note_page(domain: &str) -> bool {
    // Only the sidebar's pages count: a dialog's or a popup's read says nothing about the page behind it.
    if super::navigation::page_of(domain).is_none() {
        return false;
    }
    // The Chat and Stream pages show viewer counts: the platforms are asked for them while one is open.
    crate::host::set_viewers_visible(matches!(domain, "chat" | "stream"));
    crate::host::set_chat_visible(domain == "chat");
    thread_local! {
        static SHOWN: std::cell::RefCell<(u64, String)> = const { std::cell::RefCell::new((0, String::new())) };
    }
    // Opening the Stream page reads the platforms again (re-reads while it stays open don't). A new
    // window opens its first page again, though the last one closed on it.
    let now = (crate::host::windows_closed(), domain.to_owned());
    let opened = SHOWN.with_borrow_mut(|shown| std::mem::replace(shown, now.clone()) != now);
    if opened {
        super::obs_studio::visible(domain == "stream");
    }
    if opened && domain == "stream" {
        super::stream::opened();
    }
    #[cfg(not(test))]
    {
        static LAST: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());
        let Ok(mut last) = LAST.lock() else { return opened };
        if *last != domain {
            *last = domain.to_owned();
            crate::crash::step(&format!("opened page {domain}"));
            crate::crash::fact("Page", domain);
        }
    }
    opened
}

/// A request's own filters (the log's level and search) on top of the domain.
pub fn read_request(engine: &Rc<Engine>, request: &Value) -> Result<Value, String> {
    let domain = request["domain"].as_str().unwrap_or_default();
    // An assistant's read (`peek`, from MCP) only looks: the window's tab, the viewer polling and what a
    // page starts when it opens stay as the window left them.
    // The window's look ahead (`ahead`) builds the same page but starts nothing yet.
    if request["peek"] != true && request["ahead"] != true {
        open_page(engine, domain);
    }
    let mut model = read_model(engine, domain, request)?;
    // An empty list says what is missing with its page's own icon (of no use to an assistant).
    if let Some(icon) = super::navigation::icon_of(domain).filter(|_| request["peek"] != true) {
        if model["empty"].is_string() {
            model["emptyIcon"] = icon.into();
        }
        for table in model["tables"].as_array_mut().into_iter().flatten() {
            if table["empty"].is_string() {
                table["emptyIcon"] = icon.into();
            }
        }
    }
    Ok(model)
}

/// What opening a page starts: viewer counts, a reload of the platforms' rewards or stream, the sound
/// watcher and the tab the next window opens on. After a look ahead (a press that may not become a
/// click) the window sends this once the page is chosen.
pub fn open_page(engine: &Rc<Engine>, domain: &str) {
    if note_page(domain) {
        match domain {
            "rewards" => super::rewards::opened(engine),
            "stream" => super::stream::refresh_if_due(engine),
            "chat" => engine.twitch_check_pin(),
            _ => {}
        }
    }
    super::sounds::opened(domain);
    // Remembered for the next window, quietly: a "config" change here would make this page read again.
    if let Some(page_id) = super::navigation::page_of(domain) {
        engine.change_window(|window| {
            window.tab != page_id && {
                window.tab = page_id.to_owned();
                true
            }
        });
    }
}

/// The model a request asks for, with no page-open effects.
fn read_model(engine: &Rc<Engine>, domain: &str, request: &Value) -> Result<Value, String> {
    if domain == "log" {
        return Ok(super::log::read(request));
    }
    if domain == "chat" {
        return super::chat::read(engine, request);
    }
    if domain == "ai_assistant" {
        return Ok(super::ai_assistant::read(engine, &request["view"]));
    }
    if domain == "command_palette" {
        return Ok(super::command_palette::read(engine, &request["view"]));
    }
    if super::setup::supports(domain) {
        return Ok(super::setup::read(engine, &request["view"]));
    }
    if super::overlay_generator::supports(domain) {
        return super::overlay_generator::read(engine, &request["view"]);
    }
    // The local overlay generator opened inside the Overlays page.
    let generating = request["view"]["overlay_generator"]
        .as_str()
        .filter(|id| !id.is_empty());
    if let (super::overlays::DOMAIN, Some(draft)) = (domain, generating) {
        let mut view = request["view"].clone();
        if view["draftId"].is_null() && draft != "new" {
            view["draftId"] = draft.into();
        }
        let generator = super::overlay_generator::read(engine, &view)?;
        return Ok(json!({"domain": super::overlays::DOMAIN, "overlayGenerator": generator}));
    }
    // An overlay's own page: opened from the Overlays list, or asked by its group (`overlay:<group>`).
    let opened = request["view"]["overlay"].as_str().filter(|id| !id.is_empty());
    if let (super::overlays::DOMAIN, Some(id)) = (domain, opened) {
        let tab = request["view"]["overlayTab"].as_str().unwrap_or_default();
        let file_id = request["view"]["fileId"].as_str();
        return super::overlays::page_with_file(engine, id, tab, file_id, request["peek"] == true);
    }
    if let Some(group) = domain.strip_prefix("overlay:") {
        let id = super::overlays::first_page(engine, group)?;
        return super::overlays::page_with(
            engine,
            &id,
            request["tab"].as_str().unwrap_or_default(),
            request["peek"] == true,
        );
    }
    if super::actions::supports(domain) {
        return super::actions::read(engine, request);
    }
    if super::templates::supports(domain) {
        return super::templates::read(engine, &request["view"]);
    }
    if domain == "group_members" {
        return super::pages::group_members(engine, request["itemId"].as_str().unwrap_or_default());
    }
    if domain == "user_card" {
        return super::pages::user_card(engine, request["itemId"].as_str().unwrap_or_default());
    }
    if super::sounds::supports(domain) {
        return super::sounds::read_with(engine, &request["view"]);
    }
    if super::pages::supports(domain) {
        return super::pages::read_with(engine, domain, &request["view"]);
    }
    if super::moderation::supports(domain) {
        return if request["view"].is_object() {
            super::moderation::read_tab(engine, &request["view"])
        } else {
            super::moderation::read(engine)
        };
    }
    if domain == "accounts" && request["view"]["tab"].is_string() {
        // One platform's workspace under the five tabs; without a tab, the page reads as it used to.
        return Ok(super::accounts::read_view(
            engine,
            &request["view"],
            request["peek"] == true,
        ));
    }
    if super::accounts::supports(domain) {
        // A peek (an assistant's read) starts no profile lookup and writes no file.
        return super::accounts::read_with(engine, domain, request["peek"] == true);
    }
    if domain == "integrations" && super::integrations::wants_view(&request["view"]) {
        return Ok(super::integrations::read_view(engine, &request["view"]));
    }
    if super::stream::supports(domain) {
        return super::stream::read_request(engine, request);
    }
    read(engine, domain)
}

pub fn read(engine: &Rc<Engine>, domain: &str) -> Result<Value, String> {
    if super::templates::supports(domain) {
        return super::templates::read(engine, &Value::Null);
    }
    if super::setup::supports(domain) {
        return Ok(super::setup::read(engine, &Value::Null));
    }
    if super::moderation::supports(domain) {
        return super::moderation::read(engine);
    }
    if super::overlay_generator::supports(domain) {
        return super::overlay_generator::read(engine, &Value::Null);
    }
    if super::overlays::supports(domain) {
        return super::overlays::read(engine, domain);
    }
    if super::polls::supports(domain) {
        return super::polls::read(engine);
    }
    if super::stream::supports(domain) {
        return super::stream::read(engine, true);
    }
    if super::chat::supports(domain) {
        return super::chat::read(engine, &serde_json::json!({}));
    }
    if super::accounts::supports(domain) {
        return super::accounts::read(engine, domain);
    }
    if super::pages::supports(domain) {
        return super::pages::read(engine, domain);
    }
    if super::sections::supports(domain) {
        return super::sections::read(engine, domain);
    }
    if super::rewards::supports(domain) {
        return super::rewards::read(engine);
    }
    if super::sounds::supports(domain) {
        return super::sounds::read(engine);
    }
    let kinds: &[&str] = match domain {
        "commands" => &["command"],
        "timers" => &["timer"],
        "files" => &["file_watcher", "file_tail"],
        "stream_apps" => &["obs_connection", "slobs_connection"],
        "servers" => &["server_settings", "websocket_client", "websocket_server"],
        _ => return Err(format!("no list model for {domain}")),
    };
    let tables = kinds
        .iter()
        .filter(|kind| match **kind {
            "obs_connection" => engine.uses("obs"),
            "slobs_connection" => engine.uses("slobs"),
            _ => true,
        })
        .map(|kind| table(engine, kind))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(json!({"domain": domain, "tables": tables}))
}

fn found(path: &str) -> Value {
    let (health, key) = if path.trim().is_empty() {
        ("off", "lists.not_set")
    } else if std::path::Path::new(path.trim()).exists() {
        ("up", "lists.found")
    } else {
        ("down", "lists.missing")
    };
    json!({"health": health, "text": tr(key)})
}

fn table(engine: &Rc<Engine>, kind: &str) -> Result<Value, String> {
    if kind == "server_settings" {
        return Ok(super::settings::model(&engine.config()));
    }
    if matches!(kind, "obs_connection" | "slobs_connection") {
        return super::connections::table(engine, kind);
    }
    let config = engine.config();
    let (empty, title, guide, columns, rows) = match kind {
        "command" => {
            let columns = vec![
                column("enabled", "lists.on", 52),
                column("name", "lists.commands.name", 160),
                column("command", "lists.commands.commands", 200),
                column("who", "lists.commands.who", 140),
                column("sources", "lists.commands.sources", 100),
                column("cooldown", "lists.commands.cooldown", 120),
                column("group", "lists.commands.group", 120),
            ];
            let rows = config.commands.iter().map(|item| {
                let sources = number(item, "sources");
                let mut platforms = Vec::new();
                for (source, bit) in crate::automation::entities::SOURCES {
                    let platform = source.split(' ').next().unwrap_or_default().to_lowercase();
                    if sources & bit != 0 && !platforms.contains(&platform) { platforms.push(platform); }
                }
                let cooldown = match (number(item, "globalCooldown"), number(item, "userCooldown")) {
                    (0, 0) => String::new(),
                    (all, 0) => trf("lists.commands.cooldown_all", &[("time", &span(all as i64))]),
                    (0, each) => trf("lists.commands.cooldown_each", &[("time", &span(each as i64))]),
                    (all, each) => trf("lists.commands.cooldown_both", &[("all", &span(all as i64)), ("each", &span(each as i64))]),
                };
                json!({"id": text(item, "id"), "name": text(item, "name"), "enabled": flag(item, "enabled"), "cells": [flag(item, "enabled"), text(item, "name"), crate::commands::aliases(item).join(", "), audience(item), {"platforms": platforms}, note("timer", cooldown), note("folder", text(item, "group"))]})
            }).collect::<Vec<_>>();
            ("lists.commands.empty", "lists.commands.what", "", columns, rows)
        }
        "timer" => {
            let mut columns = vec![
                column("enabled", "lists.on", 52),
                column("name", "lists.timers.name", 200),
                column("interval", "lists.timers.interval", 130),
                column("repeat", "lists.timers.repeat", 120),
                column("lines", "lists.timers.lines", 120),
                column("counter", "lists.timers.runs", 100),
                column("actions", "automation.timer_actions", 220),
                column("group", "lists.timers.group", 120),
            ];
            let mut rows = config.timers.iter().map(|item| {
                let random = flag(item, "randomInterval");
                let interval = span(signed(item, "interval"));
                let every = if random { trf("lists.timers.every_random", &[("min", &interval), ("max", &span(signed(item, "upperInterval")))]) } else { interval };
                let lines = signed(item, "lines");
                let linked = crate::core::timers::linked(&config, text(item, "id"));
                let actions = config.actions.actions.iter().filter(|a| linked.contains(&a.id))
                    .map(|a| a.name.as_str()).collect::<Vec<_>>().join(", ");
                json!({"id": text(item, "id"), "name": text(item, "name"), "enabled": flag(item, "enabled"), "cells": [flag(item, "enabled"), text(item, "name"), note(if random { "shuffle" } else { "timer" }, every), note(if flag(item, "repeat") { "repeat" } else { "play" }, tr(if flag(item, "repeat") { "lists.timers.repeats" } else { "lists.timers.once" })), note("message-square", if lines > 0 { trf("lists.timers.lines_count", &[("count", &lines.to_string())]) } else { String::new() }), note("hash", signed(item, "counter").to_string()), actions, note("folder", text(item, "group"))]})
            }).collect::<Vec<_>>();
            drop_empty(&mut columns, &mut rows, &["lines", "group"]);
            ("lists.timers.empty", "lists.timers.what", "", columns, rows)
        }
        "file_watcher" => {
            let columns = vec![
                column("enabled", "lists.on", 52),
                column("name", "lists.watchers.name", 180),
                column("state", "lists.state", 120),
                column("folderPath", "lists.watchers.folder", 300),
                column("filter", "lists.watchers.filter", 100),
                column("subfolders", "lists.watchers.subfolders", 140),
            ];
            let rows = config.file_watchers.iter().map(|item| {
                let path = text(item, "folderPath");
                let state = found(path);
                let filter = text(item, "filter");
                let subfolders = flag(item, "includeSubdirectories");
                let mut badges = Vec::new();
                if !filter.is_empty() {
                    badges.push(json!({"icon": "filter", "text": filter}));
                }
                if subfolders {
                    badges.push(json!({"icon": "folder-tree", "text": "", "tip": tr("lists.watchers.with_subfolders")}));
                }
                json!({
                    "id": text(item, "id"),
                    "name": text(item, "name"),
                    "enabled": flag(item, "enabled"),
                    "health": state["health"],
                    "healthTip": state["text"],
                    "detail": path,
                    "badges": badges,
                    "cells": [flag(item, "enabled"), text(item, "name"), state, path, filter, note("folder-tree", if subfolders { tr("lists.watchers.with_subfolders") } else { "" })]
                })
            }).collect();
            (
                "lists.watchers.empty",
                "lists.watchers.title",
                "lists.watchers.guide",
                columns,
                rows,
            )
        }
        "file_tail" => {
            let columns = vec![
                column("enabled", "lists.on", 52),
                column("name", "lists.tails.name", 200),
                column("state", "lists.state", 120),
                column("filePath", "lists.tails.file", 400),
            ];
            let rows = config
                .file_tails
                .iter()
                .map(|item| {
                    let path = text(item, "filePath");
                    let state = found(path);
                    json!({
                        "id": text(item, "id"),
                        "name": text(item, "name"),
                        "enabled": flag(item, "enabled"),
                        "health": state["health"],
                        "healthTip": state["text"],
                        "detail": path,
                        "cells": [flag(item, "enabled"), text(item, "name"), state, path]
                    })
                })
                .collect();
            (
                "lists.tails.empty",
                "lists.tails.title",
                "lists.tails.guide",
                columns,
                rows,
            )
        }
        "websocket_client" => {
            let columns = vec![
                column("autoConnect", "lists.on_start", 72),
                column("name", "lists.clients.name", 200),
                column("endpoint", "lists.clients.endpoint", 320),
                column("retry", "lists.reconnect", 140),
            ];
            let rows = config.websockets.connections.iter().map(|item| {
                let retry_on = flag(item, "reconnectOnDisconnect");
                let retry_secs = item.get("retryInterval").and_then(Value::as_u64).unwrap_or(5);
                let retry = if retry_on {
                    note("refresh-cw", trf("lists.retry_every", &[("seconds", &retry_secs.to_string())]))
                } else {
                    note("circle-off", tr("lists.no_retry"))
                };
                let retry_badge = if retry_on {
                    json!({"icon": "refresh-cw", "text": format!("{retry_secs}s"), "tip": trf("lists.retry_every", &[("seconds", &retry_secs.to_string())])})
                } else {
                    json!({"icon": "circle-off", "text": "", "tip": tr("lists.no_retry")})
                };
                json!({
                    "id": text(item, "id"),
                    "name": text(item, "name"),
                    "enabled": flag(item, "autoConnect"),
                    "switchOnly": true,
                    "icon": "network",
                    "detail": text(item, "endpoint"),
                    "badges": [retry_badge],
                    "cells": [flag(item, "autoConnect"), text(item, "name"), text(item, "endpoint"), retry]
                })
            }).collect();
            (
                "lists.clients.empty",
                "lists.servers.ws_clients_title",
                "",
                columns,
                rows,
            )
        }
        "websocket_server" => {
            let columns = vec![
                column("autoStart", "lists.on_start", 72),
                column("name", "lists.custom_servers.name", 200),
                column("address", "lists.custom_servers.address", 400),
            ];
            let rows = config
                .websockets
                .servers
                .iter()
                .map(|item| {
                    let address = format!(
                        "ws://{}:{}{}",
                        text(item, "address"),
                        number(item, "port"),
                        text(item, "endpoint")
                    );
                    json!({
                        "id": text(item, "id"),
                        "name": text(item, "name"),
                        "enabled": flag(item, "autoStart"),
                        "icon": "server",
                        "detail": address,
                        "cells": [flag(item, "autoStart"), text(item, "name"), address]
                    })
                })
                .collect();
            (
                "lists.custom_servers.empty",
                "lists.servers.ws_servers_title",
                "",
                columns,
                rows,
            )
        }
        _ => return Err(format!("no list model for {kind}")),
    };
    let what = crate::automation::entities::title(kind);
    // The icon beside a section's heading, as the production page draws it.
    let icon = match kind {
        "file_watcher" => "folder-open",
        "file_tail" => "scroll-text",
        "websocket_client" => "network",
        "websocket_server" => "server",
        _ => "",
    };
    let cards = matches!(
        kind,
        "file_watcher" | "file_tail" | "websocket_client" | "websocket_server"
    );
    let mut model = json!({
        "kind": kind,
        "title": tr(title),
        "what": what,
        "guide": if guide.is_empty() { "" } else { tr(guide) },
        "columns": columns,
        "rows": rows,
        "empty": tr(empty),
        "search": matches!(kind, "command" | "timer"),
        "showTitle": cards,
        "actions": if kind == "websocket_client" { vec!["add","edit","delete"] } else { vec!["add","edit","toggle","delete"] }
    });
    if cards {
        model["presentation"] = "cards".into();
        model["headerAdd"] = true.into();
    }
    if matches!(kind, "command" | "timer") {
        model["addTop"] = true.into();
        model["strip"] = true.into();
        // Grouped by category: one band a group, its switch for all of them.
        let (items, what, id) = if kind == "command" {
            (&config.commands, "commands", "commands.command")
        } else {
            (&config.timers, "timers", "timers.timer")
        };
        let groups = match model["rows"].as_array_mut() {
            Some(rows) => super::table::categories(&config, rows, what, items),
            None => None,
        };
        model["columns"][0]["role"] = "switch".into();
        drop(config);
        super::table::decorate(engine, &mut model, id, groups);
    }
    if !icon.is_empty() {
        model["icon"] = icon.into();
    }
    Ok(model)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn viewer_counts_are_polled_only_while_the_chat_page_is_open() {
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        note_page("chat");
        assert!(crate::host::viewers_visible());
        // A dialog's or a popup's read doesn't leave the page.
        note_page("user_card");
        assert!(crate::host::viewers_visible());
        note_page("timers");
        assert!(!crate::host::viewers_visible());
        note_page("chat");
        crate::host::detach();
        assert!(!crate::host::viewers_visible());
    }

    #[test]
    fn list_models_keep_platform_masks_signed_intervals_and_file_health() {
        let config = crate::Config {
            commands: vec![json!({"id":"c","name":"command","enabled":true,"sources":6292481})
                .as_object()
                .unwrap()
                .clone()],
            timers: vec![
                json!({"id":"t","interval":-3,"upperInterval":9,"randomInterval":true,"counter":-2})
                    .as_object()
                    .unwrap()
                    .clone(),
            ],
            file_watchers: vec![json!({"id":"w","folderPath":""}).as_object().unwrap().clone()],
            file_tails: vec![json!({"id":"f","filePath":file!()}).as_object().unwrap().clone()],
            ..Default::default()
        };
        let engine = Engine::new(std::sync::Arc::new(tokio::sync::watch::channel(config).0), |_| {});
        let commands = read(&engine, "commands").unwrap();
        assert_eq!(
            commands["tables"][0]["rows"][0]["cells"][4]["platforms"],
            json!(["twitch", "youtube", "kick", "tiktok"])
        );
        let timers = read(&engine, "timers").unwrap();
        assert!(timers["tables"][0]["rows"][0]["cells"][2]["text"]
            .as_str()
            .unwrap()
            .contains("-3"));
        let files = read(&engine, "files").unwrap();
        assert_eq!(files["tables"][0]["rows"][0]["cells"][2]["health"], "off");
        assert_eq!(files["tables"][1]["rows"][0]["cells"][2]["health"], "up");
        // Each section heading carries the icon the production page draws.
        assert_eq!(files["tables"][0]["icon"], "folder-open");
        assert_eq!(files["tables"][1]["icon"], "scroll-text");
        assert_eq!(read(&engine, "servers").unwrap()["tables"][0]["brand"], "streamerbot");
        assert_eq!(read(&engine, "servers").unwrap()["tables"][1]["icon"], "network");
        assert_eq!(read(&engine, "servers").unwrap()["tables"][2]["icon"], "server");
        assert!(!read(&engine, "servers").unwrap()["tables"][1]["actions"]
            .as_array()
            .unwrap()
            .contains(&json!("toggle")));
        assert!(read(&engine, "servers").unwrap()["tables"][2]["actions"]
            .as_array()
            .unwrap()
            .contains(&json!("toggle")));
    }

    #[test]
    fn reading_a_page_request_records_the_tab_in_window_state() {
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(json!({"actions": []}));
            assert_eq!(engine.config().window.tab, "");

            let _ = read_request(&engine, &json!({"domain": "settings"})).unwrap();
            assert_eq!(engine.config().window.tab, "Settings");

            let _ = read_request(&engine, &json!({"domain": "chat"})).unwrap();
            assert_eq!(engine.config().window.tab, "Chat");

            // Non-top-level views (dialogs, member popups) do not change the active tab
            let _ = read_request(&engine, &json!({"domain": "group_members", "itemId": "test"}));
            assert_eq!(engine.config().window.tab, "Chat");
        });
    }

    #[test]
    fn an_mcp_read_keeps_the_remembered_tab_and_viewer_polling() {
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(json!({"actions": []}));
            let _ = read_request(&engine, &json!({"domain": "chat"})).unwrap();
            assert_eq!(engine.config().window.tab, "Chat");
            assert!(crate::host::viewers_visible());

            let model = read_request(&engine, &json!({"domain": "community", "peek": true})).unwrap();
            assert_eq!(model["domain"], "community");
            assert_eq!(engine.config().window.tab, "Chat");
            assert!(crate::host::viewers_visible());

            // The window's own read still moves both.
            let _ = read_request(&engine, &json!({"domain": "community"})).unwrap();
            assert_eq!(engine.config().window.tab, "Community");
            assert!(!crate::host::viewers_visible());
        });
    }

    // A press on a page in the navigation reads it ahead; once read ahead, Chat looked opened (its
    // viewer polling went on, the next window's tab moved) before the click, and the page on screen was
    // read again for nothing.
    #[test]
    fn a_page_read_ahead_opens_only_when_chosen() {
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(json!({"actions": []}));
            let _ = read_request(&engine, &json!({"domain": "community"})).unwrap();
            let model = read_request(&engine, &json!({"domain": "chat", "ahead": true})).unwrap();
            assert_eq!(model["domain"], "chat");
            assert_eq!(engine.config().window.tab, "Community");
            assert!(!crate::host::viewers_visible());

            open_page(&engine, "chat");
            assert_eq!(engine.config().window.tab, "Chat");
            assert!(crate::host::viewers_visible());
        });
    }

    // Closing the window on Chat and opening it again on Chat once skipped what opening Chat starts (the
    // Twitch pin check, which had stopped with the window), so a pin taken down meanwhile stayed shown.
    #[test]
    fn a_new_window_opens_its_first_page_again_and_only_the_chat_counts_as_the_chat() {
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        note_page("chat");
        assert!(!note_page("chat"), "a re-read of the page shown isn't an opening");
        assert!(crate::host::chat_visible());
        crate::host::detach();
        assert!(!crate::host::chat_visible() && !crate::host::viewers_visible());
        assert!(note_page("chat"), "the next window's first page opens again");
        assert!(note_page("stream"));
        assert!(
            crate::host::viewers_visible() && !crate::host::chat_visible(),
            "Stream shows no pins"
        );
    }
}

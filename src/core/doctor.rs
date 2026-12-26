//! The setup checkup: one read-only snapshot of what is set up and found on this computer
//! (`setup_overview`), and one list of what is wrong with it and how to fix it (`doctor`). Quick
//! Configure's last step and the MCP server read the same functions.
//!
//! Nothing here opens a socket, starts a login or writes a file: it reads the settings, the live state
//! the engine already holds and a few known local files (OBS's and Pear Desktop's own settings).
//! Passwords found in those files never leave this module.

use crate::{
    agents::Places,
    engine::Engine,
    model::{s, Obj},
    Config,
};
use serde_json::{json, Value};
#[cfg(test)]
use std::path::Path;
use std::path::PathBuf;
use std::rc::Rc;

/// What `doctor` can be narrowed to.
pub const SCOPES: &[&str] = &[
    "all",
    "accounts",
    "obs",
    "overlays",
    "automations",
    "servers",
    "agents",
    "integrations",
];

/// Severity order: what needs fixing first.
const ORDER: &[&str] = &["blocker", "warning", "info", "ok"];

/// One check's result, in the shape the window's rows and MCP share.
fn check(code: &str, severity: &'static str, category: &'static str, label: &str, text: &str, tip: &str) -> Value {
    let health = match severity {
        "blocker" => "down",
        "warning" => "attention",
        "info" => "standby",
        _ => "up",
    };
    json!({"id": code, "code": code, "severity": severity, "category": category, "label": label,
        "state": {"health": health, "text": text, "tip": tip}})
}

/// Gives a check its own id (the same code can hold for several items) and what it is about.
fn about(mut item: Value, id: String, target: Value) -> Value {
    item["id"] = id.into();
    item["target"] = target;
    item
}

fn fixes(mut item: Value, ui: Value, mcp: Value) -> Value {
    if !ui.is_null() {
        item["uiFix"] = ui;
    }
    if !mcp.is_null() {
        item["mcpFix"] = mcp;
    }
    item
}

fn on(o: &Obj, key: &str) -> bool {
    o.get(key).and_then(Value::as_bool).unwrap_or(false)
}

/// Visits every sub-action of `list`, nested ones (in Ifs, groups) too, without allocating a Vec.
fn visit_subs<'a>(list: &'a [Obj], f: &mut impl FnMut(&'a Obj)) {
    for sub in list {
        f(sub);
        if let Some(kids) = sub.get("subActions").and_then(Value::as_array) {
            visit_sub_values(kids, f);
        }
    }
}

fn visit_sub_values<'a>(list: &'a [Value], f: &mut impl FnMut(&'a Obj)) {
    for value in list {
        if let Some(sub) = value.as_object() {
            f(sub);
            if let Some(kids) = sub.get("subActions").and_then(Value::as_array) {
                visit_sub_values(kids, f);
            }
        }
    }
}

/// The category of a sub-action type from `types.rs`: `OBS Studio/Scenes`, `Streamlabs Desktop`...
fn sub_category(code: u32) -> &'static str {
    crate::types::SUB_ACTION_INFO
        .binary_search_by_key(&code, |info| info.0)
        .ok()
        .map(|at| crate::types::SUB_ACTION_INFO[at].2)
        .unwrap_or_default()
}

/// The groups that have pages: the overlays.
pub fn overlay_groups(c: &Config) -> Vec<String> {
    let mut out: Vec<String> = c
        .action_groups
        .keys()
        .filter(|g| crate::groups::has_overlay(c, g))
        .cloned()
        .collect();
    out.sort();
    out
}

/// The mistakes in how things refer to each other, which need no live state to find: an action that
/// nothing starts, a sub-action running an action that is gone, a command that does nothing...
pub fn structure(c: &Config, overlays: &[String]) -> Vec<Value> {
    let mut out = Vec::new();
    let actions = &c.actions.actions;
    let action_ids: std::collections::HashSet<&str> = actions.iter().map(|a| a.id.as_str()).collect();
    let queue_ids: std::collections::HashSet<&str> = c.actions.queues.iter().map(|q| s(q, "id")).collect();
    let command_ids: std::collections::HashSet<&str> = c.commands.iter().map(|x| s(x, "id")).collect();
    let timer_ids: std::collections::HashSet<&str> = c.timers.iter().map(|x| s(x, "id")).collect();
    let obs_ids: Vec<&str> = c.obs.connections.iter().map(|x| s(x, "id")).collect();
    let slobs_ids: Vec<&str> = c.slobs.connections.iter().map(|x| s(x, "id")).collect();
    // Who runs which action, besides its own triggers.
    let mut run_targets: std::collections::HashSet<&str> = std::collections::HashSet::new();
    let mut command_triggers: std::collections::HashSet<&str> = std::collections::HashSet::new();
    let mut timer_triggers: std::collections::HashSet<&str> = std::collections::HashSet::new();
    for action in actions {
        visit_subs(&action.sub_actions, &mut |sub| {
            let target = s(sub, "actionId");
            if !target.is_empty() {
                run_targets.insert(target);
            }
        });
        for t in action
            .triggers
            .iter()
            .filter(|t| t.get("enabled").and_then(Value::as_bool) != Some(false))
        {
            match crate::edit::kind(t) {
                401 => {
                    command_triggers.insert(s(t, "commandId"));
                }
                701 => {
                    timer_triggers.insert(s(t, "timerId"));
                }
                _ => {}
            }
        }
    }
    let connected: std::collections::HashSet<&str> = overlays
        .iter()
        .map(String::as_str)
        .filter(|g| crate::groups::listed(c, g))
        .collect();
    for action in actions {
        let target = || json!({"what": "action", "id": action.id, "name": action.name});
        let patch = |field: &str| json!({"tool": "patch_entity", "what": "action", "id": action.id, "field": field});
        if action.enabled
            && action.triggers.is_empty()
            && !run_targets.contains(action.id.as_str())
            && !connected.contains(action.group.as_str())
        {
            out.push(fixes(
                about(
                    check(
                        "action_no_triggers",
                        "warning",
                        "automations",
                        &action.name,
                        "Nothing starts this action",
                        "It has no triggers and no other action or overlay runs it. Add a trigger, or run it from another action.",
                    ),
                    format!("action_no_triggers:{}", action.id),
                    target(),
                ),
                json!({"page": "Actions", "itemId": action.id}),
                patch("triggers"),
            ));
        }
        if action.enabled && action.sub_actions.is_empty() {
            out.push(fixes(
                about(
                    check(
                        "action_no_subactions",
                        "warning",
                        "automations",
                        &action.name,
                        "This action does nothing",
                        "It has no sub-actions. Add a step, such as a chat message.",
                    ),
                    format!("action_no_subactions:{}", action.id),
                    target(),
                ),
                json!({"page": "Actions", "itemId": action.id}),
                patch("subActions"),
            ));
        }
        if let Some(queue) = action.queue.as_deref() {
            if !queue.is_empty() && queue != crate::engine::DEFAULT_QUEUE && !queue_ids.contains(queue) {
                out.push(fixes(
                    about(
                        check(
                            "action_missing_queue",
                            "warning",
                            "automations",
                            &action.name,
                            "Its queue is gone",
                            "The queue this action uses no longer exists. Pick another queue, or the default one.",
                        ),
                        format!("action_missing_queue:{}", action.id),
                        target(),
                    ),
                    json!({"page": "Actions", "itemId": action.id}),
                    json!({"tool": "patch_entity", "what": "action", "id": action.id, "patch": {"queue": crate::engine::DEFAULT_QUEUE}}),
                ));
            }
        }
        visit_subs(&action.sub_actions, &mut |sub| {
            let wanted = s(sub, "actionId");
            if !wanted.is_empty() && !action_ids.contains(wanted) {
                let code = crate::edit::kind(sub) as u32;
                let blocker = code == 4;
                out.push(fixes(
                    about(
                        check(
                            "subaction_missing_action",
                            if blocker { "blocker" } else { "warning" },
                            "automations",
                            &action.name,
                            "A step names an action that is gone",
                            "Pick an existing action in that step, or remove the step.",
                        ),
                        format!("subaction_missing_action:{}:{}", action.id, s(sub, "id")),
                        json!({"what": "action", "id": action.id, "name": action.name, "subActionId": s(sub, "id"), "missing": wanted}),
                    ),
                    json!({"page": "Actions", "itemId": action.id}),
                    patch("subActions"),
                ));
            }
            let connection = s(sub, "connectionId");
            if connection.is_empty() {
                return;
            }
            let code = crate::edit::kind(sub) as u32;
            let category = sub_category(code);
            let (app, known, kind) = if category.starts_with("OBS Studio") {
                ("OBS Studio", &obs_ids, "obs_connection")
            } else if category.starts_with("Streamlabs Desktop") {
                ("Streamlabs Desktop", &slobs_ids, "slobs_connection")
            } else {
                return;
            };
            if !known.contains(&connection) {
                out.push(fixes(
                    about(
                        check(
                            "subaction_missing_connection",
                            "warning",
                            "obs",
                            &action.name,
                            &format!("A step uses a {app} connection that is gone"),
                            "Pick an existing connection in that step, or add it again in Stream Apps.",
                        ),
                        format!("subaction_missing_connection:{}:{}", action.id, s(sub, "id")),
                        json!({"what": "action", "id": action.id, "name": action.name, "subActionId": s(sub, "id"), "kind": kind, "missing": connection}),
                    ),
                    json!({"page": "Stream Apps"}),
                    json!({"tool": "get", "what": kind}),
                ));
            }
        });
        for t in &action.triggers {
            let (code, field, list, what) = match crate::edit::kind(t) {
                401 => (401, "commandId", &command_ids, "command"),
                701 => (701, "timerId", &timer_ids, "timer"),
                _ => continue,
            };
            let wanted = s(t, field);
            if !list.contains(wanted) {
                out.push(fixes(
                    about(
                        check(
                            &format!("trigger_missing_{what}"),
                            "warning",
                            "automations",
                            &action.name,
                            &format!("A trigger names a {what} that is gone"),
                            &format!("Pick an existing {what} in that trigger, or remove it."),
                        ),
                        format!("trigger_missing_{what}:{}:{}", action.id, s(t, "id")),
                        json!({"what": "action", "id": action.id, "name": action.name, "triggerId": s(t, "id"), "code": code, "missing": wanted}),
                    ),
                    json!({"page": "Actions", "itemId": action.id}),
                    patch("triggers"),
                ));
            }
        }
    }
    // Commands.
    let mut aliases: std::collections::HashMap<String, Vec<(&str, &str)>> = Default::default();
    for command in &c.commands {
        if command.get("enabled").and_then(Value::as_bool) == Some(false) {
            continue;
        }
        let (id, name) = (s(command, "id"), s(command, "name"));
        let target = || json!({"what": "command", "id": id, "name": name});
        if s(command, "response").trim().is_empty() && !command_triggers.contains(id) {
            out.push(fixes(
                about(
                    check(
                        "command_does_nothing",
                        "warning",
                        "automations",
                        name,
                        "This command does nothing",
                        "It has no reply and no action has a Command Triggered trigger for it. Give it a reply, or add the trigger to an action.",
                    ),
                    format!("command_does_nothing:{id}"),
                    target(),
                ),
                json!({"page": "Commands", "itemId": id}),
                json!({"tool": "patch_entity", "what": "command", "id": id, "field": "response"}),
            ));
        }
        if command.get("sources").and_then(Value::as_u64) == Some(0) {
            out.push(fixes(
                about(
                    check(
                        "command_no_sources",
                        "warning",
                        "automations",
                        name,
                        "This command listens nowhere",
                        "No platform is ticked, so no chat message runs it. Tick the platforms it should answer on.",
                    ),
                    format!("command_no_sources:{id}"),
                    target(),
                ),
                json!({"page": "Commands", "itemId": id}),
                json!({"tool": "patch_entity", "what": "command", "id": id, "patch": {"sources": crate::core::quick::PLATFORMS.iter().map(|p| p.1).sum::<u64>()}}),
            ));
        }
        // Regex commands match by pattern: only plain aliases can collide.
        if command.get("mode").and_then(Value::as_u64).unwrap_or(0) == 0 {
            let case = on(command, "caseSensitive");
            for alias in crate::commands::aliases(command) {
                let key = if case { alias.to_owned() } else { alias.to_lowercase() };
                aliases.entry(key).or_default().push((id, name));
            }
        }
    }
    let mut repeated: Vec<_> = aliases.into_iter().filter(|(_, users)| users.len() > 1).collect();
    repeated.sort_by(|a, b| a.0.cmp(&b.0));
    for (alias, users) in repeated {
        let names: Vec<&str> = users.iter().map(|u| u.1).collect();
        out.push(fixes(
            about(
                check(
                    "command_duplicate_alias",
                    "warning",
                    "automations",
                    &alias,
                    "Several commands use this alias",
                    &format!("{} all answer to {alias}. Keep it on one of them.", names.join(", ")),
                ),
                format!("command_duplicate_alias:{alias}"),
                json!({"what": "command", "alias": alias, "ids": users.iter().map(|u| u.0).collect::<Vec<_>>()}),
            ),
            json!({"page": "Commands"}),
            json!({"tool": "patch_entity", "what": "command", "id": users[0].0, "field": "command"}),
        ));
    }
    // Timers.
    for timer in c.timers.iter().filter(|t| on(t, "enabled")) {
        let (id, name) = (s(timer, "id"), s(timer, "name"));
        let target = || json!({"what": "timer", "id": id, "name": name});
        if !timer_triggers.contains(id) {
            out.push(fixes(
                about(
                    check(
                        "timer_runs_nothing",
                        "warning",
                        "automations",
                        name,
                        "This timer runs nothing",
                        "No action has a Timed Actions trigger for it. Add the trigger to an action, or turn the timer off.",
                    ),
                    format!("timer_runs_nothing:{id}"),
                    target(),
                ),
                json!({"page": "Timers", "itemId": id}),
                json!({"tool": "create_simple_automation", "trigger": {"timer": id}}),
            ));
        }
        if timer.get("interval").and_then(Value::as_f64).unwrap_or(0.0) <= 0.0 {
            out.push(fixes(
                about(
                    check(
                        "timer_bad_interval",
                        "warning",
                        "automations",
                        name,
                        "This timer has no interval",
                        "Set how many seconds it waits between runs.",
                    ),
                    format!("timer_bad_interval:{id}"),
                    target(),
                ),
                json!({"page": "Timers", "itemId": id}),
                json!({"tool": "patch_entity", "what": "timer", "id": id, "patch": {"interval": 600}}),
            ));
        }
    }
    // Overlays need the web server that serves their pages.
    if !overlays.is_empty() && !c.http.auto_start {
        out.push(fixes(
            check(
                "overlays_http_off",
                "blocker",
                "overlays",
                "Overlays",
                "The HTTP server is off",
                &format!(
                    "{} overlay(s) can't load in OBS browser sources until the HTTP server is on (port {}).",
                    overlays.len(),
                    c.http.port
                ),
            ),
            json!({"page": "Servers", "setting": "http.auto_start"}),
            json!({"tool": "core_action", "domain": "overlays", "action": "enable_server"}),
        ));
    }
    for group in overlays {
        for line in crate::package::checks(c, group) {
            out.push(about(
                check(
                    "overlay_check",
                    "info",
                    "overlays",
                    group,
                    &line,
                    "Fix it before sharing this overlay.",
                ),
                format!("overlay_check:{group}:{line}"),
                json!({"what": "overlay", "name": group}),
            ));
        }
    }
    out
}

/// Which category a service's checks belong to.
fn service_category(service: &str) -> &'static str {
    match service {
        "twitch" | "youtube" | "kick" | "tiktok" => "accounts",
        "obs" | "slobs" => "obs",
        _ => "integrations",
    }
}

/// What is wrong with the setup, most urgent first. `scope` narrows it to a category ("all" or "" for
/// everything); `selected` (service ids such as `obs`, `twitch`, `overlays`) also lists the services
/// asked about that are not set up yet, so a step can say "Not set up" instead of nothing.
pub fn doctor(engine: &Rc<Engine>, scope: &str, selected: &[String]) -> Result<Value, String> {
    doctor_with_agents(engine, scope, selected, None)
}

/// Like [`doctor`], reusing an already-collected agent scan so callers do not read assistant configs twice.
pub(super) fn doctor_with_agents(
    engine: &Rc<Engine>,
    scope: &str,
    selected: &[String],
    precomputed_agents: Option<&[crate::agents::Found]>,
) -> Result<Value, String> {
    let scope = if scope.is_empty() { "all" } else { scope };
    if !SCOPES.contains(&scope) {
        return Err(format!("scope: one of {}", SCOPES.join(", ")));
    }
    let owned_agents;
    let agents: &[crate::agents::Found] = if !matches!(scope, "all" | "agents") {
        &[]
    } else if let Some(found) = precomputed_agents {
        found
    } else {
        let server = crate::agents::Server::this(crate::core::read::own_mcp_url(&engine.config()));
        owned_agents = crate::agents::found(&Places::here(), &server);
        &owned_agents
    };
    let report = if matches!(scope, "all" | "accounts" | "obs" | "automations" | "integrations") {
        crate::core::requirements::report(engine, "", None)?
    } else {
        Value::Null
    };
    let mut result = checkup(engine, scope, selected, &report, agents, None);
    // OBS's own files: read only for a full or OBS checkup, never in tests (they'd read this computer's).
    if matches!(scope, "all" | "obs") && !cfg!(test) {
        let inv = crate::obs_setup::inventory::read(&Places::here());
        let mut checks: Vec<Value> = result["checks"].as_array().cloned().unwrap_or_default();
        checks.extend(obs_setup_checks(&inv));
        result = finish(checks, scope);
    }
    Ok(result)
}

/// What the OBS setup inventory finds wrong: files the scenes use that are gone, and kinds that need a
/// plugin OBS's plugin manager doesn't list.
pub fn obs_setup_checks(inv: &crate::obs_setup::inventory::Inventory) -> Vec<Value> {
    let mut out = Vec::new();
    for c in &inv.collections {
        let missing: Vec<String> = c
            .files
            .iter()
            .filter(|f| !f.exists)
            .map(|f| format!("{} ({})", f.source, f.path.display()))
            .collect();
        if missing.is_empty() {
            continue;
        }
        out.push(fixes(
            about(
                check(
                    "obs_files_missing",
                    "warning",
                    "obs",
                    &format!("OBS collection {}", c.name),
                    &format!("{} file(s) its scenes use are missing", missing.len()),
                    &missing.join(", "),
                ),
                format!("obs_files_missing:{}", c.name),
                json!({"what": "obs_collection", "name": c.name}),
            ),
            json!({"page": "Backups"}),
            json!({"tool": "obs_inventory"}),
        ));
    }
    let known = inv
        .install
        .as_ref()
        .and_then(|i| crate::obs_setup::inventory::plugin_ids(&i.root));
    for p in &inv.plugins {
        if known.as_ref().is_none_or(|ids| ids.contains(&p.id)) {
            continue;
        }
        out.push(about(
            check(
                "obs_plugin_missing",
                "warning",
                "obs",
                &p.plugin.clone().unwrap_or_else(|| p.id.clone()),
                "A plugin the scenes use isn't installed",
                &format!("{} uses {}", p.sources.join(", "), p.id),
            ),
            format!("obs_plugin_missing:{}", p.id),
            json!({"what": "obs_plugin", "id": p.id}),
        ));
    }
    out
}

fn checkup(
    engine: &Engine,
    scope: &str,
    selected: &[String],
    report: &Value,
    agents: &[crate::agents::Found],
    known_overlays: Option<&[String]>,
) -> Value {
    let mut checks = Vec::new();
    if let Some(reason) = crate::secrets::locked_reason() {
        checks.push(fixes(
            check(
                "keyring_locked",
                "blocker",
                "accounts",
                "Saved logins",
                "The system keyring is locked",
                &format!("Streamerz can't read its saved logins: {reason}. Unlock the keyring, then check again."),
            ),
            json!({"page": "Accounts"}),
            Value::Null,
        ));
    }
    // Accounts, stream apps and integrations used by actions, from the same report as the Actions page.

    for service in report["services"].as_array().into_iter().flatten() {
        let id = service["service"].as_str().unwrap_or_default();
        let name = service["name"].as_str().unwrap_or(id);
        let category = service_category(id);
        let asked = selected.iter().any(|s| s == id);
        match service["status"].as_str().unwrap_or_default() {
            "ready" => checks.push(check(&format!("{id}_ready"), "ok", category, name, "Ready", "")),
            "attention" => {
                let issue = &service["issue"];
                let severity = match issue["severity"].as_str() {
                    Some("blocker") if service["affected"].as_u64().unwrap_or(0) > 0 || asked => "blocker",
                    _ if issue["code"]
                        .as_str()
                        .is_some_and(|code| code.ends_with("_token_expired")) =>
                    {
                        "blocker"
                    }
                    Some("info") => "info",
                    _ => "warning",
                };
                checks.push(fixes(
                    about(
                        check(
                            issue["code"].as_str().unwrap_or(id),
                            severity,
                            category,
                            name,
                            issue["message"].as_str().unwrap_or("Needs attention"),
                            &format!("{} action item(s) depend on it.", service["affected"].as_u64().unwrap_or(0)),
                        ),
                        format!("service:{id}"),
                        json!({"what": "service", "id": id}),
                    ),
                    issue["fix"].clone(),
                    json!({"tool": "core_view", "domain": if category == "accounts" { "accounts" } else if category == "obs" { "stream_apps" } else { "integrations" }}),
                ));
            }
            _ if asked => checks.push(about(
                check(&format!("{id}_not_set_up"), "info", category, name, "Not set up", ""),
                format!("service:{id}"),
                json!({"what": "service", "id": id}),
            )),
            _ => {}
        }
    }
    for item in report["items"].as_array().into_iter().flatten() {
        for warning in item["warnings"].as_array().into_iter().flatten() {
            let severity = if warning["severity"] == "blocker" && item["enabled"] == true {
                "blocker"
            } else {
                "warning"
            };
            checks.push(fixes(
                about(
                    check(
                        warning["code"].as_str().unwrap_or_default(),
                        severity,
                        "automations",
                        item["action"].as_str().unwrap_or_default(),
                        warning["message"].as_str().unwrap_or_default(),
                        &format!("{} {} ({})", item["kind"].as_str().unwrap_or_default(), item["type"].as_str().unwrap_or_default(), item["code"]),
                    ),
                    format!("requirement:{}:{}:{}", item["actionId"].as_str().unwrap_or_default(), item["id"].as_str().unwrap_or_default(), warning["code"].as_str().unwrap_or_default()),
                    json!({"what": "action", "id": item["actionId"], "name": item["action"], "item": item["id"], "kind": item["kind"]}),
                ),
                warning["fix"].clone(),
                json!({"tool": "automation_warnings", "actionId": item["actionId"]}),
            ));
        }
    }
    // The last OBS pre-flight, as it was checked (never run from here: that would talk to OBS).
    if let Some(preflight) = crate::core::preflight::last_report() {
        for issue in preflight.issues {
            let severity = if issue.severity == "blocker" {
                "blocker"
            } else {
                "warning"
            };
            checks.push(fixes(
                about(
                    check(
                        &issue.code,
                        severity,
                        "obs",
                        issue.output_name.as_deref().unwrap_or("OBS Studio"),
                        &issue.message,
                        "From the last OBS pre-flight check.",
                    ),
                    format!("preflight:{}:{}", issue.code, issue.output_id.unwrap_or_default()),
                    json!({"what": "obs_output"}),
                ),
                serde_json::to_value(&issue.fix).unwrap_or_default(),
                json!({"tool": "obs_preflight", "op": "check"}),
            ));
        }
    }
    // Servers that failed to start, and anything else the app keeps as an active error.
    for active in crate::error::active_list() {
        let category = if active.key.starts_with("server.") {
            "servers"
        } else {
            "integrations"
        };
        checks.push(about(
            check(
                &active.error.code,
                "warning",
                category,
                &active.error.title,
                &active.error.description,
                &active.error.recommendation,
            ),
            format!("error:{}", active.key),
            json!({"what": "error", "key": active.key}),
        ));
    }
    {
        let config = engine.config();
        if crate::spotify::state(&config.spotify).expired {
            checks.push(fixes(
                check(
                    "spotify_token_expired",
                    "warning",
                    "integrations",
                    "Spotify",
                    "Login expired",
                    "Log in again on the Spotify page.",
                ),
                json!({"page": "Spotify"}),
                json!({"tool": "core_view", "domain": "spotify"}),
            ));
        }
        let owned_overlays;
        let overlays: &[String] = match known_overlays {
            Some(list) => list,
            None if matches!(scope, "all" | "automations" | "overlays") => {
                owned_overlays = overlay_groups(&config);
                &owned_overlays
            }
            None => &[],
        };
        if matches!(scope, "all" | "automations" | "obs" | "overlays") {
            checks.extend(structure(&config, overlays));
        }
        if !config.websockets.auto_start {
            checks.push(fixes(
                check(
                    "websocket_off",
                    "info",
                    "servers",
                    "WebSocket server",
                    "Off",
                    "MCP tools and Stream Deck buttons need it on.",
                ),
                json!({"page": "Servers", "setting": "websocket.auto_start"}),
                Value::Null,
            ));
        }
        if selected.iter().any(|s| s == "overlays") && overlays.is_empty() {
            checks.push(check(
                "overlays_none",
                "info",
                "overlays",
                "Overlays",
                "No overlays yet",
                "Add one from the examples.",
            ));
        }
    }
    for agent in agents {
        if agent.state == crate::agents::State::Outdated {
            checks.push(fixes(
                about(
                    check(
                        "agent_outdated",
                        "warning",
                        "agents",
                        agent.kind.name,
                        "Its Streamerz entry is out of date",
                        "It starts another copy or address of Streamerz. Update it on the MCP page.",
                    ),
                    format!("agent_outdated:{}", agent.kind.id),
                    json!({"what": "agent", "id": agent.kind.id}),
                ),
                json!({"page": "MCP"}),
                json!({"tool": "agent_setup", "agent": agent.kind.id}),
            ));
        }
    }
    finish(checks, scope)
}

/// Narrows `checks` to `scope`, orders them by severity and counts them.
fn finish(mut checks: Vec<Value>, scope: &str) -> Value {
    if scope != "all" {
        checks.retain(|c| c["category"] == scope);
    }
    let rank = |c: &Value| ORDER.iter().position(|o| c["severity"] == *o).unwrap_or(ORDER.len());
    checks.sort_by_key(rank);
    let count = |severity: &str| checks.iter().filter(|c| c["severity"] == severity).count();
    let (blockers, warnings, info, ok) = (count("blocker"), count("warning"), count("info"), count("ok"));
    json!({"ok": blockers == 0, "scope": scope,
        "summary": {"blockers": blockers, "warnings": warnings, "info": info, "ok": ok},
        "checks": checks})
}

/// OBS Studio as its own settings say: installed, and its WebSocket server. The password is kept for
/// connecting and never shown.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ObsLocal {
    pub installed: bool,
    pub config: Option<PathBuf>,
    pub websocket_enabled: Option<bool>,
    pub port: Option<u16>,
    pub auth_required: Option<bool>,
    pub password: Option<String>,
}

impl ObsLocal {
    pub fn json(&self) -> Value {
        json!({"installed": self.installed, "config": self.config, "websocketEnabled": self.websocket_enabled,
            "port": self.port, "authRequired": self.auth_required})
    }
}

/// obs-websocket's `config.json` (`server_enabled`, `server_port`, `auth_required`, `server_password`).
pub fn parse_obs_websocket(text: &str) -> Option<ObsLocal> {
    let v: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    let port = v["server_port"].as_u64().and_then(|p| u16::try_from(p).ok());
    let password = v["server_password"]
        .as_str()
        .filter(|p| !p.is_empty())
        .map(str::to_owned);
    Some(ObsLocal {
        installed: true,
        config: None,
        websocket_enabled: v["server_enabled"].as_bool(),
        port,
        auth_required: v["auth_required"].as_bool(),
        password,
    })
}

/// Where OBS keeps its settings here: the usual folder and Flatpak's.
fn obs_dirs(places: &Places) -> Vec<PathBuf> {
    vec![
        places.config.join("obs-studio"),
        places
            .home
            .join(".var")
            .join("app")
            .join("com.obsproject.Studio")
            .join("config")
            .join("obs-studio"),
    ]
}

/// OBS Studio on this computer, read once from its own files.
pub fn obs_local(places: &Places) -> ObsLocal {
    let mut found = ObsLocal::default();
    for dir in obs_dirs(places) {
        let file = dir.join("plugin_config").join("obs-websocket").join("config.json");
        if let Some(mut read) = std::fs::read_to_string(&file)
            .ok()
            .and_then(|t| parse_obs_websocket(&t))
        {
            read.config = Some(file);
            return read;
        }
        found.installed |= dir.is_dir();
    }
    found.installed |= places.find("obs").is_some();
    found
}

/// Pear Desktop (YouTube Music desktop app) and its API server, as its own settings say.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PearLocal {
    pub installed: bool,
    pub config: Option<PathBuf>,
    pub api_server_enabled: Option<bool>,
    pub port: u16,
    pub auth_strategy: Option<String>,
}

impl PearLocal {
    pub fn json(&self) -> Value {
        json!({"installed": self.installed, "config": self.config, "apiServerEnabled": self.api_server_enabled,
            "port": self.port, "authStrategy": self.auth_strategy})
    }
}

pub const PEAR_PORT: u16 = 26538;

/// Pear Desktop's `config.json`: `plugins.api-server` (`enabled`, `port`, `authStrategy`).
pub fn parse_pear(text: &str) -> Option<PearLocal> {
    let v: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    let api = &v["plugins"]["api-server"];
    Some(PearLocal {
        installed: true,
        config: None,
        api_server_enabled: Some(api["enabled"].as_bool().unwrap_or(false)),
        port: api["port"]
            .as_u64()
            .and_then(|p| u16::try_from(p).ok())
            .unwrap_or(PEAR_PORT),
        auth_strategy: api["authStrategy"].as_str().map(str::to_owned),
    })
}

fn pear_dirs(places: &Places) -> Vec<PathBuf> {
    vec![
        places.config.join("YouTube Music"),
        places.config.join("Pear Desktop"),
        places
            .home
            .join(".var")
            .join("app")
            .join("com.github.th_ch.youtube_music")
            .join("config")
            .join("YouTube Music"),
    ]
}

pub fn pear_local(places: &Places) -> PearLocal {
    let mut found = PearLocal {
        port: PEAR_PORT,
        ..PearLocal::default()
    };
    for dir in pear_dirs(places) {
        let file = dir.join("config.json");
        if let Some(mut read) = std::fs::read_to_string(&file).ok().and_then(|t| parse_pear(&t)) {
            read.config = Some(file);
            return read;
        }
        found.installed |= dir.is_dir();
    }
    found
}

/// What is found on this computer without a running app: OBS, Pear Desktop, assistants, browsers.
pub fn detected(places: &Places, server: &crate::agents::Server) -> Value {
    installations(places, &crate::agents::found(places, server))
}

fn installations(places: &Places, found: &[crate::agents::Found]) -> Value {
    let agents: Vec<Value> = found
        .iter()
        .map(|a| {
            json!({"id": a.kind.id, "name": a.kind.name, "state": format!("{:?}", a.state).to_lowercase(),
                "skillState": a.guide.id()})
        })
        .collect();
    let browsers: Vec<&str> = crate::browsers::installed().iter().map(|b| b.name).collect();
    json!({"obs": obs_local(places).json(), "pearDesktop": pear_local(places).json(), "agents": agents,
        "browsers": {"count": browsers.len(), "names": browsers}})
}

fn present(secret: &str) -> bool {
    !secret.trim().is_empty()
}

/// One snapshot of the whole setup, without secrets: what is set up, found, connected and counted,
/// and the checkup's totals.
pub fn setup_overview(engine: &Rc<Engine>) -> Value {
    let places = Places::here();
    let (server, workspace, setup_completed, overlays, servers, stream_apps, integrations, counts) = {
        let c = engine.config();
        let server = crate::agents::Server::this(crate::core::read::own_mcp_url(&c));
        let overlays = overlay_groups(&c);
        let setup_completed = c.setup_completed;
        let servers = json!({
            "websocket": {"enabled": c.websockets.auto_start, "address": c.websockets.address, "port": c.websockets.port,
                "authentication": c.websockets.enable_auth},
            "http": {"enabled": c.http.auto_start, "address": c.http.address, "port": c.http.port,
                "neededByOverlays": !overlays.is_empty(), "problem": (!overlays.is_empty() && !c.http.auto_start)
                    .then_some("Overlays exist but the HTTP server is off, so OBS browser sources can't load them.")},
            "udp": {"enabled": c.udp.auto_start, "port": c.udp.port},
            "streamDeck": {"enabled": c.stream_deck.auto_start, "address": c.stream_deck.address, "port": c.stream_deck.port},
        });
        let link = |kind: &str, item: &Obj| {
            let id = s(item, "id");
            let connected = if kind == "obs" {
                engine.obs_connected(Some(id))
            } else {
                engine.slobs_up(id)
            };
            json!({"id": id, "name": s(item, "name"), "host": s(item, "host"), "port": item.get("port"),
                "autoConnect": on(item, "autoConnect"), "connected": connected})
        };
        let stream_apps = json!({
            "obs": c.obs.connections.iter().map(|i| link("obs", i)).collect::<Vec<_>>(),
            "slobs": c.slobs.connections.iter().map(|i| link("slobs", i)).collect::<Vec<_>>(),
        });
        let d = &c.donations;
        let spotify = crate::spotify::state(&c.spotify);
        let integrations = json!({
            "spotify": {"enabled": spotify.enabled, "signedIn": spotify.signed_in, "expired": spotify.expired},
            "streamlabs": {"configured": present(&d.streamlabs_token), "connected": engine.donations.borrow().streamlabs.get()},
            "streamElements": {"configured": present(&d.streamelements_token), "connected": engine.donations.borrow().streamelements.get()},
            "donorDrive": {"configured": present(&d.donordrive_participant_id)},
            "koFi": {"configured": present(&d.kofi_token)},
            "patreon": {"configured": present(&d.patreon_webhook_secret)},
        });
        let counts = json!({
            "actions": c.actions.actions.len(), "enabledActions": c.actions.actions.iter().filter(|a| a.enabled).count(),
            "commands": c.commands.len(), "timers": c.timers.len(), "overlays": overlays.len(),
            "groups": crate::groups::names(&c).len(), "queues": c.actions.queues.len(),
        });
        (
            server,
            c.workspace,
            setup_completed,
            overlays,
            servers,
            stream_apps,
            integrations,
            counts,
        )
    };
    let agents = crate::agents::found(&places, &server);
    let mut detected = installations(&places, &agents);
    if let Some(pear) = detected.get_mut("pearDesktop") {
        if pear["installed"] == false {
            *pear = json!({"installed": false});
        }
    }
    let report = crate::core::requirements::report(engine, "", None).unwrap_or_default();
    let services = &report["services"];
    let accounts: Vec<Value> = crate::engine::chatlog::PLATFORMS
        .iter()
        .map(|platform| {
            let service = services
                .as_array()
                .into_iter()
                .flatten()
                .find(|s| s["service"] == *platform);
            json!({"platform": platform, "channel": engine.broadcaster(platform), "connected": engine.chat_connected(platform),
                "status": service.map(|s| s["status"].clone()), "issue": service.and_then(|s| s["issue"]["message"].as_str())})
        })
        .collect();
    let cloud = {
        let status = engine.cloud.status();
        json!({"signedIn": status.account.is_some(), "saved": engine.cloud.has_session()})
    };
    let summary = checkup(engine, "all", &[], &report, &agents, Some(&overlays))["summary"].take();
    json!({
        "version": crate::brand::VERSION,
        "workspace": if workspace.is_automation() { "automation" } else { "moderation" },
        "setupCompleted": setup_completed,
        "detected": detected,
        "accounts": accounts,
        "streamerzAccount": cloud,
        "servers": servers,
        "streamApps": stream_apps,
        "integrations": integrations,
        "counts": counts,
        "summary": summary,
        "next": "Call doctor for the full list of what to fix.",
    })
}

/// The WebSocket requests: StreamerzSetupOverview and StreamerzDoctor {scope?, selected?}.
pub fn request(engine: &Rc<Engine>, req: &Value) -> Result<Value, String> {
    match req["request"].as_str().unwrap_or_default() {
        "StreamerzSetupOverview" => Ok(setup_overview(engine)),
        _ => {
            let selected: Vec<String> = req["selected"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect();
            doctor(engine, req["scope"].as_str().unwrap_or_default(), &selected)
        }
    }
}

/// A path's folder exists: for tests that make fake installs.
#[cfg(test)]
fn make(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_obs_files_and_plugins_are_doctor_warnings() {
        let dir = tmp("obs-setup");
        let p = crate::obs_setup::inventory::tests::fake_obs(&dir);
        let root = p.config.join("obs-studio");
        // The plugin manager no longer lists the shader plugin.
        std::fs::write(root.join("plugin_manager/modules.json"), r#"{"modules":[]}"#).unwrap();
        let inv = crate::obs_setup::inventory::read(&p);
        let checks = obs_setup_checks(&inv);
        let codes: Vec<&str> = checks.iter().filter_map(|c| c["code"].as_str()).collect();
        assert_eq!(codes, vec!["obs_files_missing", "obs_plugin_missing"]);
        assert!(checks[0]["state"]["tip"].as_str().unwrap().contains("intro.mp4"));
        assert_eq!(checks[0]["mcpFix"]["tool"], "obs_inventory");
        let _ = std::fs::remove_dir_all(dir);
    }

    fn places(dir: &Path) -> Places {
        Places {
            home: dir.join("home"),
            config: dir.join("home").join(".config"),
            local: dir.join("home").join(".config"),
            path: vec![],
            codex_home: None,
            claude_dir: None,
        }
    }

    fn tmp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("streamerz-doctor-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn config(v: Value) -> Config {
        let mut base = serde_json::to_value(Config::default()).unwrap();
        for (k, val) in v.as_object().unwrap() {
            base[k] = val.clone();
        }
        serde_json::from_value(base).unwrap()
    }

    fn codes(checks: &[Value]) -> Vec<&str> {
        checks.iter().map(|c| c["code"].as_str().unwrap()).collect()
    }

    fn action(id: &str, triggers: Value, subs: Value) -> Value {
        json!({"id": id, "name": id, "enabled": true, "queue": crate::engine::DEFAULT_QUEUE, "group": "",
            "triggers": triggers, "subActions": subs})
    }

    #[test]
    fn a_clean_setup_has_nothing_to_say() {
        let c = config(json!({
            "actions": {"actions": [action("a", json!([{"type": 101, "id": "t"}]), json!([{"type": 10, "id": "s", "text": "hi"}]))]},
            "commands": [{"id": "c", "name": "hi", "enabled": true, "command": "!hi", "response": "hello", "sources": 1}],
        }));
        assert!(structure(&c, &[]).is_empty(), "{:?}", structure(&c, &[]));
    }

    #[test]
    fn actions_that_nothing_starts_or_that_do_nothing_are_found() {
        let c = config(json!({"actions": {"actions": [
            action("idle", json!([]), json!([{"type": 10, "id": "s"}])),
            action("empty", json!([{"type": 101, "id": "t"}]), json!([])),
            // Run by another action: it needs no trigger of its own.
            action("called", json!([]), json!([{"type": 10, "id": "s2"}])),
            action("caller", json!([{"type": 101, "id": "t2"}]), json!([{"type": 4, "id": "r", "actionId": "called"}])),
        ]}}));
        let found = structure(&c, &[]);
        assert_eq!(codes(&found), ["action_no_triggers", "action_no_subactions"]);
        assert_eq!(found[0]["target"]["id"], "idle");
        assert_eq!(found[1]["target"]["id"], "empty");
        assert_eq!(found[0]["state"]["health"], "attention");
    }

    #[test]
    fn steps_and_triggers_naming_what_is_gone_are_found() {
        let c = config(json!({"actions": {"actions": [
            {"id": "a", "name": "a", "enabled": true, "queue": "no-such-queue", "group": "",
             "triggers": [{"type": 401, "id": "t1", "commandId": "gone"}, {"type": 701, "id": "t2", "timerId": "gone"}],
             "subActions": [{"type": 4, "id": "r", "actionId": "missing"},
                            {"type": 34, "id": "o", "connectionId": "old-obs", "sceneName": "Main"},
                            {"type": 10, "id": "m", "connectionId": "irrelevant"}]},
        ]}}));
        let found = structure(&c, &[]);
        let mut got = codes(&found);
        got.sort();
        assert_eq!(
            got,
            [
                "action_missing_queue",
                "subaction_missing_action",
                "subaction_missing_connection",
                "trigger_missing_command",
                "trigger_missing_timer"
            ]
        );
        let run = found.iter().find(|c| c["code"] == "subaction_missing_action").unwrap();
        assert_eq!(run["severity"], "blocker");
        assert_eq!(run["target"]["missing"], "missing");
        let obs = found
            .iter()
            .find(|c| c["code"] == "subaction_missing_connection")
            .unwrap();
        assert_eq!(obs["target"]["kind"], "obs_connection");
    }

    #[test]
    fn nested_steps_are_checked_too() {
        let c = config(
            json!({"actions": {"actions": [action("a", json!([{"type": 101, "id": "t"}]), json!([
            {"type": 120, "id": "if", "subActions": [{"type": 99901, "id": "then", "subActions": [
                {"type": 4, "id": "deep", "actionId": "gone"}]}]}]))]}}),
        );
        assert!(codes(&structure(&c, &[])).contains(&"subaction_missing_action"));
    }

    #[test]
    fn commands_that_do_nothing_listen_nowhere_or_share_an_alias_are_found() {
        let c = config(json!({
            "commands": [
                {"id": "c1", "name": "silent", "enabled": true, "command": "!silent", "response": "", "sources": 1},
                {"id": "c2", "name": "deaf", "enabled": true, "command": "!deaf", "response": "hi", "sources": 0},
                {"id": "c3", "name": "one", "enabled": true, "command": "!dc\n!discord", "response": "a", "sources": 1},
                {"id": "c4", "name": "two", "enabled": true, "command": "!DC", "response": "b", "sources": 1},
                {"id": "c5", "name": "off", "enabled": false, "command": "!dc", "response": "", "sources": 0},
                {"id": "c6", "name": "action", "enabled": true, "command": "!run", "response": "", "sources": 1},
            ],
            "actions": {"actions": [action("a", json!([{"type": 401, "id": "t", "commandId": "c6"}]), json!([{"type": 10, "id": "s"}]))]},
        }));
        let found = structure(&c, &[]);
        assert_eq!(
            codes(&found),
            ["command_does_nothing", "command_no_sources", "command_duplicate_alias"]
        );
        assert_eq!(found[0]["target"]["id"], "c1");
        assert_eq!(found[2]["target"]["alias"], "!dc");
        assert_eq!(found[2]["target"]["ids"], json!(["c3", "c4"]));
    }

    #[test]
    fn timers_that_run_nothing_or_never_fire_are_found() {
        let c = config(json!({
            "timers": [{"id": "t1", "name": "lonely", "enabled": true, "interval": 60},
                       {"id": "t2", "name": "zero", "enabled": true, "interval": 0},
                       {"id": "t3", "name": "off", "enabled": false, "interval": 0}],
            "actions": {"actions": [action("a", json!([{"type": 701, "id": "t", "timerId": "t2"}]), json!([{"type": 10, "id": "s"}]))]},
        }));
        assert_eq!(codes(&structure(&c, &[])), ["timer_runs_nothing", "timer_bad_interval"]);
    }

    #[test]
    fn overlays_with_the_http_server_off_are_a_blocker() {
        let mut c = config(json!({}));
        let overlays = vec!["Alerts".to_owned()];
        let found = structure(&c, &overlays);
        let http = found.iter().find(|c| c["code"] == "overlays_http_off").unwrap();
        assert_eq!(http["severity"], "blocker");
        assert_eq!(http["mcpFix"]["action"], "enable_server");
        c.http.auto_start = true;
        assert!(!codes(&structure(&c, &overlays)).contains(&"overlays_http_off"));
        assert!(!codes(&structure(&config(json!({})), &[])).contains(&"overlays_http_off"));
    }

    #[test]
    fn results_come_most_urgent_first_and_narrow_to_a_scope() {
        let checks = vec![
            check("a", "ok", "accounts", "A", "", ""),
            check("b", "info", "servers", "B", "", ""),
            check("c", "blocker", "overlays", "C", "", ""),
            check("d", "warning", "automations", "D", "", ""),
        ];
        let all = finish(checks.clone(), "all");
        assert_eq!(codes(all["checks"].as_array().unwrap()), ["c", "d", "b", "a"]);
        assert_eq!(all["ok"], false);
        assert_eq!(
            all["summary"],
            json!({"blockers": 1, "warnings": 1, "info": 1, "ok": 1})
        );
        let servers = finish(checks, "servers");
        assert_eq!(codes(servers["checks"].as_array().unwrap()), ["b"]);
        assert_eq!(servers["ok"], true);
    }

    #[test]
    fn obs_settings_are_read_and_the_password_never_shown() {
        let dir = tmp("obs");
        let p = places(&dir);
        assert!(!obs_local(&p).installed);
        let file = p
            .config
            .join("obs-studio")
            .join("plugin_config")
            .join("obs-websocket")
            .join("config.json");
        make(
            &file,
            r#"{"alerts_enabled":false,"auth_required":true,"first_load":false,"server_enabled":true,"server_password":"hunter2-secret","server_port":4466}"#,
        );
        let obs = obs_local(&p);
        assert!(obs.installed);
        assert_eq!(obs.websocket_enabled, Some(true));
        assert_eq!(obs.port, Some(4466));
        assert_eq!(obs.auth_required, Some(true));
        assert_eq!(obs.password.as_deref(), Some("hunter2-secret"));
        let shown = obs.json().to_string();
        assert!(!shown.contains("hunter2"), "{shown}");
        assert!(shown.contains("4466"));
        assert!(parse_obs_websocket("not json").is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn flatpak_obs_and_a_bare_install_are_found() {
        let dir = tmp("obs-flatpak");
        let p = places(&dir);
        std::fs::create_dir_all(p.config.join("obs-studio")).unwrap();
        let bare = obs_local(&p);
        assert!(bare.installed && bare.websocket_enabled.is_none());
        let file = p
            .home
            .join(".var/app/com.obsproject.Studio/config/obs-studio/plugin_config/obs-websocket/config.json");
        make(&file, r#"{"server_enabled":false,"server_port":4455}"#);
        assert_eq!(obs_local(&p).websocket_enabled, Some(false));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn pear_desktop_settings_are_read_without_secrets() {
        let dir = tmp("pear");
        let p = places(&dir);
        assert!(!pear_local(&p).installed);
        make(
            &p.config.join("YouTube Music").join("config.json"),
            r#"{"plugins":{"api-server":{"enabled":true,"port":26539,"authStrategy":"AUTH_AT_FIRST","secret":"jwt-secret"}}}"#,
        );
        let pear = pear_local(&p);
        assert!(pear.installed);
        assert_eq!(pear.api_server_enabled, Some(true));
        assert_eq!(pear.port, 26539);
        assert!(!pear.json().to_string().contains("jwt-secret"));
        assert_eq!(parse_pear("{}").unwrap().port, PEAR_PORT);
        assert_eq!(parse_pear("{}").unwrap().api_server_enabled, Some(false));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn doctor_and_overview_read_a_running_engine_without_connecting() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(json!({"actions": [
                {"id": "a", "name": "Broken", "enabled": true, "queue": crate::engine::DEFAULT_QUEUE,
                 "triggers": [{"type": 101, "id": "t", "enabled": true}],
                 "subActions": [{"type": 4, "id": "r", "actionId": "nowhere", "enabled": true}]}]}));
            let report = doctor(&engine, "", &["obs".to_owned()]).unwrap();
            assert_eq!(report["ok"], false);
            let checks = report["checks"].as_array().unwrap();
            assert_eq!(checks[0]["severity"], "blocker");
            assert!(checks.iter().any(|c| c["code"] == "subaction_missing_action"));
            assert!(checks.iter().any(|c| c["id"] == "service:obs"), "{checks:?}");
            let automations = doctor(&engine, "automations", &[]).unwrap();
            assert!(automations["checks"]
                .as_array()
                .unwrap()
                .iter()
                .all(|c| c["category"] == "automations"));
            assert!(doctor(&engine, "nonsense", &[]).is_err());
            let overview = setup_overview(&engine);
            assert_eq!(overview["counts"]["actions"], 1);
            assert_eq!(overview["workspace"], "automation");
            assert_eq!(overview["servers"]["http"]["neededByOverlays"], false);
            assert!(overview["summary"]["blockers"].as_u64().unwrap() >= 1);
            assert!(overview["detected"]["obs"].is_object());
            assert_eq!(
                overview["accounts"].as_array().unwrap().len(),
                crate::engine::chatlog::PLATFORMS.len()
            );
            let via = request(&engine, &json!({"request": "StreamerzDoctor", "scope": "servers"})).unwrap();
            assert_eq!(via["scope"], "servers");
        });
    }
}

//! One-call builders for what assistants make most: a chat command, a "when this happens, do that"
//! action, a partial change to an existing item and an OBS connection. They take readable names
//! (platforms, permissions, events, steps) instead of bit masks and type codes, refuse what would not
//! work (an alias already in use, a timer that isn't there) and build items exactly as the editor saves
//! them, so the doctor's checks pass on what they make.

use crate::{edit, engine::Engine, model::Obj, Config};
use serde_json::{json, Map, Value};
use std::rc::Rc;

/// The chat platforms and their command source bits.
pub const PLATFORMS: &[(&str, u64)] = &[
    ("twitch", 1),
    ("youtube", 1024),
    ("kick", 2_097_152),
    ("tiktok", 4_194_304),
];

/// Readable events and their trigger codes (see `types.rs`).
pub const EVENTS: &[(&str, u32)] = &[
    ("twitch.follow", 101),
    ("twitch.cheer", 102),
    ("twitch.sub", 103),
    ("twitch.resub", 104),
    ("twitch.giftsub", 105),
    ("twitch.giftbomb", 106),
    ("twitch.raid", 107),
    ("twitch.reward", 112),
    ("twitch.firstword", 120),
    ("streamlabs.donation", 201),
    ("streamelements.tip", 1201),
    ("youtube.superchat", 4006),
    ("kick.follow", 35011),
    ("kick.sub", 35014),
    ("tiktok.gift", 41002),
    ("tiktok.follow", 41004),
];

pub const PERMISSIONS: &[&str] = &["everyone", "subscribers", "vips", "moderators", "broadcaster"];

fn text<'a>(req: &'a Value, key: &str) -> &'a str {
    req.get(key).and_then(Value::as_str).unwrap_or_default().trim()
}

fn s<'a>(o: &'a Obj, key: &str) -> &'a str {
    o.get(key).and_then(Value::as_str).unwrap_or_default()
}

fn object(v: Value) -> Obj {
    match v {
        Value::Object(o) => o,
        _ => Obj::new(),
    }
}

/// The command source bits for `platforms` (all of them when none are given).
pub fn sources(platforms: &Value) -> Result<u64, String> {
    let Some(list) = platforms.as_array().filter(|l| !l.is_empty()) else {
        return Ok(PLATFORMS.iter().map(|p| p.1).sum());
    };
    let mut bits = 0;
    for p in list {
        let name = p.as_str().unwrap_or_default().to_lowercase();
        let bit = PLATFORMS
            .iter()
            .find(|(n, _)| *n == name)
            .ok_or_else(|| format!("platforms: each one of twitch, youtube, kick, tiktok (not {p})"))?;
        bits |= bit.1;
    }
    Ok(bits)
}

/// Who may use a command, as its grant type and groups: the broadcaster can always use one.
pub fn permission(name: &str) -> Result<(u64, Vec<&'static str>), String> {
    Ok(match name {
        "" | "everyone" => (0, vec![]),
        "subscribers" => (0, vec!["Subscribers", "VIPs", "Moderators"]),
        "vips" => (0, vec!["VIPs", "Moderators"]),
        "moderators" => (0, vec!["Moderators"]),
        // Deny with nobody listed: no one but the broadcaster.
        "broadcaster" => (1, vec![]),
        other => return Err(format!("permission: one of {} (not {other})", PERMISSIONS.join(", "))),
    })
}

/// The enabled command that already answers to `alias`, if any.
pub fn alias_owner<'a>(commands: &'a [Obj], alias: &str, skip: &str) -> Option<&'a Obj> {
    commands.iter().find(|c| {
        s(c, "id") != skip
            && c.get("enabled").and_then(Value::as_bool) != Some(false)
            && c.get("mode").and_then(Value::as_u64).unwrap_or(0) == 0
            && crate::commands::aliases(c).iter().any(|a| {
                if c.get("caseSensitive").and_then(Value::as_bool) == Some(true) {
                    *a == alias
                } else {
                    a.eq_ignore_ascii_case(alias)
                }
            })
    })
}

/// A chat command from readable arguments: name, aliases, reply, platforms, permission, cooldowns,
/// replyAll, group, enabled, caseSensitive. Refuses an alias another enabled command uses.
pub fn command(commands: &[Obj], req: &Value) -> Result<Obj, String> {
    let name = text(req, "name");
    if name.is_empty() {
        return Err("name: the command's name".into());
    }
    let mut aliases: Vec<String> = Vec::new();
    for a in req["aliases"].as_array().into_iter().flatten() {
        let alias = a.as_str().unwrap_or_default().trim();
        if alias.is_empty() || alias.contains('\n') {
            return Err("aliases: each one a single line of text, such as !discord".into());
        }
        if !aliases.iter().any(|x| x.eq_ignore_ascii_case(alias)) {
            aliases.push(alias.to_owned());
        }
    }
    if aliases.is_empty() {
        return Err("aliases: at least one, such as [\"!discord\"]".into());
    }
    for alias in &aliases {
        if let Some(owner) = alias_owner(commands, alias, "") {
            return Err(format!(
                "alias {alias} is already used by the command \"{}\" (id {}); pick another alias, or change that command with patch_entity",
                s(owner, "name"),
                s(owner, "id")
            ));
        }
    }
    let (grant, groups) = permission(text(req, "permission"))?;
    let seconds = |key: &str, default: f64| -> Result<f64, String> {
        match req.get(key).filter(|v| !v.is_null()) {
            None => Ok(default),
            Some(v) => v
                .as_f64()
                .filter(|n| *n >= 0.0)
                .ok_or_else(|| format!("{key}: seconds, 0 or more")),
        }
    };
    let mut c = object(crate::automation::entities::command_default());
    let mut set = |k: &str, v: Value| drop(c.insert(k.into(), v));
    set("id", crate::engine::uuid().into());
    set("name", name.into());
    set("command", aliases.join("\n").into());
    set("response", text(req, "reply").into());
    set("sources", sources(&req["platforms"])?.into());
    set("grantType", grant.into());
    set("permittedGroups", json!(groups));
    set("userCooldown", crate::vars::number(seconds("cooldownSecs", 5.0)?));
    set(
        "globalCooldown",
        crate::vars::number(seconds("globalCooldownSecs", 0.0)?),
    );
    set("replyAll", req["replyAll"].as_bool().unwrap_or(false).into());
    set("group", text(req, "group").into());
    set("enabled", req["enabled"].as_bool().unwrap_or(true).into());
    set("caseSensitive", req["caseSensitive"].as_bool().unwrap_or(false).into());
    Ok(c)
}

/// The platforms of a command that aren't connected now, as warnings.
fn offline(engine: &Engine, bits: u64) -> Vec<String> {
    PLATFORMS
        .iter()
        .filter(|(p, bit)| bits & bit != 0 && !engine.chat_connected(p))
        .map(|(p, _)| format!("{p} is not connected: it won't answer there until it is"))
        .collect()
}

/// StreamerzCreateCommand: builds and saves the command, and says what to look at.
pub fn create_command(engine: &Rc<Engine>, req: &Value) -> Result<Value, String> {
    let c = command(&engine.config().commands, req)?;
    let mut warnings = offline(engine, c.get("sources").and_then(Value::as_u64).unwrap_or(0));
    if s(&c, "response").is_empty() {
        warnings
            .push("it has no reply: add an action with a Command Triggered trigger for it, or give it a reply".into());
    }
    let reply = json!({"itemId": s(&c, "id"), "name": s(&c, "name"), "aliases": crate::commands::aliases(&c),
        "warnings": warnings});
    engine.change(|config| config.commands.push(c));
    Ok(reply)
}

/// A trigger from its readable spec, and the command it needs made, if any.
fn trigger(c: &Config, spec: &Value) -> Result<(Obj, Option<Obj>), String> {
    let o = spec
        .as_object()
        .ok_or("trigger: an object such as {\"event\": \"twitch.follow\"}")?;
    let with = |code: u32, fields: Obj| {
        let mut t = edit::new_trigger(code);
        t.extend(fields);
        t
    };
    if let Some(event) = o.get("event").and_then(Value::as_str) {
        let wanted = event.trim().to_lowercase();
        let code = EVENTS
            .iter()
            .find(|(n, _)| *n == wanted)
            .map(|e| e.1)
            .or_else(|| {
                // A trigger's own name (TwitchFollow) works too.
                let bare = wanted.replace(['.', '_', ' '], "");
                crate::types::TRIGGERS
                    .iter()
                    .find(|(_, n)| n.to_lowercase() == bare)
                    .map(|t| t.0)
            })
            .ok_or_else(|| {
                let names: Vec<&str> = EVENTS.iter().map(|e| e.0).collect();
                format!(
                    "trigger.event: one of {}, or a name from list_triggers (not {event})",
                    names.join(", ")
                )
            })?;
        return Ok((with(code, Obj::new()), None));
    }
    if let Some(wanted) = o.get("command").and_then(Value::as_str).map(str::trim) {
        if wanted.is_empty() {
            return Err("trigger.command: an alias such as !hello, or a command id".into());
        }
        if let Some(found) = c
            .commands
            .iter()
            .find(|x| s(x, "id") == wanted)
            .or_else(|| alias_owner(&c.commands, wanted, ""))
        {
            let fields = object(json!({"commandId": s(found, "id")}));
            return Ok((with(401, fields), None));
        }
        // A new alias: a command that runs this action, on every platform, for everyone.
        let made = command(
            &c.commands,
            &json!({"name": wanted.trim_start_matches('!'), "aliases": [wanted], "reply": ""}),
        )?;
        let fields = object(json!({"commandId": s(&made, "id")}));
        return Ok((with(401, fields), Some(made)));
    }
    if let Some(wanted) = o.get("timer").and_then(Value::as_str).map(str::trim) {
        let found = c
            .timers
            .iter()
            .find(|x| s(x, "id") == wanted || s(x, "name").eq_ignore_ascii_case(wanted))
            .ok_or_else(|| format!("trigger.timer: no timer {wanted}; make one with save (what: timer) first"))?;
        let fields = object(json!({"timerId": s(found, "id")}));
        return Ok((with(701, fields), None));
    }
    if let Some(code) = o.get("code") {
        let code = code
            .as_u64()
            .and_then(|c| u32::try_from(c).ok())
            .filter(|c| crate::types::name(crate::types::TRIGGERS, *c).is_some())
            .ok_or("trigger.code: a code from list_triggers")?;
        let fields = o.get("fields").cloned().map(object).unwrap_or_default();
        return Ok((with(code, fields), None));
    }
    Err("trigger: give event, command, timer or code".into())
}

/// The OBS connection a step names (its id or name), or "" for the first one.
fn obs_connection(c: &Config, wanted: &str) -> Result<String, String> {
    if wanted.is_empty() {
        return Ok(String::new());
    }
    c.obs
        .connections
        .iter()
        .find(|x| s(x, "id") == wanted || s(x, "name").eq_ignore_ascii_case(wanted))
        .map(|x| s(x, "id").to_owned())
        .ok_or_else(|| format!("no OBS connection {wanted}; see setup_overview streamApps"))
}

/// One sub-action from its readable spec. `every` is set when the trigger has no platform of its
/// own (a timer), so `say` with auto sends everywhere.
fn step(c: &Config, spec: &Value, every: bool) -> Result<Obj, String> {
    let o = spec
        .as_object()
        .ok_or("steps: each one an object, such as {\"say\": \"hi\"}")?;
    let sub = |code: u64, fields: Value| {
        let mut x = edit::new_sub(code);
        x.extend(object(fields));
        x
    };
    let str_of = |v: &Value| v.as_str().unwrap_or_default().to_owned();
    if let Some(say) = o.get("say") {
        let platform = o
            .get("platform")
            .and_then(Value::as_str)
            .unwrap_or("auto")
            .to_lowercase();
        let platforms: Vec<&str> = match platform.as_str() {
            "auto" if every => PLATFORMS.iter().map(|p| p.0).collect(),
            "auto" => vec![],
            p if PLATFORMS.iter().any(|x| x.0 == p) => vec![PLATFORMS.iter().find(|x| x.0 == p).unwrap().0],
            other => {
                return Err(format!(
                    "say.platform: auto, twitch, youtube, kick or tiktok (not {other})"
                ))
            }
        };
        return Ok(sub(
            99720,
            json!({"platforms": platforms, "text": str_of(say), "useBot": true, "fallback": true}),
        ));
    }
    if let Some(ms) = o.get("delayMs") {
        let ms = ms.as_u64().ok_or("delayMs: milliseconds, a whole number")?;
        return Ok(sub(1002, json!({"value": ms, "maxValue": 0, "random": false})));
    }
    if let Some(file) = o.get("playSound") {
        let volume = o.get("volume").and_then(Value::as_f64).unwrap_or(1.0);
        // 0 to 1 reads as a share, above that as a percent.
        let volume = if volume <= 1.0 { volume * 100.0 } else { volume }.clamp(0.0, 100.0);
        return Ok(sub(
            1,
            json!({"soundFile": str_of(file), "volume": crate::vars::number(volume), "finishBeforeContinuing": false,
                "soundName": "", "useFileNameAsName": true, "device": ""}),
        ));
    }
    if let Some(say) = o.get("speak") {
        return Ok(sub(99320, json!({"text": str_of(say), "voice": ""})));
    }
    if let Some(scene) = o.get("obsScene") {
        let connection = obs_connection(c, o.get("connection").and_then(Value::as_str).unwrap_or_default())?;
        return Ok(sub(34, json!({"connectionId": connection, "sceneName": str_of(scene)})));
    }
    if let Some(v) = o.get("obsSourceVisible") {
        let v = v.as_object().ok_or("obsSourceVisible: {scene, source, visible}")?;
        let connection = obs_connection(c, v.get("connection").and_then(Value::as_str).unwrap_or_default())?;
        let field = |k: &str| v.get(k).map(str_of).unwrap_or_default();
        if field("source").is_empty() {
            return Err("obsSourceVisible.source: the source's name".into());
        }
        let state = if v.get("visible").and_then(Value::as_bool).unwrap_or(true) {
            0
        } else {
            1
        };
        return Ok(sub(
            30,
            json!({"connectionId": connection, "sceneName": field("scene"), "sourceName": field("source"), "state": state}),
        ));
    }
    if let Some(v) = o.get("setGlobal") {
        let v = v.as_object().ok_or("setGlobal: {name, value, persisted?}")?;
        let name = v.get("name").map(str_of).unwrap_or_default();
        if name.trim().is_empty() {
            return Err("setGlobal.name: the variable's name".into());
        }
        let value = match v.get("value") {
            Some(Value::String(t)) => t.clone(),
            Some(other) => other.to_string(),
            None => String::new(),
        };
        let persisted = v.get("persisted").and_then(Value::as_bool).unwrap_or(true);
        return Ok(sub(
            122,
            json!({"destination": 0, "variableName": name, "persisted": persisted, "source": 0, "value": value, "autoType": true}),
        ));
    }
    if let Some(wanted) = o.get("runAction") {
        let wanted = wanted.as_str().unwrap_or_default().trim();
        let found = c
            .actions
            .actions
            .iter()
            .find(|a| a.id == wanted || a.name.eq_ignore_ascii_case(wanted))
            .ok_or_else(|| format!("runAction: no action {wanted}; see list_actions"))?;
        return Ok(sub(4, json!({"actionId": found.id, "runImmedately": false})));
    }
    if let Some(v) = o.get("discordWebhook") {
        let v = v.as_object().ok_or("discordWebhook: {url, message}")?;
        let url = v.get("url").map(str_of).unwrap_or_default();
        if !url.starts_with("https://") {
            return Err("discordWebhook.url: the webhook's https:// address".into());
        }
        return Ok(sub(
            7001,
            json!({"name": "", "username": "", "webhookUrl": url, "content": v.get("message").map(str_of).unwrap_or_default(),
                "image": "", "avatar": "", "textToSpeech": false}),
        ));
    }
    if let Some(code) = o.get("code") {
        let code = code
            .as_u64()
            .and_then(|c| u32::try_from(c).ok())
            .filter(|c| crate::types::name(crate::types::SUB_ACTIONS, *c).is_some())
            .ok_or("steps.code: a code from list_subactions")?;
        return Ok(sub(u64::from(code), o.get("fields").cloned().unwrap_or_default()));
    }
    Err("steps: each one say, delayMs, playSound, speak, obsScene, obsSourceVisible, setGlobal, runAction, discordWebhook or code".into())
}

/// The steps a dry run can try offline without reaching a real service or speaker.
pub fn offline_safe(action: &Value) -> bool {
    action["subActions"]
        .as_array()
        .into_iter()
        .flatten()
        .all(|s| matches!(s["type"].as_u64(), Some(99720 | 1002 | 122)))
}

/// StreamerzCreateAutomation {name, group?, enabled?, trigger, steps, save?, built?}: builds the action
/// (and a command when the trigger names a new alias). With `save` it is installed: `built` saves
/// exactly what an earlier call returned (after a dry run), otherwise it is built again.
pub fn automation(engine: &Rc<Engine>, req: &Value) -> Result<Value, String> {
    let (action, made) = if let Some(built) = req.get("built").filter(|b| b.is_object()) {
        let action = built["action"].as_object().cloned().ok_or("built.action: an object")?;
        let made = built["command"].as_object().cloned();
        (action, made)
    } else {
        let c = engine.config();
        let name = text(req, "name");
        if name.is_empty() {
            return Err("name: the action's name".into());
        }
        if c.actions.actions.iter().any(|a| a.name.eq_ignore_ascii_case(name)) {
            return Err(format!(
                "an action named {name} already exists; pick another name, or change it with patch_entity"
            ));
        }
        let (t, made) = trigger(&c, &req["trigger"])?;
        let every = edit::kind(&t) == 701;
        let steps = req["steps"]
            .as_array()
            .filter(|l| !l.is_empty())
            .ok_or("steps: at least one step")?;
        let mut a = edit::new_action(name, text(req, "group"));
        a.enabled = req["enabled"].as_bool().unwrap_or(true);
        a.triggers = vec![t];
        a.sub_actions = steps.iter().map(|x| step(&c, x, every)).collect::<Result<_, _>>()?;
        edit::renumber(&mut a.sub_actions);
        let action = object(serde_json::to_value(&a).map_err(|e| e.to_string())?);
        (action, made)
    };
    // Checked as the editor saves it: known codes, ids filled in.
    let checked = crate::automation::action_from_item(action.clone())?;
    if engine
        .config()
        .actions
        .actions
        .iter()
        .any(|a| a.id == checked.id || a.name.eq_ignore_ascii_case(&checked.name))
    {
        return Err(format!("an action named {} already exists", checked.name));
    }
    let ready = crate::core::requirements::Readiness::capture(engine);
    let mut warnings: Vec<String> = Vec::new();
    for t in &checked.triggers {
        warnings.extend(crate::core::requirements::messages(
            &ready.warnings(crate::automation::requirements::Kind::Trigger, t),
        ));
    }
    for sub in &checked.sub_actions {
        warnings.extend(crate::core::requirements::messages(
            &ready.warnings(crate::automation::requirements::Kind::SubAction, sub),
        ));
    }
    if let Some(m) = &made {
        let config = engine.config();
        if let Some(owner) = crate::commands::aliases(m)
            .iter()
            .find_map(|a| alias_owner(&config.commands, a, ""))
        {
            return Err(format!("the command alias is already used by \"{}\"", s(owner, "name")));
        }
        warnings.push(format!(
            "a new command {} was made for it, on every platform, for everyone",
            s(m, "command")
        ));
    }
    warnings.sort();
    warnings.dedup();
    let reply = json!({"actionId": checked.id, "commandId": made.as_ref().map(|m| s(m, "id")),
        "action": action, "command": made, "warnings": warnings, "saved": req["save"] == true});
    if req["save"] == true {
        engine.change(|config| {
            if let Some(m) = made {
                config.commands.push(m);
            }
            config.actions.actions.push(checked);
        });
    }
    Ok(reply)
}

/// What `patch_entity` calls each kind, and its name for StreamerzSave.
pub fn patch_kind(what: &str) -> Result<&'static str, String> {
    Ok(match what {
        "action" => "action",
        "command" => "command",
        "timer" => "timer",
        "queue" => "queue",
        "user_group" | "group" => "group",
        "obs_connection" => "obs_connection",
        "slobs_connection" => "slobs_connection",
        other => {
            return Err(format!(
                "what: action, command, timer, queue, user_group, obs_connection or slobs_connection (not {other})"
            ))
        }
    })
}

/// Whether `new` may replace `old`: the same JSON kind (any number for a number), or anything over a
/// null.
fn same_kind(old: &Value, new: &Value) -> bool {
    matches!(
        (old, new),
        (Value::Null, _)
            | (Value::Bool(_), Value::Bool(_))
            | (Value::Number(_), Value::Number(_))
            | (Value::String(_), Value::String(_))
            | (Value::Array(_), Value::Array(_))
            | (Value::Object(_), Value::Object(_))
    )
}

/// `item` with `patch`'s keys merged in: only known keys (the item's own or its kind's defaults), each
/// keeping its JSON kind; the id never changes. What the patch doesn't name stays as it was.
pub fn merge(kind: &str, item: &Obj, patch: &Map<String, Value>) -> Result<Obj, String> {
    if patch.is_empty() {
        return Err("patch: at least one field, such as {\"enabled\": false}".into());
    }
    let defaults = match kind {
        "action" => object(serde_json::to_value(edit::new_action("", "")).unwrap_or_default()),
        _ => crate::automation::entities::default(kind)
            .map(object)
            .unwrap_or_default(),
    };
    let mut out = item.clone();
    for (key, value) in patch {
        if key == "id" {
            return Err("patch: the id can't change".into());
        }
        let old = item.get(key).or_else(|| defaults.get(key));
        let Some(old) = old else {
            let mut known: Vec<&str> = item.keys().chain(defaults.keys()).map(String::as_str).collect();
            known.sort();
            known.dedup();
            known.retain(|k| *k != "id");
            return Err(format!(
                "patch: {kind} has no field {key}; its fields are {}",
                known.join(", ")
            ));
        };
        if !same_kind(old, value) {
            return Err(format!("patch: {key} holds {}, not {value}", kind_name(old)));
        }
        out.insert(key.clone(), value.clone());
    }
    Ok(out)
}

fn kind_name(v: &Value) -> &'static str {
    match v {
        Value::Bool(_) => "true or false",
        Value::Number(_) => "a number",
        Value::String(_) => "text",
        Value::Array(_) => "a list",
        Value::Object(_) => "an object",
        Value::Null => "nothing",
    }
}

/// The item `patch_entity` changes, as it will be saved, with the StreamerzSave kind.
pub fn patched(c: &Config, what: &str, id: &str, patch: &Value) -> Result<(&'static str, Obj), String> {
    let kind = patch_kind(what)?;
    let patch = patch.as_object().ok_or("patch: an object of field names and values")?;
    let item: Obj = if kind == "action" {
        let a = c
            .actions
            .actions
            .iter()
            .find(|a| a.id == id || a.name.eq_ignore_ascii_case(id))
            .ok_or_else(|| format!("no action {id}"))?;
        object(serde_json::to_value(a).map_err(|e| e.to_string())?)
    } else {
        let list = if kind == "group" {
            &c.groups
        } else {
            crate::automation::entities::items(c, kind).ok_or("unknown kind")?
        };
        list.iter()
            .find(|x| s(x, "id") == id || (!id.is_empty() && s(x, "name").eq_ignore_ascii_case(id)))
            .cloned()
            .ok_or_else(|| format!("no {what} {id}"))?
    };
    let out = merge(kind, &item, patch)?;
    if kind == "command" && patch.contains_key("command") {
        for alias in crate::commands::aliases(&out) {
            if let Some(owner) = alias_owner(&c.commands, alias, s(&out, "id")) {
                return Err(format!(
                    "alias {alias} is already used by the command \"{}\" (id {})",
                    s(owner, "name"),
                    s(owner, "id")
                ));
            }
        }
    }
    if kind == "action" {
        crate::automation::action_from_item(out.clone())?;
    }
    Ok((kind, out))
}

/// The OBS connection `configure_obs_quickstart` saves: the one named (or the first) updated, or a new
/// one, filled from OBS's own settings where the request leaves a value out. The second value says
/// where the password came from (never the password).
pub fn obs_item(c: &Config, req: &Value, local: &crate::core::doctor::ObsLocal) -> Result<(Obj, &'static str), String> {
    let name = text(req, "name");
    let existing = match c.obs.connections.as_slice() {
        [only] if name.is_empty() => Some(only),
        [_, _, ..] if name.is_empty() => return Err("name: choose an OBS connection from setup_overview".into()),
        list => list.iter().find(|x| s(x, "name").eq_ignore_ascii_case(name)),
    };
    let mut item = existing
        .cloned()
        .unwrap_or_else(|| object(crate::automation::entities::obs_connection_default()));
    if existing.is_none() {
        item.insert("name".into(), if name.is_empty() { "OBS Studio" } else { name }.into());
    }
    let host = match text(req, "host") {
        "" => s(&item, "host"),
        host => host,
    };
    let host = if host.is_empty() { "127.0.0.1" } else { host };
    let local_host = matches!(host, "127.0.0.1" | "localhost" | "::1" | "[::1]");
    if host != s(&item, "host") {
        item.insert("host".into(), host.to_owned().into());
        item.insert("password".into(), "".into());
    }
    let port = match req.get("port").filter(|p| !p.is_null()) {
        Some(p) => p
            .as_u64()
            .and_then(|p| u16::try_from(p).ok())
            .filter(|p| *p > 0)
            .ok_or("port: 1 to 65535")?,
        None => existing
            .and_then(|x| x.get("port")?.as_u64()?.try_into().ok())
            .or(local.port.filter(|_| local_host))
            .unwrap_or(4455),
    };
    item.insert("port".into(), port.into());
    let from = match req.get("password").and_then(Value::as_str) {
        Some(p) => {
            item.insert("password".into(), p.into());
            "given"
        }
        None => match &local.password {
            Some(p) if local_host && local.port.unwrap_or(4455) == port && local.auth_required != Some(false) => {
                item.insert("password".into(), p.clone().into());
                "obs_settings"
            }
            _ if !s(&item, "password").is_empty() => "kept",
            _ => "none",
        },
    };
    item.insert("autoConnect".into(), req["connect"].as_bool().unwrap_or(true).into());
    Ok((item, from))
}

/// What to tell the user about OBS after a quick setup, from its own settings.
pub fn obs_next_steps(local: &crate::core::doctor::ObsLocal, password: &str) -> Vec<String> {
    let mut steps = Vec::new();
    if !local.installed {
        steps.push(
            "OBS Studio was not found on this computer: install it, or enter the host of the computer running it."
                .into(),
        );
    }
    if local.websocket_enabled == Some(false) {
        steps
            .push("In OBS, open Tools and choose WebSocket Server Settings. Enable the server and click Apply.".into());
    }
    if local.auth_required == Some(true) && password == "none" {
        steps.push(
            "OBS asks for a password: copy it from WebSocket Server Settings (Show Connect Info) into Stream Apps."
                .into(),
        );
    }
    steps.push("Then run doctor (scope obs) to check the connection.".into());
    steps
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(v: Value) -> Config {
        let mut base = serde_json::to_value(Config::default()).unwrap();
        for (k, val) in v.as_object().unwrap() {
            base[k] = val.clone();
        }
        serde_json::from_value(base).unwrap()
    }

    #[test]
    fn a_command_is_built_from_readable_values() {
        let c = command(
            &[],
            &json!({"name": "Discord", "aliases": ["!discord", " !dc ", "!DC"], "reply": "Join us",
                "platforms": ["twitch", "kick"], "permission": "moderators", "cooldownSecs": 30}),
        )
        .unwrap();
        assert_eq!(c["command"], "!discord\n!dc");
        assert_eq!(c["response"], "Join us");
        assert_eq!(c["sources"], 1 + 2_097_152);
        assert_eq!(c["permittedGroups"], json!(["Moderators"]));
        assert_eq!(c["grantType"], 0);
        assert_eq!(c["userCooldown"], 30);
        assert_eq!(c["globalCooldown"], 0);
        assert_eq!(c["enabled"], true);
        assert!(!s(&c, "id").is_empty());
        let everyone = command(&[], &json!({"name": "x", "aliases": ["!x"], "reply": "y"})).unwrap();
        assert_eq!(everyone["sources"], 1 + 1024 + 2_097_152 + 4_194_304);
        assert_eq!(everyone["userCooldown"], 5);
        let owner = command(
            &[],
            &json!({"name": "x", "aliases": ["!x"], "permission": "broadcaster"}),
        )
        .unwrap();
        assert_eq!(owner["grantType"], 1);
        assert_eq!(owner["permittedGroups"], json!([]));
    }

    #[test]
    fn bad_command_values_are_refused_with_the_reason() {
        for (req, says) in [
            (json!({"aliases": ["!a"]}), "name"),
            (json!({"name": "a", "aliases": []}), "aliases"),
            (json!({"name": "a", "aliases": ["two\nlines"]}), "aliases"),
            (
                json!({"name": "a", "aliases": ["!a"], "platforms": ["myspace"]}),
                "platforms",
            ),
            (
                json!({"name": "a", "aliases": ["!a"], "permission": "admins"}),
                "permission",
            ),
            (
                json!({"name": "a", "aliases": ["!a"], "cooldownSecs": -1}),
                "cooldownSecs",
            ),
        ] {
            let error = command(&[], &req).unwrap_err();
            assert!(error.contains(says), "{req}: {error}");
        }
    }

    #[test]
    fn an_alias_in_use_is_refused_unless_its_command_is_off() {
        let existing = vec![object(
            json!({"id": "c1", "name": "Socials", "enabled": true, "command": "!discord\n!dc"}),
        )];
        let error = command(&existing, &json!({"name": "x", "aliases": ["!DC"]})).unwrap_err();
        assert!(error.contains("Socials") && error.contains("c1"), "{error}");
        let off = vec![object(
            json!({"id": "c1", "name": "Socials", "enabled": false, "command": "!dc"}),
        )];
        assert!(command(&off, &json!({"name": "x", "aliases": ["!dc"]})).is_ok());
    }

    #[test]
    fn triggers_come_from_events_commands_timers_and_codes() {
        let c = config(json!({
            "commands": [{"id": "c1", "name": "hi", "enabled": true, "command": "!hi"}],
            "timers": [{"id": "t1", "name": "Socials", "enabled": true, "interval": 600}],
        }));
        assert_eq!(
            edit::kind(&trigger(&c, &json!({"event": "twitch.follow"})).unwrap().0),
            101
        );
        assert_eq!(
            edit::kind(&trigger(&c, &json!({"event": "TikTokGift"})).unwrap().0),
            41002
        );
        assert_eq!(
            edit::kind(&trigger(&c, &json!({"event": "kick.sub"})).unwrap().0),
            35014
        );
        let (t, made) = trigger(&c, &json!({"command": "!HI"})).unwrap();
        assert_eq!(
            (edit::kind(&t), t["commandId"].as_str(), made.is_none()),
            (401, Some("c1"), true)
        );
        let (t, made) = trigger(&c, &json!({"command": "!new"})).unwrap();
        let made = made.unwrap();
        assert_eq!(t["commandId"], made["id"]);
        assert_eq!(made["command"], "!new");
        let (t, _) = trigger(&c, &json!({"timer": "socials"})).unwrap();
        assert_eq!(t["timerId"], "t1");
        let (t, _) = trigger(&c, &json!({"code": 107, "fields": {"minViewers": 5}})).unwrap();
        assert_eq!((edit::kind(&t), t["minViewers"].clone()), (107, json!(5)));
        assert!(trigger(&c, &json!({"event": "myspace.poke"}))
            .unwrap_err()
            .contains("twitch.follow"));
        assert!(trigger(&c, &json!({"timer": "nope"})).is_err());
        assert!(trigger(&c, &json!({"code": 4_000_000})).is_err());
        assert!(trigger(&c, &json!({})).is_err());
    }

    #[test]
    fn steps_resolve_to_real_sub_actions() {
        let c = config(json!({
            "obs": {"connections": [{"id": "o1", "name": "Main OBS"}]},
            "actions": {"actions": [{"id": "a1", "name": "Shoutout", "enabled": true, "triggers": [], "subActions": []}]},
        }));
        let code = |spec: Value| edit::kind(&step(&c, &spec, false).unwrap());
        assert_eq!(code(json!({"say": "hi"})), 99720);
        assert_eq!(code(json!({"delayMs": 500})), 1002);
        assert_eq!(code(json!({"playSound": "a.wav"})), 1);
        assert_eq!(code(json!({"speak": "hi"})), 99320);
        assert_eq!(code(json!({"obsScene": "Main", "connection": "main obs"})), 34);
        assert_eq!(
            code(json!({"obsSourceVisible": {"scene": "Main", "source": "Cam", "visible": false}})),
            30
        );
        assert_eq!(code(json!({"setGlobal": {"name": "n", "value": 1}})), 122);
        assert_eq!(code(json!({"runAction": "shoutout"})), 4);
        assert_eq!(
            code(json!({"discordWebhook": {"url": "https://discord.com/api/webhooks/x", "message": "live"}})),
            7001
        );
        assert_eq!(code(json!({"code": 10, "fields": {"text": "x"}})), 10);
        let say = step(&c, &json!({"say": "hi", "platform": "kick"}), false).unwrap();
        assert_eq!(say["platforms"], json!(["kick"]));
        assert_eq!(step(&c, &json!({"say": "hi"}), false).unwrap()["platforms"], json!([]));
        assert_eq!(
            step(&c, &json!({"say": "hi"}), true).unwrap()["platforms"]
                .as_array()
                .unwrap()
                .len(),
            4
        );
        assert_eq!(
            step(&c, &json!({"obsScene": "Main", "connection": "main obs"}), false).unwrap()["connectionId"],
            "o1"
        );
        assert_eq!(
            step(&c, &json!({"playSound": "a.wav", "volume": 0.5}), false).unwrap()["volume"],
            50
        );
        assert_eq!(
            step(
                &c,
                &json!({"obsSourceVisible": {"scene": "M", "source": "C", "visible": false}}),
                false
            )
            .unwrap()["state"],
            1
        );
        for bad in [
            json!({"runAction": "missing"}),
            json!({"obsScene": "x", "connection": "missing"}),
            json!({"discordWebhook": {"url": "http://insecure"}}),
            json!({"say": "x", "platform": "myspace"}),
            json!({"code": 4_000_000}),
            json!({"dance": true}),
            json!("say hi"),
        ] {
            assert!(step(&c, &bad, false).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_patch_changes_only_the_named_known_fields() {
        let item = object(json!({"id": "c1", "name": "hi", "enabled": true, "custom": "kept", "userCooldown": 5}));
        let out = merge(
            "command",
            &item,
            &object(json!({"enabled": false, "response": "hello"})),
        )
        .unwrap();
        assert_eq!(out["enabled"], false);
        assert_eq!(out["response"], "hello");
        assert_eq!(out["custom"], "kept");
        assert_eq!(out["userCooldown"], 5);
        assert!(merge("command", &item, &object(json!({"id": "x"})))
            .unwrap_err()
            .contains("id"));
        let typo = merge("command", &item, &object(json!({"enabld": false}))).unwrap_err();
        assert!(typo.contains("enabld") && typo.contains("enabled"), "{typo}");
        assert!(merge("command", &item, &object(json!({"enabled": "no"})))
            .unwrap_err()
            .contains("true or false"));
        assert!(merge("command", &item, &Map::new()).is_err());
    }

    #[test]
    fn patched_finds_the_item_and_keeps_aliases_unique() {
        let c = config(json!({
            "commands": [{"id": "c1", "name": "one", "enabled": true, "command": "!one"},
                         {"id": "c2", "name": "two", "enabled": true, "command": "!two"}],
            "actions": {"actions": [{"id": "a1", "name": "Greet", "enabled": true, "triggers": [], "subActions": []}]},
        }));
        let (kind, item) = patched(&c, "command", "c1", &json!({"response": "hi"})).unwrap();
        assert_eq!((kind, item["response"].as_str()), ("command", Some("hi")));
        assert!(patched(&c, "command", "c1", &json!({"command": "!two"}))
            .unwrap_err()
            .contains("two"));
        assert!(patched(&c, "command", "c1", &json!({"command": "!one\n!uno"})).is_ok());
        let (kind, action) = patched(&c, "action", "greet", &json!({"enabled": false})).unwrap();
        assert_eq!((kind, action["enabled"].as_bool()), ("action", Some(false)));
        assert!(patched(&c, "action", "a1", &json!({"subActions": [{"type": 4_000_000}]})).is_err());
        assert!(patched(&c, "widget", "x", &json!({})).is_err());
        assert!(patched(&c, "timer", "none", &json!({"enabled": true})).is_err());
        assert_eq!(patch_kind("user_group").unwrap(), "group");
    }

    #[test]
    fn obs_quickstart_fills_in_from_obs_settings_and_never_says_the_password() {
        let c = config(json!({}));
        let local = crate::core::doctor::ObsLocal {
            installed: true,
            websocket_enabled: Some(true),
            port: Some(4466),
            auth_required: Some(true),
            password: Some("from-obs".into()),
            ..Default::default()
        };
        let (item, from) = obs_item(&c, &json!({}), &local).unwrap();
        assert_eq!(
            (item["name"].as_str(), item["host"].as_str(), item["port"].as_u64()),
            (Some("OBS Studio"), Some("127.0.0.1"), Some(4466))
        );
        assert_eq!((item["password"].as_str(), from), (Some("from-obs"), "obs_settings"));
        let (item, from) = obs_item(
            &c,
            &json!({"host": "10.0.0.2", "port": 4455, "password": "mine"}),
            &local,
        )
        .unwrap();
        assert_eq!(
            (item["host"].as_str(), item["port"].as_u64(), from),
            (Some("10.0.0.2"), Some(4455), "given")
        );
        let (remote, from) = obs_item(&c, &json!({"host": "10.0.0.2", "connect": false}), &local).unwrap();
        assert_eq!(from, "none");
        assert_eq!(remote["password"], "");
        assert_eq!(remote["autoConnect"], false);
        assert_eq!(remote["port"], 4455);
        assert!(obs_item(&c, &json!({"port": 70000}), &local).is_err());
        let off = crate::core::doctor::ObsLocal {
            installed: true,
            websocket_enabled: Some(false),
            auth_required: Some(true),
            ..Default::default()
        };
        let steps = obs_next_steps(&off, "none").join(" ");
        assert!(steps.contains("WebSocket Server Settings") && steps.contains("password"));
        assert!(!steps.contains("from-obs"));
        let existing = config(
            json!({"obs": {"connections": [{"id": "o1", "name": "Local", "host": "127.0.0.1", "port": 4455, "password": "old"}]}}),
        );
        let (item, from) = obs_item(&existing, &json!({}), &crate::core::doctor::ObsLocal::default()).unwrap();
        assert_eq!((item["id"].as_str(), from), (Some("o1"), "kept"));
    }

    #[test]
    fn only_chat_delays_and_globals_are_tried_offline() {
        assert!(offline_safe(
            &json!({"subActions": [{"type": 99720}, {"type": 1002}, {"type": 122}]})
        ));
        assert!(!offline_safe(&json!({"subActions": [{"type": 99720}, {"type": 7001}]})));
    }

    #[test]
    fn creating_saves_through_the_engine() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(json!({"actions": []}));
            let made = create_command(
                &engine,
                &json!({"name": "Lurk", "aliases": ["!lurk"], "reply": "Enjoy, %user%"}),
            )
            .unwrap();
            assert_eq!(made["aliases"], json!(["!lurk"]));
            assert!(made["warnings"]
                .as_array()
                .unwrap()
                .iter()
                .any(|w| w.as_str().unwrap().contains("not connected")));
            assert_eq!(engine.config().commands.len(), 1);
            assert!(create_command(&engine, &json!({"name": "Again", "aliases": ["!LURK"], "reply": "x"})).is_err());
            let spec =
                json!({"name": "Thanks", "trigger": {"command": "!thanks"}, "steps": [{"say": "Thanks %user%"}]});
            let preview = automation(&engine, &spec).unwrap();
            assert_eq!(preview["saved"], false);
            assert_eq!(engine.config().actions.actions.len(), 0);
            let mut save = json!({"save": true});
            save["built"] = json!({"action": preview["action"], "command": preview["command"]});
            let saved = automation(&engine, &save).unwrap();
            assert_eq!(saved["actionId"], preview["actionId"]);
            let c = engine.config();
            assert_eq!(c.actions.actions.len(), 1);
            assert_eq!(c.commands.len(), 2);
            assert_eq!(c.actions.actions[0].triggers[0]["commandId"], preview["commandId"]);
            drop(c);
            assert!(automation(
                &engine,
                &json!({"name": "thanks", "trigger": {"event": "twitch.follow"}, "steps": [{"say": "x"}]})
            )
            .unwrap_err()
            .contains("already exists"));
            assert!(automation(
                &engine,
                &json!({"name": "Empty", "trigger": {"event": "twitch.follow"}, "steps": []})
            )
            .is_err());
        });
    }
}

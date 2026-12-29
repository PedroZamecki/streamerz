//! The MCP tools as the core sees them: a category and an effect for each, how the assistant's broker
//! treats a call (allow, review, always ask, refuse), and which ones the Tool explorer may try. One table
//! for the AI & MCP page, the assistant and the tests, so a tool is never classified in two places.

use serde_json::{json, Value};

/// What a tool does to the world.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    /// Looks only.
    Read,
    /// Changes Streamerz's own settings or items, and can be changed back.
    Edit,
    /// Reaches another program or service (OBS, a platform, the speakers, chat).
    External,
    /// Deletes or overwrites something.
    Destructive,
    /// Depends on its arguments (a list or a play).
    Mixed,
    /// Not classified: refused for the assistant.
    Unknown,
}

impl Effect {
    pub fn id(self) -> &'static str {
        match self {
            Effect::Read => "read",
            Effect::Edit => "edit",
            Effect::External => "external",
            Effect::Destructive => "destructive",
            Effect::Mixed => "mixed",
            Effect::Unknown => "unknown",
        }
    }
}

/// A file named by its path on this computer rather than as one of Streamerz's.
fn outside(path: &Value) -> bool {
    path.as_str().is_some_and(|path| {
        let path = path.trim();
        path.starts_with(['/', '\\', '~']) || path.contains(':') || path.contains("..")
    })
}

/// How the assistant's broker treats one call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Class {
    /// A read with no side effect: it runs.
    Allow,
    /// A reversible edit of Streamerz's own items: reviewed first unless the chat applies directly.
    Review,
    /// Deleting, overwriting, anything external: asked every time.
    Always,
    /// Never for the assistant, with the reason.
    Refuse(&'static str),
}

const READ: &[&str] = &[
    "ask_streamer",
    "setup_overview",
    "doctor",
    "agents",
    "guide",
    "recipes",
    "docs",
    "docs_search",
    "connectors",
    "list_actions",
    "list_triggers",
    "list_subactions",
    "describe",
    "get",
    "new_action",
    "list_action_groups",
    "export_actions",
    "export_group",
    "group_meta",
    "group_variables",
    "template_check",
    "list_templates",
    "describe_entity",
    "entity_form",
    "entity_draft",
    "automation_warnings",
    "action_history",
    "run_scenario",
    "countdown",
    "prompts",
    "core_view",
    "stream_studio",
    "core_status",
    "core_read",
    "status",
    "log",
    "ai_context",
    "catalog",
    "chat_out",
    "wait_for",
    "preview_gift_trigger",
    "obs_inventory",
    "obs_outputs",
    "obs_layout",
    "overlays",
    "overlay_read",
    "overlay_inspect",
    "overlay_palette",
    "list_plugins",
    "song_request_template",
    "pear_song_request_template",
    "spotify_current",
    "spotify_local",
    "spotify_find",
    "spotify_player",
    "pear_status",
    "search_channels",
];

const EDIT: &[&str] = &[
    "create_chat_command",
    "create_simple_automation",
    "patch_entity",
    "save",
    "edit_entity",
    "manage_action_group",
    "action_group_icon",
    "set_group_meta",
    "set_group_variables",
    "add_template",
    "import_actions",
    "template_import",
    "core_save",
    "core_setting",
    "overlay_save",
    "overlay_rename",
    "overlay_duplicate",
    "overlay_draft",
    "overlay_connect",
    "overlay_examples",
    "table_action",
];

const DESTRUCTIVE: &[&str] = &["delete", "overlay_delete", "voice_remove"];

const EXTERNAL: &[&str] = &[
    "run_action",
    "fire_trigger",
    "inject_chat",
    "run_subaction",
    "configure_obs_quickstart",
    "obs_outputs_control",
    "stream_action",
    "obs_request",
    "overlay_add_to_obs",
    "overlay_test",
    "overlay_control",
    "overlay_publish",
    "sound_play",
    "sound_stop",
    "speak",
    "voice_install",
    "voice_mix",
    "spotify_queue",
    "spotify_playback",
    "pear_player",
    "pear_connection",
    "platform_api",
    "plugin_enable",
    "setup_backup",
    "addons",
    "modules",
    "tiktok_bridge",
    "connection",
    "template_export",
    "save_group_files",
    "template_inspect",
    "agent_setup",
    "answer_prompt",
    "obs_stage_shot",
    "overlay_shot",
    "overlay_frames",
    "ui",
    "request",
];

const MIXED: &[&str] = &[
    "ai_services",
    "floating_chat",
    "chat",
    "sounds",
    "voices",
    "tiktok_gifts",
    "core_action",
    "obs_preflight",
    "kick_follows",
    "overlay_preview",
    "overlay_generate",
    "overlay_look",
    "overlay_art",
    "overlay_history",
    "obs_face",
    "obs_transitions",
    "obs_lighter",
];

/// The tools the Tool explorer may run as a Test call: reads of local state that start nothing,
/// reach no service, read no private file and ask nothing. Anything else is shown but not run.
const TESTABLE: &[&str] = &[
    "list_triggers",
    "list_subactions",
    "describe",
    "docs",
    "docs_search",
    "guide",
    "list_templates",
    "describe_entity",
    "new_action",
    "song_request_template",
    "pear_song_request_template",
    "core_status",
    "list_actions",
    "list_action_groups",
    "list_plugins",
    "overlays",
    "catalog",
    "ai_context",
    "doctor",
    "action_history",
    "connectors",
];

pub fn effect(name: &str) -> Effect {
    if READ.contains(&name) {
        Effect::Read
    } else if EDIT.contains(&name) {
        Effect::Edit
    } else if DESTRUCTIVE.contains(&name) {
        Effect::Destructive
    } else if EXTERNAL.contains(&name) {
        Effect::External
    } else if MIXED.contains(&name) {
        Effect::Mixed
    } else {
        Effect::Unknown
    }
}

/// The group a tool is listed under in the Tool explorer.
pub fn category(name: &str) -> &'static str {
    if name.starts_with("overlay") {
        return "overlays";
    }
    if name.starts_with("obs_") || name.starts_with("stream_") || name == "configure_obs_quickstart" {
        return "obs";
    }
    if name.starts_with("spotify_")
        || name.starts_with("pear_")
        || name.starts_with("voice")
        || name.starts_with("sound")
        || matches!(name, "speak" | "song_request_template")
    {
        return "media";
    }
    if name.starts_with("core_") || matches!(name, "prompts" | "answer_prompt" | "connection" | "status" | "log") {
        return "core";
    }
    if matches!(
        name,
        "ai_context" | "ai_services" | "catalog" | "agents" | "agent_setup" | "ask_streamer"
    ) {
        return "assistant";
    }
    if matches!(
        name,
        "chat"
            | "floating_chat"
            | "chat_out"
            | "wait_for"
            | "inject_chat"
            | "search_channels"
            | "platform_api"
            | "tiktok_gifts"
            | "preview_gift_trigger"
            | "tiktok_bridge"
            | "kick_follows"
    ) {
        return "chat";
    }
    if matches!(
        name,
        "setup_overview"
            | "doctor"
            | "guide"
            | "recipes"
            | "docs"
            | "docs_search"
            | "connectors"
            | "setup_backup"
            | "addons"
            | "modules"
    ) {
        return "setup";
    }
    if matches!(name, "list_plugins" | "plugin_enable" | "ui" | "request") {
        return "advanced";
    }
    "automation"
}

fn op(args: &Value) -> &str {
    args["op"].as_str().unwrap_or_default()
}

/// How the assistant's broker treats `name` called with `args`. The arguments are read whatever alias
/// asked for the operation: a list stays a read, a play is external, a delete is always asked.
pub fn classify(name: &str, args: &Value) -> Class {
    match name {
        "floating_chat" if matches!(op(args), "" | "read" | "list" | "options" | "fonts" | "shot") => {
            return Class::Allow
        }
        "ai_services" if matches!(op(args), "" | "list" | "models") => return Class::Allow,
        // Its own look and made-up messages in that window alone: seen at once, and taken back with undo.
        "floating_chat"
            if matches!(
                op(args),
                "style" | "test" | "undo" | "redo" | "reset" | "copyLook" | "look"
            ) =>
        {
            return Class::Review
        }
        "request" => return Class::Refuse("raw requests are not available to the assistant"),
        "ui" => return Class::Refuse("the window's test tools are not available to the assistant"),
        "answer_prompt" => return Class::Refuse("only you can answer a question Streamerz asks"),
        "agent_setup" => return Class::Refuse("the assistant can't change another assistant's setup"),
        // Drawn by a browser with no window from the overlay's own files or the scene's layout: never the
        // screen, a camera or what OBS shows.
        "obs_stage_shot" | "overlay_shot" | "overlay_frames" => return Class::Allow,
        "overlay_look" if args["set"].is_null() && args["everywhere"] != true => return Class::Allow,
        "overlay_art" if !args["query"].is_null() => return Class::Allow,
        "overlay_palette"
            if args["source"] == "image" || args["path"].as_str().is_some_and(|path| !path.trim().is_empty()) =>
        {
            return Class::Refuse("local image files are not available to the assistant")
        }
        // Its frames come back as a picture.
        "obs_transitions" | "obs_lighter" if ["logo", "path", "sound"].iter().any(|key| outside(&args[*key])) => {
            return Class::Refuse(
                "files outside Streamerz are not available to the assistant: use one of an overlay's, as overlay/file",
            )
        }
        "core_setting"
            if args["key"]
                .as_str()
                .is_some_and(|key| key.contains("ai") || key.contains("assistant"))
                || args["domain"] == "ai_assistant" =>
        {
            return Class::Refuse("the assistant can't change its own permissions")
        }
        "core_action" | "core_view" if args["domain"] == "ai_assistant" || args["domain"] == "command_palette" => {
            return Class::Refuse("the assistant can't drive its own chat")
        }
        _ => {}
    }
    match effect(name) {
        Effect::Read => Class::Allow,
        Effect::Edit => Class::Review,
        Effect::Destructive | Effect::External => Class::Always,
        Effect::Unknown => Class::Refuse("this tool is not classified"),
        Effect::Mixed => {
            match name {
                "overlay_generate" => {
                    return if args["suggestionsOnly"] == true || args["dryRun"] == true {
                        Class::Allow
                    } else {
                        Class::Review
                    };
                }
                "overlay_history" => {
                    return if matches!(args["action"].as_str(), None | Some("" | "list")) {
                        Class::Allow
                    } else {
                        Class::Review
                    };
                }
                _ => {}
            }
            let reading = match name {
                "chat" => op(args) == "read",
                "sounds" | "voices" => matches!(op(args), "" | "list"),
                "tiktok_gifts" => args["refresh"] != true,
                "obs_preflight" => matches!(op(args), "" | "check"),
                "kick_follows" => matches!(op(args), "" | "status"),
                "overlay_preview" => op(args) == "status",
                "obs_face" => matches!(op(args), "gallery" | "list" | "status" | "picture" | "art"),
                "obs_transitions" => matches!(op(args), "list" | "preview"),
                "obs_lighter" => matches!(op(args), "list" | "check" | "stop"),
                _ => false,
            };
            // Anything but a read of a mixed tool may change something outside: asked every time.
            if reading {
                Class::Allow
            } else {
                Class::Always
            }
        }
    }
}

/// Whether the explorer may run `name` as a Test call, and why not.
pub fn testable(name: &str) -> Result<(), &'static str> {
    if TESTABLE.contains(&name) {
        Ok(())
    } else if effect(name) == Effect::Read {
        Err("mcp.test.reads_outside")
    } else {
        Err("mcp.test.changes")
    }
}

/// One tool for the explorer: name, category, effect, description and schema.
pub fn describe(name: &str) -> Option<Value> {
    let (name, about, props, required) = crate::mcp::TOOLS.iter().find(|tool| tool.0 == name)?;
    let properties: Value = serde_json::from_str(props).unwrap_or_else(|_| json!({}));
    Some(
        json!({"name": name, "category": category(name), "description": about, "effect": effect(name).id(),
        "inputSchema": {"type": "object", "properties": properties, "required": required},
        "testable": testable(name).is_ok()}),
    )
}

/// Every tool's name, in the registry's order.
pub fn names() -> impl Iterator<Item = &'static str> {
    crate::mcp::TOOLS.iter().map(|tool| tool.0)
}

/// The request a Test call sends to the core's own dispatcher, or its answer when it needs none.
pub fn test_request(name: &str, args: &Value) -> Result<Result<Value, Value>, String> {
    testable(name).map_err(|key| crate::i18n::tr(key).to_owned())?;
    crate::mcp::validate_arguments(name, args).map_err(|error| error.description.clone())?;
    let s = |key: &str| args[key].as_str().unwrap_or_default().to_owned();
    let filter = |list: &[(u32, &str)], key: &str| -> Vec<Value> {
        let wanted = s(key).to_lowercase();
        list.iter()
            .filter(|(_, name)| name.to_lowercase().contains(&wanted))
            .map(|(code, name)| json!([code, name]))
            .collect()
    };
    Ok(match name {
        "list_triggers" => Ok(json!({"triggers": filter(crate::types::TRIGGERS, "filter")})),
        "list_subactions" => Ok(json!({"subActions": filter(crate::types::SUB_ACTIONS, "filter")})),
        "describe" => {
            let code = args["code"]
                .as_u64()
                .and_then(|c| u32::try_from(c).ok())
                .ok_or("code: a 32-bit number")?;
            Ok(crate::automation::describe(&s("kind"), code)?)
        }
        "docs" => {
            let code = args["code"].as_u64().ok_or("code: a number")? as u32;
            Ok(crate::docs::entry(&s("kind"), code)
                .map(|entry| json!({"title": entry.title, "file": entry.file, "text": entry.text}))
                .ok_or("no page for that code")?)
        }
        "docs_search" => Ok(json!({"found": crate::docs::search(&s("query")).into_iter().take(20)
            .map(|entry| json!({"kind": entry.kind, "code": entry.code, "title": entry.title}))
            .collect::<Vec<_>>()})),
        "guide" => Ok(match s("name").trim() {
            "" => json!({"guides": crate::docs::guides()}),
            name => json!({"text": crate::docs::guide(name).ok_or("no guide by that name")?}),
        }),
        "list_templates" => Ok(json!({"templates": crate::templates::TEMPLATES.iter()
            .map(|template| json!({"name": template.name, "title": template.title(), "about": template.description()}))
            .collect::<Vec<_>>()})),
        "describe_entity" => Ok(crate::automation::entities::describe(&s("kind"))?),
        "new_action" => {
            Ok(serde_json::to_value(crate::edit::new_action(&s("name"), &s("group"))).map_err(|e| e.to_string())?)
        }
        "song_request_template" | "pear_song_request_template" => {
            let made = if name == "pear_song_request_template" {
                crate::templates::pear_songs::made()
            } else {
                crate::templates::songs::made()
            };
            Ok(json!({"actions": made.actions.len(), "commands": made.commands.len(), "groups": made.groups.len()}))
        }
        "core_status" => Err(json!({"request": "StreamerzCoreStatus"})),
        "list_actions" => Err(json!({"request": "GetActions"})),
        "list_action_groups" => Err(json!({"request": "StreamerzActionGroups"})),
        "list_plugins" => Err(json!({"request": "StreamerzPlugins"})),
        "overlays" => Err(json!({"request": "StreamerzOverlay", "op": "list"})),
        "catalog" => Err(json!({"request": "StreamerzCatalog"})),
        "ai_context" => Err(json!({"request": "StreamerzAiContext", "domain": s("domain")})),
        "doctor" => Err(json!({"request": "StreamerzDoctor", "scope": s("scope"), "selected": args["selected"]})),
        "action_history" => Err(json!({"request": "StreamerzActionHistory", "args": args["args"]})),
        "connectors" => Err(json!({"request": "StreamerzConnectors"})),
        _ => return Err(crate::i18n::tr("mcp.test.changes").to_owned()),
    })
}

/// A tool's answer cut to what a page shows: the JSON, at most `limit` bytes, with secrets taken out.
pub fn bounded(answer: &Value, limit: usize) -> (String, bool) {
    let mut redacted = answer.clone();
    let mut withheld = 0;
    super::ai_context::redact(&mut redacted, &mut withheld);
    let text = serde_json::to_string_pretty(&redacted).unwrap_or_default();
    if text.len() <= limit {
        return (text, false);
    }
    let mut end = limit;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    (text[..end].to_owned(), true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_registered_tool_has_an_effect_and_a_category() {
        for name in names() {
            assert_ne!(effect(name), Effect::Unknown, "{name} is not classified");
            let label = format!("mcp.category.{}", category(name));
            assert!(crate::i18n::lookup(&label).is_some(), "{name}: {label}");
            assert!(describe(name).is_some());
        }
        for name in TESTABLE {
            assert!(names().any(|tool| tool == *name), "{name} is not a tool");
        }
    }

    #[test]
    fn the_assistant_reads_freely_and_is_asked_or_refused_for_the_rest() {
        assert_eq!(classify("list_actions", &json!({})), Class::Allow);
        assert_eq!(classify("chat", &json!({"op": "read"})), Class::Allow);
        assert_eq!(classify("chat", &json!({"op": "send", "text": "hi"})), Class::Always);
        assert_eq!(classify("sounds", &json!({})), Class::Allow);
        assert_eq!(classify("sounds", &json!({"op": "play"})), Class::Always);
        assert_eq!(classify("create_chat_command", &json!({})), Class::Review);
        assert_eq!(classify("delete", &json!({})), Class::Always);
        assert_eq!(classify("run_action", &json!({})), Class::Always);
        assert_eq!(classify("core_action", &json!({"action": "delete"})), Class::Always);
        for refused in ["request", "ui", "answer_prompt", "agent_setup", "nope"] {
            assert!(matches!(classify(refused, &json!({})), Class::Refuse(_)), "{refused}");
        }
        for picture in ["obs_stage_shot", "overlay_shot", "overlay_frames", "recipes"] {
            assert_eq!(classify(picture, &json!({})), Class::Allow, "{picture}");
        }
        assert_eq!(classify("overlay_palette", &json!({"source": "preset"})), Class::Allow);
        assert!(matches!(
            classify("overlay_palette", &json!({"source": "image", "path": "/tmp/a.png"})),
            Class::Refuse(_)
        ));
        assert_eq!(
            classify("overlay_generate", &json!({"suggestionsOnly": true})),
            Class::Allow
        );
        assert_eq!(classify("overlay_generate", &json!({"dryRun": true})), Class::Allow);
        assert_eq!(classify("overlay_generate", &json!({"type": "alerts"})), Class::Review);
        assert_eq!(
            classify("overlay_duplicate", &json!({"overlay": "Alerts"})),
            Class::Review
        );
        assert_eq!(
            classify("overlay_history", &json!({"overlay": "Alerts", "action": "list"})),
            Class::Allow
        );
        assert_eq!(
            classify("overlay_history", &json!({"overlay": "Alerts", "action": "undo"})),
            Class::Review
        );
        assert!(matches!(
            classify("core_setting", &json!({"domain": "settings", "key": "ai_assistant"})),
            Class::Refuse(_)
        ));
        assert!(matches!(
            classify("core_action", &json!({"domain": "ai_assistant", "action": "set_mode"})),
            Class::Refuse(_)
        ));
    }

    #[test]
    fn only_audited_local_reads_can_be_test_called() {
        assert!(testable("list_triggers").is_ok());
        assert!(testable("catalog").is_ok());
        for name in [
            "run_action",
            "delete",
            "obs_inventory",
            "spotify_current",
            "chat",
            "core_action",
            "request",
        ] {
            assert!(testable(name).is_err(), "{name}");
            assert!(test_request(name, &json!({})).is_err(), "{name}");
        }
        let triggers = test_request("list_triggers", &json!({"filter": "follow"}))
            .unwrap()
            .unwrap();
        assert!(triggers["triggers"].as_array().is_some_and(|list| !list.is_empty()));
        assert!(
            test_request("list_triggers", &json!({"bogus": 1})).is_err(),
            "arguments are validated"
        );
        assert_eq!(
            test_request("core_status", &json!({})).unwrap().unwrap_err()["request"],
            "StreamerzCoreStatus"
        );
    }

    #[test]
    fn a_bounded_answer_is_cut_and_has_no_secrets() {
        let (text, cut) = bounded(&json!({"password": "hunter2", "name": "x".repeat(100)}), 40);
        assert!(cut && text.len() <= 40);
        let (text, cut) = bounded(&json!({"password": "hunter2", "name": "ok"}), 1000);
        assert!(!cut && !text.contains("hunter2") && text.contains("ok"));
    }
}

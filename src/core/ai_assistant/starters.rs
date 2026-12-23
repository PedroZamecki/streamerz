//! The three suggestions each page gives an empty chat.

use super::*;

pub(super) const STARTERS: &[(&str, &[(&str, &str)])] = &[
    (
        "stream",
        &[
            ("check", "circle-check"),
            ("title", "pencil"),
            ("layout", "layout-template"),
        ],
    ),
    (
        "overlays",
        &[("alert", "bell"), ("fit", "move"), ("test", "flask-conical")],
    ),
    (
        "actions",
        &[("explain", "info"), ("command", "terminal"), ("trigger", "zap")],
    ),
    (
        "accounts",
        &[
            ("check", "circle-check"),
            ("roles", "users"),
            ("setup", "message-square"),
        ],
    ),
    (
        "integrations",
        &[("setup", "plug"), ("error", "triangle-alert"), ("music", "music")],
    ),
    (
        "moderation",
        &[
            ("rules", "shield"),
            ("queue", "list-ordered"),
            ("safety", "shield-check"),
        ],
    ),
    (
        "chat",
        &[("feeds", "message-square"), ("modes", "info"), ("reply", "pencil")],
    ),
    (
        "settings",
        &[("find", "search"), ("review", "list-checks"), ("performance", "gauge")],
    ),
    (
        "backups",
        &[("last", "archive"), ("restore", "history"), ("space", "hard-drive")],
    ),
    (
        "default",
        &[
            ("explain", "info"),
            ("check", "triangle-alert"),
            ("next", "arrow-right"),
        ],
    ),
];

/// The starter set a page gets.
fn starter_set(domain: &str) -> &'static str {
    match domain {
        "stream" | "stream_apps" => "stream",
        "overlays" => "overlays",
        "actions" | "commands" | "timers" | "templates" | "queues" | "groups" | "files" | "globals" => "actions",
        "accounts" | "community" => "accounts",
        "integrations" | "servers" | "plugins" | "sounds" => "integrations",
        "moderation" => "moderation",
        "chat" | "polls" | "rewards" => "chat",
        "settings" | "addons" | "quick_configure" | "mcp" => "settings",
        "backups" => "backups",
        _ => "default",
    }
}

pub(super) fn starters(domain: &str) -> Vec<Value> {
    let set = starter_set(domain);
    STARTERS
        .iter()
        .find(|(id, _)| *id == set)
        .map(|(_, items)| {
            items
                .iter()
                .map(|(id, icon)| {
                    json!({"id": format!("{set}.{id}"), "icon": icon,
                        "label": crate::i18n::lookup(&format!("ai.starter.label.{set}_{id}")).unwrap_or_default(), "prompt": crate::i18n::lookup(&format!("ai.starter.prompt.{set}_{id}")).unwrap_or_default()})
                })
                .collect()
        })
        .unwrap_or_default()
}

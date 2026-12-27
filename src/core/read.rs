//! Core state queries. Values cross adapters without exposing account credentials.

use crate::engine::Engine;
use serde_json::{json, Value};
use std::rc::Rc;

/// What `read` answers, for the test of its MCP tool.
#[cfg(test)]
pub const DOMAINS: &[&str] = &[
    "actions",
    "commands",
    "timers",
    "files",
    "queues",
    "groups",
    "globals",
    "community",
    "history",
    "chat",
    "polls",
    "accounts",
    "servers",
    "stream_apps",
    "integrations",
    "donations",
    "plugins",
    "settings",
    "log",
    "crashes",
    "backups",
    "mcp",
    "stream",
    "moderation",
    "rewards",
    "floating_windows",
    "overlays",
    "faces",
    "sounds",
];

/// The address a local MCP client uses to reach the configured WebSocket listener.
pub(crate) fn mcp_url(host: &str, port: u64, path: &str) -> String {
    let host = match host {
        "" | "0.0.0.0" | "*" => "127.0.0.1",
        "::" | "[::]" => "::1",
        host => host,
    };
    if host.contains(':') && !host.starts_with('[') {
        format!("ws://[{host}]:{port}{path}")
    } else {
        format!("ws://{host}:{port}{path}")
    }
}

/// `mcp_url` of this Streamerz.
pub(crate) fn own_mcp_url(config: &crate::Config) -> String {
    let websocket = &config.websockets;
    mcp_url(&websocket.address, websocket.port.into(), &websocket.endpoint)
}

pub fn read(engine: &Rc<Engine>, domain: &str) -> Result<Value, String> {
    // These are read as their pages show them (nothing is fetched to read them).
    let page = match domain {
        "stream" => Some(super::stream::read(engine, false)),
        "moderation" => Some(super::moderation::read(engine)),
        "rewards" => Some(super::rewards::read(engine)),
        "overlays" => Some(super::overlays::read(engine, "overlays")),
        "sounds" => Some(super::sounds::read(engine)),
        _ => None,
    };
    if let Some(page) = page {
        return Ok(json!({"domain": domain, "data": page?}));
    }
    let config = engine.config();
    let data = match domain {
        // A protected template's actions are read as what anyone may see of them.
        "actions" => json!(config
            .actions
            .actions
            .iter()
            .map(|action| if crate::groups::group_protected(&config, &action.group) {
                crate::groups::public_action(action)
            } else {
                json!(action)
            })
            .collect::<Vec<_>>()),
        "commands" => json!(config.commands),
        "timers" => json!(config.timers),
        "floating_windows" => json!(config.window.floating_windows),
        "files" => json!({"watchers": config.file_watchers, "tails": config.file_tails}),
        "queues" => json!({"queues": config.actions.queues, "pending": engine.pending()}),
        "groups" => json!(config.groups),
        "globals" => json!({"persisted": engine.globals_list(true), "temporary": engine.globals_list(false)}),
        "community" => json!(engine.user_rows()),
        "history" => json!(engine.history().iter().rev().map(|record| json!({
            "actionId": record.action_id, "name": record.name, "queuedAt": record.queued_at,
            "durationMs": record.ms, "args": record.args(), "after": record.after(), "outcome": record.outcome,
        })).collect::<Vec<_>>()),
        "chat" => {
            let (generation, reset, lines) = engine.chat_sync(0, 0);
            json!({"generation": generation, "reset": reset, "lines": lines})
        }
        "polls" => json!(engine.chat_polls().iter().map(|poll| json!({"platform": poll.platform, "id": poll.id, "title": poll.title, "prediction": poll.prediction, "choices": poll.choices, "ends": poll.ends, "over": poll.over})).collect::<Vec<_>>()),
        "accounts" => json!(super::modules::platforms(&config).iter().map(|platform| json!({
            "platform": platform, "channel": engine.broadcaster(platform), "connected": engine.chat_connected(platform),
        })).collect::<Vec<_>>()),
        "servers" => json!({
            "websocket": {"address": config.websockets.address, "port": config.websockets.port, "enabled": config.websockets.auto_start, "authentication": config.websockets.enable_auth},
            "http": {"address": config.http.address, "port": config.http.port, "enabled": config.http.auto_start},
            "udp": {"port": config.udp.port, "enabled": config.udp.auto_start},
        }),
        "faces" => super::face_page::read(),
        "stream_apps" => json!({
            "obs": public_connections("obs_connection", &config.obs.connections),
            "streamlabs": public_connections("slobs_connection", &config.slobs.connections),
        }),
        "integrations" => json!({"pear":crate::pear::status(engine),"spotify": {"enabled": config.spotify.enabled, "localMonitor": config.spotify.local_monitor}}),
        "donations" => json!({"streamElements": engine.donations.borrow().streamelements.get(), "streamlabs": engine.donations.borrow().streamlabs.get()}),
        "plugins" => json!(engine.plugins_on().iter().map(|(id, manifest)| json!({"id": id, "manifest": manifest})).collect::<Vec<_>>()),
        "settings" => json!({"theme": config.theme, "locale": config.locale, "animations": config.animations, "startHidden": config.start_hidden,
            "memorySaver": config.memory_saver, "autostart": config.autostart, "notifications": config.notifications,
            "dateFormat": config.date_format, "timeFormat": config.time_format, "debugLog": config.debug_log}),
        "log" => json!(crate::log_tail_tagged(500)),
        "crashes" => json!(crate::crash::reports().iter().map(|report| json!({
            "path": report.path, "made": report.made, "version": report.version, "what": report.what, "seen": report.seen,
        })).collect::<Vec<_>>()),
        "backups" => json!(crate::backup::list().iter().map(|backup| json!({"name": backup.name(), "info": backup.info, "size": backup.size})).collect::<Vec<_>>()),
        "mcp" => {
            let server = crate::agents::Server::this(own_mcp_url(&config));
            json!(crate::agents::found(&crate::agents::Places::here(), &server).iter().map(|agent| json!({
                "id": agent.kind.id, "name": agent.kind.name, "state": format!("{:?}", agent.state).to_lowercase(), "config": agent.file,
                "terminal": agent.cli.is_some(),
            })).collect::<Vec<_>>())
        }
        _ => return Err(format!("unknown core domain {domain}")),
    };
    Ok(json!({"domain": domain, "data": data}))
}

fn public_connections(kind: &str, connections: &[crate::model::Obj]) -> Vec<Value> {
    connections
        .iter()
        .map(|connection| {
            let info = super::connections::normalize(kind, connection);
            let mut result = json!({
                "id": info.id, "name": info.name, "address": info.address,
                "autoConnect": info.auto_connect, "reconnect": info.reconnect, "retryInterval": info.retry_interval,
            });
            if kind == "slobs_connection" {
                result["default"] = info.is_default.into();
            }
            for key in ["host", "port", "version"] {
                if let Some(value) = connection.get(key) {
                    result[key] = value.clone();
                }
            }
            result
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn connection_reads_normalize_legacy_flags_and_omit_credentials() {
        let obs = json!({
            "id": "obs", "host": "localhost", "port": 4455, "reconnectOnDisconnect": false,
            "password": "private", "token": "private", "futureSecret": "private",
        });
        assert_eq!(
            public_connections("obs_connection", std::slice::from_ref(obs.as_object().unwrap())),
            vec![json!({
                "id": "obs", "name": "OBS", "host": "localhost", "port": 4455, "address": "localhost:4455",
                "autoConnect": true, "reconnect": false, "retryInterval": 5,
            })],
        );
        let slobs = json!({
            "id": "desktop", "name": "Desktop", "reconnectOnDisconnect": true, "default": true, "token": "private",
        });
        assert_eq!(
            public_connections("slobs_connection", std::slice::from_ref(slobs.as_object().unwrap())),
            vec![json!({
                "id": "desktop", "name": "Desktop", "address": "127.0.0.1:59650",
                "autoConnect": false, "reconnect": true, "retryInterval": 30, "default": true,
            })],
        );
    }

    #[test]
    fn mcp_url_uses_loopback_for_wildcards_and_brackets_ipv6() {
        for host in ["", "*", "0.0.0.0"] {
            assert_eq!(mcp_url(host, 8090, "/mcp"), "ws://127.0.0.1:8090/mcp");
        }
        for host in ["::", "[::]", "::1", "[::1]"] {
            assert_eq!(mcp_url(host, 8080, "/"), "ws://[::1]:8080/");
        }
        assert_eq!(mcp_url("example.test", 8080, "/"), "ws://example.test:8080/");
        assert_eq!(mcp_url("2001:db8::1", 8080, "/"), "ws://[2001:db8::1]:8080/");
    }
}

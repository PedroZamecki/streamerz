//! Connection commands and state shared by MCP and presentation adapters.
use super::view::{column, flag, note, text};
use crate::{
    automation::entities,
    engine::Engine,
    i18n::{tr, trf},
    model::Obj,
};
use serde_json::{json, Value};
use std::rc::Rc;

pub(crate) struct Normalized {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) address: String,
    pub(crate) auto_connect: bool,
    pub(crate) reconnect: bool,
    pub(crate) retry_interval: u64,
    secret: bool,
    pub(crate) is_default: bool,
}

fn format_address(host: &str, port: u16) -> String {
    if host.contains(':') && !host.starts_with('[') {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    }
}

pub(crate) fn normalize(kind: &str, item: &Obj) -> Normalized {
    if kind == "obs_connection" {
        let info = crate::obs::ObsConnInfo::from_obj(item);
        return Normalized {
            id: info.id,
            name: info.name,
            address: format_address(&info.host, info.port),
            auto_connect: info.auto_connect,
            reconnect: info.reconnect,
            retry_interval: info.retry_interval,
            secret: !info.password.is_empty(),
            is_default: false,
        };
    }
    let host = text(item, "host").trim();
    let host = if host.is_empty() { "127.0.0.1" } else { host };
    let num = |key: &str, default: u64| {
        item.get(key)
            .and_then(|v| v.as_u64().or_else(|| v.as_str().and_then(|s| s.trim().parse().ok())))
            .filter(|n| *n > 0)
            .unwrap_or(default)
    };
    let port = u16::try_from(num("port", 59650))
        .ok()
        .filter(|&p| p > 0)
        .unwrap_or(59650);
    Normalized {
        id: text(item, "id").to_owned(),
        name: text(item, "name").to_owned(),
        address: format_address(host, port),
        auto_connect: flag(item, "autoConnect"),
        reconnect: flag(item, "reconnectOnDisconnect"),
        retry_interval: num("retryInterval", 30).max(1),
        secret: !text(item, "token").is_empty(),
        is_default: flag(item, "default"),
    }
}

pub(crate) fn state_json(engine: &Rc<Engine>, kind: &str, item: &Obj) -> Value {
    let obs = kind == "obs_connection";
    let info = normalize(kind, item);
    let connected = if obs {
        engine.obs_connected(Some(&info.id))
    } else {
        engine.slobs_up(&info.id)
    };
    let failure = if !connected {
        super::status::failure(&format!("{}:{}", if obs { "obs" } else { "slobs" }, info.id))
    } else {
        None
    };
    let mut entry = json!({
        "id": info.id,
        "name": info.name,
        "connected": connected,
        "failure": failure,
        "address": info.address,
        "autoConnect": info.auto_connect,
        "reconnect": info.reconnect,
        "retryInterval": info.retry_interval,
        "secret": info.secret,
    });
    if !obs {
        entry["default"] = info.is_default.into();
    }
    entry
}

pub fn apply(engine: &Rc<Engine>, kind: &str, id: &str, action: &str) -> Result<Value, String> {
    if !matches!(kind, "obs_connection" | "slobs_connection") {
        return Err("kind: obs_connection or slobs_connection".into());
    }
    if !matches!(action, "connect" | "disconnect" | "refresh") {
        return Err("action: connect, disconnect or refresh".into());
    }
    let config = engine.config();
    let items = entities::items(&config, kind).ok_or("unknown connection kind")?;
    if !id.is_empty()
        && !items
            .iter()
            .any(|item| item.get("id").and_then(Value::as_str) == Some(id))
    {
        return Err(format!("no {kind} {id}"));
    }
    if action == "refresh" {
        let connections: Vec<Value> = items
            .iter()
            .filter(|item| id.is_empty() || item.get("id").and_then(Value::as_str) == Some(id))
            .map(|item| state_json(engine, kind, item))
            .collect();
        return Ok(json!({"accepted": true, "kind": kind, "connections": connections}));
    }
    if items.is_empty() {
        let app = if kind == "obs_connection" {
            "OBS Studio"
        } else {
            "Streamlabs Desktop"
        };
        return Err(format!(
            "No {app} connection is set up. Add one with edit_entity (kind \"{kind}\") or in Stream Apps."
        ));
    }
    let clear_ids: Vec<String> = if action == "disconnect" {
        if id.is_empty() {
            items
                .iter()
                .filter_map(|item| item.get("id").and_then(Value::as_str).map(str::to_owned))
                .collect()
        } else {
            vec![id.to_owned()]
        }
    } else {
        Vec::new()
    };
    drop(config);
    let prefix = if kind == "obs_connection" { "obs" } else { "slobs" };
    if action == "connect" && !engine.uses(prefix) {
        let name = if prefix == "obs" {
            "OBS Studio"
        } else {
            "Streamlabs Desktop"
        };
        return Err(crate::i18n::trf("modules.is_off", &[("name", name)]));
    }
    for clear_id in &clear_ids {
        super::status::clear_failure(&format!("{prefix}:{clear_id}"));
    }
    let one = (!id.is_empty()).then_some(id);
    match (kind, action) {
        ("obs_connection", "connect") => engine.obs_start().connect(one),
        ("obs_connection", "disconnect") => {
            if let Some(handle) = engine.obs() {
                handle.disconnect(one);
            }
        }
        ("slobs_connection", "connect") => engine.slobs_connect(id),
        ("slobs_connection", "disconnect") => engine.slobs_disconnect(id),
        _ => {}
    }
    crate::host::changed();
    Ok(json!({"accepted": true}))
}

/// Apply a saved or deleted Stream Apps connection (`id`) to the running ones without starting
/// inactive ones. Its old failure goes now: it was about settings that are no longer there.
pub(crate) fn config_changed(engine: &Rc<Engine>, kind: &str, id: &str) {
    // One saved for an app that was off (an assistant sets it up) is one to use.
    let use_it = |app: &str, saved: &[Obj]| {
        if !engine.uses(app) && saved.iter().any(|item| text(item, "id") == id) {
            engine.change(|config| config.modules_off.retain(|off| off != app));
        }
    };
    match kind {
        "obs_connection" => {
            super::status::clear_failure(&format!("obs:{id}"));
            use_it("obs", &engine.config().obs.connections);
            if let Some(obs) = engine.obs() {
                obs.reload();
            }
        }
        "slobs_connection" => {
            super::status::clear_failure(&format!("slobs:{id}"));
            use_it("slobs", &engine.config().slobs.connections);
            engine.slobs_sync(false);
        }
        _ => {}
    }
}

pub(super) fn table(engine: &Rc<Engine>, kind: &str) -> Result<Value, String> {
    let config = engine.config();
    let obs = kind == "obs_connection";
    let columns = if obs {
        vec![
            column("autoConnect", "lists.on_start", 72),
            column("name", "lists.obs.name", 170),
            column("state", "lists.state", 140),
            column("address", "lists.obs.address", 170),
            column("reconnect", "lists.reconnect", 140),
            column("secret", "lists.password", 120),
        ]
    } else {
        vec![
            column("autoConnect", "lists.on_start", 72),
            column("name", "lists.slobs.name", 190),
            column("state", "lists.state", 140),
            column("address", "lists.slobs.address", 170),
            column("secret", "lists.slobs.token", 120),
            column("default", "", 100),
        ]
    };
    let items = entities::items(&config, kind).ok_or("unknown connection kind")?;
    let rows = items
        .iter()
        .map(|item| {
            let info = normalize(kind, item);
            let connected = if obs {
                engine.obs_connected(Some(&info.id))
            } else {
                engine.slobs_up(&info.id)
            };
            let key = format!("{}:{}", if obs { "obs" } else { "slobs" }, info.id);
            let failure = if !connected { super::status::failure(&key) } else { None };
            let passing = !connected && super::status::passing(&engine.config(), &key);
            let state = if passing {
                tr("conns.reconnecting")
            } else {
                failure.as_ref().and_then(|f| f["text"].as_str()).unwrap_or_else(|| {
                    tr(if connected {
                        "lists.live.connected"
                    } else {
                        "lists.live.disconnected"
                    })
                })
            };
            let health = match (connected, passing, failure.is_some()) {
                (true, _, _) => "up",
                (_, true, _) => "busy",
                (_, _, true) => "attention",
                _ => "off",
            };
            let brand = if obs { "obsstudio" } else { "streamlabs" };
            let mut cells = vec![
                json!(info.auto_connect),
                json!({"text": info.name, "showTitle": true, "brand": brand}),
                json!({"health": health, "text": state}),
                json!(info.address),
            ];
            if obs {
                cells.push(if info.reconnect {
                    note(
                        "refresh-cw",
                        trf("lists.retry_every", &[("seconds", &info.retry_interval.to_string())]),
                    )
                } else {
                    note("circle-off", tr("lists.no_retry"))
                });
            }
            cells.push(note(
                if info.secret { "lock" } else { "lock-open" },
                tr(if info.secret {
                    "lists.secret_set"
                } else {
                    "lists.secret_none"
                }),
            ));
            if !obs {
                cells.push(json!(if info.is_default { tr("lists.default_badge") } else { "" }));
            }
            json!({
                "id": info.id,
                "name": info.name,
                "brand": brand,
                "connected": connected,
                "failure": failure,
                "health": health,
                "detail": state,
                "detailOk": connected,
                "autoConnect": info.auto_connect,
                "address": info.address,
                "reconnect": info.reconnect,
                "retryInterval": info.retry_interval,
                "secret": info.secret,
                "default": info.is_default,
                "enabled": true,
                "cells": cells
            })
        })
        .collect::<Vec<_>>();
    let configured = rows.len();
    let connected = rows.iter().filter(|row| row["connected"] == true).count();
    // One that needs a person is said before one that comes back by itself.
    let any = |health: &str| rows.iter().any(|row| row["health"] == health);
    let health = match connected {
        0 if any("attention") => "attention",
        0 if any("busy") => "busy",
        0 => "off",
        _ if connected == configured => "up",
        _ => "standby",
    };
    let status = if configured == 0 {
        tr("lists.stream_apps.not_configured").to_owned()
    } else if health == "busy" {
        tr("conns.reconnecting").to_owned()
    } else if connected == 0 {
        tr("lists.stream_apps.disconnected").to_owned()
    } else {
        trf(
            "lists.stream_apps.connected_count",
            &[
                ("connected", &connected.to_string()),
                ("total", &configured.to_string()),
            ],
        )
    };
    let mut actions = vec![json!("add"), json!("connect"), json!("edit"), json!("delete")];
    if obs && configured == 0 {
        // Its address and password are read from OBS's own settings, so nothing has to be typed.
        actions.insert(
            0,
            json!({"id": "connect_obs", "domain": "quick_configure", "label": tr("setup.obs.connect"), "icon": "plug",
                "primary": true, "needs": "none"}),
        );
    }
    Ok(json!({
        "kind": kind,
        "presentation": "connections",
        "brand": if obs { "obsstudio" } else { "streamlabs" },
        "title": if obs { "OBS Studio" } else { "Streamlabs Desktop" },
        "what": entities::title(kind),
        "guide": tr(if obs { "lists.stream_apps.obs_guide" } else { "lists.stream_apps.slobs_guide" }),
        "columns": columns,
        "rows": rows,
        "empty": tr(if obs { "lists.obs.empty" } else { "lists.slobs.empty" }),
        "actions": actions,
        "headerAdd": true,
        "switchToggle": true,
        "connection": {
            "health": health,
            "text": status,
            "canConnect": connected < configured,
            "canDisconnect": configured > 0
        }
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn connection_reads_and_invalid_commands_do_not_start_integrations_or_leak_secrets() {
        let mut config = crate::Config::default();
        config.obs.connections.push(json!({"id":"local","name":"Local","host":"localhost","port":4455,"password":"private-password","autoConnect":false}).as_object().unwrap().clone());
        let engine = Engine::new(std::sync::Arc::new(tokio::sync::watch::channel(config).0), |_| {});
        let model = table(&engine, "obs_connection").unwrap();
        assert!(!model.to_string().contains("private-password"));
        assert_eq!(model["presentation"], "connections");
        assert_eq!(model["actions"], json!(["add", "connect", "edit", "delete"]));
        assert_eq!(model["headerAdd"], true);
        assert_eq!(model["switchToggle"], true);
        assert_eq!(model["connection"]["canConnect"], true);
        assert_eq!(model["connection"]["canDisconnect"], true);
        assert_eq!(model["rows"][0]["connected"], false);
        assert_eq!(model["rows"][0]["autoConnect"], false);
        assert_eq!(model["rows"][0]["address"], "localhost:4455");
        assert_eq!(model["rows"][0]["secret"], true);
        let slobs = table(&engine, "slobs_connection").unwrap();
        assert_eq!(slobs["presentation"], "connections");
        assert_eq!(slobs["actions"], json!(["add", "connect", "edit", "delete"]));
        assert_eq!(slobs["headerAdd"], true);
        assert_eq!(slobs["switchToggle"], true);
        assert_eq!(slobs["connection"]["canConnect"], false);
        assert_eq!(slobs["connection"]["canDisconnect"], false);
        assert!(apply(&engine, "obs_connection", "missing", "connect").is_err());
        assert!(apply(&engine, "obs_connection", "local", "unknown").is_err());
        assert!(apply(&engine, "invalid", "", "connect").is_err());
        let refreshed = apply(&engine, "obs_connection", "local", "refresh").unwrap();
        assert!(!refreshed.to_string().contains("private-password"));
        assert_eq!(refreshed["connections"][0]["id"], "local");
        assert_eq!(refreshed["connections"][0]["connected"], false);
        assert_eq!(refreshed["connections"][0]["address"], "localhost:4455");
        let empty_connect = apply(&engine, "slobs_connection", "", "connect").unwrap_err();
        assert!(empty_connect.contains("edit_entity") && empty_connect.contains("slobs_connection"));
        assert!(engine.obs().is_none());
    }

    #[test]
    fn connect_and_disconnect_reject_empty_setup_and_refresh_reports_state_without_secrets() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let engine = Engine::new(
                std::sync::Arc::new(tokio::sync::watch::channel(crate::Config::default()).0),
                |_| {},
            );
            for (kind, action) in [
                ("obs_connection", "connect"),
                ("obs_connection", "disconnect"),
                ("slobs_connection", "connect"),
                ("slobs_connection", "disconnect"),
            ] {
                let err = apply(&engine, kind, "", action).unwrap_err();
                assert!(err.contains("edit_entity"), "{kind}/{action}: {err}");
                assert!(err.contains(kind), "{kind}/{action}: {err}");
            }
            let empty_refresh = apply(&engine, "obs_connection", "", "refresh").unwrap();
            assert_eq!(empty_refresh["connections"], json!([]));

            engine.change(|c| {
                c.obs.connections.push(
                    json!({"id": "obs-a", "name": "Main", "host": "127.0.0.1", "port": 4455, "password": "secret-obs"})
                        .as_object()
                        .unwrap()
                        .clone(),
                );
            });
            crate::core::status::record_failure("obs:obs-a", crate::core::status::Failure::Connect);
            let refreshed = apply(&engine, "obs_connection", "", "refresh").unwrap();
            assert!(!refreshed.to_string().contains("secret-obs"));
            assert_eq!(refreshed["connections"].as_array().unwrap().len(), 1);
            assert_eq!(refreshed["connections"][0]["connected"], false);
            assert_eq!(refreshed["connections"][0]["address"], "127.0.0.1:4455");
            assert!(refreshed["connections"][0]["failure"].is_object());
            crate::core::status::clear_failure("obs:obs-a");
        });
    }

    #[test]
    fn stream_apps_table_and_refresh_match_obs_and_slobs_runner_defaults() {
        let mut config = crate::Config::default();
        // Legacy OBS object: omits autoConnect, uses reconnectOnDisconnect: false, omits host/port/retryInterval.
        config.obs.connections.push(
            json!({"id": "legacy", "name": "Legacy", "reconnectOnDisconnect": false})
                .as_object()
                .unwrap()
                .clone(),
        );
        // Minimal OBS object: omits all flags so defaults from ObsConnInfo apply.
        config
            .obs
            .connections
            .push(json!({"id": "defaults"}).as_object().unwrap().clone());
        // SLOBS object with reconnectOnDisconnect and default set, omitting retryInterval.
        config.slobs.connections.push(
            json!({"id": "desk", "name": "Desk", "reconnectOnDisconnect": true, "default": true, "token": "tok"})
                .as_object()
                .unwrap()
                .clone(),
        );
        let expected_legacy = crate::obs::ObsConnInfo::from_obj(&config.obs.connections[0]);
        let expected_defaults = crate::obs::ObsConnInfo::from_obj(&config.obs.connections[1]);
        let engine = Engine::new(std::sync::Arc::new(tokio::sync::watch::channel(config).0), |_| {});

        let obs_table = table(&engine, "obs_connection").unwrap();
        assert_eq!(obs_table["rows"][0]["autoConnect"], expected_legacy.auto_connect);
        assert_eq!(obs_table["rows"][0]["reconnect"], expected_legacy.reconnect);
        assert_eq!(obs_table["rows"][0]["retryInterval"], expected_legacy.retry_interval);
        assert_eq!(
            obs_table["rows"][0]["address"],
            format!("{}:{}", expected_legacy.host, expected_legacy.port)
        );
        assert_eq!(obs_table["rows"][1]["name"], expected_defaults.name);
        assert_eq!(obs_table["rows"][1]["autoConnect"], expected_defaults.auto_connect);
        assert_eq!(obs_table["rows"][1]["reconnect"], expected_defaults.reconnect);
        assert_eq!(obs_table["rows"][1]["retryInterval"], expected_defaults.retry_interval);

        let obs_refresh = apply(&engine, "obs_connection", "legacy", "refresh").unwrap();
        assert_eq!(
            obs_refresh["connections"][0]["autoConnect"],
            expected_legacy.auto_connect
        );
        assert_eq!(obs_refresh["connections"][0]["reconnect"], expected_legacy.reconnect);

        let slobs_table = table(&engine, "slobs_connection").unwrap();
        assert_eq!(slobs_table["rows"][0]["address"], "127.0.0.1:59650");
        assert_eq!(slobs_table["rows"][0]["autoConnect"], false);
        assert_eq!(slobs_table["rows"][0]["reconnect"], true);
        assert_eq!(slobs_table["rows"][0]["retryInterval"], 30);
        assert_eq!(slobs_table["rows"][0]["default"], true);
        assert_eq!(slobs_table["rows"][0]["secret"], true);
        assert!(!slobs_table.to_string().contains("\"tok\""));

        let slobs_refresh = apply(&engine, "slobs_connection", "desk", "refresh").unwrap();
        assert_eq!(slobs_refresh["connections"][0]["reconnect"], true);
        assert_eq!(slobs_refresh["connections"][0]["default"], true);
        assert_eq!(slobs_refresh["connections"][0]["retryInterval"], 30);
        assert!(!slobs_refresh.to_string().contains("\"tok\""));
    }

    #[test]
    fn saving_or_deleting_a_failed_connection_clears_its_failure_at_once() {
        use crate::core::status::{failure, record_failure, Failure};
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let mut config = crate::Config::default();
            let item = |id: &str, port: u16| {
                json!({"id": id, "name": id, "host": "127.0.0.1", "port": port, "autoConnect": false})
                    .as_object()
                    .unwrap()
                    .clone()
            };
            config.obs.connections.push(item("obs-1", 4455));
            config.slobs.connections.push(item("slobs-1", 59650));
            config.slobs.connections.push(item("slobs-2", 59651));
            let engine = Engine::new(std::sync::Arc::new(tokio::sync::watch::channel(config).0), |_| {});
            // Failed and stopped: no runner holds them any more.
            for key in ["obs:obs-1", "slobs:slobs-1", "slobs:slobs-2"] {
                record_failure(key, Failure::Connect);
            }
            let ask = |req: Value| crate::servers::answer(&engine, &req, true).unwrap();

            let changes = crate::host::CHANGES.get();
            ask(json!({"request": "StreamerzSave", "what": "obs_connection", "item": item("obs-1", 4456)}));
            assert!(failure("obs:obs-1").is_none());
            assert!(crate::host::CHANGES.get() > changes);

            ask(json!({"request": "StreamerzDelete", "what": "slobs_connection", "id": "slobs-1"}));
            assert!(failure("slobs:slobs-1").is_none());
            assert!(failure("slobs:slobs-2").is_some());

            ask(json!({"request": "StreamerzSave", "what": "slobs_connection", "item": item("slobs-2", 59652)}));
            assert!(failure("slobs:slobs-2").is_none());
            // Saving opens nothing that was not running.
            assert!(engine.obs().is_none());
            assert!(!engine.slobs_connected());
        });
    }

    #[test]
    fn disconnecting_all_clears_failures_for_that_kind_only() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let mut config = crate::Config::default();
            config.obs.connections.push(
                json!({"id": "obs-1", "name": "OBS 1", "host": "127.0.0.1", "port": 4455, "autoConnect": false})
                    .as_object()
                    .unwrap()
                    .clone(),
            );
            config.obs.connections.push(
                json!({"id": "obs-2", "name": "OBS 2", "host": "127.0.0.1", "port": 4456, "autoConnect": false})
                    .as_object()
                    .unwrap()
                    .clone(),
            );
            config.slobs.connections.push(
                json!({"id": "slobs-1", "name": "SLOBS 1", "host": "127.0.0.1", "port": 59650, "autoConnect": false})
                    .as_object()
                    .unwrap()
                    .clone(),
            );
            config.slobs.connections.push(
                json!({"id": "slobs-2", "name": "SLOBS 2", "host": "127.0.0.1", "port": 59651, "autoConnect": false})
                    .as_object()
                    .unwrap()
                    .clone(),
            );
            let engine = Engine::new(std::sync::Arc::new(tokio::sync::watch::channel(config).0), |_| {});
            for key in ["obs:obs-1", "obs:obs-2", "slobs:slobs-1", "slobs:slobs-2"] {
                crate::core::status::record_failure(key, crate::core::status::Failure::Connect);
            }

            // Header Disconnect for OBS clears all OBS failures and leaves SLOBS failures intact.
            assert!(apply(&engine, "obs_connection", "", "disconnect").is_ok());
            assert!(crate::core::status::failure("obs:obs-1").is_none());
            assert!(crate::core::status::failure("obs:obs-2").is_none());
            assert!(crate::core::status::failure("slobs:slobs-1").is_some());
            assert!(crate::core::status::failure("slobs:slobs-2").is_some());

            // Header Disconnect for SLOBS clears all SLOBS failures.
            assert!(apply(&engine, "slobs_connection", "", "disconnect").is_ok());
            assert!(crate::core::status::failure("slobs:slobs-1").is_none());
            assert!(crate::core::status::failure("slobs:slobs-2").is_none());

            // Direct runner disconnect paths also clear failures.
            let obs = engine.obs_start();
            tokio::task::yield_now().await;
            crate::core::status::record_failure("obs:obs-1", crate::core::status::Failure::Closed);
            crate::core::status::record_failure("obs:obs-2", crate::core::status::Failure::Closed);
            obs.disconnect(None);
            tokio::task::yield_now().await;
            tokio::task::yield_now().await;
            assert!(crate::core::status::failure("obs:obs-1").is_none());
            assert!(crate::core::status::failure("obs:obs-2").is_none());

            crate::core::status::record_failure("slobs:slobs-1", crate::core::status::Failure::Closed);
            crate::core::status::record_failure("slobs:slobs-2", crate::core::status::Failure::Closed);
            engine.slobs_disconnect("");
            assert!(crate::core::status::failure("slobs:slobs-1").is_none());
            assert!(crate::core::status::failure("slobs:slobs-2").is_none());
        });
    }
}

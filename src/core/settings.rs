//! Singleton settings use the same core schemas and validation as editable list entities.
use crate::{
    automation::schema::{F, W::*},
    engine::Engine,
    i18n::{tr, trf},
    Config,
};
use serde_json::{json, Value};
use std::rc::Rc;

pub const WEBSOCKET: &[F] = &[
    ("autoStart", "On", Bool),
    ("address", "Address", Text),
    ("port", "Port", Int),
    ("endpoint", "Endpoint", Text),
    ("enableAuth", "Password required", Bool),
    ("authEnforce", "Password for every request", Bool),
    ("authPassword", "Password", Secret),
    ("allowedOrigins", "Websites allowed (also HTTP), one per line", Multi),
];
pub const HTTP: &[F] = &[
    ("autoStart", "On", Bool),
    ("address", "Address", Text),
    ("port", "Port", Int),
];
pub const UDP: &[F] = &[("autoStart", "On", Bool), ("port", "Port", Int)];
const METHODS: &[&str] = &[
    "integrations.auth.hosted",
    "integrations.auth.local_app",
    "integrations.auth.token",
];
/// The sign-in method first, then each method's own fields (shown only for it).
pub const STREAMELEMENTS: &[F] = &[
    ("method", "integrations.auth.method", Pick(METHODS)),
    ("redirect", "integrations.auth.redirect", Text),
    ("clientId", "integrations.auth.client_id", Text),
    ("clientSecret", "integrations.auth.client_secret", Secret),
    ("streamelementsToken", "integrations.auth.jwt", Secret),
];
pub const STREAMLABS: &[F] = &[
    ("method", "integrations.auth.method", Pick(METHODS)),
    ("redirect", "integrations.auth.redirect", Text),
    ("clientId", "integrations.auth.client_id", Text),
    ("clientSecret", "integrations.auth.client_secret", Secret),
    ("streamlabsToken", "integrations.auth.socket", Secret),
];
pub const KOFI: &[F] = &[
    ("verificationToken", "integrations.kofi.token", Secret),
    ("url", "integrations.http.url", Text),
];
pub const PATREON: &[F] = &[
    ("webhookSecret", "integrations.patreon.secret", Secret),
    ("url", "integrations.http.url", Text),
];
pub const DONORDRIVE: &[F] = &[
    ("donordriveInstance", "Site", Text),
    (
        "donordriveParticipantId",
        "Participant ID (the number in your page's address)",
        Text,
    ),
];

/// These forms serialize the complete settings object, including credentials from sibling forms.
pub fn shared_secret_keys(kind: &str) -> &'static [&'static str] {
    match kind {
        "server_websocket" | "mcp_connection" => &["authPassword"],
        "donations_streamelements" | "donations_streamlabs" | "donations_donordrive" => &[
            "kofiToken",
            "streamelementsToken",
            "streamlabsToken",
            "patreonWebhookSecret",
            "clientSecret",
        ],
        _ => &[],
    }
}
pub const KINDS: &[&str] = &["server_websocket", "server_http", "server_udp", "server_stream_deck"];
pub fn fields(kind: &str) -> Option<&'static [F]> {
    match kind {
        "integration_pear" => Some(&[
            ("host", "pear.host", Text),
            ("port", "field.port", Int),
            ("https", "pear.https", Bool),
            ("autoConnect", "pear.auto", Bool),
        ]),
        "mcp_connection" => Some(crate::core::pages::MCP_FIELDS),
        "donations_streamelements" => Some(STREAMELEMENTS),
        "donations_streamlabs" => Some(STREAMLABS),
        "donations_donordrive" => Some(DONORDRIVE),
        "donations_kofi" => Some(KOFI),
        "donations_patreon" => Some(PATREON),
        "server_websocket" => Some(WEBSOCKET),
        "server_http" | "server_stream_deck" => Some(HTTP),
        "server_udp" => Some(UDP),
        _ => None,
    }
}
pub fn title(kind: &str) -> &'static str {
    tr(match kind {
        "server_websocket" => "lists.servers.websocket_server",
        "server_http" => "lists.servers.http_server",
        "server_udp" => "lists.servers.udp_server",
        "server_stream_deck" => "lists.servers.stream_deck_server",
        "integration_pear" => return "Pear Desktop",
        "mcp_connection" => "agents.cfg.title",
        "donations_streamelements" => return "StreamElements",
        "donations_streamlabs" => return "Streamlabs",
        "donations_donordrive" => return "DonorDrive",
        "donations_kofi" => return "Ko-fi",
        "donations_patreon" => return "Patreon",
        _ => "forms.empty",
    })
}
pub fn read(config: &Config, kind: &str) -> Option<Value> {
    let value = match kind {
        "integration_pear" => {
            return Some(
                json!({"host":config.pear.host,"port":config.pear.port,"https":config.pear.https,"autoConnect":config.pear.auto_connect}),
            )
        }
        "server_websocket" => serde_json::to_value(&config.websockets),
        "server_http" => serde_json::to_value(&config.http),
        "server_udp" => serde_json::to_value(&config.udp),
        "server_stream_deck" => serde_json::to_value(&config.stream_deck),
        "mcp_connection" => serde_json::to_value(&config.websockets),
        "donations_kofi" => Ok(json!({"verificationToken": config.donations.kofi_token,
            "url": super::integrations::inbound_url(config, "kofi")})),
        "donations_patreon" => Ok(json!({"webhookSecret": config.donations.patreon_webhook_secret,
            "url": super::integrations::inbound_url(config, "patreon")})),
        "donations_streamelements" | "donations_streamlabs" | "donations_donordrive" => {
            // The flat settings as they always were; a provider's form adds its own sign-in fields.
            serde_json::to_value(&config.donations).map(|mut value| {
                if let Some(object) = value.as_object_mut() {
                    object.remove("streamlabs");
                    object.remove("streamelements");
                    if let Some(provider) = provider_of(kind) {
                        let oauth = config.donations.oauth(provider);
                        object.insert("method".into(), config.donations.setup_method(provider).index().into());
                        object.insert("redirect".into(), provider.redirect().into());
                        object.insert("clientId".into(), oauth.client_id.clone().into());
                        object.insert("clientSecret".into(), oauth.client_secret.clone().into());
                    }
                }
                value
            })
        }
        _ => return None,
    };
    value.ok()
}

fn provider_of(kind: &str) -> Option<crate::donations::auth::Provider> {
    crate::donations::auth::Provider::from_slug(kind.strip_prefix("donations_")?)
}

/// The donation forms' look: the method as a group of choices, each method's fields only under it,
/// and the main button saying what it will do.
pub fn decorate(kind: &str, mut form: Value) -> Value {
    form["json"] = false.into();
    match kind {
        "donations_kofi" | "donations_patreon" => {
            let service = title(kind);
            form["title"] = trf("integrations.settings", &[("service", service)]).into();
            form["fields"][1]["disabled"] = true.into();
            form["hint"] = tr(if kind == "donations_kofi" {
                "integrations.kofi.hint"
            } else {
                "integrations.patreon.hint"
            })
            .into();
            form["okLabel"] = tr("btn.save").into();
        }
        _ => {
            let Some(provider) = provider_of(kind) else {
                return form;
            };
            let name = provider.name();
            form["title"] = trf("integrations.settings", &[("service", name)]).into();
            form["hint"] = tr("integrations.auth.local_hint").into();
            form["fields"][0]["radio"] = true.into();
            form["fields"][1]["disabled"] = true.into();
            for index in 1..=3 {
                form["fields"][index]["showIf"] = json!({"field": 0, "equals": 1});
            }
            form["fields"][4]["showIf"] = json!({"field": 0, "equals": 2});
            let token_hint = if provider == crate::donations::auth::Provider::Streamlabs {
                "integrations.auth.socket_hint"
            } else {
                "integrations.auth.jwt_hint"
            };
            let mut hosted = format!(
                "{}\n{}",
                tr("integrations.auth.callback"),
                tr("integrations.auth.browser")
            );
            if provider.hosted().is_none() {
                hosted = crate::donations::auth::hosted_missing(provider);
            } else if crate::donations::auth::hosted_pending(provider) {
                hosted = crate::donations::auth::hosted_pending_text(provider);
            }
            form["hintBy"] = json!({"field": 0, "texts": [hosted, tr("integrations.auth.direct"), tr(token_hint)]});
            form["okLabelBy"] = json!({"field": 0, "labels": [
                trf("integrations.auth.sign_in", &[("service", name)]),
                tr("integrations.auth.save_login"),
                tr("integrations.auth.save_connect")]});
            let redirect = provider.redirect();
            let app_page_label = if provider == crate::donations::auth::Provider::Streamlabs {
                tr("integrations.auth.open_app_page")
            } else {
                tr("integrations.auth.oauth_instructions")
            };
            let saved_token = form["fields"][4]["set"] == true;
            let token_status = if saved_token {
                match super::status::failure(provider.slug()) {
                    Some(f) if f["kind"] == "handshake" => "refused",
                    _ => "saved",
                }
            } else {
                "empty"
            };
            form["fields"][4]["status"] = token_status.into();
            if let Some(fields) = form["fields"].as_array_mut() {
                fields.push(json!({"key": "openTokenPage", "label": tr("integrations.auth.open_token_page"),
                    "buttonLabel": tr("integrations.auth.open_token_page"), "widget": {"kind": "button", "icon": "external-link"},
                    "showIf": {"field": 0, "equals": 2},
                    "press": {"request": {"request": "StreamerzCoreAction", "domain": "integrations",
                        "action": format!("{}.open_token_page", provider.slug()), "id": "open-token-page"}}}));
                fields.push(json!({"key": "openAppPage", "label": app_page_label,
                    "buttonLabel": app_page_label, "widget": {"kind": "button", "icon": "external-link"},
                    "showIf": {"field": 0, "equals": 1},
                    "press": {"request": {"request": "StreamerzCoreAction", "domain": "integrations",
                        "action": format!("{}.open_app_page", provider.slug()), "id": "open-app-page"}}}));
                fields.push(json!({"key": "copyRedirect", "label": tr("integrations.auth.copy"),
                    "buttonLabel": tr("integrations.auth.copy"), "widget": {"kind": "button", "icon": "copy"},
                    "showIf": {"field": 0, "equals": 1},
                    "press": {"copy": redirect, "request": {"request": "StreamerzCoreAction", "domain": "integrations",
                        "action": format!("{}.copy_redirect", provider.slug()), "id": "copy-redirect"}}}));
            }
        }
    }
    form
}

/// Save a donation form: only what it holds changes (never the sign-ins it doesn't show), and a
/// blank secret keeps the saved one. A sign-in method other than the working one is tried first and
/// only kept once the browser sign-in succeeds.
fn save_donations(engine: &Rc<Engine>, kind: &str, item: crate::model::Obj) -> Result<Value, String> {
    use crate::donations::AuthMethod;
    let text = |key: &str| item.get(key).and_then(Value::as_str).map(|v| v.trim().to_owned());
    let mut donations = engine.config().donations.clone();
    let secret = |key: &str| text(key).filter(|s| !s.is_empty() && s != crate::automation::edits::SECRET_MASK);
    match kind {
        "donations_kofi" => {
            if let Some(token) = text("verificationToken") {
                donations.kofi_token = token
            }
        }
        "donations_patreon" => {
            if let Some(secret) = text("webhookSecret") {
                donations.patreon_webhook_secret = secret
            }
        }
        "donations_donordrive" => {
            if let Some(site) = text("donordriveInstance") {
                donations.donordrive_instance = site;
            }
            if let Some(id) = text("donordriveParticipantId") {
                donations.donordrive_participant_id = id;
            }
        }
        _ => {}
    }
    if let Some(provider) = provider_of(kind) {
        let key = format!("{}Token", provider.slug());
        let token = secret(&key).or_else(|| secret("token"));
        let method = match item.get("method") {
            Some(Value::String(id)) => AuthMethod::ALL.into_iter().find(|m| m.id() == id),
            Some(value) => value
                .as_u64()
                .and_then(|index| AuthMethod::ALL.get(index as usize).copied()),
            None => None,
        };
        match method {
            Some(AuthMethod::Token) => {
                if let Some(token) = token {
                    if crate::donations::auth::validate_token_structure(provider, &token)
                        == crate::donations::auth::TokenCheck::InvalidFormat
                    {
                        return Err(tr("integrations.auth.token_invalid").into());
                    }
                    *donations.legacy_token_mut(provider) = token;
                }
                if super::integrations::pending(provider) {
                    return Err(tr("integrations.auth.wait").into());
                }
                if donations.legacy_token(provider).is_empty() {
                    return Err(trf("integrations.auth.need_token", &[("service", provider.name())]));
                }
                let oauth = donations.oauth_mut(provider);
                oauth.method = Some(AuthMethod::Token);
                oauth.enabled = Some(true);
            }
            Some(method) => {
                let mut draft = donations.oauth(provider).clone();
                if method == AuthMethod::LocalApp {
                    if let Some(id) = text("clientId") {
                        draft.client_id = id;
                    }
                    if let Some(secret) = secret("clientSecret") {
                        draft.client_secret = secret;
                    }
                }
                super::integrations::sign_in_with(engine, provider, method, draft)?;
                return Ok(json!({"saved":kind,"pending":true}));
            }
            None if item.contains_key("method") => return Err(tr("integrations.auth.no_sign_in").into()),
            None => {
                if let Some(token) = token {
                    *donations.legacy_token_mut(provider) = token;
                }
            }
        }
    }
    engine.change(|config| config.donations = donations);
    engine.donations_sync();
    Ok(json!({"saved": kind}))
}
pub fn save(engine: &Rc<Engine>, kind: &str, item: crate::model::Obj) -> Result<Value, String> {
    if kind == "mcp_connection" {
        return super::pages::save_mcp_connection(engine, item);
    }
    if kind.starts_with("donations_") {
        return save_donations(engine, kind, item);
    }
    let port = item.get("port").and_then(Value::as_u64).unwrap_or(0);
    if !(1..=65535).contains(&port) {
        return Err(tr("lists.servers.port_range_warning").into());
    }
    if kind == "integration_pear" {
        return crate::pear::save_settings(
            engine,
            item.get("host").and_then(Value::as_str).unwrap_or_default(),
            port,
            item.get("https").and_then(Value::as_bool).unwrap_or_default(),
            item.get("autoConnect").and_then(Value::as_bool).unwrap_or_default(),
        );
    }
    // Decode before publishing the config, so an invalid draft never notifies or restarts a server.
    let value = Value::Object(item);
    match kind {
        "server_websocket" => {
            let settings = serde_json::from_value(value).map_err(|error| format!("{error}"))?;
            engine.change(|config| config.websockets = settings);
        }
        "server_http" => {
            let settings = serde_json::from_value(value).map_err(|error| format!("{error}"))?;
            engine.change(|config| config.http = settings);
        }
        "server_udp" => {
            let settings = serde_json::from_value(value).map_err(|error| format!("{error}"))?;
            engine.change(|config| config.udp = settings);
        }
        "server_stream_deck" => {
            let settings = serde_json::from_value(value).map_err(|error| format!("{error}"))?;
            engine.change(|config| config.stream_deck = settings);
        }
        _ => return Err(format!("unknown settings kind {kind}")),
    }
    Ok(json!({"saved": kind}))
}
pub fn model(config: &Config) -> Value {
    let active = crate::error::active_list();
    let rows = KINDS.iter().filter_map(|kind| {
        let settings = read(config, kind)?;
        let on = settings["autoStart"] == true;
        // A server that is on but couldn't start (its port is taken) isn't up.
        let key = kind.replacen("server_", "server.", 1);
        let failed = on.then(|| active.iter().find(|a| a.key == key)).flatten();
        let address = settings["address"].as_str().unwrap_or_default();
        let port = settings["port"].as_u64().unwrap_or_default();
        let endpoint = settings["endpoint"].as_str().unwrap_or("/");
        let location = match *kind {
            "server_udp" => tr("lists.servers.port_display").replace("{port}", &port.to_string()),
            "server_http" => format!("http://{address}:{port}/"),
            _ => format!("ws://{address}:{port}{endpoint}"),
        };
        let password = if settings["enableAuth"] == true { tr("lists.servers.password_tag") } else { "" };
        let icon = match *kind {
            "server_websocket" => "radio",
            "server_http" => "globe",
            "server_udp" => "zap",
            "server_stream_deck" => "layers",
            _ => "server",
        };
        Some(json!({
            "id": kind,
            "kind": kind,
            "singleton": true,
            "name": title(kind),
            "enabled": on,
            "icon": icon,
            "health": if failed.is_some() { "down" } else if on { "up" } else { "off" },
            "location": location,
            "auth": settings["enableAuth"] == true,
            "failure": failed.map(|a| a.error.description.clone()),
            "text": match failed {
                Some(a) => format!("{}: {}, {location}", title(kind), a.error.description),
                None => format!("{}: {}, {location}{password}", title(kind), tr(if on { "lists.servers.enabled" } else { "lists.servers.disabled" })),
            }
        }))
    }).collect::<Vec<_>>();
    json!({"kind":"server_settings", "presentation":"settings", "brand":"streamerbot", "title":tr("lists.servers.title"), "guide":tr("lists.servers.state_hint"), "rows":rows, "columns":[], "actions":["toggle", "edit"]})
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_server_that_failed_to_start_is_down_not_up() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::error::clear_all_active_for_test();
        let mut config = Config::default();
        config.http.auto_start = true;
        let row = |config: &Config| {
            model(config)["rows"]
                .as_array()
                .unwrap()
                .iter()
                .find(|r| r["kind"] == "server_http")
                .cloned()
                .unwrap()
        };
        assert_eq!(row(&config)["health"], "up");
        crate::error::record_active(
            "server.http",
            crate::error::StreamerzError::network("Port 7474 is in use"),
        );
        let failed = row(&config);
        assert_eq!(failed["health"], "down");
        assert!(failed["text"].as_str().unwrap().contains("Port 7474 is in use"));
        config.http.auto_start = false;
        assert_eq!(row(&config)["health"], "off");
        crate::error::clear_all_active_for_test();
    }

    use super::*;
    #[test]
    fn server_edits_are_atomic_keep_unedited_connections_and_hide_passwords_in_models() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(json!({"actions":[]}));
            engine.change(|config| {
                config.websockets.connections.push(
                    json!({"id":"client","name":"Keep me","autoConnect":false})
                        .as_object()
                        .unwrap()
                        .clone(),
                );
                config.websockets.auth_password = "private-fixture".into();
            });
            let original = engine.config().websockets.clone();
            let form = crate::automation::entities::form(&engine.config(), "server_websocket", "").unwrap();
            let index = |key| {
                form["fields"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .position(|field| field["key"] == key)
                    .unwrap()
            };
            for port in ["0", "65536", "-1", "invalid"] {
                let reply = crate::servers::answer(&engine,&json!({"request":"StreamerzEditEntity","kind":"server_websocket","changes":[{"field":index("port"),"value":port}]}),true).unwrap();
                assert_eq!(reply["status"], "error");
                assert!(engine.config().websockets == original);
            }
            let result = crate::servers::answer(&engine,&json!({"request":"StreamerzEditEntity","kind":"server_websocket","changes":[{"field":index("address"),"value":"localhost"}]}),true).unwrap();
            assert_eq!(result["status"], "ok");
            assert_eq!(engine.config().websockets.connections, original.connections);
            assert_eq!(engine.config().websockets.auth_password, original.auth_password);
            assert!(!model(&engine.config()).to_string().contains("private-fixture"));
            assert_eq!(
                crate::servers::answer(
                    &engine,
                    &json!({"request":"StreamerzDelete","what":"server_websocket","itemId":""}),
                    true
                )
                .unwrap()["status"],
                "error"
            );
            engine.change(|config| config.websockets.enable_auth = true);
            assert_eq!(
                crate::servers::answer(
                    &engine,
                    &json!({"request":"StreamerzEntityForm","kind":"server_websocket"}),
                    false
                )
                .unwrap()["status"],
                "error"
            );
        });
    }

    #[test]
    fn server_model_states_use_online_health_and_clear_icons() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        let mut config = Config::default();
        config.websockets.auto_start = true;
        config.http.auto_start = false;
        config.udp.auto_start = false;
        config.stream_deck.auto_start = true;

        let m = model(&config);
        assert_eq!(m["actions"], json!(["toggle", "edit"]));
        let rows = m["rows"].as_array().expect("rows array");
        assert_eq!(rows.len(), 4);

        // WebSocket server: on -> up, radio icon
        assert_eq!(rows[0]["id"], "server_websocket");
        assert_eq!(rows[0]["health"], "up");
        assert_eq!(rows[0]["enabled"], true);
        assert_eq!(rows[0]["icon"], "radio");

        // HTTP server: off -> off, globe icon
        assert_eq!(rows[1]["id"], "server_http");
        assert_eq!(rows[1]["health"], "off");
        assert_eq!(rows[1]["enabled"], false);
        assert_eq!(rows[1]["icon"], "globe");

        // UDP server: off -> off, zap icon
        assert_eq!(rows[2]["id"], "server_udp");
        assert_eq!(rows[2]["health"], "off");
        assert_eq!(rows[2]["enabled"], false);
        assert_eq!(rows[2]["icon"], "zap");

        // Stream Deck server: on -> up, layers icon
        assert_eq!(rows[3]["id"], "server_stream_deck");
        assert_eq!(rows[3]["health"], "up");
        assert_eq!(rows[3]["enabled"], true);
        assert_eq!(rows[3]["icon"], "layers");
    }
}

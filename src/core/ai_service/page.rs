//! The services on the AI & MCP page: a table with what each was asked, one form, and the request an assistant uses.
//! A key only goes in: no answer here ever holds one.
use super::*;
use crate::automation::edits::SECRET_MASK;
use crate::core::ai_assistant::once;
use crate::core::pages::{button, confirm, danger, table};
use crate::core::view::column;
use serde_json::{json, Map, Value};

pub const KIND: &str = "ai_service";

fn found(id: &str) -> Found {
    FOUND.with_borrow(|found| found.get(id).cloned().unwrap_or_default())
}

/// How it is doing: health, the state's word, and what to do about it.
fn state(id: &str, service: &Service) -> (&'static str, &'static str, String) {
    let found = found(id);
    let none = String::new();
    if !service.enabled {
        return ("off", tr("ai.service.state.off"), none);
    }
    if found.looking {
        return ("standby", tr("ai.service.state.looking"), none);
    }
    if let Some(said) = once::resting_now(&format!("{PREFIX}{id}")) {
        return ("attention", tr("ai.service.state.resting"), said);
    }
    if let Err(said) = service.ready() {
        return ("attention", tr("ai.service.state.unfinished"), said);
    }
    match (found.trouble.is_empty(), found.answered) {
        (false, _) => ("down", tr("ai.service.state.failed"), found.trouble),
        (_, true) => ("up", tr("ai.service.state.works"), none),
        _ => ("standby", tr("ai.service.state.ready"), none),
    }
}

fn grouped(n: u64) -> String {
    crate::fmt::shown_decimal(n as f64, 0)
}

/// Questions, tokens and, when the prices are known, dollars.
fn use_of(service: &Service, count: &Count) -> String {
    if count.asked == 0 {
        return tr("ai.service.unused").into();
    }
    let (asked, tokens) = (grouped(count.asked.into()), grouped(count.read + count.written));
    let said = trf("ai.service.use", &[("asked", &asked), ("tokens", &tokens)]);
    if service.price_in + service.price_out == 0.0 {
        return said;
    }
    let cost = crate::fmt::shown_decimal(service.cost(count), 2);
    format!("{said}, US$ {cost}")
}

pub fn model(engine: &Engine) -> Value {
    let config = engine.config();
    let rows = config
        .ai_services
        .iter()
        .map(|(id, service)| {
            let (health, state, detail) = state(id, service);
            let spent = spent(id);
            let name = match service.usual {
                true => trf("mcp.agent.default", &[("name", &service.title())]),
                false => service.title(),
            };
            let name = match service.provider().logo {
                "" => json!({"icon": "sparkles", "text": name}),
                logo => json!({"brand": logo, "text": name}),
            };
            let model = match service.model.as_str() {
                "" => tr("ai.service.model_later"),
                model => model,
            };
            json!({"id": id, "name": service.title(), "enabled": service.enabled,
                "detail": if detail.is_empty() { state } else { &detail }, "detailHealth": health,
                "can": {"service_usual": !service.usual && service.enabled, "service_test": service.enabled,
                    "service_keys": !service.provider().keys.is_empty()},
                "cells": [name, model, json!({"health": health, "text": state}), use_of(service, &spent.today),
                    use_of(service, &spent.month)]})
        })
        .collect();
    let mut new = button("service_new", "ai.service.new", "plus", false);
    new["top"] = true.into();
    new["primary"] = true.into();
    new["entity"] = format!("{KIND}:new").into();
    let mut edit = button("service_edit", "btn.edit", "pencil", true);
    edit["form"] = format!("{KIND}:edit:").into();
    let question = tr("ai.service.delete").to_owned();
    let mut out = table(
        KIND,
        "",
        tr("ai.service.empty"),
        vec![
            column("name", "ai.service.header.name", 180),
            column("model", "ai.service.header.model", 200),
            column("state", "ai.service.header.state", 140),
            column("today", "ai.service.header.today", 250),
            column("month", "ai.service.header.month", 210),
        ],
        rows,
        vec![
            new,
            edit,
            button("service_test", "ai.service.test", "flask-conical", true),
            button("service_usual", "ai.service.make_usual", "star", true),
            button("service_toggle", "ai.service.toggle", "power", true),
            button("service_keys", "ai.service.open_keys", "external-link", true),
            danger(confirm(
                button("service_delete", "btn.delete", "trash-2", true),
                question,
                "btn.delete",
            )),
        ],
    );
    out["guide"] = tr("ai.service.guide").into();
    out["detailStatus"] = true.into();
    out["selectFirst"] = true.into();
    out
}

fn known(engine: &Engine, id: &str) -> Result<Service, String> {
    let service = engine.config().ai_services.get(id).cloned();
    service.ok_or_else(|| tr("ai.service.gone").into())
}

pub fn act(engine: &Rc<Engine>, action: &str, id: &str) -> Result<Value, String> {
    let service = known(engine, id)?;
    let change =
        |f: &dyn Fn(&mut Service)| engine.change(|config| config.ai_services.get_mut(id).into_iter().for_each(f));
    match action {
        "service_test" => look(engine, id, true)?,
        "service_usual" => engine.change(|config| usual(config, id)),
        "service_toggle" => change(&|service| service.enabled = !service.enabled),
        "service_keys" => crate::oauth::open_browser(service.provider().keys),
        "service_delete" => {
            engine.change(|config| {
                config.ai_services.remove(id);
            });
            forget(id);
            once::rested(&format!("{PREFIX}{id}"));
        }
        _ => return Err(format!("unknown operation {action}")),
    }
    crate::host::changed();
    Ok(json!({"accepted": true}))
}

/// Only one is.
fn usual(config: &mut crate::Config, id: &str) {
    for (known, service) in &mut config.ai_services {
        service.usual = known == id;
    }
}

const PRICES: [&str; 2] = ["priceIn", "priceOut"];

/// Changes what `patch` names. A key belongs to the place it was made for: sent anywhere else only when typed again.
fn apply(service: &mut Service, patch: &Map<String, Value>) -> Result<(), String> {
    let before = (service.provider.clone(), service.address().to_owned());
    let label = |key: &str| crate::i18n::lookup(&format!("ai.service.field.{key}")).unwrap_or_default();
    let mut typed_key = None;
    for (key, value) in patch {
        let wrong = || format!("{}: {}", label(key), tr("ai.service.bad_value"));
        let text = || value.as_str().map(|text| text.trim().to_owned()).ok_or_else(wrong);
        let number = || {
            let number = value.as_f64().or_else(|| match value.as_str()?.trim() {
                "" => Some(0.0),
                typed => crate::fmt::parse_number(typed),
            });
            number.filter(|n| n.is_finite() && *n >= 0.0).ok_or_else(wrong)
        };
        match key.as_str() {
            "name" => service.name = text()?,
            "provider" => {
                let id = text()?;
                if !PROVIDERS.iter().any(|provider| provider.id == id) {
                    return Err(wrong());
                }
                service.provider = id;
            }
            "url" => service.url = text()?,
            "model" => service.model = text()?,
            "enabled" => service.enabled = value.as_bool().ok_or_else(wrong)?,
            "usual" => service.usual = value.as_bool().ok_or_else(wrong)?,
            "hour" => service.hour = number()?.round() as u32,
            "day" => service.day = number()?.round() as u64,
            "priceIn" => service.price_in = number()?,
            "priceOut" => service.price_out = number()?,
            "key" => typed_key = Some(text()?).filter(|key| key != SECRET_MASK),
            _ => return Err(trf("windows.unknown", &[("key", key)])),
        }
    }
    if service.provider != before.0 {
        // What was the other one's.
        if !patch.contains_key("url") {
            service.url.clear();
        }
        if !patch.contains_key("model") {
            service.model.clear();
        }
        if !PRICES.iter().any(|price| patch.contains_key(*price)) {
            (service.price_in, service.price_out) = (0.0, 0.0);
        }
    }
    if service.url.trim_end_matches('/') == service.provider().url {
        service.url.clear();
    }
    if before != (service.provider.clone(), service.address().to_owned()) {
        service.key_secret.clear();
    }
    if let Some(key) = typed_key {
        // A line break would end the header it is sent in.
        if key.chars().any(|c| c.is_control() || c.is_whitespace()) || !key.is_ascii() {
            return Err(format!("{}: {}", label("key"), tr("ai.service.bad_value")));
        }
        service.key_secret = key;
    }
    service.check()
}

/// Saves it, and reads its models: a new one is ready to answer with nothing else to press.
fn save(engine: &Rc<Engine>, id: &str, service: Service) {
    let first = engine.config().ai_services.is_empty();
    let resting = format!("{PREFIX}{id}");
    engine.change(|config| {
        let makes_usual = service.usual || first;
        config.ai_services.insert(id.to_owned(), service);
        if makes_usual {
            usual(config, id);
        }
    });
    once::rested(&resting);
    FOUND.with_borrow_mut(|found| found.remove(id));
    let service = engine.config().ai_services.get(id).cloned();
    if service.is_some_and(|s| s.enabled && (!s.key_secret.is_empty() || s.provider().keys.is_empty())) {
        let _ = look(engine, id, false);
    }
    crate::host::changed();
}

const KEYS: [&str; 10] = [
    "provider", "key", "url", "model", "name", "usual", "hour", "day", "priceIn", "priceOut",
];

fn form(id: &str, service: &Service) -> Vec<Value> {
    let places = |wanted: &dyn Fn(&Provider) -> bool| -> Vec<usize> {
        let all = PROVIDERS.iter().enumerate();
        all.filter(|(_, provider)| wanted(provider)).map(|(at, _)| at).collect()
    };
    let at = PROVIDERS.iter().position(|provider| provider.id == service.provider);
    let number = |n: f64| if n == 0.0 { String::new() } else { n.to_string() };
    let text = || json!({"kind": "text"});
    KEYS.iter()
        .map(|key| {
            let (value, widget) = match *key {
                "provider" => {
                    let name = |provider: &Provider| match provider.name {
                        "" => tr("ai.service.other").to_owned(),
                        name => name.to_owned(),
                    };
                    let brand = |provider: &Provider| match provider.logo {
                        "" => "icon:sparkles",
                        logo => logo,
                    };
                    let names: Vec<_> = PROVIDERS.iter().map(name).collect();
                    let brands: Vec<_> = PROVIDERS.iter().map(brand).collect();
                    (
                        json!(at.unwrap_or(PROVIDERS.len() - 1)),
                        json!({"kind": "pick", "options": names, "brands": brands}),
                    )
                }
                "key" => {
                    let shown = if service.key_secret.is_empty() { "" } else { SECRET_MASK };
                    (json!(shown), json!({"kind": "secret"}))
                }
                "url" => (json!(service.url), text()),
                "model" => (json!(service.model), text()),
                "name" => (json!(service.name), text()),
                "usual" => (json!(service.usual), json!({"kind": "bool"})),
                "hour" => (json!(service.hour.to_string()), text()),
                "day" => (json!(service.day.to_string()), text()),
                "priceIn" => (json!(number(service.price_in)), text()),
                _ => (json!(number(service.price_out)), text()),
            };
            let label = crate::i18n::lookup(&format!("ai.service.field.{key}")).unwrap_or_default();
            let mut field = json!({"key": key, "label": label, "value": value, "widget": widget});
            match *key {
                "key" => {
                    field["showIf"] = json!({"field": 0, "equals": places(&|p| !p.keys.is_empty() || p.id == "other")});
                    field["set"] = (!service.key_secret.is_empty()).into();
                    field["tip"] = tr("ai.service.tip.key").into();
                }
                "url" => {
                    field["showIf"] = json!({"field": 0, "equals": places(&|p| p.keys.is_empty())});
                    field["placeholder"] = "https://example.com/v1".into();
                    field["tip"] = tr("ai.service.tip.url").into();
                }
                "model" => {
                    let models = found(id).models;
                    if !models.is_empty() {
                        field["choices"] = models
                            .iter()
                            .map(|(id, name)| json!({"id": id, "label": name}))
                            .collect();
                    }
                    field["placeholder"] = tr("ai.service.model_later").into();
                    field["tip"] = tr("ai.service.tip.model").into();
                }
                "usual" => field["tip"] = tr("ai.service.tip.usual").into(),
                "hour" => {
                    field["section"] = tr("ai.service.limits").into();
                    field["tip"] = tr("ai.service.tip.hour").into();
                }
                "day" => field["tip"] = tr("ai.service.tip.day").into(),
                "priceIn" => {
                    field["section"] = tr("ai.service.prices").into();
                    field["collapsed"] = true.into();
                    field["tip"] = tr("ai.service.tip.price").into();
                }
                _ => {}
            }
            field
        })
        .collect()
}

/// The form of one, `ai_service:new` or `ai_service:edit:<id>`.
pub fn entity(engine: &Rc<Engine>, req: &Value) -> Result<Value, String> {
    let kind = req["kind"].as_str().unwrap_or_default();
    let id = kind.strip_prefix("ai_service:edit:").unwrap_or_default();
    let mut service = match id {
        "" => Service::default(),
        id => known(engine, id)?,
    };
    if req["request"] == "StreamerzEntityForm" {
        let where_keys = |provider: &Provider| match provider.keys {
            "" => tr("ai.service.local").to_owned(),
            keys => trf(
                "ai.service.keys_at",
                &[("address", keys.trim_start_matches("https://"))],
            ),
        };
        let mut texts: Vec<_> = PROVIDERS.iter().map(where_keys).collect();
        texts[PROVIDERS.len() - 1] = tr("ai.service.other_about").into();
        let title = tr(if id.is_empty() {
            "ai.service.new"
        } else {
            "ai.service.one"
        });
        return Ok(
            json!({"kind": kind, "title": title, "okLabel": tr("btn.save"), "json": false, "fields": form(id, &service),
            "hintBy": {"field": 0, "texts": texts}}),
        );
    }
    if req["request"] == "StreamerzEntityDraft" {
        return Ok(json!({"item": {}, "json": "{}"}));
    }
    let mut patch = Map::new();
    for change in req["changes"].as_array().into_iter().flatten() {
        let bad = || tr("forms.invalid_field").to_owned();
        let at = change["field"].as_u64().ok_or_else(bad)? as usize;
        let key = *KEYS.get(at).ok_or_else(bad)?;
        let value = match key {
            "provider" => {
                let picked = change["value"].as_u64().ok_or_else(bad)? as usize;
                PROVIDERS.get(picked).ok_or_else(bad)?.id.into()
            }
            _ => change["value"].clone(),
        };
        patch.insert(key.to_owned(), value);
    }
    apply(&mut service, &patch)?;
    if service.key_secret.is_empty() && !service.provider().keys.is_empty() && !crate::secrets::is_locked() {
        let label = tr("ai.service.field.key");
        return Err(format!("{label}: {}", tr("ai.service.key_needed")));
    }
    let id = if id.is_empty() {
        crate::engine::uuid()
    } else {
        id.to_owned()
    };
    save(engine, &id, service);
    Ok(json!({"saved": id}))
}

fn told(id: &str, service: &Service) -> Value {
    let (health, state, detail) = state(id, service);
    let spent = spent(id);
    let count = |count: &Count| {
        let mut told = json!({"questions": count.asked, "tokensRead": count.read, "tokensWritten": count.written});
        if service.price_in + service.price_out > 0.0 {
            told["dollars"] = json!((service.cost(count) * 10_000.0).round() / 10_000.0);
        }
        told
    };
    json!({"id": id, "agent": format!("{PREFIX}{id}"), "name": service.title(), "provider": service.provider,
        "url": service.address(), "hasKey": !service.key_secret.is_empty(), "needsKey": !service.provider().keys.is_empty(),
        "model": service.model, "enabled": service.enabled, "usual": service.usual, "hour": service.hour,
        "day": service.day, "priceIn": service.price_in, "priceOut": service.price_out, "health": health, "state": state,
        "detail": detail, "askedThisHour": spent.in_hour, "today": count(&spent.today), "month": count(&spent.month)})
}

/// `StreamerzAiServices`: what an assistant sees and sets. The key is the one thing it can't: a person types it.
pub fn request(engine: &Rc<Engine>, req: &Value) -> Result<Value, String> {
    let find = || -> Result<(String, Service), String> {
        let wanted = req["service"].as_str().unwrap_or_default().trim();
        let config = engine.config();
        let id = wanted.strip_prefix(PREFIX).unwrap_or(wanted);
        let mut all = config.ai_services.iter();
        let found = all.find(|(known, service)| *known == id || service.title().eq_ignore_ascii_case(wanted));
        let found = found.map(|(id, service)| (id.clone(), service.clone()));
        found.ok_or_else(|| tr("ai.service.gone").to_owned())
    };
    let settings = || -> Result<Map<String, Value>, String> {
        let settings = req["settings"].as_object().cloned().unwrap_or_default();
        match settings.keys().any(|key| key.to_lowercase().contains("key")) {
            true => Err(tr("ai.service.key_by_hand").into()),
            false => Ok(settings),
        }
    };
    let id = match req["op"].as_str().unwrap_or("list") {
        "list" => {
            let config = engine.config();
            let services: Vec<_> = config
                .ai_services
                .iter()
                .map(|(id, service)| told(id, service))
                .collect();
            let providers: Vec<_> = PROVIDERS
                .iter()
                .map(|p| json!({"id": p.id, "name": p.name, "url": p.url, "keysAt": p.keys, "needsKey": !p.keys.is_empty()}))
                .collect();
            return Ok(json!({"services": services, "providers": providers}));
        }
        "models" => {
            let (id, _) = find()?;
            let models = found(&id).models;
            if models.is_empty() {
                look(engine, &id, false)?;
            }
            let looking = found(&id).looking;
            let models: Vec<_> = models
                .iter()
                .map(|(id, name)| json!({"id": id, "name": name}))
                .collect();
            return Ok(json!({"models": models, "looking": looking}));
        }
        "new" => {
            let mut service = Service::default();
            apply(&mut service, &settings()?)?;
            let id = crate::engine::uuid();
            save(engine, &id, service);
            id
        }
        "set" => {
            let (id, mut service) = find()?;
            apply(&mut service, &settings()?)?;
            save(engine, &id, service);
            id
        }
        "test" => {
            let (id, _) = find()?;
            look(engine, &id, true)?;
            id
        }
        "delete" => {
            let (id, _) = find()?;
            act(engine, "service_delete", &id)?;
            return Ok(json!({"deleted": id}));
        }
        op => return Err(format!("unknown op {op}: list, models, new, set, test or delete")),
    };
    let service = known(engine, &id)?;
    let mut told = json!({"service": told(&id, &service)});
    if service.key_secret.is_empty() && !service.provider().keys.is_empty() {
        told["next"] = trf("ai.service.type_key", &[("service", &service.title())]).into();
    }
    Ok(told)
}

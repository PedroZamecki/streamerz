//! A normal table and entity form. The JSON tab and the controls use the same settings.
use super::*;
use crate::core::{
    pages::{button, confirm, danger, table},
    view::column,
};

pub const DOMAIN: &str = "floating_windows";
const CONTENT: &[&str] = &["chat", "events", "text", "web", "overlay"];
fn label(key: &str) -> &'static str {
    crate::i18n::lookup(&format!("windows.{key}"))
        .or_else(|| crate::i18n::lookup(&format!("floating.{key}")))
        .unwrap_or_default()
}

pub fn model(e: &Engine) -> Value {
    let live = e.floating.borrow();
    let rows = e
        .config()
        .window
        .floating_windows
        .iter()
        .map(|s| {
            let state = if !s.enabled {
                "hidden"
            } else if let Some(w) = live.get(&s.id) {
                if w.info["stopped"] == true {
                    "stopped"
                } else if w.info.is_null() {
                    "starting"
                } else if s.locked {
                    "locked"
                } else {
                    "shown"
                }
            } else {
                "starting"
            };
            json!({"id":s.id,"name":s.title(),"enabled":true,"cells":[s.title(),label(&s.content),label(state),
            format!("{} x {}",s.width,s.height),s.screen],"can":{"show":!s.enabled,"hide":s.enabled,
            "lock":!s.locked,"unlock":s.locked}})
        })
        .collect();
    let mut actions = vec![
        json!({"id":"new","top":true,"primary":true,"label":tr("windows.new"),"icon":"plus","needs":"none","entity":"floating:new"}),
    ];
    for (id, key, icon) in [
        ("lockAll", "windows.lock_all", "lock"),
        ("hideAll", "windows.hide_all", "eye-off"),
        ("centerAll", "windows.center_all", "crosshair"),
    ] {
        let mut a = button(id, key, icon, false);
        a["top"] = true.into();
        a["notEmpty"] = true.into();
        actions.push(a);
    }
    for (id, key, icon) in [
        ("configure", "btn.edit", "pencil"),
        ("rename", "btn.rename", "type"),
        ("duplicate", "btn.duplicate", "copy"),
    ] {
        let mut a = button(id, key, icon, true);
        a["form"] = format!("floating:{id}:").into();
        actions.push(a);
    }
    for (id, key, icon) in [
        ("show", "windows.show", "eye"),
        ("hide", "windows.hide", "eye-off"),
        ("lock", "floating.lock", "lock"),
        ("unlock", "windows.unlock", "lock-open"),
    ] {
        let mut a = button(id, key, icon, true);
        a["hideDisabled"] = true.into();
        actions.push(a);
    }
    actions.push(button("reload", "windows.reload", "refresh-cw", true));
    actions.push(button("center", "floating.center", "crosshair", true));
    actions.push(danger(confirm(
        button("remove", "btn.delete", "trash-2", true),
        tr("windows.confirm").into(),
        "btn.delete",
    )));
    let mut out = table(
        DOMAIN,
        tr("windows.title"),
        tr("windows.empty"),
        vec![
            column("name", "dialogs.name", 200),
            column("content", "windows.content", 150),
            column("state", "windows.state", 150),
            column("size", "windows.size", 120),
            column("screen", "floating.screen", 150),
        ],
        rows,
        actions,
    );
    out["search"] = true.into();
    out
}

pub fn act(e: &Rc<Engine>, action: &str, id: &str) -> Result<Value, String> {
    let op = match action {
        "remove" => "delete",
        "show" | "hide" | "lock" | "unlock" | "reload" | "center" | "lockAll" | "hideAll" | "centerAll" => action,
        _ => return Err(tr("floating.invalid").into()),
    };
    request(e, &json!({"op":op,"window":id}))?;
    Ok(json!({"accepted":true}))
}

fn field(key: &str, value: &Value) -> Value {
    let (kind, value) = match value {
        Value::Bool(_) => ("bool", value.clone()),
        Value::String(_) => (
            if matches!(key, "template" | "css" | "script") {
                "multi"
            } else {
                "text"
            },
            value.clone(),
        ),
        Value::Object(_) => ("multi", serde_json::to_string_pretty(value).unwrap_or_default().into()),
        _ => ("text", value.to_string().into()),
    };
    json!({"key":key,"label":if matches!(key,"hidden"|"locked"|"events"){crate::i18n::lookup(&format!("floating.{key}")).unwrap_or_default()}else{label(key)},"value":value,"widget":{"kind":kind}})
}

fn pick(key: &str, chosen: &str, options: &[&str]) -> Value {
    let names = options.iter().map(|s| label(s)).collect::<Vec<_>>();
    json!({"key":key,"label":label(key),"value":options.iter().position(|s|*s==chosen).unwrap_or(0),
    "values":options,"widget":{"kind":"pick","options":names}})
}

pub fn entity(e: &Rc<Engine>, req: &Value) -> Result<Value, String> {
    let kind = req["kind"].as_str().unwrap_or_default();
    let (op, id) = kind
        .trim_start_matches("floating:")
        .split_once(':')
        .unwrap_or(("new", ""));
    let mut s = if op == "new" {
        Settings {
            enabled: true,
            key_code: 0,
            ..Default::default()
        }
    } else {
        selected(e, id)?
    };
    if op == "duplicate" {
        s.name.clear();
        s.key_code = 0;
    }
    if op != "new" && s.name.is_empty() && op != "duplicate" {
        s.name = s.title().to_owned();
    }
    let mut item = json!(s);
    item.as_object_mut().unwrap().remove("id");
    let mut fields = vec![field("name", &item["name"])];
    let short = matches!(op, "rename" | "duplicate");
    if short {
        item = json!({"name":s.name});
    } else {
        let kinds = if id == CHAT { &CONTENT[..1] } else { CONTENT };
        fields.push(pick("content", &s.content, kinds));
        for key in [
            "template",
            "kinds",
            "users",
            "roles",
            "words",
            "rules",
            "url",
            "overlay",
            "css",
            "script",
            "zoom",
            "muted",
            "transparent",
            "reloadSeconds",
            "enabled",
            "locked",
            "screen",
            "x",
            "y",
            "width",
            "height",
            "opacity",
            "look",
            "textSize",
            "font",
            "foreground",
            "background",
            "spacing",
            "seconds",
            "fade",
            "newestFirst",
            "timestamps",
            "badges",
            "avatars",
            "twitch",
            "youtube",
            "kick",
            "tiktok",
            "events",
            "hideCommands",
            "hideBots",
            "hidden",
            "keyCode",
            "modifierMask",
            "excludeCapture",
        ] {
            if key == "excludeCapture" && !cfg!(windows) {
                item.as_object_mut().unwrap().remove(key);
                continue;
            }
            let mut f = match key {
                "look" => pick(key, &s.look, &["default", "compact", "bubble"]),
                _ => field(key, &item[key]),
            };
            match key {
                "url" => f["showIf"] = json!({"field":1,"equals":3}),
                "overlay" => f["showIf"] = json!({"field":1,"equals":4}),
                "css" | "script" | "zoom" | "muted" | "transparent" | "reloadSeconds" => {
                    f["showIf"] = json!({"field":1,"equals":[3,4]})
                }
                "template" | "font" | "textSize" | "foreground" | "background" | "spacing" => {
                    f["showIf"] = json!({"field":1,"equals":[0,1,2]})
                }
                _ => (),
            }
            if matches!(
                key,
                "kinds"
                    | "users"
                    | "roles"
                    | "words"
                    | "rules"
                    | "seconds"
                    | "fade"
                    | "newestFirst"
                    | "timestamps"
                    | "badges"
                    | "avatars"
                    | "twitch"
                    | "youtube"
                    | "kick"
                    | "tiktok"
                    | "events"
                    | "hideCommands"
                    | "hideBots"
                    | "hidden"
            ) {
                f["showIf"] = json!({"field":1,"equals":[0,1]});
            }
            if matches!(key, "enabled" | "look" | "twitch" | "keyCode") {
                f["section"] = tr(match key {
                    "enabled" => "floating.place",
                    "look" => "floating.style",
                    "twitch" => "floating.messages",
                    _ => "floating.keyCode",
                })
                .into();
                f["collapsed"] = true.into();
            }
            fields.push(f);
        }
    }
    if req["request"] == "StreamerzEntityForm" {
        return Ok(
            json!({"kind":kind,"title":tr("windows.title"),"hint":if short{""}else{tr("windows.hint")},"focusField":0,
            "fields":fields,"new":item,"item":item,"json":!short}),
        );
    }
    let bad = || tr("floating.invalid").to_owned();
    let mut patch = json!({});
    if let Some(raw) = req["json"].as_str() {
        patch = serde_json::from_str(raw).map_err(|err| err.to_string())?;
        if !patch
            .as_object()
            .is_some_and(|m| m.keys().all(|key| item.get(key).is_some()))
        {
            return Err(bad());
        }
    } else {
        for change in req["changes"].as_array().into_iter().flatten() {
            let f = fields
                .get(change["field"].as_u64().ok_or_else(bad)? as usize)
                .ok_or_else(bad)?;
            let key = f["key"].as_str().ok_or_else(bad)?;
            let v = &change["value"];
            patch[key] = if let Some(values) = f["values"].as_array() {
                values
                    .get(v.as_u64().ok_or_else(bad)? as usize)
                    .ok_or_else(bad)?
                    .clone()
            } else if item[key].is_number() || key == "rules" {
                serde_json::from_str(v.as_str().ok_or_else(bad)?).map_err(|err| err.to_string())?
            } else {
                v.clone()
            };
        }
    }
    if req["request"] == "StreamerzEntityDraft" {
        item.as_object_mut().unwrap().extend(patch.as_object().unwrap().clone());
        return Ok(json!({"item":item,"json":serde_json::to_string_pretty(&item).unwrap_or_default()}));
    }
    let name = patch["name"].as_str().unwrap_or(&s.name);
    if name.trim().is_empty() {
        return Err(tr("lists.name_required").into());
    }
    let saved = request(
        e,
        &json!({"op":if op=="configure"{"set"}else{op},"name":name,"window":if op=="new"{CHAT}else{id},"settings":patch}),
    )?;
    Ok(json!({"saved":saved["settings"]["id"]}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::tests::{engine, run};
    #[test]
    fn the_form_and_the_list_address_the_same_window() {
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        run(async {
            let e = engine(json!({"actions":[]}));
            let save = json!({"request":"StreamerzEditEntity","kind":"floating:new","changes":[
                {"field":0,"value":"Gifts"},{"field":1,"value":1},{"field":3,"value":"gift"}
            ]});
            let id = entity(&e, &save).unwrap()["saved"].as_str().unwrap().to_owned();
            let rows = model(&e);
            assert_eq!(rows["rows"][0]["id"], id);
            assert_eq!(selected(&e, &id).unwrap().kinds, "gift");
            let kind = format!("floating:configure:{id}");
            let form = entity(&e, &json!({"request":"StreamerzEntityForm","kind":kind})).unwrap();
            for field in form["fields"].as_array().unwrap() {
                assert_ne!(field["label"], "", "{field}");
            }
            entity(
                &e,
                &json!({"request":"StreamerzEditEntity","kind":kind,"json":"{\"x\":111}"}),
            )
            .unwrap();
            act(&e, "lockAll", "").unwrap();
            let s = selected(&e, &id).unwrap();
            assert!(s.locked && s.x == 111 && s.content == "events");
            act(&e, "remove", &id).unwrap();
            assert_eq!(model(&e)["rows"], json!([]));
        });
    }
}

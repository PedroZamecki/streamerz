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
                } else if w.info["page"] == "failed" {
                    "retrying"
                } else if w.info.is_null() || (s.web() && w.info["page"] != "ready") {
                    "starting"
                } else if s.locked {
                    "locked"
                } else {
                    "shown"
                }
            } else {
                "starting"
            };
            let silent=live.get(&s.id).filter(|_|web::plays(s)).and_then(|w|w.no_media);
            let state=silent.map_or(label(state).to_owned(),|package|trf("windows.no_sound",&[("state",label(state)),("package",package)]));
            json!({"id":s.id,"name":s.title(),"enabled":true,"previewWindow":s.enabled.then_some(&s.id),"cells":[s.title(),label(&s.content),state,
            format!("{} x {}",s.width,s.height),if s.screen.is_empty(){tr("floating.auto")}else{&s.screen}],"can":{"reload":s.enabled && s.web(),"look":!s.web(),"test":s.enabled && !s.web() && s.content!="text"}})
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
        ("duplicate", "btn.duplicate", "copy"),
    ] {
        let mut a = button(id, key, icon, true);
        a["form"] = format!("floating:{id}:").into();
        actions.push(a);
    }
    actions.push(button("look", "windows.look_here", "palette", true));
    let mut test = button("test", "style.test", "message-square-plus", true);
    test["form"] = "floating:test:".into();
    actions.push(test);
    actions.push(button("toggle", "windows.toggle", "eye", true));
    actions.push(button("toggleLock", "windows.toggle_lock", "lock", true));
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
        "look" | "toggle" | "toggleLock" | "reload" | "center" | "lockAll" | "hideAll" | "centerAll" => action,
        _ => return Err(tr("windows.operation").into()),
    };
    request(e, &json!({"op":op,"window":id}))?;
    Ok(json!({"accepted":true}))
}

/// What a window can show, with every other choice of the form behind it.
const CHAT_ONLY: &[u8] = &[0];
const LINES: &[u8] = &[0, 1];
const WRITTEN: &[u8] = &[0, 1, 2];
const PAGES: &[u8] = &[3, 4];
const ANY: &[u8] = &[];
const ALERTS: &[&str] = &[
    "follow",
    "sub",
    "resub",
    "giftsub",
    "giftbomb",
    "cheer",
    "raid",
    "superchat",
    "member",
    "gift",
    "share",
    "reward",
    "donation",
];
const ROLES: &[&str] = &["moderator", "subscriber", "vip"];

/// A setting's name. Some words also say what a window is doing in the list, and mean something else here.
pub(super) fn called(key: &str) -> &'static str {
    match key {
        "name" => tr("dialogs.name"),
        "locked" => tr("floating.locked"),
        "hidden" => tr("floating.hidden"),
        "events" => tr("floating.events"),
        _ => label(key),
    }
}

struct Form {
    fields: Vec<Value>,
}

impl Form {
    fn add(&mut self, key: &str, label: &str, value: Value, widget: Value, shows: &[u8]) -> &mut Value {
        let mut field = json!({"key":key,"label":label,"value":value,"widget":widget});
        if !shows.is_empty() {
            field["showIf"] = json!({"field":1,"equals":shows});
        }
        self.fields.push(field);
        self.fields.last_mut().unwrap()
    }
    fn text(&mut self, key: &str, item: &Value, hint: &str, shows: &[u8]) {
        self.add(key, called(key), item[key].clone(), json!({"kind":"text"}), shows)["placeholder"] = hint.into();
    }
    fn multi(&mut self, key: &str, name: &str, value: Value, hint: &str, shows: &[u8]) {
        self.add(key, name, value, json!({"kind":"multi"}), shows)["placeholder"] = hint.into();
    }
    fn toggle(&mut self, key: &str, item: &Value, shows: &[u8]) -> &mut Value {
        self.add(key, called(key), item[key].clone(), json!({"kind":"bool"}), shows)
    }
    fn slider(&mut self, key: &str, item: &Value, (min, max, step): (u32, u32, u32), suffix: &str, shows: &[u8]) {
        let widget = json!({"kind":"slider","min":min,"max":max,"step":step,"suffix":suffix});
        self.add(key, called(key), item[key].clone(), widget, shows);
    }
    /// A list whose choices stand for `values`.
    fn pick(&mut self, key: &str, item: &Value, values: Vec<Value>, names: Vec<String>, shows: &[u8]) -> &mut Value {
        let at = values.iter().position(|v| *v == item[key]).unwrap_or(0);
        let field = self.add(
            key,
            called(key),
            at.into(),
            json!({"kind":"pick","options":names}),
            shows,
        );
        field["values"] = values.into();
        field
    }
    /// Boxes to tick for a list kept as words with commas. An empty list stands for all of
    /// them, so all start ticked. What it holds besides them stays.
    fn checks(&mut self, key: &str, item: &Value, options: &[&str], shows: &[u8]) {
        let had: Vec<&str> = entries(item[key].as_str().unwrap_or_default()).collect();
        let all: Vec<Value> = options
            .iter()
            .chain(had.iter().filter(|h| !options.contains(h)))
            .map(|id| json!({"id":id,"label":crate::i18n::lookup(&format!("windows.kind.{id}")).unwrap_or(id)}))
            .collect();
        let ticked = if had.is_empty() { options } else { &had };
        self.add(
            key,
            called(key),
            json!(ticked),
            json!({"kind":"checks","options":all}),
            shows,
        )["tip"] = tr("windows.any").into();
    }
    /// The next field starts a part of the form that opens with a press.
    fn part(&mut self, from: usize, title: &str) {
        if let Some(field) = self.fields.get_mut(from) {
            field["section"] = title.into();
            field["collapsed"] = true.into();
        }
    }
}

fn form(e: &Engine, s: &Settings, item: &Value, fresh: bool) -> Vec<Value> {
    let mut f = Form { fields: vec![] };
    f.text("name", item, "", ANY);
    let kinds: &[&str] = if s.id == CHAT && !fresh { &CONTENT[..1] } else { CONTENT };
    let names = kinds.iter().map(|k| label(k).to_owned()).collect();
    f.pick("content", item, kinds.iter().map(|k| json!(k)).collect(), names, ANY);
    f.text("url", item, "https://", &[3]);
    {
        let config = e.config();
        let mut pages: Vec<String> = crate::overlays::list(&config)
            .into_iter()
            .map(|(group, _)| group)
            .collect();
        pages.dedup();
        if !s.overlay.is_empty() && !pages.contains(&s.overlay) {
            pages.push(s.overlay.clone());
        }
        let mut picked = item["overlay"].clone();
        if fresh && picked == "" {
            picked = pages.first().cloned().unwrap_or_default().into();
        }
        let field = f.add("overlay", called("overlay"), picked, json!({"kind":"text"}), &[4]);
        field["choices"] = pages.iter().map(|name| json!({"id":name,"label":name})).collect();
        field["strict"] = true.into();
        field["allowEmpty"] = pages.is_empty().into();
        if pages.is_empty() {
            field["tip"] = tr("windows.pick_overlay").into();
        }
    }
    f.multi(
        "template",
        label("text"),
        item["template"].clone(),
        tr("windows.globals"),
        &[2],
    );
    f.checks("kinds", item, ALERTS, &[1]);
    f.toggle("channelChat", item, &[3])["tip"] = tr("windows.channels").into();
    f.toggle("transparent", item, PAGES);
    f.toggle("onlyMessages", item, &[3])["tip"] = tr("windows.locked_chat").into();
    f.toggle("muted", item, PAGES);
    f.slider("zoom", item, (25, 400, 5), "%", PAGES);
    // A page is shown as it is, and only a panel starts see-through.
    let opacity = if s.web() { item["opacity"].clone() } else { 100.into() };
    f.add(
        "opacity",
        called("opacity"),
        opacity,
        json!({"kind":"slider","min":10,"max":100,"step":5,"suffix":"%"}),
        PAGES,
    );

    let from = f.fields.len();
    for platform in crate::engine::PLATFORMS {
        let name = crate::engine::platform_name(platform);
        f.add(platform, name, item[platform].clone(), json!({"kind":"bool"}), LINES);
    }
    f.toggle("events", item, CHAT_ONLY);
    f.toggle("hideCommands", item, CHAT_ONLY);
    f.toggle("hideBots", item, CHAT_ONLY);
    f.checks("roles", item, ROLES, CHAT_ONLY);
    let commas = tr("floating.commas");
    f.text("users", item, commas, LINES);
    f.text("hidden", item, commas, LINES);
    f.text("words", item, tr("windows.commas"), LINES);
    f.part(from, tr("windows.filters"));

    let from = f.fields.len();
    let names = options::LOOKS
        .iter()
        .map(|k| options::look_name(k).to_owned())
        .collect();
    f.pick(
        "look",
        item,
        options::LOOKS.iter().map(|k| json!(k)).collect(),
        names,
        LINES,
    );
    let font = json!({"kind":"font"});
    f.add("font", called("font"), item["font"].clone(), font, WRITTEN);
    f.slider("textSize", item, (10, 40, 1), "px", WRITTEN);
    f.slider("spacing", item, (0, 64, 1), "px", WRITTEN);
    for key in ["foreground", "background"] {
        f.add(key, called(key), item[key].clone(), json!({"kind":"color"}), WRITTEN);
    }
    f.slider("opacity", item, (0, 100, 5), "%", WRITTEN);
    f.slider("seconds", item, (1, 300, 1), "s", LINES);
    for key in ["fade", "newestFirst", "timestamps", "badges", "avatars"] {
        f.toggle(key, item, LINES);
    }
    f.toggle("links", item, CHAT_ONLY);
    if let Some(field) = f.fields.get_mut(from) {
        field["tip"] = tr("floating.in_place").into();
    }
    f.part(from, tr("floating.style"));

    let from = f.fields.len();
    if !fresh {
        f.toggle("enabled", item, ANY);
    }
    f.toggle("locked", item, ANY)["tip"] = tr("floating.pass").into();
    if cfg!(windows) {
        f.toggle("excludeCapture", item, ANY)["tip"] = tr("floating.capture").into();
    }
    let screens = options::screens(e, s);
    let mut names = screens.clone();
    names[0] = tr("floating.auto").into();
    f.pick(
        "screen",
        item,
        screens.into_iter().map(Value::from).collect(),
        names,
        ANY,
    );
    f.slider("width", item, (160, 1600, 10), "px", ANY);
    f.slider("height", item, (80, 1600, 10), "px", ANY);
    // The saved one may be a sign only this keyboard has. The order never depends on the layout.
    let mut codes: Vec<i64> = std::iter::once(0)
        .chain(crate::hotkeys::keys().iter().map(|k| k.code))
        .collect();
    if !codes.contains(&s.key_code) {
        codes.push(s.key_code);
    }
    let names = codes.iter().map(|code| crate::hotkeys::label(*code, 0)).collect();
    let codes = codes.into_iter().map(Value::from).collect();
    f.pick("keyCode", item, codes, names, ANY)["widget"]["shortcut"] =
        crate::hotkeys::shortcut::lock(s.key_code, s.modifier_mask, &options::MASKS);
    let code = if s.key_code == 0 { 120 } else { s.key_code };
    let masks = options::MASKS.iter().map(|m| json!(m)).collect();
    // Without a key it says the modifiers alone.
    let names = options::MASKS
        .map(|mask| {
            let full = crate::hotkeys::label(code, mask);
            match full.rsplit_once('+') {
                Some((held, _)) => held.trim().to_owned(),
                None => tr("floating.off").to_owned(),
            }
        })
        .into();
    f.pick("modifierMask", item, masks, names, ANY)["hidden"] = true.into();
    f.part(from, tr("floating.place"));

    let from = f.fields.len();
    f.slider("reloadSeconds", item, (0, 3600, 5), "s", PAGES);
    f.multi("css", label("css"), item["css"].clone(), "", PAGES);
    f.multi(
        "script",
        label("script"),
        item["script"].clone(),
        tr("windows.trust"),
        PAGES,
    );
    f.multi(
        "template",
        label("template"),
        item["template"].clone(),
        tr("windows.line_hint"),
        LINES,
    );
    let rules = serde_json::to_string_pretty(&item["rules"]).unwrap_or_default();
    f.multi("rules", label("rules"), rules.into(), "", LINES);
    f.part(from, tr("windows.advanced"));
    f.fields
}

/// A message to try the window with. Left as it is, a different one goes each time.
fn trial_form(s: &Settings) -> Vec<Value> {
    let mut f = Form { fields: vec![] };
    let named = |key: String| crate::i18n::lookup(&key).unwrap_or_default().to_owned();
    let mut add = |key: &str, value: Value, widget: Value| {
        let label = crate::i18n::lookup(&format!("trial.{key}")).unwrap_or_default();
        let field = f.add(key, label, value, widget, ANY);
        if key == "text" {
            field["placeholder"] = tr("trial.empty").into();
        }
    };
    let mut kinds = trial::kinds();
    let mut names = kinds
        .iter()
        .map(|id| named(format!("windows.kind.{id}")))
        .collect::<Vec<_>>();
    names[0] = tr("trial.message").into();
    if s.content == "events" {
        kinds.remove(0);
        names.remove(0);
    }
    let platforms = crate::engine::PLATFORMS.map(|id| crate::engine::platform_name(id).to_owned());
    add("text", "".into(), json!({"kind": "multi"}));
    add("user", "".into(), json!({"kind": "text"}));
    add("platform", 0.into(), json!({"kind": "pick", "options": platforms}));
    add("kind", 0.into(), json!({"kind": "pick", "options": names}));
    add(
        "role",
        0.into(),
        json!({"kind": "pick", "options": trial::ROLES.map(|id| named(format!("trial.role.{id}")))}),
    );
    add("count", "1".into(), json!({"kind": "text"}));
    f.fields[2]["values"] = json!(crate::engine::PLATFORMS);
    f.fields[3]["values"] = json!(kinds);
    f.fields[4]["values"] = json!(trial::ROLES);
    f.fields
}
/// The form's changes, or nothing said: a different one each time.
fn trial_send(e: &Rc<Engine>, s: &Settings, req: &Value) -> Result<Value, String> {
    let fields = trial_form(s);
    let mut said = json!({});
    let mut count = 1;
    let bad = || tr("forms.invalid_field").to_owned();
    for change in req["changes"].as_array().into_iter().flatten() {
        let at = change["field"].as_u64().ok_or_else(bad)? as usize;
        let field = fields.get(at).ok_or_else(bad)?;
        let (key, value) = (field["key"].as_str().ok_or_else(bad)?, &change["value"]);
        if key == "count" {
            let typed = crate::vars::text(value);
            count = typed
                .trim()
                .parse::<usize>()
                .ok()
                .filter(|n| (1..=trial::MOST).contains(n))
                .ok_or_else(|| problem("count", &range(1, trial::MOST as u32)))?;
        } else if let Some(values) = field["values"].as_array() {
            let picked = values.get(value.as_u64().ok_or_else(bad)? as usize).ok_or_else(bad)?;
            if picked != &values[0] || key == "platform" {
                said[key] = picked.clone();
            }
        } else if value.as_str().is_some_and(|text| !text.trim().is_empty()) {
            said[key] = value.clone();
        }
    }
    let mut ask = json!({"op": "test", "window": s.id, "count": count, "every": if count > 1 { 700 } else { 0 }});
    if said.as_object().is_some_and(|said| !said.is_empty()) {
        if s.content == "events" && said["kind"].is_null() {
            said["kind"] = trial::kinds()[1].into();
        }
        ask["lines"] = json!([said]);
    }
    let told = request(e, &ask)?;
    // One that a filter keeps out shows nothing: which one it is says why.
    if told["shown"] == 0 {
        let by = told["lines"][0]["hiddenBy"].as_str().unwrap_or_default();
        let name = match called(by) {
            "" => crate::engine::platform_name(by),
            name => name,
        };
        return Err(trf("trial.hidden", &[("setting", name)]));
    }
    Ok(json!({"accepted": true}))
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
    if op == "test" {
        if req["request"] == "StreamerzEntityForm" {
            return Ok(
                json!({"kind": kind, "title": tr("trial.title"), "hint": tr("trial.about"), "okLabel": tr("trial.send"),
                "json": false, "focusField": 0, "fields": trial_form(&s)}),
            );
        }
        if req["request"] == "StreamerzEntityDraft" {
            return Ok(json!({"item": {}, "json": "{}"}));
        }
        return trial_send(e, &s, req);
    }
    if op == "duplicate" {
        s.name.clear();
        s.key_code = 0;
    }
    if !matches!(op, "new" | "duplicate") && s.name.is_empty() {
        s.name = s.title().to_owned();
    }
    let mut item = json!(s);
    item.as_object_mut().unwrap().remove("id");
    if !cfg!(windows) {
        item.as_object_mut().unwrap().remove("excludeCapture");
    }
    let short = matches!(op, "rename" | "duplicate");
    let fields = if short {
        item = json!({"name":s.name});
        let mut f = Form { fields: vec![] };
        f.text("name", &item, "", ANY);
        f.fields
    } else {
        form(e, &s, &item, op == "new")
    };
    if req["request"] == "StreamerzEntityForm" {
        return Ok(
            json!({"kind":kind,"title":tr(if op=="new"{"windows.new"}else{"windows.one"}),"focusField":0,
            "previewWindow":if op=="configure" && s.enabled {id} else {""},"fields":fields,"new":item,"item":item,"json":!short}),
        );
    }
    let bad = || tr("forms.invalid_field").to_owned();
    let mut patch = json!({});
    if let Some(raw) = req["json"].as_str() {
        patch =
            serde_json::from_str(raw).map_err(|err| trf("dialogs.not_valid_json", &[("error", &err.to_string())]))?;
        let object = patch.as_object().ok_or(tr("windows.object"))?;
        if let Some(key) = object.keys().find(|key| item.get(*key).is_none()) {
            return Err(trf("windows.unknown", &[("key", key)]));
        }
    } else {
        for change in req["changes"].as_array().into_iter().flatten() {
            let f = fields
                .get(change["field"].as_u64().ok_or_else(bad)? as usize)
                .ok_or_else(bad)?;
            let key = f["key"].as_str().ok_or_else(bad)?;
            let v = &change["value"];
            patch[key] = if let Some(code) = v.get("code") {
                code.clone()
            } else if let Some(values) = f["values"].as_array() {
                values
                    .get(v.as_u64().ok_or_else(bad)? as usize)
                    .ok_or_else(bad)?
                    .clone()
            } else if let Some(ticked) = v.as_array() {
                let all = f["widget"]["options"]
                    .as_array()
                    .is_some_and(|o| o.len() == ticked.len());
                ticked
                    .iter()
                    .filter_map(Value::as_str)
                    .filter(|_| !all)
                    .collect::<Vec<_>>()
                    .join(",")
                    .into()
            } else if let Some(number) = v.as_f64() {
                (number.round() as u64).into()
            } else if key == "rules" {
                serde_json::from_str(v.as_str().ok_or_else(bad)?).map_err(|err| problem("rules", &err.to_string()))?
            } else {
                v.clone()
            };
        }
    }
    if req["request"] == "StreamerzEntityDraft" {
        item.as_object_mut().unwrap().extend(patch.as_object().unwrap().clone());
        return Ok(json!({"item":item,"json":serde_json::to_string_pretty(&item).unwrap_or_default()}));
    }
    // Typed as people say it.
    if let Some(url) = patch["url"].as_str().map(str::trim).filter(|url| !url.is_empty()) {
        let own = ["localhost", "127."].iter().any(|start| url.starts_with(start));
        patch["url"] = match (url.contains("://"), own) {
            (true, _) => url.into(),
            (_, true) => format!("http://{url}").into(),
            _ => format!("https://{url}").into(),
        };
    }
    let name = patch["name"].as_str().unwrap_or(&s.name);
    if name.trim().is_empty() {
        return Err(problem("name", tr("lists.name_required")));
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
    /// The recorder answers with the key's code, so a list that changed with the layout can't save another key.
    #[test]
    fn the_form_saves_the_key_and_not_its_place() {
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        run(async {
            let e = engine(json!({"actions":[]}));
            let fields = |kind: &str| {
                let form = entity(&e, &json!({"request":"StreamerzEntityForm","kind":kind})).unwrap();
                form["fields"].as_array().unwrap().clone()
            };
            let place = |kind: &str| fields(kind).iter().position(|f| f["key"] == "keyCode").unwrap();
            let at = place("floating:new");
            // A cedilla: a key of this layout alone.
            let save = json!({"request":"StreamerzEditEntity","kind":"floating:new","changes":[
                {"field":0,"value":"Lock"},{"field":at,"value":{"code":4327}}]});
            let id = entity(&e, &save).unwrap()["saved"].as_str().unwrap().to_owned();
            assert_eq!(selected(&e, &id).unwrap().key_code, 4327);
            // It is still there when the form is opened and saved again untouched.
            let kind = format!("floating:configure:{id}");
            let at = place(&kind);
            let field = fields(&kind)[at].clone();
            assert_eq!(field["widget"]["shortcut"]["code"], 4327);
            let same =
                json!({"request":"StreamerzEditEntity","kind":kind,"changes":[{"field":at,"value":field["value"]}]});
            entity(&e, &same).unwrap();
            assert_eq!(selected(&e, &id).unwrap().key_code, 4327);
            let bad = json!({"request":"StreamerzEditEntity","kind":kind,"changes":[{"field":at,"value":{"code":1}}]});
            assert!(entity(&e, &bad).is_err());
            act(&e, "remove", &id).unwrap();
        });
    }

    #[test]
    fn the_form_and_the_list_address_the_same_window() {
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        run(async {
            let e = engine(json!({"actions":[]}));
            let form = entity(&e, &json!({"request":"StreamerzEntityForm","kind":"floating:new"})).unwrap();
            let kinds = form["fields"]
                .as_array()
                .unwrap()
                .iter()
                .position(|f| f["key"] == "kinds")
                .unwrap();
            let save = json!({"request":"StreamerzEditEntity","kind":"floating:new","changes":[
                {"field":0,"value":"Gifts"},{"field":1,"value":1},{"field":kinds,"value":["gift","raid"]}
            ]});
            let id = entity(&e, &save).unwrap()["saved"].as_str().unwrap().to_owned();
            let rows = model(&e);
            assert_eq!(rows["rows"][0]["id"], id);
            assert_eq!(selected(&e, &id).unwrap().kinds, "gift,raid");
            let kind = format!("floating:configure:{id}");
            // All ticked is kept as no filter, and opens with all ticked again.
            let all = json!({"request":"StreamerzEditEntity","kind":kind,"changes":[{"field":kinds,"value":ALERTS}]});
            entity(&e, &all).unwrap();
            assert_eq!(selected(&e, &id).unwrap().kinds, "");
            let form = entity(&e, &json!({"request":"StreamerzEntityForm","kind":kind})).unwrap();
            assert_eq!(form["fields"][kinds]["value"], json!(ALERTS));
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

    #[test]
    fn a_test_message_is_sent_from_the_list_and_a_filter_that_hides_it_is_named() {
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        run(async {
            let e = engine(json!({"actions":[]}));
            let id = request(&e, &json!({"op":"new","name":"Try","settings":{"kick":false}})).unwrap()["settings"]
                ["id"]
                .clone();
            let kind = format!("floating:test:{}", id.as_str().unwrap());
            assert_eq!(model(&e)["rows"][0]["can"]["test"], true);
            let form = entity(&e, &json!({"request":"StreamerzEntityForm","kind":kind})).unwrap();
            assert!(
                form["fields"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .all(|field| field["label"] != ""),
                "{form}"
            );
            let send = |changes: Value| {
                entity(
                    &e,
                    &json!({"request":"StreamerzEditEntity","kind":kind,"changes":changes}),
                )
            };
            // Its window isn't there in a test: it says so, as when it is hidden.
            assert_eq!(send(json!([])).unwrap_err(), tr("trial.off"));
            let (ask, mut asked) = mpsc::channel(8);
            let live = Live {
                listener: 0,
                _task: crate::emote_events::Abort(tokio::task::spawn_local(async {})),
                settings: watch::channel(selected(&e, "Try").unwrap()).0,
                ask,
                info: Value::Null,
                no_media: None,
            };
            e.floating.borrow_mut().insert(id.as_str().unwrap().into(), live);
            let mut last = || match asked.try_recv() {
                Ok(Ask::Try(mut lines)) => lines.pop(),
                _ => None,
            };
            send(json!([])).unwrap();
            assert!(last().is_some());
            send(json!([{"field":0,"value":"Is it on?"},{"field":1,"value":"Kim"},{"field":4,"value":3}])).unwrap();
            let line = last().unwrap();
            assert_eq!(
                (&line["text"], &line["user"], &line["moderator"]),
                (&json!("Is it on?"), &json!("Kim"), &json!(true))
            );
            let error = send(json!([{"field":2,"value":2}])).unwrap_err();
            assert!(error.contains("Kick"), "{error}");
            assert!(send(json!([{"field":5,"value":"0"}])).is_err());
        });
    }

    #[test]
    fn a_page_that_did_not_open_is_not_said_to_be_starting() {
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        run(async {
            let e = engine(json!({"actions":[]}));
            let window = Settings {
                id: "site".into(),
                enabled: true,
                content: "web".into(),
                ..Default::default()
            };
            e.change(|c| c.window.floating_windows.push(window.clone()));
            let live = Live {
                listener: 0,
                _task: crate::emote_events::Abort(tokio::task::spawn_local(async {})),
                settings: watch::channel(window).0,
                ask: mpsc::channel(1).0,
                info: Value::Null,
                no_media: None,
            };
            e.floating.borrow_mut().insert("site".into(), live);
            for (info, state) in [
                (Value::Null, "starting"),
                (json!({"backend":"x11"}), "starting"),
                (json!({"backend":"x11","page":"failed"}), "retrying"),
                (json!({"backend":"x11","page":"ready"}), "shown"),
            ] {
                e.floating.borrow_mut().get_mut("site").unwrap().info = info;
                assert_eq!(model(&e)["rows"][0]["cells"][2], label(state));
            }
        });
    }
}

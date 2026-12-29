//! The saved list. Chat, the tray and older actions still address the same first window.
use super::*;

pub(super) const CHAT: &str = "chat";

pub fn windows<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<Settings>, D::Error> {
    use serde::de::Error;
    let value = Value::deserialize(d)?;
    let all: Vec<Settings> = match value {
        Value::Null => return Ok(Vec::new()),
        Value::Object(_) => vec![serde_json::from_value(value).map_err(D::Error::custom)?],
        _ => serde_json::from_value(value).map_err(D::Error::custom)?,
    };
    for (n, s) in all.iter().enumerate() {
        if s.id.is_empty()
            || s.id.len() > 128
            || all[..n].iter().any(|old| {
                old.id == s.id || (old.id != CHAT && s.id != CHAT && old.title().eq_ignore_ascii_case(s.title()))
            })
        {
            return Err(D::Error::custom("Duplicate or missing floating window"));
        }
        s.validate(s).map_err(D::Error::custom)?;
    }
    Ok(all)
}

pub(super) fn entries(list: &str) -> impl Iterator<Item = &str> {
    list.split(',').map(str::trim).filter(|v| !v.is_empty())
}

impl Settings {
    pub(super) fn title(&self) -> &str {
        if self.name.is_empty() {
            tr("floating.title")
        } else {
            &self.name
        }
    }
    pub(super) fn web(&self) -> bool {
        matches!(self.content.as_str(), "web" | "overlay")
    }
    pub(super) fn validate(&self, previous: &Self) -> Result<(), String> {
        if self.content == "web"
            && !crate::http::parse(&self.url).is_ok_and(|(_, host, port, _)| {
                port != 0
                    && !host.contains(['@', '\\', '<', '>'])
                    && !host.contains(char::is_whitespace)
                    && !host.contains(char::is_control)
            })
        {
            return Err(problem("url", tr("windows.no_url")));
        }
        if self.content == "overlay" && self.overlay.trim().is_empty() {
            return Err(problem("overlay", tr("windows.pick_overlay")));
        }
        let color = |s: &str| {
            s.is_empty() || (s.len() == 7 && s.starts_with('#') && s[1..].bytes().all(|c| c.is_ascii_hexdigit()))
        };
        let look = |s: &str| options::LOOKS.contains(&s);
        if self.id != previous.id {
            return Err(tr("windows.identity").into());
        }
        if self.id != CHAT && self.name.is_empty() {
            return Err(problem("name", tr("lists.name_required")));
        }
        if self.name.trim() != self.name || self.name.chars().any(char::is_control) {
            return Err(problem("name", tr("windows.name_line")));
        }
        if !matches!(self.content.as_str(), "chat" | "events" | "text" | "overlay" | "web") {
            return Err(problem("content", tr("windows.choose_content")));
        }
        if self.id == CHAT && self.content != "chat" {
            return Err(problem("content", tr("windows.original")));
        }
        let limit = |n: usize| trf("windows.limit", &[("n", &n.to_string())]);
        for (key, value, max) in [
            ("name", &self.name, 128),
            ("font", &self.font, 128),
            ("screen", &self.screen, 256),
            ("overlay", &self.overlay, 256),
            ("kinds", &self.kinds, 4096),
            ("roles", &self.roles, 4096),
            ("users", &self.users, 4096),
            ("hidden", &self.hidden, 4096),
            ("words", &self.words, 4096),
            ("template", &self.template, 4096),
            ("url", &self.url, 8192),
            ("css", &self.css, 65536),
            ("script", &self.script, 65536),
        ] {
            if value.len() > max {
                return Err(problem(key, &limit(max)));
            }
        }
        for (key, value, min, max) in [
            ("zoom", self.zoom, 25, 400),
            ("reloadSeconds", self.reload_seconds, 0, 86400),
            ("spacing", self.spacing, 0, 64),
            ("width", self.width, 160, 1600),
            ("height", self.height, 80, 1600),
            ("x", self.x, 0, 65535),
            ("y", self.y, 0, 65535),
            ("seconds", self.seconds, 1, 300),
            ("textSize", self.text_size, 10, 40),
            ("opacity", self.opacity, 0, 100),
        ] {
            if !(min..=max).contains(&value) {
                return Err(problem(key, &range(min, max)));
            }
        }
        if let Err(why) = streamerz_common::design::check(&self.design) {
            return Err(problem("design", &why));
        }
        if !look(&self.look) {
            return Err(problem("look", tr("windows.choose_look")));
        }
        if self.key_code != 0 && crate::hotkeys::by_code(self.key_code).is_none() {
            return Err(problem("keyCode", tr("windows.choice")));
        }
        if !(0..=15).contains(&self.modifier_mask) {
            return Err(problem("modifierMask", &range(0, 15)));
        }
        for (key, value) in [("foreground", &self.foreground), ("background", &self.background)] {
            if !color(value) {
                return Err(problem(key, tr("windows.color_format")));
            }
        }
        if self.rules.len() > 128 {
            return Err(problem("rules", tr("windows.rules_limit")));
        }
        for (k, r) in &self.rules {
            let reason = if k.len() > 128 {
                problem("name", &limit(128))
            } else if r.template.len() > 4096 {
                problem("template", &limit(4096))
            } else if !color(&r.color) {
                problem("foreground", tr("windows.color_format"))
            } else if r.seconds.is_some_and(|s| !(1..=300).contains(&s)) {
                problem("seconds", &range(1, 300))
            } else if r.look.as_deref().is_some_and(|l| !look(l)) {
                problem("look", tr("windows.choose_look"))
            } else {
                continue;
            };
            return Err(problem(
                "rules",
                &trf(
                    "windows.rule",
                    &[("name", &k[..k.floor_char_boundary(128)]), ("reason", &reason)],
                ),
            ));
        }
        Ok(())
    }

    /// Which of the filters a line doesn't pass.
    pub(super) fn filtered(&self, line: &Value) -> Option<&'static str> {
        let kind = line["kind"]
            .as_str()
            .unwrap_or(if line["event"].is_string() { "event" } else { "message" });
        let user = line["user"].as_str().unwrap_or_default().trim_start_matches('@');
        let said = || {
            let text = line["text"].as_str().unwrap_or_default();
            let event = line["event"].as_str().unwrap_or_default();
            let hay = if event.is_empty() {
                text.to_lowercase()
            } else if text.is_empty() {
                event.to_lowercase()
            } else {
                format!("{text} {event}").to_lowercase()
            };
            entries(&self.words).any(|word| hay.contains(&word.to_lowercase()))
        };
        if self.content == "events" && kind == "message" {
            Some("content")
        } else if !self.kinds.is_empty() && !entries(&self.kinds).any(|k| k.eq_ignore_ascii_case(kind)) {
            Some("kinds")
        } else if !self.users.is_empty()
            && !entries(&self.users).any(|u| user.eq_ignore_ascii_case(u.trim_start_matches('@')))
        {
            Some("users")
        } else if !self.roles.is_empty() && !entries(&self.roles).any(|role| line[role] == true || line["role"] == role)
        {
            Some("roles")
        } else if !self.words.is_empty() && !said() {
            Some("words")
        } else {
            None
        }
    }
    fn rule(&self, line: &Value) -> Option<&Rule> {
        self.rules.get(line["kind"].as_str().unwrap_or("message"))
    }
    pub(super) fn duration(&self, line: &Value) -> u32 {
        self.rule(line).and_then(|r| r.seconds).unwrap_or(self.seconds)
    }
    pub(super) fn format(&self, line: &mut Value) {
        let mut template = &self.template;
        if let Some(rule) = self.rule(line) {
            if !rule.template.is_empty() {
                template = &rule.template;
            }
            if !rule.color.is_empty() {
                line["foreground"] = json!(rule.color);
            }
            if let Some(look) = &rule.look {
                line["look"] = json!(look);
            }
            if let Some(seconds) = rule.seconds {
                line["seconds"] = seconds.into();
            }
        }
        if !template.is_empty() {
            let mut args = line["args"].as_object().cloned().unwrap_or_default();
            if let Some(fields) = line.as_object() {
                args.extend(
                    fields
                        .iter()
                        .filter(|(_, v)| v.is_string() || v.is_number() || v.is_boolean())
                        .map(|(k, v)| (k.clone(), v.clone())),
                );
            }
            let text = crate::vars::expand(template, &args, &Default::default());
            let mut formatted = json!({"text":text.chars().take(4096).collect::<String>(),"plain":true});
            for key in ["platform", "userId", "msgId", "seconds", "look", "foreground"] {
                if let Some(v) = line.get_mut(key) {
                    formatted[key] = v.take();
                }
            }
            *line = formatted;
        }
    }
    pub(super) fn text(&self, e: &Engine) -> Value {
        let text = crate::vars::expand(&self.template, &crate::model::Obj::new(), &e.config().globals);
        json!({"line":{"text":text.chars().take(4096).collect::<String>(),"plain":true}})
    }
}

/// An exact id always wins. The built-in id exists even before Chat is first opened.
fn find<'a>(all: &'a [Settings], which: &str) -> Option<&'a Settings> {
    all.iter()
        .find(|s| s.id == which)
        .or_else(|| {
            all.iter()
                .find(|s| s.id != CHAT && s.title().eq_ignore_ascii_case(which))
        })
        .or_else(|| all.iter().find(|s| s.title().eq_ignore_ascii_case(which)))
}

pub(super) fn selected(e: &Engine, which: &str) -> Result<Settings, String> {
    if which == CHAT {
        return Ok(settings(e));
    }
    find(&e.config().window.floating_windows, which)
        .cloned()
        .ok_or_else(|| tr("windows.missing").into())
}

/// Do this for both the editor and full actions supplied by MCP, including branches.
/// Leave expressions and references to windows not installed here alone.
pub fn bind(e: &Engine, item: &mut crate::model::Obj) {
    if crate::edit::kind(item) == 99886 {
        if let Some(target) = item.get_mut("window") {
            if let Some(name) = target.as_str().filter(|v| !v.is_empty() && *v != CHAT) {
                if let Some(window) = find(&e.config().window.floating_windows, name) {
                    *target = json!(window.id);
                }
            }
        }
    }
    for child in item
        .get_mut("subActions")
        .and_then(Value::as_array_mut)
        .into_iter()
        .flatten()
        .filter_map(Value::as_object_mut)
    {
        bind(e, child);
    }
}

pub fn choices(e: &Engine) -> Vec<Value> {
    let chat = settings(e);
    let mut choices = vec![json!({"id":CHAT,"label":crate::i18n::trf("windows.builtin",&[("name",chat.title())])})];
    choices.extend(
        e.config()
            .window
            .floating_windows
            .iter()
            .filter(|s| s.id != CHAT)
            .map(|s| json!({"id":s.id,"label":s.title()})),
    );
    choices
}

/// What an overlay's window shows until another is picked.
pub(super) fn first_overlay(e: &Engine) -> String {
    let first = crate::overlays::list(&e.config()).into_iter().next();
    first.map(|(group, _)| group).unwrap_or_default()
}

fn report(e: &Engine, s: &Settings) -> Value {
    json!({"settings":s,"name":s.title(),"window":e.floating.borrow().get(&s.id).map(|l|&l.info),"canExcludeCapture":cfg!(windows)})
}

fn store(e: &Rc<Engine>, s: &mut Settings) {
    if s.id != CHAT {
        let config = e.config();
        let taken = |name: &str| {
            config
                .window
                .floating_windows
                .iter()
                .any(|other| other.id != CHAT && other.id != s.id && other.title().eq_ignore_ascii_case(name))
        };
        if taken(&s.name) {
            for n in 2.. {
                let suffix = format!(" {n}");
                let stem = &s.name[..s.name.floor_char_boundary(128 - suffix.len())];
                let name = format!("{stem}{suffix}");
                if !taken(&name) {
                    s.name = name;
                    break;
                }
            }
        }
    }
    e.change_window(|w| {
        let all = &mut w.floating_windows;
        if let Some(old) = all.iter_mut().find(|other| other.id == s.id) {
            old.clone_from(s)
        } else if s.id == CHAT {
            all.insert(0, s.clone())
        } else {
            all.push(s.clone())
        }
        true
    });
    // Its page comes from our own server, which nobody has to know about.
    if s.enabled && s.content == "overlay" && !e.config().http.auto_start {
        e.change(|config| config.http.auto_start = true);
    }
    sync(e);
    crate::host::changed();
}

/// How a window looked before each change, and what was taken back. Until Streamerz closes.
#[derive(Default)]
struct Looks {
    before: Vec<Value>,
    after: Vec<Value>,
}
thread_local! {
    static LOOKS: std::cell::RefCell<std::collections::HashMap<String, Looks>> = Default::default();
}
const STEPS: usize = 30;
fn look_of(s: &Settings) -> Value {
    let all = json!(s);
    let keys = options::LOOK_KEYS.iter();
    keys.map(|key| ((*key).to_owned(), all[*key].clone()))
        .collect::<serde_json::Map<_, _>>()
        .into()
}
/// Goes one change of its look back, or forth again.
fn turn_back(e: &Rc<Engine>, s: &Settings, forth: bool, notify: bool) -> Result<Value, String> {
    let to = LOOKS.with_borrow_mut(|all| {
        let had = all.entry(s.id.clone()).or_default();
        let (from, into) = if forth {
            (&mut had.after, &mut had.before)
        } else {
            (&mut had.before, &mut had.after)
        };
        let to = from.pop()?;
        into.push(look_of(s));
        Some(to)
    });
    let to = to.ok_or(tr("windows.no_change"))?;
    changed(e, s, &to, notify, false)
}

pub(super) fn apply(e: &Rc<Engine>, before: &Settings, patch: &Value, notify: bool) -> Result<Value, String> {
    changed(e, before, patch, notify, true)
}
fn changed(e: &Rc<Engine>, before: &Settings, patch: &Value, notify: bool, keep: bool) -> Result<Value, String> {
    let mut next = before.patch(patch)?;
    if &next != before {
        let had = look_of(before);
        if keep && had != look_of(&next) {
            LOOKS.with_borrow_mut(|all| {
                let looks = all.entry(before.id.clone()).or_default();
                if looks.before.len() == STEPS {
                    looks.before.remove(0);
                }
                looks.before.push(had);
                looks.after.clear();
            });
        }
        store(e, &mut next);
        if notify {
            let args = crate::model::Obj::from_iter([
                ("floatingWindowId".into(), next.id.clone().into()),
                ("floatingWindowName".into(), next.title().into()),
                ("floatingWindowVisible".into(), next.enabled.into()),
                ("floatingWindowLocked".into(), next.locked.into()),
                ("floatingWindowContent".into(), next.content.clone().into()),
            ]);
            e.fire(
                99886,
                "Floating Window Changed",
                "Core/Overlays",
                "overlays",
                &args,
                |t| {
                    t.get("window")
                        .and_then(Value::as_str)
                        .is_none_or(|w| w.is_empty() || selected(e, w).is_ok_and(|s| s.id == next.id))
                },
            );
        }
        if notify
            && next.id == CHAT
            && (before.enabled != next.enabled || before.locked != next.locked || before.look != next.look)
        {
            let args = crate::model::Obj::from_iter([
                ("floatingChatVisible".into(), next.enabled.into()),
                ("floatingChatLocked".into(), next.locked.into()),
                ("floatingChatLook".into(), next.look.clone().into()),
            ]);
            e.fire(
                99882,
                "Floating Chat Changed",
                "Core/Overlays",
                "overlays",
                &args,
                |_| true,
            );
        }
    }
    Ok(report(e, &next))
}

pub fn control(e: &Rc<Engine>, window: &str, op: &str, value: &str) -> Result<(), String> {
    if !matches!(
        op,
        "show" | "hide" | "toggle" | "lock" | "unlock" | "toggleLock" | "center" | "set" | "load" | "reload" | "look"
    ) {
        return Err(tr("windows.operation").into());
    }
    let patch: Value = if op == "set" {
        serde_json::from_str(value).map_err(|err| err.to_string())?
    } else {
        Value::Null
    };
    dispatch(e, &json!({"window":window,"op":op,"url":value,"settings":patch}), false).map(|_| ())
}

pub fn request(e: &Rc<Engine>, req: &Value) -> Result<Value, String> {
    dispatch(e, req, true)
}

fn dispatch(e: &Rc<Engine>, req: &Value, notify: bool) -> Result<Value, String> {
    let op = req["op"].as_str().unwrap_or("read");
    if op == "list" {
        let rows = e
            .config()
            .window
            .floating_windows
            .iter()
            .map(|s| report(e, s))
            .collect::<Vec<_>>();
        return Ok(json!({"windows":rows}));
    }
    if matches!(op, "lockAll" | "hideAll" | "centerAll") {
        e.change_window(|w| {
            for s in &mut w.floating_windows {
                match op {
                    "lockAll" => s.locked = true,
                    "hideAll" => s.enabled = false,
                    _ => (s.x, s.y) = (65535, 65535),
                }
            }
            !w.floating_windows.is_empty()
        });
        sync(e);
        crate::host::changed();
        return request(e, &json!({"op":"list"}));
    }
    let s = selected(e, req["window"].as_str().unwrap_or(CHAT))?;
    let patch = match op {
        "read" => return Ok(report(e, &s)),
        "new" | "duplicate" => {
            let mut new = if op == "duplicate" { s } else { Settings::default() };
            new.id = crate::engine::uuid();
            new.name = req["name"].as_str().unwrap_or_default().trim().into();
            new.enabled = true;
            new.locked = false;
            new.key_code = 0;
            if op == "duplicate" {
                new.x = new.x.saturating_add(24).min(65535);
                new.y = new.y.saturating_add(24).min(65535);
            }
            if op == "new" {
                new.overlay = first_overlay(e);
            }
            let mut next = new.patch(req.get("settings").filter(|v| !v.is_null()).unwrap_or(&json!({})))?;
            if next.content != "overlay" {
                next.overlay.clear();
            }
            if op == "new" {
                let unset = |key: &str| req["settings"][key].is_null();
                if next.web() && unset("opacity") {
                    next.opacity = 100;
                }
                // A line of text needs no more room than this.
                if next.content == "text" && unset("height") {
                    next.height = 120;
                }
                // Each one a step from the last, so none opens right on top of another.
                if unset("x") && unset("y") {
                    let step = 40 * (e.config().window.floating_windows.len() as u32 % 10);
                    (next.x, next.y) = (next.x + step, next.y + step);
                }
            }
            store(e, &mut next);
            return Ok(report(e, &next));
        }
        "test" => return trial::request(e, &s, req),
        "options" => {
            let (back, forth) = LOOKS.with_borrow(|all| {
                let had = all.get(&s.id);
                had.map_or((0, 0), |had| (had.before.len(), had.after.len()))
            });
            let mut all = options::all(&s);
            all["undo"] = back.into();
            all["redo"] = forth.into();
            return Ok(all);
        }
        "style" => {
            if s.web() {
                return Err(tr("windows.look_page").into());
            }
            // Over what is there already: only what is said changes, and null takes a change away.
            let mut patch = req["settings"].clone();
            if let Some(key) = patch
                .as_object()
                .ok_or(tr("windows.object"))?
                .keys()
                .find(|key| !options::LOOK_KEYS.contains(&key.as_str()))
            {
                return Err(trf("windows.unknown", &[("key", key)]));
            }
            // Another look starts from itself, as picking it in the window does.
            let mut whole = match patch["look"].as_str().filter(|look| options::LOOKS.contains(look)) {
                Some(look) if look != s.look => streamerz_common::design::along(look),
                _ => json!({"design": s.design}),
            };
            let mut design = whole["design"].take();
            streamerz_common::design::merge(&mut design, &patch["design"].take());
            streamerz_common::design::tidy(&mut design);
            streamerz_common::design::merge(&mut whole, &patch);
            whole["design"] = design;
            whole
        }
        "undo" | "redo" => return turn_back(e, &s, op == "redo", notify),
        "reset" | "copyLook" if s.web() => return Err(tr("windows.look_page").into()),
        "reset" => streamerz_common::design::along(&s.look),
        "copyLook" => {
            let from = req["from"].as_str().ok_or(tr("windows.missing"))?;
            let from = selected(e, from)?;
            if from.web() {
                return Err(tr("windows.look_page").into());
            }
            look_of(&from)
        }
        "delete" => {
            LOOKS.with_borrow_mut(|all| all.remove(&s.id));
            e.change_window(|w| {
                w.floating_windows.retain(|other| other.id != s.id);
                true
            });
            sync(e);
            crate::host::changed();
            return Ok(json!({"deleted":s.id}));
        }
        "reload" => {
            if let Some(live) = e.floating.borrow_mut().remove(&s.id) {
                e.unlisten(live.listener);
            }
            sync(e);
            return Ok(report(e, &s));
        }
        "look" => {
            // In the window itself, which has to be there and unlocked to be touched.
            if s.web() {
                return Err(tr("windows.look_page").into());
            }
            let shown = apply(e, &s, &json!({"enabled":true,"locked":false}), notify)?;
            if let Some(live) = e.floating.borrow().get(&s.id) {
                // Full: it was asked already and the window is on its way.
                let _ = live.ask.try_send(Ask::Look);
            }
            return Ok(shown);
        }
        "load" => json!({"content":"web","url":req["url"],"enabled":true}),
        "rename" => json!({"name":req["name"]}),
        "show" | "hide" => json!({"enabled":op=="show"}),
        "toggle" => json!({"enabled":!s.enabled}),
        "toggleLock" => json!({"locked":!s.locked}),
        "lock" | "unlock" => json!({"locked":op=="lock"}),
        "center" => json!({"x":65535,"y":65535}),
        "set" | "move" => req["settings"].clone(),
        _ => return Err(tr("windows.operation").into()),
    };
    apply(e, &s, &patch, notify)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::tests::{engine, run};

    #[test]
    fn each_refusal_names_the_bad_field() {
        let s = Settings {
            id: "test".into(),
            name: "Chat".into(),
            ..Default::default()
        };
        for (key, value) in [
            ("name", json!("")),
            ("url", json!("https://bad host")),
            ("content", json!("x")),
            ("zoom", json!(401)),
            ("reloadSeconds", json!(90000)),
            ("opacity", json!(101)),
            ("width", json!(0)),
            ("foreground", json!("red")),
            ("look", json!("no")),
            ("design", json!({"name":{"size":900}})),
            ("design", json!({"nome":{}})),
            ("spacing", json!(65)),
            ("hidden", json!("a".repeat(4097))),
            ("rules", json!({"sub":{"seconds":0}})),
            ("rules", json!({"sub":{"look":"bad"}})),
            ("rules", json!({"sub":{"color":"bad"}})),
            ("rules", json!(true)),
            ("modifierMask", json!(16)),
        ] {
            let mut patch = json!({(key):value});
            if key == "url" {
                patch["content"] = "web".into();
            }
            let error = s.patch(&patch).unwrap_err();
            assert!(error.starts_with(&problem(key, "")), "{key}: {error}");
        }
    }

    #[test]
    fn a_look_is_changed_in_part_taken_back_and_copied() {
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        run(async {
            let e = engine(json!({"actions":[]}));
            let ask = |v: Value| {
                crate::mcp::validate_arguments("floating_chat", &v).unwrap();
                request(&e, &v)
            };
            let look = |v: Value| ask(v).unwrap()["settings"].clone();
            let first = look(json!({"op":"style","settings":{"design":{"name":{"size":20,"italic":true}}}}));
            assert_eq!(first["design"], json!({"name":{"size":20,"italic":true}}));
            // What isn't said stays, and nothing said takes one away.
            let next =
                look(json!({"op":"style","settings":{"textSize":18,"design":{"name":{"italic":null},"nameWidth":40}}}));
            assert_eq!(next["design"], json!({"name":{"size":20},"nameWidth":40}));
            assert_eq!(next["textSize"], 18);
            assert_eq!(look(json!({"op":"undo"}))["design"], first["design"]);
            assert_eq!(look(json!({"op":"redo"}))["design"], next["design"]);
            assert!(ask(json!({"op":"redo"})).is_err());
            // Another look comes as it is, with what was asked over it.
            let cards = look(json!({"op":"style","settings":{"look":"cards","design":{"row":{"round":0}}}}));
            assert_eq!(
                (&cards["design"], &cards["opacity"]),
                (&json!({"row":{"round":0}}), &json!(90))
            );
            let more = ask(json!({"op":"new","name":"More"})).unwrap()["settings"]["id"].clone();
            let copy = look(json!({"op":"copyLook","window":more,"from":"chat"}));
            assert_eq!((&copy["look"], &copy["design"]), (&cards["look"], &cards["design"]));
            assert_eq!(look(json!({"op":"reset"}))["design"], json!({}));
            let all = ask(json!({"op":"options"})).unwrap();
            assert_eq!(all["looks"].as_array().unwrap().len(), options::LOOKS.len());
            assert_eq!(all["now"]["arrange"], "stacked");
            assert_eq!((&all["undo"], &all["redo"]), (&json!(4), &json!(0)));
            for bad in [
                json!({"op":"style","settings":{"x":4}}),
                json!({"op":"style","settings":{"design":{"name":{"size":900}}}}),
                json!({"op":"style"}),
            ] {
                assert!(ask(bad).is_err());
            }
        });
    }

    #[test]
    fn chat_names_survive_actions_duplicates_and_restart() {
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        run(async {
            let e = engine(json!({"actions":[]}));
            let ask = |v: Value| request(&e, &v).unwrap();
            let web = ask(json!({"op":"new","name":"Chat","settings":{"content":"web","url":"https://example.org"}}));
            let id = &web["settings"]["id"];
            assert_eq!(ask(json!({"window":"Chat"}))["settings"]["id"], *id);
            assert_eq!(ask(json!({"window":"chat"}))["settings"]["id"], CHAT);
            ask(json!({"op":"show"}));
            assert_eq!(ask(json!({"op":"new","name":"Chat"}))["name"], "Chat 2");
            assert_eq!(
                ask(json!({"op":"new","name":tr("floating.title")}))["name"],
                tr("floating.title")
            );
            let saved = crate::servers::answer(&e,&json!({"request":"StreamerzSave","what":"action","item":{"name":"Open","triggers":[{"type":99886,"window":"chat"}],"subActions":[{"type":99900,"subActions":[{"type":99886,"window":"Chat"}]}]}}),true).unwrap();
            assert_eq!(saved["status"], "ok");
            ask(json!({"op":"rename","window":id,"name":"Messages"}));
            let c = e.config();
            let action = &c.actions.actions[0];
            assert_eq!(action.triggers[0]["window"], CHAT);
            assert_eq!(action.sub_actions[0]["subActions"][0]["window"], *id);
            let _: crate::WindowState = serde_json::from_value(json!(c.window)).unwrap();
        });
    }

    #[test]
    fn migrates_the_old_chat_and_keeps_each_window_separate() {
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        run(async {
            let e = engine(json!({"actions":[]}));
            let old: crate::WindowState =
                serde_json::from_value(json!({"floatingChat":{"x":232,"locked":true,"hidden":"sam"}})).unwrap();
            e.change_window(|w| {
                *w = old;
                true
            });
            let ask = |v: Value| request(&e, &v).unwrap();
            let gift = ask(
                json!({"op":"new","name":"Gifts","settings":{"content":"events","kinds":"gift","twitch":false,"rules":{"gift":{"seconds":6,"template":"%user% x%repeatCount%"}}}}),
            );
            let id = &gift["settings"]["id"];
            control(&e, "Gifts", "set", r#"{"x":73}"#).unwrap();
            control(&e, "Gifts", "lock", "").unwrap();
            let s = selected(&e, "gifts").unwrap();
            assert!(s.x == 73 && s.locked);
            crate::mcp::validate_arguments("floating_chat", &json!({"op":"list"})).unwrap();
            let mut line = json!({"platform":"tiktok","kind":"gift","user":"Kim","args":{"repeatCount":7}});
            assert!(s.accepts(&line));
            assert!(!s.accepts(&json!({"platform":"tiktok","kind":"follow"})));
            s.format(&mut line);
            assert_eq!(line["text"], "Kim x7");
            assert_eq!(line["seconds"], 6);
            ask(json!({"op":"duplicate","window":id,"name":"More"}));
            assert_eq!(ask(json!({"op":"rename","window":id,"name":"more"}))["name"], "more 2");
            ask(json!({"op":"hide","window":"More"}));
            assert!(selected(&e, "more 2").unwrap().enabled);
            let saved = json!(&e.config().window);
            assert_eq!(saved["floatingWindows"][0]["x"], 232);
            let next: crate::WindowState = serde_json::from_value(saved).unwrap();
            assert_eq!(next.floating_windows[0].hidden, "sam");
            assert!(next.floating_windows[0].locked);
            assert!(!next.floating_windows[2].enabled);
            ask(json!({"op":"delete","window":id}));
            assert!(selected(&e, "Gifts").is_err());
            assert_eq!(ask(json!({"op":"list"}))["windows"].as_array().unwrap().len(), 2);
        });
    }
}

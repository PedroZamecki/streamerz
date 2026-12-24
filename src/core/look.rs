//! My look: the streamer's name, socials, colours and fonts, set once and followed by every overlay.
//!
//! A setting says what it follows (`look` in its declaration: `name`, `socials`, `main`, `second`, `display`, `text`,
//! `hand`). While nobody changed it in the overlay, its value is My look's, else its own default
//! (`groups::values`). One changed in an overlay stays that overlay's own.

use crate::groups::{self, Def, Kind};
use crate::i18n::tr;
use crate::{engine::Engine, model::Obj, Config};
use serde_json::{json, Value};
use std::rc::Rc;

/// What can be set, and how it is typed.
pub const KEYS: [(&str, Kind); 7] = [
    ("name", Kind::Text),
    ("socials", Kind::List),
    ("main", Kind::Color),
    ("second", Kind::Color),
    ("display", Kind::Font),
    ("text", Kind::Font),
    ("hand", Kind::Font),
];
const SOCIALS: [&str; 6] = ["Twitch", "Kick", "YouTube", "TikTok", "Instagram", "X"];

/// My look's value for a setting that follows it, when it has one this setting can hold.
pub fn value<'a>(config: &'a Config, def: &Def) -> Option<&'a Value> {
    if def.look.is_empty() || config.look.is_empty() {
        return None;
    }
    config.look.get(&def.look).filter(|v| def.accepts(v))
}

/// The declaration a value is checked and shown with.
fn def(key: &str) -> Def {
    let kind = KEYS
        .iter()
        .find(|(k, _)| *k == key)
        .map_or(Kind::Text, |(_, kind)| *kind);
    let mut def = Def {
        name: key.into(),
        label: label(key).into(),
        kind,
        ..Def::default()
    };
    if kind == Kind::List {
        def.columns = vec![
            Def {
                name: "platform".into(),
                label: tr("look.platform").into(),
                kind: Kind::Choice,
                options: SOCIALS.map(String::from).to_vec(),
                default: SOCIALS[0].into(),
                ..Def::default()
            },
            Def {
                name: "handle".into(),
                label: tr("look.handle").into(),
                default: "".into(),
                ..Def::default()
            },
        ];
    }
    def
}

fn label(key: &str) -> &'static str {
    match key {
        "name" => tr("look.name"),
        "socials" => tr("look.socials"),
        "main" => tr("look.main"),
        "second" => tr("look.second"),
        "display" => tr("look.display"),
        "text" => tr("look.text"),
        _ => tr("look.hand"),
    }
}

/// Keeps what is in `wanted` over what was there: an empty text or list, or null, takes the value away.
fn merged(old: &Obj, wanted: &Obj) -> Result<Obj, String> {
    let mut look = old.clone();
    for (key, value) in wanted {
        if !KEYS.iter().any(|(k, _)| k == key) {
            let names = KEYS.map(|(k, _)| k).join(", ");
            return Err(format!("no {key} in a look: {names}"));
        }
        let empty = value.is_null()
            || value.as_str().is_some_and(|text| text.trim().is_empty())
            || value.as_array().is_some_and(Vec::is_empty);
        if empty {
            look.remove(key);
        } else if def(key).accepts(value) {
            look.insert(key.clone(), value.clone());
        } else {
            return Err(format!("{key} can't be {value}"));
        }
    }
    Ok(look)
}

/// Saves the look. `everywhere`: overlays that chose their own go back to following it.
fn save(engine: &Rc<Engine>, wanted: &Obj, everywhere: bool) -> Result<(), String> {
    let look = merged(&engine.config().look, wanted)?;
    engine.change(|config| {
        config.look = look;
        if everywhere {
            for (group, own) in changed_ones(config) {
                if let Some(stored) = config
                    .action_group_variables
                    .get_mut(&group)
                    .and_then(Value::as_object_mut)
                {
                    stored.retain(|name, _| !own.contains(name));
                }
            }
        }
    });
    Ok(())
}

/// The settings that could follow the look but have a value of their own, by overlay.
fn changed_ones(config: &Config) -> Vec<(String, Vec<String>)> {
    followers(config)
        .into_iter()
        .map(|(group, defs)| {
            let stored = config.action_group_variables.get(&group);
            let own = defs
                .into_iter()
                .filter(|def| config.look.contains_key(&def.look) && stored.is_some_and(|s| s.get(&def.name).is_some()))
                .map(|def| def.name)
                .collect::<Vec<_>>();
            (group, own)
        })
        .filter(|(_, own)| !own.is_empty())
        .collect()
}

/// Every group with settings that follow the look.
pub fn followers(config: &Config) -> Vec<(String, Vec<Def>)> {
    groups::all(config)
        .into_iter()
        .map(|group| {
            let mut defs = groups::meta(config, &group).variables;
            defs.retain(|def| !def.look.is_empty());
            (group, defs)
        })
        .filter(|(_, defs)| !defs.is_empty())
        .collect()
}

/// The form of the Overlays page.
pub fn form(config: &Config, kind: String) -> Value {
    let look = &config.look;
    let text = |key: &str| look.get(key).and_then(Value::as_str).unwrap_or_default().to_owned();
    let socials = def("socials");
    let mut fields = vec![
        json!({"key": "name", "label": label("name"), "widget": {"kind": "text"}, "holds": "text", "value": text("name")}),
        json!({"key": "socials", "label": label("socials"), "widget": {"kind": "multi"}, "holds": "rows, one per line: platform | handle",
            "placeholder": "Twitch | @...", "tip": tr("look.socials.tip"),
            "value": look.get("socials").map(|rows| socials.show(rows)).unwrap_or_default()}),
        json!({"key": "colors", "label": tr("look.colors"), "widget": {"kind": "bool"}, "holds": "true/false", "section": tr("look.section.colors"),
            "value": look.contains_key("main") || look.contains_key("second")}),
    ];
    for (key, first) in [("main", "#f2674f"), ("second", "#2fa79b")] {
        let value = Some(text(key))
            .filter(|c| !c.is_empty())
            .unwrap_or_else(|| first.into());
        fields.push(
            json!({"key": key, "label": label(key), "widget": {"kind": "color"}, "holds": "a colour as #rrggbb",
            "value": value, "showIf": {"field": 2, "equals": true}}),
        );
    }
    for key in ["display", "text", "hand"] {
        fields.push(
            json!({"key": key, "label": label(key), "widget": super::fonts::widget(Some(tr("look.font.own"))),
            "holds": "the name of a font, or empty for each overlay's own", "value": text(key)}),
        );
    }
    fields[5]["section"] = tr("look.section.fonts").into();
    if !changed_ones(config).is_empty() {
        fields.push(json!({"key": "everywhere", "label": tr("look.everywhere"), "widget": {"kind": "bool"}, "holds": "true/false",
            "tip": tr("look.everywhere.tip"), "value": false}));
    }
    let item: Obj = fields
        .iter()
        .map(|f| (f["key"].as_str().unwrap_or_default().to_owned(), f["value"].clone()))
        .collect();
    json!({"kind": kind, "title": tr("look.title"), "hint": tr("look.hint"), "new": item, "item": item, "fields": fields, "json": false})
}

/// Saves the form's values.
pub fn save_form(engine: &Rc<Engine>, item: &Obj) -> Result<Value, String> {
    let mut wanted = Obj::new();
    for (key, kind) in KEYS {
        let typed = item.get(key).cloned().unwrap_or_default();
        let value = match kind {
            Kind::List => def(key).parse(typed.as_str().unwrap_or_default())?,
            Kind::Color if item.get("colors") != Some(&Value::Bool(true)) => Value::Null,
            _ => typed,
        };
        wanted.insert(key.into(), value);
    }
    save(engine, &wanted, item.get("everywhere") == Some(&Value::Bool(true)))?;
    Ok(json!({"saved": "", "message": tr("look.saved")}))
}

/// `overlay_look`: reads the look, or changes it with `set` first. It also lists the fonts that come with Streamerz.
pub fn request(engine: &Rc<Engine>, req: &Value) -> Result<Value, String> {
    if let Some(set) = req["set"].as_object() {
        save(engine, set, req["everywhere"] == true)?;
    }
    let config = engine.config();
    let own = changed_ones(&config);
    let followers: Vec<Value> = followers(&config)
        .into_iter()
        .map(|(group, defs)| {
            let own = own
                .iter()
                .find(|(g, _)| *g == group)
                .map(|(_, names)| names.clone())
                .unwrap_or_default();
            let settings: Obj = defs.into_iter().map(|def| (def.name, def.look.into())).collect();
            json!({"overlay": group, "settings": settings, "own": own})
        })
        .collect();
    let fonts: Vec<Value> = super::fonts::ALL
        .iter()
        .filter(|font| !font.italic)
        .map(|font| json!({"name": font.name, "look": font.look, "weight": font.weight}))
        .collect();
    Ok(json!({"look": config.look, "followers": followers, "fonts": fonts}))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_doodles() -> Rc<Engine> {
        let engine = crate::engine::tests::engine(json!({"actions": []}));
        let package = crate::examples::package("theme-doodles").unwrap();
        engine.change(|config| {
            crate::package::install(config, &package).unwrap();
        });
        engine
    }

    #[test]
    fn overlays_follow_the_look_until_one_is_changed_there() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let engine = with_doodles();
            let shown = |name: &str| groups::values(&engine.config(), "Doodles")[name].clone();
            assert_eq!(shown("main"), "#f2674f");
            let set = json!({"set": {"main": "#334455", "name": "Ana", "display": "Bungee",
                "socials": [{"platform": "Kick", "handle": "@ana"}]}});
            let answer = request(&engine, &set).unwrap();
            assert_eq!(answer["followers"][0]["overlay"], "Doodles");
            assert_eq!(
                (shown("main"), shown("channel"), shown("display")),
                (json!("#334455"), json!("Ana"), json!("Bungee"))
            );
            assert_eq!(shown("socials")[0]["handle"], "@ana");
            // Saving the overlay's settings as they are shown (as its form does) keeps it following.
            let save = |change: Value| {
                engine.change(|config| {
                    let mut values = groups::values(config, "Doodles");
                    values.extend(change.as_object().unwrap().clone());
                    groups::set_values(config, "Doodles", values).unwrap();
                });
            };
            save(json!({"minutes": 9}));
            request(&engine, &json!({"set": {"main": "#667788"}})).unwrap();
            assert_eq!((shown("main"), shown("minutes")), (json!("#667788"), json!(9)));
            // One changed there is its own, even when it is the set's first colour.
            save(json!({"main": "#f2674f"}));
            let answer = request(&engine, &json!({"set": {"main": "#000000"}})).unwrap();
            assert_eq!(shown("main"), "#f2674f");
            assert_eq!(answer["followers"][0]["own"], json!(["main"]));
            // Until it is asked for everywhere, and empty is each overlay's own again.
            request(&engine, &json!({"set": {}, "everywhere": true})).unwrap();
            assert_eq!(shown("main"), "#000000");
            request(&engine, &json!({"set": {"main": null, "display": ""}})).unwrap();
            assert_eq!((shown("main"), shown("display")), (json!("#f2674f"), json!("DynaPuff")));
            assert!(request(&engine, &json!({"set": {"main": "red"}})).is_err());
            assert!(request(&engine, &json!({"set": {"colour": "#fff"}})).is_err());
        });
    }

    #[test]
    fn the_form_reads_back_what_it_shows() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let engine = with_doodles();
            let mut item = form(&engine.config(), "overlay:look".into())["item"]
                .as_object()
                .unwrap()
                .clone();
            save_form(&engine, &item).unwrap();
            assert!(engine.config().look.is_empty(), "nothing chosen is nothing kept");
            item.insert("socials".into(), "Twitch | @ana\nX | @ana_x".into());
            item.insert("colors".into(), true.into());
            item.insert("hand".into(), "Reenie Beanie".into());
            save_form(&engine, &item).unwrap();
            let config = engine.config();
            assert_eq!(config.look["socials"][1], json!({"platform": "X", "handle": "@ana_x"}));
            let again = form(&config, "overlay:look".into());
            assert_eq!(again["item"]["socials"], item["socials"]);
            assert_eq!(
                (&again["item"]["colors"], &again["item"]["hand"]),
                (&json!(true), &json!("Reenie Beanie"))
            );
        });
    }
}

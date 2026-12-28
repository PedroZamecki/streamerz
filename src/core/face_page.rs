//! The Face filters page: the add-on, the camera, what is on it and the gallery. `face.rs` does what it asks.

use super::face::{self, layer_name, local, look_name, own, state, Addon, COLOURED, GROUPS, LOOKS, PLACES};
use crate::{
    automation::schema::{F, W},
    engine::Engine,
    i18n::{lookup, tr, trf},
};
use serde_json::{json, Value};
use std::rc::Rc;

/// A text whose key is made of one of the names in `face.rs`.
fn word(kind: &str, name: &str) -> &'static str {
    lookup(&format!("face.{kind}.{name}")).unwrap_or_default()
}

fn button(id: &str, label: &'static str, icon: &str) -> Value {
    json!({"id": id, "label": tr(label), "icon": icon})
}

fn row(key: &str, label: &str, about: &str, buttons: Vec<Value>) -> Value {
    json!({"key": key, "label": label, "about": about, "control": {"type": "buttons", "buttons": buttons}})
}

/// The one row on the Add-ons page: it says what it is and leads here.
pub fn addon_row(engine: &Rc<Engine>) -> Value {
    let mut row = addon(engine);
    let mut open = button("open", "face.open", "arrow-right");
    open["go"] = "Faces".into();
    row["control"]["buttons"].as_array_mut().unwrap().push(open);
    row["label"] = tr("face.title").into();
    row
}

fn addon(engine: &Rc<Engine>) -> Value {
    let (known, installing) = state(|state| (state.addon, state.install == face::Install::Installing));
    let there = known == Addon::Ready || face::installed();
    let (health, text, about) = match known {
        _ if installing => ("busy", "addons.installing", "face.addon.about"),
        Addon::Ready => ("up", "addons.ready", "face.addon.about"),
        // Without OBS here it only waits for the next start.
        Addon::Restart if local(engine, "").is_err() => ("off", "addons.installed", "face.addon.waits"),
        Addon::Restart => ("attention", "addons.restart", "face.addon.restart"),
        _ if there => ("off", "addons.installed", "face.addon.about"),
        _ => ("unset", "addons.missing", "face.addon.about"),
    };
    let label = if there { "face.addon.again" } else { "addons.install" };
    let buttons = if engine.uses("obs") && !installing {
        vec![button("face:install", label, "download")]
    } else {
        vec![]
    };
    let mut row = row("face.addon", tr("face.addon"), tr(about), buttons);
    row["status"] = json!({"health": health, "text": tr(text)});
    row
}

/// How the camera does, in a sentence, and what helps. Only what was seen is said.
fn speed(cost: &Value) -> (String, Vec<Value>) {
    let check = button("measure", "face.speed.check", "gauge");
    if state(|state| state.checking) {
        return (tr("addons.checking").into(), vec![]);
    }
    let Some(fps) = cost["cameraFps"].as_u64() else {
        return (tr("face.speed.about").into(), vec![check]);
    };
    let number = |key: &str| cost[key].as_u64().unwrap_or(0);
    let (obs, behind) = (number("obsFps").max(1), number("ageMs"));
    let seconds = |ms: u64| crate::fmt::shown_decimal(ms as f64 / 1000., 1);
    let rate = |key: &'static str| trf(key, &[("rate", &fps.to_string())]);
    let mut buttons = vec![check];
    // A camera of 30 on an OBS of 60 is as it should be.
    let slow = fps * 10 < obs.min(30) * 9;
    let mut text = if fps == 0 {
        tr("face.speed.none").into()
    } else if number("late") * 20 > obs {
        // Every picture comes late then: the camera can't be judged.
        trf("face.speed.obs", &[("late", &number("late").to_string())])
    } else if slow {
        match cost["slowsInTheDark"].as_bool() {
            Some(true) => {
                buttons.push(button("keep_rate", "face.speed.keep", "sun"));
                rate("face.speed.dark")
            }
            Some(false) => rate("face.speed.slow"),
            None => rate("face.speed.unknown"),
        }
    } else {
        rate("face.speed.good")
    };
    if fps > 0 {
        let known = cost["ageKnown"] == true;
        if behind >= 150 {
            text += " ";
            text += &trf("face.speed.behind", &[("seconds", &seconds(behind))]);
        } else if number("caughtMs") >= 50 {
            text += " ";
            text += &trf("face.speed.caught", &[("seconds", &seconds(number("caughtMs")))]);
        } else if !known {
            text += " ";
            text += tr("face.speed.maybe");
        }
        if behind >= 150 || !known {
            buttons.push(button("catch_up", "face.speed.catch", "skip-forward"));
        }
    }
    (text, buttons)
}

/// The choices most people never need, in a word each.
fn advanced(engine: &Engine) -> Value {
    let key = state(|state| (state.connection.clone(), state.camera.clone()));
    let options = face::timing::options(engine, &key);
    let mut parts = vec![
        trf("face.more.delay", &[("ms", &options.max_delay_ms.to_string())]),
        trf("face.more.smoothing", &[("percent", &options.smoothing.to_string())]),
        face::timing::microphone(&options).map_or_else(
            || tr("face.more.no_mic").into(),
            |(name, _)| trf("face.more.mic", &[("mic", &name)]),
        ),
    ];
    if options.sway {
        parts.push(tr("face.more.sway").into());
    }
    if options.fix {
        parts.push(tr("face.more.fix").into());
    }
    let mut open = button("advanced", "face.adjust", "sliders-horizontal");
    open["form"] = "obs_face_camera".into();
    open["itemId"] = key.1.into();
    row("face.advanced", tr("face.more"), &parts.join(", "), vec![open])
}

fn advanced_form(engine: &Engine, camera: &str) -> Result<Value, String> {
    let key = state(|state| (state.connection.clone(), camera.to_owned()));
    let options = face::timing::options(engine, &key);
    let mics = state(|state| state.mics.clone());
    // An empty value reads as nothing chosen in a form.
    let own = if options.microphone.is_empty() {
        "automatic"
    } else {
        &options.microphone
    };
    let first = mics.first().map_or(tr("face.mic.none"), |mic| &mic.0);
    let mut choices = vec![
        json!({"id": "automatic", "label": trf("face.mic.automatic", &[("mic", first)])}),
        json!({"id": face::timing::OFF, "label": tr("face.mic.off")}),
    ];
    choices.extend(mics.iter().map(|(name, id)| json!({"id": id, "label": name})));
    if !choices.iter().any(|choice| choice["id"] == own) {
        choices.push(json!({"id": own, "label": tr("face.mic.gone")}));
    }
    let slider = |max: u64, suffix: &str| json!({"kind": "slider", "min": 0, "max": max, "step": 1, "suffix": suffix});
    let (delay, smoothing) = (options.max_delay_ms, options.smoothing);
    Ok(
        json!({"kind": "obs_face_camera", "itemId": camera, "title": camera, "okLabel": tr("face.apply"), "json": false,
        "item": {"id": camera, "maxDelayMs": delay, "smoothing": smoothing, "sway": options.sway, "microphone": own, "fixCamera": options.fix},
        "fields": [
            {"key": "maxDelayMs", "label": tr("face.limit"), "tip": tr("face.limit.about"), "value": delay, "widget": slider(200, " ms")},
            {"key": "smoothing", "label": tr("face.smoothing"), "tip": tr("face.smoothing.about"), "value": smoothing, "widget": slider(100, "%")},
            {"key": "sway", "label": tr("face.sway"), "tip": tr("face.sway.about"), "value": options.sway, "widget": {"kind": "bool"}},
            {"key": "microphone", "label": tr("face.mic"), "tip": tr("face.mic.about"), "value": own, "choices": choices, "strict": true},
            {"key": "fixCamera", "label": tr("face.fix"), "tip": tr("face.fix.hint"), "value": options.fix, "widget": {"kind": "bool"}},
        ]}),
    )
}

pub fn sections(engine: &Rc<Engine>) -> Vec<Value> {
    let connected = local(engine, "").ok();
    if let Some((_, id)) = &connected {
        // The page is open: what is in this OBS is looked up once.
        let look = state(|state| state.connection != *id && !std::mem::replace(&mut state.looking, true));
        if look {
            spawn(engine, "find");
        }
    }
    let (connection, addon_state, cameras, chosen, cost, trouble, looking, quality, supports_timing, on) =
        state(|state| {
            let on = state
                .on
                .get(&(state.connection.clone(), state.camera.clone()))
                .cloned()
                .unwrap_or_default();
            (
                state.connection.clone(),
                state.addon,
                state.cameras.clone(),
                state.camera.clone(),
                state.cost.clone(),
                state.trouble.clone(),
                state.looking,
                state.quality.clone(),
                state.supports_timing,
                on,
            )
        });
    let mut rows = Vec::new();
    if addon_state != Addon::Ready {
        rows.push(addon(engine));
    }
    // Lost, and tried again by itself: nothing to set up.
    let returning = connected.is_none().then(|| face::returning(engine)).flatten();
    if let Some(name) = returning {
        let about = trf("stream.obs_returning", &[("name", &name)]);
        rows.push(row("face.connect", tr("face.obs"), &about, vec![]));
    } else if connected.is_none() {
        let mut set_up = button("set_up", "studio.connect", "plug");
        set_up["go"] = "Stream Apps".into();
        rows.push(row("face.connect", tr("face.obs"), tr("face.connect"), vec![set_up]));
    } else if cameras.is_empty() {
        let about = if looking {
            tr("addons.checking")
        } else {
            tr("face.none")
        };
        rows.push(row(
            "face.find",
            tr("face.camera"),
            about,
            vec![button("find", "face.find", "refresh-cw")],
        ));
    } else {
        rows.push(
            json!({"key": "camera", "label": tr("face.camera.which"), "about": tr("face.camera.about"),
            "control": {"type": "select", "value": cameras.iter().position(|name| *name == chosen).unwrap_or(0),
                "options": cameras, "button": button("find", "face.find", "refresh-cw")}}),
        );
        rows.push(
            json!({"key": "faces", "label": tr("face.faces"), "about": tr("face.faces.about"),
            "control": {"type": "select", "value": on.faces.clamp(1, 3) - 1, "options": ["1", "2", "3"]}}),
        );
        // An add-on from before this doesn't say how it follows.
        if cost["rate"].is_null() || cost["quality"].is_string() {
            let picked = face::QUALITIES.iter().position(|one| *one == quality).unwrap_or(0);
            let mut about = word("quality.about", face::QUALITIES[picked]).to_owned();
            if let Some(ms) = cost["delayMs"].as_u64().filter(|_| !on.layers.is_empty()) {
                about += " ";
                let mic =
                    face::timing::microphone(&face::timing::options(engine, &(connection.clone(), chosen.clone())));
                about += &match mic.filter(|_| cost["mic"] == "on") {
                    _ if ms == 0 => tr("face.quality.live").to_owned(),
                    Some((mic, _)) => trf("face.quality.delay_both", &[("ms", &ms.to_string()), ("mic", &mic)]),
                    None => trf("face.quality.delay", &[("ms", &ms.to_string())]),
                };
                if let Some(percent) = exact(&cost) {
                    about += " ";
                    about += &trf("face.exact", &[("percent", &percent.to_string())]);
                }
            }
            let options: Vec<&str> = face::QUALITIES.iter().map(|one| word("quality", one)).collect();
            rows.push(json!({"key": "quality", "label": tr("face.quality"), "about": about,
                "control": {"type": "select", "value": picked, "options": options}}));
        }
        if addon_state == Addon::Ready {
            let (text, buttons) = if supports_timing {
                speed(&cost)
            } else {
                (tr("face.timing.update").to_owned(), vec![])
            };
            rows.push(row("face.speed", tr("face.speed"), &text, buttons));
            rows.push(row(
                "face.cost",
                tr("face.cost"),
                &cost_text(&cost, &on),
                vec![button("status", "face.measure", "gauge")],
            ));
            if supports_timing {
                rows.push(advanced(engine));
            }
        }
    }
    let ready = connected.is_some() && !chosen.is_empty() && addon_state == Addon::Ready;
    let mut out = vec![];
    if ready {
        out.push(json!({"mirror":{"camera":chosen,"connectionId":connection,
            "pick":face::try_on::pending(), "faces":on.faces, "layers":on.layers.iter().map(face::view).collect::<Vec<_>>()}}));
    } else {
        out.push(json!({"rows":[{"about":tr("face.privacy")}]}));
    }
    if !trouble.is_empty() {
        rows.insert(0, json!({"about": trouble}));
    }
    // With the preview up, the looks come right below it and the settings after them. Which camera it is
    // stays first when there is a choice, and so does what went wrong.
    let settings = if ready {
        let first = usize::from(cameras.len() > 1) + usize::from(!trouble.is_empty());
        let settings = rows.split_off(first);
        if !rows.is_empty() {
            out.push(json!({"rows": rows}));
        }
        settings
    } else {
        out.push(json!({"title": tr("face.try"), "icon": "camera", "rows": rows}));
        vec![]
    };

    if connected.is_some() && !cameras.is_empty() {
        let mut rows: Vec<Value> = on
            .layers
            .iter()
            .map(|layer| {
                let key = face::key_of(layer);
                let mut adjust = button("adjust", "face.adjust", "sliders-horizontal");
                adjust["form"] = "obs_face".into();
                adjust["itemId"] = key.into();
                row(
                    &format!("on.{key}"),
                    &layer_name(layer),
                    &summary(layer),
                    vec![adjust, button(&format!("take:{key}"), "face.take", "x")],
                )
            })
            .collect();
        if rows.is_empty() {
            if on.events > 0 {
                out.push(
                    json!({"title": tr("face.on"), "icon": "sparkles", "rows": [{"about": tr("face.on.waiting")}]}),
                );
            }
        } else {
            if rows.len() > 1 {
                rows.push(row("face.more", "", "", vec![button("off", "face.off", "trash-2")]));
            }
            out.push(json!({"title": tr("face.on"), "icon": "sparkles", "rows": rows}));
        }
    }

    let worn = |id: &str| on.layers.iter().any(|layer| face::key_of(layer) == id);
    let tile = |id: String, label: String, picture: String, editable: bool| {
        let on = worn(&id);
        let action = if ready {
            format!("try:{id}")
        } else {
            "face:install".to_owned()
        };
        let mut menu = vec![button(
            &action,
            if ready { "face.try" } else { "addons.install" },
            "camera",
        )];
        if ready && !on {
            menu.push(button(&format!("publish:{id}"), "face.try.use", "check"));
        }
        if on {
            menu.push(button(&format!("take:{id}"), "face.take", "x"));
            let mut adjust = button("adjust", "face.adjust", "sliders-horizontal");
            adjust["form"] = "obs_face".into();
            adjust["itemId"] = id.clone().into();
            menu.push(adjust);
        }
        if ready {
            if editable {
                menu.push(button(&format!("make:edit:{id}"), "btn.edit", "pencil"));
            }
            // The files of one imported in OBS stay there.
            if !id.starts_with("obs_") {
                menu.push(button(&format!("make:copy:{id}"), "face.make.copy", "copy"));
                menu.push(button(&format!("make:ask:{id}"), "face.make.ask_change", "sparkles"));
            }
        }
        if id.starts_with("own:") {
            let mut share = button("share", "face.make.share", "share-2");
            share["form"] = "obs_face_share".into();
            share["itemId"] = id.clone().into();
            menu.push(share);
            menu.push(button(&format!("folder:{id}"), "btn.open_folder", "folder-open"));
            menu.push(button(&format!("delete:{id}"), "btn.delete", "trash-2"));
        }
        json!({"id": action, "look": id, "label": label, "picture": picture, "on": on, "menu": menu})
    };
    let mine: Vec<Value> = own()
        .into_iter()
        .map(|name| {
            let design = face::design::path(&name).ok().flatten();
            let picture = face::thumbnail_for(&name, design.as_deref()).display().to_string();
            tile(format!("own:{name}"), name, picture, design.is_some())
        })
        .collect();
    if !mine.is_empty() {
        out.push(json!({"title": tr("face.group.own"), "tiles": mine}));
    }
    let gallery = state(|s| s.gallery.clone());
    let imported: Vec<Value> = gallery
        .iter()
        .filter(|look| look.id.starts_with("obs_"))
        .map(|look| tile(look.id.clone(), look_name(&look.id), look.preview.clone(), false))
        .collect();
    if !imported.is_empty() {
        out.push(json!({"title": tr("face.group.obs"), "tiles": imported}));
    }
    let gallery: Vec<_> = if gallery.is_empty() {
        LOOKS.iter().map(|l| (l.id, l.group)).collect()
    } else {
        gallery
            .iter()
            .filter(|look| !look.id.starts_with("obs_"))
            .map(|look| (look.id.as_str(), look.group.as_str()))
            .collect()
    };
    for group in GROUPS {
        let tiles: Vec<Value> = gallery
            .iter()
            .filter(|(_, kind)| kind == group)
            .map(|(id, _)| tile((*id).into(), look_name(id), format!("faces/{id}.webp"), false))
            .collect();
        if !tiles.is_empty() {
            out.push(json!({"title": word("group", group), "tiles": tiles}));
        }
    }
    if !settings.is_empty() {
        out.push(json!({"title": tr("face.camera"), "icon": "camera", "rows": settings}));
    }
    out
}

/// Beside the page's title, so it is there wherever the gallery was scrolled to.
pub fn buttons() -> Value {
    if state(|state| state.camera.is_empty() || state.addon != Addon::Ready) {
        return json!([]);
    }
    // One that was being made when the window closed is still there.
    let waiting = face::design::editor::waiting();
    let mut make = if waiting {
        button("make:resume", "face.make.resume", "pencil")
    } else {
        button("make:new", "face.make", "plus")
    };
    make["keepLabel"] = true.into();
    json!([make])
}

/// The page as plain data: what was found and what is on.
pub fn read() -> Value {
    state(|state| {
        let on: Vec<Value> = state
            .on
            .iter()
            .map(|((connection, camera), on)| {
                json!({"connectionId": connection, "camera": camera, "faces": on.faces.max(1),
                    "layers": on.layers.iter().map(face::view).collect::<Vec<_>>()})
            })
            .collect();
        json!({"cameras": state.cameras, "camera": state.camera, "on": on})
    })
}

/// Of a hundred camera pictures lately, how many were shown with the face found in them. Never rounded up to all.
fn exact(cost: &Value) -> Option<u64> {
    let (pictures, exact) = (cost["pictures"].as_u64()?, cost["exact"].as_u64()?);
    (pictures > 0).then(|| exact.min(pictures) * 100 / pictures)
}

fn cost_text(cost: &Value, on: &face::On) -> String {
    if cost["retrying"] == true {
        return tr("face.retry").into();
    }
    let rate = cost["rate"].as_u64().unwrap_or(0);
    if on.layers.is_empty() && on.events == 0 {
        return tr("face.cost.none").into();
    }
    let (Some(percent), true) = (face::percent(&cost["rate"], &cost["workerUs"]), rate > 0) else {
        return tr("face.cost.unknown").into();
    };
    trf(
        "face.cost.now",
        &[
            ("faces", &cost["faces"].as_u64().unwrap_or(0).to_string()),
            ("rate", &rate.to_string()),
            (
                "ms",
                &crate::fmt::shown_decimal(cost["workerUs"].as_f64().unwrap_or(0.) / 1000., 1),
            ),
            ("percent", &crate::fmt::shown_decimal(percent, 1)),
        ],
    )
}

/// What was changed on a layer, in words.
fn summary(layer: &Value) -> String {
    let shown = face::view(layer);
    let mut parts = Vec::new();
    for (key, label, unit) in [
        ("size", "face.size", "%"),
        ("x", "face.x", ""),
        ("y", "face.y", ""),
        ("angle", "face.angle", "°"),
        ("opacity", "face.opacity", "%"),
    ] {
        if let Some(value) = shown[key].as_i64() {
            parts.push(format!("{} {value}{unit}", tr(label)));
        }
    }
    if let Some(place) = shown["on"].as_str() {
        parts.push(word("place", place).into());
    }
    if let Some(color) = shown["color"].as_str() {
        parts.push(color.into());
    }
    parts.join(", ")
}

const FIELDS: &[F] = &[
    ("file", "face.file", W::Text),
    ("picture", "face.image", W::Text),
    ("on", "face.place", W::Text),
    ("size", "face.size", W::Int),
    ("x", "face.x", W::Int),
    ("y", "face.y", W::Int),
    ("angle", "face.angle", W::Int),
    ("opacity", "face.opacity", W::Int),
    ("recolor", "face.recolor", W::Bool),
    ("color", "face.color", W::Color),
    ("seconds", "face.seconds", W::Int),
];

/// How a camera is followed, for the shared form.
const CAMERA_FIELDS: &[F] = &[
    ("maxDelayMs", "face.limit", W::Int),
    ("smoothing", "face.smoothing", W::Int),
    ("sway", "face.sway", W::Bool),
    ("microphone", "face.mic", W::Text),
    ("fixCamera", "face.fix", W::Bool),
];

pub fn fields(kind: &str) -> &'static [F] {
    if kind == "obs_face_camera" {
        CAMERA_FIELDS
    } else {
        FIELDS
    }
}

pub fn form(engine: &Engine, kind: &str, key: &str) -> Result<Value, String> {
    if kind == "obs_face_camera" {
        return advanced_form(engine, key);
    }
    if kind == "obs_face_share" {
        let name = key.strip_prefix("own:").ok_or(tr("face.gone"))?;
        let file = super::overlays::home().join(format!("{name}.{}", crate::package::EXTENSION));
        return Ok(
            json!({"kind": kind, "itemId": key, "title": trf("overlays.export.title", &[("name", name)]),
            "hint": tr("face.make.share.about"), "okLabel": tr("btn.save"), "json": false,
            "item": {"id": key, "file": file.display().to_string()},
            "fields": [{"key": "file", "label": tr("overlays.export.file"), "value": file.display().to_string()}]}),
        );
    }
    let fresh = kind == "obs_face_picture";
    let layer = if fresh {
        json!({"file": "", "on": "forehead"})
    } else {
        state(|state| {
            let on = state.on.get(&(state.connection.clone(), state.camera.clone()))?;
            on.layers.iter().find(|layer| face::key_of(layer) == key).cloned()
        })
        .ok_or_else(|| tr("face.gone").to_owned())?
    };
    let shown = if fresh { layer.clone() } else { face::view(&layer) };
    let mut item = json!({"id": if fresh { "" } else { key }, "size": 100, "x": 0, "y": 0, "angle": 0, "opacity": 100,
        "seconds": 0, "recolor": shown["color"].is_string(), "color": shown["color"].as_str().unwrap_or("#ff4f8b"),
        "file": "", "picture": "", "on": "forehead"});
    for (key, ..) in FIELDS {
        if !shown[*key].is_null() {
            item[*key] = shown[*key].clone();
        }
    }
    let images = state(|state| state.images.clone());
    let picture = fresh || layer["file"].is_string() || layer["picture"].is_string();
    let id = key.strip_suffix('+').unwrap_or(key);
    let colours = picture || id.starts_with("own:") || COLOURED.contains(&id);
    // One for the whole picture has no place on a face.
    let whole = matches!(face::group_of(&layer), Some("colour" | "room"));
    let fields: Vec<(&F, String)> = FIELDS
        .iter()
        .map(|field| {
            let shown = match field.0 {
                "file" => fresh || layer["file"].is_string(),
                "picture" => (fresh && !images.is_empty()) || layer["picture"].is_string(),
                "on" => picture,
                "size" | "x" | "y" | "angle" => !whole,
                "recolor" | "color" => colours,
                "seconds" => fresh,
                _ => true,
            };
            (field, if shown { String::new() } else { "-".into() })
        })
        .collect();
    let title = if fresh {
        tr("face.own_picture").to_owned()
    } else {
        layer_name(&layer)
    };
    let numbers = item.clone();
    let mut form = super::stream::form_json(kind, &title, tr("face.apply"), &fields, item, vec![]);
    let recolor = FIELDS.iter().position(|field| field.0 == "recolor");
    for (field, (key, label, _)) in form["fields"].as_array_mut().unwrap().iter_mut().zip(FIELDS) {
        field["label"] = tr(label).into();
        // The shared form keeps a file box for thumbnails: this one says its own things.
        field.as_object_mut().unwrap().remove("placeholder");
        let slider = |min: i64, max: i64, suffix: &str| json!({"kind": "slider", "min": min, "max": max, "step": 1, "suffix": suffix});
        match *key {
            "file" => field["browse"] = "image".into(),
            "picture" => {
                let mut names = vec![json!({"id": "", "label": tr("face.image.none")})];
                names.extend(images.iter().map(|name| json!({"id": name, "label": name})));
                field["choices"] = names.into();
                field["strict"] = true.into();
            }
            "on" => {
                field["choices"] = PLACES
                    .iter()
                    .map(|place| json!({"id": place, "label": word("place", place)}))
                    .collect();
                field["strict"] = true.into();
            }
            "size" => field["widget"] = slider(10, 300, "%"),
            "x" | "y" => field["widget"] = slider(-200, 200, ""),
            "angle" => field["widget"] = slider(-180, 180, "°"),
            "opacity" => field["widget"] = slider(0, 100, "%"),
            "color" => field["showIf"] = json!({"field": recolor, "equals": true}),
            _ => {}
        }
        if field["widget"]["kind"] == "slider" {
            // A slider takes a number, where the shared form writes text.
            field["value"] = numbers[*key].clone();
        }
    }
    Ok(form)
}

/// The form was answered. What is wrong with it is said there, the rest goes on by itself.
pub fn save(engine: &Rc<Engine>, kind: &str, key: &str, item: &Value) -> Result<Value, String> {
    if kind == "obs_face_share" {
        let file = item["file"].as_str().unwrap_or_default().trim();
        if file.is_empty() {
            return Err(tr("overlays.export.no_file").into());
        }
        let path = crate::package::export_path(file);
        let bytes = face::design::pack(key.strip_prefix("own:").ok_or(tr("face.gone"))?)?;
        crate::fileio::write_atomic(&path, &bytes).map_err(|error| {
            let file = path.display().to_string();
            trf(
                "dialogs.export.cant_save",
                &[("file", &file), ("error", &error.to_string())],
            )
        })?;
        crate::say(trf("overlays.export.saved", &[("file", &path.display().to_string())]));
        return Ok(json!({"saved": key}));
    }
    if kind == "obs_face_camera" {
        let mut ask = json!({"op": "status"});
        for field in ["maxDelayMs", "smoothing", "sway", "microphone", "fixCamera"] {
            ask[field] = item[field].clone();
        }
        run(engine, ask);
        return Ok(json!({"accepted": true}));
    }
    let mut ask = item.clone();
    if ask["recolor"] != true {
        ask["color"] = Value::Null;
    }
    if kind == "obs_face" {
        let id = key.strip_suffix('+').unwrap_or(key);
        if !id.starts_with("picture:") {
            ask["look"] = id.into();
            ask["file"] = Value::Null;
            ask["picture"] = Value::Null;
        }
        ask["key"] = key.into();
        ask["seconds"] = Value::Null;
    } else if ask["file"].as_str().is_some_and(|file| !file.trim().is_empty()) {
        ask["picture"] = Value::Null;
    }
    face::layer(&ask)?;
    ask["op"] = "add".into();
    run(engine, ask);
    Ok(json!({"accepted": true}))
}

fn run(engine: &Rc<Engine>, mut request: Value) {
    let (connection, camera) = state(|state| (state.connection.clone(), state.camera.clone()));
    request["connectionId"] = connection.into();
    request["camera"] = camera.into();
    let engine = engine.clone();
    tokio::task::spawn_local(async move {
        if let Err(why) = face::request(&engine, &request).await {
            super::prompts::notice(tr("face.title").into(), why);
        }
        crate::host::changed();
    });
}

fn spawn(engine: &Rc<Engine>, op: &'static str) {
    let engine = engine.clone();
    tokio::task::spawn_local(async move {
        state(|state| state.looking = true);
        let found = face::look_around(&engine, "").await;
        state(|state| {
            state.looking = false;
            state.trouble = found.as_ref().err().cloned().unwrap_or_default();
        });
        let ready = state(|state| state.addon == Addon::Ready && !state.camera.is_empty());
        if found.is_ok() && ready {
            // What is on it already, put there before Streamerz started.
            let _ = face::request(&engine, &json!({"op": "status"})).await;
        } else if let (Err(why), "press") = (&found, op) {
            super::prompts::notice(tr("face.title").into(), why.clone());
        }
        crate::host::changed();
    });
}

pub fn set(engine: &Rc<Engine>, key: &str, value: &Value) -> Result<Value, String> {
    let at = value.as_u64().ok_or(tr("face.what"))?;
    match key {
        "camera" => {
            let name = state(|state| state.cameras.get(at as usize).cloned()).ok_or(tr("face.none"))?;
            state(|state| {
                state.camera = name;
                state.cost = Value::Null;
            });
            run(engine, json!({"op": "status"}));
        }
        "faces" if at < 3 => run(engine, json!({"op": "status", "faces": at + 1})),
        "quality" if at < 4 => run(engine, json!({"op": "status", "quality": face::QUALITIES[at as usize]})),
        _ => return Err(tr("face.what").into()),
    }
    Ok(json!({"accepted": true}))
}

pub fn act(engine: &Rc<Engine>, action: &str) -> Result<Value, String> {
    let (op, id) = action.split_once(':').unwrap_or((action, ""));
    match op {
        "face" if id == "install" => install(engine),
        "find" => spawn(engine, "press"),
        "status" | "off" | "measure" | "keep_rate" | "catch_up" => run(engine, json!({"op": op})),
        "take" => run(engine, json!({"op": "remove", "key": id})),
        "publish" => run(engine, json!({"op":"add","look":id})),
        "wear" => {
            if state(|state| state.addon == Addon::Missing) {
                install(engine);
                return Ok(json!({"accepted": true}));
            }
            let worn = state(|state| {
                let on = state.on.get(&(state.connection.clone(), state.camera.clone()));
                on.is_some_and(|on| on.layers.iter().any(|layer| face::key_of(layer) == id))
            });
            run(
                engine,
                if worn {
                    json!({"op": "remove", "key": id})
                } else {
                    json!({"op": "add", "look": id})
                },
            );
        }
        "folder" if id.starts_with("own:") => {
            crate::oauth::open_browser(&face::look_folder(id.trim_start_matches("own:"))?.display().to_string());
        }
        "ask" => {
            let look = if id.is_empty() {
                String::new()
            } else {
                face::find_look(id)?
            };
            let name = face::look_name(&look);
            let ask = match (look.is_empty(), look.starts_with("own:")) {
                (true, _) => tr("face.make.ask.new").to_owned(),
                (_, true) => trf("face.make.ask.change", &[("name", &name)]),
                _ => trf("face.make.ask.copy", &[("name", &name)]),
            };
            let steps = include_str!("../../assets/recipes/face-look.md");
            return super::ai_assistant::open_with_context(engine, &ask, json!({"look": look, "steps": steps}));
        }
        "delete" if id.starts_with("own:") => {
            let (engine, id) = (engine.clone(), id.to_owned());
            tokio::task::spawn_local(async move {
                let question = trf("face.delete_own", &[("name", id.trim_start_matches("own:"))]);
                if super::prompts::confirm(question, tr("dialogs.cancel"), tr("btn.delete")).await == Ok(true) {
                    if let Err(why) = face::request(&engine, &json!({"op": "delete_look", "look": id})).await {
                        super::prompts::notice(tr("face.title").into(), why);
                    }
                }
            });
        }
        _ => return Err(tr("face.what").into()),
    }
    Ok(json!({"accepted": true}))
}

/// Asks in the window, then puts the add-on in place. Nothing is downloaded before the yes.
pub fn install(engine: &Rc<Engine>) {
    if state(|state| state.install != face::Install::Idle) {
        return;
    }
    state(|state| state.install = face::Install::Asking);
    let engine = engine.clone();
    tokio::task::spawn_local(async move {
        let done = place().await;
        state(|state| state.install = face::Install::Idle);
        match done {
            Ok(true) => {
                state(|state| {
                    state.addon = Addon::Restart;
                    state.connection.clear();
                });
                super::prompts::notice(tr("face.title").into(), tr("face.installed").into());
            }
            Ok(false) => {}
            Err(why) => super::prompts::notice(tr("face.title").into(), why),
        }
        let _ = engine;
        crate::host::changed();
    });
}

async fn place() -> Result<bool, String> {
    use crate::obs_setup::module;
    let target = module::face_target()?;
    let (_, answer) = super::prompts::report_private(super::prompts::Report {
        title: tr("face.title").into(),
        text: tr("face.review").into(),
        groups: vec![json!({"title": tr("module.destination"),
            "rows": [{"label": target.display().to_string(), "health": "off"}]})],
        yes: tr("addons.install").into(),
        blocked: false,
    });
    if !answer.await.unwrap_or(false) {
        return Ok(false);
    }
    state(|state| state.install = face::Install::Installing);
    crate::host::changed();
    let package = crate::addons::face().await.map_err(|error| error.message())?;
    let plan = module::plan(Some(package)).map_err(tr)?;
    if plan.target != target {
        return Err(tr("module.changed").into());
    }
    if plan.needed() {
        plan.install()?;
    }
    Ok(true)
}

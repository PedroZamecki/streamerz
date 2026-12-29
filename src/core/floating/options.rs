//! Uses the same setting rows and saves as Chat options.
use super::*;
use crate::core::sections::{button, choice, row, section, switch};
pub(super) use streamerz_common::design::LOOKS;
/// The settings a window changes by itself, with its own tools.
pub(super) const LOOK_KEYS: [&str; 12] = [
    "look",
    "design",
    "textSize",
    "font",
    "foreground",
    "background",
    "opacity",
    "spacing",
    "timestamps",
    "badges",
    "avatars",
    "links",
];
/// What the tools in a window say.
const WORDS: [&str; 74] = [
    "all",
    "name",
    "message",
    "event",
    "reply",
    "time",
    "platform",
    "avatar",
    "badges",
    "emotes",
    "title",
    "row",
    "part",
    "look",
    "undo",
    "redo",
    "reset",
    "font",
    "mono",
    "size",
    "bold",
    "italic",
    "underline",
    "caps",
    "color",
    "back",
    "left",
    "centered",
    "right",
    "outline",
    "outline_color",
    "after",
    "none",
    "hide",
    "show",
    "earlier",
    "later",
    "pull",
    "arrange",
    "inline",
    "columns",
    "stacked",
    "name_width",
    "fill",
    "opacity",
    "gap",
    "links",
    "square",
    "aside",
    "frame",
    "no_frame",
    "retro_frame",
    "desk_frame",
    "border",
    "border_color",
    "corners",
    "pad_x",
    "pad_y",
    "fit",
    "auto",
    "person",
    "tools",
    "test",
    "flow",
    "look.default",
    "look.compact",
    "look.bubble",
    "look.columns",
    "look.stacked",
    "look.cards",
    "look.retro",
    "look.desk",
    "look.terminal",
    "look.outline",
];
pub(super) fn words() -> Value {
    let word = |key: &&str| Some(((*key).to_owned(), crate::i18n::lookup(&format!("style.{key}"))?.into()));
    WORDS.iter().filter_map(word).collect::<serde_json::Map<_, _>>().into()
}
pub(super) fn look_name(look: &str) -> &'static str {
    crate::i18n::lookup(&format!("style.look.{look}")).unwrap_or_default()
}
/// Everything a look can be made of, and how the window looks now: for whoever sets it without seeing the tools.
pub(super) fn all(s: &Settings) -> Value {
    use streamerz_common::design::{preset, Design, EVEN, MARKS, ORDER, PERSON};
    let looks = LOOKS.map(|look| json!({"id": look, "name": look_name(look), "design": preset(look)}));
    json!({
        "window": s.id, "look": s.look, "changed": s.design, "now": Design::of(&s.look, &s.design),
        "looks": looks,
        "settings": {"textSize": [10, 40], "opacity": [0, 100], "spacing": [0, 64], "seconds": [1, 300],
            "font": format!("a family from op fonts, {EVEN} or empty"), "foreground": "#rrggbb or empty", "background": "#rrggbb or empty",
            "timestamps": "bool", "badges": "bool", "avatars": "bool", "links": "bool"},
        "design": {
            "arrange": ["line", "columns", "stacked"], "nameWidth": [10, 80], "order": ORDER, "hang": "bool", "tight": "bool",
            "time, name, message, event, reply": {"hide": "bool", "font": "as above", "size": [6, 96], "bold": "bool", "italic": "bool",
                "underline": "bool", "caps": "bool", "color": format!("#rrggbb, {PERSON} or empty"), "back": format!("#rrggbb, {PERSON} or empty"),
                "align": ["left", "center", "right"], "outline": [0, 6], "outlineColor": "color", "after": MARKS},
            "platform, avatar, badges, emotes": {"hide": "bool", "size": [8, 160], "square": "avatar only", "aside": "avatar only"},
            "row": {"fill": "color", "border": [0, 12], "borderColor": "color", "round": [0, 48], "padX": [0, 64], "padY": [0, 64],
                "gap": [0, 64], "fit": "bool", "align": ["left", "center", "right"], "frame": ["none", "retro", "desk"]},
            "title": {"back": "color"}
        },
        "test": {"platforms": crate::engine::PLATFORMS, "roles": trial::ROLES, "kinds": trial::kinds()}
    })
}
pub(super) const MASKS: [i64; 16] = [3, 10, 9, 11, 2, 8, 1, 0, 4, 5, 6, 7, 12, 13, 14, 15];

/// The screens a window can go on, with the system's pick (empty) first and the one it wants kept.
pub(super) fn screens(e: &Engine, s: &Settings) -> Vec<String> {
    let mut screens = vec![String::new()];
    for live in e.floating.borrow().values() {
        for name in live.info["screens"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            if !screens.iter().any(|had| had == name) {
                screens.push(name.to_owned());
            }
        }
    }
    if !screens.contains(&s.screen) {
        screens.push(s.screen.clone());
    }
    screens
}
pub fn sections(e: &Engine) -> Vec<Value> {
    let s = settings(e);
    let value = json!(s);
    let option = |key: &str, about: &str| {
        let control = if let Some(b) = value[key].as_bool() {
            switch(b)
        } else {
            json!({"type":"text","value":value[key].as_str().map(str::to_owned).unwrap_or_else(||value[key].to_string()),"commit":true})
        };
        row(key, label(key), about, control)
    };
    let mut main = vec![option("enabled", tr("floating.games"))];
    if s.enabled {
        main.push(option("locked", tr("floating.pass")));
        if cfg!(windows) {
            main.push(option("excludeCapture", tr("floating.capture")))
        }
        main.push(row(
            "keyCode",
            tr("floating.keyCode"),
            "",
            json!({
                "type":"shortcut", "shortcut":crate::hotkeys::shortcut::trigger(s.key_code, s.modifier_mask)
            }),
        ));
    }
    let mut groups = vec![section(tr("floating.window"), "app-window", main)];
    if !s.enabled {
        return groups;
    }
    let mut names = screens(e, &s);
    let selected = names.iter().position(|name| name == &s.screen).unwrap_or(0);
    names[0] = tr("floating.auto").into();
    let about = if cfg!(windows) {
        String::new()
    } else if std::env::var_os("WAYLAND_DISPLAY").is_some()
        && e.floating
            .borrow()
            .get(CHAT)
            .is_some_and(|l| l.info["backend"] == "x11")
    {
        format!("{} {}", tr("floating.linux"), tr("floating.gnome"))
    } else {
        tr("floating.linux").to_string()
    };
    let mut place = vec![
        row("screen", tr("floating.screen"), &about, choice(selected, names)),
        row(
            "center",
            tr("floating.position"),
            tr("floating.drag"),
            button("center", tr("floating.center"), "crosshair"),
        ),
    ];
    for key in ["width", "height"] {
        place.push(option(key, ""))
    }
    groups.push(section(tr("floating.place"), "crosshair", place));
    let looks = LOOKS.map(|k| look_name(k).to_owned());
    let mut style = vec![
        row(
            "restyle",
            tr("windows.look_here"),
            tr("floating.in_place"),
            button("restyle", tr("floating.open_tools"), "palette"),
        ),
        row(
            "test",
            tr("style.test"),
            tr("trial.about"),
            button("test", tr("trial.send"), "message-square-plus"),
        ),
        row(
            "look",
            tr("floating.look"),
            "",
            choice(LOOKS.iter().position(|k| *k == s.look).unwrap_or(0), looks.into()),
        ),
    ];
    for key in [
        "opacity",
        "textSize",
        "seconds",
        "newestFirst",
        "timestamps",
        "badges",
        "avatars",
        "links",
    ] {
        style.push(option(key, ""))
    }
    groups.push(section(tr("floating.style"), "sliders-horizontal", style));
    let mut filters = vec![];
    for platform in crate::engine::PLATFORMS {
        filters.push(row(
            platform,
            crate::engine::platform_name(platform),
            "",
            switch(value[platform] == true),
        ));
    }
    for key in ["events", "hideCommands", "hideBots"] {
        filters.push(option(key, ""))
    }
    filters.push(option("hidden", tr("floating.commas")));
    groups.push(section(tr("floating.messages"), "message-square", filters));
    groups
}
pub fn set(e: &Rc<Engine>, key: &str, value: &Value) -> Result<Value, String> {
    let index = value.as_u64().map_or(usize::MAX, |n| n as usize);
    let bad = || problem(key, tr("windows.choice"));
    if key == "keyCode" && value.is_object() {
        // One settings change, so an intermediate combination is never registered.
        update(
            e,
            &json!({"keyCode":value["keyCode"],"modifierMask":value["modifierMask"]}),
        )?;
        return Ok(json!({"accepted":true}));
    }
    let v = match key {
        "screen" => screens(e, &settings(e)).get(index).ok_or_else(bad)?.clone().into(),
        "keyCode" if index == 0 => 0.into(),
        "keyCode" => crate::hotkeys::keys().get(index - 1).ok_or_else(bad)?.code.into(),
        "modifierMask" => (*MASKS.get(index).ok_or_else(bad)?).into(),
        "look" => (*LOOKS.get(index).ok_or_else(bad)?).into(),
        "width" | "height" | "seconds" | "opacity" | "textSize" => value
            .as_str()
            .and_then(|t| t.trim().parse::<u32>().ok())
            .ok_or_else(|| trf("forms.whole_number", &[("label", label(key))]))?
            .into(),
        _ => value.clone(),
    };
    update(e, &json!({(key):v}))?;
    Ok(json!({"accepted":true}))
}
fn label(key: &str) -> &'static str {
    match key {
        "enabled" => tr("floating.enabled"),
        "locked" => tr("floating.locked"),
        "excludeCapture" => tr("floating.excludeCapture"),
        "width" => tr("floating.width"),
        "height" => tr("floating.height"),
        "opacity" => tr("floating.opacity"),
        "textSize" => tr("floating.textSize"),
        "seconds" => tr("floating.seconds"),
        "newestFirst" => tr("floating.newestFirst"),
        "timestamps" => tr("floating.timestamps"),
        "badges" => tr("floating.badges"),
        "avatars" => tr("floating.avatars"),
        "links" => tr("floating.links"),
        "events" => tr("floating.events"),
        "hideCommands" => tr("floating.hideCommands"),
        "hideBots" => tr("floating.hideBots"),
        "hidden" => tr("floating.hidden"),
        _ => unreachable!(),
    }
}

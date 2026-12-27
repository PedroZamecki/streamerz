//! Uses the same setting rows and saves as Chat options.
use super::*;
use crate::core::sections::{button, choice, row, section, switch};
pub(super) const LOOKS: [&str; 3] = ["default", "compact", "bubble"];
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
        let mut keys = vec![tr("floating.off").to_owned()];
        keys.extend(crate::hotkeys::keys().iter().map(|k| k.name.clone()));
        let index = crate::hotkeys::keys()
            .iter()
            .position(|k| k.code == s.key_code)
            .map_or(0, |n| n + 1);
        main.push(row("keyCode", tr("floating.keyCode"), "", choice(index, keys)));
        if index > 0 {
            let labels = MASKS.map(|mask| crate::hotkeys::label(s.key_code, mask));
            main.push(row(
                "modifierMask",
                tr("floating.modifierMask"),
                "",
                choice(
                    MASKS.iter().position(|m| *m == s.modifier_mask).unwrap_or(0),
                    labels.into(),
                ),
            ));
        }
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
    let looks = LOOKS.map(|k| label(k).to_owned());
    let mut style = vec![row(
        "look",
        tr("floating.look"),
        "",
        choice(LOOKS.iter().position(|k| *k == s.look).unwrap_or(0), looks.into()),
    )];
    for key in [
        "opacity",
        "textSize",
        "seconds",
        "newestFirst",
        "timestamps",
        "badges",
        "avatars",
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
        "default" => tr("floating.default"),
        "compact" => tr("floating.compact"),
        "bubble" => tr("floating.bubble"),
        "opacity" => tr("floating.opacity"),
        "textSize" => tr("floating.textSize"),
        "seconds" => tr("floating.seconds"),
        "newestFirst" => tr("floating.newestFirst"),
        "timestamps" => tr("floating.timestamps"),
        "badges" => tr("floating.badges"),
        "avatars" => tr("floating.avatars"),
        "events" => tr("floating.events"),
        "hideCommands" => tr("floating.hideCommands"),
        "hideBots" => tr("floating.hideBots"),
        "hidden" => tr("floating.hidden"),
        _ => unreachable!(),
    }
}

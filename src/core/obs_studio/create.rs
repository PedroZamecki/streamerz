//! Creation uses the inspected scene. No program or preview switch is needed.
use super::*;

pub(super) fn choices(c: &crate::Config, local: bool) -> Vec<Value> {
    let mut out = vec![];
    let name = json!({"key":"name","label":tr("studio.new_name"),"value":"","widget":{"kind":"text"}});
    let mut add = |kind: &str, icon: &str, label: &'static str, fields: Vec<Value>| {
        out.push(json!({"kind":kind,"icon":icon,"label":tr(label),"fields":fields}));
    };
    add("scene", "layers", "studio.new_scene", vec![name.clone()]);
    if local {
        for (kind, icon, key) in [
            ("image", "image", "studio.new_image"),
            ("video", "video", "studio.new_video"),
            ("html", "code", "studio.new_html"),
        ] {
            let mut fields = vec![
                name.clone(),
                json!({"key":"path","label":tr("studio.new_file"),"value":"","widget":{"kind":"text"},"browse":kind}),
            ];
            if kind == "video" {
                fields.push(json!({"key":"loop","label":tr("studio.new_loop"),"value":true,"widget":{"kind":"bool"}}));
            }
            add(kind, icon, key, fields);
        }
        let pages: Vec<_> = crate::overlays::list(c)
            .into_iter()
            .map(|(g, f)| json!({"group":g,"file":f,"label":format!("{g} / {f}")}))
            .collect();
        if !pages.is_empty() {
            add(
                "overlay",
                "layers",
                "studio.new_overlay",
                vec![
                    name.clone(),
                    json!({"key":"page","label":tr("studio.overlay"),"value":0,
                "widget":{"kind":"pick","options":pages.iter().map(|p|&p["label"]).collect::<Vec<_>>()}}),
                ],
            );
            out.last_mut().unwrap()["pages"] = pages.into();
        }
    }
    let mut add = |kind: &str, icon: &str, label: &'static str, key: &str, widget: &str, default: &str| {
        out.push(json!({"kind":kind,"icon":icon,"label":tr(label),"fields":[name,
            {"key":key,"label":tr(label),"value":default,"widget":{"kind":widget}}]}));
    };
    add("web", "globe", "studio.new_web", "url", "text", "https://");
    add("text", "type", "studio.new_text", "text", "text", "");
    add("color", "palette", "studio.new_color", "color", "color", "#202024");
    out
}

pub(super) fn name(v: &Value) -> Result<&str, String> {
    v["name"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.len() <= 256 && !s.chars().any(char::is_control))
        .ok_or_else(|| tr("studio.name_required").into())
}

pub(super) fn input(s: &Snap, v: &Value) -> Result<(&'static str, Value), String> {
    let scene = s.inspected.as_ref().ok_or(tr("studio.changed"))?;
    if v["kind"] == "existing" {
        if s.canvas_uuid.is_some() {
            let uuid = v["sourceId"]
                .as_str()
                .and_then(|id| s.shared_sources.get(id))
                .ok_or(tr("studio.changed"))?;
            return Ok((
                "CreateSceneItem",
                json!({"sceneName":scene,"sourceUuid":uuid,"sceneItemEnabled":true}),
            ));
        }
        let (source, _) = s
            .inputs
            .iter()
            .find(|(n, k)| {
                !k.is_empty()
                    && v["sourceId"] == oid("i", &[n])
                    && super::super::obs_layout::category(k, "", false) != "audio"
            })
            .ok_or(tr("studio.changed"))?;
        return Ok((
            "CreateSceneItem",
            json!({"sceneName":scene,"sourceName":source,"sceneItemEnabled":true}),
        ));
    }
    let name = name(v)?;
    if s.inputs.iter().any(|(n, _)| n == name) || s.scenes.iter().any(|n| n == name) {
        return Err(tr("studio.name_taken").into());
    }
    let size = s.base.ok_or(tr("studio.no_size"))?;
    let invalid = tr("studio.invalid_source");
    let path = || {
        v["path"]
            .as_str()
            .filter(|p| std::path::Path::new(p).is_absolute() && std::path::Path::new(p).is_file())
            .ok_or(invalid)
    };
    let (kind, settings) = match v["kind"].as_str().unwrap_or_default() {
        "image" => ("image_source", json!({"file":path()?})),
        "video" => (
            "ffmpeg_source",
            json!({"is_local_file":true,"local_file":path()?,"looping":v["loop"]!=false}),
        ),
        "html" => (
            "browser_source",
            json!({"is_local_file":true,"local_file":path()?,"width":size.width,"height":size.height}),
        ),
        "web" => {
            let url = v["url"]
                .as_str()
                .map(str::trim)
                .filter(|u| {
                    u.strip_prefix("https://")
                        .or_else(|| u.strip_prefix("http://"))
                        .is_some_and(|r| !r.is_empty() && !r.starts_with('/') && !r.contains(char::is_whitespace))
                })
                .ok_or(invalid)?;
            (
                "browser_source",
                json!({"url":url,"width":size.width,"height":size.height}),
            )
        }
        "overlay" => ("browser_source", v["obsOverlay"].clone()),
        "text" => (
            "text_ft2_source_v2",
            json!({"text":v["text"].as_str().filter(|s|!s.trim().is_empty()).ok_or(invalid)?}),
        ),
        "color" => {
            let hex = v["color"].as_str().unwrap_or("").trim_start_matches('#');
            if hex.len() != 6 {
                return Err(invalid.into());
            }
            let rgb = u32::from_str_radix(hex, 16).map_err(|_| invalid)?;
            (
                "color_source_v3",
                json!({"color":(rgb.swap_bytes()>>8)|0xff000000,"width":size.width,"height":size.height}),
            )
        }
        _ => return Err(invalid.into()),
    };
    Ok((
        "CreateInput",
        json!({"sceneName":scene,"inputName":name,"inputKind":kind,"inputSettings":settings,"sceneItemEnabled":true}),
    ))
}

// Only built-in visual effects. No paths or arbitrary plugin settings from a client.
const PRESETS: [(&str, &str, &str, f64); 4] = [
    ("mono", "studio.mono", "saturation", -1.0),
    ("vivid", "studio.vivid", "saturation", 0.35),
    ("contrast", "studio.contrast", "contrast", 0.15),
    ("bright", "studio.bright", "brightness", 0.08),
];

pub(super) fn presets() -> Vec<Value> {
    PRESETS
        .iter()
        .map(|(id, key, _, _)| json!({"id":id,"label":tr(key)}))
        .collect()
}

pub(super) fn filter(item: &Value, value: &Value) -> Result<Value, String> {
    let source = item["name"]
        .as_str()
        .filter(|_| item["category"] != "audio")
        .ok_or(tr("studio.changed"))?;
    let name = name(value)?;
    if item["filters"]
        .as_array()
        .is_some_and(|fs| fs.iter().any(|f| f["name"] == name))
    {
        return Err(tr("studio.name_taken").into());
    }
    let (_, _, prop, amount) = PRESETS
        .iter()
        .find(|(id, ..)| value["preset"] == *id)
        .ok_or_else(|| crate::i18n::trf("studio.bad_value", &[("name", "preset")]))?;
    Ok(
        json!({"sourceName":source,"filterName":name,"filterKind":"color_filter_v2",
        "filterSettings":{(*prop):amount}}),
    )
}

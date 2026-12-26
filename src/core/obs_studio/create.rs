//! Creation uses the inspected scene. No program or preview switch is needed.
use super::*;

pub(super) fn choices(c: &crate::Config, local: bool) -> Vec<Value> {
    let mut out = vec![];
    let name = json!({"key":"name","label":tr("studio.new_name"),"value":"","widget":{"kind":"text"}});
    let mut add = |kind: &str, icon: &str, label: &'static str, fields: Vec<Value>| {
        out.push(json!({"kind":kind,"icon":icon,"label":tr(label),"fields":fields}));
    };
    add("scene", "plus", "studio.new_scene", vec![name.clone()]);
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
            .flat_map(|(g, f)| {
                let mut pages = vec![json!({"group":g,"file":f,"label":format!("{g} / {f}")})];
                for style in styles(c, &g) {
                    pages.push(json!({"group":g,"file":f,"style":style,"label":format!("{g} / {f} ({style})")}));
                }
                pages
            })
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

// Only offer declared style choices that the private preview can forward.
fn styles(c: &crate::Config, group: &str) -> Vec<String> {
    crate::groups::meta(c, group)
        .variables
        .into_iter()
        .find(|v| v.name == "style" && v.kind == crate::groups::Kind::Choice)
        .map(|v| {
            v.options
                .into_iter()
                .filter(|s| render::safe_choice(s))
                .take(32)
                .collect()
        })
        .unwrap_or_default()
}

pub(super) fn overlay(c: &crate::Config, g: &str, f: &str, v: &Value) -> Result<Value, String> {
    let mut settings = crate::overlays::obs_source(c, g, f).1;
    if let Some(style) = v["style"].as_str() {
        if !styles(c, g).iter().any(|s| s == style) {
            return Err(tr("studio.choose_style").into());
        }
        settings["url"] = format!(
            "{}&style={style}",
            settings["url"].as_str().ok_or(tr("studio.invalid_source"))?
        )
        .into();
    }
    Ok(settings)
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
    let (kind, settings) = settings(v, size)?;
    Ok((
        "CreateInput",
        json!({"sceneName":scene,"inputName":name,"inputKind":kind,"inputSettings":settings,"sceneItemEnabled":true}),
    ))
}

fn settings(v: &Value, size: masks::Size) -> Result<(&'static str, Value), String> {
    let invalid = tr("studio.invalid_source");
    let path = || {
        v["path"]
            .as_str()
            .filter(|p| std::path::Path::new(p).is_absolute() && std::path::Path::new(p).is_file())
            .ok_or(tr("studio.choose_file"))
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
                .ok_or(tr("windows.no_url"))?;
            (
                "browser_source",
                json!({"url":url,"width":size.width,"height":size.height}),
            )
        }
        "overlay" => ("browser_source", v["obsOverlay"].clone()),
        "text" => (
            "text_ft2_source_v2",
            json!({"text":v["text"].as_str().filter(|s|!s.trim().is_empty()).ok_or(tr("studio.enter_text"))?}),
        ),
        "color" => {
            let hex = v["color"].as_str().unwrap_or("").trim_start_matches('#');
            if hex.len() != 6 {
                return Err(tr("windows.color_format").into());
            }
            let rgb = u32::from_str_radix(hex, 16).map_err(|_| tr("windows.color_format"))?;
            (
                "color_source_v3",
                json!({"color":(rgb.swap_bytes()>>8)|0xff000000,"width":size.width,"height":size.height}),
            )
        }
        _ => return Err(invalid.into()),
    };
    Ok((kind, settings))
}

fn supported(item: &Value) -> Option<&'static str> {
    let kind = item["kind"].as_str()?;
    match item["category"].as_str()? {
        "image" if kind == "image_source" => Some("image"),
        "media" if kind == "ffmpeg_source" => Some("video"),
        "browser" if kind == "browser_source" => Some("web"),
        "text" => Some("text"),
        "color" => Some("color"),
        _ => None,
    }
}

pub(super) fn editable(item: &Value) -> bool {
    supported(item).is_some()
}

/// Patch only fields shown in the source editor. A shared input keeps its
/// dimensions, custom CSS, font, and all other properties owned by OBS.
pub(super) fn edit(item: &Value, v: &Value) -> Result<Value, String> {
    let kind = supported(item).ok_or(tr("studio.invalid_source"))?;
    if v["kind"] != kind && !(kind == "web" && v["kind"] == "html") {
        return Err(tr("studio.invalid_source").into());
    }
    let (_, mut patch) = settings(v, masks::Size { width: 1, height: 1 })?;
    if let Some(obj) = patch.as_object_mut() {
        obj.remove("width");
        obj.remove("height");
    }
    if kind == "text" {
        patch["from_file"] = false.into();
        patch["read_from_file"] = false.into();
    }
    if v["kind"] == "web" {
        patch["is_local_file"] = false.into();
    }
    Ok(json!({"inputName":item["name"],"inputSettings":patch,"overlay":true}))
}

/// Only the local window can prefill a source form. Text, file paths and
/// private browser addresses never travel in a studio model or an MCP reply.
pub(super) async fn properties(engine: &Rc<Engine>, req: &Value) -> Result<Value, String> {
    let conn = scope(engine, req)?;
    let (name, mut kind) = SNAP
        .with_borrow(|all| {
            let root = all.get(&conn)?;
            if root.stale || req["revision"] != root.revision {
                return None;
            }
            let target = target_canvas(root, req["canvasId"].as_str()?).ok()?;
            let scene = target.inspected.as_deref()?;
            if req["sceneId"] != oid("s", &[scene]) {
                return None;
            }
            let (_, item) = find_layer(&target.layout["items"], scene, req["itemId"].as_str()?)?;
            Some((item["name"].as_str()?.to_owned(), supported(item)?))
        })
        .ok_or(tr("studio.changed"))?;
    let port = connected(engine, &conn)?;
    let data = ask(port.as_ref(), &conn, "GetInputSettings", json!({"inputName":name}))
        .await
        .map_err(|_| tr("studio.failed"))?;
    let s = &data["inputSettings"];
    if kind == "web" && s["is_local_file"] == true {
        kind = "html"
    }
    let local = connections(engine).iter().any(|c| c.id == conn && c.local);
    let options = choices(&engine.config(), local);
    let option = options
        .iter()
        .find(|o| o["kind"] == kind)
        .ok_or(tr("studio.invalid_source"))?;
    let mut fields = option["fields"].as_array().cloned().unwrap_or_default();
    fields.retain(|f| f["key"] != "name");
    for field in &mut fields {
        let v = match field["key"].as_str().unwrap_or_default() {
            "loop" => json!(s["looping"] == true),
            "color" => {
                let c = s["color"].as_u64().unwrap_or(0xffd1d1d1) as u32;
                json!(format!("#{:06x}", c.swap_bytes() >> 8))
            }
            "path" if kind == "image" => s["file"].clone(),
            "path" => s["local_file"].clone(),
            "text" => s["text"].clone(),
            "url" => s["url"].clone(),
            _ => Value::Null,
        };
        if !v.is_null() {
            field["value"] = v;
        }
    }
    let mut value = req.clone();
    value.as_object_mut().unwrap().retain(|k, _| {
        matches!(
            k.as_str(),
            "connectionId" | "generation" | "revision" | "canvasId" | "sceneId"
        )
    });
    value["fields"] = fields.into();
    value["kind"] = kind.into();
    value["operation"] = "layer.edit".into();
    Ok(json!({"properties":{"studio":true,"id":"local.create","label":name,"itemId":req["itemId"],"value":value}}))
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

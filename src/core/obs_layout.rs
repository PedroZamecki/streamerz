//! What OBS shows, read without a single pixel: the canvas, the scenes and every item of one with its
//! place, size, rotation, crop and filters, each source sorted into a kind (camera, game capture,
//! overlay...). An assistant lays an overlay out against it, and `stage` draws the scene from it
//! alone: a silhouette for a camera, test patterns for captures and the real Streamerz overlays.
//!
//! Private by construction: the settings of a capture, a camera, a media or an image source are never
//! asked for (window titles, device names and file paths live there), a source of a kind not known
//! here counts as private, another site's browser source keeps only its host, and no picture is ever
//! asked of OBS. Nothing runs until a tool asks; the requests go over the OBS connection already open.

use crate::ports::ObsPort;
use futures_util::future::{join, join_all};
use serde_json::{json, Map, Value};
use std::cell::RefCell;
use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;

/// How deep scenes in scenes and groups are followed.
const DEPTH: usize = 4;

/// OBS requests that give a picture of what OBS shows. None is sent by Streamerz for an assistant.
pub fn is_screenshot(request_type: &str) -> bool {
    ["GetSourceScreenshot", "SaveSourceScreenshot"]
        .iter()
        .any(|kind| kind.eq_ignore_ascii_case(request_type.trim()))
}

/// Whether running sub-action `code` with `item` for an assistant could give it a picture of what OBS
/// or Meld Studio shows: their screenshot sub-actions, and any raw request (OBS, Streamlabs, or a raw
/// sub-action wrapping one) that names a source screenshot.
pub fn shows_a_picture(code: u64, item: &serde_json::Map<String, Value>) -> bool {
    const SCREENSHOTS: [u64; 3] = [48, 41010, 41017];
    SCREENSHOTS.contains(&code)
        || Value::Object(item.clone())
            .to_string()
            .to_ascii_lowercase()
            .contains("sourcescreenshot")
        || (code == 802
            && item
                .values()
                .any(|v| v.as_u64().is_some_and(|c| SCREENSHOTS.contains(&c))))
}

/// Whether running action `id` for an assistant could give it a picture of what OBS or Meld Studio
/// shows: any of its steps (nested ones included) or of the actions it runs takes a screenshot.
pub fn action_shows_a_picture(actions: &[crate::model::Action], id: &str) -> bool {
    fn step(obj: &Map<String, Value>, next: &mut Vec<String>) -> bool {
        if let Some(code) = obj.get("type").and_then(Value::as_u64) {
            if shows_a_picture(code, obj) {
                return true;
            }
            if code == 4 {
                if let Some(id) = obj.get("actionId").and_then(Value::as_str) {
                    next.push(id.to_owned());
                }
            }
        }
        obj.values().any(|value| inner(value, next))
    }
    fn inner(value: &Value, next: &mut Vec<String>) -> bool {
        match value {
            Value::Object(obj) => step(obj, next),
            Value::Array(items) => items.iter().any(|item| inner(item, next)),
            _ => false,
        }
    }
    let mut next = vec![id.to_owned()];
    let mut seen = std::collections::HashSet::new();
    while let Some(id) = next.pop() {
        if !seen.insert(id.clone()) {
            continue;
        }
        let Some(action) = actions.iter().find(|a| a.id == id) else {
            continue;
        };
        if action.sub_actions.iter().any(|obj| step(obj, &mut next)) {
            return true;
        }
    }
    false
}

/// A source kind without its version (`text_gdiplus_v3` is `text_gdiplus`).
fn unversioned(kind: &str) -> &str {
    match kind.rsplit_once("_v") {
        Some((base, version)) if !version.is_empty() && version.bytes().all(|b| b.is_ascii_digit()) => base,
        _ => kind,
    }
}

/// The kind of a source, from its OBS kind. A kind not listed is `other`, and private.
pub fn category(kind: &str, source_type: &str, is_group: bool) -> &'static str {
    if is_group {
        return "group";
    }
    if source_type == "OBS_SOURCE_TYPE_SCENE" {
        return "scene";
    }
    match unversioned(kind) {
        "dshow_input"
        | "v4l2_input"
        | "av_capture_input"
        | "macos-avcapture"
        | "macos-avcapture-fast"
        | "pipewire-camera-source"
        | "droidcam_obs" => "camera",
        "game_capture" | "vkcapture-source" | "spout_capture" | "syphon-input" => "game",
        "monitor_capture"
        | "display_capture"
        | "xshm_input"
        | "pipewire-desktop-capture-source"
        | "pipewire-screen-capture-source"
        | "screen_capture" => "screen",
        "window_capture" | "xcomposite_input" | "pipewire-window-capture-source" => "window",
        "ffmpeg_source" | "vlc_source" | "streamerz_film" => "media",
        "image_source" | "slideshow" => "image",
        "text_gdiplus" | "text_ft2_source" | "text_pango_source" => "text",
        "browser_source" => "browser",
        "color_source" => "color",
        "wasapi_input_capture"
        | "wasapi_output_capture"
        | "wasapi_process_output_capture"
        | "pulse_input_capture"
        | "pulse_output_capture"
        | "alsa_input_capture"
        | "coreaudio_input_capture"
        | "coreaudio_output_capture"
        | "jack_output_capture"
        | "sck_audio_capture"
        | "oss_input_capture" => "audio",
        _ => "other",
    }
}

/// Whether what a source of this kind shows is the streamer's own (a person, a desktop, a file): it
/// is drawn as a placeholder and its settings are never read.
pub fn private(category: &str) -> bool {
    matches!(
        category,
        "camera" | "game" | "screen" | "window" | "media" | "image" | "other"
    )
}

fn num(v: &Value) -> f64 {
    v.as_f64().filter(|n| n.is_finite()).unwrap_or(0.0)
}

/// Rounded to a hundredth, for the answer and the stage page.
fn round(n: f64) -> f64 {
    (n * 100.0).round() / 100.0
}

/// Where an item is on its scene, from its transform as obs-websocket gives it: the frame (its box
/// before rotation, with the point it turns around), the four corners after rotation, and where the
/// cropped source sits in the frame (bounds can fit it inside a bigger box).
pub(super) fn geometry(t: &Value) -> Value {
    let (source_w, source_h) = (num(&t["sourceWidth"]), num(&t["sourceHeight"]));
    let (left, right) = (num(&t["cropLeft"]), num(&t["cropRight"]));
    let (top, bottom) = (num(&t["cropTop"]), num(&t["cropBottom"]));
    let crop_w = (source_w - left - right).max(0.0);
    let crop_h = (source_h - top - bottom).max(0.0);
    let (scale_x, scale_y) = (num(&t["scaleX"]), num(&t["scaleY"]));
    let bounds = t["boundsType"].as_str().unwrap_or("OBS_BOUNDS_NONE");
    let (frame_w, frame_h, content) = if bounds == "OBS_BOUNDS_NONE" {
        let (w, h) = (crop_w * scale_x.abs(), crop_h * scale_y.abs());
        (w, h, (0.0, 0.0, w, h))
    } else {
        let (w, h) = (num(&t["boundsWidth"]), num(&t["boundsHeight"]));
        let fit = |s: f64| (crop_w * s, crop_h * s);
        let (inner_w, inner_h) = if crop_w <= 0.0 || crop_h <= 0.0 {
            (w, h)
        } else {
            let (sx, sy) = (w / crop_w, h / crop_h);
            match bounds {
                "OBS_BOUNDS_SCALE_INNER" => fit(sx.min(sy)),
                "OBS_BOUNDS_SCALE_OUTER" => fit(sx.max(sy)),
                "OBS_BOUNDS_SCALE_TO_WIDTH" => fit(sx),
                "OBS_BOUNDS_SCALE_TO_HEIGHT" => fit(sy),
                "OBS_BOUNDS_MAX_ONLY" => fit(sx.min(sy).min(1.0)),
                _ => (w, h),
            }
        };
        let align = t["boundsAlignment"].as_u64().unwrap_or(0);
        let place = |room: f64, size: f64, first: u64, last: u64| {
            if align & first != 0 {
                0.0
            } else if align & last != 0 {
                room - size
            } else {
                (room - size) / 2.0
            }
        };
        let x = place(w, inner_w, 1, 2);
        let y = place(h, inner_h, 4, 8);
        (w, h, (x, y, inner_w, inner_h))
    };
    let align = t["alignment"].as_u64().unwrap_or(5);
    let anchor = |size: f64, first: u64, last: u64| {
        if align & first != 0 {
            0.0
        } else if align & last != 0 {
            size
        } else {
            size / 2.0
        }
    };
    let (origin_x, origin_y) = (anchor(frame_w, 1, 2), anchor(frame_h, 4, 8));
    let (pos_x, pos_y) = (num(&t["positionX"]), num(&t["positionY"]));
    let rotation = num(&t["rotation"]);
    let (sin, cos) = rotation.to_radians().sin_cos();
    let corner = |x: f64, y: f64| {
        let (dx, dy) = (x - origin_x, y - origin_y);
        json!([round(pos_x + dx * cos - dy * sin), round(pos_y + dx * sin + dy * cos)])
    };
    json!({
        "frame": {"x": round(pos_x - origin_x), "y": round(pos_y - origin_y), "width": round(frame_w),
            "height": round(frame_h), "originX": round(origin_x), "originY": round(origin_y),
            "rotation": round(rotation), "flipX": scale_x < 0.0, "flipY": scale_y < 0.0,
            "cropToBounds": t["cropToBounds"] == true && bounds != "OBS_BOUNDS_NONE"},
        "content": {"x": round(content.0), "y": round(content.1), "width": round(content.2), "height": round(content.3)},
        "crop": {"left": left, "top": top, "right": right, "bottom": bottom},
        "corners": [corner(0.0, 0.0), corner(frame_w, 0.0), corner(frame_w, frame_h), corner(0.0, frame_h)],
    })
}

/// What tells that a browser source shows one of this install's overlays: the overlay server's port,
/// the install's overlay key and the overlays it has.
#[derive(Clone, Debug, Default)]
pub struct Ours {
    pub port: u16,
    key: String,
    groups: Vec<String>,
}

impl Ours {
    pub fn of(c: &crate::Config) -> Self {
        let mut groups: Vec<String> = crate::overlays::list(c).into_iter().map(|(g, _)| g).collect();
        groups.dedup();
        Self {
            port: c.http.port,
            key: c.overlay_key.clone(),
            groups,
        }
    }

    /// The overlay a page saved to disk ("Save as page") is, from the token Streamerz wrote into it:
    /// only this install's key makes it.
    fn saved_page(&self, path: &str) -> Option<String> {
        use std::io::Read;
        if self.key.is_empty() || path.is_empty() {
            return None;
        }
        let mut head = Vec::new();
        std::fs::File::open(path)
            .ok()?
            .take(256 << 10)
            .read_to_end(&mut head)
            .ok()?;
        let text = String::from_utf8_lossy(&head);
        let string_after = |key: &str| {
            let at = text.find(key)? + key.len() - 1;
            serde_json::Deserializer::from_str(&text[at..])
                .into_iter::<String>()
                .next()?
                .ok()
        };
        let group = string_after("\"group\":\"")?;
        let token = string_after("\"token\":\"")?;
        (token == crate::overlays::token_with(&self.key, &group) && self.groups.contains(&group)).then_some(group)
    }
}

/// A port alone: an overlay is known by its address on that port (tests).
impl From<u16> for Ours {
    fn from(port: u16) -> Self {
        Self {
            port,
            ..Self::default()
        }
    }
}

/// The Streamerz overlay a browser source's address shows, if it is one.
pub(crate) fn overlay_of(url: &str, ours: &Ours) -> Option<String> {
    browser_target(url, None, ours)["overlay"]["name"]
        .as_str()
        .map(str::to_owned)
}

/// The overlay and the file of it that a browser source's address shows.
pub(crate) fn overlay_page(url: &str, ours: &Ours) -> Option<(String, String)> {
    let shown = &browser_target(url, None, ours)["overlay"];
    Some((shown["name"].as_str()?.to_owned(), shown["file"].as_str()?.to_owned()))
}

/// A browser source's address, cut to what is safe to show: a Streamerz overlay (its name, file and
/// path), or only the host of anything else (widget addresses of other services carry their token in
/// the path). An overlay is known by its `streamerz` mark wherever it is served from; an address
/// without one (made before marks, or copied by hand) on the overlay server's port, or on this
/// computer for an overlay it has; and a page saved to disk (`local_file`) by the token inside it.
fn browser_target(url: &str, local_file: Option<&str>, ours: &Ours) -> Value {
    if let Some(path) = local_file {
        return match ours.saved_page(path) {
            Some(group) => json!({"overlay": {"name": group, "file": "", "page": ""}, "host": "local file"}),
            None => json!({"host": "local file"}),
        };
    }
    let (scheme, rest) = url.split_once("://").unwrap_or(("", url));
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, path) = rest.split_at(end);
    let authority = authority.rsplit_once('@').map_or(authority, |(_, a)| a);
    let (host, port) = match authority.rsplit_once(':') {
        Some((host, port)) if !host.ends_with(']') || authority.starts_with('[') => (host, port.parse::<u16>().ok()),
        _ => (authority, None),
    };
    let https = scheme.eq_ignore_ascii_case("https");
    let port = port.unwrap_or(if https { 443 } else { 80 });
    if scheme.eq_ignore_ascii_case("http") || https {
        let page = path.split('#').next().unwrap_or_default();
        let (file_path, query) = page.split_once('?').unwrap_or((page, ""));
        if let Some(rest) = file_path.strip_prefix("/overlays/") {
            let (group, file) = rest.split_once('/').unwrap_or((rest, ""));
            let group = crate::commands::url_decode(group);
            let marked = !ours.key.is_empty()
                && query
                    .split('&')
                    .filter_map(|kv| kv.strip_prefix("streamerz="))
                    .any(|mark| mark == crate::overlays::obs_mark(&ours.key, &group));
            let host_lower = host.to_ascii_lowercase();
            let here = matches!(host_lower.as_str(), "127.0.0.1" | "localhost" | "[::1]" | "::1");
            let known = !https
                && here
                && !query.split('&').any(|kv| kv.split('=').next() == Some("streamerz"))
                && (ours.groups.contains(&group) || (ours.key.is_empty() && port == ours.port));
            if !group.is_empty() && group != crate::overlays::BUILT_IN && file != "-/controls" && (marked || known) {
                return json!({"overlay": {"name": group, "file": crate::commands::url_decode(file), "page": page}});
            }
        }
    }
    json!({"host": host.to_ascii_lowercase()})
}

/// An OBS colour (`0xAABBGGRR`) as CSS.
pub(super) fn css_colour(abgr: u64) -> String {
    let byte = |shift: u32| (abgr >> shift) & 0xff;
    format!("#{:02x}{:02x}{:02x}{:02x}", byte(0), byte(8), byte(16), byte(24))
}

fn blend(mode: &Value) -> &'static str {
    match mode.as_str().unwrap_or_default() {
        "OBS_BLEND_ADDITIVE" => "plus-lighter",
        "OBS_BLEND_SUBTRACT" => "difference",
        "OBS_BLEND_SCREEN" => "screen",
        "OBS_BLEND_MULTIPLY" => "multiply",
        "OBS_BLEND_LIGHTEN" => "lighten",
        "OBS_BLEND_DARKEN" => "darken",
        _ => "normal",
    }
}

type Items<'a> = Pin<Box<dyn Future<Output = Result<Vec<Value>, String>> + 'a>>;

/// Reads one layout: the requests it may send, and the few settings it may read.
struct Reader<'a> {
    obs: &'a dyn ObsPort,
    connection: Option<&'a str>,
    filters: bool,
    ours: Ours,
    settings: RefCell<HashMap<String, Value>>,
    /// The canvas (OBS 31+) whose scenes are read; None for the main one. Inputs are shared by every
    /// canvas, so only requests that name a scene carry it.
    canvas: Option<String>,
}

impl<'a> Reader<'a> {
    async fn ask(&self, kind: &str, data: Value) -> Result<Value, String> {
        debug_assert!(!is_screenshot(kind));
        self.obs.send_request(self.connection, kind, data).await
    }

    /// A request that names a scene: on another canvas, tried there first, then on the main one (a
    /// main scene nested in a vertical one).
    async fn ask_scene(&self, kind: &str, mut data: Value) -> Result<Value, String> {
        if let Some(canvas) = &self.canvas {
            data["canvasUuid"] = canvas.clone().into();
            let got = self.ask(kind, data.clone()).await;
            if got.is_ok() {
                return got;
            }
            data.as_object_mut().map(|d| d.remove("canvasUuid"));
        }
        self.ask(kind, data).await
    }

    /// The settings of a browser or colour source: never of any other kind.
    async fn settings(&self, name: &str, category: &str) -> Value {
        debug_assert!(matches!(category, "browser" | "color"));
        if let Some(known) = self.settings.borrow().get(name).cloned() {
            return known;
        }
        let got = self
            .ask("GetInputSettings", json!({"inputName": name}))
            .await
            .map(|v| v["inputSettings"].clone())
            .unwrap_or_default();
        self.settings.borrow_mut().insert(name.to_owned(), got.clone());
        got
    }

    /// The items of a scene (or a group), bottom first as OBS draws them. All are asked about at once: it
    /// is one message to OBS, not one each.
    fn items<'s>(&'s self, scene: String, group: bool, path: Vec<String>) -> Items<'s>
    where
        'a: 's,
    {
        Box::pin(async move {
            let kind = if group {
                "GetGroupSceneItemList"
            } else {
                "GetSceneItemList"
            };
            let got = self.ask_scene(kind, json!({"sceneName": scene})).await?;
            let mut list: Vec<Value> = got["sceneItems"].as_array().cloned().unwrap_or_default();
            list.sort_by_key(|item| item["sceneItemIndex"].as_i64().unwrap_or(0));
            Ok(join_all(list.iter().map(|raw| self.item(raw, &path))).await)
        })
    }

    async fn item(&self, raw: &Value, path: &[String]) -> Value {
        let name = raw["sourceName"].as_str().unwrap_or_default().to_owned();
        let kind = raw["inputKind"].as_str().unwrap_or_default();
        let is_group = raw["isGroup"] == true;
        let mut category = category(kind, raw["sourceType"].as_str().unwrap_or_default(), is_group);
        let t = &raw["sceneItemTransform"];
        let mut item = Map::new();
        item.insert("id".into(), raw["sceneItemId"].clone());
        item.insert("name".into(), name.clone().into());
        item.insert("kind".into(), if kind.is_empty() { category } else { kind }.into());
        item.insert("visible".into(), (raw["sceneItemEnabled"] != false).into());
        item.insert("locked".into(), (raw["sceneItemLocked"] == true).into());
        if category != "audio" {
            item.insert("blend".into(), blend(&raw["sceneItemBlendMode"]).into());
            item.insert("sourceWidth".into(), num(&t["sourceWidth"]).into());
            item.insert("sourceHeight".into(), num(&t["sourceHeight"]).into());
            item.insert("transform".into(), t.clone());
            if let Value::Object(place) = geometry(t) {
                item.extend(place);
            }
        }
        match category {
            "browser" => {
                let settings = self.settings(&name, category).await;
                let target = browser_target(
                    settings["url"].as_str().unwrap_or_default(),
                    (settings["is_local_file"] == true).then(|| settings["local_file"].as_str().unwrap_or_default()),
                    &self.ours,
                );
                if target.get("overlay").is_some() {
                    category = "overlay";
                }
                if let Value::Object(target) = target {
                    item.extend(target);
                }
            }
            "color" => {
                let settings = self.settings(&name, category).await;
                item.insert(
                    "color".into(),
                    css_colour(settings["color"].as_u64().unwrap_or(0xffd1_d1d1)).into(),
                );
            }
            "scene" | "group" if path.len() < DEPTH && !path.contains(&name) => {
                let mut deeper = path.to_vec();
                deeper.push(name.clone());
                let inner = self.items(name.clone(), is_group, deeper).await.unwrap_or_default();
                item.insert("items".into(), inner.into());
            }
            _ => {}
        }
        item.insert("category".into(), category.into());
        item.insert("private".into(), private(category).into());
        if self.filters && category != "audio" {
            let data = json!({"sourceName": name});
            let list = if matches!(category, "scene" | "group") {
                self.ask_scene("GetSourceFilterList", data).await
            } else {
                self.ask("GetSourceFilterList", data).await
            };
            let list = list
                .map(|v| v["filters"].as_array().cloned().unwrap_or_default())
                .unwrap_or_default();
            let filters: Vec<Value> = list
                .iter()
                .map(|f| json!({"name": f["filterName"], "kind": f["filterKind"], "enabled": f["filterEnabled"] != false}))
                .collect();
            item.insert("filters".into(), filters.into());
        }
        Value::Object(item)
    }
}

/// Counts every item of a layout by kind, groups and inner scenes included.
fn count(items: &[Value], counts: &mut Map<String, Value>) {
    for item in items {
        let category = item["category"].as_str().unwrap_or("other");
        let seen = counts.get(category).and_then(Value::as_u64).unwrap_or(0);
        counts.insert(category.into(), (seen + 1).into());
        if let Some(inner) = item["items"].as_array() {
            count(inner, counts);
        }
    }
}

/// The layout of one scene (`scene`, default the program scene) on the connection given (None: the
/// first connected). `filters` (default true) lists each item's filters. `canvasUuid` reads a scene of
/// another canvas, whose size comes in `canvasVideoSettings` (as `GetCanvasList` gives it).
pub async fn read(
    obs: &dyn ObsPort,
    connection: Option<&str>,
    ask: &Value,
    ours: impl Into<Ours>,
) -> Result<Value, String> {
    let canvas = ask["canvasUuid"].as_str().filter(|c| !c.is_empty()).map(str::to_owned);
    let reader = Reader {
        obs,
        connection,
        filters: ask["filters"] != false,
        ours: ours.into(),
        settings: RefCell::default(),
        canvas: canvas.clone(),
    };
    let (video, list) = match &canvas {
        Some(uuid) => (
            ask["canvasVideoSettings"].clone(),
            reader.ask("GetSceneList", json!({"canvasUuid": uuid})).await?,
        ),
        None => {
            let (video, list) = join(
                reader.ask("GetVideoSettings", json!({})),
                reader.ask("GetSceneList", json!({})),
            )
            .await;
            (video?, list?)
        }
    };
    let uuids: Map<String, Value> = list["scenes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| Some((s["sceneName"].as_str()?.to_owned(), s["sceneUuid"].as_str()?.into())))
        .collect();
    let mut scenes: Vec<(i64, String)> = list["scenes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| {
            Some((
                s["sceneIndex"].as_i64().unwrap_or(0),
                s["sceneName"].as_str()?.to_owned(),
            ))
        })
        .collect();
    // OBS lists the bottom scene first; its window shows the last one at the top.
    scenes.sort_by_key(|s| std::cmp::Reverse(s.0));
    let scenes: Vec<String> = scenes.into_iter().map(|s| s.1).collect();
    let program = list["currentProgramSceneName"].as_str().unwrap_or_default().to_owned();
    let wanted = ask["scene"].as_str().map(str::trim).filter(|s| !s.is_empty());
    let scene = wanted.map_or_else(|| program.clone(), str::to_owned);
    if !scenes.contains(&scene) {
        return Err(format!(
            "OBS has no scene named {scene}; its scenes are {}",
            scenes.join(", ")
        ));
    }
    let items = reader.items(scene.clone(), false, vec![scene.clone()]).await?;
    let mut counts = Map::new();
    count(&items, &mut counts);
    let width = video["baseWidth"].as_u64().unwrap_or(1920);
    let height = video["baseHeight"].as_u64().unwrap_or(1080);
    Ok(json!({
        "canvas": {"width": width, "height": height},
        "output": {"width": video["outputWidth"], "height": video["outputHeight"]},
        "fps": round(num(&video["fpsNumerator"]) / num(&video["fpsDenominator"]).max(1.0)),
        "programScene": program,
        "previewScene": list["currentPreviewSceneName"],
        "scenes": scenes, "sceneUuids":uuids,
        "scene": scene,
        "items": items,
        "counts": counts,
        "privacy": "No picture is taken from OBS. Capture, camera, media and image settings are never read; sources of other kinds count as private; other browser sources show only their host.",
    }))
}

/// The OBS connection asked for (`connectionId`), once it is connected.
fn port(engine: &Rc<crate::engine::Engine>, req: &Value) -> Result<(Rc<dyn ObsPort>, Option<String>), String> {
    let connection = req["connectionId"]
        .as_str()
        .filter(|c| !c.is_empty())
        .map(str::to_owned);
    match engine.obs() {
        Some(port) if port.is_connected(connection.as_deref()) => Ok((port, connection)),
        _ => Err("OBS is not connected".into()),
    }
}

/// `StreamerzObsLayout`: the layout of a scene.
pub async fn request(engine: &Rc<crate::engine::Engine>, req: &Value) -> Result<Value, String> {
    let (obs, connection) = port(engine, req)?;
    let ours = Ours::of(&engine.config());
    read(obs.as_ref(), connection.as_deref(), req, ours).await
}

/// Text for the stage page.
fn esc(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// What a placeholder says it stands for.
fn what(item: &Value) -> String {
    match item["category"].as_str().unwrap_or_default() {
        "camera" => "Camera".into(),
        "game" => "Game capture".into(),
        "screen" => "Screen capture".into(),
        "window" => "Window capture".into(),
        "media" => "Media".into(),
        "image" => "Image".into(),
        "text" => "Text".into(),
        "browser" => format!("Browser: {}", item["host"].as_str().unwrap_or_default()),
        _ => "Private source".into(),
    }
}

const SILHOUETTE: &str = r##"<svg viewBox="0 0 100 100" preserveAspectRatio="xMidYMax meet"><circle cx="50" cy="40" r="17" fill="#a3a7ae"/><path d="M14 100C14 72 31 62 50 62S86 72 86 100Z" fill="#a3a7ae"/></svg>"##;

/// How a capture's test pattern looks: `busy` (colour bars over a checker, like a game), `dark` or
/// `bright` (the worst case for light or dark text).
fn pattern_css(pattern: &str) -> &'static str {
    match pattern {
        "dark" => "background:#121317 repeating-linear-gradient(0deg,#1c1d22 0 2px,transparent 2px 48px),repeating-linear-gradient(90deg,#1c1d22 0 2px,transparent 2px 48px)",
        "bright" => "background:#f4f4f5 repeating-linear-gradient(0deg,#dcdce0 0 2px,transparent 2px 48px),repeating-linear-gradient(90deg,#dcdce0 0 2px,transparent 2px 48px)",
        _ => "background:linear-gradient(90deg,#c0c0c0 0 14.28%,#c0c000 0 28.57%,#00c0c0 0 42.85%,#00c000 0 57.14%,#c000c0 0 71.42%,#c00000 0 85.71%,#0000c0 0) top/100% 62% no-repeat,repeating-conic-gradient(#e4e4e7 0 25%,#27272a 0 50%) 0 0/64px 64px",
    }
}

fn fmt(n: f64) -> String {
    let n = round(n);
    if n.fract() == 0.0 {
        format!("{}", n as i64)
    } else {
        format!("{n}")
    }
}

struct Stage<'a> {
    base: &'a str,
    pattern: &'a str,
    outline: bool,
}

impl Stage<'_> {
    fn draw(&self, items: &[Value], out: &mut String) {
        for item in items {
            let category = item["category"].as_str().unwrap_or("other");
            if item["visible"] == false || category == "audio" {
                continue;
            }
            let f = &item["frame"];
            let c = &item["content"];
            let (w, h) = (num(&f["width"]), num(&f["height"]));
            out.push_str(&format!(
                r#"<div class="i{}" style="left:{}px;top:{}px;width:{}px;height:{}px;transform-origin:{}px {}px;transform:rotate({}deg);mix-blend-mode:{}{}">"#,
                if self.outline { " o" } else { "" },
                fmt(num(&f["x"])),
                fmt(num(&f["y"])),
                fmt(w),
                fmt(h),
                fmt(num(&f["originX"])),
                fmt(num(&f["originY"])),
                fmt(num(&f["rotation"])),
                item["blend"].as_str().unwrap_or("normal"),
                if f["cropToBounds"] == true { ";overflow:hidden" } else { "" },
            ));
            let flip = |on: bool| if on { "-1" } else { "1" };
            out.push_str(&format!(
                r#"<div class="c" style="left:{}px;top:{}px;width:{}px;height:{}px;transform:scale({},{})">"#,
                fmt(num(&c["x"])),
                fmt(num(&c["y"])),
                fmt(num(&c["width"])),
                fmt(num(&c["height"])),
                flip(f["flipX"] == true),
                flip(f["flipY"] == true),
            ));
            self.fill(item, category, out);
            out.push_str("</div>");
            let label = match category {
                "overlay" | "scene" | "group" | "color" => None,
                "text" => Some(format!("Text: {}", esc(item["name"].as_str().unwrap_or_default()))),
                _ => Some(format!(
                    "{}<br><small>{} {}x{}</small>",
                    esc(item["name"].as_str().unwrap_or_default()),
                    esc(&what(item)),
                    fmt(num(&item["sourceWidth"])),
                    fmt(num(&item["sourceHeight"]))
                )),
            };
            if let Some(label) = label {
                let size = (w.min(h) / 9.0).clamp(12.0, 36.0);
                out.push_str(&format!(
                    r#"<div class="l{}" style="font-size:{}px">{label}</div>"#,
                    // On a camera the label is at the top, clear of the face.
                    if category == "camera" { " top" } else { "" },
                    fmt(size)
                ));
            }
            if self.outline {
                out.push_str(&format!(
                    r#"<div class="t">{}</div>"#,
                    esc(item["name"].as_str().unwrap_or_default())
                ));
            }
            out.push_str("</div>");
        }
    }

    /// The inside of an item's content box.
    fn fill(&self, item: &Value, category: &str, out: &mut String) {
        match category {
            "overlay" | "scene" | "group" => {
                // The source at its own size, cropped and scaled into the content box.
                let crop = &item["crop"];
                let (sw, sh) = (num(&item["sourceWidth"]), num(&item["sourceHeight"]));
                let crop_w = (sw - num(&crop["left"]) - num(&crop["right"])).max(1.0);
                let crop_h = (sh - num(&crop["top"]) - num(&crop["bottom"])).max(1.0);
                let c = &item["content"];
                out.push_str(&format!(
                    r#"<div class="n" style="width:{}px;height:{}px;transform:scale({},{}) translate({}px,{}px)">"#,
                    fmt(sw),
                    fmt(sh),
                    num(&c["width"]) / crop_w,
                    num(&c["height"]) / crop_h,
                    fmt(-num(&crop["left"])),
                    fmt(-num(&crop["top"])),
                ));
                if category == "overlay" {
                    let page = item["overlay"]["page"].as_str().unwrap_or_default();
                    out.push_str(&format!(
                        r#"<iframe src="{}{}" width="{}" height="{}" scrolling="no"></iframe>"#,
                        esc(self.base),
                        esc(page),
                        fmt(sw),
                        fmt(sh)
                    ));
                } else if let Some(inner) = item["items"].as_array() {
                    self.draw(inner, out);
                }
                out.push_str("</div>");
            }
            "camera" => out.push_str(&format!(r#"<div class="f cam">{SILHOUETTE}</div>"#)),
            "media" | "image" => out.push_str(r#"<div class="f hatch"></div>"#),
            "text" => out.push_str(r#"<div class="f text"></div>"#),
            "browser" => out.push_str(r#"<div class="f web"></div>"#),
            "color" => out.push_str(&format!(
                r#"<div class="f" style="background:{}"></div>"#,
                esc(item["color"].as_str().unwrap_or("#d1d1d1ff"))
            )),
            _ => out.push_str(&format!(
                r#"<div class="f" style="{}"><i class="x"></i><i class="y"></i></div>"#,
                pattern_css(self.pattern)
            )),
        }
    }
}

/// A page that draws a layout from `read` at the canvas size: placeholders for what OBS shows, the
/// real overlays (served at `base`) in their place. `outline` draws every item's box and name on top.
pub fn stage_page(layout: &Value, base: &str, pattern: &str, outline: bool) -> String {
    let width = layout["canvas"]["width"].as_u64().unwrap_or(1920);
    let height = layout["canvas"]["height"].as_u64().unwrap_or(1080);
    let mut body = String::new();
    Stage { base, pattern, outline }.draw(layout["items"].as_array().map_or(&[][..], Vec::as_slice), &mut body);
    format!(
        r#"<!doctype html><html><head><meta charset="utf-8"><style>
*{{margin:0;padding:0;box-sizing:border-box}}
html,body{{width:{width}px;height:{height}px;overflow:hidden;background:#000}}
.i,.c,.n,.f,.l,.t,.x,.y{{position:absolute}}
.c{{overflow:hidden}}.n{{left:0;top:0;transform-origin:0 0}}.f{{inset:0}}
iframe{{border:0;background:transparent;display:block}}
.cam{{background:#5f636b;display:flex;align-items:flex-end;justify-content:center}}.cam svg{{width:100%;height:88%}}
.hatch{{background:repeating-linear-gradient(45deg,#3a3d44 0 12px,#2c2f35 12px 24px)}}
.text{{background:rgba(250,250,250,.85);border-radius:6px}}
.web{{background:rgba(36,38,43,.5);outline:2px dashed rgba(255,255,255,.35);outline-offset:-2px}}
.x{{left:50%;top:0;bottom:0;width:2px;background:#fff;opacity:.6}}.y{{top:50%;left:0;right:0;height:2px;background:#fff;opacity:.6}}
.l{{left:50%;top:50%;transform:translate(-50%,-50%);font-family:system-ui,sans-serif;font-weight:600;line-height:1.25;color:#fff;background:rgba(0,0,0,.6);padding:.3em .7em;border-radius:.4em;text-align:center;white-space:nowrap;max-width:96%;overflow:hidden;text-overflow:ellipsis}}
.l.top{{top:6%;transform:translateX(-50%)}}
.l small{{font-weight:400;opacity:.8}}
.o{{outline:2px solid #22d3ee;outline-offset:-1px}}
.t{{left:0;top:0;font:600 13px system-ui,sans-serif;color:#000;background:#22d3ee;padding:1px 4px;white-space:nowrap}}
</style></head><body>{body}</body></html>"#
    )
}

/// The overlays a layout shows, each once.
pub fn overlays_in(items: &[Value], out: &mut Vec<String>) {
    for item in items.iter().filter(|item| item["visible"] != false) {
        if let Some(name) = item["overlay"]["name"].as_str() {
            if !out.iter().any(|known| known == name) {
                out.push(name.to_owned());
            }
        }
        if let Some(inner) = item["items"].as_array() {
            overlays_in(inner, out);
        }
    }
}

/// What the stage draws only roughly: enabled filters (a chroma key, a mask, a shader) and blend modes.
fn approximated(items: &[Value], out: &mut Vec<String>) {
    for item in items.iter().filter(|item| item["visible"] != false) {
        let name = item["name"].as_str().unwrap_or_default();
        for filter in item["filters"].as_array().into_iter().flatten() {
            if filter["enabled"] == true {
                out.push(format!(
                    "{name}: filter {} ({})",
                    filter["name"].as_str().unwrap_or_default(),
                    filter["kind"].as_str().unwrap_or_default()
                ));
            }
        }
        if item["blend"].as_str().is_some_and(|b| b != "normal") {
            out.push(format!("{name}: blend mode"));
        }
        if let Some(inner) = item["items"].as_array() {
            approximated(inner, out);
        }
    }
}

/// What `stage_shot` opens: the layout, the stage page as an address the browser opens, and the
/// overlays to feed made-up data. Asks OBS for the layout only.
pub async fn stage(engine: &Rc<crate::engine::Engine>, req: &Value) -> Result<(Value, String, Vec<String>), String> {
    let layout = request(engine, req).await?;
    let base = crate::overlays::base(&engine.config());
    let pattern = req["pattern"].as_str().unwrap_or("busy");
    let page = stage_page(&layout, &base, pattern, req["outline"] == true);
    // Served by the overlay server, the page frames the overlays as one of their own: Chromium
    // blocks a `data:` page from framing the local network. With the server off there are none.
    let address = if engine.config().http.auto_start {
        format!("{base}{}", crate::overlays::keep_page(page))
    } else {
        use base64::Engine as _;
        format!(
            "data:text/html;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(page)
        )
    };
    let mut overlays = Vec::new();
    overlays_in(layout["items"].as_array().map_or(&[][..], Vec::as_slice), &mut overlays);
    Ok((layout, address, overlays))
}

/// `StreamerzObsStage`: a picture of a scene drawn from its layout alone, in the headless browser
/// `overlay_shot` uses. `test` sends that many rounds of made-up data to the overlays in it.
pub async fn stage_shot(engine: &Rc<crate::engine::Engine>, req: &Value) -> Result<Value, String> {
    let (layout, address, overlays) = stage(engine, req).await?;
    let side = |key: &str| layout["canvas"][key].as_u64().unwrap_or(1920).clamp(16, 8192) as u32;
    let ask = crate::overlay_shot::Ask {
        url: address,
        width: side("width"),
        height: side("height"),
        wait_ms: req["waitMs"].as_u64().unwrap_or(2000).min(60_000),
        background: "#000000".into(),
        path: req["path"].as_str().unwrap_or_default().to_owned(),
        script_lines: 0,
        inline: req["inline"] == true,
    };
    let rounds = req["test"].as_u64().unwrap_or(0).min(20);
    let (fed, names) = (engine.clone(), overlays.clone());
    let mut shot = crate::overlay_shot::take(ask, move || {
        for name in &names {
            crate::core::overlays::send_samples(&fed, name, rounds);
        }
    })
    .await?;
    let mut rough = Vec::new();
    approximated(layout["items"].as_array().map_or(&[][..], Vec::as_slice), &mut rough);
    let mut notes = Vec::new();
    if !overlays.is_empty() && !engine.config().http.auto_start {
        notes.push("The overlay server is off, so the overlays are blank: turn it on in Settings.".to_owned());
    }
    shot["scene"] = layout["scene"].clone();
    shot["canvas"] = layout["canvas"].clone();
    shot["counts"] = layout["counts"].clone();
    shot["overlays"] = overlays.into();
    shot["approximated"] = rough.into();
    shot["notes"] = notes.into();
    shot["privacy"] = "Drawn from the layout alone: no picture was asked of OBS. Cameras are a silhouette, captures a test pattern, media and images a hatched box.".into();
    Ok(shot)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ports::fakes::FakeObs;

    #[test]
    fn an_assistant_cannot_run_an_action_that_takes_a_screenshot() {
        let action = |id: &str, steps: Value| crate::model::Action {
            id: id.into(),
            sub_actions: serde_json::from_value(steps).unwrap(),
            ..Default::default()
        };
        let all = vec![
            action("plain", json!([{"type": 1002, "value": 10}])),
            action("shot", json!([{"type": 48, "sourceName": "Cam"}])),
            action("calls", json!([{"type": 4, "actionId": "shot"}])),
            action(
                "nested",
                json!([{"type": 120, "subActions": [{"type": 46, "requestType": "GetSourceScreenshot"}]}]),
            ),
            action(
                "loop",
                json!([{"type": 4, "actionId": "loop"}, {"type": 4, "actionId": "plain"}]),
            ),
        ];
        assert!(!action_shows_a_picture(&all, "plain"));
        assert!(action_shows_a_picture(&all, "shot"));
        assert!(action_shows_a_picture(&all, "calls"));
        assert!(action_shows_a_picture(&all, "nested"));
        assert!(!action_shows_a_picture(&all, "loop"), "a loop ends");
        assert!(!action_shows_a_picture(&all, "missing"));
    }

    #[test]
    fn an_assistant_cannot_run_a_screenshot_sub_action() {
        let item = |v: Value| v.as_object().unwrap().clone();
        assert!(shows_a_picture(48, &item(json!({"type": 48}))));
        assert!(shows_a_picture(41010, &item(json!({"type": 41010}))));
        let raw = item(json!({"type": 46, "requestType": "GetSourceScreenshot", "data": "{}"}));
        assert!(shows_a_picture(46, &raw));
        let hidden = item(json!({"type": 46, "json": "{\"requestType\":\"saveSourceScreenshot\"}"}));
        assert!(shows_a_picture(46, &hidden));
        assert!(!shows_a_picture(
            46,
            &item(json!({"type": 46, "requestType": "GetSceneList"}))
        ));
        assert!(!shows_a_picture(1002, &item(json!({"type": 1002, "value": 100}))));
    }

    #[test]
    fn every_kind_has_a_category_and_unknown_ones_are_private() {
        assert_eq!(category("dshow_input", "OBS_SOURCE_TYPE_INPUT", false), "camera");
        assert_eq!(category("v4l2_input", "", false), "camera");
        assert_eq!(category("av_capture_input_v2", "", false), "camera");
        assert_eq!(category("game_capture", "", false), "game");
        assert_eq!(category("monitor_capture", "", false), "screen");
        assert_eq!(category("pipewire-screen-capture-source", "", false), "screen");
        assert_eq!(category("window_capture", "", false), "window");
        assert_eq!(category("xcomposite_input", "", false), "window");
        assert_eq!(category("ffmpeg_source", "", false), "media");
        assert_eq!(category("image_source", "", false), "image");
        assert_eq!(category("text_gdiplus_v3", "", false), "text");
        assert_eq!(category("browser_source", "", false), "browser");
        assert_eq!(category("color_source_v3", "", false), "color");
        assert_eq!(category("wasapi_output_capture", "", false), "audio");
        assert_eq!(category("", "OBS_SOURCE_TYPE_SCENE", false), "scene");
        assert_eq!(category("", "OBS_SOURCE_TYPE_SCENE", true), "group");
        assert_eq!(category("ndi_source", "", false), "other");
        assert_eq!(category("some_plugin_v2x", "", false), "other");
        for private_kind in ["camera", "game", "screen", "window", "media", "image", "other"] {
            assert!(private(private_kind), "{private_kind}");
        }
        for shown in ["text", "browser", "overlay", "color", "scene", "group", "audio"] {
            assert!(!private(shown), "{shown}");
        }
    }

    #[test]
    fn only_picture_requests_count_as_screenshots() {
        assert!(is_screenshot("GetSourceScreenshot"));
        assert!(is_screenshot("SaveSourceScreenshot"));
        assert!(is_screenshot(" getsourcescreenshot "));
        assert!(!is_screenshot("GetSceneList"));
    }

    #[test]
    fn an_item_s_place_follows_obs_crop_scale_bounds_and_rotation() {
        // Top-left aligned, cropped 100 px left, at half size.
        let g = geometry(
            &json!({"sourceWidth": 1920, "sourceHeight": 1080, "cropLeft": 100, "scaleX": 0.5,
            "scaleY": 0.5, "positionX": 10, "positionY": 20, "alignment": 5, "boundsType": "OBS_BOUNDS_NONE"}),
        );
        assert_eq!(g["frame"]["width"], 910.0);
        assert_eq!(g["frame"]["height"], 540.0);
        assert_eq!(
            (g["frame"]["x"].clone(), g["frame"]["y"].clone()),
            (json!(10.0), json!(20.0))
        );
        assert_eq!(g["corners"][2], json!([920.0, 560.0]));
        // Centred, a 4:3 source fitted in a 16:9 box: bars at the sides.
        let g = geometry(
            &json!({"sourceWidth": 640, "sourceHeight": 480, "scaleX": 1, "scaleY": 1,
            "positionX": 960, "positionY": 540, "alignment": 0, "boundsType": "OBS_BOUNDS_SCALE_INNER",
            "boundsWidth": 1920, "boundsHeight": 1080, "boundsAlignment": 0}),
        );
        assert_eq!(g["frame"]["x"], 0.0);
        assert_eq!(
            g["content"],
            json!({"x": 240.0, "y": 0.0, "width": 1440.0, "height": 1080.0})
        );
        // Turned a quarter around its top-left corner: it hangs to the left.
        let g = geometry(
            &json!({"sourceWidth": 100, "sourceHeight": 50, "scaleX": -1, "scaleY": 1,
            "positionX": 500, "positionY": 500, "alignment": 5, "rotation": 90, "boundsType": "OBS_BOUNDS_NONE"}),
        );
        assert_eq!(g["corners"][1], json!([500.0, 600.0]));
        assert_eq!(g["corners"][3], json!([450.0, 500.0]));
        assert_eq!(g["frame"]["flipX"], true);
    }

    #[test]
    fn browser_sources_keep_only_their_host_unless_they_are_streamerz_overlays() {
        let port = Ours::from(7474);
        let other = browser_target(
            "https://user:pw@streamlabs.com/alert-box/v3/SECRETTOKEN?x=1",
            None,
            &port,
        );
        assert_eq!(other, json!({"host": "streamlabs.com"}));
        assert_eq!(
            browser_target("", Some("/x.html"), &port),
            json!({"host": "local file"})
        );
        let ours = browser_target(
            "http://127.0.0.1:7474/overlays/Alert%20Box/index.html?preview=1",
            None,
            &port,
        );
        assert_eq!(ours["overlay"]["name"], "Alert Box");
        assert_eq!(ours["overlay"]["file"], "index.html");
        assert_eq!(ours["overlay"]["page"], "/overlays/Alert%20Box/index.html?preview=1");
        assert!(
            browser_target("http://127.0.0.1:9999/overlays/Box/index.html", None, &port)
                .get("overlay")
                .is_none()
        );
        assert!(browser_target("http://127.0.0.1:7474/overlays/-/guide", None, &port)
            .get("overlay")
            .is_none());
        assert_eq!(css_colour(0xff00_80ff), "#ff8000ff");
    }

    #[test]
    fn an_overlay_is_known_by_its_mark_anywhere_and_a_saved_page_by_its_token() {
        let ours = Ours {
            port: 7474,
            key: "install-key".into(),
            groups: vec!["Box".into()],
        };
        let mark = crate::overlays::obs_mark("install-key", "Box");
        let name = |url: &str| overlay_of(url, &ours);
        // Marked: on another computer, port or scheme too.
        assert_eq!(
            name(&format!(
                "http://192.168.0.9:8000/overlays/Box/index.html?streamerz={mark}"
            ))
            .as_deref(),
            Some("Box")
        );
        assert_eq!(
            name(&format!("https://lan.example/overlays/Box/a.html?x=1&streamerz={mark}")).as_deref(),
            Some("Box")
        );
        // Another install's mark, or another overlay's, isn't ours.
        let other = crate::overlays::obs_mark("someone-else", "Box");
        assert_eq!(
            name(&format!(
                "http://192.168.0.9:8000/overlays/Box/index.html?streamerz={other}"
            )),
            None
        );
        assert_eq!(
            name(&format!(
                "http://192.168.0.9:8000/overlays/Other/index.html?streamerz={mark}"
            )),
            None
        );
        // Unmarked: this computer, after the server's port changed, for an overlay it has.
        assert_eq!(
            name("http://localhost:9000/overlays/Box/index.html").as_deref(),
            Some("Box")
        );
        assert_eq!(name("http://localhost:9000/overlays/Gone/index.html"), None);
        assert_eq!(name("http://192.168.0.9:9000/overlays/Box/index.html"), None);
        assert_eq!(name("http://other.example:7474/overlays/Box/index.html"), None);
        assert_eq!(
            name("http://localhost:7474/overlays/Box/index.html?streamerz=wrong"),
            None
        );
        assert_eq!(name("http://localhost:7474/overlays/Gone/index.html"), None);
        // A page saved to disk: its own token makes it, a copied one with another token doesn't.
        let dir = std::env::temp_dir().join(format!("streamerz-saved-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let page = |token: &str| {
            crate::overlays::page_with(
                "<html><head></head></html>",
                &json!({}),
                &json!({}),
                "Box",
                "http://x",
                token,
            )
        };
        let saved = dir.join("box.html");
        std::fs::write(&saved, page(&crate::overlays::token_with("install-key", "Box"))).unwrap();
        let path = saved.to_string_lossy();
        assert_eq!(browser_target("", Some(&path), &ours)["overlay"]["name"], "Box");
        std::fs::write(&saved, page(&crate::overlays::token_with("someone-else", "Box"))).unwrap();
        assert!(browser_target("", Some(&path), &ours)["overlay"].is_null());
        std::fs::remove_dir_all(&dir).ok();
    }

    fn transform(x: f64, y: f64, w: f64, h: f64) -> Value {
        json!({"sourceWidth": w, "sourceHeight": h, "scaleX": 1, "scaleY": 1, "positionX": x, "positionY": y,
            "alignment": 5, "boundsType": "OBS_BOUNDS_NONE", "rotation": 0})
    }

    fn input(id: u64, name: &str, kind: &str, index: i64) -> Value {
        json!({"sceneItemId": id, "sceneItemIndex": index, "sourceName": name, "inputKind": kind,
            "sourceType": "OBS_SOURCE_TYPE_INPUT", "isGroup": false, "sceneItemEnabled": true,
            "sceneItemBlendMode": "OBS_BLEND_NORMAL", "sceneItemTransform": transform(10.0, 20.0, 640.0, 360.0)})
    }

    /// An OBS with a stage scene: a camera, a game and window capture, a webcam of a kind no one knows,
    /// another site's widget, a Streamerz overlay, a group with a colour and text, and a nested scene.
    fn studio() -> Rc<FakeObs> {
        let obs = Rc::new(FakeObs::default());
        obs.connected.set(true);
        obs.answer(
            "GetVideoSettings",
            json!({"baseWidth": 1920, "baseHeight": 1080, "outputWidth": 1280,
            "outputHeight": 720, "fpsNumerator": 60, "fpsDenominator": 1}),
        );
        obs.answer("GetSceneList", json!({"currentProgramSceneName": "Live", "currentPreviewSceneName": "BRB",
            "scenes": [{"sceneName": "BRB", "sceneIndex": 0}, {"sceneName": "Cam", "sceneIndex": 1}, {"sceneName": "Live", "sceneIndex": 2}]}));
        let mut group = input(8, "Lower third", "", 6);
        group["isGroup"] = true.into();
        group["sourceType"] = "OBS_SOURCE_TYPE_SCENE".into();
        group["inputKind"] = Value::Null;
        let mut nested = input(9, "Cam", "", 7);
        nested["sourceType"] = "OBS_SOURCE_TYPE_SCENE".into();
        nested["inputKind"] = Value::Null;
        let mut hidden = input(10, "Old alert", "browser_source", 8);
        hidden["sceneItemEnabled"] = false.into();
        obs.answer(
            "GetSceneItemList#Live",
            json!({"sceneItems": [
                input(2, "Webcam", "dshow_input", 1),
                input(1, "Game", "game_capture", 0),
                input(3, "Discord - DM with someone", "window_capture", 2),
                input(4, "Mystery cam", "acme_magic_camera", 3),
                input(5, "Alerts SL", "browser_source", 4),
                input(6, "Chat box", "browser_source", 5),
                group, nested, hidden,
                input(11, "Mic", "wasapi_input_capture", 9),
            ]}),
        );
        obs.answer(
            "GetGroupSceneItemList#Lower third",
            json!({"sceneItems": [input(20, "Bar", "color_source_v3", 0), input(21, "Name", "text_gdiplus_v3", 1)]}),
        );
        // The nested scene holds itself: followed once, not forever.
        let mut again = input(30, "Live", "", 1);
        again["sourceType"] = "OBS_SOURCE_TYPE_SCENE".into();
        obs.answer(
            "GetSceneItemList#Cam",
            json!({"sceneItems": [input(31, "Face", "v4l2_input", 0), again]}),
        );
        obs.answer(
            "GetInputSettings#Alerts SL",
            json!({"inputSettings": {"url": "https://streamlabs.com/alert-box/v3/SECRETTOKEN", "width": 800}}),
        );
        obs.answer(
            "GetInputSettings#Chat box",
            json!({"inputSettings": {"url": "http://127.0.0.1:7474/overlays/Chat%20Box/index.html", "width": 640}}),
        );
        obs.answer(
            "GetInputSettings#Old alert",
            json!({"inputSettings": {"url": "http://127.0.0.1:7474/overlays/Old/index.html"}}),
        );
        obs.answer(
            "GetInputSettings#Bar",
            json!({"inputSettings": {"color": 0xff20_1008u64}}),
        );
        obs.answer(
            "GetSourceFilterList",
            json!({"filters": [{"filterName": "Key", "filterKind": "chroma_key_filter_v2", "filterEnabled": true,
                "filterSettings": {"key_color_type": "green"}}]}),
        );
        // A picture OBS would give: nothing here may ever ask for it.
        obs.answer(
            "GetSourceScreenshot",
            json!({"imageData": "data:image/png;base64,PRIVATE"}),
        );
        obs
    }

    fn find<'a>(items: &'a [Value], name: &str) -> &'a Value {
        items.iter().find(|i| i["name"] == name).unwrap()
    }

    #[test]
    fn the_layout_sorts_every_source_and_reads_no_private_setting() {
        crate::engine::tests::run(async {
            let obs = studio();
            let layout = read(obs.as_ref(), None, &json!({}), 7474).await.unwrap();
            assert_eq!(layout["canvas"], json!({"width": 1920, "height": 1080}));
            assert_eq!(layout["scene"], "Live");
            assert_eq!(layout["scenes"], json!(["Live", "Cam", "BRB"]));
            assert_eq!(layout["fps"], 60.0);
            let items = layout["items"].as_array().unwrap();
            assert_eq!(items[0]["name"], "Game", "bottom first, as OBS draws");
            assert_eq!(find(items, "Webcam")["category"], "camera");
            assert_eq!(find(items, "Discord - DM with someone")["category"], "window");
            let mystery = find(items, "Mystery cam");
            assert_eq!(
                (mystery["category"].clone(), mystery["private"].clone()),
                (json!("other"), json!(true))
            );
            assert_eq!(find(items, "Alerts SL")["host"], "streamlabs.com");
            let chat = find(items, "Chat box");
            assert_eq!(chat["category"], "overlay");
            assert_eq!(chat["overlay"]["name"], "Chat Box");
            let group = find(items, "Lower third");
            assert_eq!(group["category"], "group");
            assert_eq!(group["items"][0]["color"], "#081020ff");
            assert_eq!(group["items"][1]["category"], "text");
            let nested = find(items, "Cam");
            assert_eq!(nested["items"][0]["category"], "camera");
            assert!(
                nested["items"][1].get("items").is_none(),
                "a scene inside itself is not followed"
            );
            assert!(find(items, "Mic").get("frame").is_none());
            assert_eq!(
                find(items, "Webcam")["filters"][0],
                json!({"name": "Key", "kind": "chroma_key_filter_v2", "enabled": true})
            );
            assert_eq!(layout["counts"]["camera"], 2);

            // Settings were read for browser and colour sources only, never for a capture.
            let read_settings: Vec<String> = obs
                .requests("GetInputSettings")
                .iter()
                .map(|r| r["inputName"].as_str().unwrap().to_owned())
                .collect();
            assert_eq!(read_settings, ["Alerts SL", "Chat box", "Bar", "Old alert"]);
            let text = layout.to_string();
            assert!(
                !text.contains("SECRETTOKEN") && !text.contains("key_color_type"),
                "{text}"
            );
            assert!(obs.seen.borrow().iter().all(|r| !is_screenshot(&r.1)));

            obs.answer(
                "GetSceneItemList#BRB",
                json!({"sceneItems": [input(40, "Clip", "ffmpeg_source", 0)]}),
            );
            let filters = obs.requests("GetSourceFilterList").len();
            let brb = read(obs.as_ref(), None, &json!({"scene": "BRB", "filters": false}), 7474)
                .await
                .unwrap();
            assert_eq!(brb["items"][0]["category"], "media");
            assert!(brb["items"][0].get("filters").is_none());
            assert_eq!(
                obs.requests("GetSourceFilterList").len(),
                filters,
                "no filter asked for"
            );
            let missing = read(obs.as_ref(), None, &json!({"scene": "Nope"}), 7474)
                .await
                .unwrap_err();
            assert!(missing.contains("no scene named Nope"), "{missing}");
        });
    }

    #[test]
    fn the_stage_draws_placeholders_and_the_real_overlays_only() {
        crate::engine::tests::run(async {
            let obs = studio();
            let layout = read(obs.as_ref(), None, &json!({}), 7474).await.unwrap();
            let page = stage_page(&layout, "http://127.0.0.1:7474", "busy", true);
            assert!(page.contains(r#"<iframe src="http://127.0.0.1:7474/overlays/Chat%20Box/index.html""#));
            assert!(!page.contains("/overlays/Old/"), "a hidden item is not drawn");
            assert!(
                page.contains("<svg") && page.contains(r#"class="l top""#),
                "a camera is a silhouette, labelled above the face"
            );
            assert!(page.contains("Window capture") && page.contains("Private source"));
            assert!(page.contains("Browser: streamlabs.com") && !page.contains("SECRETTOKEN"));
            assert!(page.contains("background:#081020ff"));
            assert!(page.contains("repeating-conic-gradient"), "a capture is a test pattern");
            assert!(!page.contains("Mic"), "audio is not drawn");
            assert!(!page.contains("PRIVATE"));
            let tricky = json!({"canvas": {"width": 100, "height": 100}, "items": [{"name": "<b>x</b>", "category": "game",
                "frame": {"width": 10, "height": 10}, "content": {"width": 10, "height": 10}}]});
            assert!(stage_page(&tricky, "", "dark", false).contains("&lt;b&gt;x&lt;/b&gt;"));
            let mut overlays = Vec::new();
            overlays_in(layout["items"].as_array().unwrap(), &mut overlays);
            assert_eq!(overlays, ["Chat Box"]);
            let mut rough = Vec::new();
            approximated(layout["items"].as_array().unwrap(), &mut rough);
            assert!(rough.iter().any(|r| r == "Webcam: filter Key (chroma_key_filter_v2)"));
        });
    }

    #[test]
    fn the_layout_and_stage_tools_never_ask_obs_for_a_picture() {
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(json!({"actions": []}));
            assert_eq!(request(&engine, &json!({})).await.unwrap_err(), "OBS is not connected");
            let obs = studio();
            engine.set_obs(obs.clone());
            let port = engine.config().http.port;
            obs.answer(
                "GetInputSettings#Chat box",
                json!({"inputSettings": {"url": format!("http://localhost:{port}/overlays/Chat%20Box/index.html")}}),
            );
            let layout = request(&engine, &json!({"scene": "Live"})).await.unwrap();
            assert_eq!(
                find(layout["items"].as_array().unwrap(), "Chat box")["category"],
                "overlay"
            );
            let (_, address, overlays) = stage(&engine, &json!({"outline": true})).await.unwrap();
            assert!(address.starts_with("data:text/html;base64,"));
            assert_eq!(overlays, ["Chat Box"]);
            // The whole shot, as far as this computer allows (a browser may be missing): still nothing.
            let png = std::env::temp_dir().join(format!("streamerz-stage-test-{}.png", std::process::id()));
            let _ = stage_shot(&engine, &json!({"waitMs": 0, "path": png.display().to_string()})).await;
            let _ = std::fs::remove_file(&png);
            let sent: Vec<String> = obs.seen.borrow().iter().map(|r| r.1.clone()).collect();
            assert!(sent.contains(&"GetSceneItemList".to_owned()));
            assert!(sent.iter().all(|kind| !is_screenshot(kind)), "{sent:?}");
            // The dev raw request refuses them too, before reaching OBS.
            for kind in ["GetSourceScreenshot", "SaveSourceScreenshot"] {
                let refused = crate::servers::obs_request(
                    &engine,
                    &json!({"requestType": kind, "requestData": {"sourceName": "Live"}}),
                )
                .await
                .unwrap_err();
                assert!(refused.contains("obs_stage_shot"), "{refused}");
            }
            assert!(obs.seen.borrow().iter().all(|r| !is_screenshot(&r.1)));
            assert!(
                crate::servers::obs_request(&engine, &json!({"requestType": "GetSceneList"}))
                    .await
                    .is_ok()
            );
        });
    }
}

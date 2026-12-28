//! Face filters: looks that follow a face on a camera already in OBS. All the work is in an OBS module of its
//! own (`streamerz-face`), put in place only when asked for. Streamerz tells it which looks to put on which camera
//! and hears one word when an action waits for it: it never gets a picture, a point or a score of a face.
//!
//! Only the view of the last OBS reply is kept. OBS owns the scene and every timer. Nothing here runs, listens or reads a file
//! until the page is opened, a request comes or an action has one of the triggers.

use crate::{
    engine::Engine,
    fileio,
    i18n::{lookup, tr, trf},
    model::Obj,
    ports::ObsPort,
};
use serde_json::{json, Value};
use std::{cell::RefCell, collections::BTreeMap, path::PathBuf, rc::Rc, time::Duration};
pub use streamerz_common::faces::{COLOURED, GROUPS, IDS, LOOKS};

#[path = "face_design.rs"]
pub mod design;
#[path = "face_timing.rs"]
pub mod timing;
#[path = "face_try.rs"]
pub mod try_on;

pub const VENDOR: &str = "streamerz-face";
/// How often a face is looked for, the usual way first.
pub const QUALITIES: &[&str] = &["automatic", "fastest", "lightest", "glued"];
/// Places on the face a picture can be put on.
pub const PLACES: &[&str] = &[
    "forehead", "brows", "eyes", "eye", "nose", "lip", "mouth", "chin", "cheek", "ear", "temple", "brow", "corner",
    "jaw",
];
/// The word the module says, its bit when asking for it, and the trigger it is.
pub const TRIGGERS: &[(&str, u64, u32, &str)] = &[
    ("mouth", 1, 99774, "ObsMouthOpen"),
    ("brows", 2, 99775, "ObsBrowsRaised"),
    ("smile", 4, 99776, "ObsSmile"),
    ("blink", 8, 99777, "ObsBlink"),
    ("wink_left", 16, 99791, "ObsWinkLeft"),
    ("wink_right", 32, 99792, "ObsWinkRight"),
    ("kiss", 64, 99793, "ObsKiss"),
    ("found", 128, 99778, "ObsFaceFound"),
    ("lost", 256, 99779, "ObsFaceLost"),
];
/// What a layer may say besides what it is: the key, its bounds and what it is without it.
const NUMBERS: &[(&str, i64, i64, i64)] = &[
    ("size", 10, 300, 100),
    ("x", -200, 200, 0),
    ("y", -200, 200, 0),
    ("angle", -180, 180, 0),
    ("opacity", 0, 100, 100),
    ("seconds", 0, 3600, 0),
];
/// How long to wait before asking OBS again for what it could not do yet.
const WAITS: &[u64] = if cfg!(test) { &[0, 0, 0] } else { &[1, 2, 4, 8, 16, 30] };

type Camera = (String, String);

/// What was last asked of a camera, as the module says it back.
#[derive(Clone, Default, Debug)]
pub(super) struct On {
    pub layers: Vec<Value>,
    pub faces: u64,
    pub events: u64,
    /// The module knows of it.
    told: bool,
}

/// The add-on, as far as OBS showed it.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub(super) enum Addon {
    #[default]
    Unknown,
    Missing,
    /// It is in place, and OBS has yet to load it.
    Restart,
    Ready,
}

#[derive(Clone, Copy, Default, PartialEq)]
pub(super) enum Install {
    #[default]
    Idle,
    Asking,
    Installing,
}

/// A look as the add-on lists it. One imported in OBS has a picture there.
#[derive(Clone, Debug)]
pub(super) struct Listed {
    pub id: String,
    pub group: String,
    pub preview: String,
}

#[derive(Default)]
pub(super) struct State {
    pub on: BTreeMap<Camera, On>,
    pick: Option<try_on::Pick>,
    /// The connection last looked at, and what was found there.
    pub connection: String,
    pub looking: bool,
    pub install: Install,
    pub addon: Addon,
    pub cameras: Vec<String>,
    /// The microphones of a connection, as name and id.
    pub mics: Vec<(String, String)>,
    pub mics_of: String,
    pub supports_timing: bool,
    pub standalone: bool,
    pub gallery: Vec<Listed>,
    /// The connection whose looks and effects the pickers have.
    listed: String,
    /// The camera's pictures are being counted.
    pub checking: bool,
    pub images: Vec<String>,
    /// The one the page shows.
    pub camera: String,
    pub cost: Value,
    /// One of [`QUALITIES`], for every camera.
    pub quality: String,
    pub trouble: String,
}

thread_local! {
    pub(super) static STATE: RefCell<State> = RefCell::default();
}

pub(super) fn state<T>(read: impl FnOnce(&mut State) -> T) -> T {
    STATE.with_borrow_mut(read)
}

fn s<'a>(object: &'a Obj, key: &str) -> &'a str {
    object.get(key).and_then(Value::as_str).unwrap_or_default().trim()
}

fn is_local(host: &str) -> bool {
    matches!(host, "127.0.0.1" | "localhost" | "::1" | "[::1]")
}

/// The connection to OBS on this computer: the asked one, or the first that is up.
pub(super) fn local(engine: &Engine, wanted: &str) -> Result<(Rc<dyn ObsPort>, String), String> {
    let port = engine.obs().filter(|_| engine.uses("obs")).ok_or(tr("face.connect"))?;
    let id = engine
        .config()
        .obs
        .connections
        .iter()
        .map(crate::obs::ObsConnInfo::from_obj)
        .find(|c| (wanted.is_empty() || wanted == c.id) && is_local(&c.host) && port.is_connected(Some(&c.id)))
        .ok_or(tr("face.connect"))?
        .id;
    Ok((port, id))
}

/// The OBS on this computer that went away and comes back by itself.
pub(super) fn returning(engine: &Engine) -> Option<String> {
    let config = engine.config();
    let mut all = config.obs.connections.iter().map(crate::obs::ObsConnInfo::from_obj);
    all.find(|c| is_local(&c.host) && super::status::passing(&config, &format!("obs:{}", c.id)))
        .map(|c| c.name)
}

/// Whether the module's file is there for OBS to load.
pub(super) fn installed() -> bool {
    crate::obs_setup::module::face_target().is_ok_and(|file| file.is_file())
}

// Triggers

/// The module said a word about a camera. It goes straight to the actions that wait for it: never to the log of
/// events, the chat, a plugin or a WebSocket client.
pub fn event(engine: &Rc<Engine>, connection: &str, name: &str, data: &Value) {
    if name == "gallery" {
        relist(engine, connection);
        return;
    }
    let Some(&(_, _, code, title)) = TRIGGERS.iter().find(|t| t.0 == name) else {
        return;
    };
    let Some(source) = data["source"].as_str() else { return };
    if !engine.uses_trigger(code) || local(engine, connection).is_err() {
        return;
    }
    let args = Obj::from_iter([
        ("connectionId".into(), connection.into()),
        ("sourceName".into(), source.into()),
    ]);
    engine.fire_actions(code, title, "OBS Studio", "obs", &args, |t| {
        [("connectionId", connection), ("sourceName", source)]
            .into_iter()
            .all(|(key, value)| s(t, key).is_empty() || s(t, key) == value)
    });
}

/// What the actions wait to hear of each camera. A trigger that names no camera hears those with a look on.
fn heard(engine: &Engine, connection: &str) -> (u64, BTreeMap<String, u64>) {
    let (mut any, mut named) = (0, BTreeMap::new());
    let config = engine.config();
    for action in config.actions.actions.iter() {
        if !action.enabled || crate::groups::template_off(&config, &action.group) {
            continue;
        }
        for trigger in &action.triggers {
            let kind = trigger.get("type").and_then(Value::as_u64).unwrap_or(0);
            let Some(bit) = TRIGGERS.iter().find(|t| u64::from(t.2) == kind).map(|t| t.1) else {
                continue;
            };
            let on = s(trigger, "connectionId");
            if trigger.get("enabled") == Some(&Value::Bool(false)) || !(on.is_empty() || on == connection) {
                continue;
            }
            match s(trigger, "sourceName") {
                "" => any |= bit,
                camera => *named.entry(camera.to_owned()).or_insert(0) |= bit,
            }
        }
    }
    (any, named)
}

fn wanted(engine: &Engine, key: &Camera) -> u64 {
    let (any, named) = heard(engine, &key.0);
    let worn = state(|state| state.on.get(key).is_some_and(|on| !on.layers.is_empty()));
    named.get(&key.1).copied().unwrap_or(0) | if worn { any } else { 0 }
}

/// Keeps what the module listens for in step with the actions. Called when the settings change.
pub fn follow(engine: &Rc<Engine>) {
    if state(|state| state.on.is_empty()) && !TRIGGERS.iter().any(|t| engine.uses_trigger(t.2)) {
        return;
    }
    let Ok((_, connection)) = local(engine, "") else { return };
    let (any, named) = heard(engine, &connection);
    let mut cameras: Vec<Camera> = named
        .keys()
        .map(|camera| (connection.clone(), camera.clone()))
        .collect();
    cameras.extend(state(|state| {
        state
            .on
            .keys()
            .filter(|key| key.0 == connection)
            .cloned()
            .collect::<Vec<_>>()
    }));
    cameras.sort();
    cameras.dedup();
    for camera in cameras {
        let specific = named.get(&camera.1).copied().unwrap_or(0);
        let same = state(|state| {
            let on = state.on.entry(camera.clone()).or_default();
            let events = specific | if on.layers.is_empty() { 0 } else { any };
            std::mem::replace(&mut on.events, events) == events && on.told
        });
        if !same {
            tokio::task::spawn_local(settle(engine.clone(), camera));
        }
    }
}

/// OBS owns the new collection. Drop the old view and subscribe only to action events.
pub fn returned(engine: &Rc<Engine>, connection: &str) {
    timing::returned(engine, connection);
    state(|state| {
        state.on.retain(|key, _| key.0 != connection);
        state.gallery.clear();
        state.listed.clear();
        state.standalone = false;
        if state.connection == connection {
            // Looked at again when the page shows.
            state.connection.clear();
            state.addon = Addon::Unknown;
        }
    });
    follow(engine);
}

/// A picker of actions or a form opened: once for each connection, so what was imported in OBS is there to choose.
pub fn for_pickers(engine: &Rc<Engine>) {
    let Ok((_, id)) = local(engine, "") else { return };
    if installed() && state(|s| std::mem::replace(&mut s.listed, id.clone()) != id) {
        relist(engine, &id);
    }
}

/// Asks the add-on for its looks and effects.
fn relist(engine: &Rc<Engine>, connection: &str) {
    let Ok((port, id)) = local(engine, connection) else {
        return;
    };
    tokio::task::spawn_local(async move {
        // Without an answer the last list stays. The next connection and the page ask again.
        if let Ok(answer) = vendor(&*port, &id, json!({"op": "looks"})).await {
            let gallery = listed(&answer);
            state(|s| {
                if s.connection == id {
                    s.gallery = gallery;
                }
            });
            crate::host::changed();
        }
    });
}

/// Brings one camera to what was last asked of it. OBS may still be starting, or the camera come later.
async fn settle(engine: Rc<Engine>, key: Camera) {
    for wait in std::iter::once(&0).chain(WAITS) {
        tokio::time::sleep(Duration::from_secs(*wait)).await;
        let Ok((port, _)) = local(&engine, &key.0) else { return };
        let Some(on) = state(|state| state.on.get(&key).cloned()) else {
            return;
        };
        let events = wanted(&engine, &key);
        if on.events != events {
            return;
        }
        if !on.told {
            match ask(&engine, &*port, &key, json!({"op": "status"})).await {
                Ok(_) => {}
                Err(Refused::Missing) => return,
                Err(_) => continue,
            }
        }
        // Never remove a filter here. OBS or another client may have added layers.
        let request = json!({"op": "add", "layers": [], "events": events});
        match ask(&engine, &*port, &key, request).await {
            Ok(_) => break,
            Err(Refused::Missing) => return,
            Err(_) => {}
        }
    }
    crate::host::changed();
}

// The module

#[derive(Debug, PartialEq)]
enum Refused {
    /// OBS runs without the add-on.
    Missing,
    Said(String),
}

impl From<Refused> for String {
    fn from(refused: Refused) -> String {
        match refused {
            Refused::Missing => tr("face.missing").into(),
            Refused::Said(why) => why,
        }
    }
}

async fn vendor(port: &dyn ObsPort, connection: &str, data: Value) -> Result<Value, Refused> {
    let response = port
        .send_request(
            Some(connection),
            "CallVendorRequest",
            json!({"vendorName": VENDOR, "requestType": "filter", "requestData": data}),
        )
        .await
        .map_err(|why| {
            if why.contains("No vendor") {
                Refused::Missing
            } else {
                Refused::Said(why)
            }
        })?;
    let out = &response["responseData"];
    let why = out["why"].as_str().unwrap_or_default();
    match out["state"].as_str() {
        Some("ready" | "retrying") => Ok(out.clone()),
        Some("no_input") => Err(Refused::Said(tr("face.no_camera").into())),
        Some("conflict") => Err(Refused::Said(tr("face.conflict").into())),
        Some("failed") => Err(Refused::Said(tr("face.failed").into())),
        _ => Err(Refused::Said(trf("face.refused", &[("why", why)]))),
    }
}

/// Asks the module about one camera, and keeps what it says is on.
async fn ask(engine: &Engine, port: &dyn ObsPort, key: &Camera, mut data: Value) -> Result<Value, Refused> {
    data["source"] = key.1.clone().into();
    let is_off = data["op"] == "off";
    let status = !matches!(data["op"].as_str(), Some("set" | "add" | "remove"));
    let faces = data["faces"].as_u64();
    let events = data["events"].as_u64();
    if matches!(data["op"].as_str(), Some("set" | "add")) {
        let quality = state(|state| state.quality.clone());
        if !quality.is_empty() {
            data["quality"] = quality.into();
        }
    }
    let said = timing::ask(engine, port, key, data).await?;
    state(|state| {
        if state.addon != Addon::Restart {
            state.addon = Addon::Ready;
        }
        if is_off {
            state.on.remove(key);
            return;
        }
        // What goes by itself isn't put on again later.
        let layers: Vec<Value> = said["layers"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|layer| layer["left"].as_u64().unwrap_or(0) == 0)
            .cloned()
            .collect();
        let on = state.on.entry(key.clone()).or_default();
        on.layers = layers;
        if let Some(faces) = said["maxFaces"].as_u64().or(faces) {
            on.faces = faces;
        }
        if let Some(events) = events {
            on.events = events;
        }
        on.told |= !status;
        if on.layers.is_empty() && on.events == 0 && on.faces <= 1 {
            state.on.remove(key);
        }
        if state.connection == key.0 && state.camera == key.1 {
            let slows = state.cost["slowsInTheDark"].clone();
            state.cost = said.clone();
            state.cost["layers"] = Value::Null;
            state.cost["retrying"] = (said["state"] == "retrying").into();
            state.cost["slowsInTheDark"] = slows;
        }
    });
    Ok(said)
}

/// What an answer may say of a camera: what is on it and what that costs.
fn told(key: &Camera, said: &Value) -> Value {
    let layers: Vec<Value> = said["layers"].as_array().into_iter().flatten().map(view).collect();
    let mut reply = json!({"connectionId": key.0, "camera": key.1, "layers": layers, "facesSeen": said["faces"].as_u64(),
        "quality": said["quality"], "cameraDelayMs": said["delayMs"], "looksPerSecond": said["rate"].as_u64(), "lookMicroseconds": said["workerUs"].as_u64(),
        "processorPercent": percent(&said["rate"], &said["workerUs"]), "retrying": said["state"] == "retrying"});
    for (name, field) in [
        ("cameraFps", "cameraFps"),
        ("obsFps", "obsFps"),
        ("behindMs", "ageMs"),
        ("behindKnown", "ageKnown"),
        ("caughtUpMs", "caughtMs"),
        ("lateInOBS", "late"),
        ("microphoneState", "mic"),
        ("pictures", "pictures"),
        ("exactPictures", "exact"),
    ] {
        if !said[field].is_null() {
            reply[name] = said[field].clone();
        }
    }
    reply
}

/// How much of the whole processor the looking takes, in hundredths of a percent rounded to a tenth.
pub(super) fn percent(rate: &Value, us: &Value) -> Option<f64> {
    let (rate, us) = (rate.as_f64()?, us.as_f64()?);
    let threads = std::thread::available_parallelism().map_or(1, usize::from) as f64;
    Some((rate * us / 10_000. / threads * 10.).round() / 10.)
}

// Looks of one's own

fn folder() -> PathBuf {
    crate::config_path().with_file_name("faces")
}

/// Where the files of a look of one's own are. One from before folders has only a file, among the others.
pub(super) fn look_folder(name: &str) -> Result<PathBuf, String> {
    Ok(match design::path(name)? {
        Some(file) => file.with_file_name(""),
        None => folder(),
    })
}

fn named(name: &str) -> Result<&str, String> {
    let name = name.trim();
    let good = !name.is_empty()
        && name.len() <= 48
        && !name.starts_with('.')
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_'));
    good.then_some(name).ok_or_else(|| tr("face.own_name").into())
}

pub(super) fn own_file(name: &str, ext: &str) -> PathBuf {
    folder().join(format!("{name}.{ext}"))
}

/// The names of the person's own looks.
pub(super) fn own() -> Vec<String> {
    let dir = folder();
    if fileio::unlinked_dirs(&dir, &dir).is_err() {
        return vec![];
    }
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            let ty = entry.file_type().ok()?;
            if ty.is_dir() {
                let name = path.file_name()?.to_str()?;
                (named(name).ok() == Some(name)).then_some(())?;
                design::path(name).ok()??;
                Some(name.to_owned())
            } else if ty.is_file() && path.extension().is_some_and(|ext| ext == "json") {
                let name = path.file_stem()?.to_str()?;
                (named(name).ok() == Some(name)).then(|| name.to_owned())
            } else {
                None
            }
        })
        .collect();
    names.sort_by_key(|name| name.to_lowercase());
    names
}

fn own_art(name: &str) -> Result<String, String> {
    let file = design::path(name)?.unwrap_or_else(|| own_file(name, "json"));
    if fileio::unlinked(&file)
        .map_err(|e| e.to_string())?
        .is_some_and(|m| !m.is_file() || m.len() > 65536)
    {
        return Err(tr("face.art").into());
    }
    let art = std::fs::read_to_string(file).map_err(|_| trf("face.no_look", &[("name", name)]))?;
    if art.len() > 65536 {
        return Err(tr("face.art").into());
    }
    Ok(art)
}

/// A look as a person or a viewer may write it: its id, its name on screen, or a look of one's own.
pub(super) fn find_look(text: &str) -> Result<String, String> {
    let text = text.trim();
    let lower = text.to_lowercase();
    if !text.starts_with("own:") {
        let plain = lower.replace([' ', '-'], "_");
        // A shortcut can run before the first list, or just after an import in OBS.
        if plain.starts_with("obs_")
            && (5..=64).contains(&plain.len())
            && plain.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
        {
            return Ok(plain);
        }
        if state(|s| s.gallery.iter().any(|look| look.id == plain)) {
            return Ok(plain);
        }
        if let Some(id) = IDS.iter().find(|id| **id == plain) {
            return Ok((*id).into());
        }
        if let Some(id) = IDS.iter().find(|id| look_name(id).to_lowercase() == lower) {
            return Ok((*id).into());
        }
        if let Some(id) = crate::catalog::id_of("obs.face_looks", text) {
            return Ok(id);
        }
    }
    let name = lower
        .strip_prefix("own:")
        .filter(|_| text.starts_with("own:"))
        .unwrap_or(&lower);
    own()
        .into_iter()
        .find(|own| own.to_lowercase() == name)
        .map(|own| format!("own:{own}"))
        .ok_or_else(|| trf("face.no_look", &[("name", text)]))
}

pub(super) fn look_name(id: &str) -> String {
    lookup(&format!("face.look.{id}")).map_or_else(
        || crate::catalog::name_of("obs.face_looks", id).unwrap_or_else(|| id.to_owned()),
        str::to_owned,
    )
}

/// What a layer is called on screen.
pub(super) fn layer_name(layer: &Value) -> String {
    let id = key_of(layer);
    let id = id.strip_suffix('+').unwrap_or(id);
    if let Some(name) = id.strip_prefix("own:") {
        return name.into();
    }
    if let Some(file) = layer["file"].as_str() {
        return std::path::Path::new(file)
            .file_name()
            .map_or_else(|| file.into(), |name| name.to_string_lossy().into_owned());
    }
    layer["picture"].as_str().map_or_else(|| look_name(id), str::to_owned)
}

pub(super) fn key_of(layer: &Value) -> &str {
    layer["key"].as_str().unwrap_or_default()
}

/// Two pictures are two layers, and the same one again takes its own place. The module keeps 64 bytes of a key.
fn picture_key(of: &str) -> String {
    let mut name = of.rsplit(['/', '\\']).next().unwrap_or(of).to_owned();
    while name.len() > 48 {
        name.pop();
    }
    format!("picture:{name}")
}

/// A layer as asked for here, made into what the module takes.
pub(super) fn layer(ask: &Value) -> Result<Value, String> {
    let text = |key: &str| ask[key].as_str().map(str::trim).filter(|text| !text.is_empty());
    let mut out = json!({});
    let key = match (text("look"), text("file"), text("picture")) {
        (Some(look), None, None) => {
            let id = find_look(look)?;
            match id.strip_prefix("own:") {
                Some(name) => match design::layer_path(name)? {
                    Some(path) => out["design"] = json!(path),
                    None => out["art"] = own_art(name)?.into(),
                },
                None => out["look"] = id.clone().into(),
            }
            id
        }
        (None, Some(file), None) => {
            if !std::path::Path::new(file).is_absolute() {
                return Err(tr("face.file_path").into());
            }
            out["file"] = file.into();
            picture_key(file)
        }
        (None, None, Some(name)) => {
            out["picture"] = name.into();
            picture_key(name)
        }
        _ => match ask.get("art") {
            Some(art) if text("look").is_none() => {
                out["art"] = art.as_str().map_or_else(|| art.to_string(), str::to_owned).into();
                "art".into()
            }
            _ => return Err(tr("face.what").into()),
        },
    };
    if out["file"].is_string() || out["picture"].is_string() {
        let on = text("on").unwrap_or("nose");
        if !PLACES.contains(&on) {
            return Err(trf("face.places", &[("places", &PLACES.join(", "))]));
        }
        out["on"] = on.into();
    }
    for &(name, low, high, usual) in NUMBERS {
        let value = &ask[name];
        if value.is_null() || value == "" {
            continue;
        }
        let number = value
            .as_i64()
            .or_else(|| value.as_f64().map(|n| n.round() as i64))
            .or_else(|| value.as_str()?.trim().parse().ok())
            .filter(|n| (low..=high).contains(n))
            .ok_or_else(|| {
                trf(
                    "face.bounds",
                    &[("name", name), ("low", &low.to_string()), ("high", &high.to_string())],
                )
            })?;
        if number != usual {
            out[name] = number.into();
        }
    }
    if let Some(values) = ask.get("values") {
        if !values.is_object() || values.to_string().len() > 4096 {
            return Err(tr("face.art").into());
        }
        out["values"] = values.clone();
    }
    if let Some(color) = text("color") {
        let hex = color.strip_prefix('#').unwrap_or(color);
        let number = (hex.len() == 6).then(|| u32::from_str_radix(hex, 16).ok()).flatten();
        out["color"] = number.ok_or(tr("face.color_bad"))?.into();
    }
    // One that goes by itself never takes the place of one that stays.
    let timed = if out["seconds"].is_number() { "+" } else { "" };
    out["key"] = text("key")
        .map_or_else(|| format!("{key}{timed}"), str::to_owned)
        .into();
    Ok(out)
}

/// A layer of the module as it is shown here. The text of an own look stays out: it is in its file.
pub(super) fn view(layer: &Value) -> Value {
    let mut out = json!({"key": layer["key"], "name": layer_name(layer)});
    let key = key_of(layer);
    let id = key.strip_suffix('+').unwrap_or(key);
    if id.starts_with("own:") {
        out["look"] = id.into();
    }
    for name in ["look", "file", "picture", "on"] {
        if layer[name].is_string() {
            out[name] = layer[name].clone();
        }
    }
    for &(name, ..) in NUMBERS {
        if layer[name].is_number() && name != "seconds" {
            out[name] = layer[name].clone();
        }
    }
    if let Some(color) = layer["color"].as_u64() {
        out["color"] = format!("#{color:06x}").into();
    }
    if let Some(left) = layer["left"].as_u64().filter(|left| *left > 0) {
        out["secondsLeft"] = left.into();
    }
    out
}

/// The layers of a request: `layers`, or one look, picture or file with its options beside it. `look` may name
/// several, with commas between them.
fn layers(req: &Value) -> Result<Vec<Value>, String> {
    if let Some(list) = req["layers"].as_array() {
        return list.iter().map(layer).collect();
    }
    let looks = req["look"].as_str().unwrap_or_default();
    if !looks.contains(',') {
        return Ok(vec![layer(req)?]);
    }
    looks
        .split(',')
        .filter(|look| !look.trim().is_empty())
        .map(|look| {
            let mut one = req.clone();
            one["look"] = look.into();
            one.as_object_mut().unwrap().remove("key");
            layer(&one)
        })
        .collect()
}

pub(super) fn group_of(layer: &Value) -> Option<&'static str> {
    streamerz_common::faces::look(layer["look"].as_str()?).map(|look| look.group)
}

/// `new` over what is on: a hat takes the place of a hat, and all else stays. One for a while covers nothing up.
fn over(mut on: Vec<Value>, new: Vec<Value>) -> Vec<Value> {
    for layer in new {
        let key = key_of(&layer);
        let group = (!layer["seconds"].is_number()).then(|| group_of(&layer)).flatten();
        on.retain(|old| key_of(old) != key && !(group.is_some() && group_of(old) == group));
        on.push(layer);
    }
    on
}

// Requests

/// What is in OBS: the cameras, the pictures and the add-on. Only names and kinds are asked for.
/// Keeps the add-on's list for the pickers too, by id and name.
fn listed(answer: &Value) -> Vec<Listed> {
    let good = |item: &Value| {
        let id = item["id"].as_str()?;
        (!id.is_empty() && id.len() <= 64 && id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_'))
            .then(|| id.to_owned())
    };
    let named = |kind: &str| -> Vec<(String, String)> {
        let items = answer[kind].as_array().into_iter().flatten();
        items
            .filter_map(|item| {
                let id = good(item)?;
                let name = lookup(&format!("face.look.{id}")).or(item["name"].as_str());
                let name = name.filter(|name| !name.trim().is_empty()).unwrap_or(&id).to_owned();
                Some((id, name))
            })
            .collect()
    };
    crate::catalog::set("obs.face_looks", named("looks"));
    crate::catalog::set("obs.face_effects", named("effects"));
    let looks = answer["looks"].as_array().into_iter().flatten();
    looks
        .filter_map(|look| {
            Some(Listed {
                id: good(look)?,
                group: look["group"].as_str()?.to_owned(),
                preview: look["preview"].as_str().unwrap_or_default().to_owned(),
            })
        })
        .collect()
}

/// Before the add-on said anything, the looks every version of it has.
pub(crate) fn known_looks() -> Vec<(String, String)> {
    let named = |id: &&str| lookup(&format!("face.look.{id}")).unwrap_or(id).to_owned();
    IDS.iter().map(|id| ((*id).to_owned(), named(id))).collect()
}

pub(super) async fn look_around(engine: &Rc<Engine>, wanted: &str) -> Result<Value, String> {
    let (port, id) = local(engine, wanted)?;
    let quality = engine.config().face_quality.clone();
    state(|state| {
        // The usual one is only said to an OBS that may have heard of another.
        if !quality.is_empty() || !state.quality.is_empty() {
            state.quality = if quality.is_empty() {
                QUALITIES[0].into()
            } else {
                quality
            };
        }
    });
    let got = port.send_request(Some(&id), "GetInputList", json!({})).await?;
    let (mut cameras, mut images) = (Vec::new(), Vec::new());
    let mics = timing::microphones(&got);
    for item in got["inputs"].as_array().into_iter().flatten() {
        let Some(name) = item["inputName"].as_str() else {
            continue;
        };
        let kind = item["unversionedInputKind"]
            .as_str()
            .or_else(|| item["inputKind"].as_str());
        match kind {
            Some("dshow_input" | "v4l2_input" | "pipewire-camera-source") => cameras.push(name.to_owned()),
            Some("image_source") => images.push(name.to_owned()),
            _ => (),
        }
    }
    let mut supports_timing = false;
    let addon = match vendor(&*port, &id, json!({"op": "looks"})).await {
        Ok(answer) => {
            supports_timing = answer["cameraTiming"] == true;
            let gallery = listed(&answer);
            state(|s| {
                s.standalone = answer["standalone"] == true;
                s.gallery = gallery;
                if s.addon == Addon::Restart && !s.standalone {
                    Addon::Restart
                } else {
                    Addon::Ready
                }
            })
        }
        Err(Refused::Missing) if installed() => Addon::Restart,
        Err(Refused::Missing) => Addon::Missing,
        Err(Refused::Said(why)) => return Err(why),
    };
    state(|state| {
        if !cameras.contains(&state.camera) {
            // The one with something on, else the first.
            let worn = state.on.keys().find(|key| key.0 == id && cameras.contains(&key.1));
            state.camera = worn
                .map(|key| key.1.clone())
                .or_else(|| cameras.first().cloned())
                .unwrap_or_default();
            state.cost = Value::Null;
        }
        state.connection.clone_from(&id);
        state.addon = addon;
        state.supports_timing = supports_timing;
        state.cameras.clone_from(&cameras);
        state.images.clone_from(&images);
        state.mics.clone_from(&mics);
        state.mics_of.clone_from(&id);
    });
    let microphones: Vec<_> = mics.into_iter().map(|(name, _)| name).collect();
    Ok(
        json!({"connectionId": id, "cameras": cameras, "microphones": microphones, "pictures": images, "addon": addon_word(addon)}),
    )
}

fn addon_word(addon: Addon) -> &'static str {
    match addon {
        Addon::Unknown => "unknown",
        Addon::Missing => "missing",
        Addon::Restart => "restart",
        Addon::Ready => "ready",
    }
}

/// The camera a request is for: the one it names, else the only one, else the one the page shows.
async fn camera(engine: &Rc<Engine>, req: &Value) -> Result<(Rc<dyn ObsPort>, Camera), String> {
    let (port, id) = local(engine, req["connectionId"].as_str().unwrap_or(""))?;
    let named = ["camera", "sourceName"]
        .iter()
        .find_map(|key| req[*key].as_str().map(str::trim).filter(|name| !name.is_empty()));
    if let Some(name) = named {
        return Ok((port, (id, name.to_owned())));
    }
    if state(|state| state.connection != id) {
        look_around(engine, &id).await?;
    }
    let picked = state(|state| {
        if state.cameras.is_empty() {
            return None;
        }
        let mut keys = state.on.iter().filter(|(key, on)| key.0 == id && !on.layers.is_empty());
        let worn = keys
            .next()
            .filter(|_| keys.next().is_none())
            .map(|(key, _)| key.1.clone());
        worn.or_else(|| (!state.camera.is_empty()).then(|| state.camera.clone()))
            .or_else(|| state.cameras.first().cloned())
    });
    match picked {
        Some(name) => Ok((port, (id, name))),
        None => Err(tr("face.none").into()),
    }
}

pub(super) fn thumbnail_for(name: &str, design: Option<&std::path::Path>) -> PathBuf {
    let file = match design {
        Some(path) => path.with_file_name("preview.png"),
        None => own_file(name, "png"),
    };
    if fileio::unlinked(&file)
        .ok()
        .flatten()
        .is_some_and(|m| m.is_file() && m.len() <= (4 << 20))
    {
        file
    } else {
        PathBuf::new()
    }
}

pub(super) fn thumbnail(name: &str) -> PathBuf {
    thumbnail_for(name, design::path(name).ok().flatten().as_deref())
}

fn picture_of(id: &str) -> Result<Value, String> {
    use base64::Engine as _;
    let encode = |bytes: &[u8]| base64::engine::general_purpose::STANDARD.encode(bytes);
    let id = find_look(id)?;
    let (mime, side, data) = match id.strip_prefix("own:") {
        Some(name) => match std::fs::read(thumbnail(name)) {
            Ok(bytes) => ("image/png", 360, encode(&bytes)),
            Err(_) => return Ok(json!({"look": id, "name": look_name(name)})),
        },
        None => {
            let look = streamerz_common::faces::look(&id).ok_or(tr("face.what"))?;
            ("image/webp", 176, encode(look.picture))
        }
    };
    let name = id.strip_prefix("own:").map_or_else(|| look_name(&id), str::to_owned);
    Ok(json!({"look": id, "name": name, "drawnHead": true,
        "inlineImage": {"mimeType": mime, "width": side, "height": side, "data": data}}))
}

/// The looks on a mannequin, made by the module: never a picture of the camera. The bytes of a PNG and its side.
async fn drawn(port: &dyn ObsPort, id: &str, req: &Value, layers: Vec<Value>) -> Result<(Vec<u8>, u64), String> {
    use base64::Engine as _;
    let mut data = json!({"op": "preview", "layers": layers});
    if matches!(req["op"].as_str(), Some("preview_effect" | "save_effect")) {
        data["requireEffect"] = true.into();
    }
    for key in ["turn", "tilt", "doing", "frameMs"] {
        if !req[key].is_null() {
            data[key] = req[key].clone();
        }
    }
    let said = vendor(port, id, data).await?;
    let side = said["size"]
        .as_u64()
        .filter(|side| (1..=1024).contains(side))
        .unwrap_or(0);
    let rgb = base64::engine::general_purpose::STANDARD
        .decode(said["rgb"].as_str().unwrap_or_default())
        .unwrap_or_default();
    if side == 0 || rgb.len() as u64 != side * side * 3 {
        return Err(tr("face.failed").into());
    }
    let mut rgba = Vec::with_capacity((side * side * 4) as usize);
    for &[r, g, b] in rgb.as_chunks::<3>().0 {
        rgba.extend_from_slice(&[r, g, b, 255]);
    }
    Ok((super::obs_masks::encode_png(side as u32, side as u32, &rgba), side))
}

/// Require the capability before sending a one-shot to an older module.
async fn effect(engine: &Rc<Engine>, port: &dyn ObsPort, id: &str, op: &str, req: &Value) -> Result<Value, String> {
    let mut query = json!({"op":"looks"});
    if op == "effect" {
        query["effect"] = req["effect"].clone();
    }
    let gallery = vendor(port, id, query).await?;
    let shots = gallery["effects"].as_array().ok_or(tr("face.effect.update"))?;
    if op == "effects" {
        listed(&gallery);
        return Ok(json!({"effects":shots}));
    }
    let name = req["effect"].as_str().unwrap_or_default().trim();
    if op == "effect" {
        let text = shots
            .iter()
            .find(|entry| entry["id"] == name)
            .and_then(|entry| entry["art"].as_str())
            .ok_or(tr("face.effect.which"))?;
        return Ok(json!({"art":serde_json::from_str::<Value>(text).map_err(|error|error.to_string())?}));
    }
    if op == "save_effect" {
        if !req["art"]["effect"]["duration"].is_number() {
            return Err(tr("face.effect.duration").into());
        }
        return design::write(port, id, req).await;
    }
    let mut data = json!({});
    if op != "stop" {
        if let Some(own) = name.strip_prefix("own:") {
            data["design"] = json!(design::path(own)?.ok_or(tr("face.effect.which"))?);
        } else if req["art"].is_object() {
            data["art"] = req["art"].to_string().into();
        } else if let Some(shot) = shots.iter().find(|entry| {
            let called = entry["name"].as_str().unwrap_or_default();
            entry["id"] == name || (!name.is_empty() && called.to_lowercase() == name.to_lowercase())
        }) {
            data["effect"] = shot["id"].clone();
        } else {
            return Err(tr("face.effect.which").into());
        }
        for (field, low, high) in [("size", 10, 300), ("speed", 25, 400)] {
            let value = &req[field];
            if !value.is_null() && value != "" {
                let v = value
                    .as_i64()
                    .or_else(|| value.as_str()?.parse().ok())
                    .filter(|v| (low..=high).contains(v))
                    .ok_or_else(|| {
                        trf(
                            "face.bounds",
                            &[("name", field), ("low", &low.to_string()), ("high", &high.to_string())],
                        )
                    })?;
                data[field] = v.into();
            }
        }
    }
    if op == "check_effect" {
        vendor(port, id, json!({"op":"check","layers":[data],"requireEffect":true})).await?;
        return Ok(json!({"valid":true}));
    }
    if op == "preview_effect" {
        use base64::Engine as _;
        let (png, side) = drawn(port, id, req, vec![data]).await?;
        return Ok(
            json!({"drawnHead":true,"inlineImage":{"mimeType":"image/png","width":side,"height":side,
            "data":base64::engine::general_purpose::STANDARD.encode(png)}}),
        );
    }
    let (_, key) = camera(engine, req).await?;
    data["op"] = op.into();
    let said = ask(engine, port, &key, data).await?;
    crate::host::changed();
    Ok(told(&key, &said))
}

/// Every operation of the MCP tool, the page and the sub-actions.
pub async fn request(engine: &Rc<Engine>, req: &Value) -> Result<Value, String> {
    use base64::Engine as _;
    let op = match req["op"].as_str().unwrap_or_default() {
        "render" => "picture",
        "use" => "add",
        other => other,
    };
    match op {
        "guide" => return Ok(design::guide()),
        "read" => {
            let id = find_look(req["look"].as_str().unwrap_or_default())?;
            if let Some(name) = id.strip_prefix("own:") {
                return design::read(name, true);
            }
        }
        // These need no OBS.
        "try" => return try_on::pick(req).await,
        "gallery" => {
            if let Some(look) = req["look"].as_str().filter(|look| !look.is_empty()) {
                return picture_of(look);
            }
            let looks: Vec<Value> = LOOKS
                .iter()
                .map(|look| {
                    json!({"id": look.id, "name": look_name(look.id), "group": look.group,
                    "color": COLOURED.contains(&look.id)})
                })
                .collect();
            let own: Vec<String> = own().iter().map(|name| format!("own:{name}")).collect();
            return Ok(json!({"looks": looks, "own": own, "places": PLACES}));
        }
        "install" => {
            super::face_page::install(engine);
            return Ok(json!({"accepted": true}));
        }
        "delete_look" => {
            let id = find_look(req["look"].as_str().unwrap_or_default())?;
            let name = id.strip_prefix("own:").ok_or(tr("face.own_only"))?;
            design::remove(name)?;
            crate::host::changed();
            return Ok(json!({"deleted": id}));
        }
        _ => {}
    }
    let (port, connection) = local(engine, req["connectionId"].as_str().unwrap_or(""))?;
    match op {
        "list" => {
            let mut found = look_around(engine, &connection).await?;
            found["own"] = json!(own());
            found["looks"] = state(|s| {
                s.gallery
                    .iter()
                    .map(|look| (look.id.clone(), look.group.clone()))
                    .collect::<Vec<_>>()
            })
            .into_iter()
            .map(|(id, group)| json!({"id": id, "name": look_name(&id), "group": group}))
            .collect();
            found["standalone"] = state(|s| s.standalone).into();
            return Ok(found);
        }
        "effects" | "effect" | "check_effect" | "preview_effect" | "save_effect" | "play" | "stop" => {
            return effect(engine, &*port, &connection, op, req).await;
        }
        "save_design" => {
            // Only pass files already checked in the local editor's folder.
            let id = find_look(req["look"].as_str().unwrap_or_default())?;
            let own = id.strip_prefix("own:").ok_or(tr("face.own_only"))?;
            let mut data = json!({"op":"save_design","name":req["name"].as_str().unwrap_or(own)});
            match design::layer_path(own)? {
                Some(path) => data["design"] = json!(path),
                None => data["art"] = own_art(own)?.into(),
            }
            let mut said = vendor(&*port, &connection, data).await?;
            // "id" is the request's own in an answer over WebSocket.
            if let Some(said) = said.as_object_mut() {
                let id = said.remove("id").unwrap_or_default();
                said.insert("design".into(), id);
            }
            return Ok(said);
        }
        "write" => return design::write(&*port, &connection, req).await,
        "check" => {
            vendor(&*port, &connection, json!({"op":"check","layers":layers(req)?})).await?;
            return Ok(json!({"valid":true}));
        }
        "picture" => {
            let bare = ["layers", "look", "file", "picture", "art"]
                .iter()
                .all(|key| req[*key].is_null());
            let layers = if bare { vec![] } else { layers(req)? };
            let (png, side) = drawn(&*port, &connection, req, layers).await?;
            return Ok(
                json!({"drawnHead": true, "inlineImage": {"mimeType": "image/png", "width": side, "height": side,
                "data": base64::engine::general_purpose::STANDARD.encode(png)}}),
            );
        }
        "read" | "art" => {
            let id = find_look(req["look"].as_str().unwrap_or_default())?;
            let art = match id.strip_prefix("own:") {
                Some(name) => own_art(name)?,
                None => vendor(&*port, &connection, json!({"op": "looks", "look": id})).await?["looks"][0]["art"]
                    .as_str()
                    .unwrap_or_default()
                    .to_owned(),
            };
            let art = serde_json::from_str::<Value>(&art).unwrap_or(Value::String(art));
            return Ok(json!({"look": id, "art": art}));
        }
        "save_look" => {
            let name = named(req["name"].as_str().unwrap_or_default())?;
            if IDS.contains(&name.to_lowercase().replace([' ', '-'], "_").as_str()) {
                return Err(tr("face.own_name").into());
            }
            if design::path(name)?.is_some() {
                return Err(tr("face.own_name").into());
            }
            let layer = layer(&json!({"art": req["art"]}))?;
            let art = layer["art"].as_str().unwrap_or_default().to_owned();
            // The module reads it first: what it refuses is never kept.
            let (png, _) = drawn(&*port, &connection, req, vec![layer]).await?;
            let write = |ext: &str, bytes: &[u8]| {
                std::fs::create_dir_all(folder())?;
                fileio::replace(&own_file(name, ext), None, |file| {
                    std::io::Write::write_all(file, bytes)
                })
            };
            write("json", art.as_bytes())
                .and_then(|()| write("png", &png))
                .map_err(|error| error.to_string())?;
            crate::host::changed();
            return Ok(json!({"saved": format!("own:{name}")}));
        }
        _ => {}
    }
    let asked = match op {
        "set" | "add" => layers(req)?,
        _ => Vec::new(),
    };
    let faces = match &req["faces"] {
        Value::Null => None,
        faces => Some(
            faces
                .as_u64()
                .filter(|n| (1..=3).contains(n))
                .ok_or_else(|| trf("face.bounds", &[("name", "faces"), ("low", "1"), ("high", "3")]))?,
        ),
    };
    let quality = match &req["quality"] {
        Value::Null => None,
        quality => Some(
            quality
                .as_str()
                .filter(|quality| QUALITIES.contains(quality))
                .ok_or(tr("face.quality.which"))?,
        ),
    };
    let (port, key) = camera(engine, req).await?;
    if matches!(op, "next" | "add" | "set") && state(|s| s.connection != key.0) {
        look_around(engine, &key.0).await?;
    }
    let action = matches!(op, "measure" | "keep_rate" | "catch_up");
    let chosen = ["microphone", "smoothing", "sway", "maxDelayMs", "fixCamera"];
    if action || chosen.iter().any(|field| !req[*field].is_null()) {
        if state(|s| s.connection != key.0) {
            look_around(engine, &key.0).await?;
        }
        if !state(|s| s.supports_timing) {
            return Err(tr("face.timing.update").into());
        }
    }
    if action {
        return timing::action(engine, &*port, &key, op).await;
    }
    let now = |on: &Value| -> Vec<Value> { on["layers"].as_array().cloned().unwrap_or_default() };
    let timed = matches!(op, "status" | "set" | "add") && timing::update(engine, &*port, &key, req).await?;
    if let Some(on) = req["fixCamera"].as_bool() {
        if !timing::fix(engine, &*port, &key, on).await? {
            return Ok(json!({"cancelled": true}));
        }
    }
    if let Some(quality) = quality {
        engine.change(|config| {
            config.face_quality = if quality == QUALITIES[0] { "" } else { quality }.to_owned();
        });
        state(|state| state.quality = quality.to_owned());
        let worn: Vec<Camera> = state(|state| state.on.keys().filter(|on| on.0 == key.0).cloned().collect());
        for camera in worn {
            ask(engine, &*port, &camera, json!({"op": "add", "layers": []})).await?;
        }
    }
    let mut data = match op {
        // Told at once to a camera that has something on. Another hears it with its next look.
        "status" if timed && state(|state| state.on.contains_key(&key)) => json!({"op": "add", "layers": []}),
        "status" => json!({"op": "status"}),
        "set" => json!({"op": "set", "layers": asked}),
        "add" if state(|s| s.standalone) => json!({"op":"add","layers":asked,"replaceGroup":true}),
        "next" if state(|s| s.standalone) => json!({"op":"next","group":req["group"].as_str().unwrap_or_default()}),
        // Compatibility with an older module still loaded until OBS restarts.
        "add" | "next" => {
            let on = now(&ask(engine, &*port, &key, json!({"op": "status"})).await?);
            let new = if op == "add" {
                asked
            } else {
                vec![layer(&json!({"look": following(&on, req)?}))?]
            };
            if new.iter().all(|layer| layer["seconds"].is_number()) {
                json!({"op": "add", "layers": new})
            } else {
                // What goes by itself is left to do so: only the rest is said again.
                let (timed, stay): (Vec<Value>, Vec<Value>) =
                    on.into_iter().partition(|l| l["left"].as_u64().unwrap_or(0) > 0);
                let mut all = over(if op == "next" { vec![] } else { stay }, new);
                all.extend(timed.into_iter().map(|mut layer| {
                    layer["seconds"] = layer["left"].clone();
                    layer
                }));
                json!({"op": "set", "layers": all})
            }
        }
        "remove" => {
            let gone = req["key"].as_str().or_else(|| req["look"].as_str()).unwrap_or_default();
            let gone = find_look(gone).unwrap_or_else(|_| gone.to_owned());
            for key_gone in [format!("{gone}+"), gone.clone()] {
                ask(engine, &*port, &key, json!({"op": "remove", "key": key_gone})).await?;
            }
            ask(engine, &*port, &key, json!({"op": "status"})).await?;
            let bare = state(|state| state.on.get(&key).is_none_or(|on| on.layers.is_empty()));
            if bare && !state(|s| s.standalone) && wanted(engine, &key) == 0 {
                json!({"op": "off"})
            } else {
                json!({"op": "status"})
            }
        }
        "off" => json!({"op": "off"}),
        _ => return Err(tr("face.what").into()),
    };
    if let (Some(faces), true) = (faces, data["op"] != "off") {
        if data["op"] == "status" {
            data = json!({"op": "add", "layers": []});
        }
        data["faces"] = faces.into();
    }
    if matches!(data["op"].as_str(), Some("set" | "add" | "next")) {
        // A trigger that names no camera hears this one from now on.
        let (any, named) = heard(engine, &key.0);
        data["events"] = (any | named.get(&key.1).copied().unwrap_or(0)).into();
    }
    let said = ask(engine, &*port, &key, data).await?;
    // With nothing left on, a camera is followed only for the triggers that name it.
    follow(engine);
    crate::host::changed();
    let mut reply = told(&key, &said);
    let options = timing::options(engine, &key);
    reply["maxDelayMs"] = options.max_delay_ms.into();
    reply["smoothing"] = options.smoothing.into();
    reply["sway"] = options.sway.into();
    reply["fixCamera"] = options.fix.into();
    reply["microphone"] = timing::microphone(&options).map(|mic| mic.0).into();
    Ok(reply)
}

/// The look after the one that is on, in its order in the gallery, within `group` when one is given.
fn following(on: &[Value], req: &Value) -> Result<&'static str, String> {
    let group = req["group"].as_str().unwrap_or_default();
    let looks: Vec<&'static str> = LOOKS
        .iter()
        .filter(|look| group.is_empty() || look.group == group)
        .map(|look| look.id)
        .collect();
    let at = on
        .iter()
        .rev()
        .find_map(|layer| looks.iter().position(|id| layer["look"] == **id));
    let first = looks
        .first()
        .copied()
        .ok_or_else(|| trf("face.no_group", &[("groups", &GROUPS.join(", "))]))?;
    Ok(at.map_or(first, |at| looks[(at + 1) % looks.len()]))
}

#[cfg(test)]
#[path = "face_tests.rs"]
mod tests;

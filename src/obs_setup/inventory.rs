//! What an OBS setup is made of, read from OBS's own files and nothing else: which install, its version,
//! the scene collections and profiles, every file a scene uses, the fonts and plugins it needs, and
//! where its secrets are. Read-only, and secret values never leave this module.

use super::{as_local_path, ini_get, installs, unpack_version, Install};
use crate::agents::Places;
use serde::Serialize;
use serde_json::Value;
use std::path::{Path, PathBuf};

/// A local page's folder is taken whole only up to here; past it, only the page itself.
pub const FOLDER_FILES: usize = 500;
pub const FOLDER_BYTES: u64 = 200 * 1024 * 1024;

#[derive(Clone, Debug, Default, Serialize)]
pub struct Inventory {
    /// The install backed up: the most recently used.
    pub install: Option<Install>,
    /// Every OBS settings folder found.
    pub installs: Vec<Install>,
    pub version: Option<String>,
    /// The collection and profile OBS opens with.
    pub current: Current,
    pub collections: Vec<Collection>,
    pub profiles: Vec<Profile>,
    /// Files in `plugin_config` (not the browser's own profile), `plugin_manager`, `themes`.
    pub plugin_files: Vec<PathBuf>,
    /// Source, filter and transition kinds that don't come with OBS.
    pub plugins: Vec<PluginNeed>,
    /// Modules the newest OBS log says were loaded.
    pub loaded_modules: Vec<String>,
    pub secrets: Vec<Secret>,
}

#[derive(Clone, Debug, Default, Serialize, serde::Deserialize, PartialEq)]
pub struct Current {
    pub collection: String,
    pub profile: String,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Collection {
    pub name: String,
    pub file: PathBuf,
    /// 2 is OBS 31's relative coordinates.
    pub format: u64,
    pub sources: usize,
    pub files: Vec<FileRef>,
    pub fonts: Vec<Font>,
    /// Kinds used that OBS doesn't have built in.
    pub needs: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize, PartialEq)]
pub struct FileRef {
    /// The source (or `source / filter`) that uses it.
    pub source: String,
    pub kind: String,
    /// What it is: Image, Media, Local page, Stinger, LUT, Mask, Script, Text file, Slide show, File.
    pub label: &'static str,
    /// Its exact place in the collection's JSON.
    pub ptr: String,
    pub path: PathBuf,
    /// Written as a `file://` URL.
    pub url: bool,
    pub exists: bool,
    /// A folder: every file in it is used (a slide show, a local page's own folder).
    pub folder: bool,
    pub size: u64,
}

#[derive(Clone, Debug, Default, Serialize, serde::Deserialize, PartialEq, Eq, PartialOrd, Ord)]
pub struct Font {
    pub face: String,
    pub style: String,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Profile {
    pub name: String,
    pub dir: PathBuf,
    pub files: Vec<PathBuf>,
}

#[derive(Clone, Debug, Default, Serialize, serde::Deserialize, PartialEq)]
pub struct PluginNeed {
    pub id: String,
    /// The plugin that adds it, when OBS's plugin manager says.
    pub plugin: Option<String>,
    pub sources: Vec<String>,
}

/// Where a secret is, never its value.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Secret {
    pub file: PathBuf,
    /// A JSON pointer, or `Section/Key` in an INI file.
    pub at: String,
    pub what: &'static str,
}

/// The kinds OBS Studio has built in, on every system.
const BUILT_IN: &[&str] = &[
    "scene",
    "group",
    "image_source",
    "color_source",
    "color_source_v2",
    "color_source_v3",
    "slideshow",
    "slideshow_v2",
    "ffmpeg_source",
    "vlc_source",
    "browser_source",
    "text_ft2_source",
    "text_ft2_source_v2",
    "text_gdiplus",
    "text_gdiplus_v2",
    "text_gdiplus_v3",
    "monitor_capture",
    "window_capture",
    "game_capture",
    "dshow_input",
    "wasapi_input_capture",
    "wasapi_output_capture",
    "wasapi_process_output_capture",
    "xshm_input",
    "xshm_input_v2",
    "xcomposite_input",
    "pipewire-desktop-capture-source",
    "pipewire-window-capture-source",
    "pipewire-screen-capture-source",
    "pipewire-camera-source",
    "v4l2_input",
    "pulse_input_capture",
    "pulse_output_capture",
    "alsa_input_capture",
    "jack_output_capture",
    "jack_input_client",
    "decklink-input",
    "coreaudio_input_capture",
    "coreaudio_output_capture",
    "av_capture_input",
    "av_capture_input_v2",
    "macos-avcapture",
    "macos-avcapture-fast",
    "screen_capture",
    "display_capture",
    "syphon-input",
    "sck_audio_capture",
    "audio_line",
    "mask_filter",
    "mask_filter_v2",
    "crop_filter",
    "gain_filter",
    "color_filter",
    "color_filter_v2",
    "scale_filter",
    "scroll_filter",
    "gpu_delay",
    "color_key_filter",
    "color_key_filter_v2",
    "clut_filter",
    "sharpness_filter",
    "sharpness_filter_v2",
    "chroma_key_filter",
    "chroma_key_filter_v2",
    "async_delay_filter",
    "noise_suppress_filter",
    "noise_suppress_filter_v2",
    "invert_polarity_filter",
    "noise_gate_filter",
    "compressor_filter",
    "limiter_filter",
    "expander_filter",
    "upward_compressor_filter",
    "luma_key_filter",
    "luma_key_filter_v2",
    "basic_eq_filter",
    "hdr_tonemap_filter",
    "vst_filter",
    "nv_greenscreen_filter",
    "nv_audiofx_filter",
    "nv_videofx_filter",
    "cut_transition",
    "fade_transition",
    "swipe_transition",
    "slide_transition",
    "obs_stinger_transition",
    "fade_to_color_transition",
    "wipe_transition",
];

/// What the OBS setup on this computer is made of.
pub fn read(places: &Places) -> Inventory {
    let all = installs(places);
    let mut inv = match all.first() {
        Some(install) => read_install(install),
        None => Inventory::default(),
    };
    inv.installs = all;
    inv
}

/// What one OBS settings folder holds.
pub fn read_install(install: &Install) -> Inventory {
    let root = &install.root;
    let global = std::fs::read_to_string(root.join("global.ini")).unwrap_or_default();
    // OBS 31+ keeps the current ones in user.ini, older ones in global.ini.
    let user = std::fs::read_to_string(root.join("user.ini")).unwrap_or_default();
    let pick = |key: &str| {
        ini_get(&user, "Basic", key)
            .or_else(|| ini_get(&global, "Basic", key))
            .unwrap_or_default()
    };
    let log = newest_log(root);
    let version = ini_get(&global, "General", "LastVersion")
        .and_then(|v| v.parse::<u64>().ok())
        .filter(|v| *v > 0)
        .map(unpack_version)
        .or_else(|| log.as_deref().and_then(log_version));
    let modules = plugin_manager(root);
    let mut inv = Inventory {
        install: Some(install.clone()),
        version,
        current: Current {
            collection: pick("SceneCollection"),
            profile: pick("Profile"),
        },
        loaded_modules: log.as_deref().map(loaded_modules).unwrap_or_default(),
        ..Default::default()
    };
    let mut needs: Vec<PluginNeed> = Vec::new();
    for file in json_files(&install.scenes()) {
        let Ok(text) = std::fs::read_to_string(&file) else {
            continue;
        };
        let Ok(json) = serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')) else {
            continue;
        };
        let collection = collection(&file, &json);
        for (id, source) in kinds(&json) {
            if BUILT_IN.contains(&id.as_str()) {
                continue;
            }
            match needs.iter_mut().find(|n| n.id == id) {
                Some(n) => {
                    if !n.sources.contains(&source) {
                        n.sources.push(source)
                    }
                }
                None => needs.push(PluginNeed {
                    plugin: modules
                        .iter()
                        .find(|(_, ids)| ids.contains(&id))
                        .map(|(name, _)| name.clone()),
                    id,
                    sources: vec![source],
                }),
            }
        }
        inv.collections.push(collection);
    }
    inv.plugins = needs;
    if let Ok(rd) = std::fs::read_dir(install.profiles()) {
        let mut dirs: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
        dirs.sort();
        for dir in dirs {
            let ini = std::fs::read_to_string(dir.join("basic.ini")).unwrap_or_default();
            let name = ini_get(&ini, "General", "Name")
                .unwrap_or_else(|| dir.file_name().unwrap_or_default().to_string_lossy().into_owned());
            let files = walk(&dir, 200, 50 * 1024 * 1024).0;
            let files: Vec<PathBuf> = files.into_iter().filter(|f| keep_config_file(f)).collect();
            for f in &files {
                inv.secrets.extend(file_secrets(f));
            }
            inv.profiles.push(Profile { name, dir, files });
        }
    }
    for part in ["plugin_config", "plugin_manager", "themes"] {
        let dir = root.join(part);
        let (files, _) = walk(&dir, 2000, 100 * 1024 * 1024);
        for f in files {
            let rel = f.strip_prefix(&dir).unwrap_or(&f);
            let first = rel
                .components()
                .next()
                .map(|c| c.as_os_str().to_string_lossy().into_owned());
            // The browser sources' own Chromium profile (cookies, caches) only works on this computer.
            if part == "plugin_config" && first.as_deref() == Some("obs-browser") {
                continue;
            }
            if !keep_config_file(&f) {
                continue;
            }
            inv.secrets.extend(file_secrets(&f));
            inv.plugin_files.push(f);
        }
    }
    inv
}

/// Config files kept: not OBS's own backup copies, caches or logs.
fn keep_config_file(f: &Path) -> bool {
    let name = f.file_name().unwrap_or_default().to_string_lossy().to_ascii_lowercase();
    let cache = f
        .components()
        .any(|c| c.as_os_str().to_string_lossy().to_ascii_lowercase().contains("cache"));
    !(name.ends_with(".bak") || name.ends_with(".tmp") || name.ends_with(".log") || cache)
}

/// The collection files in OBS's scenes folder (not its `.bak`, `.v1` or `.invalid` copies).
pub fn json_files(dir: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| p.is_file() && p.extension().is_some_and(|e| e == "json"))
                .collect()
        })
        .unwrap_or_default();
    out.sort();
    out
}

/// Every file under `dir`, up to `max_files` and `max_bytes`; the second value says whether it
/// stopped early. Links are not followed.
pub fn walk(dir: &Path, max_files: usize, max_bytes: u64) -> (Vec<PathBuf>, bool) {
    let mut out = Vec::new();
    let mut bytes = 0u64;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        let mut entries: Vec<_> = rd.flatten().collect();
        entries.sort_by_key(|e| e.file_name());
        for e in entries {
            let Ok(kind) = e.file_type() else { continue };
            let name = e.file_name();
            if kind.is_dir() {
                if name != ".git" && name != "node_modules" {
                    stack.push(e.path());
                }
            } else if kind.is_file() {
                bytes += e.metadata().map(|m| m.len()).unwrap_or(0);
                if out.len() >= max_files || bytes > max_bytes {
                    return (out, true);
                }
                out.push(e.path());
            }
        }
    }
    (out, false)
}

/// A collection's name, format, sources, files and fonts.
pub fn collection(file: &Path, json: &Value) -> Collection {
    let mut c = Collection {
        name: json["name"]
            .as_str()
            .map(str::to_owned)
            .unwrap_or_else(|| file.file_stem().unwrap_or_default().to_string_lossy().into_owned()),
        file: file.to_path_buf(),
        format: json["version"].as_u64().unwrap_or(1),
        sources: json["sources"].as_array().map_or(0, Vec::len),
        ..Default::default()
    };
    c.files = file_refs(json);
    let mut fonts = Vec::new();
    for (_, item, _) in items(json) {
        let font = &item["settings"]["font"];
        if let Some(face) = font["face"].as_str().filter(|f| !f.is_empty()) {
            let f = Font {
                face: face.into(),
                style: font["style"].as_str().unwrap_or_default().into(),
            };
            if !fonts.contains(&f) {
                fonts.push(f);
            }
        }
    }
    fonts.sort();
    c.fonts = fonts;
    c.needs = kinds(json)
        .into_iter()
        .map(|(id, _)| id)
        .filter(|id| !BUILT_IN.contains(&id.as_str()))
        .fold(Vec::new(), |mut v, id| {
            if !v.contains(&id) {
                v.push(id)
            }
            v
        });
    c
}

/// Every source, group, transition and filter of a collection: its pointer, its JSON and a name to show.
fn items(json: &Value) -> Vec<(String, &Value, String)> {
    let mut out = Vec::new();
    for list in ["sources", "groups", "transitions"] {
        for (i, item) in json[list].as_array().into_iter().flatten().enumerate() {
            let ptr = format!("/{list}/{i}");
            let name = item["name"].as_str().unwrap_or_default().to_owned();
            for (j, filter) in item["filters"].as_array().into_iter().flatten().enumerate() {
                let fname = format!("{name} / {}", filter["name"].as_str().unwrap_or_default());
                out.push((format!("{ptr}/filters/{j}"), filter, fname));
            }
            out.push((ptr, item, name));
        }
    }
    out
}

/// (kind id, source name) for every source, filter and transition.
fn kinds(json: &Value) -> Vec<(String, String)> {
    items(json)
        .into_iter()
        .filter_map(|(_, item, name)| {
            let id = item["versioned_id"].as_str().or(item["id"].as_str())?;
            Some((item["id"].as_str().unwrap_or(id).to_owned(), name))
        })
        .collect()
}

/// What a known setting of a known kind holds.
fn label(kind: &str, key: &str) -> Option<&'static str> {
    Some(match (kind, key) {
        ("image_source", "file") => "Image",
        (k, "value") if k.starts_with("slideshow") => "Slide show",
        ("vlc_source", "value") => "Playlist",
        ("ffmpeg_source", "local_file") => "Media",
        ("browser_source", "local_file" | "url") => "Local page",
        (k, "text_file" | "file") if k.starts_with("text_") => "Text file",
        ("clut_filter", "image_path") => "LUT",
        (k, "image_path") if k.starts_with("mask_filter") => "Mask",
        ("obs_stinger_transition", "path" | "track_matte_path") => "Stinger",
        _ => return None,
    })
}

/// Every file the collection points at: the known fields (found or not) and any other setting holding
/// a path or `file://` URL that exists here.
pub fn file_refs(json: &Value) -> Vec<FileRef> {
    let mut out = Vec::new();
    for (ptr, item, name) in items(json) {
        let kind = item["id"].as_str().unwrap_or_default();
        let settings = &item["settings"];
        // A browser or media source using a URL keeps its old local path: that isn't in use.
        let local_off = matches!(kind, "browser_source" | "ffmpeg_source") && settings["is_local_file"] != true;
        strings(settings, &format!("{ptr}/settings"), &mut |p, key, value| {
            let Some((path, url)) = as_local_path(value) else {
                return;
            };
            let known = label(kind, key);
            if local_off && key == "local_file" {
                return;
            }
            let meta = std::fs::metadata(&path).ok();
            if meta.is_none() && known.is_none() {
                return;
            }
            // A camera or capture card (`/dev/video0`) is a path too, but nothing to copy.
            if meta.as_ref().is_some_and(|m| !m.is_file() && !m.is_dir()) {
                return;
            }
            out.push(FileRef {
                source: name.clone(),
                kind: kind.into(),
                label: known.unwrap_or("File"),
                ptr: p.to_owned(),
                exists: meta.is_some(),
                folder: meta.as_ref().is_some_and(|m| m.is_dir()),
                size: meta.as_ref().filter(|m| m.is_file()).map_or(0, |m| m.len()),
                path,
                url,
            });
        });
    }
    for (i, script) in json["modules"]["scripts-tool"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
    {
        let Some((path, url)) = script["path"].as_str().and_then(as_local_path) else {
            continue;
        };
        let meta = std::fs::metadata(&path).ok();
        out.push(FileRef {
            source: path.file_name().unwrap_or_default().to_string_lossy().into_owned(),
            kind: "script".into(),
            label: "Script",
            ptr: format!("/modules/scripts-tool/{i}/path"),
            exists: meta.is_some(),
            folder: false,
            size: meta.map_or(0, |m| m.len()),
            path,
            url,
        });
    }
    out
}

/// Calls `f(pointer, key, value)` for every string under `v` (an array item's key is its parent's).
fn strings(v: &Value, ptr: &str, f: &mut dyn FnMut(&str, &str, &str)) {
    fn go(v: &Value, ptr: &str, key: &str, f: &mut dyn FnMut(&str, &str, &str)) {
        match v {
            Value::String(s) => f(ptr, key, s),
            Value::Object(o) => {
                for (k, x) in o {
                    go(x, &format!("{ptr}/{}", escape(k)), k, f);
                }
            }
            Value::Array(a) => {
                for (i, x) in a.iter().enumerate() {
                    go(x, &format!("{ptr}/{i}"), key, f);
                }
            }
            _ => {}
        }
    }
    go(v, ptr, "", f);
}

/// A key as a JSON pointer segment.
fn escape(k: &str) -> String {
    k.replace('~', "~0").replace('/', "~1")
}

/// Every kind the plugin manager (OBS 32+) says its plugins add; `None` without one.
pub fn plugin_ids(root: &Path) -> Option<Vec<String>> {
    root.join("plugin_manager")
        .join("modules.json")
        .is_file()
        .then(|| plugin_manager(root).into_iter().flat_map(|(_, ids)| ids).collect())
}

/// The modules OBS 32+'s plugin manager lists, with the kinds each adds.
fn plugin_manager(root: &Path) -> Vec<(String, Vec<String>)> {
    let Ok(text) = std::fs::read_to_string(root.join("plugin_manager").join("modules.json")) else {
        return Vec::new();
    };
    let Ok(v) = serde_json::from_str::<Value>(&text) else {
        return Vec::new();
    };
    let list = v.as_array().or(v["modules"].as_array()).cloned().unwrap_or_default();
    list.iter()
        .map(|m| {
            let name = m["display_name"]
                .as_str()
                .or(m["module_name"].as_str())
                .unwrap_or_default()
                .to_owned();
            let mut ids = Vec::new();
            for key in ["sources", "outputs", "encoders", "services"] {
                for id in m[key].as_array().into_iter().flatten() {
                    if let Some(id) = id.as_str().or(id["id"].as_str()) {
                        ids.push(id.to_owned());
                    }
                }
            }
            (name, ids)
        })
        .collect()
}

/// The newest OBS log's text.
fn newest_log(root: &Path) -> Option<String> {
    let rd = std::fs::read_dir(root.join("logs")).ok()?;
    let newest = rd
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "txt"))
        .max_by_key(|e| e.metadata().and_then(|m| m.modified()).ok())?;
    // A log can be long: its first part has the version and the modules.
    let bytes = std::fs::read(newest.path()).ok()?;
    Some(String::from_utf8_lossy(&bytes[..bytes.len().min(512 * 1024)]).into_owned())
}

/// A log line's text, without its time.
fn log_text(line: &str) -> &str {
    let t = line.trim_start();
    match t.find(": ") {
        Some(i) if t[..i].bytes().all(|b| b.is_ascii_digit() || b == b':' || b == b'.') => &t[i + 2..],
        _ => t,
    }
}

/// "OBS 33.0.3 (linux)" from the log.
pub fn log_version(log: &str) -> Option<String> {
    log.lines().map(log_text).find_map(|l| {
        let rest = l.trim().strip_prefix("OBS ")?;
        let v = rest.split_whitespace().next()?;
        v.chars()
            .next()?
            .is_ascii_digit()
            .then(|| v.trim_start_matches('v').to_owned())
    })
}

/// The module files under the log's "Loaded Modules:".
pub fn loaded_modules(log: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut lines = log.lines().map(log_text);
    if lines.by_ref().any(|l| l.trim() == "Loaded Modules:") {
        for l in lines {
            let m = l.trim();
            if m.is_empty() || m.contains(' ') || m.starts_with('-') || m.ends_with(':') {
                break;
            }
            out.push(m.to_owned());
        }
    }
    out
}

/// Whether a key of OBS's or a plugin's settings holds a secret.
pub fn secret_key(key: &str, value: &str) -> bool {
    let l = key.to_ascii_lowercase();
    crate::secrets::is_secret(key)
        || matches!(l.as_str(), "stream_key" | "streamkey" | "bearer_token")
        || (l == "key" && !value.starts_with("OBS_KEY_"))
}

fn what(key: &str) -> &'static str {
    let l = key.to_ascii_lowercase();
    if l.contains("password") {
        "password"
    } else if l.contains("key") {
        "stream key"
    } else {
        "login"
    }
}

/// The secrets of a JSON value: (pointer, key, value). `take` empties them in `v`.
pub fn json_secrets(v: &mut Value, take: bool) -> Vec<(String, String, String)> {
    fn go(v: &mut Value, ptr: &str, take: bool, out: &mut Vec<(String, String, String)>) {
        match v {
            Value::Object(o) => {
                for (k, x) in o.iter_mut() {
                    let p = format!("{ptr}/{}", escape(k));
                    match x {
                        Value::String(s) if !s.is_empty() && secret_key(k, s) => {
                            out.push((p, k.clone(), if take { std::mem::take(s) } else { s.clone() }));
                        }
                        _ => go(x, &p, take, out),
                    }
                }
            }
            Value::Array(a) => {
                for (i, x) in a.iter_mut().enumerate() {
                    go(x, &format!("{ptr}/{i}"), take, out);
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    go(v, "", take, &mut out);
    out
}

/// The secrets of an INI file: (section, key, value).
pub fn ini_secrets(text: &str) -> Vec<(String, String, String)> {
    let mut out = Vec::new();
    let mut section = String::new();
    for line in text.lines() {
        let line = line.trim().trim_start_matches('\u{feff}');
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            section = name.to_owned();
        } else if let Some((k, v)) = line.split_once('=') {
            let (k, v) = (k.trim(), v.trim());
            if !v.is_empty() && crate::secrets::is_secret(k) {
                out.push((section.clone(), k.to_owned(), v.to_owned()));
            }
        }
    }
    out
}

/// Where the secrets of one settings file are.
pub fn file_secrets(file: &Path) -> Vec<Secret> {
    let ext = file
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase();
    let Ok(text) = std::fs::read_to_string(file) else {
        return Vec::new();
    };
    match ext.as_str() {
        "json" => serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}'))
            .map(|mut v| {
                json_secrets(&mut v, false)
                    .into_iter()
                    .map(|(at, key, _)| Secret {
                        file: file.to_path_buf(),
                        at,
                        what: what(&key),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        "ini" => ini_secrets(&text)
            .into_iter()
            .map(|(section, key, _)| Secret {
                file: file.to_path_buf(),
                what: what(&key),
                at: format!("{section}/{key}"),
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// The font file a face and style use here, when it was installed by the user (fonts that come with
/// the system are there on any computer). Asks fontconfig on Linux.
pub fn user_font_file(font: &Font, fonts_dir: &Path) -> Option<PathBuf> {
    if cfg!(windows) || cfg!(target_os = "macos") {
        return None;
    }
    let pattern = if font.style.is_empty() {
        font.face.clone()
    } else {
        format!("{}:style={}", font.face, font.style)
    };
    let out = std::process::Command::new("fc-match")
        .args(["-f", "%{file}", &pattern])
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    let file = PathBuf::from(String::from_utf8_lossy(&out.stdout).trim());
    (file.starts_with(fonts_dir) && file.is_file()).then_some(file)
}

/// The font families installed here, lowercase; `None` when that can't be asked.
pub fn installed_families() -> Option<Vec<String>> {
    if cfg!(windows) || cfg!(target_os = "macos") {
        return None;
    }
    let out = std::process::Command::new("fc-list")
        .args([":", "family"])
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    Some(
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .flat_map(|l| l.split(','))
            .map(|f| f.trim().to_lowercase())
            .filter(|f| !f.is_empty())
            .collect(),
    )
}

/// The inventory as MCP and the Doctor give it: counts, and no secret values.
pub fn report(inv: &Inventory) -> Value {
    let missing: Vec<Value> = inv
        .collections
        .iter()
        .flat_map(|c| {
            c.files.iter().filter(|f| !f.exists).map(move |f| {
                serde_json::json!({"collection": c.name, "source": f.source, "label": f.label, "path": f.path})
            })
        })
        .collect();
    serde_json::json!({
        "found": inv.install.is_some(),
        "install": inv.install,
        "installs": inv.installs,
        "version": inv.version,
        "current": inv.current,
        "collections": inv.collections,
        "profiles": inv.profiles,
        "pluginFiles": inv.plugin_files.len(),
        "plugins": inv.plugins,
        "loadedModules": inv.loaded_modules,
        "secrets": inv.secrets,
        "missingFiles": missing,
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::obs_setup::tests::{places, scratch};
    use serde_json::json;

    /// A fake OBS setup in `dir`: one collection using real files, a profile with a stream key and
    /// tokens, the websocket's password, a plugin's kind and a log.
    pub fn fake_obs(dir: &Path) -> Places {
        let p = places(dir);
        let root = p.config.join("obs-studio");
        let pics = p.home.join("Pictures");
        let page = p.home.join("Overlays").join("alerts");
        std::fs::create_dir_all(page.join("img")).unwrap();
        std::fs::create_dir_all(&pics).unwrap();
        std::fs::write(pics.join("frame.png"), b"\x89PNG fake picture").unwrap();
        std::fs::write(page.join("index.html"), "<img src=img/a.png>").unwrap();
        std::fs::write(page.join("img").join("a.png"), b"\x89PNG a").unwrap();
        let videos = p.home.join("Videos");
        std::fs::create_dir_all(&videos).unwrap();
        std::fs::write(videos.join("stinger.webm"), vec![7u8; 300_000]).unwrap();
        let collection = json!({
            "name": "Main", "version": 2, "current_scene": "Live",
            "sources": [
                {"id": "image_source", "versioned_id": "image_source", "name": "Frame",
                 "settings": {"file": pics.join("frame.png")}},
                {"id": "browser_source", "versioned_id": "browser_source", "name": "Alerts",
                 "settings": {"is_local_file": true, "local_file": page.join("index.html"), "url": "https://x"}},
                {"id": "browser_source", "versioned_id": "browser_source", "name": "Old",
                 "settings": {"is_local_file": false, "local_file": "/gone/old.html", "url": "https://y"}},
                {"id": "ffmpeg_source", "versioned_id": "ffmpeg_source", "name": "Intro",
                 "settings": {"is_local_file": true, "local_file": "/gone/intro.mp4"}},
                {"id": "text_ft2_source", "versioned_id": "text_ft2_source_v2", "name": "Title",
                 "settings": {"font": {"face": "Inter", "style": "Bold", "size": 48}, "text": "Hi"}},
                {"id": "scene", "versioned_id": "scene", "name": "Live", "settings": {"items": []},
                 "filters": [{"id": "shader_filter", "name": "Glow",
                              "settings": {"shader_file_name": p.home.join("Overlays/alerts/index.html")}}]},
            ],
            "transitions": [{"id": "obs_stinger_transition", "name": "Sting",
                             "settings": {"path": videos.join("stinger.webm")}}],
            "modules": {"scripts-tool": []}
        });
        let scenes = root.join("basic").join("scenes");
        std::fs::create_dir_all(&scenes).unwrap();
        std::fs::write(
            scenes.join("Main.json"),
            serde_json::to_string_pretty(&collection).unwrap(),
        )
        .unwrap();
        std::fs::write(scenes.join("Main.json.bak"), "{}").unwrap();
        let profile = root.join("basic").join("profiles").join("Main");
        std::fs::create_dir_all(&profile).unwrap();
        std::fs::write(
            profile.join("basic.ini"),
            "[General]\nName=Main\n\n[Twitch]\nToken=tok-secret\nRefreshToken=ref-secret\n[Panels]\nCookieId=ABC\n",
        )
        .unwrap();
        std::fs::write(
            profile.join("service.json"),
            r#"{"type":"rtmp_common","settings":{"service":"Twitch","key":"live_secret_key"}}"#,
        )
        .unwrap();
        let ws = root.join("plugin_config").join("obs-websocket");
        std::fs::create_dir_all(&ws).unwrap();
        std::fs::write(
            ws.join("config.json"),
            r#"{"server_enabled":true,"server_password":"ws-secret"}"#,
        )
        .unwrap();
        let browser = root.join("plugin_config").join("obs-browser");
        std::fs::create_dir_all(&browser).unwrap();
        std::fs::write(browser.join("Cookies"), "cookie jar").unwrap();
        std::fs::write(
            root.join("global.ini"),
            format!("[General]\nLastVersion={}\n", (33u64 << 24) | 3),
        )
        .unwrap();
        std::fs::write(root.join("user.ini"), "[Basic]\nProfile=Main\nSceneCollection=Main\n").unwrap();
        std::fs::create_dir_all(root.join("plugin_manager")).unwrap();
        std::fs::write(
            root.join("plugin_manager").join("modules.json"),
            r#"{"modules":[{"module_name":"obs-shaderfilter","display_name":"Shaderfilter","sources":["shader_filter"]}]}"#,
        )
        .unwrap();
        std::fs::create_dir_all(root.join("logs")).unwrap();
        std::fs::write(
            root.join("logs").join("2026-12-13 10-00-00.txt"),
            "10:00:00.000: OBS 33.0.3 (linux)\n10:00:01.000: Loaded Modules:\n10:00:01.000:     obs-browser.so\n10:00:01.000:     obs-shaderfilter.so\n10:00:01.000: ---------------------------------\n",
        )
        .unwrap();
        p
    }

    #[test]
    fn the_inventory_finds_files_fonts_plugins_and_secrets_without_values() {
        let d = scratch("inventory");
        let p = fake_obs(&d);
        let inv = read(&p);
        assert_eq!(
            inv.install.as_ref().unwrap().kind,
            if cfg!(windows) { "windows" } else { "native" }
        );
        assert_eq!(inv.version.as_deref(), Some("33.0.3"));
        assert_eq!(
            inv.current,
            Current {
                collection: "Main".into(),
                profile: "Main".into()
            }
        );
        assert_eq!(inv.collections.len(), 1, "the .bak copy is not a collection");
        let c = &inv.collections[0];
        assert_eq!((c.name.as_str(), c.format), ("Main", 2));
        let found: Vec<(&str, &str, bool)> = c.files.iter().map(|f| (f.source.as_str(), f.label, f.exists)).collect();
        assert!(found.contains(&("Frame", "Image", true)), "{found:?}");
        assert!(found.contains(&("Alerts", "Local page", true)), "{found:?}");
        assert!(
            found.contains(&("Intro", "Media", false)),
            "a missing known file is reported: {found:?}"
        );
        assert!(found.contains(&("Sting", "Stinger", true)), "{found:?}");
        // Any setting holding an existing path counts, even a plugin's unknown key.
        assert!(found.contains(&("Live / Glow", "File", true)), "{found:?}");
        assert!(
            !found.iter().any(|f| f.0 == "Old"),
            "a source on a URL keeps no local file"
        );
        assert_eq!(
            c.fonts,
            vec![Font {
                face: "Inter".into(),
                style: "Bold".into()
            }]
        );
        assert_eq!(c.needs, vec!["shader_filter".to_owned()]);
        assert_eq!(inv.plugins[0].plugin.as_deref(), Some("Shaderfilter"));
        assert_eq!(inv.loaded_modules, vec!["obs-browser.so", "obs-shaderfilter.so"]);
        assert_eq!(inv.profiles[0].name, "Main");
        assert!(!inv
            .plugin_files
            .iter()
            .any(|f| f.to_string_lossy().contains("obs-browser")));
        let at: Vec<&str> = inv.secrets.iter().map(|s| s.at.as_str()).collect();
        assert!(
            at.contains(&"Twitch/Token") && at.contains(&"Twitch/RefreshToken"),
            "{at:?}"
        );
        assert!(
            at.contains(&"/settings/key") && at.contains(&"/server_password"),
            "{at:?}"
        );
        assert!(!at.contains(&"Panels/CookieId"));
        let text = report(&inv).to_string();
        for secret in ["tok-secret", "ref-secret", "live_secret_key", "ws-secret"] {
            assert!(!text.contains(secret), "{secret} leaked");
        }
        assert!(text.contains("intro.mp4"), "missing files are listed");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn installs_are_found_where_each_kind_keeps_them() {
        let d = scratch("installs");
        let p = places(&d);
        let flatpak = p.home.join(".var/app/com.obsproject.Studio/config/obs-studio");
        let snap = p.home.join("snap/obs-studio/current/.config/obs-studio");
        for root in [&flatpak, &snap] {
            std::fs::create_dir_all(root.join("basic")).unwrap();
        }
        let kinds: Vec<String> = installs(&p).into_iter().map(|i| i.kind).collect();
        assert!(
            kinds.contains(&"flatpak".into()) && kinds.contains(&"snap".into()),
            "{kinds:?}"
        );
        assert!(read(&places(&d.join("nothing"))).install.is_none());
        // OBS 31's custom locations move the scenes elsewhere.
        let elsewhere = d.join("elsewhere");
        std::fs::create_dir_all(elsewhere.join("obs-studio/basic/scenes")).unwrap();
        std::fs::write(
            flatpak.join("global.ini"),
            format!("[Locations]\nSceneCollections={}\n", elsewhere.display()),
        )
        .unwrap();
        let i = Install {
            kind: "flatpak".into(),
            root: flatpak.clone(),
            exe: None,
        };
        assert_eq!(i.scenes(), elsewhere.join("obs-studio/basic/scenes"));
        assert_eq!(i.profiles(), flatpak.join("basic/profiles"));
        let _ = std::fs::remove_dir_all(d);
    }

    /// A capture card's setting is a path that exists, but reading it as a file fails the whole copy.
    #[cfg(unix)]
    #[test]
    fn a_camera_is_not_a_file_to_copy() {
        let here = std::env::current_exe().unwrap();
        let collection = json!({"sources": [
            {"name": "Camera", "id": "v4l2_input", "settings": {"device_id": "/dev/null"}},
            {"name": "Logo", "id": "image_source", "settings": {"file": here}},
        ]});
        let found: Vec<String> = file_refs(&collection).into_iter().map(|f| f.source).collect();
        assert_eq!(found, ["Logo"]);
    }

    #[test]
    fn secrets_are_found_by_key_and_kept_out_of_hotkeys() {
        let mut v = json!({"settings": {"key": "abc", "server": "rtmp://x"}, "hotkeys": [{"key": "OBS_KEY_A"}],
            "outputs": [{"stream_key": "s2", "name": "Yt"}], "server_password": "", "accessToken": "t"});
        let found = json_secrets(&mut v, true);
        let mut at: Vec<&str> = found.iter().map(|f| f.0.as_str()).collect();
        at.sort();
        assert_eq!(at, vec!["/accessToken", "/outputs/0/stream_key", "/settings/key"]);
        assert_eq!(v["settings"]["key"], "");
        assert_eq!(v["hotkeys"][0]["key"], "OBS_KEY_A");
        assert_eq!(log_version("12:00:00.000: OBS 32.0.1 (linux)"), Some("32.0.1".into()));
    }
}

//! OBS's scene transitions: which one is used, how long it takes, the one a scene has of its own, and
//! stingers drawn here (`crate::stinger`) and added to OBS.
//!
//! OBS's own connection can pick a transition and change its time, but not add, remove or set up one:
//! those need the Streamerz module in OBS.
use super::*;
use crate::stinger;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[path = "transitions/vertical.rs"]
pub(super) mod vertical;

/// The kind of a stinger, in OBS.
const STINGER: &str = "obs_stinger_transition";
/// Transitions as a person names them, and OBS's ids of them.
const KINDS: [(&str, &str); 9] = [
    ("cut", "cut_transition"),
    ("fade", "fade_transition"),
    ("fade_to_color", "fade_to_color_transition"),
    ("slide", "slide_transition"),
    ("swipe", "swipe_transition"),
    ("wipe", "wipe_transition"),
    ("stinger", STINGER),
    ("move", "move_transition"),
    ("shader", "shader_transition"),
];
/// The longest side of a stinger: OBS stretches it over a larger canvas.
const SIDE: u32 = 1920;
/// Scenes asked for a transition of their own.
const SCENES: usize = 64;
/// The largest logo or sound read.
const FILE: u64 = 16_000_000;

/// The transition a scene uses instead of the picked one (by name), and its time in milliseconds.
pub(super) type Own = (Option<String>, Option<u64>);

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Timing {
    /// None when the picked one takes its own time, as a stinger does.
    pub ms: Option<u64>,
    pub fixed: bool,
    pub own: BTreeMap<String, Own>,
}

type Read = (u64, Vec<String>, BTreeMap<String, Own>);

thread_local! {
    // OBS never tells when a scene's own transition changes: read once for these scenes, and on Refresh.
    static OWN: RefCell<HashMap<String, Read>> = RefCell::default();
    static MADE: RefCell<Option<BTreeMap<String, Value>>> = const { RefCell::new(None) };
    static DRAWING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The scenes' own transitions are read again at the next reading.
pub(super) fn forget(conn: &str) {
    OWN.with_borrow_mut(|own| own.remove(conn));
}

/// Reads the transitions into a new reading of the studio.
pub(super) async fn read(port: &dyn ObsPort, conn: &str, s: &mut Snap) {
    let (list, current) = tokio::join!(
        ask(port, conn, "GetSceneTransitionList", json!({})),
        ask(port, conn, "GetCurrentSceneTransition", json!({}))
    );
    let Ok(v) = list else {
        return;
    };
    s.transition = v["currentSceneTransitionName"].as_str().map(str::to_owned);
    s.transitions = v["transitions"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|t| {
            Some((
                t["transitionName"].as_str()?.to_owned(),
                t["transitionKind"].as_str().unwrap_or_default().to_owned(),
            ))
        })
        .collect();
    if let Ok(v) = current {
        s.timing.ms = v["transitionDuration"].as_u64();
        s.timing.fixed = v["transitionFixed"] == true;
    }
    let known = OWN.with_borrow(|own| {
        let (generation, scenes, found) = own.get(conn)?;
        (*generation == s.generation && *scenes == s.scenes).then(|| found.clone())
    });
    s.timing.own = match known {
        Some(own) => own,
        None => {
            let scenes = s.scenes.iter().take(SCENES);
            let asked = scenes.map(|scene| {
                let data = json!({"sceneName": scene});
                async move {
                    let v = ask(port, conn, "GetSceneSceneTransitionOverride", data).await.ok()?;
                    let found = (
                        v["transitionName"].as_str().map(str::to_owned),
                        v["transitionDuration"].as_u64(),
                    );
                    (found != (None, None)).then(|| (scene.clone(), found))
                }
            });
            let found = futures_util::future::join_all(asked).await;
            let own: BTreeMap<_, _> = found.into_iter().flatten().collect();
            OWN.with_borrow_mut(|all| all.insert(conn.to_owned(), (s.generation, s.scenes.clone(), own.clone())));
            own
        }
    };
}

/// What the window and assistants see of them.
pub(super) fn model(engine: &Engine, conn: &Conn, snap: &Snap, module: &Value) -> Value {
    let made = made();
    let list: Vec<Value> = snap
        .transitions
        .iter()
        .map(|(name, kind)| {
            let look = made.get(name).filter(|_| kind == STINGER);
            json!({"id": oid("t", &[name]), "name": name, "kind": kind, "kindLabel": kind_label(kind),
                "current": snap.transition.as_ref() == Some(name), "made": look.is_some(),
                "look": look.map(form_values)})
        })
        .collect();
    let own: Map<String, Value> = snap
        .timing
        .own
        .iter()
        .map(|(scene, (name, ms))| {
            (
                oid("s", &[scene]),
                json!({"transitionId": name.as_deref().map(|n| oid("t", &[n])), "ms": ms}),
            )
        })
        .collect();
    json!({"list": list, "ms": snap.timing.ms, "fixed": snap.timing.fixed, "scenes": own,
        "canAdd": module["transitions"] == true && conn.local, "local": conn.local,
        "vertical": vertical::model(engine, snap),
        "fields": if conn.local { fields(engine) } else { json!([]) },
        "fileFields": [
            {"key":"name","label":tr("studio.new_name"),"value":"","widget":{"kind":"text"}},
            {"key":"path","label":tr("transitions.video"),"value":"","widget":{"kind":"text"},"browse":"file",
                "tip":tr("transitions.video_tip")},
            {"key":"cutMs","label":tr("transitions.cut"),"value":"500","widget":{"kind":"text"},
                "tip":tr("transitions.cut_tip")}]})
}

fn kind_label(kind: &str) -> String {
    let id = KINDS.iter().find(|(_, id)| *id == kind).map_or("other", |(id, _)| id);
    crate::i18n::lookup(&format!("transitions.kind.{id}"))
        .unwrap_or_default()
        .to_owned()
}

/// What a stinger was made with, by the keys of the form that changes it.
fn form_values(look: &Value) -> Value {
    let colours = colours(look).unwrap_or(COLOURS.map(str::to_owned));
    let mut values = json!({"colour1": colours[0], "colour2": colours[1], "colour3": colours[2],
        "seconds": seconds(look).to_string(), "own": look["html"] == true});
    for key in ["text", "logo", "sound"] {
        values[key] = look[key].as_str().unwrap_or_default().into();
    }
    // The form picks by place.
    values["style"] = stinger::styles().position(|id| look["style"] == id).unwrap_or(0).into();
    values
}

/// The form a new stinger is made with.
fn fields(engine: &Engine) -> Value {
    let config = engine.config();
    let styles: Vec<&str> = stinger::styles()
        .map(|id| crate::i18n::lookup(&format!("transitions.style.{id}")).unwrap_or(id))
        .collect();
    let files = |accept: &str| -> Vec<Value> {
        crate::groups::all(&config)
            .iter()
            .flat_map(|group| {
                crate::groups::meta(&config, group)
                    .files
                    .into_iter()
                    .filter(|f| crate::groups::accepts_file(accept, &f.name))
                    .map(|f| format!("{group}/{}", f.name))
                    .collect::<Vec<_>>()
            })
            .map(|file| json!({"id": file, "label": file}))
            .collect()
    };
    let mut sounds = vec![json!({"id": "", "label": tr("transitions.no_sound")})];
    sounds.extend(crate::sound::pack::choices());
    sounds.extend(files("sound"));
    let mut logos = vec![json!({"id": "", "label": tr("transitions.no_logo")})];
    logos.extend(files("image"));
    let colour = |key: &str, label: &str, value: &str| json!({"key":key,"label":label,"value":value,"widget":{"kind":"color"},"line":10});
    json!([
        {"key":"name","label":tr("studio.new_name"),"value":"","widget":{"kind":"text"}},
        {"key":"style","label":tr("transitions.look"),"value":0,"widget":{"kind":"pick","options":styles}},
        colour("colour1", tr("transitions.colour1"), COLOURS[0]),
        colour("colour2", tr("transitions.colour2"), COLOURS[1]),
        colour("colour3", tr("transitions.colour3"), COLOURS[2]),
        {"key":"text","label":tr("transitions.text"),"value":"","widget":{"kind":"text"},"tip":tr("transitions.text_tip")},
        {"key":"logo","label":tr("transitions.logo"),"value":"","widget":{"kind":"text"},"choices":logos,"other":true,"browse":"image"},
        {"key":"sound","label":tr("transitions.sound"),"value":"sounds/whoosh.wav","widget":{"kind":"text"},"choices":sounds,"other":true,"browse":"file"},
        {"key":"seconds","label":tr("transitions.seconds"),"value":"1.2","widget":{"kind":"text"}},
        {"key":"use","label":tr("transitions.use_now"),"value":true,"widget":{"kind":"bool"}}
    ])
}

const COLOURS: [&str; 3] = ["#17171c", "#7c5cff", "#ffffff"];

/// `colours` as a list, or the form's three fields.
fn colours(v: &Value) -> Option<[String; 3]> {
    let one = |i: usize| {
        v["colours"][i]
            .as_str()
            .or_else(|| v["colors"][i].as_str())
            .or_else(|| v[format!("colour{}", i + 1)].as_str())
            .map(str::to_owned)
    };
    Some([one(0)?, one(1)?, one(2)?])
}

fn seconds(v: &Value) -> f64 {
    number(&v["seconds"]).unwrap_or(1.2).clamp(0.4, 6.)
}

/// A number, or one typed in a form.
fn number(v: &Value) -> Option<f64> {
    v.as_f64()
        .or_else(|| v.as_str()?.trim().replace(',', ".").parse().ok())
        .filter(|n| n.is_finite())
}

/// Where the stingers are kept: OBS plays the file from there.
fn folder() -> PathBuf {
    crate::lasting_folder("stingers")
}

fn folder_of(name: &str) -> PathBuf {
    use sha2::Digest;
    let mut plain: String = name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .take(40)
        .collect();
    plain = plain.trim_matches('-').to_owned();
    // Two names that look alike as a folder stay apart.
    let id = crate::fmt::hex(&sha2::Sha256::digest(name.as_bytes())[..4]);
    folder().join(if plain.is_empty() { id } else { format!("{plain}-{id}") })
}

/// The stingers made here, by name: read from the disk once.
fn made() -> BTreeMap<String, Value> {
    MADE.with_borrow_mut(|made| {
        made.get_or_insert_with(|| {
            let found = std::fs::read_dir(folder()).into_iter().flatten().flatten();
            found
                .filter_map(|e| {
                    let look: Value =
                        serde_json::from_slice(&std::fs::read(e.path().join("stinger.json")).ok()?).ok()?;
                    Some((look["name"].as_str()?.to_owned(), look))
                })
                .collect()
        })
        .clone()
    })
}

/// A transition by its id or its name.
fn transition(snap: &Snap, wanted: &str) -> Option<(String, String)> {
    let mut all = snap.transitions.iter();
    all.find(|(name, _)| oid("t", &[name]) == wanted || name == wanted)
        .cloned()
}

fn scene(snap: &Snap, wanted: &str) -> Option<String> {
    scene_name(snap, wanted).or_else(|| snap.scenes.iter().find(|name| *name == wanted).cloned())
}

fn unknown(name: &str) -> String {
    trf("transitions.unknown", &[("name", name)])
}

fn milliseconds(v: &Value) -> Result<Option<u64>, String> {
    if v.is_null() || v.as_str().is_some_and(|t| t.trim().is_empty()) {
        return Ok(None);
    }
    number(v)
        .filter(|ms| (50. ..=20_000.).contains(ms))
        .map(|ms| Some(ms.round() as u64))
        .ok_or_else(|| tr("transitions.bad_time").into())
}

/// `transition.*`: `list`, `use`, `duration`, `scene`, `set`, `remove`, `preview` and `stinger`. With
/// `canvas` "vertical", `use` and `remove` are for the vertical canvas alone.
pub(super) async fn run(
    engine: &Rc<Engine>,
    conn: &str,
    action: &str,
    item: &str,
    value: &Value,
) -> Result<Value, String> {
    let port = connected(engine, conn)?;
    let port = port.as_ref();
    let failed = |_| tr("studio.failed").to_owned();
    if snap(conn).is_none() {
        // An assistant can come before the Stream page was ever opened.
        refresh(engine).await;
    }
    let snap = snap(conn).ok_or_else(|| tr("studio.changed").to_owned())?;
    // The transition meant: by its row, or named.
    let wanted = [item, value["name"].as_str().unwrap_or_default()]
        .into_iter()
        .find(|w| !w.is_empty())
        .unwrap_or_default();
    let follows = vertical::follows(engine, &snap);
    let alone = value["canvas"] == "vertical";
    match action {
        "transition.list" => return list(engine, port, conn, &snap).await,
        "transition.use" if alone => {
            // One of the vertical list, or one of OBS's that goes there now.
            let there = snap.tall.iter().flat_map(|t| &t.names);
            let name = there
                .clone()
                .find(|n| *n == wanted || oid("t", &[n]) == wanted)
                .cloned()
                .or_else(|| transition(&snap, wanted).map(|(name, _)| name))
                .ok_or_else(|| unknown(wanted))?;
            vertical::share(engine, port, conn, &snap, &name, true).await?;
        }
        "transition.use" => {
            let (name, _) = transition(&snap, wanted).ok_or_else(|| unknown(wanted))?;
            pick(port, conn, &name).await?;
            if follows {
                vertical::also(vertical::share(engine, port, conn, &snap, &name, true).await);
            }
        }
        "transition.duration" => {
            if snap.timing.fixed {
                return Err(tr("transitions.fixed").into());
            }
            let ms = milliseconds(&value["ms"])?.ok_or(tr("transitions.bad_time"))?;
            let data = json!({"transitionDuration": ms});
            ask(port, conn, "SetCurrentSceneTransitionDuration", data)
                .await
                .map_err(failed)?;
        }
        "transition.scene" => {
            let wanted = value["scene"].as_str().unwrap_or(item);
            // One of the main canvas, else one of the vertical canvas by OBS's id.
            let main = scene(&snap, wanted);
            let tall = match (&main, snap.portrait.as_deref()) {
                (None, Some(p)) => scene(p, wanted).and_then(|name| links::uuid(p, &name).map(str::to_owned)),
                _ => None,
            };
            if main.is_none() && tall.is_none() {
                return Err(tr("studio.link_no_scene").into());
            }
            // What isn't said stays as it is.
            let now = match (&main, &tall) {
                (Some(scene), _) => snap.timing.own.get(scene),
                (_, tall) => tall.as_ref().and_then(|id| snap.tall.as_ref()?.own.get(id)),
            };
            let now = now.cloned().unwrap_or_default();
            let chosen = ["transitionId", "transition", "name"]
                .iter()
                .find_map(|key| value.get(*key));
            let name = match chosen {
                None => now.0,
                Some(v) => match v.as_str().filter(|n| !n.is_empty()) {
                    None => None,
                    Some(n) => Some(transition(&snap, n).ok_or_else(|| unknown(n))?.0),
                },
            };
            let ms = match value.get("ms") {
                Some(ms) => milliseconds(ms)?,
                None if name.is_none() => None,
                None => now.1,
            };
            let own = (name, ms);
            match (main, tall) {
                (_, Some(uuid)) => vertical::scene(engine, port, conn, &snap, &uuid, &own).await?,
                (scene, None) => {
                    let data = json!({"sceneName": scene, "transitionName": own.0, "transitionDuration": own.1});
                    ask(port, conn, "SetSceneSceneTransitionOverride", data)
                        .await
                        .map_err(failed)?;
                    forget(conn);
                    let linked = scene.filter(|_| follows).and_then(|s| vertical::linked(&snap, &s));
                    if let Some(uuid) = linked {
                        vertical::also(vertical::scene(engine, port, conn, &snap, &uuid, &own).await);
                    }
                }
            }
        }
        "transition.set" => {
            let name = named(value, item, &snap)?;
            let wanted = value["kind"].as_str().unwrap_or_default();
            let kind = KINDS.iter().find(|(id, _)| *id == wanted).map_or(wanted, |(_, id)| id);
            let mut settings = value["settings"].clone();
            if !settings.is_object() {
                settings = json!({});
            }
            let file = value["path"].as_str().or(settings["path"].as_str()).map(str::to_owned);
            if let Some(file) = file {
                if !Path::new(&file).is_absolute() || !Path::new(&file).is_file() {
                    return Err(trf("transitions.no_file", &[("file", &file)]));
                }
                settings["path"] = file.into();
                settings["tp_type"] = settings["tp_type"].as_u64().unwrap_or(0).into();
            }
            if let Some(ms) = milliseconds(&value["cutMs"])? {
                settings["transition_point"] = ms.into();
            }
            let kind = if kind.is_empty() && settings["path"].is_string() {
                STINGER
            } else {
                kind
            };
            set(port, conn, &snap, &name, kind, settings.clone()).await?;
            let picked = value["use"] == true;
            if picked {
                pick(port, conn, &name).await?;
            }
            if follows {
                vertical::also(vertical::set(port, conn, &snap, &name, &settings, picked).await);
            }
        }
        "transition.remove" => {
            require_confirmation(value)?;
            if alone {
                vertical::remove(port, conn, &snap, wanted).await?;
            } else {
                let (name, _) = transition(&snap, wanted).ok_or_else(|| unknown(wanted))?;
                told(module::call(port, conn, "transition_remove", json!({"name": name})).await)?;
                let there = snap.tall.iter().any(|t| t.names.contains(&name));
                if follows && there {
                    vertical::also(vertical::remove(port, conn, &snap, &name).await);
                }
            }
        }
        "transition.stinger" => {
            let local = connections(engine).iter().any(|c| c.id == conn && c.local);
            let made = make(engine, port, conn, &snap, local, item, value).await?;
            refresh(engine).await;
            crate::host::changed();
            return Ok(made);
        }
        _ => return Err(tr("studio.failed").into()),
    }
    refresh(engine).await;
    crate::host::changed();
    let now = self::snap(conn).unwrap_or(snap);
    Ok(json!({"accepted": true, "current": now.transition, "ms": now.timing.ms}))
}

fn snap(conn: &str) -> Option<Snap> {
    SNAP.with_borrow(|all| all.get(conn).filter(|s| s.generation == generation(conn)).cloned())
}

/// Picks a transition. OBS answers before its window has done it, so what it says next is waited for:
/// a reading right after would still have the one before.
async fn pick(port: &dyn ObsPort, conn: &str, name: &str) -> Result<(), String> {
    ask(port, conn, "SetCurrentSceneTransition", json!({"transitionName": name}))
        .await
        .map_err(|_| tr("studio.failed").to_owned())?;
    for _ in 0..20 {
        match ask(port, conn, "GetCurrentSceneTransition", json!({})).await {
            Ok(now) if now["transitionName"] != name => tokio::time::sleep(std::time::Duration::from_millis(25)).await,
            _ => break,
        }
    }
    Ok(())
}

/// The name a transition is made or changed under.
fn named(value: &Value, item: &str, snap: &Snap) -> Result<String, String> {
    if let Some((name, _)) = transition(snap, item).filter(|_| !item.is_empty()) {
        return Ok(name);
    }
    create::name(value).map(str::to_owned)
}

/// The module's answer to a change, in our words.
fn told(answer: Result<Value, &'static str>) -> Result<Value, String> {
    let answer = answer.map_err(|e| {
        tr(if e == "missing" {
            "transitions.needs_module"
        } else {
            "studio.failed"
        })
        .to_owned()
    })?;
    match answer["state"].as_str().unwrap_or_default() {
        "ready" => Ok(answer),
        "" | "unsupported" => Err(tr("transitions.needs_module").into()),
        "busy" => Err(tr("transitions.busy").into()),
        "conflict" => Err(tr("studio.name_taken").into()),
        "no_transition" => Err(tr("transitions.no_such").into()),
        _ => Err(tr("studio.failed").into()),
    }
}

/// Adds a transition, or changes the settings of one that is there.
async fn set(
    port: &dyn ObsPort,
    conn: &str,
    snap: &Snap,
    name: &str,
    kind: &str,
    settings: Value,
) -> Result<(), String> {
    let there = snap
        .transitions
        .iter()
        .find(|(n, _)| n == name)
        .map(|(_, k)| k.as_str());
    if there.is_some_and(|k| !kind.is_empty() && k != kind) {
        return Err(tr("studio.name_taken").into());
    }
    let mut data = json!({"name": name, "settings": settings});
    if there.is_none() {
        if kind.is_empty() {
            return Err(unknown(name));
        }
        data["kind"] = kind.into();
    }
    let answer = module::call(port, conn, "transition_set", data).await;
    let missing = match &answer {
        Err(e) => *e == "missing",
        Ok(v) => v["state"].as_str().is_none_or(|s| s == "unsupported"),
    };
    if missing && there.is_some() {
        // OBS itself changes only the picked one: it is picked, changed, and the other picked again.
        pick(port, conn, name).await?;
        let data = json!({"transitionSettings": settings, "overlay": true});
        let done = ask(port, conn, "SetCurrentSceneTransitionSettings", data).await;
        if let Some(before) = snap.transition.as_deref().filter(|before| *before != name) {
            let _ = pick(port, conn, before).await;
        }
        return done.map(|_| ()).map_err(|_| tr("studio.failed").into());
    }
    told(answer).map(|_| ())
}

/// The list with each one's settings, which only the module can read.
async fn list(engine: &Engine, port: &dyn ObsPort, conn: &str, snap: &Snap) -> Result<Value, String> {
    let told = module::call(port, conn, "transitions", json!({}))
        .await
        .unwrap_or_default();
    let made = made();
    let list: Vec<Value> = snap
        .transitions
        .iter()
        .map(|(name, kind)| {
            let mut settings = told["transitions"]
                .as_array()
                .and_then(|all| all.iter().find(|t| t["name"] == name.as_str()))
                .map_or(Value::Null, |t| t["settings"].clone());
            // The file's name says which it is; where it is on the computer stays here.
            for file in ["path", "track_matte_path", "luma_image"] {
                if let Some(path) = settings[file].as_str() {
                    let name = path.rsplit(['/', '\\']).next().unwrap_or_default().to_owned();
                    settings[file] = name.into();
                }
            }
            let look = made.get(name).filter(|_| kind == STINGER);
            json!({"id": oid("t", &[name]), "name": name, "kind": kind, "current": snap.transition.as_ref() == Some(name),
                "settings": settings, "madeWith": look})
        })
        .collect();
    let scenes: Vec<Value> = snap
        .scenes
        .iter()
        .map(|scene| {
            let (name, ms) = snap.timing.own.get(scene).cloned().unwrap_or_default();
            json!({"id": oid("s", &[scene]), "name": scene, "transition": name, "ms": ms})
        })
        .collect();
    let can_add = told["state"] == "ready";
    let mut out = json!({"transitions": list, "current": snap.transition, "ms": snap.timing.ms, "fixed": snap.timing.fixed,
        "scenes": scenes, "vertical": vertical::model(engine, snap), "canAdd": can_add, "styles": stinger::styles().collect::<Vec<_>>(),
        "sounds": crate::sound::pack::choices().collect::<Vec<_>>()});
    if !can_add {
        out["note"] = tr("transitions.needs_module").into();
    }
    Ok(out)
}

/// A file as `overlay/file`, the path of one of this computer, or a sound of the pack.
pub(super) fn file(engine: &Engine, named: &str) -> Result<PathBuf, String> {
    let named = named.trim();
    let missing = || trf("transitions.no_file", &[("file", named)]);
    if Path::new(named).is_absolute() {
        return Some(PathBuf::from(named)).filter(|p| p.is_file()).ok_or_else(missing);
    }
    let (first, rest) = named.split_once('/').ok_or_else(missing)?;
    if let Some(id) = rest.strip_suffix(".wav").filter(|_| first == "sounds") {
        if crate::sound::pack::PACK.iter().any(|s| s.id == id) {
            return crate::sound::pack::file(id);
        }
    }
    crate::groups::file_path(&engine.config(), first, rest)
        .filter(|p| p.is_file())
        .ok_or_else(missing)
}

pub(super) fn contents(path: &Path) -> Result<Vec<u8>, String> {
    let shown = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let large = std::fs::metadata(path).is_ok_and(|m| m.len() > FILE);
    if large {
        return Err(trf("transitions.large_file", &[("file", &shown)]));
    }
    std::fs::read(path).map_err(|_| trf("transitions.no_file", &[("file", &shown)]))
}

/// A picture as an address a page can hold.
fn picture(engine: &Engine, named: &str) -> Result<String, String> {
    use base64::Engine as _;
    if named.trim().is_empty() {
        return Ok(String::new());
    }
    let path = file(engine, named)?;
    let ext = path.extension().unwrap_or_default().to_string_lossy().to_lowercase();
    let kind = match ext.as_str() {
        "png" => "png",
        "jpg" | "jpeg" => "jpeg",
        "webp" => "webp",
        "gif" => "gif",
        "svg" => "svg+xml",
        _ => return Err(trf("transitions.not_picture", &[("file", named)])),
    };
    let data = base64::engine::general_purpose::STANDARD.encode(contents(&path)?);
    Ok(format!("data:image/{kind};base64,{data}"))
}

/// What a stinger is made with: what was asked over what it was made with before.
fn merged(before: Option<&Value>, asked: &Value) -> Value {
    let mut look = before.cloned().unwrap_or_else(|| json!({}));
    for key in ["style", "text", "logo", "sound", "seconds", "cutMs", "volume"] {
        if let Some(v) = asked.get(key) {
            look[key] = v.clone();
        }
    }
    if let Some(colours) = colours(asked) {
        look["colours"] = json!(colours);
    }
    if let Some(id) = asked["style"]
        .as_u64()
        .and_then(|at| stinger::styles().nth(at as usize))
    {
        look["style"] = id.into();
    }
    if asked["style"].is_string() {
        // A look that comes with Streamerz takes the place of a page of its own.
        look["html"] = Value::Null;
    }
    look
}

/// The size a stinger is drawn at: the canvas's, both sides even, none over `SIDE`.
fn drawn_size(base: Option<masks::Size>, side: u32) -> (u32, u32) {
    let (w, h) = base.map_or((1920, 1080), |b| (b.width.max(16), b.height.max(16)));
    let scale = (f64::from(side) / f64::from(w.max(h))).min(1.);
    let even = |n: u32| ((f64::from(n) * scale / 2.).round() as u32 * 2).max(64);
    (even(w), even(h))
}

/// One browser at a time draws.
struct Drawing;
impl Drawing {
    fn start() -> Result<Self, String> {
        if DRAWING.replace(true) {
            return Err(tr("transitions.drawing").into());
        }
        Ok(Self)
    }
}
impl Drop for Drawing {
    fn drop(&mut self) {
        DRAWING.set(false);
    }
}

async fn draw(
    engine: &Engine,
    look: &Value,
    html: Option<&str>,
    size: (u32, u32),
    fps: u32,
) -> Result<stinger::Made, String> {
    let _one = Drawing::start()?;
    let ms = (seconds(look) * 1000.).round() as u64;
    let logo = picture(engine, look["logo"].as_str().unwrap_or_default())?;
    let colours = colours(look).unwrap_or(COLOURS.map(str::to_owned));
    let html = match html {
        // A page of its own can place the picture.
        Some(html) => html.replace("{{logo}}", &logo),
        None => stinger::page(&stinger::Look {
            style: look["style"].as_str().unwrap_or("slats"),
            colours: [&colours[0], &colours[1], &colours[2]],
            logo: &logo,
            text: look["text"].as_str().unwrap_or_default(),
            ms,
            width: size.0,
            height: size.1,
        })?,
    };
    let sound = match look["sound"].as_str().filter(|s| !s.trim().is_empty()) {
        Some(named) => {
            let loud = number(&look["volume"]).unwrap_or(0.8).clamp(0., 1.);
            Some((contents(&file(engine, named)?)?, 0, loud))
        }
        None => None,
    };
    stinger::make(stinger::Ask {
        html,
        width: size.0,
        height: size.1,
        fps,
        ms,
        sound,
        cut_ms: milliseconds(&look["cutMs"])?,
    })
    .await
}

/// The page asked for, else the one it was made with.
fn page_of(name: &str, look: &Value, asked: &Value) -> Result<Option<String>, String> {
    if let Some(html) = asked["html"].as_str().filter(|h| !h.trim().is_empty()) {
        if html.len() > 2_000_000 {
            return Err(trf("transitions.large_file", &[("file", "html")]));
        }
        return Ok(Some(html.to_owned()));
    }
    if look["html"] != true {
        return Ok(None);
    }
    std::fs::read_to_string(folder_of(name).join("page.html"))
        .map(Some)
        .map_err(|_| trf("transitions.no_file", &[("file", "page.html")]))
}

fn report(made: &stinger::Made) -> Value {
    use base64::Engine as _;
    let mut out = json!({"cutMs": made.cut_ms, "coveredAtCut": (made.covered * 1000.).round() / 1000., "errors": made.errors,
        "inlineImage": {"mimeType": "image/png", "data": base64::engine::general_purpose::STANDARD.encode(&made.sheet)}});
    if made.covered < 0.99 {
        out["warning"] = tr("transitions.not_covered").into();
    }
    out
}

/// Frames of it side by side, small and quick: nothing is kept or sent to OBS.
pub(super) async fn preview(engine: &Rc<Engine>, item: &str, value: &Value) -> Result<Value, String> {
    // With no OBS connected too: it is drawn wide.
    let snap = chosen(engine).and_then(|c| snap(&c.id)).unwrap_or_default();
    let name = named(value, item, &snap).unwrap_or_default();
    let look = merged(made().get(&name), value);
    let html = page_of(&name, &look, value)?;
    let mut silent = look.clone();
    silent["sound"] = Value::Null;
    let base = if value["canvas"] == "vertical" {
        let portrait = snap.portrait.as_deref().and_then(|p| p.base);
        portrait.or(Some(masks::Size {
            width: 1080,
            height: 1920,
        }))
    } else {
        snap.base
    };
    let made = draw(engine, &silent, html.as_deref(), drawn_size(base, 640), 30).await?;
    Ok(report(&made))
}

/// Draws a stinger, keeps it, and adds it to OBS (or brings the one of that name up to date).
async fn make(
    engine: &Rc<Engine>,
    port: &dyn ObsPort,
    conn: &str,
    snap: &Snap,
    local: bool,
    item: &str,
    value: &Value,
) -> Result<Value, String> {
    if !local {
        return Err(tr("transitions.other_computer").into());
    }
    let name = named(value, item, snap)?;
    if snap.transitions.iter().any(|(n, k)| *n == name && k != STINGER) {
        return Err(tr("studio.name_taken").into());
    }
    let mut look = merged(made().get(&name), value);
    let html = page_of(&name, &look, value)?;
    let drawn = draw(engine, &look, html.as_deref(), drawn_size(snap.base, SIDE), 60).await?;
    look["name"] = name.clone().into();
    // The film for the vertical canvas is of the look before.
    look["tall"] = Value::Null;
    if html.is_some() {
        look["html"] = true.into();
    }
    let path = keep(&name, &look, html.as_deref(), &drawn.webm)?;
    let mut out = report(&drawn);
    out["name"] = name.clone().into();
    out["file"] = path.display().to_string().into();
    let settings =
        json!({"path": path, "tp_type": 0, "transition_point": drawn.cut_ms, "preload": true, "hw_decode": false});
    match set(port, conn, snap, &name, STINGER, settings).await {
        Ok(()) => {
            out["added"] = true.into();
            let wanted = value["use"] == true;
            if wanted {
                out["used"] = pick(port, conn, &name).await.is_ok().into();
            }
            if vertical::follows(engine, snap) {
                out["vertical"] = tall(engine, port, conn, snap, &name, &drawn, wanted).await;
            }
        }
        Err(why) => {
            // The film is made all the same: OBS's own window can add it.
            out["added"] = false.into();
            out["next"] = trf(
                "transitions.add_by_hand",
                &[("why", &why), ("ms", &drawn.cut_ms.to_string())],
            )
            .into();
        }
    }
    Ok(out)
}

/// The same stinger for the vertical canvas, as tall as it. The main one stays when this fails.
async fn tall(
    engine: &Engine,
    port: &dyn ObsPort,
    conn: &str,
    snap: &Snap,
    name: &str,
    main: &stinger::Made,
    pick: bool,
) -> Value {
    let made = async {
        let (path, drawn) = vertical::film(engine, snap, name, Some(main.cut_ms)).await?;
        let settings =
            json!({"path": path, "tp_type": 0, "transition_point": main.cut_ms, "preload": true, "hw_decode": false});
        vertical::set(port, conn, snap, name, &settings, pick).await?;
        Ok::<_, String>(drawn)
    };
    match made.await {
        Ok(drawn) => {
            let mut out = json!({"added": true});
            if let Some(drawn) = drawn {
                out["coveredAtCut"] = ((drawn.covered * 1000.).round() / 1000.).into();
                if drawn.covered < 0.99 {
                    out["warning"] = tr("transitions.not_covered").into();
                }
            }
            out
        }
        Err(why) => {
            vertical::also(Err(why.clone()));
            json!({"added": false, "why": why})
        }
    }
}

/// Keeps a film. OBS may be playing the one before: it is replaced in one step, and where a file in use
/// can't be (Windows), the new one goes beside it.
fn keep_film(dir: &Path, stem: &str, webm: &[u8]) -> Result<PathBuf, String> {
    let failed = |why: &str| trf("transitions.not_saved", &[("why", why)]);
    let new = dir.join(format!("{stem}.tmp"));
    std::fs::write(&new, webm).map_err(|e| failed(&e.to_string()))?;
    ["", "-2", "-3"]
        .iter()
        .map(|n| dir.join(format!("{stem}{n}.webm")))
        .find(|path| std::fs::rename(&new, path).is_ok())
        .ok_or_else(|| failed(&format!("{stem}.webm")))
}

/// Keeps what a stinger was made with.
fn remember(name: &str, look: &Value) -> Result<(), String> {
    let text = serde_json::to_vec_pretty(look).unwrap_or_default();
    std::fs::write(folder_of(name).join("stinger.json"), text)
        .map_err(|e| trf("transitions.not_saved", &[("why", &e.to_string())]))?;
    MADE.with_borrow_mut(|made| {
        if let Some(made) = made {
            made.insert(name.to_owned(), look.clone());
        }
    });
    Ok(())
}

/// Keeps a stinger and what it was made with.
fn keep(name: &str, look: &Value, html: Option<&str>, webm: &[u8]) -> Result<PathBuf, String> {
    let dir = folder_of(name);
    let failed = |e: std::io::Error| trf("transitions.not_saved", &[("why", &e.to_string())]);
    std::fs::create_dir_all(&dir).map_err(failed)?;
    if let Some(html) = html {
        std::fs::write(dir.join("page.html"), html).map_err(failed)?;
    }
    let path = keep_film(&dir, "stinger", webm)?;
    remember(name, look)?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn studio(conn: &str) {
        let s = Snap {
            generation: generation(conn),
            scenes: vec!["Game".into(), "Chat".into()],
            transition: Some("Fade".into()),
            transitions: vec![
                ("Fade".into(), "fade_transition".into()),
                ("Swoosh".into(), STINGER.into()),
            ],
            timing: Timing {
                ms: Some(300),
                own: BTreeMap::from([("Game".into(), (Some("Swoosh".into()), Some(900)))]),
                ..Timing::default()
            },
            ..Snap::default()
        };
        SNAP.with_borrow_mut(|all| all.insert(conn.into(), s));
    }

    #[test]
    fn a_scene_keeps_what_was_not_said_about_its_own_transition() {
        crate::engine::tests::run(async {
            let e = crate::engine::tests::engine(json!({"actions":[]}));
            let obs = Rc::new(crate::ports::fakes::FakeObs::default());
            obs.connected.set(true);
            obs.answer("SetSceneSceneTransitionOverride", json!({}));
            e.set_obs(obs.clone());
            let conn = "transitions";
            let own = |value: Value| {
                studio(conn);
                let e = e.clone();
                async move { run(&e, conn, "transition.scene", "", &value).await.map(|_| ()) }
            };
            own(json!({"scene":"Game","ms":500})).await.unwrap();
            own(json!({"scene":oid("s", &["Game"]),"transition":"Fade"}))
                .await
                .unwrap();
            own(json!({"scene":"Game","name":null})).await.unwrap();
            let sent = obs.requests("SetSceneSceneTransitionOverride");
            assert_eq!(
                sent,
                [
                    json!({"sceneName":"Game","transitionName":"Swoosh","transitionDuration":500}),
                    json!({"sceneName":"Game","transitionName":"Fade","transitionDuration":900}),
                    json!({"sceneName":"Game","transitionName":null,"transitionDuration":null}),
                ]
            );
            assert!(own(json!({"scene":"Nowhere"})).await.is_err());
            assert!(own(json!({"scene":"Game","ms":5})).await.is_err());
        });
    }

    #[test]
    fn without_the_module_only_one_that_is_there_can_change() {
        crate::engine::tests::run(async {
            let e = crate::engine::tests::engine(json!({"actions":[]}));
            let obs = Rc::new(crate::ports::fakes::FakeObs::default());
            obs.connected.set(true);
            obs.answer("CallVendorRequest", json!({"responseData":{"state":"unsupported"}}));
            obs.answer("SetCurrentSceneTransition", json!({}));
            obs.answer("SetCurrentSceneTransitionSettings", json!({}));
            e.set_obs(obs.clone());
            let conn = "transitions-set";
            let set = |value: Value| {
                studio(conn);
                let e = e.clone();
                async move { run(&e, conn, "transition.set", "", &value).await.map(|_| ()) }
            };
            // Picked, changed, and the one in use picked again.
            set(json!({"name":"Swoosh","cutMs":700})).await.unwrap();
            let picked: Vec<_> = obs
                .requests("SetCurrentSceneTransition")
                .into_iter()
                .map(|r| r["transitionName"].clone())
                .collect();
            assert_eq!(picked, ["Swoosh", "Fade"]);
            assert_eq!(
                obs.requests("SetCurrentSceneTransitionSettings")[0]["transitionSettings"],
                json!({"transition_point":700})
            );
            let new = set(json!({"name":"Slide in","kind":"slide"})).await;
            assert_eq!(new.unwrap_err(), tr("transitions.needs_module"));
            // Another kind under a name in use is refused before OBS hears of it.
            assert_eq!(
                set(json!({"name":"Fade","kind":"slide"})).await.unwrap_err(),
                tr("studio.name_taken")
            );
            assert!(set(json!({"name":"Clip","path":"/nowhere/clip.webm"})).await.is_err());
            studio(conn);
            assert!(run(&e, conn, "transition.remove", "", &json!({"name":"Fade"}))
                .await
                .is_err());
        });
    }

    #[test]
    fn a_stinger_made_again_keeps_the_rest_of_its_look() {
        let before =
            json!({"name":"Mine","style":"waves","text":"BRB","colours":["#111111","#222222","#333333"],"html":true});
        let look = merged(
            Some(&before),
            &json!({"seconds":"2,5","colour1":"#abcdef","colour2":"#222222","colour3":"#333333"}),
        );
        assert_eq!((look["text"].as_str(), look["html"] == true), (Some("BRB"), true));
        assert_eq!(look["colours"][0], "#abcdef");
        assert_eq!(seconds(&look), 2.5);
        assert!(merged(Some(&before), &json!({"style":"slats"}))["html"].is_null());
        let picked = form_values(&before)["style"].clone();
        assert_eq!(merged(None, &json!({"style": picked}))["style"], "waves");
        let base = |width, height| Some(masks::Size { width, height });
        assert_eq!(drawn_size(base(3840, 2160), SIDE), (1920, 1080));
        assert_eq!(drawn_size(base(1080, 1920), 640), (360, 640));
        assert_eq!(drawn_size(None, SIDE), (1920, 1080));
        assert_ne!(folder_of("Ação!"), folder_of("Acao!"));
    }
}

//! How a look keeps to the face, the sound to the picture, and a camera to its speed. The work is the add-on's
//! (`streamerz-obs`, docs/FACE.md): here is what was chosen, and the one control of a camera that only its driver has.
use super::*;

#[path = "camera_device.rs"]
mod device;

/// What was chosen for one camera, when it isn't the usual.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Options {
    pub max_delay_ms: u64,
    pub smoothing: u64,
    /// Whether what hangs on a look, as ears and pompoms, swings behind the head.
    pub sway: bool,
    /// Empty for the first one in OBS, `off`, or the id of one.
    pub microphone: String,
    /// Keeps its speed and never stays behind, at every start of OBS.
    pub fix: bool,
    /// The device that was agreed to. Another one in its place is left alone.
    pub device: String,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            max_delay_ms: 70,
            smoothing: 50,
            sway: false,
            microphone: String::new(),
            fix: false,
            device: String::new(),
        }
    }
}

pub const OFF: &str = "off";
/// The numbers a request may give, and how far they go.
pub const NUMBERS: [(&str, u64); 2] = [("maxDelayMs", 200), ("smoothing", 100)];

pub fn options(engine: &Engine, key: &Camera) -> Options {
    let config = engine.config();
    let kept = config.camera_timing.get(&key.0).and_then(|cameras| cameras.get(&key.1));
    kept.cloned().unwrap_or_default()
}

fn keep(engine: &Rc<Engine>, key: &Camera, options: Options) {
    engine.change(|config| {
        let cameras = config.camera_timing.entry(key.0.clone()).or_default();
        if options == Options::default() {
            cameras.remove(&key.1);
        } else {
            cameras.insert(key.1.clone(), options.clone());
        }
        if cameras.is_empty() {
            config.camera_timing.remove(&key.0);
        }
    });
}

/// The microphone that waits with this camera: its name and its id.
pub fn microphone(options: &Options) -> Option<(String, String)> {
    state(|state| match options.microphone.as_str() {
        OFF => None,
        "" => state.mics.first().cloned(),
        id => state.mics.iter().find(|mic| mic.1 == id).cloned(),
    })
}

/// The microphones among the inputs of OBS. Only names, kinds and ids are read.
pub(super) fn microphones(inputs: &Value) -> Vec<(String, String)> {
    const KINDS: &[&str] = &[
        "pulse_input_capture",
        "pipewire-audio-capture-input",
        "alsa_input_capture",
        "jack_output_capture",
        "wasapi_input_capture",
    ];
    let all = inputs["inputs"].as_array().into_iter().flatten();
    all.filter_map(|input| {
        let kind = input["unversionedInputKind"].as_str().or(input["inputKind"].as_str())?;
        let id = input["inputUuid"].as_str().filter(|id| !id.is_empty())?;
        KINDS
            .contains(&kind)
            .then(|| Some((input["inputName"].as_str()?.to_owned(), id.to_owned())))?
    })
    .collect()
}

async fn hear(port: &dyn ObsPort, connection: &str) {
    if let Ok(got) = port.send_request(Some(connection), "GetInputList", json!({})).await {
        state(|state| {
            state.mics = microphones(&got);
            state.mics_of = connection.into();
        });
    }
}

/// Asks the add-on, with what was chosen for the camera beside what is put on it.
pub(super) async fn ask(engine: &Engine, port: &dyn ObsPort, key: &Camera, data: &Value) -> Result<Value, Refused> {
    let mut data = data.clone();
    let options = options(engine, key);
    if data["op"] == "off" && options.fix {
        // Only the looks go. What keeps the camera from staying behind goes on.
        data = json!({"op": "set", "source": key.1, "layers": [], "events": 0});
    }
    if !matches!(data["op"].as_str(), Some("set" | "add")) {
        return vendor(port, &key.0, data).await;
    }
    data["maxDelayMs"] = options.max_delay_ms.into();
    data["smoothing"] = options.smoothing.into();
    data["sway"] = options.sway.into();
    data["catchUp"] = options.fix.into();
    if options.microphone != OFF && state(|state| state.mics_of != key.0) {
        hear(port, &key.0).await;
    }
    let mic = |options: &Options| match options.microphone.as_str() {
        "" | OFF => microphone(options).map(|mic| mic.1).unwrap_or_default(),
        // Also while it is away: the add-on says so.
        id => id.to_owned(),
    };
    let first = mic(&options);
    data["micUuid"] = first.clone().into();
    let said = vendor(port, &key.0, data).await?;
    if said["mic"] == "missing" {
        // It was taken out of OBS since. Another may do.
        hear(port, &key.0).await;
        let next = mic(&options);
        if next != first {
            let again = json!({"op": "add", "source": key.1, "layers": [], "micUuid": next});
            return vendor(port, &key.0, again).await;
        }
    }
    Ok(said)
}

/// What a request changes for this camera. True when there was something.
pub(super) async fn update(engine: &Rc<Engine>, port: &dyn ObsPort, key: &Camera, req: &Value) -> Result<bool, String> {
    let mut next = options(engine, key);
    let before = next.clone();
    let mut asked = false;
    for (name, high) in NUMBERS {
        if req[name].is_null() {
            continue;
        }
        let value = req[name].as_u64().filter(|value| *value <= high).ok_or_else(|| {
            let high = high.to_string();
            trf("face.bounds", &[("name", name), ("low", "0"), ("high", &high)])
        })?;
        *(if name == "smoothing" {
            &mut next.smoothing
        } else {
            &mut next.max_delay_ms
        }) = value;
        asked = true;
    }
    if !req["sway"].is_null() {
        next.sway = req["sway"].as_bool().ok_or(tr("face.sway.which"))?;
        asked = true;
    }
    if !req["microphone"].is_null() {
        let mic = req["microphone"].as_str().ok_or(tr("face.mic.missing"))?.trim();
        hear(port, &key.0).await;
        let found = state(|state| state.mics.iter().find(|one| one.0 == mic || one.1 == mic).cloned());
        next.microphone = match (found, mic) {
            (Some(found), _) => found.1,
            (_, "" | "automatic") => String::new(),
            (_, OFF) => OFF.into(),
            // The one that was picked before may be away for now.
            (_, id) if id == before.microphone => before.microphone.clone(),
            _ => return Err(tr("face.mic.missing").into()),
        };
        asked = true;
    }
    if next != before {
        keep(engine, key, next);
    }
    Ok(asked)
}

async fn path(port: &dyn ObsPort, key: &Camera) -> Option<String> {
    let request = json!({"inputName": key.1});
    let answer = port
        .send_request(Some(&key.0), "GetInputSettings", request)
        .await
        .ok()?;
    let field = if cfg!(windows) { "video_device_id" } else { "device_id" };
    let path = answer["inputSettings"][field].as_str()?;
    Some(path.to_owned()).filter(|path| !path.is_empty())
}

/// A driver may take its time, or never answer.
async fn driver<T: Send + 'static>(work: impl FnOnce() -> std::io::Result<T> + Send + 'static) -> Option<T> {
    let work = tokio::task::spawn_blocking(work);
    tokio::time::timeout(Duration::from_secs(3), work)
        .await
        .ok()?
        .ok()?
        .ok()
}

/// Has the add-on do `op`, and says how the camera does once a whole second was counted.
async fn count(engine: &Engine, port: &dyn ObsPort, key: &Camera, op: &str) -> Result<Value, String> {
    let checking = |on: bool| {
        state(|state| state.checking = on);
        crate::host::changed();
    };
    checking(true);
    let said = async {
        super::ask(engine, port, key, json!({"op": op})).await?;
        tokio::time::sleep(Duration::from_millis(if cfg!(test) { 0 } else { 2200 })).await;
        super::ask(engine, port, key, json!({"op": "status"})).await
    }
    .await;
    checking(false);
    Ok(told(key, &said?))
}

/// How the camera does, and whether it may slow down in the dark. Changes nothing.
async fn measure(engine: &Engine, port: &dyn ObsPort, key: &Camera) -> Result<Value, String> {
    let mut reply = count(engine, port, key, "watch").await?;
    if let Some(path) = path(port, key).await {
        let slows = driver(move || device::slows(&path)).await;
        reply["slowsInTheDark"] = slows.into();
        state(|state| {
            if state.connection == key.0 && state.camera == key.1 {
                state.cost["slowsInTheDark"] = slows.into();
            }
        });
        crate::host::changed();
    }
    Ok(reply)
}

async fn agreed(key: &Camera, about: &'static str, yes: &'static str) -> bool {
    let question = format!("{}\n{}", key.1, tr(about));
    crate::host::confirm(question, tr("dialogs.cancel"), tr(yes)).await == Ok(true)
}

async fn full_speed(port: &dyn ObsPort, key: &Camera) -> Result<String, String> {
    let device = path(port, key).await.ok_or(tr("face.device.unsupported"))?;
    let same = device.clone();
    let done = driver(move || device::keep_rate(&same)).await;
    done.map(|()| device)
        .ok_or_else(|| tr("face.device.unsupported").into())
}

/// What is done to a camera itself. A driver's control is touched only after a yes in the window.
pub(super) async fn action(engine: &Rc<Engine>, port: &dyn ObsPort, key: &Camera, op: &str) -> Result<Value, String> {
    match op {
        "measure" => measure(engine, port, key).await,
        "catch_up" => count(engine, port, key, op).await,
        _ => {
            if !agreed(key, "face.speed.keep.about", "face.speed.keep").await {
                return Ok(json!({"cancelled": true}));
            }
            full_speed(port, key).await?;
            measure(engine, port, key).await
        }
    }
}

/// Both by itself from now on, or not any more. False when the answer was no.
pub(super) async fn fix(engine: &Rc<Engine>, port: &dyn ObsPort, key: &Camera, on: bool) -> Result<bool, String> {
    let mut next = options(engine, key);
    if on == next.fix {
        return Ok(true);
    }
    if on {
        if !agreed(key, "face.fix.about", "face.fix.yes").await {
            return Ok(false);
        }
        // A camera without that control can still be kept from staying behind.
        next.device = full_speed(port, key).await.unwrap_or_default();
    } else {
        next.device.clear();
    }
    next.fix = on;
    keep(engine, key, next);
    let bare = |on: &super::On| on.layers.is_empty() && on.events == 0;
    if !on && state(|state| state.on.get(key).is_none_or(bare)) {
        super::ask(engine, port, key, json!({"op": "off"})).await?;
    } else {
        super::ask(engine, port, key, json!({"op": "add", "layers": []})).await?;
    }
    if on {
        // What it said before is no longer so. It is on, whether this answers or not.
        let _ = measure(engine, port, key).await;
    }
    Ok(true)
}

/// OBS is back. Its driver forgets the control, and the add-on what it was told.
pub(super) fn returned(engine: &Rc<Engine>, id: &str) {
    state(|state| state.mics_of.clear());
    let cameras = engine.config().camera_timing.get(id).cloned().unwrap_or_default();
    for (camera, _) in cameras.into_iter().filter(|(_, options)| options.fix) {
        let (engine, key) = (engine.clone(), (id.to_owned(), camera));
        tokio::task::spawn_local(async move {
            let mut done = false;
            for wait in std::iter::once(&0).chain(WAITS) {
                tokio::time::sleep(Duration::from_secs(*wait)).await;
                let Ok((port, _)) = local(&engine, &key.0) else { return };
                let options = options(&engine, &key);
                if !options.fix {
                    return;
                }
                // OBS may still be opening its scenes.
                let Some(now) = path(&*port, &key).await else { continue };
                if !done && !options.device.is_empty() {
                    done = true;
                    if now != options.device {
                        crate::say(format!("{}: {}", key.1, tr("face.device.changed")));
                    } else if let Err(why) = full_speed(&*port, &key).await {
                        crate::say(format!("{}: {why}", key.1));
                    }
                }
                match super::ask(&engine, &*port, &key, json!({"op": "add", "layers": []})).await {
                    Err(Refused::Said(_)) => {}
                    _ => return,
                }
            }
        });
    }
}

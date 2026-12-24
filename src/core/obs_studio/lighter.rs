//! Makes OBS lighter: an overlay page nothing can change becomes a film that plays again and again
//! (`crate::film`), or a picture when it doesn't move, and a few settings that cost for nothing are put
//! right. Everything is shown first and done only when asked, and each can be put back.
//!
//! A film takes the page's name, so what shows or hides that source goes on working. The page stays in the
//! scene, hidden and not loaded, under another name: putting it back is exact. What was done is on disk
//! before OBS hears of it, so it can also be put back after a crash.
use super::*;
use crate::film;
use std::path::{Path, PathBuf};

/// Sources read in one go.
const SOURCES: usize = 256;
/// A film is worth it when the page costs this much more.
const WORTH: f64 = 1.3;
/// A page that stays one and costs this much draws although nothing happens.
const RESTLESS: f64 = 10.;

/// Something that can be made lighter.
#[derive(Clone, Debug)]
struct Row {
    input: String,
    what: What,
    ticked: bool,
}

#[derive(Clone, Debug)]
enum What {
    Page {
        page: Page,
        look: film::Look,
        /// What it costs OBS afterwards, in percent of one processor core.
        after: f64,
    },
    /// One of its settings: which, and what it becomes.
    Setting {
        kind: &'static str,
        key: &'static str,
        to: bool,
    },
}

/// An overlay's page as OBS shows it.
#[derive(Clone, Debug, PartialEq)]
struct Page {
    group: String,
    file: String,
    width: u32,
    height: u32,
}

#[derive(Default)]
struct State {
    conn: String,
    generation: u64,
    /// `looking`, `making`, or empty when nothing is going on.
    busy: &'static str,
    done: usize,
    of: usize,
    now: String,
    share: f64,
    looked: bool,
    rows: Vec<Row>,
    /// Pages that stay pages, why, and what they cost.
    stay: Vec<(String, String, f64)>,
    failed: Vec<(String, String)>,
    /// Frames of the last film made, for an assistant to look at.
    sheet: Vec<u8>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::default();
    static STOP: Rc<tokio::sync::Notify> = Rc::default();
    /// What was done, read from the disk once.
    static DONE: RefCell<Option<Vec<Value>>> = const { RefCell::new(None) };
    /// Pages looked at before, by what they are made of.
    static LOOKS: RefCell<HashMap<String, film::Look>> = RefCell::default();
    /// The OBS that plays films with the Streamerz module: they cost next to nothing and may be see-through.
    static PLAYS: RefCell<Option<String>> = const { RefCell::new(None) };
    /// Which films are of a page that changed since, and when that was last looked at.
    static CHANGED: RefCell<(Option<std::time::Instant>, Vec<String>)> = const { RefCell::new((None, Vec::new())) };
}

fn folder() -> PathBuf {
    crate::lasting_folder("films")
}

fn row_id(row: &Row) -> String {
    let kind = match &row.what {
        What::Page { .. } => "page",
        What::Setting { kind, .. } => kind,
    };
    oid("m", &[kind, &row.input])
}

/// Films that were never finished: Streamerz ended or was told to stop while it drew them. One that is new may
/// still be drawn by another Streamerz.
fn sweep(folder: &Path, older: Duration) {
    for one in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let age = one
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|at| at.elapsed().ok());
        if age.is_some_and(|age| age >= older) && !one.path().join("made.json").exists() {
            let _ = std::fs::remove_dir_all(one.path());
        }
    }
}

/// What was done and can be put back, on every connection.
fn done() -> Vec<Value> {
    DONE.with_borrow_mut(|done| {
        done.get_or_insert_with(|| {
            sweep(&folder(), Duration::from_secs(3600));
            let found = std::fs::read_dir(folder()).into_iter().flatten().flatten();
            let mut all: Vec<Value> = found
                .filter_map(|e| serde_json::from_slice(&std::fs::read(e.path().join("made.json")).ok()?).ok())
                .collect();
            all.sort_by_key(|r: &Value| r["at"].as_u64());
            all
        })
        .clone()
    })
}

/// Keeps what is being done, before OBS hears of it.
fn keep(receipt: &Value) -> Result<(), String> {
    let dir = folder().join(receipt["id"].as_str().unwrap_or_default());
    let failed = |e: std::io::Error| trf("lighter.not_saved", &[("why", &e.to_string())]);
    std::fs::create_dir_all(&dir).map_err(failed)?;
    let text = serde_json::to_vec_pretty(receipt).unwrap_or_default();
    crate::fileio::replace(&dir.join("made.json"), None, |f| std::io::Write::write_all(f, &text)).map_err(failed)?;
    let mut all = done();
    all.retain(|r| r["id"] != receipt["id"]);
    all.push(receipt.clone());
    DONE.with_borrow_mut(|done| *done = Some(all));
    Ok(())
}

fn forget(id: &str) {
    let _ = std::fs::remove_dir_all(folder().join(id));
    DONE.with_borrow_mut(|done| {
        if let Some(all) = done {
            all.retain(|r| r["id"] != id);
        }
    });
}

/// What a page is made of: its overlay's files and settings. A film of another mark shows an older look.
fn mark(c: &crate::Config, group: &str) -> String {
    use sha2::Digest;
    let mut parts = vec![crate::overlays::settings(c, group).to_string()];
    let mut folders: Vec<PathBuf> = crate::groups::folder(c, group).into_iter().collect();
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let Ok(about) = entry.metadata() else { continue };
            if about.is_dir() && folders.len() < 64 {
                folders.push(entry.path());
            } else if about.is_file() && entry.file_name() != crate::overlays::TYPES_FILE {
                let when = about.modified().ok();
                parts.push(format!("{:?} {} {when:?}", entry.path(), about.len()));
            }
        }
    }
    parts.sort();
    crate::fmt::hex(&sha2::Sha256::digest(parts.join("\n").as_bytes())[..8])
}

fn plays(conn: &str) -> bool {
    PLAYS.with_borrow(|p| p.as_deref() == Some(conn))
}

/// A video from before the module was there: made anew it costs less.
fn heavy(receipt: &Value) -> bool {
    receipt["source"] == "ffmpeg_source" && receipt["sound"].is_null()
}

/// The films whose page changed since they were made. Looked at now and then, not at every drawing.
fn outdated(engine: &Engine) -> Vec<String> {
    let recent = CHANGED.with_borrow(|(at, _)| at.is_some_and(|at| at.elapsed() < Duration::from_secs(5)));
    if !recent {
        let c = engine.config();
        let old = done()
            .iter()
            .filter(|r| r["group"].is_string() && r["mark"] != mark(&c, r["group"].as_str().unwrap_or_default()))
            .filter_map(|r| r["id"].as_str().map(str::to_owned))
            .collect();
        CHANGED.set((Some(std::time::Instant::now()), old));
    }
    CHANGED.with_borrow(|(_, old)| old.clone())
}

fn percent(cost: f64) -> String {
    format!("{cost:.0}")
}

fn told(row: &Row) -> String {
    match &row.what {
        What::Page { look, after, .. } if look.kind.moves() => {
            let costs = [("before", percent(look.cost)), ("after", percent(*after))];
            let costs = costs.each_ref().map(|(k, v)| (*k, v.as_str()));
            trf(
                if row.ticked {
                    "lighter.film"
                } else {
                    "lighter.film_little"
                },
                &costs,
            )
        }
        What::Page { .. } => trf("lighter.picture", &[("before", &percent(film::STILL_COST))]),
        What::Setting { kind, .. } => tr(match *kind {
            "rate" => "lighter.rate",
            "decoder" => "lighter.decoder",
            _ => "lighter.hidden",
        })
        .into(),
    }
}

fn live(snap: &Snap) -> bool {
    snap.stream["outputActive"] == true || matches!(snap.record, "recording" | "paused" | "starting")
}

/// Why it can't be done now, if it can't.
fn refused(engine: &Engine, conn: &str) -> Option<&'static str> {
    if !connections(engine).iter().any(|c| c.id == conn && c.local) {
        return Some("lighter.other_computer");
    }
    // Drawing films takes the processor the stream needs, and the scenes change under the viewers' eyes.
    let live = SNAP.with_borrow(|all| all.get(conn).is_some_and(live));
    live.then_some("lighter.live")
}

/// What the window and assistants see of it.
pub(super) fn model(engine: &Engine, conn: &str) -> Value {
    let old = outdated(engine);
    let light = plays(conn);
    let done: Vec<Value> = done()
        .iter()
        .filter(|r| r["connection"] == conn)
        .map(|r| {
            let id = r["id"].as_str().unwrap_or_default();
            json!({"id": id, "name": r["input"], "kind": r["kind"], "overlay": r["group"], "file": r["file"],
                "changed": old.iter().any(|o| o == id), "heavy": light && heavy(r), "unfinished": r["state"] != "done",
                "seam": r["seam"],
                "label": tr(match r["kind"].as_str().unwrap_or_default() {
                    "film" => "lighter.is_film", "picture" => "lighter.is_picture", "rate" => "lighter.rate",
                    "decoder" => "lighter.decoder", _ => "lighter.hidden" })})
        })
        .collect();
    STATE.with_borrow(|s| {
        let mine = s.conn == conn && s.generation == generation(conn);
        let rows: Vec<Value> = s
            .rows
            .iter()
            .filter(|_| mine)
            .map(|row| {
                let mut out = json!({"id": row_id(row), "name": row.input, "text": told(row), "ticked": row.ticked});
                match &row.what {
                    What::Page { page, look, after } => {
                        out["kind"] = look.kind.name().into();
                        out["overlay"] = page.group.clone().into();
                        out["file"] = page.file.clone().into();
                        if look.kind.moves() {
                            out["fps"] = look.fps.into();
                            out["costNow"] = look.cost.into();
                            out["costThen"] = (*after).into();
                        }
                    }
                    What::Setting { kind, .. } => out["kind"] = (*kind).into(),
                }
                out
            })
            .collect();
        let told = |all: &[(String, String)]| -> Vec<Value> {
            all.iter()
                .filter(|_| mine)
                .map(|(name, why)| json!({"name": name, "why": why}))
                .collect()
        };
        let stay: Vec<Value> = (s.stay.iter().filter(|_| mine))
            .map(|(name, why, cost)| json!({"name": name, "why": why, "costNow": cost}))
            .collect();
        // Without the module films cost more, and some can't be made.
        let better = !light
            && mine
            && (s.stay.iter().any(|(_, why, _)| *why == tr("lighter.stay_module"))
                || s.rows.iter().any(|r| matches!(&r.what, What::Page { look, .. } if look.kind.moves())));
        json!({"hint": better.then(|| tr("lighter.module")), "state": if mine && !s.busy.is_empty() { s.busy } else if mine && s.looked { "ready" } else { "" },
            "refused": refused(engine, conn).map(tr), "done": s.done, "of": s.of, "now": s.now, "share": s.share,
            "rows": rows, "stay": stay, "failed": told(&s.failed), "made": done})
    })
}

/// A word on the Stream page when a film shows an older look of its overlay.
pub(super) fn notice(engine: &Engine, conn: &str) -> Option<Value> {
    if refused(engine, conn).is_some() || STATE.with_borrow(|s| !s.busy.is_empty()) {
        return None;
    }
    let old = outdated(engine);
    let made = done();
    let one = made
        .iter()
        .find(|r| r["connection"] == conn && old.iter().any(|o| r["id"] == o.as_str()))?;
    let name = one["input"].as_str().unwrap_or_default();
    Some(json!({"text": trf("lighter.changed", &[("name", name)]), "go": "lighter", "about": ""}))
}

/// `lighter.*`: `list`, `check` (looks at everything OBS shows), `apply` (`ids` of its rows), `again` and
/// `undo` (`ids` of what was made), `stop`. The long ones go on by themselves; an assistant's waits a while.
pub(super) async fn run(
    engine: &Rc<Engine>,
    conn: &str,
    action: &str,
    value: &Value,
    origin: &str,
) -> Result<Value, String> {
    let ids: Vec<String> = value["ids"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_str().map(str::to_owned))
        .collect();
    match action {
        "lighter.list" => return Ok(model(engine, conn)),
        "lighter.stop" => {
            STOP.with(|stop| stop.notify_waiters());
            return Ok(json!({"stopped": true}));
        }
        _ => {}
    }
    if let Some(why) = refused(engine, conn).filter(|_| action != "lighter.undo") {
        return Err(tr(why).into());
    }
    let port = connected(engine, conn)?;
    let job = match action {
        "lighter.check" => Job::Look,
        _ if ids.is_empty() => return Err(tr("lighter.nothing_picked").into()),
        "lighter.apply" => {
            let known = STATE.with_borrow(|s| s.rows.clone());
            let rows: Vec<Row> = known.into_iter().filter(|r| ids.contains(&row_id(r))).collect();
            if rows.len() != ids.len() {
                return Err(tr("studio.changed").into());
            }
            Job::Make(rows, sound(engine, value)?)
        }
        "lighter.again" | "lighter.undo" => {
            let made: Vec<Value> = done()
                .into_iter()
                .filter(|r| ids.iter().any(|id| r["id"] == id.as_str()))
                .collect();
            if made.len() != ids.len() {
                return Err(tr("studio.changed").into());
            }
            if action == "lighter.again" {
                Job::Again(made)
            } else {
                Job::Undo(made)
            }
        }
        _ => return Err(tr("studio.failed").into()),
    };
    if STATE.with_borrow(|s| !s.busy.is_empty()) {
        return Err(tr("studio.pending").into());
    }
    let looking = matches!(job, Job::Look);
    STATE.with_borrow_mut(|s| {
        if looking || s.conn != conn || s.generation != generation(conn) {
            *s = State::default();
        }
        s.conn = conn.into();
        s.generation = generation(conn);
        s.busy = if looking { "looking" } else { "making" };
        s.failed.clear();
        s.sheet.clear();
        (s.done, s.of, s.share) = (0, 0, 0.);
        s.now.clear();
    });
    crate::host::changed();
    let (e, conn) = (engine.clone(), conn.to_owned());
    let task = tokio::task::spawn_local({
        let conn = conn.clone();
        async move {
            /// However it ends, it isn't busy after.
            struct Over;
            impl Drop for Over {
                fn drop(&mut self) {
                    STATE.with_borrow_mut(|s| s.busy = "");
                    CHANGED.set((None, Vec::new()));
                    crate::host::changed();
                }
            }
            let _over = Over;
            let stop = STOP.with(Rc::clone);
            tokio::select! {
                () = stop.notified() => {}
                () = work(&e, port.as_ref(), &conn, job) => {}
            }
        }
    });
    if origin != "window" {
        let _ = tokio::time::timeout(Duration::from_secs(if looking { 75 } else { 240 }), task).await;
        let mut out = model(engine, &conn);
        let sheet = STATE.with_borrow_mut(|s| std::mem::take(&mut s.sheet));
        if !sheet.is_empty() {
            use base64::Engine as _;
            let data = base64::engine::general_purpose::STANDARD.encode(sheet);
            out["inlineImage"] = json!({"mimeType": "image/png", "data": data});
        }
        return Ok(out);
    }
    Ok(json!({"accepted": true}))
}

enum Job {
    Look,
    Make(Vec<Row>, Option<Sound>),
    Again(Vec<Value>),
    Undo(Vec<Value>),
}

struct Sound {
    named: String,
    bytes: Vec<u8>,
    volume: f64,
}

/// A sound that plays with a film, of an overlay (`overlay/file`) or by its whole path.
fn sound(engine: &Engine, value: &Value) -> Result<Option<Sound>, String> {
    let Some(named) = value["sound"].as_str().map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    let bytes = transitions::contents(&transitions::file(engine, named)?)?;
    Ok(Some(Sound {
        named: named.into(),
        bytes,
        volume: value["volume"].as_f64().unwrap_or(0.8).clamp(0., 1.),
    }))
}

fn step(now: &str, done: usize, of: usize) {
    STATE.with_borrow_mut(|s| {
        s.now = now.into();
        (s.done, s.of, s.share) = (done, of, 0.);
    });
    crate::host::changed();
}

async fn work(engine: &Rc<Engine>, port: &dyn ObsPort, conn: &str, job: Job) {
    let kinds = ask(port, conn, "GetInputKindList", json!({})).await.unwrap_or_default();
    let mut kinds = kinds["inputKinds"].as_array().into_iter().flatten();
    PLAYS.set(kinds.any(|k| k == "streamerz_film").then(|| conn.to_owned()));
    let failed = |name: &str, why: String| {
        STATE.with_borrow_mut(|s| s.failed.push((name.into(), why)));
    };
    let name = |r: &Value| r["input"].as_str().unwrap_or_default().to_owned();
    match job {
        Job::Look => {
            if let Err(why) = look(engine, port, conn).await {
                failed("", why);
            }
        }
        Job::Make(rows, sound) => {
            let of = rows.len();
            for (at, row) in rows.into_iter().enumerate() {
                step(&row.input, at, of);
                match make(engine, port, conn, &row, sound.as_ref()).await {
                    Ok(()) => STATE.with_borrow_mut(|s| s.rows.retain(|r| row_id(r) != row_id(&row))),
                    Err(why) => failed(&row.input, why),
                }
            }
        }
        Job::Again(made) => {
            let of = made.len();
            for (at, r) in made.iter().enumerate() {
                step(&name(r), at, of);
                if let Err(why) = again(engine, port, conn, r).await {
                    failed(&name(r), why);
                }
            }
        }
        Job::Undo(made) => {
            let of = made.len();
            for (at, r) in made.iter().enumerate() {
                step(&name(r), at, of);
                if let Err(why) = undo(port, conn, r).await {
                    failed(&name(r), why);
                }
            }
            STATE.with_borrow_mut(|s| s.looked = false);
        }
    }
}

/// Where a source is in OBS: one item of a scene.
#[derive(Clone, Debug)]
struct Place {
    canvas: Option<String>,
    scene: String,
    source: String,
    item: Value,
    /// Inside a group: OBS lets no other source be put there from outside.
    grouped: bool,
}

impl Place {
    fn at(&self) -> Value {
        let mut at = json!({"sceneName": self.scene});
        if let Some(canvas) = &self.canvas {
            at["canvasUuid"] = canvas.clone().into();
        }
        at
    }

    /// This one item, among all of OBS.
    fn key(&self) -> Value {
        json!([self.canvas, self.scene, self.item["sceneItemId"]])
    }
}

/// Every item of every scene, on every canvas.
async fn places(port: &dyn ObsPort, conn: &str) -> Result<Vec<Place>, String> {
    let mut canvases = vec![None];
    if let Ok(all) = ask(port, conn, "GetCanvasList", json!({})).await {
        let others = all["canvases"].as_array().into_iter().flatten();
        canvases.extend(
            others
                .filter(|c| !is_main_canvas(c))
                .filter_map(|c| c["canvasUuid"].as_str().map(|id| Some(id.to_owned()))),
        );
    }
    let mut out = Vec::new();
    for canvas in canvases {
        let mut asked = json!({});
        if let Some(id) = &canvas {
            asked["canvasUuid"] = id.clone().into();
        }
        let scenes = ask(port, conn, "GetSceneList", asked.clone()).await?;
        for scene in scenes["scenes"].as_array().into_iter().flatten() {
            let Some(scene) = scene["sceneName"].as_str() else {
                continue;
            };
            asked["sceneName"] = scene.into();
            let list = ask(port, conn, "GetSceneItemList", asked.clone()).await?;
            for item in list["sceneItems"].as_array().into_iter().flatten() {
                let place = |item: &Value, grouped| Place {
                    canvas: canvas.clone(),
                    scene: scene.into(),
                    source: item["sourceName"].as_str().unwrap_or_default().into(),
                    item: item.clone(),
                    grouped,
                };
                if item["isGroup"] == true {
                    let inside = json!({"sceneName": item["sourceName"]});
                    let inside = ask(port, conn, "GetGroupSceneItemList", inside)
                        .await
                        .unwrap_or_default();
                    let items = inside["sceneItems"].as_array().into_iter().flatten();
                    out.extend(items.map(|item| place(item, true)));
                }
                out.push(place(item, false));
            }
        }
    }
    Ok(out)
}

async fn settings(port: &dyn ObsPort, conn: &str, input: &str) -> Result<Value, String> {
    let mut got = ask(port, conn, "GetInputSettings", json!({"inputName": input})).await?;
    Ok(got["inputSettings"].take())
}

async fn look(engine: &Rc<Engine>, port: &dyn ObsPort, conn: &str) -> Result<(), String> {
    let (places, inputs, video) = tokio::join!(
        places(port, conn),
        ask(port, conn, "GetInputList", json!({})),
        ask(port, conn, "GetVideoSettings", json!({})),
    );
    let (places, inputs, video) = (places?, inputs?, video.unwrap_or_default());
    let rate = video["fpsNumerator"].as_f64().unwrap_or(60.) / video["fpsDenominator"].as_f64().unwrap_or(1.).max(1.);
    let ours = super::super::obs_layout::Ours::of(&engine.config());
    let busy: Vec<String> = done()
        .iter()
        .filter(|r| r["connection"] == conn)
        .flat_map(|r| [r["input"].clone(), r["page"].clone()])
        .filter_map(|v| v.as_str().map(str::to_owned))
        .collect();
    let mut rows = Vec::new();
    let mut pages: Vec<(String, Page)> = Vec::new();
    let mut stay = Vec::new();
    for input in inputs["inputs"].as_array().into_iter().flatten().take(SOURCES) {
        let (Some(name), Some(kind)) = (
            input["inputName"].as_str(),
            input["unversionedInputKind"].as_str().or(input["inputKind"].as_str()),
        ) else {
            continue;
        };
        let here: Vec<&Place> = places.iter().filter(|p| p.source == name).collect();
        if here.is_empty() || busy.iter().any(|b| b == name) || !matches!(kind, "browser_source" | "ffmpeg_source") {
            continue;
        }
        let set = settings(port, conn, name).await?;
        let mut setting = |kind, key, to, ticked| {
            rows.push(Row {
                input: name.into(),
                what: What::Setting { kind, key, to },
                ticked,
            });
        };
        if kind == "ffmpeg_source" {
            let file = set["local_file"].as_str().unwrap_or_default().to_lowercase();
            // A WebM may be see-through, which only the processor plays.
            let video = [".mp4", ".mkv", ".mov", ".m4v"].iter().any(|end| file.ends_with(end));
            if video && set["is_local_file"] != false && set["hw_decode"] != true {
                setting("decoder", "hw_decode", true, true);
            }
            continue;
        }
        if set["fps_custom"] == true && set["fps"].as_f64().unwrap_or(30.) > rate + 0.5 {
            setting("rate", "fps_custom", false, true);
        }
        let url = set["url"].as_str().unwrap_or_default();
        let shown = super::super::obs_layout::overlay_page(url, &ours).filter(|_| set["is_local_file"] != true);
        let Some((group, file)) = shown else {
            // Another site's page: all that is known is that it runs while nobody sees it.
            if set["shutdown"] != true && here.iter().all(|p| p.item["sceneItemEnabled"] == false) {
                setting("hidden", "shutdown", true, false);
            }
            continue;
        };
        if here.iter().any(|p| p.grouped) {
            stay.push((name.to_owned(), tr("lighter.stay_group").to_owned(), 0.));
            continue;
        }
        let side = |key: &str, usual: u64| set[key].as_u64().unwrap_or(usual).clamp(16, 3840) as u32;
        let page = Page {
            group,
            file,
            width: side("width", 800),
            height: side("height", 600),
        };
        pages.push((name.to_owned(), page));
    }
    STATE.with_borrow_mut(|s| {
        s.rows = rows;
        s.stay = stay;
        s.of = pages.len();
    });
    crate::host::changed();
    if !engine.config().http.auto_start && !pages.is_empty() {
        return Err(tr("overlays.server_off").into());
    }
    // One look for a page shown by several sources, and none for one that is as it was the last time.
    let c = engine.config();
    let key = |p: &Page| format!("{} {} {} {} {}", p.group, p.file, p.width, p.height, mark(&c, &p.group));
    let mut wanted: Vec<(String, film::Ask)> = Vec::new();
    for (_, page) in &pages {
        let key = key(page);
        if wanted.iter().any(|(k, _)| *k == key) || LOOKS.with_borrow(|l| l.contains_key(&key)) {
            continue;
        }
        wanted.push((
            key,
            film::Ask {
                url: crate::overlays::url(&c, &page.group, &page.file),
                width: page.width,
                height: page.height,
            },
        ));
    }
    let pages: Vec<(String, String, Page)> = pages.into_iter().map(|(name, page)| (name, key(&page), page)).collect();
    drop(c);
    let light = plays(conn);
    let sort = |failed: Option<(&str, &str)>| {
        STATE.with_borrow_mut(|s| {
            for (name, key, page) in &pages {
                let known = s
                    .rows
                    .iter()
                    .any(|r| r.input == *name && matches!(r.what, What::Page { .. }))
                    || s.stay.iter().any(|(n, ..)| n == name)
                    || s.failed.iter().any(|(n, _)| n == name);
                if known {
                    continue;
                }
                if let Some((_, why)) = failed.filter(|(k, _)| k == key) {
                    s.failed.push((name.clone(), why.to_owned()));
                    s.done += 1;
                }
                let Some(look) = LOOKS.with_borrow(|l| l.get(key).cloned()) else {
                    continue;
                };
                s.done += 1;
                let after = match look.kind {
                    film::Kind::Picture => 0.,
                    kind if light && kind.moves() => film::LIGHT_COST,
                    film::Kind::Film => film::film_cost(page.width, page.height, look.fps),
                    _ => {
                        s.stay.push((name.clone(), why(&look), look.cost));
                        continue;
                    }
                };
                let ticked = look.kind == film::Kind::Picture || look.cost > after * WORTH;
                let page = page.clone();
                s.rows.push(Row {
                    input: name.clone(),
                    what: What::Page { page, look, after },
                    ticked,
                });
            }
        });
        crate::host::changed();
    };
    sort(None);
    if !wanted.is_empty() {
        let asks: Vec<film::Ask> = wanted.iter().map(|(_, ask)| ask.clone()).collect();
        film::look(&asks, |at, look| match look {
            Ok(look) => {
                LOOKS.with_borrow_mut(|all| {
                    if all.len() > 512 {
                        all.clear();
                    }
                    all.insert(wanted[at].0.clone(), look)
                });
                sort(None);
            }
            Err(why) => sort(Some((&wanted[at].0, &why))),
        })
        .await?;
    }
    STATE.with_borrow_mut(|s| {
        s.looked = true;
        // What helps the most comes first.
        s.rows.sort_by(|a, b| gain(b).total_cmp(&gain(a)));
    });
    Ok(())
}

fn gain(row: &Row) -> f64 {
    match &row.what {
        What::Page { look, after, .. } if look.kind.moves() => look.cost - after,
        What::Page { .. } => film::STILL_COST,
        What::Setting { .. } if row.ticked => 1.,
        What::Setting { .. } => 0.,
    }
}

/// Why a page stays a page.
fn why(look: &film::Look) -> String {
    let because = |one: &str| {
        tr(match one {
            "clock" => "lighter.stay_clock",
            "network" => "lighter.stay_network",
            "media" => "lighter.stay_media",
            "worker" => "lighter.stay_worker",
            _ => "lighter.stay_events",
        })
        .to_owned()
    };
    match look.kind {
        film::Kind::Calm | film::Kind::SeeThrough => tr("lighter.stay_module").into(),
        _ => {
            let why = because(look.live.first().map_or("events", String::as_str));
            if look.cost < RESTLESS {
                return why;
            }
            format!("{why} {}", trf("lighter.restless", &[("cost", &percent(look.cost))]))
        }
    }
}

/// How OBS is told to play a film or show a picture.
fn source(path: &Path) -> (&'static str, Value) {
    if path.extension().is_some_and(|e| e == "png") {
        return ("image_source", json!({"file": path, "unload": false}));
    }
    if path.extension().is_some_and(|e| e == film::ENDING) {
        return ("streamerz_film", json!({"file": path}));
    }
    // Restarted when shown again and not closed while hidden: it costs nothing there and comes back at once.
    let film = json!({"local_file": path, "is_local_file": true, "looping": true, "hw_decode": true,
        "restart_on_activate": true, "close_when_inactive": false, "clear_on_media_end": false});
    ("ffmpeg_source", film)
}

/// Draws the page into a file. `light` is for the Streamerz module in OBS.
async fn draw(
    engine: &Rc<Engine>,
    id: &str,
    page: &Page,
    sound: Option<&Sound>,
    light: bool,
) -> Result<(PathBuf, Value), String> {
    let dir = folder().join(id);
    let failed = |e: std::io::Error| trf("lighter.not_saved", &[("why", &e.to_string())]);
    std::fs::create_dir_all(&dir).map_err(failed)?;
    // Beside the one before: OBS may be playing that.
    let free = |ending: &str| {
        (1..)
            .map(|n| dir.join(format!("{n}.{ending}")))
            .find(|path| !path.exists())
            .unwrap_or_default()
    };
    let light = light.then(|| free(film::ENDING));
    let ask = film::Ask {
        url: crate::overlays::url(&engine.config(), &page.group, &page.file),
        width: page.width,
        height: page.height,
    };
    let named = sound.map(|s| (s.named.clone(), s.volume));
    let sound = sound.map(|s| film::Sound {
        bytes: s.bytes.clone(),
        volume: s.volume,
    });
    let far = |share: f64| {
        let moved = STATE.with_borrow_mut(|s| {
            let moved = share - s.share >= 0.02;
            if moved {
                s.share = share;
            }
            moved
        });
        if moved {
            crate::host::changed();
        }
    };
    /// A film that isn't finished leaves nothing behind.
    struct Half(Option<PathBuf>);
    impl Drop for Half {
        fn drop(&mut self) {
            if let Some(path) = &self.0 {
                let _ = std::fs::remove_file(path);
            }
        }
    }
    let mut half = Half(light.clone());
    let made = film::make(&ask, sound, light.as_deref(), far)
        .await
        .map_err(|why| match why.as_str() {
            "live" | "calm" | "seeThrough" => tr("lighter.now_live").to_owned(),
            _ => why,
        })?;
    let path = match light {
        Some(path) if made.ending == film::ENDING => {
            half.0 = None;
            path
        }
        _ => {
            let path = free(made.ending);
            crate::fileio::replace(&path, None, |f| std::io::Write::write_all(f, &made.bytes)).map_err(failed)?;
            path
        }
    };
    let kind = if made.ending == "png" { "picture" } else { "film" };
    let (sound, volume) = named.unzip();
    let about = json!({"kind": kind, "source": source(&path).0, "sound": sound, "volume": volume, "ms": made.ms, "fps": made.fps, "seam": made.seam, "errors": made.errors,
        "group": page.group, "file": page.file});
    STATE.with_borrow_mut(|s| s.sheet = made.sheet);
    Ok((path, about))
}

/// Does one of the things in the list.
async fn make(
    engine: &Rc<Engine>,
    port: &dyn ObsPort,
    conn: &str,
    row: &Row,
    sound: Option<&Sound>,
) -> Result<(), String> {
    let id = format!("{:012x}", crate::math::secure_u64() >> 16);
    let mut receipt = json!({"id": id, "connection": conn, "input": row.input, "state": "doing", "at": now_ms()});
    match &row.what {
        What::Setting { kind, key, to } => {
            let before = settings(port, conn, &row.input).await?[*key].clone();
            receipt["kind"] = (*kind).into();
            receipt["key"] = (*key).into();
            receipt["before"] = if before.is_null() { (!to).into() } else { before };
            keep(&receipt)?;
            if let Err(why) = put(port, conn, &row.input, json!({*key: to})).await {
                forget(&id);
                return Err(why);
            }
        }
        What::Page { page, .. } => {
            // As it is when the drawing starts: changed meanwhile, the film is of the older look.
            let mark = mark(&engine.config(), &page.group);
            let drawn = draw(engine, &id, page, sound, plays(conn)).await;
            let swapped = match drawn {
                Ok((path, about)) => {
                    merge(&mut receipt, about);
                    receipt["mark"] = mark.into();
                    swap_in(port, conn, &mut receipt, &path).await
                }
                Err(why) => Err(why),
            };
            if let Err(why) = swapped {
                if receipt["page"].is_string() && undo(port, conn, &receipt).await.is_err() {
                    // Kept: it can be put back when OBS answers again.
                    return Err(why);
                }
                forget(&id);
                return Err(why);
            }
        }
    }
    receipt["state"] = "done".into();
    keep(&receipt)
}

fn merge(into: &mut Value, more: Value) {
    if let (Some(into), Value::Object(more)) = (into.as_object_mut(), more) {
        into.extend(more);
    }
}

async fn put(port: &dyn ObsPort, conn: &str, input: &str, set: Value) -> Result<(), String> {
    let data = json!({"inputName": input, "inputSettings": set, "overlay": true});
    ask(port, conn, "SetInputSettings", data).await.map(|_| ())
}

/// The film takes the page's name and its place in every scene.
async fn swap_in(port: &dyn ObsPort, conn: &str, receipt: &mut Value, path: &Path) -> Result<(), String> {
    let name = receipt["input"].as_str().unwrap_or_default().to_owned();
    let all = places(port, conn).await?;
    let here: Vec<Place> = all.into_iter().filter(|p| p.source == name && !p.grouped).collect();
    if here.is_empty() {
        return Err(tr("studio.changed").into());
    }
    let before = settings(port, conn, &name).await?;
    let inputs = ask(port, conn, "GetInputList", json!({})).await?;
    let taken = |name: &str| {
        let mut all = inputs["inputs"].as_array().into_iter().flatten();
        all.any(|i| i["inputName"] == name)
    };
    let page = (1..100)
        .map(|n| match n {
            1 => trf("lighter.page_name", &[("name", &name)]),
            n => format!("{} {n}", trf("lighter.page_name", &[("name", &name)])),
        })
        .find(|n| !taken(n))
        .ok_or(tr("studio.name_taken"))?;
    receipt["page"] = page.clone().into();
    receipt["settings"] = before;
    let shown = here.iter().filter(|p| p.item["sceneItemEnabled"] != false);
    receipt["shown"] = shown.map(Place::key).collect();
    keep(receipt)?;
    ask(
        port,
        conn,
        "SetInputName",
        json!({"inputName": name, "newInputName": page}),
    )
    .await?;
    let (kind, set) = source(path);
    let silent = receipt["sound"].is_null() && kind == "ffmpeg_source";
    let id = fill(port, conn, &here, &name, Some((kind, set, silent))).await?;
    // The filters go along: a colour filter or a mask is part of how it looks.
    let filters = ask(port, conn, "GetSourceFilterList", json!({"sourceName": page})).await?;
    for f in filters["filters"].as_array().into_iter().flatten() {
        let data = json!({"sourceUuid": id, "filterName": f["filterName"], "filterKind": f["filterKind"],
            "filterSettings": f["filterSettings"]});
        ask(port, conn, "CreateSourceFilter", data).await?;
        if f["filterEnabled"] == false {
            let off = json!({"sourceUuid": id, "filterName": f["filterName"], "filterEnabled": false});
            ask(port, conn, "SetSourceFilterEnabled", off).await?;
        }
    }
    hide(port, conn, &here).await?;
    // Not loaded while hidden, so it costs nothing.
    put(port, conn, &page, json!({"shutdown": true})).await
}

/// The parts of an item's place that can be set.
fn placed(t: &Value) -> Value {
    let mut out = json!({});
    let bounded = t["boundsType"].as_str().is_some_and(|b| b != "OBS_BOUNDS_NONE");
    for key in [
        "positionX",
        "positionY",
        "rotation",
        "scaleX",
        "scaleY",
        "cropTop",
        "cropBottom",
        "cropLeft",
        "cropRight",
        "alignment",
        "boundsType",
        "cropToBounds",
    ] {
        if !t[key].is_null() {
            out[key] = t[key].clone();
        }
    }
    if bounded {
        for key in ["boundsAlignment", "boundsWidth", "boundsHeight"] {
            out[key] = t[key].clone();
        }
    }
    out
}

/// Puts a source over each of these items, just as they are. With `new` (its kind, its settings, and whether it
/// makes no sound) it is made first; gives its id.
async fn fill(
    port: &dyn ObsPort,
    conn: &str,
    here: &[Place],
    name: &str,
    new: Option<(&str, Value, bool)>,
) -> Result<Value, String> {
    let mut id = Value::Null;
    if new.is_none() {
        let inputs = ask(port, conn, "GetInputList", json!({})).await?;
        let mut all = inputs["inputs"].as_array().into_iter().flatten();
        id = all
            .find(|i| i["inputName"] == name)
            .map(|i| i["inputUuid"].clone())
            .ok_or(tr("studio.changed"))?;
    }
    let mut new = new;
    for place in here {
        let mut data = place.at();
        data["sceneItemEnabled"] = false.into();
        let made = if let Some((kind, set, silent)) = new.take() {
            data["inputName"] = name.into();
            data["inputKind"] = kind.into();
            data["inputSettings"] = set;
            let made = ask(port, conn, "CreateInput", data).await?;
            id = made["inputUuid"].clone();
            if silent {
                // OBS has a row in its mixer for every film, and drawing its meter costs a fifth of what the
                // film does. An OBS that can't be told keeps the row.
                let hidden = json!({"sourceUuid": id, "sourceSettings": {"mixer_hidden": true}});
                let _ = ask(port, conn, "SetSourcePrivateSettings", hidden).await;
            }
            made
        } else {
            // By its id: a name is looked for on that canvas only.
            data["sourceUuid"] = id.clone();
            ask(port, conn, "CreateSceneItem", data).await?
        };
        let with = |more: Value| {
            let mut data = place.at();
            data["sceneItemId"] = made["sceneItemId"].clone();
            for (key, value) in more.as_object().into_iter().flatten() {
                data[key] = value.clone();
            }
            data
        };
        let item = &place.item;
        let to = with(json!({"sceneItemTransform": placed(&item["sceneItemTransform"])}));
        ask(port, conn, "SetSceneItemTransform", to).await?;
        if let Some(index) = item["sceneItemIndex"].as_u64() {
            ask(
                port,
                conn,
                "SetSceneItemIndex",
                with(json!({"sceneItemIndex": index + 1})),
            )
            .await?;
        }
        if item["sceneItemBlendMode"]
            .as_str()
            .is_some_and(|b| b != "OBS_BLEND_NORMAL")
        {
            let blend = with(json!({"sceneItemBlendMode": item["sceneItemBlendMode"]}));
            ask(port, conn, "SetSceneItemBlendMode", blend).await?;
        }
        if item["sceneItemEnabled"] != false {
            ask(
                port,
                conn,
                "SetSceneItemEnabled",
                with(json!({"sceneItemEnabled": true})),
            )
            .await?;
        }
        if item["sceneItemLocked"] == true {
            ask(port, conn, "SetSceneItemLocked", with(json!({"sceneItemLocked": true}))).await?;
        }
    }
    Ok(id)
}

async fn hide(port: &dyn ObsPort, conn: &str, here: &[Place]) -> Result<(), String> {
    for place in here {
        let mut data = place.at();
        data["sceneItemId"] = place.item["sceneItemId"].clone();
        data["sceneItemEnabled"] = false.into();
        ask(port, conn, "SetSceneItemEnabled", data).await?;
    }
    Ok(())
}

/// Draws a film anew after its page changed. OBS plays the new one in the same place.
async fn again(engine: &Rc<Engine>, port: &dyn ObsPort, conn: &str, receipt: &Value) -> Result<(), String> {
    let text = |key: &str| receipt[key].as_str().unwrap_or_default().to_owned();
    let (id, name) = (text("id"), text("input"));
    let side = |key: &str, usual: u64| receipt["settings"][key].as_u64().unwrap_or(usual) as u32;
    let page = Page {
        group: text("group"),
        file: text("file"),
        width: side("width", 800),
        height: side("height", 600),
    };
    let sound = sound(engine, receipt)?;
    if heavy(receipt) && plays(conn) {
        // Another kind of source, so the page is there for a moment.
        undo(port, conn, receipt).await?;
        let look = film::Look::default();
        let row = Row {
            input: name,
            what: What::Page { page, look, after: 0. },
            ticked: true,
        };
        return make(engine, port, conn, &row, None).await;
    }
    let mark = mark(&engine.config(), &page.group);
    let light = receipt["source"] == "streamerz_film";
    let (path, about) = draw(engine, &id, &page, sound.as_ref(), light).await?;
    if about["source"] != receipt["source"] {
        // A picture that moves now is another kind of source: the page comes back, to be looked at again.
        undo(port, conn, receipt).await?;
        return Err(tr("lighter.moved_kind").into());
    }
    put(port, conn, &name, source(&path).1).await?;
    let mut receipt = receipt.clone();
    merge(&mut receipt, about);
    receipt["mark"] = mark.into();
    receipt["state"] = "done".into();
    keep(&receipt)?;
    // The one before is closed by now, or stays until it is put back.
    for old in std::fs::read_dir(folder().join(&id)).into_iter().flatten().flatten() {
        if old.path() != path && old.file_name() != "made.json" {
            let _ = std::fs::remove_file(old.path());
        }
    }
    Ok(())
}

/// Puts one thing back as it was, from wherever it got to.
async fn undo(port: &dyn ObsPort, conn: &str, receipt: &Value) -> Result<(), String> {
    let text = |key: &str| receipt[key].as_str().unwrap_or_default().to_owned();
    let (id, name) = (text("id"), text("input"));
    if receipt["key"].is_string() {
        put(port, conn, &name, json!({ text("key"): receipt["before"] })).await?;
        forget(&id);
        return Ok(());
    }
    let page = text("page");
    let all = places(port, conn).await?;
    let inputs = ask(port, conn, "GetInputList", json!({})).await?;
    let kind = |wanted: &str| {
        let mut all = inputs["inputs"].as_array().into_iter().flatten();
        all.find(|i| i["inputName"] == wanted)
            .map(|i| i["inputKind"].as_str().unwrap_or_default().to_owned())
    };
    let ours = kind(&name).is_some_and(|k| k != "browser_source");
    if kind(&page).is_none() && !ours {
        // Both are gone, or the page has its name already: nothing of ours is left.
        forget(&id);
        return Ok(());
    }
    let shown: Vec<Place> = all
        .iter()
        .filter(|p| p.source == name && ours && !p.grouped)
        .cloned()
        .collect();
    let finished = receipt["state"] == "done";
    if !finished {
        // Stopped halfway: the page is shown where it was before.
        let before = receipt["shown"].as_array().cloned().unwrap_or_default();
        for place in all.iter().filter(|p| before.contains(&p.key())) {
            let mut data = place.at();
            data["sceneItemId"] = place.item["sceneItemId"].clone();
            data["sceneItemEnabled"] = true.into();
            ask(port, conn, "SetSceneItemEnabled", data).await?;
        }
    }
    // Where the page still is, it is shown as the film was; where it isn't, it is put again.
    let mut missing = Vec::new();
    for film in shown.iter().filter(|_| finished) {
        let same = |p: &&Place| p.source == page && p.scene == film.scene && p.canvas == film.canvas;
        match all.iter().find(same) {
            Some(place) => {
                let mut data = place.at();
                data["sceneItemId"] = place.item["sceneItemId"].clone();
                data["sceneItemEnabled"] = film.item["sceneItemEnabled"].clone();
                ask(port, conn, "SetSceneItemEnabled", data).await?;
            }
            None => missing.push(film.clone()),
        }
    }
    let mut set = receipt["settings"].clone();
    if !set.is_object() {
        set = json!({});
    }
    set["shutdown"] = (set["shutdown"] == true).into();
    let there = kind(&page).is_some();
    if there {
        put(port, conn, &page, json!({"shutdown": set["shutdown"]})).await?;
    }
    if !missing.is_empty() {
        let new = (!there).then_some(("browser_source", set));
        fill(port, conn, &missing, &page, new.map(|(kind, set)| (kind, set, false))).await?;
    }
    if ours {
        ask(port, conn, "RemoveInput", json!({"inputName": name})).await?;
        // OBS lets its name go a moment later.
        for _ in 0..40 {
            let left = ask(port, conn, "GetInputList", json!({})).await?;
            let mut all = left["inputs"].as_array().into_iter().flatten();
            if !all.any(|i| i["inputName"] == name.as_str()) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }
    ask(
        port,
        conn,
        "SetInputName",
        json!({"inputName": page, "newInputName": name}),
    )
    .await?;
    forget(&id);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A canvas, a scene, and its items: their number, their source and whether they show.
    type Scene = (Option<String>, String, Vec<(u64, String, bool)>);

    /// An OBS with one page in a scene of each canvas, which does what it is told.
    #[derive(Default)]
    struct Obs {
        /// Name, id, kind and settings.
        inputs: RefCell<Vec<(String, String, String, Value)>>,
        /// Canvas, scene and its items: number, input's id, shown.
        scenes: RefCell<Vec<Scene>>,
        seen: RefCell<Vec<String>>,
        /// The request that fails.
        fails: std::cell::Cell<&'static str>,
        next: std::cell::Cell<u64>,
    }

    impl Obs {
        fn with_page() -> Self {
            let obs = Self::default();
            let set = json!({"url": "http://127.0.0.1/overlays/A/sky.html", "width": 1920, "height": 1080});
            let page = ("Sky".into(), "page-id".into(), "browser_source".into(), set);
            obs.inputs.borrow_mut().push(page);
            for (canvas, scene) in [(None, "Game"), (Some("v".into()), "Tall")] {
                let items = vec![(1, "page-id".into(), canvas.is_none())];
                obs.scenes.borrow_mut().push((canvas, scene.into(), items));
            }
            obs.next.set(10);
            obs
        }

        fn answer(&self, kind: &str, data: &Value) -> Option<Value> {
            let text = |key: &str| data[key].as_str().map(str::to_owned);
            let mut inputs = self.inputs.borrow_mut();
            let mut scenes = self.scenes.borrow_mut();
            let mut scene = scenes
                .iter_mut()
                .find(|(canvas, scene, _)| *canvas == text("canvasUuid") && Some(scene) == text("sceneName").as_ref());
            let number = self.next.get();
            self.next.set(number + 1);
            Some(match kind {
                "GetCanvasList" => json!({"canvases": [{"canvasUuid": "m", "canvasFlags": {"MAIN": true}},
                    {"canvasUuid": "v", "canvasFlags": {"MAIN": false}}]}),
                "GetSceneList" => {
                    let here = scenes.iter().filter(|(canvas, ..)| *canvas == text("canvasUuid"));
                    json!({"scenes": here.map(|(_, name, _)| json!({"sceneName": name})).collect::<Vec<_>>()})
                }
                "GetSceneItemList" => {
                    let name = |id: &str| inputs.iter().find(|i| i.1 == id).map(|i| i.0.clone());
                    let items = scene?.2.iter().enumerate().map(|(at, (n, id, on))| {
                        json!({"sceneItemId": n, "sourceName": name(id), "sceneItemEnabled": on, "sceneItemIndex": at,
                            "sceneItemTransform": {"positionX": 5., "boundsType": "OBS_BOUNDS_NONE", "boundsWidth": 0.}})
                    });
                    json!({"sceneItems": items.collect::<Vec<_>>()})
                }
                "GetInputList" => json!({"inputs": inputs.iter()
                    .map(|(name, id, kind, _)| json!({"inputName": name, "inputUuid": id, "inputKind": kind}))
                    .collect::<Vec<_>>()}),
                "GetInputSettings" => {
                    json!({"inputSettings": inputs.iter().find(|i| Some(&i.0) == text("inputName").as_ref())?.3})
                }
                "SetInputSettings" => {
                    let input = inputs.iter_mut().find(|i| Some(&i.0) == text("inputName").as_ref())?;
                    merge(&mut input.3, data["inputSettings"].clone());
                    json!({})
                }
                "SetInputName" => {
                    let to = text("newInputName")?;
                    if inputs.iter().any(|i| i.0 == to) {
                        return None;
                    }
                    inputs.iter_mut().find(|i| Some(&i.0) == text("inputName").as_ref())?.0 = to;
                    json!({})
                }
                "CreateInput" | "CreateSceneItem" => {
                    let id = text("sourceUuid").unwrap_or_else(|| format!("id{number}"));
                    if kind == "CreateInput" {
                        let (name, of) = (text("inputName")?, text("inputKind")?);
                        inputs.push((name, id.clone(), of, data["inputSettings"].clone()));
                    }
                    scene?.2.push((number, id.clone(), data["sceneItemEnabled"] == true));
                    json!({"sceneItemId": number, "inputUuid": id})
                }
                "SetSceneItemEnabled" => {
                    let items = &mut scene.as_mut()?.2;
                    items.iter_mut().find(|i| data["sceneItemId"] == i.0)?.2 = data["sceneItemEnabled"] == true;
                    json!({})
                }
                "SetSceneItemTransform" => {
                    // OBS refuses a box without a size.
                    assert!(data["sceneItemTransform"]["boundsWidth"].is_null());
                    json!({})
                }
                "SetSceneItemIndex" | "CreateSourceFilter" => json!({}),
                "GetSourceFilterList" => {
                    json!({"filters": [{"filterName": "Dim", "filterKind": "color", "filterSettings": {}}]})
                }
                "RemoveInput" => {
                    let at = inputs.iter().position(|i| Some(&i.0) == text("inputName").as_ref())?;
                    let id = inputs.remove(at).1;
                    scenes.iter_mut().for_each(|s| s.2.retain(|i| i.1 != id));
                    json!({})
                }
                _ => return None,
            })
        }

        /// What each scene shows, by name.
        fn shown(&self) -> Vec<Vec<String>> {
            let inputs = self.inputs.borrow();
            let name = |id: &str| inputs.iter().find(|i| i.1 == id).map(|i| format!("{} {}", i.0, i.2));
            let scenes = self.scenes.borrow();
            let items = |s: &(_, _, Vec<(u64, String, bool)>)| {
                let on = s.2.iter().filter(|i| i.2);
                on.filter_map(|i| name(&i.1)).collect()
            };
            scenes.iter().map(items).collect()
        }
    }

    impl ObsPort for Obs {
        fn send_request<'a>(
            &'a self,
            _: Option<&'a str>,
            kind: &'a str,
            data: Value,
        ) -> crate::ports::Fut<'a, Result<Value, String>> {
            self.seen.borrow_mut().push(kind.into());
            let answer = if self.fails.get() == kind {
                None
            } else {
                self.answer(kind, &data)
            };
            Box::pin(async move { answer.ok_or_else(|| format!("{kind} failed")) })
        }
        fn send_batch<'a>(
            &'a self,
            _: Option<&'a str>,
            _: bool,
            requests: Vec<Value>,
        ) -> crate::ports::Fut<'a, Result<Vec<Value>, String>> {
            Box::pin(async move { Ok(requests) })
        }
        fn is_connected(&self, _: Option<&str>) -> bool {
            true
        }
        fn connect(&self, _: Option<&str>) {}
        fn disconnect(&self, _: Option<&str>) {}
        fn reload(&self) {}
    }

    fn receipt(id: &str) -> Value {
        json!({"id": id, "connection": "c", "input": "Sky", "kind": "film", "state": "doing"})
    }

    #[test]
    fn a_film_takes_the_place_of_its_page_and_gives_it_back() {
        crate::engine::tests::run(async {
            let obs = Obs::with_page();
            let mut made = receipt("lighter-swap");
            swap_in(&obs, "c", &mut made, Path::new("/films/1.mp4")).await.unwrap();
            made["state"] = "done".into();
            // Shown where the page was, hidden where it was hidden.
            assert_eq!(obs.shown(), [vec!["Sky ffmpeg_source".to_owned()], vec![]]);
            let page = trf("lighter.page_name", &[("name", "Sky")]);
            assert_eq!(settings(&obs, "c", &page).await.unwrap()["shutdown"], true);
            // On both canvases, over the page.
            assert!(obs.scenes.borrow().iter().all(|s| s.2.len() == 2));
            // Hidden meanwhile, so the page comes back hidden; a scene made since gets the page too.
            obs.scenes.borrow_mut()[0].2[1].2 = false;
            let film = obs.scenes.borrow()[0].2[1].1.clone();
            let new = (None, "New".to_owned(), vec![(90, film, true)]);
            obs.scenes.borrow_mut().push(new);
            undo(&obs, "c", &made).await.unwrap();
            assert_eq!(obs.shown(), [vec![], vec![], vec!["Sky browser_source".to_owned()]]);
            assert_eq!(settings(&obs, "c", "Sky").await.unwrap()["shutdown"], false);
            assert!(!done().iter().any(|r| r["id"] == "lighter-swap"));
        });
    }

    #[test]
    fn a_film_that_was_never_finished_is_swept_away() {
        let all = std::env::temp_dir().join(format!("streamerz-sweep-{}", std::process::id()));
        for name in ["half", "whole"] {
            std::fs::create_dir_all(all.join(name)).unwrap();
        }
        crate::fileio::replace(&all.join("whole/made.json"), None, |f| {
            std::io::Write::write_all(f, b"{}")
        })
        .unwrap();
        sweep(&all, Duration::from_secs(60));
        assert!(all.join("half").exists());
        sweep(&all, Duration::ZERO);
        assert!(!all.join("half").exists() && all.join("whole").exists());
        std::fs::remove_dir_all(&all).unwrap();
    }

    #[test]
    fn a_swap_that_breaks_anywhere_is_put_back() {
        crate::engine::tests::run(async {
            let steps = [
                "SetInputName",
                "CreateInput",
                "SetSceneItemTransform",
                "CreateSceneItem",
                "CreateSourceFilter",
            ];
            for (at, step) in steps.into_iter().enumerate() {
                let obs = Obs::with_page();
                obs.fails.set(step);
                let mut made = receipt(&format!("lighter-break-{at}"));
                assert!(swap_in(&obs, "c", &mut made, Path::new("/films/1.mp4")).await.is_err());
                // Known on the disk before OBS heard of it, so it can be put back after a crash too.
                assert!(done().iter().any(|r| r["id"] == made["id"]), "{step}");
                obs.fails.set("");
                undo(&obs, "c", &made).await.unwrap();
                assert_eq!(obs.shown(), [vec!["Sky browser_source".to_owned()], vec![]], "{step}");
                assert_eq!(obs.inputs.borrow().len(), 1, "{step}");
            }
        });
    }

    #[test]
    fn what_is_worth_it_is_ticked_and_says_what_it_brings() {
        let page = Page {
            group: "A".into(),
            file: "sky.html".into(),
            width: 1920,
            height: 1080,
        };
        let look = film::Look::film(20, 30.);
        let row = Row {
            input: "Sky".into(),
            what: What::Page { page, look, after: 13. },
            ticked: true,
        };
        assert!(
            told(&row).contains("30%") && told(&row).contains("13%"),
            "{}",
            told(&row)
        );
        assert_eq!(gain(&row), 17.);
        // One that reacts stays, and is told on when it never rests.
        let mut chat = film::Look::film(20, 4.);
        chat.kind = film::Kind::Live;
        assert_eq!(why(&chat), tr("lighter.stay_events"));
        chat.cost = 14.;
        assert!(why(&chat).contains("14%"), "{}", why(&chat));
        assert_eq!(source(Path::new("a/1.szfilm")).0, "streamerz_film");
        assert_eq!(source(Path::new("a/1.png")).0, "image_source");
        assert_eq!(source(Path::new("a/1.webm")).1["looping"], true);
    }
}

//! The Add-ons page: everything Streamerz downloads. The parts that run in OBS and in the browser, whose
//! releases `crate::addons` finds and checks, the voices (`crate::voice::neural`) and Streamerz itself.

use crate::{
    addons::{self, Addon, Work, BROWSER, OBS},
    engine::Engine,
    i18n::{tr, trf},
    tiktok_bridge,
    voice::neural,
};
use serde_json::{json, Value};
use std::rc::Rc;

/// Why an add-on was left as it was: each says what to do.
pub const REASONS: &[&str] = &[
    "addons.failed.offline",
    "addons.failed.download",
    "addons.failed.signature",
    "addons.failed.mismatch",
    "addons.failed.disk",
    "addons.failed.none",
    "addons.failed.build",
    "addons.none.about",
    "addons.browser.setup",
    "module.open",
    "module.changed",
    "module.failed",
    "module.unsupported",
    "module.no_obs",
    "module.ambiguous",
    "module.unsafe",
];

/// What is in place and running of one add-on.
#[derive(Default)]
struct Place {
    /// It is there, of this version when that is known.
    installed: bool,
    version: Option<String>,
    /// The version its program is running now.
    running: Option<String>,
    /// Its program has yet to load what is in place.
    restart: bool,
    /// It works now.
    ready: bool,
    /// Why it can't be put in place, or what to do next.
    note: String,
    blocked: bool,
    /// Another build than the one made here is in place.
    behind: bool,
}

fn obs(engine: &Rc<Engine>) -> Option<Place> {
    if !engine.uses("obs") {
        return None;
    }
    let module = super::obs_studio::module_state(engine)?;
    let state = module["state"].as_str().unwrap_or_default();
    let text = |key: &str| module[key].as_str().map(str::to_owned);
    Some(Place {
        installed: !matches!(state, "missing" | "unavailable" | "remote"),
        version: text("installedVersion"),
        running: text("release"),
        restart: state == "restart",
        ready: matches!(state, "ready" | "old"),
        behind: state == "update",
        blocked: matches!(state, "unavailable" | "remote"),
        note: if matches!(state, "ready" | "missing" | "update") {
            String::new()
        } else {
            text("message").unwrap_or_default()
        },
    })
}

fn browser(engine: &Rc<Engine>) -> Option<Place> {
    if !engine.uses("tiktok") || !tiktok_bridge::set_up(&engine.config()) {
        return None;
    }
    let bridge = &engine.tiktok_bridge;
    let version = tiktok_bridge::placed_version();
    let running = Some(bridge.version()).filter(|version| bridge.is_connected() && !version.is_empty());
    let restart =
        matches!((&version, &running), (Some(placed), Some(running)) if tiktok_bridge::older(running, placed));
    Some(Place {
        installed: version.is_some() || running.is_some(),
        ready: running.is_some() && !restart,
        note: if running.is_none() {
            tr("addons.browser.closed").into()
        } else {
            String::new()
        },
        // The browser's store updates a copy that isn't loaded from our folder.
        blocked: version.is_none(),
        behind: version.is_some() && addons::local::folder(&BROWSER).is_some() && tiktok_bridge::behind(),
        version,
        running,
        restart,
    })
}

fn place(engine: &Rc<Engine>, addon: &Addon) -> Option<Place> {
    if addon.id == OBS.id {
        obs(engine)
    } else {
        browser(engine)
    }
}

/// Whether `latest` is worth offering over what is in place.
fn newer(place: &Place, latest: Option<&str>) -> bool {
    let Some(latest) = latest else { return false };
    match place.version.as_ref().or(place.running.as_ref()) {
        Some(version) => tiktok_bridge::older(version, latest),
        // In place, but from before releases said which they were.
        None => place.installed && !place.blocked,
    }
}

fn describe(engine: &Rc<Engine>, addon: &'static Addon) -> Option<Value> {
    let place = place(engine, addon)?;
    let state = addons::state(addon);
    let kept = addons::stored(addon).map(|package| package.manifest.version);
    // Looked for in this run, or downloaded before it.
    let latest = state.latest.clone().or(kept);
    let local = addons::local::folder(addon);
    let update = if local.is_some() {
        place.behind
    } else {
        newer(&place, latest.as_deref())
    };
    let mut progress = None;
    let (health, text) = match state.work {
        Work::Checking => ("busy", tr("addons.checking").to_owned()),
        Work::Building => ("busy", tr("addons.building").to_owned()),
        Work::Downloading { done, total } => {
            let percent = (done * 100).checked_div(total).unwrap_or(0);
            progress = Some(percent);
            ("busy", trf("addons.downloading", &[("percent", &percent.to_string())]))
        }
        Work::Failed(addons::Failure::Offline) => ("off", tr("addons.offline").to_owned()),
        Work::Failed(_) => ("down", tr("addons.failed").to_owned()),
        Work::Idle if update => ("standby", tr("addons.update_ready").to_owned()),
        Work::Idle if place.restart => ("attention", tr("addons.restart").to_owned()),
        Work::Idle if place.ready => ("up", tr("addons.ready").to_owned()),
        Work::Idle if place.installed => ("off", tr("addons.installed").to_owned()),
        Work::Idle => ("unset", tr("addons.missing").to_owned()),
    };
    let mut about = vec![tr(if addon.id == OBS.id {
        "addons.obs.about"
    } else {
        "addons.browser.about"
    })
    .to_owned()];
    if let Some(folder) = &local {
        about.push(trf("addons.local", &[("folder", &folder.display().to_string())]));
    }
    if let Some(version) = place.version.as_ref().filter(|_| local.is_none()) {
        about.push(trf("addons.version", &[("version", version)]));
    }
    if let Some(running) = place
        .running
        .as_ref()
        .filter(|running| local.is_none() && Some(*running) != place.version.as_ref())
    {
        about.push(trf("addons.running", &[("version", running)]));
    }
    if let (true, Some(latest)) = (local.is_none() && (update || !place.installed), &latest) {
        about.push(trf("addons.latest", &[("version", latest)]));
    }
    match (&state.work, &state.needs) {
        (Work::Failed(why), _) => about.push(why.message().to_owned()),
        (_, Some((version, minimum))) => {
            about.push(trf("addons.needs", &[("version", version), ("minimum", minimum)]));
        }
        _ if !place.note.is_empty() => about.push(place.note.clone()),
        _ => {}
    }
    let working = matches!(state.work, Work::Checking | Work::Building | Work::Downloading { .. });
    let can_install = !working && !place.blocked && (update || !place.installed);
    let can_restore = !working
        && !place.blocked
        && addon.id == OBS.id
        && addons::previous(addon)
            .is_some_and(|old| place.version.as_ref().is_some_and(|now| *now != old.manifest.version));
    Some(json!({
        "id": addon.id, "health": health, "state": text, "about": about.join(" "),
        "work": match state.work { Work::Failed(why) => why.id(), Work::Idle => "", _ => "working" },
        "installed": place.installed, "installedVersion": place.version, "runningVersion": place.running,
        "latestVersion": latest, "development": local.is_some(), "updateAvailable": update, "restartNeeded": place.restart,
        "progress": progress, "canCheck": !working, "canInstall": can_install, "canRestore": can_restore,
    }))
}

/// Every add-on whose program is set up here.
pub fn model(engine: &Rc<Engine>) -> Vec<Value> {
    addons::ALL.iter().filter_map(|addon| describe(engine, addon)).collect()
}

/// A row's button: `op` is the action, the rest how it looks.
fn button(op: &str, label: &'static str, icon: &str) -> Value {
    json!({"id": op, "label": tr(label), "icon": icon})
}

fn row(key: &str, label: &str, about: &str, (health, state): (&str, &str), buttons: Vec<Value>) -> Value {
    json!({"key": key, "label": label, "about": about, "status": {"health": health, "text": state},
        "control": {"type": "buttons", "buttons": buttons}})
}

/// One that runs in another program: its state when that is set up here, else where to set it up.
fn program(engine: &Rc<Engine>, addon: &'static Addon) -> Value {
    let id = addon.id;
    let (name, about, page) = if id == OBS.id {
        ("addons.obs", "addons.obs.about", "Stream Apps")
    } else {
        ("addons.browser", "addons.browser.about", "Accounts")
    };
    let Some(known) = describe(engine, addon) else {
        let mut set_up = button("set_up", "addons.set_up", "arrow-right");
        set_up["go"] = page.into();
        return row(
            &format!("addon.{id}"),
            tr(name),
            tr(about),
            ("unset", tr("addons.not_set_up")),
            vec![set_up],
        );
    };
    let act = |op: &str| format!("addon:{id}:{op}");
    let mut buttons = Vec::new();
    if known["progress"].is_number() {
        buttons.push(button(&act("cancel"), "dialogs.cancel", "x"));
    } else if known["canInstall"] == true {
        buttons.push(if known["updateAvailable"] == true {
            button(&act("install"), "addons.update", "arrow-up")
        } else {
            button(&act("install"), "addons.install", "download")
        });
    } else if known["canCheck"] == true {
        buttons.push(button(&act("check"), "addons.check", "refresh-cw"));
    }
    if known["development"] == true && known["canCheck"] == true {
        // What was changed there is built first, then put in place.
        buttons.retain(|button| button["label"] != tr("addons.check"));
        buttons.push(button(&act("check"), "addons.build", "wrench"));
    }
    if known["canRestore"] == true {
        buttons.push(button(&act("restore"), "addons.undo", "rotate-ccw"));
    }
    let text = |key: &str| known[key].as_str().unwrap_or_default();
    let mut row = row(
        &format!("addon.{id}"),
        tr(name),
        text("about"),
        (text("health"), text("state")),
        buttons,
    );
    row["progress"] = known["progress"].clone();
    row
}

/// The voices that were downloaded, the program that speaks them, and the one on its way.
fn voices() -> Vec<Value> {
    let running = neural::active_download();
    let failed = super::voices::failed();
    let mut rows = Vec::new();
    let installed = ("up", tr("addons.installed"));
    let mut known: Vec<(&str, &str, String)> = vec![("engine", tr("addons.voice_engine"), String::new())];
    known.extend(neural::catalog().iter().map(|voice| {
        let language = if voice.language == "multi" { "" } else { &voice.language };
        let about = [language, &super::pages::size(voice.disk_bytes)];
        (
            voice.id.as_str(),
            voice.name.as_str(),
            about.join(" ").trim().to_owned(),
        )
    }));
    for (id, name, about) in known {
        let engine = id == "engine";
        let about = if engine {
            tr("addons.voice_engine.about")
        } else {
            about.as_str()
        };
        let key = format!("voice.{id}");
        if let Some(download) = running.as_ref().filter(|download| download.id == id) {
            let state = match download.phase.as_str() {
                "verifying" => tr("addons.checking").to_owned(),
                "unpacking" => tr("addons.unpacking").to_owned(),
                _ => trf("addons.downloading", &[("percent", &download.percent.to_string())]),
            };
            let stop = vec![button("voice:cancel", "dialogs.cancel", "x")];
            let mut row = row(&key, name, about, ("busy", &state), stop);
            row["progress"] = download.percent.into();
            rows.push(row);
        } else if let Some((_, why)) = failed.as_ref().filter(|(failed, _)| failed == id) {
            let again = vec![button(&format!("voice:install:{id}"), "ai.retry", "refresh-cw")];
            rows.push(row(&key, name, why, ("down", tr("addons.voice_failed")), again));
        } else if engine && neural::engine_installed() {
            let remove = vec![button("voice:remove:engine", "btn.delete", "trash-2")];
            rows.push(row(&key, name, about, installed, remove));
        } else if !engine && neural::is_model_installed(id) {
            let remove = vec![button(&format!("voice:remove:{id}"), "btn.delete", "trash-2")];
            rows.push(row(&key, name, about, installed, remove));
        }
    }
    let mut find = button("find_voices", "sounds.show.find_voices", "search");
    find["go"] = "Sounds".into();
    rows.push(
        json!({"key": "find_voices", "label": tr("addons.more_voices"), "about": tr("addons.more_voices.about"),
        "control": {"type": "buttons", "buttons": [find]}}),
    );
    rows
}

/// Where a development build takes the add-ons from. A release has no choice: its own, signed.
fn source() -> Option<Value> {
    if !crate::brand::IS_DEV {
        return None;
    }
    let local = addons::ALL.iter().any(|addon| addons::local::folder(addon).is_some());
    let about = if addons::local::told() {
        "addons.source.told"
    } else {
        "addons.source.about"
    };
    let (state, op, label) = if local {
        (
            "addons.source.local",
            "source:released:pick",
            "addons.source.use_released",
        )
    } else {
        ("addons.source.released", "source:local:pick", "addons.source.use_local")
    };
    let buttons = if addons::local::told() {
        vec![]
    } else {
        vec![button(op, label, "git-branch")]
    };
    Some(row(
        "addons.source",
        tr("addons.source"),
        tr(about),
        ("standby", tr(state)),
        buttons,
    ))
}

/// The Add-ons page: everything Streamerz downloads, with what is running now and how to stop it.
pub fn sections(engine: &Rc<Engine>) -> Vec<Value> {
    let mut programs: Vec<Value> = addons::ALL.iter().map(|addon| program(engine, addon)).collect();
    programs.extend(source());
    let mut sections = vec![
        json!({"title": "Streamerz", "icon": "app-window", "rows": [super::sections::updates(&engine.config())]}),
        json!({"title": tr("addons.programs"), "icon": "puzzle", "rows": programs}),
        json!({"title": tr("addons.voices"), "icon": "mic", "rows": voices()}),
    ];
    if engine.uses("obs") {
        sections.insert(2, super::face::section());
    }
    sections
}

/// The page's row in Settings, so searching Settings finds it too.
pub fn settings_row() -> Value {
    let mut open = button("addons", "addons.open", "download");
    open["go"] = "Addons".into();
    json!({"key": "addons", "label": tr("addons.title"), "about": tr("addons.settings_about"),
        "control": {"type": "buttons", "buttons": [open]}})
}

/// Runs one operation and says what is there afterwards. `install` also updates.
pub async fn run(engine: &Rc<Engine>, id: &str, op: &str) -> Result<Value, String> {
    let addon = addons::ALL
        .into_iter()
        .find(|addon| addon.id == id)
        .ok_or_else(|| format!("there is no add-on {id}"))?;
    if place(engine, addon).is_none() {
        return Err(tr("addons.none.about").into());
    }
    match op {
        "cancel" => {
            addons::cancel(addon);
        }
        "check" => {
            addons::check(addon).await.map_err(|why| why.message().to_owned())?;
            super::obs_studio::module_moved();
        }
        "install" if addon.id == BROWSER.id => {
            if tiktok_bridge::placed_version().is_none() {
                return Err(tr("addons.browser.setup").into());
            }
            addons::get(addon).await.map_err(|why| why.message().to_owned())?;
            tiktok_bridge::place(engine);
        }
        "install" | "restore" if addon.id == OBS.id => {
            let done = super::obs_studio::module_setup(engine, op == "restore").await?;
            if done["cancelled"] == true {
                return Ok(done);
            }
        }
        _ => return Err(format!("{id} has no operation {op}")),
    }
    Ok(describe(engine, addon).unwrap_or(Value::Null))
}

/// A button of the page: `addon:<id>:<operation>`, `voice:cancel`, `voice:install:<id>` or
/// `voice:remove:<id>`. What went wrong shows in the row, and in a notice when it is about something else.
pub fn act(engine: &Rc<Engine>, action: &str) -> Result<Value, String> {
    let (kind, rest) = action.split_once(':').unwrap_or_default();
    let (first, second) = rest.split_once(':').unwrap_or((rest, ""));
    match (kind, first) {
        ("face", op @ ("find" | "off" | "install" | "status")) => return super::face::act(engine, op, json!({})),
        ("voice", "cancel") => return super::voices::act(engine, "voice_dl_cancel", "").unwrap_or(Ok(Value::Null)),
        ("voice", "install") if second != "engine" => {
            return super::voices::act(engine, "voice_download", second).unwrap_or(Ok(Value::Null))
        }
        ("voice", "remove") => {
            let engine = engine.clone();
            let (id, program) = (second.to_owned(), second == "engine");
            let name = neural::catalog_entry(&id).map_or("", |voice| voice.name.as_str());
            let question = if program {
                tr("voices.engine_remove_confirm").to_owned()
            } else {
                trf("voices.remove_named_confirm", &[("name", name)])
            };
            tokio::task::spawn_local(async move {
                let agreed = super::prompts::confirm(question, tr("dialogs.cancel"), tr("btn.delete")).await;
                if agreed.unwrap_or(false) {
                    let act = if program {
                        "voice_engine_remove"
                    } else {
                        "voice_catalog_remove"
                    };
                    if let Some(Err(why)) = super::voices::act(&engine, act, &id) {
                        super::prompts::notice(tr("addons.title").into(), why);
                    }
                }
            });
            return Ok(json!({"accepted": true}));
        }
        ("source", from @ ("released" | "local")) if crate::brand::IS_DEV => {
            addons::local::pick_released(from == "released").map_err(|why| why.to_string())?;
            super::obs_studio::module_moved();
            super::obs_studio::module_follow();
            crate::host::changed();
            return Ok(json!({"accepted": true}));
        }
        ("addon", _) if !second.is_empty() => {}
        _ => return Err(format!("addons has no action {action}")),
    }
    let (engine, id, op) = (engine.clone(), first.to_owned(), second.to_owned());
    tokio::task::spawn_local(async move {
        if let Err(why) = run(&engine, &id, &op).await {
            let shown = why == addons::Failure::Cancelled.message()
                || addons::ALL
                    .iter()
                    .any(|addon| addon.id == id && matches!(addons::state(addon).work, Work::Failed(_)));
            if !shown {
                super::prompts::notice(tr("addons.title").into(), why);
            }
        }
    });
    Ok(json!({"accepted": true}))
}

/// How long a build is still for before it is taken.
const SETTLE: std::time::Duration = std::time::Duration::from_secs(3);

/// A development build puts each new build of OBS's module in place by itself, as soon as it is there.
pub async fn follow_builds(engine: Rc<Engine>) {
    use crate::fswatch::{follow, Follow};
    use tokio::time::{sleep_until, Instant};
    let Some(repo) = addons::local::folder(&OBS) else {
        return;
    };
    let dir = addons::local::package(&OBS).map_or(repo, |package| package.dir);
    let (tx, mut changes) = tokio::sync::mpsc::unbounded_channel();
    let watch = follow(dir, Follow::Folder { recursive: false }, tx, |_| {});
    tokio::pin!(watch);
    let mut due = Some(Instant::now() + SETTLE);
    loop {
        tokio::select! {
            () = &mut watch => return,
            change = changes.recv() => match change {
                Some(_) => due = Some(Instant::now() + SETTLE),
                None => return,
            },
            () = sleep_until(due.unwrap_or_else(Instant::now)), if due.is_some() => {
                due = None;
                if place(&engine, &OBS).is_some() {
                    super::obs_studio::module_follow();
                }
            }
        }
    }
}

/// The hourly check, as the updates setting says: `Ask` only looks, `Background` also downloads. The
/// browser's copy is put in place then, except while a live is read through it. OBS's always asks.
pub async fn automatic(engine: &Rc<Engine>) {
    use crate::update::Updates;
    let mode = engine.config().updates;
    if mode == Updates::Ignore {
        return;
    }
    for addon in addons::ALL {
        // What a stream that just began leaves for later is looked at again when it ends.
        if super::recover::on_air() {
            return;
        }
        // One built here changes when it is built, not by the hour (`follow_builds`).
        if addons::local::folder(addon).is_some()
            || !place(engine, addon).is_some_and(|place| place.installed && !place.blocked)
        {
            continue;
        }
        // A failure waits for the next hour: it is in Settings, and nobody is told.
        if mode == Updates::Ask {
            let _ = addons::check(addon).await;
        } else if addons::get(addon).await.is_ok()
            && addon.id == BROWSER.id
            && !engine.tiktok_connected()
            && !super::recover::on_air()
        {
            tiktok_bridge::place(engine);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(sections: &[Value]) -> Vec<&Value> {
        sections
            .iter()
            .flat_map(|section| section["rows"].as_array().unwrap())
            .collect()
    }

    #[test]
    fn the_page_offers_every_add_on_before_anything_is_set_up() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(json!({"actions": []}));
            let page = sections(&engine);
            let rows = rows(&page);
            let find = |key: &str| *rows.iter().find(|row| row["key"] == key).unwrap();
            for (key, page) in [
                ("addon.obs-module", "Stream Apps"),
                ("addon.browser-extension", "Accounts"),
                ("find_voices", "Sounds"),
            ] {
                assert_eq!(find(key)["control"]["buttons"][0]["go"], page, "{key}");
            }
            assert_eq!(find("addon.obs-module")["status"]["health"], "unset");
            assert_eq!(find("updates")["control"]["button"]["id"], "check_now");
            assert!(act(&engine, "voice:install:engine").is_err());
            assert!(act(&engine, "voice:install:piper:none").is_err());
            assert!(act(&engine, "addon:obs-module").is_err());
        });
    }

    #[test]
    fn a_voice_that_failed_says_why_and_offers_another_try() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        let id = &neural::catalog()[0].id;
        super::super::voices::fail(id, "HTTP 503");
        let rows = voices();
        let key = format!("voice.{id}");
        let row = rows.iter().find(|row| row["key"] == key.as_str()).unwrap();
        assert_eq!(
            (&row["status"]["health"], &row["about"]),
            (&json!("down"), &json!("HTTP 503"))
        );
        assert_eq!(row["control"]["buttons"][0]["id"], format!("voice:install:{id}"));
        super::super::voices::forget_failure();
        assert!(voices().iter().all(|row| row["status"]["health"] != "down"));
    }
}

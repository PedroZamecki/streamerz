//! Settings' Add-ons: what is known of the parts of Streamerz that run in OBS and in the browser, and
//! the ways to update them. `crate::addons` finds and checks their releases.

use crate::{
    addons::{self, Addon, Work, BROWSER, OBS},
    engine::Engine,
    i18n::{tr, trf},
    tiktok_bridge,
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
        ready: state == "ready",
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
    let update = newer(&place, latest.as_deref());
    let (health, text) = match state.work {
        Work::Checking => ("busy", tr("addons.checking").to_owned()),
        Work::Downloading { done, total } => {
            let percent = (done * 100).checked_div(total).unwrap_or(0).to_string();
            ("busy", trf("addons.downloading", &[("percent", &percent)]))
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
    if let Some(version) = &place.version {
        about.push(trf("addons.version", &[("version", version)]));
    }
    if let Some(running) = place
        .running
        .as_ref()
        .filter(|running| Some(*running) != place.version.as_ref())
    {
        about.push(trf("addons.running", &[("version", running)]));
    }
    if let (true, Some(latest)) = (update || !place.installed, &latest) {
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
    let working = matches!(state.work, Work::Checking | Work::Downloading { .. });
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
        "latestVersion": latest, "updateAvailable": update, "restartNeeded": place.restart,
        "canCheck": !working, "canInstall": can_install, "canRestore": can_restore,
    }))
}

/// Every add-on whose program is set up here.
pub fn model(engine: &Rc<Engine>) -> Vec<Value> {
    addons::ALL.iter().filter_map(|addon| describe(engine, addon)).collect()
}

pub fn section(engine: &Rc<Engine>) -> Value {
    let mut rows: Vec<Value> = model(engine)
        .iter()
        .map(|addon| {
            let id = addon["id"].as_str().unwrap_or_default();
            let mut buttons = Vec::new();
            let mut button = |op: &str, label: &'static str, icon: &str| {
                buttons.push(json!({"id": format!("addon:{id}:{op}"), "label": tr(label), "icon": icon}));
            };
            if addon["canInstall"] == true {
                let update = addon["updateAvailable"] == true;
                button(
                    "install",
                    if update { "addons.update" } else { "addons.install" },
                    if update { "arrow-up" } else { "download" },
                );
            } else if addon["canCheck"] == true {
                button("check", "addons.check", "refresh-cw");
            }
            if addon["canRestore"] == true {
                button("restore", "addons.undo", "rotate-ccw");
            }
            let name = tr(if id == OBS.id { "addons.obs" } else { "addons.browser" });
            json!({"key": format!("addon.{id}"), "label": name, "about": addon["about"],
                "status": {"health": addon["health"], "text": addon["state"]},
                "control": {"type": "buttons", "buttons": buttons}})
        })
        .collect();
    if rows.is_empty() {
        rows.push(
            json!({"key": "addons", "label": tr("addons.none"), "about": tr("addons.none.about"),
            "control": {"type": "buttons", "buttons": []}}),
        );
    }
    json!({"title": tr("addons.title"), "icon": "download", "rows": rows})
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
        "check" => addons::check(addon).await.map_err(|why| why.message().to_owned())?,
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

/// A button of the section: `addon:<id>:<operation>`. What went wrong shows in the row, and in a notice
/// when it is about something else.
pub fn act(engine: &Rc<Engine>, action: &str) -> Result<Value, String> {
    let mut parts = action.split(':').skip(1);
    let (Some(id), Some(op)) = (parts.next(), parts.next()) else {
        return Err(format!("settings has no action {action}"));
    };
    let (engine, id, op) = (engine.clone(), id.to_owned(), op.to_owned());
    tokio::task::spawn_local(async move {
        if let Err(why) = run(&engine, &id, &op).await {
            let shown = addons::ALL
                .iter()
                .any(|addon| addon.id == id && matches!(addons::state(addon).work, Work::Failed(_)));
            if !shown {
                super::prompts::notice(tr("addons.title").into(), why);
            }
        }
    });
    Ok(json!({"accepted": true}))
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
        if !place(engine, addon).is_some_and(|place| place.installed && !place.blocked) {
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

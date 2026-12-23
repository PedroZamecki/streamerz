//! The optional Streamerz module for OBS (the streamerz-obs repository, docs/OBS-MODULE.md): requests on the existing
//! OBS connection, under the vendor `streamerz`. Without it, OBS answers that the vendor is missing.

use super::{ask, vendor_missing, ObsPort};
use serde_json::{json, Value};

pub(super) const VENDOR: &str = "streamerz";

/// Whether OBS has no module, or one from before this request (obs-websocket's words for it).
fn missing(error: &str) -> bool {
    vendor_missing(error) || error.to_ascii_lowercase().contains("no request was found")
}

/// One module request: its answer, or "missing" (no module in this OBS, or too old a one) or "failed".
pub(super) async fn call(port: &dyn ObsPort, conn: &str, kind: &str, params: Value) -> Result<Value, &'static str> {
    let mut response = ask(
        port,
        conn,
        "CallVendorRequest",
        json!({"vendorName":VENDOR, "requestType":kind, "requestData":params}),
    )
    .await
    .map_err(|e| if missing(&e) { "missing" } else { "failed" })?;
    response.get_mut("responseData").map(Value::take).ok_or("failed")
}

use super::{chosen, generation, scope, tr, trf, Conn, Engine, DOCTOR};
use crate::{
    addons,
    core::prompts,
    obs_setup::{
        module::{self as disk, Plan},
        restore::obs_processes,
    },
};
use std::{cell::RefCell, rc::Rc};

// One inspection on first use. Re-read on connection checks and user actions,
// never on frame updates, and keep local paths out of the public studio model.
thread_local! {
    static LOCAL: RefCell<Option<Result<Plan, &'static str>>> = const {RefCell::new(None)};
}

pub(super) fn invalidate() {
    LOCAL.with_borrow_mut(|s| *s = None);
}

/// The newest module version this Streamerz knows. One newer than that is left as it is.
const NEWEST: u64 = 4;

fn status(local: Option<&Result<Plan, &'static str>>, live: Option<&Result<Value, bool>>, connected: bool) -> Value {
    let info = live.and_then(|r| r.as_ref().ok());
    let version = info.and_then(|v| v["version"].as_u64()).filter(|n| *n > 0);
    let ready = version.is_some_and(|n| n >= 2);
    let plan = local.and_then(|p| p.as_ref().ok());
    let package = plan.and_then(|p| p.package.as_ref());
    let same = info.is_some_and(|v| package.is_some_and(|p| v["build"] == p.manifest.build));
    let release = info.and_then(|v| v["release"].as_str());
    // OBS runs one from before what the Stream page needs, and no newer one was looked for yet.
    let old = plan.is_some() && version.is_some_and(|v| v < NEWEST);
    let can_install = plan.is_some_and(|p| p.needed() && !p.older(release)) && version.is_none_or(|v| v <= NEWEST);
    let (state, key) = match local {
        _ if can_install && plan.is_some_and(Plan::update) => ("update", "module.update_hint"),
        _ if can_install && !ready => ("missing", "module.missing"),
        _ if old && (same || plan.is_none_or(|p| !p.current)) => ("old", "module.old"),
        _ if ready && (same || plan.is_none_or(|p| !p.current) || version > Some(NEWEST)) => ("ready", "module.ready"),
        Some(Ok(p)) if p.disabled => ("disabled", "module.disabled"),
        Some(Ok(_)) if !connected => ("installed", "module.installed"),
        Some(Ok(_)) if live.is_none() => ("checking", "module.checking"),
        Some(Ok(_)) if matches!(live, Some(Err(false))) => ("failed", "module.failed_check"),
        Some(Ok(_)) => ("restart", "module.restart"),
        Some(Err(key)) => ("unavailable", *key),
        None => ("remote", "module.remote"),
    };
    let message = if key == "module.incompatible" {
        trf(key, &[("version", disk::minimum(package))])
    } else {
        tr(key).into()
    };
    let indicator = match state {
        "ready" => super::status("up", "doctor.ready", None),
        "old" => super::status("attention", "module.old_label", None),
        "restart" => super::status("attention", "module.restart_label", None),
        "installed" => super::status("off", "module.installed_label", None),
        "checking" => super::status("busy", "doctor.checking", None),
        "failed" => super::status("down", "doctor.error", None),
        _ => Value::Null,
    };
    json!({"state":state,"status":indicator,"message":message,"local":local.is_some(),"loadedVersion":version,
        "installed":plan.is_some_and(|p|p.current),"legacy":plan.is_some_and(Plan::legacy),
        "minimumObs":disk::minimum(package),
        "installedVersion":plan.and_then(Plan::version),"release":release,"canInstall":(can_install || old) && !matches!(state, "ready" | "restart"),
        "update":matches!(state, "update" | "old"),"restartRequired":state=="restart",
        "adopt":info.is_some_and(|v|v["adopt"]==true),
        "links":info.is_some_and(|v|v["links"]==true),
        "view":info.is_some_and(|v|v["view"]==true),
        "transitions":info.is_some_and(|v|v["transitions"]==true),
        "verticalTransitions":info.is_some_and(|v|v["verticalTransitions"]==true),
        "levels":info.is_some_and(|v|v["levels"]==true),
        "profiling":info.is_some_and(|v|v["profiling"]==true || v["version"]==2)})
}

/// What the Stream page says about the module, until `hidden` (the user closed this one). Only for an OBS
/// here that answered: the page costs OBS much more without it, and scenes and transitions made here don't
/// all show in OBS.
pub(super) fn notice(module: &Value, hidden: Option<&str>) -> Option<Value> {
    if module["local"] != true || module["view"] == true {
        return None;
    }
    let state = module["state"].as_str()?;
    let (key, go) = match state {
        "missing" if module["installed"] != true => ("module.page_missing", "install"),
        "update" | "old" => ("module.page_old", "install"),
        "restart" => ("module.page_restart", ""),
        "disabled" => ("module.disabled", ""),
        _ => return None,
    };
    // Closed for the module there was: another one asks again.
    let about = format!("{state} {}", module["release"].as_str().unwrap_or_default());
    (hidden != Some(about.trim())).then(|| json!({"text": tr(key), "go": go, "about": about.trim()}))
}

pub(super) fn model(conn: Option<&Conn>) -> Value {
    DOCTOR.with_borrow(|doctors| {
        let live = conn
            .and_then(|c| doctors.get(&c.id).filter(|d| d.generation == generation(&c.id)))
            .and_then(|d| d.probes.as_ref()?.vendor.get("streamerz/version"));
        if conn.is_some_and(|c| !c.local) {
            return status(None, live, true);
        }
        LOCAL.with_borrow_mut(|s| status(Some(s.get_or_insert_with(disk::detect)), live, conn.is_some()))
    })
}

/// A development build puts the module built beside it over the one in OBS, at once and with a backup. True
/// when it did: OBS runs it the next time it opens.
pub(super) fn follow_build() -> Result<bool, String> {
    let Some(package) = addons::local::package(&addons::OBS) else {
        return Ok(false);
    };
    let version = package.manifest.version.clone();
    // No OBS it can go in: the page says so.
    let Ok(plan) = disk::plan(Some(package)) else {
        return Ok(false);
    };
    let done = plan.follow(|| !obs_processes().is_empty())?;
    if done {
        invalidate();
        crate::host::changed();
        crate::say(format!(
            "OBS module: the {version} built here is in place. OBS runs it the next time it opens."
        ));
    }
    Ok(done)
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Setup {
    Check,
    Install,
    /// Goes back to the release before.
    Restore,
}

pub(super) async fn setup(engine: &Rc<Engine>, value: &Value, setup: Setup) -> Result<Value, String> {
    let selected = chosen(engine);
    if value["connectionId"].is_string() || selected.is_some() {
        let conn = scope(engine, value)?;
        if selected.as_ref().is_none_or(|c| c.id != conn) {
            return Err(tr("studio.changed").into());
        }
    }
    invalidate();
    let state = model(selected.as_ref());
    if setup == Setup::Check {
        crate::host::changed();
        return Ok(state);
    }
    let restore = setup == Setup::Restore;
    let package = if restore {
        addons::previous(&addons::OBS).ok_or(tr("module.changed"))?
    } else {
        // Nothing is downloaded for an OBS it couldn't go in.
        disk::detect().map_err(|k| tr(k).to_owned())?;
        addons::get(&addons::OBS)
            .await
            .map_err(|why| why.message().to_owned())?
    };
    invalidate();
    let version = package.manifest.version.clone();
    let plan = disk::plan(Some(package)).map_err(|k| tr(k).to_owned())?;
    if !plan.needed() || !restore && plan.older(state["release"].as_str()) {
        crate::host::changed();
        let state = model(selected.as_ref());
        // Asked for a newer one than there is.
        return if state["state"] == "old" {
            Err(tr("module.no_newer").into())
        } else {
            Ok(state)
        };
    }
    let (title, yes) = if restore {
        ("module.restore_title", "module.restore")
    } else if plan.update() {
        ("module.update_title", "module.update")
    } else {
        ("module.install_title", "module.install")
    };
    let (title, yes) = (tr(title), tr(yes));
    let detail = if plan.legacy() {
        tr("module.legacy")
    } else if plan.update() {
        tr("module.backup")
    } else {
        ""
    };
    // OBS keeps the file it runs, so it is closed first: nothing is offered until it is.
    let open = || !obs_processes().is_empty();
    let review = trf("module.review", &[("version", &version)]);
    let ask = |text: String, groups: Vec<Value>, yes: &'static str| {
        prompts::report_private(prompts::Report {
            title: title.into(),
            text,
            groups,
            yes: yes.into(),
            blocked: false,
        })
        .1
    };
    loop {
        let waiting = open();
        let answer = if waiting {
            ask(tr("module.close").into(), Vec::new(), tr("studio.check_again"))
        } else {
            ask(
                [detail, review.as_str()].join(" ").trim_start().into(),
                vec![
                    json!({"title":tr("module.destination"),"rows":[{"label":plan.target.display().to_string(),"health":"off"}]}),
                ],
                yes,
            )
        };
        if !answer.await.unwrap_or(false) {
            return Ok(json!({"cancelled":true}));
        }
        if !waiting && !open() {
            break;
        }
    }
    // Closing OBS ends its connection, so only the files have to be as they were.
    let result = plan.install(open);
    invalidate();
    crate::host::changed();
    result?;
    Ok(model(chosen(engine).as_ref()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_module_too_old_for_a_request_is_missing_not_broken() {
        // What obs-websocket 5.7 answers.
        assert!(missing(
            "CallVendorRequest failed: No request was found by that name. (600)"
        ));
        assert!(missing("No vendor was found by that name."));
        assert!(!missing("the connection closed"));
    }

    #[test]
    fn installation_and_loaded_build_are_independent() {
        let root = std::env::temp_dir().join(crate::engine::uuid());
        let mut plan = disk::fixture(&root);
        assert_eq!(status(Some(&Ok(plan.clone())), None, false)["canInstall"], true);
        std::fs::create_dir_all(plan.target.parent().unwrap()).unwrap();
        std::fs::write(&plan.target, b"fixture").unwrap();
        plan = disk::fixture(&root);
        let offline = status(Some(&Ok(plan.clone())), None, false);
        assert_eq!(offline["state"], "installed");
        assert_eq!(offline["update"], false);
        assert_eq!(offline["canInstall"], false);
        let stale = Ok(json!({"version":3,"build":"other"}));
        assert_eq!(
            status(Some(&Ok(plan.clone())), Some(&stale), true)["restartRequired"],
            true
        );
        plan.package = Some(addons::fixture("1.0.0", "this-build"));
        let loaded = Ok(json!({"version":4,"build":"this-build","adopt":true,"release":"1.0.0"}));
        let result = status(Some(&Ok(plan.clone())), Some(&loaded), true);
        assert_eq!(result["state"], "ready");
        assert_eq!(result["adopt"], true);
        assert_eq!(result["installedVersion"], "1.0.0");
        plan.disabled = true;
        assert_eq!(status(Some(&Ok(plan)), Some(&Err(true)), true)["state"], "disabled");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn an_older_module_in_obs_is_said_and_can_be_updated() {
        let root = std::env::temp_dir().join(crate::engine::uuid());
        let mut plan = disk::fixture(&root);
        std::fs::create_dir_all(plan.target.parent().unwrap()).unwrap();
        std::fs::write(&plan.target, b"fixture").unwrap();
        plan = disk::fixture(&root);
        plan.package = Some(addons::fixture("1.0.0", "b"));
        let old = Ok(json!({"version":2,"build":"b","release":"1.0.0"}));
        let result = status(Some(&Ok(plan.clone())), Some(&old), true);
        assert_eq!(
            (result["state"].as_str(), result["canInstall"].as_bool()),
            (Some("old"), Some(true))
        );
        let said = notice(&result, None).unwrap();
        assert_eq!(
            (said["text"].as_str(), said["go"].as_str()),
            (Some(tr("module.page_old")), Some("install"))
        );
        // Closed, it stays closed for this one only.
        assert!(notice(&result, said["about"].as_str()).is_none());
        assert!(notice(&result, Some("old 0.9.0")).is_some());
        let new = Ok(json!({"version":4,"build":"b","release":"1.1.0","view":true}));
        let result = status(Some(&Ok(plan)), Some(&new), true);
        assert_eq!(result["state"], "ready");
        assert!(notice(&result, None).is_none());
        let missing = status(Some(&Ok(disk::fixture(&root.join("none")))), Some(&Err(true)), true);
        assert_eq!(notice(&missing, None).unwrap()["text"], tr("module.page_missing"));
        // Another computer's OBS can't share its picture anyway.
        assert!(notice(&status(None, Some(&Err(true)), true), None).is_none());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn remote_never_offers_install_and_only_reports_confirmed_features() {
        let loaded = Ok(json!({"version":2,"links":true}));
        let remote = status(None, Some(&loaded), true);
        assert_eq!(remote["state"], "ready");
        assert_eq!(remote["canInstall"], false);
        assert_eq!(remote["links"], true);
        assert_eq!(status(None, Some(&Err(true)), true)["state"], "remote");
        assert_eq!(status(Some(&Err("module.no_obs")), None, false)["profiling"], false);
    }
}

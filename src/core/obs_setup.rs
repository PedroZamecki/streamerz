//! The OBS setup part of the Backups page and its WebSocket request (`StreamerzSetupBackup`), which MCP
//! reaches too: back up OBS with Streamerz's settings, check the setup, restore with a preview first.
//! The work runs on a blocking task only while asked; nothing here waits or polls otherwise.

#[path = "obs_selection.rs"]
mod selection;
#[path = "obs_setup_ui.rs"]
mod ui;

use super::pages::{button, confirm, danger, table};
use super::prompts::{report, Report};
use super::view::column;
use crate::agents::Places;
use crate::engine::Engine;
use crate::i18n::{tr, trf};
use crate::obs_setup::{inventory, online, restore, store, Tokens};
use serde_json::{json, Value};
use std::rc::Rc;

/// Streamerz's settings as the running app holds them, their secrets kept apart (the file's own secrets
/// are sealed for this computer, so they are taken from memory).
fn streamerz_part(engine: &Rc<Engine>, kinds: Vec<String>) -> Result<store::StreamerzPart, String> {
    crate::backup::flush_current(engine)
        .map_err(|error| trf("backups.save_failed", &[("error", &error.to_string())]))?;
    let cfg = crate::config_path();
    let (mut settings, assets) = selection::config(&engine.config(), &kinds)?;
    let found = crate::secrets::split(&mut settings);
    let mut files = Vec::new();
    if settings.as_object().is_some_and(|obj| !obj.is_empty()) {
        files.push((
            cfg.clone(),
            serde_json::to_vec_pretty(&settings).map_err(|e| e.to_string())?,
        ));
    }
    if kinds.iter().any(|k| k == "community") {
        let file = cfg.with_file_name("community.json");
        if file.exists() {
            files.push((file.clone(), std::fs::read(file).map_err(|e| e.to_string())?));
        }
    }
    let secrets = found
        .into_iter()
        .filter_map(|(at, value)| {
            Some(store::SecretValue {
                file: "{STREAMERZ_CONFIG}/streamerz.json".into(),
                at: format!("/{at}"),
                value: value.as_str()?.to_owned(),
            })
        })
        .collect();
    Ok(store::StreamerzPart {
        kinds,
        files,
        secrets,
        assets,
    })
}

/// This computer's OBS setup and places.
fn here() -> (Places, inventory::Inventory, Tokens) {
    let places = Places::here();
    let inv = inventory::read(&places);
    let root = inv.install.as_ref().map(|i| i.root.clone()).unwrap_or_default();
    let tokens = Tokens::here(&places, &root);
    (places, inv, tokens)
}

/// Makes a snapshot off the core's thread.
async fn make(engine: &Rc<Engine>, kinds: Vec<String>, label: String) -> Result<store::Manifest, String> {
    selection::validate(&kinds, true)?;
    let part = streamerz_part(engine, kinds)?;
    tokio::task::spawn_blocking(move || {
        let obs = part
            .kinds
            .iter()
            .any(|k| matches!(k.as_str(), "scenes" | "profiles" | "media"));
        let (_, inv, tokens) = if obs {
            here()
        } else {
            let places = Places::here();
            let tokens = Tokens::here(&places, std::path::Path::new(""));
            (places, inventory::Inventory::default(), tokens)
        };
        if obs && inv.install.is_none() {
            return Err(tr("obs_setup.no_obs").to_owned());
        }
        store::make(
            &store::root(),
            &inv,
            &tokens,
            part,
            store::Kind::Manual,
            &label,
            crate::fmt::now_secs() as i64,
        )
    })
    .await
    .map_err(|e| e.to_string())?
}

/// OBS runs on this computer (its process), or Streamerz is connected to one.
pub fn obs_running(engine: &Engine) -> bool {
    !restore::obs_processes().is_empty() || engine.obs_connected(None)
}

/// The restore plan for a snapshot, off the core's thread.
async fn plan(id: String) -> Result<(store::Manifest, restore::Plan), String> {
    tokio::task::spawn_blocking(move || {
        let root = store::root();
        let m = store::get(&root, &id)?;
        let (_, current, mut tokens) = here();
        if current.install.is_none() {
            // No OBS settings here yet: they go where the backup's were.
            if let Some(obs) = &m.obs {
                tokens.0.retain(|(n, _)| n != "OBS_CONFIG");
                tokens
                    .0
                    .insert(0, ("OBS_CONFIG".into(), crate::obs_setup::slashed(&obs.install.root)));
            }
        }
        let families = inventory::installed_families();
        let plan = restore::plan(&root, &m, &current, &tokens, families.as_deref())?;
        Ok((m, plan))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// The plain text summary for MCP.
pub fn preview_text(plan: &restore::Plan) -> String {
    let mut out = Vec::new();
    for c in &plan.collections {
        out.push(match c.status {
            "same" => trf("obs_setup.collection_same", &[("name", &c.name)]),
            "renamed" => trf("obs_setup.collection_renamed", &[("name", &c.name), ("to", &c.to)]),
            _ => trf("obs_setup.collection_new", &[("name", &c.name)]),
        });
    }
    for p in &plan.profiles {
        out.push(match p.status {
            "same" => trf("obs_setup.profile_same", &[("name", &p.name)]),
            "renamed" => trf("obs_setup.profile_renamed", &[("name", &p.name), ("to", &p.to)]),
            _ => trf("obs_setup.profile_new", &[("name", &p.name)]),
        });
    }
    out.push(trf(
        "obs_setup.files",
        &[
            ("count", &plan.writes.len().to_string()),
            ("size", &super::pages::size(plan.bytes())),
            ("same", &plan.same.to_string()),
        ],
    ));
    if !plan.moved.is_empty() {
        let folder = plan
            .moved
            .first()
            .and_then(|m| m.to.parent())
            .map(|p| p.display().to_string())
            .unwrap_or_default();
        out.push(trf(
            "obs_setup.moved",
            &[("count", &plan.moved.len().to_string()), ("folder", &folder)],
        ));
    }
    if !plan.kept.is_empty() {
        out.push(trf("obs_setup.kept", &[("count", &plan.kept.len().to_string())]));
    }
    for p in &plan.plugins_missing {
        let name = p.plugin.clone().unwrap_or_else(|| p.id.clone());
        out.push(trf(
            "obs_setup.plugin_missing",
            &[("name", &name), ("sources", &p.sources.join(", "))],
        ));
    }
    for f in &plan.fonts_missing {
        let name = format!("{} {}", f.face, f.style).trim().to_owned();
        out.push(trf("obs_setup.font_missing", &[("name", &name)]));
    }
    if let Some((then, now)) = &plan.older_obs {
        out.push(trf("obs_setup.older_obs", &[("then", then), ("now", now)]));
    }
    out.join("\n")
}

/// The plan as MCP gives it.
fn plan_json(plan: &restore::Plan) -> Value {
    let mut v = serde_json::to_value(plan).unwrap_or_default();
    v["bytes"] = plan.bytes().into();
    v["preview"] = preview_text(plan).into();
    v
}

/// The OBS setup table on the Backups page.
pub fn page_table() -> Value {
    let rows = store::list(&store::root())
        .iter()
        .map(|m| {
            let why = match m.kind {
                store::Kind::Manual => tr("backups.kind_manual"),
                store::Kind::Restore => tr("backups.kind_restore"),
            };
            let mut names: Vec<&str> = m.collections.iter().map(|c| c.name.as_str()).collect();
            if names.is_empty() {
                names.extend(m.kinds.iter().map(|k| ui::label(k)));
            }
            let obs = m
                .obs
                .as_ref()
                .and_then(|o| o.version.clone())
                .unwrap_or_else(|| tr("backups.version_unknown").into());
            json!({"id": m.id, "name": m.id, "enabled": true, "cells": [
                crate::fmt::shown_when(m.made), obs, names.join(", "), why,
                super::pages::size(m.size())]})
        })
        .collect();
    let top = |mut b: Value, primary: bool| {
        b["top"] = true.into();
        if primary {
            b["primary"] = true.into();
        }
        b
    };
    let mut model = table(
        "obs_setup",
        tr("obs_setup.title"),
        tr("obs_setup.empty"),
        vec![
            column("when", "backups.when", 170),
            column("obs", "obs_setup.obs", 80),
            column("collections", "obs_setup.collections", 200),
            column("why", "backups.why", 130),
            column("size", "backups.size", 90),
        ],
        rows,
        vec![
            top(button("obs.backup", "obs_setup.back_up", "archive", false), true),
            top(button("obs.online", "obs_setup.online", "cloud", false), false),
            top(button("obs.check", "obs_setup.check", "file-check", false), false),
            button("obs.restore", "obs_setup.restore", "history", true),
            {
                let mut b = top(
                    button("obs.open_folder", "btn.open_folder", "folder-open", false),
                    false,
                );
                b["iconOnly"] = true.into();
                b
            },
            danger(confirm(
                button("obs.delete", "btn.delete", "trash-2", true),
                tr("obs_setup.delete_ask").into(),
                "btn.delete",
            )),
        ],
    );
    model["icon"] = "archive".into();
    model["columns"][2]["priority"] = 0.into();
    model["columns"][3]["priority"] = 6.into();
    model["showTitle"] = true.into();
    model["guide"] = tr("obs_setup.guide").into();
    model["guideBelow"] = true.into();
    model["strip"] = true.into();
    model
}

fn group(groups: &mut Vec<Value>, title: &'static str, rows: Vec<Value>) {
    if !rows.is_empty() {
        groups.push(json!({"title":tr(title),"rows":rows}));
    }
}

fn installation(kind: &str, version: Option<&str>) -> String {
    let kind = match kind {
        "native" => tr("obs_setup.native"),
        "portable" => tr("obs_setup.portable"),
        "windows" => "Windows",
        "macos" => "macOS",
        "flatpak" => "Flatpak",
        "snap" => "Snap",
        other => other,
    };
    format!(
        "OBS Studio {} ({kind})",
        version.unwrap_or(tr("backups.version_unknown"))
    )
}

fn plugin_row(p: &inventory::PluginNeed, health: &str) -> Value {
    json!({"health":health, "label":p.plugin.as_deref().filter(|name| !name.is_empty()).unwrap_or(&p.id), "detail":p.sources.join(", ")})
}

fn check_report(inv: &inventory::Inventory, families: Option<&[String]>, has_manager: bool) -> Report {
    let mut report = Report {
        title: tr("obs_setup.check").into(),
        text: tr("obs_setup.no_obs").into(),
        groups: vec![],
        yes: String::new(),
        blocked: false,
    };
    let Some(install) = &inv.install else { return report };
    let files: usize = inv.collections.iter().map(|c| c.files.len()).sum();
    report.text = trf(
        "obs_setup.found",
        &[
            ("obs", &installation(&install.kind, inv.version.as_deref())),
            ("collections", &inv.collections.len().to_string()),
            ("profiles", &inv.profiles.len().to_string()),
            ("files", &files.to_string()),
            ("secrets", &inv.secrets.len().to_string()),
        ],
    );
    let groups = &mut report.groups;
    let mut missing = vec![];
    let mut fonts = std::collections::BTreeSet::new();
    let mut collections = vec![];
    for c in &inv.collections {
        let before = missing.len();
        for f in c.files.iter().filter(|f| !f.exists) {
            missing.push(json!({"health":"attention","label":format!("{} / {}",c.name,f.source),"detail":f.path}));
        }
        if let Some(families) = families {
            fonts.extend(c.fonts.iter().filter(|f| !families.contains(&f.face.to_lowercase())));
        }
        let detail = if missing.len() > before {
            tr("obs_setup.missing_files")
        } else if inv.current.collection == c.name {
            tr("obs_setup.current")
        } else {
            ""
        };
        collections
            .push(json!({"label":c.name,"health":if missing.len()>before {"attention"} else {"up"},"detail":detail}));
    }
    group(groups, "obs_setup.collections", collections);
    let profiles = inv
        .profiles
        .iter()
        .map(|p| {
            let detail = if inv.current.profile == p.name {
                tr("obs_setup.current")
            } else {
                ""
            };
            json!({"label":p.name,"icon":"user","detail":detail})
        })
        .collect();
    group(groups, "obs_setup.profiles", profiles);
    group(groups, "obs_setup.missing_files", missing);
    let mut plugins = vec![];
    let mut absent = vec![];
    for p in &inv.plugins {
        if p.plugin.is_some() {
            plugins.push(plugin_row(p, "up"));
        } else if has_manager {
            absent.push(plugin_row(p, "attention"));
        } else {
            plugins.push(plugin_row(p, "unset"));
        }
    }
    group(groups, "obs_setup.missing_plugins", absent);
    group(
        groups,
        "obs_setup.missing_fonts",
        fonts.into_iter().map(font_row).collect(),
    );
    group(groups, "obs_setup.plugins", plugins);
    report
}

fn font_row(f: &inventory::Font) -> Value {
    json!({"health":"attention","label":f.face,"detail":f.style})
}

fn change(name: &str, to: &str, status: &str) -> Value {
    match status {
        "same" => json!({"label":name,"health":"up","detail":tr("obs_setup.same")}),
        "renamed" => json!({"label":name,"icon":"copy","detail":trf("obs_setup.as",&[("name",to)])}),
        _ => json!({"label":name,"icon":"plus","detail":tr("obs_setup.new")}),
    }
}

fn after_steps(done: bool) -> Value {
    let rows = ["obs_setup.camera", "obs_setup.keys"].map(|key| {
        if done {
            json!({"label":tr(key),"checked":false})
        } else {
            json!({"label":tr(key),"health":"unset"})
        }
    });
    json!({"title":tr("obs_setup.after"),"rows":rows})
}

fn preview(plan: &restore::Plan, origin: &str, running: bool) -> Report {
    let mut groups = vec![];
    let writes = !plan.nothing_for_obs();
    let blocked = writes && running;
    let mut summary = vec![];
    if writes {
        summary.push(if blocked {
            json!({"health":"attention","label":tr("obs_setup.close_obs_first")})
        } else {
            json!({"health":"up","label":tr("obs_setup.closed")})
        });
    }
    if let Some((then, now)) = &plan.older_obs {
        summary.push(json!({"health":"attention","label":trf("obs_setup.older_obs",&[("then",then),("now",now)])}));
    }
    let files = trf(
        "obs_setup.write",
        &[
            ("count", &plan.writes.len().to_string()),
            ("size", &super::pages::size(plan.bytes())),
        ],
    );
    let same = trf("obs_setup.unchanged", &[("count", &plan.same.to_string())]);
    summary.push(json!({"icon":"file","label":files,"detail":same}));
    group(&mut groups, "obs_setup.before", summary);
    group(
        &mut groups,
        "obs_setup.collections",
        plan.collections
            .iter()
            .map(|c| change(&c.name, &c.to, c.status))
            .collect(),
    );
    group(
        &mut groups,
        "obs_setup.profiles",
        plan.profiles.iter().map(|p| change(&p.name, &p.to, p.status)).collect(),
    );
    group(
        &mut groups,
        "obs_setup.copies",
        plan.moved
            .iter()
            .map(|m| {
                let name = m.was.rsplit('/').next().unwrap_or(&m.was);
                json!({"icon":"copy","label":name,"detail":m.to})
            })
            .collect(),
    );
    group(
        &mut groups,
        "obs_setup.kept_settings",
        plan.kept
            .iter()
            .map(|path| json!({"icon":"lock","label":path}))
            .collect(),
    );
    group(
        &mut groups,
        "obs_setup.missing_plugins",
        plan.plugins_missing
            .iter()
            .map(|p| plugin_row(p, "attention"))
            .collect(),
    );
    group(
        &mut groups,
        "obs_setup.missing_fonts",
        plan.fonts_missing.iter().map(font_row).collect(),
    );
    let mut text = trf(
        "obs_setup.origin",
        &[("when", &crate::fmt::shown_when(plan.made)), ("obs", origin)],
    );
    text.push(' ');
    text.push_str(if writes {
        tr("obs_setup.restore_ask")
    } else {
        tr("obs_setup.nothing")
    });
    let yes = if writes {
        groups.push(after_steps(false));
        tr("obs_setup.restore")
    } else if !plan.streamerz.is_empty() {
        text.push(' ');
        text.push_str(tr("obs_setup.streamerz_ask"));
        tr("obs_setup.settings_only")
    } else {
        ""
    };
    Report {
        title: tr("obs_setup.preview").into(),
        text,
        groups,
        yes: yes.into(),
        blocked,
    }
}

/// Runs one of the page's OBS setup buttons.
pub fn act(engine: &Rc<Engine>, action: &str, id: &str) -> Result<Value, String> {
    let accepted = Ok(json!({"accepted": true}));
    match action {
        "obs.open_folder" => {
            let root = store::root();
            std::fs::create_dir_all(&root).map_err(|e| e.to_string())?;
            crate::oauth::open_browser(&root.display().to_string());
            accepted
        }
        "obs.delete" => {
            store::delete(&store::root(), id).map_err(|error| trf("backups.delete_failed", &[("error", &error)]))?;
            accepted
        }
        "obs.backup" | "obs.online" | "obs.check" | "obs.restore" => {
            let (engine, action, id) = (engine.clone(), action.to_owned(), id.to_owned());
            let task = tokio::task::spawn_local(async move {
                let result = match action.as_str() {
                    "obs.backup" => backup_flow(&engine).await,
                    "obs.online" => online_flow(&engine).await,
                    "obs.check" => check_flow().await,
                    _ => restore_flow(&engine, id).await,
                };
                if let Err(error) = result {
                    super::prompts::notice(tr("obs_setup.title").into(), error);
                }
                crate::host::changed();
            });
            drop(task);
            accepted
        }
        _ => Err(format!("no such action: {action}")),
    }
}

async fn backup_flow(engine: &Rc<Engine>) -> Result<(), String> {
    let sizes = selection::sizes(engine).await?;
    let Some(kinds) = ui::choose(&sizes, None).await else {
        return Ok(());
    };
    let work = {
        let engine = engine.clone();
        tokio::task::spawn_local(async move { make(&engine, kinds, String::new()).await })
    };
    super::prompts::wait(
        tr("obs_setup.title").into(),
        tr("obs_setup.backing_up").into(),
        work.abort_handle(),
    );
    let Ok(made) = work.await else { return Ok(()) };
    let made = made.map_err(|error| trf("backups.create_failed", &[("error", &error)]))?;
    crate::say(trf("obs_setup.created", &[("name", &made.id)]));
    super::prompts::notice(
        tr("obs_setup.title").into(),
        trf(
            "obs_setup.created_detail",
            &[
                ("files", &made.files.len().to_string()),
                ("size", &super::pages::size(made.size())),
            ],
        ),
    );
    Ok(())
}

async fn online_flow(engine: &Rc<Engine>) -> Result<(), String> {
    let _operation = engine
        .cloud
        .operation
        .try_lock()
        .map_err(|_| tr("cloud.busy").to_string())?;
    if !engine.cloud.has_session() && !engine.cloud.has_saved() {
        online::available().await?;
        if !ask(tr("cloud.signed_out").into(), "cloud.sign_in").await {
            return Ok(());
        }
        super::cloud::login(engine).await.map_err(online::message)?;
        if !engine.cloud.has_session() {
            return Ok(());
        }
    }
    let quota = engine
        .cloud
        .setup("GET", "quota", &Value::Null)
        .await
        .map_err(online::message)?;
    let copies = online::list(&engine.cloud).await?;
    let Some((op, id)) = ui::browse(&quota, &copies).await else {
        return Ok(());
    };
    if op == "delete" {
        online::item(&engine.cloud, &id, true).await?;
        return Ok(());
    }
    let kinds = if op == "make" {
        let sizes = selection::sizes(engine).await?;
        let Some(kinds) = ui::choose(&sizes, Some(&quota)).await else {
            return Ok(());
        };
        Some(kinds)
    } else {
        None
    };
    let Some(key) = unlock(&quota, true, copies.is_empty()).await? else {
        return Ok(());
    };
    let result = transfer(engine, &quota, &copies, &id, kinds, key).await?;
    if !result.is_null() {
        super::prompts::notice(
            tr("obs_setup.online").into(),
            tr(if op == "make" {
                "obs_setup.uploaded"
            } else {
                "obs_setup.downloaded"
            })
            .into(),
        );
    }
    Ok(())
}

async fn unlock(quota: &Value, interactive: bool, first: bool) -> Result<Option<online::Key>, String> {
    let salt = quota["salt"]
        .as_str()
        .filter(|s| crate::cloud::valid_id(s))
        .ok_or_else(|| tr("obs_setup.unavailable").to_owned())?
        .to_string();
    let lookup = salt.clone();
    if let Some(key) = tokio::task::spawn_blocking(move || online::Key::load(&lookup))
        .await
        .map_err(|e| e.to_string())?
    {
        return Ok(Some(key));
    }
    if !interactive {
        return Err("Unlock Online backups in the Streamerz window first.".into());
    }
    let Some(phrase) = ui::unlock().await else {
        return Ok(None);
    };
    if first {
        let Some(again) = super::prompts::secret(
            tr("obs_setup.passphrase").into(),
            tr("obs_setup.confirm_passphrase").into(),
        )
        .await
        else {
            return Ok(None);
        };
        if again != phrase {
            return Err(tr("obs_setup.passphrase_mismatch").into());
        }
    }
    if phrase.trim().is_empty() {
        return Err(tr("obs_setup.invalid_passphrase").into());
    }
    tokio::task::spawn_blocking(move || Some(online::Key::derive(&salt, &phrase)))
        .await
        .map_err(|e| e.to_string())
}

async fn transfer(
    engine: &Rc<Engine>,
    quota: &Value,
    copies: &[Value],
    id: &str,
    kinds: Option<Vec<String>>,
    key: online::Key,
) -> Result<Value, String> {
    let result = if let Some(kinds) = kinds {
        selection::validate(&kinds, quota["media"] == true)?;
        // A typo on another computer must never replace the last readable snapshot.
        if let Some(first) = copies.first() {
            online::verify(&engine.cloud, &key, first["id"].as_str().unwrap_or_default()).await?;
        }
        let m = make(engine, kinds, String::new()).await?;
        crate::host::changed();
        online::upload(&engine.cloud, &key, &store::root(), m, quota).await?
    } else {
        let snapshot = online::download(&engine.cloud, &key, &store::root(), id).await?;
        crate::host::changed();
        json!({"made":store::summary(&snapshot)})
    };
    let salt = quota["salt"].as_str().unwrap_or_default().to_string();
    tokio::task::spawn_blocking(move || key.remember(&salt))
        .await
        .map_err(|e| e.to_string())??;
    Ok(result)
}

async fn online_request(engine: &Rc<Engine>, req: &Value, op: &str, id: &str) -> Result<Value, String> {
    let _operation = engine
        .cloud
        .operation
        .try_lock()
        .map_err(|_| tr("cloud.busy").to_string())?;
    if op == "online_delete" {
        return online::item(&engine.cloud, id, true).await;
    }
    let quota = engine
        .cloud
        .setup("GET", "quota", &Value::Null)
        .await
        .map_err(online::message)?;
    let copies = online::list(&engine.cloud).await?;
    if op == "online_list" {
        return Ok(json!({"quota":quota,"backups":copies}));
    }
    let kinds = if op == "upload" {
        let mut kinds = selection::requested(req, quota["media"] == true)?;
        if req.get("kinds").is_none() {
            let available = selection::sizes(engine).await?;
            kinds.retain(|k| available.iter().any(|(name, _)| name == k));
        }
        Some(kinds)
    } else {
        None
    };
    let key = unlock(&quota, false, false)
        .await?
        .ok_or_else(|| tr("obs_setup.invalid_passphrase").to_owned())?;
    transfer(engine, &quota, &copies, id, kinds, key).await
}

async fn check_flow() -> Result<(), String> {
    let result = tokio::task::spawn_blocking(|| {
        let inv = here().1;
        // Inventory already matched each kind to the plugin manager's modules.
        let has_manager = !inv.plugins.is_empty()
            && inv
                .install
                .as_ref()
                .is_some_and(|i| i.root.join("plugin_manager/modules.json").is_file());
        let families = inv
            .collections
            .iter()
            .any(|c| !c.fonts.is_empty())
            .then(inventory::installed_families)
            .flatten();
        check_report(&inv, families.as_deref(), has_manager)
    })
    .await
    .map_err(|e| e.to_string())?;
    drop(report(result));
    Ok(())
}

async fn ask(text: String, yes: &'static str) -> bool {
    let answer = super::prompts::confirm(text, tr("cloud.cancel"), tr(yes));
    crate::host::prompts_changed();
    answer.await.unwrap_or(false)
}

/// Only while a prompt needs OBS to close. The last check before applying covers a restart.
async fn until_closed(engine: &Engine) {
    loop {
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        if !obs_running(engine) {
            return;
        }
    }
}

/// Waits for OBS to close, with a prompt the user can cancel. False when cancelled.
async fn wait_for_obs(engine: &Rc<Engine>) -> bool {
    if !obs_running(engine) {
        return true;
    }
    let engine = engine.clone();
    let watch = tokio::task::spawn_local(async move { until_closed(&engine).await });
    super::prompts::wait(
        tr("obs_setup.title").into(),
        tr("obs_setup.close_obs").into(),
        watch.abort_handle(),
    );
    watch.await.is_ok()
}

async fn restore_flow(engine: &Rc<Engine>, id: String) -> Result<(), String> {
    let (m, plan) = plan(id).await?;
    let origin = m
        .obs
        .as_ref()
        .map(|obs| installation(&obs.install.kind, obs.version.as_deref()))
        .unwrap_or_else(|| tr("obs_setup.obs").into());
    if !plan.nothing_for_obs() && obs_running(engine) {
        tokio::select! {
            _ = report(preview(&plan, &origin, true)) => return Ok(()),
            _ = until_closed(engine) => {}
        }
    }
    if !report(preview(&plan, &origin, false)).await.unwrap_or(false) {
        return Ok(());
    }
    let with_streamerz = !plan.streamerz.is_empty()
        && (plan.nothing_for_obs() || ask(tr("obs_setup.streamerz_ask").into(), "obs_setup.restore_settings").await);
    if !plan.nothing_for_obs() {
        if !wait_for_obs(engine).await {
            return Ok(());
        }
        let (m2, plan2) = (m.clone(), plan.clone());
        let written = tokio::task::spawn_blocking(move || {
            let root = store::root();
            let secrets = store::secrets(&root, &m2)?;
            restore::apply(&root, &m2, &plan2, &secrets)
        })
        .await
        .map_err(|e| e.to_string())?
        .map_err(|error| trf("backups.restore_failed", &[("error", &error)]))?;
        let summary = trf(
            "obs_setup.restored",
            &[
                ("name", &crate::fmt::shown_when(m.made)),
                ("count", &written.to_string()),
            ],
        );
        crate::say(summary.clone());
        if !with_streamerz {
            if ask(tr("obs_setup.start_ask").into(), "obs_setup.start").await {
                start_obs(engine, &m)?;
            }
            drop(report(Report {
                title: tr("obs_setup.title").into(),
                text: summary,
                groups: vec![after_steps(true)],
                yes: String::new(),
                blocked: false,
            }));
        }
    }
    if with_streamerz {
        restore_streamerz(engine, &m, &plan).await?;
    }
    Ok(())
}

/// Puts Streamerz's settings back from the snapshot, then restarts.
async fn restore_streamerz(engine: &Rc<Engine>, m: &store::Manifest, plan: &restore::Plan) -> Result<(), String> {
    let m2 = m.clone();
    let files = tokio::task::spawn_blocking(move || {
        let root = store::root();
        let secrets = store::secrets(&root, &m2)?;
        restore::streamerz_files(&root, &m2, &secrets)
    })
    .await
    .map_err(|e| e.to_string())??;
    let files = files
        .into_iter()
        .map(|(name, bytes)| {
            if name != "streamerz.json" {
                return Ok((name, bytes));
            }
            // Sealed again for this computer, as a save would.
            let mut v: Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
            if !m.kinds.is_empty() {
                let current = serde_json::to_value(&*engine.config()).map_err(|e| e.to_string())?;
                selection::remap_sounds(&mut v, m, plan);
                v = selection::merge(current, v, &m.kinds)?;
            }
            crate::secrets::seal(&mut v);
            Ok((name, serde_json::to_vec_pretty(&v).map_err(|e| e.to_string())?))
        })
        .collect::<Result<Vec<_>, String>>()?;
    crate::backup::restore_from(files, engine).map_err(|error| trf("backups.restore_failed", &[("error", &error)]))?;
    crate::say(trf("backups.restored", &[("name", &m.id)]));
    crate::update::restart_after_restore()
}

/// Starts the OBS the snapshot came from (or the one found here).
fn start_obs(engine: &Rc<Engine>, m: &store::Manifest) -> Result<(), String> {
    if obs_running(engine) {
        return Ok(());
    }
    let places = Places::here();
    let install = inventory::read(&places)
        .install
        .or_else(|| m.obs.as_ref().map(|o| o.install.clone()))
        .ok_or_else(|| tr("obs_setup.no_obs").to_owned())?;
    let cmd = crate::sandbox::on_host(restore::start_command(&install, &places));
    let mut child = tokio::process::Command::from(cmd)
        .kill_on_drop(false)
        .spawn()
        .map_err(|e| trf("obs_setup.start_failed", &[("error", &e.to_string())]))?;
    tokio::task::spawn_local(async move {
        let _ = child.wait().await;
    });
    Ok(())
}

/// `StreamerzSetupBackup` {op: list | make | delete | plan | restore | start_obs, backup?, label?, streamerz?}.
pub async fn request(engine: &Rc<Engine>, req: &Value) -> Result<Value, String> {
    // "id" is the request's own; the snapshot is "backup".
    let id = req["backup"].as_str().unwrap_or_default().to_owned();
    match req["op"].as_str().unwrap_or("list") {
        op @ ("online_list"|"upload"|"download"|"online_delete")=>online_request(engine,req,op,&id).await,
        "sizes"=>Ok(json!({"bytes":selection::sizes(engine).await?.into_iter().collect::<std::collections::BTreeMap<_,_>>()})),
        "list" => Ok(
            json!({"backups": store::list(&store::root()).iter().map(store::summary).collect::<Vec<_>>(),
            "folder": store::root()}),
        ),
        "make" => {
            let label = req["label"].as_str().unwrap_or_default().chars().take(80).collect();
            let kinds = if req.get("kinds").is_none() {
                selection::sizes(engine).await?.into_iter().map(|(k,_)|k.to_owned()).collect()
            } else {selection::requested(req,true)?};
            let m = make(engine, kinds, label).await?;
            crate::host::changed();
            Ok(json!({"made": store::summary(&m)}))
        }
        "delete" => {
            store::delete(&store::root(), &id)?;
            crate::host::changed();
            Ok(json!({"deleted": id}))
        }
        "plan" => {
            let (m, plan) = plan(id).await?;
            Ok(json!({"backup": store::summary(&m), "plan": plan_json(&plan), "obsRunning": obs_running(engine)}))
        }
        "restore" => {
            let (m, plan) = plan(id).await?;
            let mut written = 0;
            if !plan.nothing_for_obs() {
                if obs_running(engine) {
                    return Err(tr("obs_setup.close_obs_first").into());
                }
                let (m2, plan2) = (m.clone(), plan.clone());
                written = tokio::task::spawn_blocking(move || {
                    let root = store::root();
                    let secrets = store::secrets(&root, &m2)?;
                    restore::apply(&root, &m2, &plan2, &secrets)
                })
                .await
                .map_err(|e| e.to_string())??;
            }
            if req["streamerz"] == true {
                // Restarts Streamerz: this answer is the last one this instance gives.
                restore_streamerz(engine, &m, &plan).await?;
            }
            Ok(
                json!({"written": written, "plan": plan_json(&plan), "next": "Call setup_backup with op start_obs to start OBS."}),
            )
        }
        "start_obs" => {
            let m = store::list(&store::root()).into_iter().next();
            let places = Places::here();
            let install = inventory::read(&places)
                .install
                .or_else(|| m.and_then(|m| m.obs.map(|o| o.install)))
                .ok_or_else(|| tr("obs_setup.no_obs").to_owned())?;
            if obs_running(engine) {
                return Ok(json!({"started": false, "running": true}));
            }
            let cmd = crate::sandbox::on_host(restore::start_command(&install, &places));
            let mut child = tokio::process::Command::from(cmd)
                .kill_on_drop(false)
                .spawn()
                .map_err(|e| trf("obs_setup.start_failed", &[("error", &e.to_string())]))?;
            tokio::task::spawn_local(async move {
                let _ = child.wait().await;
            });
            Ok(json!({"started": true}))
        }
        other => Err(format!(
            "op: one of sizes, list, make, delete, plan, restore, start_obs, online_list, upload, download, online_delete (not {other})"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_table_has_the_setup_buttons_and_a_menu_for_each() {
        let model = page_table();
        assert_eq!(model["kind"], "obs_setup");
        assert_eq!(model["columns"][2]["priority"], 0);
        assert_eq!(model["actions"][0]["primary"], true);
        let ids: Vec<&str> = model["actions"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|a| a["id"].as_str())
            .collect();
        for id in [
            "obs.backup",
            "obs.online",
            "obs.check",
            "obs.restore",
            "obs.delete",
            "obs.open_folder",
        ] {
            assert!(ids.contains(&id), "{ids:?}");
        }
    }

    #[test]
    fn reports_show_changes_and_only_offer_actions_that_apply() {
        let mut plan = restore::Plan::default();
        assert!(preview(&plan, "OBS", true).yes.is_empty());
        plan.streamerz.push("streamerz.json".into());
        let settings = preview(&plan, "OBS", true);
        assert!(!settings.blocked);
        assert_eq!(settings.yes, tr("obs_setup.settings_only"));
        assert_eq!(change("Chat", "Chat", "same")["health"], "up");
        assert_eq!(change("Chat", "Chat", "new")["icon"], "plus");
        assert!(change("Chat", "Chat (restored)", "renamed")["detail"]
            .as_str()
            .unwrap()
            .contains("Chat (restored)"));
        assert_eq!(after_steps(true)["rows"][0]["checked"], false);
    }

    #[test]
    fn restore_requires_obs_to_close_only_when_writing_obs_files() {
        let dir = crate::obs_setup::tests::scratch("preview");
        let places = inventory::tests::fake_obs(&dir);
        let inv = inventory::read(&places);
        let tokens = Tokens::here(&places, &inv.install.as_ref().unwrap().root);
        let root = dir.join("store");
        let m = store::make(
            &root,
            &inv,
            &tokens,
            store::StreamerzPart::default(),
            store::Kind::Manual,
            "",
            1_765_620_000,
        )
        .unwrap();
        std::fs::remove_file(places.home.join("Pictures/frame.png")).unwrap();
        let plan = restore::plan(&root, &m, &inventory::read(&places), &tokens, None).unwrap();
        let blocked = preview(&plan, "OBS Studio 33", true);
        assert!(blocked.blocked);
        assert!(blocked.text.contains("OBS Studio 33"));
        assert!(blocked.text.contains(&crate::fmt::shown_when(m.made)));
        let ready = preview(&plan, "OBS Studio 33", false);
        assert!(!ready.blocked);
        assert_eq!(ready.groups[0]["rows"][0]["health"], "up");
        assert_eq!(ready.yes, tr("obs_setup.restore"));
        assert!(!places.home.join("Pictures/frame.png").exists());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn check_separates_missing_dependencies_from_unverified_ones() {
        let mut inv = inventory::Inventory::default();
        assert_eq!(check_report(&inv, None, false).text, tr("obs_setup.no_obs"));
        inv.install = Some(crate::obs_setup::Install {
            kind: "native".into(),
            root: Default::default(),
            exe: None,
        });
        inv.plugins.push(inventory::PluginNeed {
            id: "filter".into(),
            ..Default::default()
        });
        inv.collections.push(inventory::Collection {
            name: "Chat".into(),
            files: vec![inventory::FileRef {
                source: "Intro".into(),
                ..Default::default()
            }],
            fonts: vec![inventory::Font {
                face: "Absent".into(),
                ..Default::default()
            }],
            ..Default::default()
        });
        let found = check_report(&inv, None, false);
        assert_eq!(found.groups[0]["rows"][0]["health"], "attention");
        assert_eq!(found.groups[1]["rows"][0]["label"], "Chat / Intro");
        assert_eq!(found.groups[2]["rows"][0]["health"], "unset");
        let checked = check_report(&inv, Some(&[]), true);
        assert_eq!(checked.groups[2]["rows"][0]["health"], "attention");
        assert_eq!(checked.groups[3]["rows"][0]["label"], "Absent");
    }

    #[test]
    fn the_preview_names_what_changes() {
        let plan = restore::Plan {
            older_obs: Some(("33.0".into(), "30.2".into())),
            plugins_missing: vec![inventory::PluginNeed {
                id: "shader_filter".into(),
                plugin: Some("Shaderfilter".into()),
                sources: vec!["Cam".into()],
            }],
            ..Default::default()
        };
        let text = preview_text(&plan);
        assert!(
            text.contains("Shaderfilter") && text.contains("Cam") && text.contains("30.2"),
            "{text}"
        );
        assert!(!text.contains('\u{2014}') && !text.contains('\u{2013}'));
    }
}

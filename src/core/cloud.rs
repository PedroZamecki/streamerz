//! Streamerz Account operations used by the Accounts model and by MCP.

use crate::{
    cloud::{self, Preferences},
    engine::Engine,
    i18n::{tr, trf},
};
use serde_json::{json, Value};
use std::rc::Rc;

pub fn section(engine: &Engine, peek: bool) -> Value {
    model(engine, peek, false, true).remove(0)
}

pub fn workspace(engine: &Engine, peek: bool, selected: bool) -> Vec<Value> {
    model(engine, peek, true, selected)
}

fn model(engine: &Engine, peek: bool, workspace: bool, selected: bool) -> Vec<Value> {
    let status = engine.cloud.status();
    let mut buttons = Vec::new();
    let (health, text) = if let Some(account) = &status.account {
        buttons.push(button("status", "cloud.refresh", "refresh-cw"));
        buttons.push(button("backup", "cloud.back_up", "upload"));
        buttons.push(button("snapshots", "cloud.restore", "history"));
        buttons.push(button("packs", "cloud.my_packs", "download"));
        buttons.push(button("logout", "cloud.sign_out", "log-out"));
        let text = if status.session_only {
            trf("cloud.signed_in_once", &[("name", &account.display_name)])
        } else {
            account.display_name.clone()
        };
        ("up", text)
    } else if engine.cloud.has_session() || (!peek && engine.cloud.has_saved()) {
        buttons.push(button("status", "cloud.resume", "refresh-cw"));
        buttons.push(button("logout", "cloud.sign_out", "log-out"));
        ("standby", tr("cloud.saved").into())
    } else {
        buttons.push(button("login", "cloud.sign_in", "log-in"));
        ("off", tr("cloud.signed_out").into())
    };
    let mut result = Vec::new();
    let mut backups = Vec::new();
    let mut library = Vec::new();
    if workspace {
        buttons.retain(|b| match b["id"].as_str() {
            Some("cloud.backup" | "cloud.snapshots") => {
                backups.push(b.clone());
                false
            }
            Some("cloud.packs") => {
                library.push(b.clone());
                false
            }
            _ => true,
        });
        result.push(
            json!({"kind":"connection","id":"cloud.connection","title":tr("cloud.title"),"icon":"user",
            "state":{"health":health,"text":text},"buttons":buttons}),
        );
        if !selected {
            return result;
        }
    }
    let mut rows = if workspace {
        Vec::new()
    } else {
        vec![json!({
            "status": {"health": health, "text": text},
            "control": {"type": "buttons", "buttons": buttons},
        })]
    };
    if let Some(backup) = &status.last_backup_at {
        rows.push(json!({"label": tr("cloud.last_backup"), "value": crate::fmt::shown_iso(backup, true)}));
    }
    if let Some(snapshots) = &status.snapshots {
        if snapshots.is_empty() {
            rows.push(json!({"about": tr("cloud.no_snapshots")}));
        }
        for snapshot in snapshots {
            let shown = crate::fmt::shown_iso(&snapshot.created_at, true);
            rows.push(json!({
                "label": snapshot.label, "value": shown,
                "control": {"type": "buttons", "buttons": [button(&format!("restore:{}", snapshot.id), "cloud.restore", "history")]},
            }));
        }
    }
    if workspace {
        if !backups.is_empty() {
            rows.insert(0, json!({"control":{"type":"buttons","buttons":backups}}))
        }
        result.push(json!({"id":"cloud.backups","title":tr("nav.page.backups"),"rows":rows}));
        rows.clear();
        if !library.is_empty() {
            rows.push(json!({"control":{"type":"buttons","buttons":library}}))
        }
        rows.push(json!({"control":{"type":"buttons","buttons":[button("free_packs","cloud.free_packs","download")]}}));
    }
    if let Some(packs) = &status.packs {
        if packs.is_empty() {
            rows.push(json!({"about": tr("cloud.no_packs")}));
        }
        for pack in packs {
            rows.push(json!({
                "label": pack.title, "value": pack.version,
                "control": {"type": "buttons", "buttons": [button(&format!("install:{}", pack.id), "cloud.install", "download")]},
            }));
        }
    }
    result.push(if workspace {
        json!({"id":"cloud.packs","title":tr("cloud.packs"),"rows":rows})
    } else {
        json!({"title": tr("cloud.title"), "icon": "user", "card": true, "rows": rows})
    });
    result
}

fn button(id: &str, key: &'static str, icon: &str) -> Value {
    json!({"id": format!("cloud.{id}"), "label": tr(key), "icon": icon})
}

pub fn act(engine: &Rc<Engine>, action: &str) -> Result<Value, String> {
    let allowed = match action {
        "login" | "logout" | "status" | "backup" | "snapshots" | "packs" | "choose_backup" | "choose_pack" => true,
        "folder_backup" | "folder_restore" | "folder_change" | "free_packs" => true,
        other => other
            .split_once(':')
            .is_some_and(|(name, id)| matches!(name, "restore" | "install") && cloud::valid_id(id)),
    };
    if !allowed {
        return Err(tr("cloud.failed").into());
    }
    let engine = engine.clone();
    let action = action.to_owned();
    super::prompts::spawn(async move {
        let Ok(_operation) = engine.cloud.operation.try_lock() else {
            super::prompts::notice(tr("cloud.title").into(), tr("cloud.busy").into());
            return;
        };
        if let Err(error) = run(&engine, &action).await {
            super::prompts::notice(tr("cloud.title").into(), error);
        }
        crate::host::prompts_changed();
        crate::host::changed();
    });
    Ok(json!({"accepted": true}))
}

/// A saved Streamerz account signs back in at start (one refresh, no keyring prompt).
pub fn resume_at_start(engine: &Rc<Engine>) {
    if !engine.cloud.has_saved() {
        return;
    }
    let engine = engine.clone();
    tokio::task::spawn_local(async move {
        let mut tries = 0;
        loop {
            {
                let Ok(_operation) = engine.cloud.operation.try_lock() else {
                    return;
                };
                match engine.cloud.resume().await {
                    Ok(()) => return crate::host::changed(),
                    // Started before the network was up: the account comes back when it is.
                    Err(cloud::Error::Network) => {}
                    Err(_) => return,
                }
            }
            tokio::time::sleep(crate::http::reconnect_delay(&mut tries, 300)).await;
        }
    });
}

async fn run(engine: &Rc<Engine>, what: &str) -> Result<(), String> {
    let result = match what {
        "login" => login(engine).await,
        "status" => engine.cloud.account().await,
        "logout" => {
            let result = engine.cloud.sign_out().await;
            if matches!(result, Err(cloud::Error::Network | cloud::Error::Api(..))) {
                return Err(tr("cloud.sign_out_remote").into());
            }
            result
        }
        "backup" => return upload(engine).await,
        "choose_backup" => return choose_backup(engine).await,
        "choose_pack" => return choose_pack(engine).await,
        "folder_backup" => return folder_backup(engine).await,
        "free_packs" => return choose_free_pack(engine).await,
        "folder_restore" => return folder_restore(engine).await,
        "folder_change" => return pick_folder(engine, true).await.map(drop),
        "snapshots" => {
            let result = engine.cloud.backups().await;
            if result.is_ok() {
                engine.cloud.hide_packs();
            }
            result
        }
        "packs" => {
            let result = engine.cloud.packs().await;
            if result.is_ok() {
                engine.cloud.hide_backups();
            }
            result
        }
        "restore" | "install" => return Err(tr("cloud.failed").into()),
        action => {
            let (operation, id) = action.split_once(':').ok_or_else(|| tr("cloud.failed").to_owned())?;
            return match operation {
                "restore" => restore(engine, id).await,
                "install" => install(engine, id).await,
                _ => Err(tr("cloud.failed").into()),
            };
        }
    };
    result.map_err(|error| error.message().into())
}

async fn choose(
    title: &'static str,
    empty: &'static str,
    items: impl IntoIterator<Item = (String, String)>,
) -> Option<String> {
    let options: Vec<_> = items
        .into_iter()
        .map(|(id, label)| super::prompts::Choice { id, label })
        .collect();
    if options.is_empty() {
        super::prompts::notice(tr(title).into(), tr(empty).into());
        return None;
    }
    let answer = super::prompts::choice(tr(title).into(), options);
    crate::host::prompts_changed();
    answer.await.unwrap_or(None)
}

async fn choose_backup(engine: &Rc<Engine>) -> Result<(), String> {
    engine
        .cloud
        .backups()
        .await
        .map_err(|error| error.message().to_owned())?;
    let items: Vec<_> = engine
        .cloud
        .status()
        .snapshots
        .iter()
        .flatten()
        .map(|snapshot| {
            (
                snapshot.id.clone(),
                format!(
                    "{} · {}",
                    snapshot.label,
                    crate::fmt::shown_iso(&snapshot.created_at, true)
                ),
            )
        })
        .collect();
    if let Some(id) = choose("cloud.restore", "cloud.no_snapshots", items).await {
        restore(engine, &id).await?;
    }
    Ok(())
}

async fn choose_pack(engine: &Rc<Engine>) -> Result<(), String> {
    engine.cloud.packs().await.map_err(|error| error.message().to_owned())?;
    let items: Vec<_> = engine
        .cloud
        .status()
        .packs
        .iter()
        .flatten()
        .map(|pack| (pack.id.clone(), format!("{} · {}", pack.title, pack.version)))
        .collect();
    if let Some(id) = choose("cloud.my_packs", "cloud.no_packs", items).await {
        install(engine, &id).await?;
    }
    Ok(())
}

pub(super) async fn login(engine: &Engine) -> Result<(), cloud::Error> {
    if engine.cloud.has_session() || engine.cloud.has_saved() {
        return engine.cloud.account().await;
    }
    let name = engine.config().instance_name.clone();
    let pairing = engine.cloud.pair(&name).await?;
    crate::oauth::open_browser(&pairing.authorization_url);
    let url = pairing.authorization_url.clone();
    let phrase = pairing.verification_phrase.clone();
    let wait = tokio::task::spawn_local(pairing.wait());
    super::prompts::wait_with(
        tr("cloud.sign_in").into(),
        trf("cloud.approve_browser", &[("phrase", &phrase)]),
        wait.abort_handle(),
        Some(url),
        Some(phrase),
    );
    match wait.await {
        Ok(result) => engine.cloud.finish_pair(result?).await,
        Err(error) if error.is_cancelled() => Ok(()),
        Err(_) => Err(cloud::Error::Protocol),
    }
}

fn description(prefs: &Preferences) -> String {
    let theme = match prefs.theme {
        crate::host::Theme::System => tr("cloud.system"),
        crate::host::Theme::Dark => tr("settings.theme.dark"),
        crate::host::Theme::Light => tr("settings.theme.light"),
    };
    let language = crate::i18n::all()
        .find(|(code, _)| *code == prefs.locale)
        .map_or(tr("cloud.system"), |(_, name)| name);
    let animations = if prefs.animations {
        tr("cloud.on")
    } else {
        tr("cloud.off")
    };
    format!(
        "{} · {theme}\n{} · {language}\n{} · {animations}",
        tr("settings.theme"),
        tr("settings.language"),
        tr("settings.animations")
    )
}

async fn confirm(key: &'static str, action: &'static str, detail: &str) -> bool {
    let answer = super::prompts::confirm(format!("{}\n\n{detail}", tr(key)), tr("cloud.cancel"), tr(action));
    crate::host::prompts_changed();
    answer.await.unwrap_or(false)
}

async fn upload(engine: &Rc<Engine>) -> Result<(), String> {
    let snapshot = Preferences::from_config(&engine.config());
    if !confirm("cloud.confirm_backup", "cloud.back_up", &description(&snapshot)).await {
        return Ok(());
    }
    engine
        .cloud
        .upload(&snapshot, tr("cloud.backup_label"))
        .await
        .map_err(|error| error.message().to_owned())?;
    engine
        .cloud
        .backups()
        .await
        .map_err(|error| error.message().to_owned())?;
    engine.cloud.hide_packs();
    super::prompts::notice(tr("cloud.title").into(), tr("cloud.backup_saved").into());
    Ok(())
}

async fn restore(engine: &Rc<Engine>, id: &str) -> Result<(), String> {
    let snapshot = engine
        .cloud
        .snapshot(id)
        .await
        .map_err(|error| error.message().to_owned())?;
    apply_snapshot(engine, snapshot).await
}

/// Asks, saves a local safety backup, then applies the preferences (cloud and folder backups alike).
async fn apply_snapshot(engine: &Rc<Engine>, snapshot: Preferences) -> Result<(), String> {
    if !confirm("cloud.confirm_restore", "cloud.restore", &description(&snapshot)).await {
        return Ok(());
    }
    crate::backup::flush_current(engine).map_err(|_| tr("cloud.local_backup_failed"))?;
    crate::backup::make(crate::backup::Kind::Restore, crate::brand::VERSION, "")
        .map_err(|_| tr("cloud.local_backup_failed"))?;
    engine.change(|config| snapshot.apply(config));
    crate::i18n::set(&engine.config().locale);
    crate::host::system_dark(crate::host::system_is_dark());
    super::prompts::notice(tr("cloud.title").into(), tr("cloud.backup_restored").into());
    Ok(())
}

/// The backup folder, asking for one when none is set (or when `change` is asked).
async fn pick_folder(engine: &Rc<Engine>, change: bool) -> Result<Option<std::path::PathBuf>, String> {
    let current = engine.config().backup_folder.clone();
    if !change && !current.is_empty() {
        return Ok(Some(current.into()));
    }
    let suggested = if current.is_empty() {
        suggested_folder()
    } else {
        current
    };
    let answer = super::prompts::input(
        tr("backups.folder_title").into(),
        tr("backups.folder_prompt").into(),
        suggested,
    );
    crate::host::prompts_changed();
    let Some(folder) = answer.await.ok().flatten() else {
        return Ok(None);
    };
    let folder = folder.trim().to_owned();
    if folder.is_empty() || !std::path::Path::new(&folder).is_dir() {
        return Err(tr("backups.folder_missing").into());
    }
    engine.change(|config| config.backup_folder = folder.clone());
    Ok(Some(folder.into()))
}

/// A synced folder when one of the common ones exists, else the home folder.
fn suggested_folder() -> String {
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(std::path::PathBuf::from)
        .unwrap_or_default();
    ["Dropbox", "OneDrive", "Google Drive", "Sync"]
        .iter()
        .map(|name| home.join(name))
        .find(|dir| dir.is_dir())
        .unwrap_or(home)
        .display()
        .to_string()
}

async fn folder_backup(engine: &Rc<Engine>) -> Result<(), String> {
    let Some(dir) = pick_folder(engine, false).await? else {
        return Ok(());
    };
    let snapshot = Preferences::from_config(&engine.config());
    let question = trf("backups.folder_confirm", &[("folder", &dir.display().to_string())]);
    let answer = super::prompts::confirm(
        format!("{question}\n\n{}", description(&snapshot)),
        tr("cloud.cancel"),
        tr("backups.folder_backup"),
    );
    crate::host::prompts_changed();
    if !answer.await.unwrap_or(false) {
        return Ok(());
    }
    let made = crate::fmt::now_secs() as i64;
    cloud::folder::write(&dir, &snapshot, made)
        .map_err(|error| trf("backups.folder_failed", &[("error", &error.to_string())]))?;
    super::prompts::notice(tr("backups.folder_title").into(), tr("backups.folder_saved").into());
    Ok(())
}

async fn folder_restore(engine: &Rc<Engine>) -> Result<(), String> {
    let Some(dir) = pick_folder(engine, false).await? else {
        return Ok(());
    };
    let found = cloud::folder::list(&dir);
    let items: Vec<_> = found
        .iter()
        .enumerate()
        .map(|(n, entry)| (n.to_string(), crate::fmt::shown_when(entry.made)))
        .collect();
    let Some(picked) = choose("backups.folder_restore", "backups.folder_empty", items).await else {
        return Ok(());
    };
    let entry = picked
        .parse::<usize>()
        .ok()
        .and_then(|n| found.get(n))
        .ok_or_else(|| tr("backups.folder_unreadable").to_owned())?;
    let snapshot = cloud::folder::read(&entry.path).map_err(|_| tr("backups.folder_unreadable").to_owned())?;
    apply_snapshot(engine, snapshot).await
}

async fn install(engine: &Rc<Engine>, id: &str) -> Result<(), String> {
    let package = engine
        .cloud
        .pack(id)
        .await
        .map_err(|error| error.message().to_owned())?;
    install_package(engine, package).await
}

/// Free packs come from signed static files on the site: no account and no API call.
async fn choose_free_pack(engine: &Rc<Engine>) -> Result<(), String> {
    let packs = cloud::free_packs().await.map_err(|error| error.message().to_owned())?;
    let items: Vec<_> = packs
        .iter()
        .enumerate()
        .map(|(n, pack)| {
            let label = if pack.description.is_empty() {
                pack.name.clone()
            } else {
                format!("{} · {}", pack.name, pack.description)
            };
            (n.to_string(), label)
        })
        .collect();
    let Some(picked) = choose("cloud.free_packs", "cloud.no_free_packs", items).await else {
        return Ok(());
    };
    let pack = picked
        .parse::<usize>()
        .ok()
        .and_then(|n| packs.get(n))
        .ok_or_else(|| tr("cloud.failed").to_owned())?;
    let package = cloud::free_pack(pack)
        .await
        .map_err(|error| error.message().to_owned())?;
    install_package(engine, package).await
}

async fn install_package(engine: &Rc<Engine>, package: crate::package::Package) -> Result<(), String> {
    let detail = format!("{}\n{}", package.name, tr("cloud.pack_permissions"));
    if !confirm("cloud.confirm_install", "cloud.install", &detail).await {
        return Ok(());
    }
    let target = crate::package::target(&engine.config(), &package);
    if crate::groups::exists(&engine.config(), &target)
        && crate::groups::meta(&engine.config(), &target).template.id != package.meta.template.id
    {
        return Err(tr("cloud.pack_name_taken").into());
    }
    let mut result = Err(tr("cloud.failed").to_owned());
    engine.change(|config| result = crate::package::install_as(config, &package, &target));
    result?;
    super::prompts::notice(
        tr("cloud.title").into(),
        trf("cloud.pack_installed", &[("name", &target)]),
    );
    Ok(())
}

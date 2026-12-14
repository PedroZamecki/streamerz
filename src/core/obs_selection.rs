//! Category ownership is shared by estimates, saving, and merging a partial restore.
use super::*;
use std::path::PathBuf;

const KINDS: [&str; 8] = [
    "scenes",
    "profiles",
    "media",
    "settings",
    "actions",
    "community",
    "overlays",
    "sounds",
];

pub(super) fn validate(kinds: &[String], media: bool) -> Result<(), String> {
    if kinds.is_empty()
        || kinds
            .iter()
            .enumerate()
            .any(|(i, k)| !KINDS.contains(&k.as_str()) || kinds[..i].contains(k))
    {
        return Err(tr("obs_setup.choose_categories").into());
    }
    if !media && kinds.iter().any(|k| matches!(k.as_str(), "media" | "sounds")) {
        return Err(tr("obs_setup.media_not_in_plan").into());
    }
    Ok(())
}

pub(super) fn requested(req: &Value, media: bool) -> Result<Vec<String>, String> {
    let kinds: Vec<String> = match req.get("kinds") {
        Some(v) => serde_json::from_value(v.clone()).map_err(|e| e.to_string())?,
        None => KINDS
            .iter()
            .filter(|k| media || !matches!(**k, "media" | "sounds"))
            .map(|k| k.to_string())
            .collect(),
    };
    validate(&kinds, media)?;
    Ok(kinds)
}

fn category(key: &str) -> &'static str {
    match key {
        "actions"
        | "commands"
        | "timers"
        | "action_groups"
        | "action_group_icons"
        | "action_group_variables"
        | "globals"
        | "global_writes"
        | "counters"
        | "builtins"
        | "file_watchers"
        | "file_tails"
        | "template_off" => "actions",
        "user_globals" | "groups" | "quotes" | "rewards" | "moderation_links" | "youtube_moderation_bans" => {
            "community"
        }
        "overlay_controls" => "overlays",
        "sounds" | "voices" => "sounds",
        _ => "settings",
    }
}

fn group_category(meta: &Value) -> &'static str {
    if meta["files"].as_array().is_some_and(|files| {
        files
            .iter()
            .any(|f| f["name"].as_str().is_some_and(crate::groups::is_page))
    }) {
        "overlays"
    } else {
        "actions"
    }
}

pub(super) fn config(c: &crate::Config, kinds: &[String]) -> Result<(Value, Vec<PathBuf>), String> {
    let has = |k: &str| kinds.iter().any(|v| v == k);
    let mut settings = serde_json::to_value(c).map_err(|e| e.to_string())?;
    let obj = settings.as_object_mut().unwrap();
    obj.retain(|k, _| has(category(k)) || (k == "action_groups" && has("overlays")));
    if let Some(groups) = obj.get_mut("action_groups").and_then(Value::as_object_mut) {
        groups.retain(|_, v| has(group_category(v)));
        for (name, meta) in groups {
            let full = crate::groups::meta_with_files(c, name);
            if full.files.iter().any(|f| f.size > 0 && f.content.is_empty()) {
                return Err(format!("Missing file in {name}"));
            }
            *meta = serde_json::to_value(full).map_err(|e| e.to_string())?;
        }
    }
    let assets = if has("sounds") { sound_files(c) } else { vec![] };
    Ok((settings, assets))
}

fn sound_files(c: &crate::Config) -> Vec<PathBuf> {
    let mut paths: Vec<_> = super::super::sounds::library(c)
        .into_iter()
        .map(|known| known.path)
        .chain(c.sounds.board.iter().map(|pad| crate::sound::resolve(&pad.file)))
        .filter(|path| path.is_file())
        .collect();
    paths.sort_unstable();
    paths.dedup();
    paths
}

/// Absolute sound paths can change with the home directory or a file conflict.
pub(super) fn remap_sounds(saved: &mut Value, m: &store::Manifest, plan: &restore::Plan) {
    if !m.kinds.iter().any(|k| k == "sounds") {
        return;
    }
    let here = Tokens::here(&Places::here(), &plan.obs_root);
    let update = |value: &mut Value| {
        let Some(path) = value.as_str() else { return };
        let token = m.tokens.tokenize(path);
        if !m.files.iter().any(|f| f.role == "asset" && f.path == token) {
            return;
        }
        let dest = plan
            .moved
            .iter()
            .find(|v| v.was == token)
            .map(|v| v.to.clone())
            .or_else(|| here.resolve(&token));
        if let Some(dest) = dest {
            *value = dest.to_string_lossy().into_owned().into();
        }
    };
    if let Some(pads) = saved
        .get_mut("sounds")
        .and_then(|v| v.get_mut("board"))
        .and_then(Value::as_array_mut)
    {
        for pad in pads {
            if let Some(file) = pad.get_mut("file") {
                update(file)
            }
        }
    }
    fn visit(v: &mut Value, update: &dyn Fn(&mut Value)) {
        match v {
            Value::Array(a) => a.iter_mut().for_each(|v| visit(v, update)),
            Value::Object(o) => {
                if let Some(file) = o.get_mut("soundFile") {
                    update(file)
                }
                o.values_mut().for_each(|v| visit(v, update));
            }
            _ => (),
        }
    }
    if let Some(actions) = saved.get_mut("actions") {
        visit(actions, &update)
    }
}

pub(super) fn merge(mut current: Value, mut saved: Value, kinds: &[String]) -> Result<Value, String> {
    validate(kinds, true)?;
    let has = |k: &str| kinds.iter().any(|v| v == k);
    let obj = current.as_object_mut().ok_or("invalid settings")?;
    let backup = saved.as_object_mut().ok_or("invalid settings")?;
    if has("actions") || has("overlays") {
        let groups = obj
            .entry("action_groups")
            .or_insert_with(|| json!({}))
            .as_object_mut()
            .ok_or("invalid groups")?;
        groups.retain(|_, v| !has(group_category(v)));
        if let Some(Value::Object(more)) = backup.remove("action_groups") {
            for (name, meta) in more {
                if has(group_category(&meta)) && !groups.contains_key(&name) {
                    groups.insert(name, meta);
                }
            }
        }
    }
    obj.retain(|k, _| k == "action_groups" || !has(category(k)));
    obj.extend(
        std::mem::take(backup)
            .into_iter()
            .filter(|(k, _)| k != "action_groups" && has(category(k))),
    );
    serde_json::from_value::<crate::Config>(current.clone()).map_err(|e| e.to_string())?;
    Ok(current)
}

pub(super) async fn sizes(engine: &Rc<Engine>) -> Result<Vec<(&'static str, u64)>, String> {
    let mut sizes = KINDS.map(|k| (k, 0u64));
    let mut add = |kind: &str, n: u64| sizes.iter_mut().find(|(k, _)| *k == kind).unwrap().1 += n;
    let settings = serde_json::to_value(&*engine.config()).map_err(|e| e.to_string())?;
    for (k, v) in settings.as_object().unwrap() {
        if k == "action_groups" {
            for meta in v.as_object().into_iter().flat_map(|o| o.values()) {
                let bytes: u64 = meta["files"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|f| f["size"].as_u64())
                    .sum();
                add(group_category(meta), bytes + meta.to_string().len() as u64);
            }
        } else {
            add(category(k), v.to_string().len() as u64);
        }
    }
    let sounds = sound_files(&engine.config());
    tokio::task::spawn_blocking(move || {
        let (_, inv, _) = here();
        let len = |p: &PathBuf| p.metadata().map_or(0, |m| m.len());
        sizes[0].1 = inv.collections.iter().map(|c| len(&c.file)).sum();
        sizes[1].1 = inv
            .profiles
            .iter()
            .flat_map(|p| &p.files)
            .chain(&inv.plugin_files)
            .map(len)
            .sum();
        let mut seen = std::collections::HashSet::new();
        sizes[2].1 = inv
            .collections
            .iter()
            .flat_map(|c| &c.files)
            .filter(|f| seen.insert(&f.path))
            .map(|f| f.size)
            .sum();
        sizes[5].1 += len(&crate::config_path().with_file_name("community.json"));
        sizes[7].1 += sounds.iter().map(len).sum::<u64>();
        Ok(sizes
            .into_iter()
            .filter(|(k, _)| inv.install.is_some() || !matches!(*k, "scenes" | "profiles" | "media"))
            .collect())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn partial_restore_keeps_other_settings_and_overlay_files() {
        let mut c = crate::Config {
            locale: "en_US".into(),
            ..Default::default()
        };
        c.globals.insert("counter".into(), json!(3));
        let kinds = vec!["actions".to_owned()];
        let (snapshot, assets) = config(&c, &kinds).unwrap();
        assert!(assets.is_empty());
        assert!(snapshot.get("locale").is_none());
        assert!(snapshot.get("twitch").is_none());
        c.locale = "pt_BR".into();
        c.globals.clear();
        c.action_groups
            .insert("Clock".into(), json!({"files":[{"name":"clock.html"}]}));
        let restored = merge(serde_json::to_value(c).unwrap(), snapshot, &kinds).unwrap();
        assert_eq!(restored["locale"], "pt_BR");
        assert_eq!(restored["globals"]["counter"], 3);
        assert!(restored["action_groups"]["Clock"].is_object());
    }
    #[test]
    fn free_defaults_and_invalid_selections() {
        assert!(!requested(&json!({}), false).unwrap().contains(&"media".into()));
        for kinds in [
            json!([]),
            json!(["scenes", "scenes"]),
            json!(["unknown"]),
            json!(["sounds"]),
            json!(["media"]),
        ] {
            assert!(requested(&json!({"kinds":kinds}), false).is_err());
        }
    }
}

//! Persistent metadata cache, independent of image decoding and the frontend.

use std::path::{Path, PathBuf};

fn dir() -> PathBuf {
    crate::config_path().with_file_name("cache")
}

fn entry_path(base: &Path, name: &str) -> Option<PathBuf> {
    if name.is_empty() || name == "." || name == ".." || name.contains(['/', '\\', '\0']) || name.contains("..") {
        return None;
    }
    Some(base.join(format!("{name}.json")))
}

fn read_in(base: &Path, name: &str) -> Option<(u64, serde_json::Value)> {
    let file = entry_path(base, name)?;
    let age = file
        .metadata()
        .ok()?
        .modified()
        .ok()?
        .elapsed()
        .map_or(0, |d| d.as_secs());
    Some((age, serde_json::from_slice(&std::fs::read(file).ok()?).ok()?))
}

fn forget_in(base: &Path, name: &str) {
    if let Some(file) = entry_path(base, name) {
        let _ = std::fs::remove_file(file);
    }
}

fn save_in(base: &Path, name: &str, v: &serde_json::Value) {
    let Some(file) = entry_path(base, name) else {
        return;
    };
    let _ = crate::fileio::write_json(&file, v);
}

/// Remove stale cache JSON files starting with `all_prefix`: any file whose stem does not start
/// with `keep_prefix` is deleted immediately (e.g. legacy versions), and only the `keep_newest`
/// most recently modified files starting with `keep_prefix` are kept.
fn prune_prefix_in(base: &Path, all_prefix: &str, keep_prefix: &str, keep_newest: usize) {
    let Ok(entries) = std::fs::read_dir(base) else {
        return;
    };
    let mut kept = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        if !stem.starts_with(all_prefix) {
            continue;
        }
        if !stem.starts_with(keep_prefix) {
            let _ = std::fs::remove_file(&path);
            continue;
        }
        let modified = entry
            .metadata()
            .ok()
            .and_then(|m| m.modified().ok())
            .unwrap_or(std::time::UNIX_EPOCH);
        kept.push((modified, path));
    }
    if kept.len() > keep_newest {
        kept.sort_unstable_by_key(|a| std::cmp::Reverse(a.0));
        for (_, path) in kept.into_iter().skip(keep_newest) {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// What was saved as `name` in the cache (emote lists, picture URLs...), and how many seconds ago.
pub fn saved(name: &str) -> Option<(u64, serde_json::Value)> {
    read_in(&dir(), name)
}

/// Remove what was saved as `name`.
pub fn forget_saved(name: &str) {
    forget_in(&dir(), name);
}

/// Save `v` as `name` in the cache (whole or nothing).
pub fn save(name: &str, v: &serde_json::Value) {
    let Ok(_guard) = crate::dev_write_guard() else {
        return;
    };
    save_in(&dir(), name, v);
}

/// Remove legacy and excess cache files for a family (such as `emote-catalog-`).
pub fn prune_prefix(all_prefix: &str, keep_prefix: &str, keep_newest: usize) {
    let Ok(_guard) = crate::dev_write_guard() else {
        return;
    };
    prune_prefix_in(&dir(), all_prefix, keep_prefix, keep_newest);
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn saves_reads_forgets_and_rejects_unsafe_names() {
        let base = std::env::temp_dir().join(format!("streamerz-cache-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        save_in(&base, "emotes", &json!({"list": ["Kappa"]}));
        let (age, val) = read_in(&base, "emotes").unwrap();
        assert!(age < 60);
        assert_eq!(val["list"][0], "Kappa");

        // Corrupt JSON yields None instead of panicking.
        std::fs::write(base.join("broken.json"), b"{bad").unwrap();
        assert!(read_in(&base, "broken").is_none());

        // Path traversal names are ignored.
        save_in(&base, "../escape", &json!(1));
        save_in(&base, "a/b", &json!(1));
        save_in(&base, "", &json!(1));
        assert!(read_in(&base, "../escape").is_none());
        assert!(!base.parent().unwrap().join("escape.json").exists());

        forget_in(&base, "emotes");
        assert!(read_in(&base, "emotes").is_none());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn prune_prefix_removes_legacy_and_excess_files() {
        let base = std::env::temp_dir().join(format!("streamerz-cache-prune-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        save_in(&base, "avatars", &json!({"ok": true}));
        save_in(&base, "emote-catalog-legacy", &json!({"v": 1}));
        for (name, age) in [
            ("emote-catalog-v2-old", 300),
            ("emote-catalog-v2-mid", 200),
            ("emote-catalog-v2-new", 100),
        ] {
            save_in(&base, name, &json!({"v": 2}));
            let path = base.join(format!("{name}.json"));
            let time = std::time::SystemTime::now() - std::time::Duration::from_secs(age);
            std::fs::File::options()
                .write(true)
                .open(&path)
                .unwrap()
                .set_modified(time)
                .unwrap();
        }
        prune_prefix_in(&base, "emote-catalog-", "emote-catalog-v2-", 2);
        assert!(base.join("avatars.json").exists(), "unrelated cache stays");
        assert!(!base.join("emote-catalog-legacy.json").exists(), "legacy removed");
        assert!(!base.join("emote-catalog-v2-old.json").exists(), "oldest v2 pruned");
        assert!(base.join("emote-catalog-v2-mid.json").exists());
        assert!(base.join("emote-catalog-v2-new.json").exists());
        let _ = std::fs::remove_dir_all(&base);
    }
}

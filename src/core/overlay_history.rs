//! Inline code editor drafts, compare-and-swap saves, and bounded per-overlay undo history
//! (at most 10 checkpoints per overlay within a 4 MiB shared memory budget).

use crate::engine::Engine;
use crate::groups;
use crate::i18n::tr;
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, VecDeque};
use std::rc::Rc;

/// Maximum checkpoints retained per overlay.
pub const MAX_CHECKPOINTS_PER_OVERLAY: usize = 10;
/// Shared memory cap across all overlays' undo histories (4 MiB).
pub const MAX_TOTAL_HISTORY_BYTES: usize = 4 * 1024 * 1024;
/// Maximum single text file size accepted by the inline code editor (512 KiB).
const MAX_CODE_FILE_BYTES: usize = 512 * 1024;

/// Eligible editable text code extensions (binary assets stay on the Media tab).
const CODE_EXTENSIONS: &[&str] = &["html", "htm", "css", "js", "mjs", "json", "svg", "ts", "txt"];

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileSnapshot {
    pub file: String,
    pub before: Option<String>,
    pub after: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Checkpoint {
    pub id: String,
    pub group: String,
    pub actor: String,
    pub at: String,
    pub summary: String,
    pub files: Vec<FileSnapshot>,
    pub bytes: usize,
}

#[derive(Clone, Debug)]
struct CodeDraft {
    text: String,
    base_rev: String,
}

thread_local! {
    /// Unsaved code drafts keyed by `(group, file)`.
    static CODE_DRAFTS: std::cell::RefCell<BTreeMap<(String, String), CodeDraft>> = const { std::cell::RefCell::new(BTreeMap::new()) };
    /// Bounded per-overlay checkpoints, oldest at front, newest at back.
    static HISTORY: std::cell::RefCell<BTreeMap<String, VecDeque<Checkpoint>>> = const { std::cell::RefCell::new(BTreeMap::new()) };
    /// Bounded per-overlay redo stack (populated when restoring a prior checkpoint).
    static REDO_HISTORY: std::cell::RefCell<BTreeMap<String, VecDeque<Checkpoint>>> = const { std::cell::RefCell::new(BTreeMap::new()) };
    static NEXT_CHANGE: std::cell::Cell<u64> = const { std::cell::Cell::new(1) };
}

/// Returns unsaved code drafts for `group` as `file -> text` (used by Duplicate overlay).
pub fn draft_texts(group: &str) -> BTreeMap<String, String> {
    CODE_DRAFTS.with_borrow(|drafts| {
        drafts
            .iter()
            .filter(|((g, _), _)| g == group)
            .map(|((_, f), d)| (f.clone(), d.text.clone()))
            .collect()
    })
}

fn next_change_id() -> String {
    let n = NEXT_CHANGE.get();
    NEXT_CHANGE.set(n + 1);
    format!("chg-{n}")
}

/// Validates that `name` is a safe relative overlay file path (rejecting absolute paths, `..`
/// traversal, backslashes, null bytes and symlink escapes).
pub fn validate_relative_file(config: &crate::Config, group: &str, name: &str) -> Result<String, String> {
    let meta = groups::meta(config, group);
    validate_relative_file_with_meta(&meta, name)
}

fn validate_relative_file_with_meta(meta: &groups::Meta, name: &str) -> Result<String, String> {
    let clean = name.trim();
    if clean.is_empty()
        || clean.starts_with('/')
        || clean.starts_with('\\')
        || clean.contains('\0')
        || clean.contains('\\')
        || clean.contains(':')
    {
        return Err(tr("overlays.code.invalid_path").into());
    }
    let parts: Vec<&str> = clean.split('/').collect();
    if parts.len() > 8 || parts.iter().any(|p| p.is_empty() || *p == "." || *p == "..") {
        return Err(tr("overlays.code.invalid_path").into());
    }
    // Check symlink escape if the folder already exists on disk.
    if groups::valid_file_name(&meta.store) {
        let folder = groups::root().join(&meta.store);
        if let Ok(canon_root) = folder.canonicalize() {
            let candidate = folder.join(clean);
            if candidate.exists() {
                if let Ok(canon_file) = candidate.canonicalize() {
                    if !canon_file.starts_with(&canon_root) {
                        return Err(tr("overlays.code.invalid_path").into());
                    }
                }
            }
        }
    }
    Ok(clean.to_owned())
}

fn read_file_with_meta(meta: &groups::Meta, name: &str) -> Option<Vec<u8>> {
    if !groups::valid_file_path(name) {
        return None;
    }
    let Some(f) = meta.files.iter().find(|f| f.name == name) else {
        if !groups::valid_file_name(&meta.store) {
            return None;
        }
        let path = groups::root().join(&meta.store).join(name);
        return path.is_file().then(|| std::fs::read(path).ok()).flatten();
    };
    if !f.content.is_empty() {
        return base64::engine::general_purpose::STANDARD.decode(&f.content).ok();
    }
    if !groups::valid_file_name(&meta.store) {
        return Some(Vec::new());
    }
    std::fs::read(groups::root().join(&meta.store).join(name)).ok()
}

/// Whether a file name is an editable code file for the Code tab.
pub fn is_code_file(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    if lower == crate::overlays::TYPES_FILE {
        return false;
    }
    lower
        .rsplit_once('.')
        .is_some_and(|(_, ext)| CODE_EXTENSIONS.contains(&ext))
}

/// Computes a stable short revision digest over an overlay's current code files on disk,
/// optionally capturing the UTF-8 text of one file during the same pass.
fn overlay_rev_with_meta(meta: &groups::Meta, capture: Option<&str>) -> (String, Option<String>) {
    let mut hasher = Sha256::new();
    let mut names: Vec<&str> = meta
        .files
        .iter()
        .map(|f| f.name.as_str())
        .filter(|n| is_code_file(n))
        .collect();
    names.sort_unstable();
    let mut captured = None;
    for name in names {
        hasher.update(name.as_bytes());
        hasher.update([0]);
        if let Some(bytes) = read_file_with_meta(meta, name) {
            hasher.update(&bytes);
            if capture == Some(name) {
                captured = String::from_utf8(bytes).ok();
            }
        }
        hasher.update([0xff]);
    }
    let digest = hasher.finalize();
    let rev = format!(
        "{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        digest[0], digest[1], digest[2], digest[3], digest[4], digest[5], digest[6], digest[7]
    );
    (rev, captured)
}

/// Computes a stable short revision digest over an overlay's current code files on disk.
pub fn overlay_rev(config: &crate::Config, group: &str) -> String {
    let meta = groups::meta(config, group);
    overlay_rev_with_meta(&meta, None).0
}

/// Lists editable code files of `group` with their current text (draft if edited, else saved).
pub fn code_model(config: &crate::Config, group: &str, selected_file: Option<&str>) -> Value {
    let meta = groups::meta(config, group);
    code_model_with(config, group, &meta, selected_file)
}

pub(crate) fn code_model_with(
    _config: &crate::Config,
    group: &str,
    meta: &groups::Meta,
    selected_file: Option<&str>,
) -> Value {
    let protected = meta.template.locked || crate::package::is_marketplace(meta);
    let mut files: Vec<String> = meta
        .files
        .iter()
        .map(|f| f.name.clone())
        .filter(|n| is_code_file(n))
        .collect();
    files.sort_by(|a, b| {
        let rank = |n: &str| match n {
            "index.html" => 0,
            "style.css" => 1,
            "overlay.js" => 2,
            _ => 3,
        };
        rank(a).cmp(&rank(b)).then_with(|| a.cmp(b))
    });
    let active = selected_file
        .filter(|f| files.iter().any(|item| item == f))
        .map(str::to_owned)
        .or_else(|| files.first().cloned())
        .unwrap_or_default();
    let (rev, captured_saved) = overlay_rev_with_meta(meta, (!active.is_empty()).then_some(active.as_str()));

    let (unsaved_files, active_text, active_saved, active_dirty, active_base_rev) = CODE_DRAFTS.with_borrow(|drafts| {
        let unsaved: Vec<String> = files
            .iter()
            .filter(|f| drafts.contains_key(&(group.to_owned(), (*f).clone())))
            .cloned()
            .collect();
        let saved = captured_saved.unwrap_or_default();
        let draft = drafts.get(&(group.to_owned(), active.clone()));
        let text = draft.map(|d| d.text.clone()).unwrap_or_else(|| saved.clone());
        let dirty = draft.is_some_and(|d| d.text != saved);
        let base_rev = draft.map(|d| d.base_rev.clone()).unwrap_or_else(|| rev.clone());
        (unsaved, text, saved, dirty, base_rev)
    });

    let conflict = !unsaved_files.is_empty() && active_base_rev != rev;
    let file_items: Vec<Value> = files
        .iter()
        .map(|name| {
            let dirty = unsaved_files.contains(name);
            json!({
                "id": name,
                "name": name,
                "dirty": dirty,
                "language": language_for(name),
            })
        })
        .collect();

    let history = list_checkpoints(group);
    let can_redo = REDO_HISTORY.with_borrow(|map| map.get(group).is_some_and(|q| !q.is_empty()));
    let validation_error = validate_code_text(&active, &active_text).err();
    json!({
        "group": group,
        "rev": rev,
        "baseRev": active_base_rev,
        "conflict": conflict,
        "protected": protected,
        "openPages": crate::overlays::open_pages(group),
        "files": file_items,
        "selectedFile": active,
        "language": language_for(&active),
        "text": active_text,
        "savedText": active_saved,
        "dirty": active_dirty,
        "unsavedCount": unsaved_files.len(),
        "unsavedFiles": unsaved_files,
        "validationError": validation_error,
        "history": history,
        "canUndo": !history.is_empty(),
        "canRedo": can_redo,
        "historyCap": MAX_CHECKPOINTS_PER_OVERLAY,
    })
}

fn language_for(file: &str) -> &'static str {
    match file
        .rsplit_once('.')
        .map(|(_, ext)| ext.to_ascii_lowercase())
        .as_deref()
    {
        Some("html" | "htm" | "svg") => "html",
        Some("css") => "css",
        Some("js" | "mjs" | "ts") => "js",
        Some("json") => "json",
        _ => "text",
    }
}

/// Lightweight structural validation returning `(line, column, message)` errors where determinable.
pub fn validate_code_text(file: &str, text: &str) -> Result<(), Value> {
    if text.len() > MAX_CODE_FILE_BYTES {
        return Err(json!({
            "line": 1,
            "column": 1,
            "message": "file exceeds 512 KiB inline editor limit",
        }));
    }
    if file.to_ascii_lowercase().ends_with(".json") {
        if let Err(err) = serde_json::from_str::<Value>(text) {
            return Err(json!({
                "line": err.line(),
                "column": err.column(),
                "message": err.to_string(),
            }));
        }
    }
    if file.to_ascii_lowercase().ends_with(".css") {
        let mut depth: i32 = 0;
        let mut last_open = (1usize, 1usize);
        for (line_idx, line) in text.lines().enumerate() {
            for (col_idx, ch) in line.chars().enumerate() {
                if ch == '{' {
                    depth += 1;
                    last_open = (line_idx + 1, col_idx + 1);
                } else if ch == '}' {
                    depth -= 1;
                    if depth < 0 {
                        return Err(json!({
                            "line": line_idx + 1,
                            "column": col_idx + 1,
                            "message": "unexpected closing brace '}' in CSS",
                        }));
                    }
                }
            }
        }
        if depth > 0 {
            return Err(json!({
                "line": last_open.0,
                "column": last_open.1,
                "message": "unclosed '{' block in CSS",
            }));
        }
    }
    Ok(())
}

/// Records an unsaved draft edit for one code file in `group` without writing to disk or triggering
/// OBS hot reload.
pub fn set_code_draft(
    config: &crate::Config,
    group: &str,
    file: &str,
    text: &str,
    base_rev: Option<&str>,
) -> Result<Value, String> {
    let meta = groups::meta(config, group);
    if meta.template.locked || crate::package::is_marketplace(&meta) {
        return Err(tr("overlays.code.protected").into());
    }
    let clean = validate_relative_file_with_meta(&meta, file)?;
    if !is_code_file(&clean) {
        return Err(tr("overlays.code.not_text").into());
    }
    if text.len() > MAX_CODE_FILE_BYTES {
        return Err("file exceeds 512 KiB inline editor limit".into());
    }
    let (current_rev, captured) = overlay_rev_with_meta(&meta, Some(&clean));
    let saved = captured
        .or_else(|| read_file_with_meta(&meta, &clean).and_then(|b| String::from_utf8(b).ok()))
        .unwrap_or_default();
    let effective_base = base_rev
        .filter(|r| !r.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| current_rev.clone());
    CODE_DRAFTS.with_borrow_mut(|drafts| {
        if text == saved {
            drafts.remove(&(group.to_owned(), clean.clone()));
        } else {
            drafts.insert(
                (group.to_owned(), clean.clone()),
                CodeDraft {
                    text: text.to_owned(),
                    base_rev: effective_base.clone(),
                },
            );
        }
    });
    let unsaved = unsaved_count(group);
    let validation_error = validate_code_text(&clean, text).err();
    Ok(json!({
        "accepted": true,
        "file": clean,
        "rev": current_rev,
        "baseRev": effective_base,
        "unsavedCount": unsaved,
        "validationError": validation_error,
    }))
}

pub fn unsaved_count(group: &str) -> usize {
    CODE_DRAFTS.with_borrow(|drafts| drafts.keys().filter(|(g, _)| g == group).count())
}

/// Discards unsaved code drafts for `group` (one file or all).
pub fn revert_code_drafts(group: &str, file: Option<&str>) -> usize {
    CODE_DRAFTS.with_borrow_mut(|drafts| {
        let before = drafts.len();
        drafts.retain(|(g, f), _| !(g == group && file.is_none_or(|wanted| wanted == f)));
        before.saturating_sub(drafts.len())
    })
}

/// Compare-and-swap save of all pending code drafts for `group`, pushing a bounded undo checkpoint.
pub fn save_code_drafts(
    engine: &Rc<Engine>,
    group: &str,
    expected_base_rev: Option<&str>,
    actor: &str,
    summary: Option<&str>,
) -> Result<Value, String> {
    let config = engine.config();
    let meta = groups::meta(&config, group);
    if meta.template.locked || crate::package::is_marketplace(&meta) {
        return Err(tr("overlays.code.protected").into());
    }
    let current_rev = overlay_rev_with_meta(&meta, None).0;
    let pending: Vec<(String, CodeDraft)> = CODE_DRAFTS.with_borrow(|drafts| {
        drafts
            .iter()
            .filter(|((g, _), _)| g == group)
            .map(|((_, f), d)| (f.clone(), d.clone()))
            .collect()
    });
    if pending.is_empty() {
        return Ok(json!({"state": "done", "saved": 0, "rev": current_rev}));
    }
    // Check base revision compare-and-swap.
    let base_mismatch = expected_base_rev.is_some_and(|exp| !exp.is_empty() && exp != current_rev)
        || pending.iter().any(|(_, d)| d.base_rev != current_rev);
    if base_mismatch {
        return Ok(json!({
            "state": "conflict",
            "rev": current_rev,
            "error": {
                "code": "conflict",
                "title": tr("overlays.code.conflict_title"),
                "detail": tr("overlays.code.conflict_detail"),
                "retry": tr("overlays.code.conflict_retry"),
            }
        }));
    }
    // Validate every pending file before touching disk.
    for (file, draft) in &pending {
        validate_relative_file_with_meta(&meta, file)?;
        if let Err(err) = validate_code_text(file, &draft.text) {
            return Err(format!(
                "{file}:{}:{}: {}",
                err["line"],
                err["column"],
                err["message"].as_str().unwrap_or("invalid syntax")
            ));
        }
    }
    let mut snapshots = Vec::new();
    for (file, draft) in &pending {
        let before = read_file_with_meta(&meta, file).and_then(|b| String::from_utf8(b).ok());
        if before.as_deref() != Some(draft.text.as_str()) {
            snapshots.push(FileSnapshot {
                file: file.clone(),
                before,
                after: Some(draft.text.clone()),
            });
        }
    }
    drop(config);

    let b64 = base64::engine::general_purpose::STANDARD;
    let mut write_err: Option<String> = None;
    engine.change(|config| {
        let mut meta = groups::meta(config, group);
        for (file, draft) in &pending {
            let encoded = b64.encode(draft.text.as_bytes());
            match meta.files.iter_mut().find(|f| f.name == *file) {
                Some(existing) => existing.content = encoded,
                None => meta.files.push(groups::File {
                    name: file.clone(),
                    content: encoded,
                    size: 0,
                }),
            }
        }
        if let Err(e) = groups::set_meta(config, group, meta) {
            write_err = Some(e);
        }
    });
    if let Some(e) = write_err {
        return Err(e);
    }

    let change_id = if !snapshots.is_empty() {
        let default_summary = if snapshots.len() == 1 {
            format!("Edited {}", snapshots[0].file)
        } else {
            format!("Edited {} files", snapshots.len())
        };
        Some(record_checkpoint(
            group,
            actor,
            summary.unwrap_or(&default_summary),
            snapshots,
        ))
    } else {
        None
    };

    revert_code_drafts(group, None);
    let new_rev = overlay_rev(&engine.config(), group);
    Ok(json!({
        "state": "done",
        "saved": pending.len(),
        "rev": new_rev,
        "changeId": change_id,
    }))
}

/// Masks obvious secret tokens/keys so undo history never persists raw credentials.
fn redact_secrets(text: &str) -> String {
    let mut out = text.to_owned();
    for marker in ["Bearer ", "oauth:", "sk-", "ghp_"] {
        if let Some(pos) = out.find(marker) {
            let start = pos + marker.len();
            let end = out[start..]
                .find(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | ';' | ',' | ')'))
                .map(|n| start + n)
                .unwrap_or(out.len());
            if end > start + 6 {
                out.replace_range(start..end, "[redacted]");
            }
        }
    }
    out
}

/// Pushes a checkpoint onto `group`'s bounded undo history, enforcing both the 10-per-overlay cap
/// and the 4 MiB shared memory cap (evicting oldest entries first).
pub fn record_checkpoint(group: &str, actor: &str, summary: &str, files: Vec<FileSnapshot>) -> String {
    let redacted: Vec<FileSnapshot> = files
        .into_iter()
        .map(|f| FileSnapshot {
            file: f.file,
            before: f.before.map(|t| redact_secrets(&t)),
            after: f.after.map(|t| redact_secrets(&t)),
        })
        .collect();
    let bytes: usize = redacted
        .iter()
        .map(|f| f.file.len() + f.before.as_ref().map_or(0, String::len) + f.after.as_ref().map_or(0, String::len))
        .sum();
    let id = next_change_id();
    let cp = Checkpoint {
        id: id.clone(),
        group: group.to_owned(),
        actor: actor.to_owned(),
        at: utc_iso_now(),
        summary: summary.to_owned(),
        files: redacted,
        bytes,
    };
    // Recording a fresh edit invalidates any future redo branch for this overlay.
    REDO_HISTORY.with_borrow_mut(|map| {
        map.remove(group);
    });
    HISTORY.with_borrow_mut(|map| {
        let queue = map.entry(group.to_owned()).or_default();
        queue.push_back(cp);
        while queue.len() > MAX_CHECKPOINTS_PER_OVERLAY {
            queue.pop_front();
        }
    });
    enforce_history_budget();
    id
}

fn checkpoint_seq(id: &str) -> u64 {
    id.strip_prefix("chg-")
        .and_then(|n| n.parse::<u64>().ok())
        .unwrap_or(u64::MAX)
}

fn evict_oldest(map: &mut BTreeMap<String, VecDeque<Checkpoint>>) -> bool {
    let oldest_group = map
        .iter()
        .filter_map(|(g, q)| q.front().map(|c| (g.clone(), checkpoint_seq(&c.id))))
        .min_by_key(|(_, seq)| *seq)
        .map(|(g, _)| g);
    let Some(g) = oldest_group else { return false };
    if let Some(q) = map.get_mut(&g) {
        q.pop_front();
        if q.is_empty() {
            map.remove(&g);
        }
    }
    true
}

/// Enforces the 4 MiB shared memory cap across BOTH undo and redo stacks, evicting oldest redo
/// checkpoints first so active undo history is preserved.
fn enforce_history_budget() {
    loop {
        let undo_bytes: usize =
            HISTORY.with_borrow(|m| m.values().flat_map(|q| q.iter()).map(|c| c.bytes).sum::<usize>());
        let redo_bytes: usize =
            REDO_HISTORY.with_borrow(|m| m.values().flat_map(|q| q.iter()).map(|c| c.bytes).sum::<usize>());
        if undo_bytes.saturating_add(redo_bytes) <= MAX_TOTAL_HISTORY_BYTES {
            break;
        }
        let dropped_redo = REDO_HISTORY.with_borrow_mut(evict_oldest);
        if dropped_redo {
            continue;
        }
        if !HISTORY.with_borrow_mut(evict_oldest) {
            break;
        }
    }
}

fn utc_iso_now() -> String {
    let secs = crate::fmt::now_ms() / 1000;
    format_unix_iso(secs)
}

fn format_unix_iso(secs: u64) -> String {
    // Civil date from Unix epoch seconds (Howard Hinnant's algorithm, pure integer).
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let h = rem / 3_600;
    let m = (rem % 3_600) / 60;
    let s = rem % 60;
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let mo = if mp < 10 { mp + 3 } else { mp - 9 };
    let yr = if mo <= 2 { y + 1 } else { y };
    format!("{yr:04}-{mo:02}-{d:02}T{h:02}:{m:02}:{s:02}Z")
}

/// Compact line diff preview between `before` and `after`, capped at 80 lines.
pub fn diff_preview(before: Option<&str>, after: Option<&str>) -> String {
    let old_lines: Vec<&str> = before.unwrap_or_default().lines().collect();
    let new_lines: Vec<&str> = after.unwrap_or_default().lines().collect();
    let mut out = Vec::new();
    let max_len = old_lines.len().max(new_lines.len());
    for i in 0..max_len {
        let a = old_lines.get(i).copied();
        let b = new_lines.get(i).copied();
        if a != b {
            if let Some(line) = a {
                out.push(format!("- {line}"));
            }
            if let Some(line) = b {
                out.push(format!("+ {line}"));
            }
            if out.len() >= 80 {
                out.push("... (truncated)".into());
                break;
            }
        }
    }
    out.join("\n")
}

/// Lists checkpoints for `group`, newest first, with formatted time and diff summary.
pub fn list_checkpoints(group: &str) -> Vec<Value> {
    HISTORY.with_borrow(|map| {
        map.get(group)
            .into_iter()
            .flat_map(|q| q.iter().rev())
            .map(|cp| {
                let file_names: Vec<&str> = cp.files.iter().map(|f| f.file.as_str()).collect();
                let diffs: Vec<Value> = cp
                    .files
                    .iter()
                    .map(|f| {
                        json!({
                            "file": f.file,
                            "diff": diff_preview(f.before.as_deref(), f.after.as_deref()),
                        })
                    })
                    .collect();
                json!({
                    "id": cp.id,
                    "actor": cp.actor,
                    "at": cp.at,
                    "atShown": crate::fmt::shown_iso(&cp.at, true),
                    "fileCount": cp.files.len(),
                    "files": file_names,
                    "summary": cp.summary,
                    "bytes": cp.bytes,
                    "diffs": diffs,
                })
            })
            .collect()
    })
}

/// Restores a checkpoint's `before` state into unsaved code drafts (so the user reviews and saves
/// through the normal Save flow), or applies it directly when `apply == true` (for MCP undo).
pub fn restore_checkpoint(
    engine: &Rc<Engine>,
    group: &str,
    change_id: &str,
    apply: bool,
    actor: &str,
) -> Result<Value, String> {
    let cp = HISTORY.with_borrow(|map| {
        map.get(group)
            .and_then(|q| q.iter().find(|c| c.id == change_id))
            .cloned()
    });
    let Some(cp) = cp else {
        return Err(tr("overlays.code.history_unavailable").into());
    };
    let config = engine.config();
    let rev = overlay_rev(&config, group);
    let mut restored_files = Vec::new();
    for snap in &cp.files {
        if let Some(before) = &snap.before {
            set_code_draft(&config, group, &snap.file, before, Some(&rev))?;
            restored_files.push(snap.file.clone());
        }
    }
    drop(config);
    if apply {
        let saved = save_code_drafts(engine, group, Some(&rev), actor, Some(&format!("Restored {}", cp.id)))?;
        Ok(json!({
            "restored": true,
            "applied": true,
            "changeId": cp.id,
            "files": restored_files,
            "save": saved,
        }))
    } else {
        Ok(json!({
            "restored": true,
            "applied": false,
            "changeId": cp.id,
            "files": restored_files,
            "rev": rev,
            "unsavedCount": unsaved_count(group),
        }))
    }
}

/// Restores the latest checkpoint for `group` (undo) and pushes it onto the bounded redo stack.
pub fn undo_latest(engine: &Rc<Engine>, group: &str, apply: bool, actor: &str) -> Result<Value, String> {
    step_history(engine, group, apply, actor, false)
}

/// Re-applies the latest undone checkpoint for `group` (redo).
pub fn redo_latest(engine: &Rc<Engine>, group: &str, apply: bool, actor: &str) -> Result<Value, String> {
    step_history(engine, group, apply, actor, true)
}

fn step_history(engine: &Rc<Engine>, group: &str, apply: bool, actor: &str, redo: bool) -> Result<Value, String> {
    let source = if redo { &REDO_HISTORY } else { &HISTORY };
    let target = if redo { &HISTORY } else { &REDO_HISTORY };
    let key = if redo { "redone" } else { "undone" };
    let cp = source
        .with_borrow_mut(|map| map.get_mut(group).and_then(VecDeque::pop_back))
        .ok_or_else(|| tr("overlays.code.history_unavailable").to_owned())?;
    let config = engine.config();
    let rev = overlay_rev(&config, group);
    let mut restored_files = Vec::new();
    for snap in &cp.files {
        let text = if redo {
            snap.after.as_deref()
        } else {
            snap.before.as_deref()
        };
        if let Some(text) = text {
            set_code_draft(&config, group, &snap.file, text, Some(&rev))?;
            restored_files.push(snap.file.clone());
        }
    }
    drop(config);
    let out = if apply {
        let saved = apply_pending_without_clearing_redo(engine, group, &rev)?;
        json!({
            key: true,
            "applied": true,
            "changeId": cp.id,
            "actor": actor,
            "files": restored_files,
            "save": saved,
        })
    } else {
        json!({
            key: true,
            "applied": false,
            "changeId": cp.id,
            "files": restored_files,
            "rev": rev,
            "unsavedCount": unsaved_count(group),
        })
    };
    target.with_borrow_mut(|map| {
        let q = map.entry(group.to_owned()).or_default();
        q.push_back(cp);
        while q.len() > MAX_CHECKPOINTS_PER_OVERLAY {
            q.pop_front();
        }
    });
    if !redo {
        enforce_history_budget();
    }
    Ok(out)
}

fn apply_pending_without_clearing_redo(engine: &Rc<Engine>, group: &str, expected_rev: &str) -> Result<Value, String> {
    let config = engine.config();
    let current_rev = overlay_rev(&config, group);
    if current_rev != expected_rev {
        return Err(tr("overlays.code.conflict_detail").into());
    }
    let pending: Vec<(String, CodeDraft)> = CODE_DRAFTS.with_borrow(|drafts| {
        drafts
            .iter()
            .filter(|((g, _), _)| g == group)
            .map(|((_, f), d)| (f.clone(), d.clone()))
            .collect()
    });
    drop(config);
    let b64 = base64::engine::general_purpose::STANDARD;
    let mut write_err = None;
    engine.change(|config| {
        let mut meta = groups::meta(config, group);
        for (file, draft) in &pending {
            let encoded = b64.encode(draft.text.as_bytes());
            match meta.files.iter_mut().find(|f| f.name == *file) {
                Some(existing) => existing.content = encoded,
                None => meta.files.push(groups::File {
                    name: file.clone(),
                    content: encoded,
                    size: 0,
                }),
            }
        }
        if let Err(e) = groups::set_meta(config, group, meta) {
            write_err = Some(e);
        }
    });
    if let Some(e) = write_err {
        return Err(e);
    }
    revert_code_drafts(group, None);
    Ok(json!({"state": "done", "saved": pending.len(), "rev": overlay_rev(&engine.config(), group)}))
}

/// Clears undo history and code drafts for `group` (e.g. when deleted).
pub fn forget(group: &str) {
    revert_code_drafts(group, None);
    HISTORY.with_borrow_mut(|map| {
        map.remove(group);
    });
    REDO_HISTORY.with_borrow_mut(|map| {
        map.remove(group);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::tests::{engine, run};

    #[test]
    fn path_validation_rejects_traversal_and_absolute_paths() {
        let c = crate::Config::default();
        assert!(validate_relative_file(&c, "Test", "index.html").is_ok());
        assert!(validate_relative_file(&c, "Test", "css/style.css").is_ok());
        assert!(validate_relative_file(&c, "Test", "../secret.json").is_err());
        assert!(validate_relative_file(&c, "Test", "/etc/passwd").is_err());
        assert!(validate_relative_file(&c, "Test", "a\\b.js").is_err());
        assert!(validate_relative_file(&c, "Test", "C:/win.html").is_err());
    }

    #[test]
    fn code_draft_save_conflict_and_bounded_undo_history_work() {
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        run(async {
            let e = engine(json!({"actions": []}));
            let mut group = String::new();
            e.change(|c| {
                group = super::super::overlays::new_overlay(c, "CodeTest", false).unwrap();
            });
            let rev0 = overlay_rev(&e.config(), &group);
            set_code_draft(&e.config(), &group, "index.html", "<h1>v1</h1>", Some(&rev0)).unwrap();
            assert_eq!(unsaved_count(&group), 1);

            // Stale base revision must return a conflict without overwriting disk.
            let conflict = save_code_drafts(&e, &group, Some("stale-rev"), "user", None).unwrap();
            assert_eq!(conflict["state"], "conflict");

            // Matching base revision saves cleanly and records checkpoint 1.
            let saved = save_code_drafts(&e, &group, Some(&rev0), "user", Some("Heading v1")).unwrap();
            assert_eq!(saved["state"], "done");
            let chg1 = saved["changeId"].as_str().unwrap().to_owned();
            assert_eq!(unsaved_count(&group), 0);
            assert_eq!(
                String::from_utf8(groups::read_file(&e.config(), &group, "index.html").unwrap()).unwrap(),
                "<h1>v1</h1>"
            );

            // Restore checkpoint 1 as draft puts original content back into draft without writing disk yet.
            let restored = restore_checkpoint(&e, &group, &chg1, false, "user").unwrap();
            assert_eq!(restored["restored"], true);
            assert_eq!(restored["applied"], false);
            assert_eq!(unsaved_count(&group), 1);

            // Save 12 edits and verify cap is strictly 10 checkpoints per overlay.
            revert_code_drafts(&group, None);
            for i in 0..12 {
                let r = overlay_rev(&e.config(), &group);
                set_code_draft(&e.config(), &group, "index.html", &format!("<h1>v{i}</h1>"), Some(&r)).unwrap();
                save_code_drafts(&e, &group, Some(&r), "mcp", Some(&format!("Edit {i}"))).unwrap();
            }
            let list = list_checkpoints(&group);
            assert_eq!(list.len(), MAX_CHECKPOINTS_PER_OVERLAY);
            assert_eq!(list[0]["actor"], "mcp");
            forget(&group);
        });
    }

    #[test]
    fn shared_history_budget_caps_undo_and_redo_together() {
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let big = "x".repeat(400 * 1024);
        for idx in 0..10 {
            let group = format!("BudgetOverlay{idx}");
            let snap = FileSnapshot {
                file: "index.html".into(),
                before: Some(big.clone()),
                after: Some(big.clone()),
            };
            record_checkpoint(&group, "user", "big", vec![snap]);
        }
        // Populate redo entries as well and verify redo is evicted first to keep undo + redo <= cap.
        REDO_HISTORY.with_borrow_mut(|map| {
            let q = map.entry("BudgetOverlay0".into()).or_default();
            for n in 0..6 {
                let snap = FileSnapshot {
                    file: "index.html".into(),
                    before: Some(big.clone()),
                    after: Some(big.clone()),
                };
                q.push_back(Checkpoint {
                    id: format!("redo-{n}"),
                    group: "BudgetOverlay0".into(),
                    at: utc_iso_now(),
                    actor: "user".into(),
                    summary: "redo".into(),
                    bytes: big.len() * 2 + snap.file.len(),
                    files: vec![snap],
                });
            }
        });
        enforce_history_budget();
        let undo_bytes: usize =
            HISTORY.with_borrow(|m| m.values().flat_map(|q| q.iter()).map(|c| c.bytes).sum::<usize>());
        let redo_bytes: usize =
            REDO_HISTORY.with_borrow(|m| m.values().flat_map(|q| q.iter()).map(|c| c.bytes).sum::<usize>());
        let total = undo_bytes + redo_bytes;
        assert!(
            total <= MAX_TOTAL_HISTORY_BYTES,
            "combined undo+redo bytes {total} exceeded {MAX_TOTAL_HISTORY_BYTES}"
        );
        assert!(
            undo_bytes > 0,
            "undo entries should survive while redo is evicted first"
        );
        for idx in 0..10 {
            forget(&format!("BudgetOverlay{idx}"));
        }
    }
}

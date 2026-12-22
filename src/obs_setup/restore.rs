//! Putting a snapshot back on this computer: a plan first (what changes, what is missing), then the
//! writes, only with OBS closed. A file the user has with other content is never replaced: the
//! restored copy goes to `Documents/Streamerz/OBS/<collection>` and the scenes point at it. A collection
//! or profile whose name is taken comes back as "<name> (restored)".

use super::inventory::{self, Font, Inventory, PluginNeed};
use super::store::{self, Entry, Manifest, SecretValue};
use super::{collection_assets, file_url, safe_file_name, slashed, Install, Tokens};
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Where a file of the snapshot goes, and how.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Write {
    /// The snapshot's file (token path).
    pub from: String,
    pub to: PathBuf,
    pub size: u64,
    /// plain (the stored bytes), settings (its secrets put back), collection (rewritten) or profile
    /// (settings, under a new profile name).
    pub how: &'static str,
    #[serde(skip)]
    collection: Option<usize>,
    #[serde(skip)]
    profile_name: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct CollectionPlan {
    pub name: String,
    /// The name it comes back with.
    pub to: String,
    pub file: PathBuf,
    /// new, same (nothing to do) or renamed (one with that name exists with other content).
    pub status: &'static str,
    #[serde(skip)]
    bytes: Vec<u8>,
}

#[derive(Clone, Debug, Serialize)]
pub struct ProfilePlan {
    pub name: String,
    pub to: String,
    pub dir: PathBuf,
    pub status: &'static str,
}

/// A user file left alone: the restored one goes elsewhere.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Moved {
    pub was: String,
    pub to: PathBuf,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Plan {
    pub id: String,
    pub made: i64,
    pub obs_root: PathBuf,
    pub collections: Vec<CollectionPlan>,
    pub profiles: Vec<ProfilePlan>,
    pub writes: Vec<Write>,
    /// Files already here with the same content.
    pub same: usize,
    pub moved: Vec<Moved>,
    /// OBS or plugin settings files that differ here: kept as they are.
    pub kept: Vec<PathBuf>,
    pub plugins_missing: Vec<PluginNeed>,
    pub fonts_missing: Vec<Font>,
    /// The backup's OBS version, when this computer's OBS is older.
    pub older_obs: Option<(String, String)>,
    pub secrets: usize,
    /// Streamerz's own files in the snapshot.
    pub streamerz: Vec<String>,
}

impl Plan {
    pub fn bytes(&self) -> u64 {
        self.writes.iter().map(|w| w.size).sum()
    }

    /// Nothing for OBS to change.
    pub fn nothing_for_obs(&self) -> bool {
        self.writes.is_empty()
    }
}

/// What is at a file's place here, against the snapshot's copy.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Here {
    Free,
    Same,
    Differs,
}

fn compare(store: &store::Store, target: &Path, entry: &Entry) -> Here {
    let Ok(meta) = std::fs::metadata(target) else {
        return Here::Free;
    };
    if !meta.is_file() || meta.len() != entry.size {
        return Here::Differs;
    }
    // The index knows the hash of a file that hasn't changed since the last backup.
    let hash = store.known_hash(target, &meta).or_else(|| store::hash_file(target));
    if hash.as_deref() == Some(entry.hash.as_str()) {
        Here::Same
    } else {
        Here::Differs
    }
}

/// OBS and its plugins can write the same Windows media path with either separator.
/// Only normalize known file references, never arbitrary scene text or Unix file names.
fn normalize_windows_reference(value: &mut Value) {
    let Value::String(path) = value else { return };
    if path.contains('\\')
        && (path.starts_with(r"\\")
            || matches!(path.as_bytes(), [drive, b':', b'/' | b'\\', ..] if drive.is_ascii_alphabetic()))
    {
        *path = path.replace('\\', "/");
    }
}

/// The same settings, whatever their spacing or key order (OBS rewrites its files).
fn same_settings(path: &str, a: &[u8], b: &[u8]) -> bool {
    if a == b {
        return true;
    }
    if path.to_ascii_lowercase().ends_with(".json") {
        let parse = |x: &[u8]| serde_json::from_slice::<Value>(x).ok();
        return parse(a).is_some() && parse(a) == parse(b);
    }
    let lines = |x: &[u8]| -> Vec<String> {
        String::from_utf8_lossy(x)
            .lines()
            .map(|l| l.trim().trim_start_matches('\u{feff}').to_owned())
            .filter(|l| !l.is_empty())
            .collect()
    };
    lines(a) == lines(b)
}

/// A name not in `taken`: `base`, else `base (restored)`, `base (restored 2)`...
fn restored_name(base: &str, taken: &dyn Fn(&str) -> bool) -> String {
    let mut name = format!("{base} (restored)");
    let mut n = 1;
    while taken(&name) {
        n += 1;
        name = format!("{base} (restored {n})");
    }
    name
}

/// A path beside `path` that is free: `name (2).ext`...
fn free_path(path: &Path, taken: &dyn Fn(&Path) -> bool) -> PathBuf {
    if !taken(path) {
        return path.to_path_buf();
    }
    let stem = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let ext = path
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    (2..)
        .map(|n| path.with_file_name(format!("{stem} ({n}){ext}")))
        .find(|p| !taken(p))
        .unwrap_or_else(|| path.to_path_buf())
}

/// The plan for restoring `m` here. `current` is this computer's OBS setup as it is now; `families`
/// the installed font families (lowercase), when they can be asked.
pub fn plan(
    root: &Path,
    m: &Manifest,
    current: &Inventory,
    here: &Tokens,
    families: Option<&[String]>,
) -> Result<Plan, String> {
    let store = store::Store::open(root)?;
    let obs_root = here.resolve("{OBS_CONFIG}").unwrap_or_default();
    let scenes = current
        .install
        .as_ref()
        .map(Install::scenes)
        .unwrap_or_else(|| obs_root.join("basic").join("scenes"));
    let profiles_dir = current
        .install
        .as_ref()
        .map(Install::profiles)
        .unwrap_or_else(|| obs_root.join("basic").join("profiles"));
    let mut plan = Plan {
        id: m.id.clone(),
        made: m.made,
        obs_root,
        secrets: m.secrets.len(),
        ..Default::default()
    };
    let mut planned: Vec<PathBuf> = Vec::new();
    let taken = |p: &Path, planned: &Vec<PathBuf>| p.exists() || planned.iter().any(|x| x == p);
    // Where each asset ends up: token path (a file, or a group's folder) -> path here.
    let mut placed: HashMap<String, PathBuf> = HashMap::new();
    let collection_of = |token: &str, group: Option<&str>| {
        m.collections
            .iter()
            .find(|c| c.refs.iter().any(|r| r.file == token || Some(r.file.as_str()) == group))
            .map_or("Restored", |c| c.name.as_str())
            .to_owned()
    };
    let assets: Vec<&Entry> = m
        .files
        .iter()
        .filter(|f| matches!(f.role.as_str(), "asset" | "font"))
        .collect();
    let mut units: Vec<(Option<String>, Vec<&Entry>)> = Vec::new();
    for e in assets {
        match units.iter_mut().find(|u| u.0.is_some() && u.0 == e.group) {
            Some(u) => u.1.push(e),
            None => units.push((e.group.clone(), vec![e])),
        }
    }
    for (group, entries) in units {
        let states: Vec<(Option<PathBuf>, Here)> = entries
            .iter()
            .map(|e| {
                let target = here.resolve(&e.path);
                let state = target.as_deref().map_or(Here::Differs, |t| compare(&store, t, e));
                (target, state)
            })
            .collect();
        let divert = states.iter().any(|(_, s)| *s == Here::Differs);
        if !divert {
            for (e, (target, state)) in entries.iter().zip(states) {
                let target = target.unwrap_or_default();
                placed.insert(e.path.clone(), target.clone());
                if state == Here::Same {
                    plan.same += 1;
                } else {
                    planned.push(target.clone());
                    plan.writes.push(Write {
                        from: e.path.clone(),
                        to: target,
                        size: e.size,
                        how: "plain",
                        collection: None,
                        profile_name: None,
                    });
                }
            }
            if let Some(g) = &group {
                if let Some(dir) = here.resolve(g) {
                    placed.insert(g.clone(), dir);
                }
            }
            continue;
        }
        let base = collection_assets(here, &collection_of(&entries[0].path, group.as_deref()));
        // A folder comes back whole, under its own name, so its pages find their files.
        let (folder, rel): (Option<PathBuf>, Vec<PathBuf>) = match &group {
            Some(g) => {
                let name = g.rsplit('/').next().unwrap_or("files");
                let fits = |dir: &Path| {
                    entries.iter().all(|e| {
                        let r = e
                            .path
                            .strip_prefix(g.as_str())
                            .unwrap_or(&e.path)
                            .trim_start_matches('/');
                        let t = dir.join(r);
                        compare(&store, &t, e) != Here::Differs && !planned.contains(&t)
                    })
                };
                let first = base.join(safe_file_name(name));
                let dir = if fits(&first) {
                    first
                } else {
                    (2..)
                        .map(|n| base.join(format!("{} ({n})", safe_file_name(name))))
                        .find(|d| fits(d))
                        .unwrap_or(first)
                };
                let rel = entries
                    .iter()
                    .map(|e| {
                        dir.join(
                            e.path
                                .strip_prefix(g.as_str())
                                .unwrap_or(&e.path)
                                .trim_start_matches('/'),
                        )
                    })
                    .collect();
                (Some(dir), rel)
            }
            None => {
                let e = entries[0];
                let name = safe_file_name(e.path.rsplit('/').next().unwrap_or("file"));
                let first = base.join(&name);
                let target = if compare(&store, &first, e) == Here::Same {
                    first
                } else {
                    free_path(&first, &|p| taken(p, &planned))
                };
                (None, vec![target])
            }
        };
        if let (Some(g), Some(dir)) = (&group, &folder) {
            placed.insert(g.clone(), dir.clone());
            plan.moved.push(Moved {
                was: g.clone(),
                to: dir.clone(),
            });
        }
        for (e, target) in entries.iter().zip(rel) {
            placed.insert(e.path.clone(), target.clone());
            if group.is_none() {
                plan.moved.push(Moved {
                    was: e.path.clone(),
                    to: target.clone(),
                });
            }
            if compare(&store, &target, e) == Here::Same {
                plan.same += 1;
                continue;
            }
            planned.push(target.clone());
            plan.writes.push(Write {
                from: e.path.clone(),
                to: target,
                size: e.size,
                how: "plain",
                collection: None,
                profile_name: None,
            });
        }
    }
    // Collections, their file settings pointed at where the files are now.
    let mut existing: Vec<(String, Value)> = current
        .collections
        .iter()
        .filter_map(|c| {
            let text = std::fs::read(&c.file).ok()?;
            Some((c.name.clone(), serde_json::from_slice(&text).ok()?))
        })
        .collect();
    let mut names: Vec<String> = existing.iter().map(|(n, _)| n.clone()).collect();
    for c in &m.collections {
        let entry = m
            .entry(&c.file)
            .ok_or_else(|| format!("{}: not in the backup", c.name))?;
        let mut json: Value = serde_json::from_slice(&store::read_object(root, entry)?).map_err(|e| e.to_string())?;
        let mut same_name = existing.iter_mut().find(|(n, _)| *n == c.name);
        for r in &c.refs {
            let Some(to) = placed.get(&r.file) else { continue };
            if !r.url {
                if let Some(slot) = same_name.as_mut().and_then(|(_, now)| now.pointer_mut(&r.ptr)) {
                    normalize_windows_reference(slot);
                }
            }
            let value = if r.url { file_url(to) } else { slashed(to) };
            if let Some(slot) = json.pointer_mut(&r.ptr) {
                *slot = Value::String(value);
            }
        }
        let (to, status) = match same_name {
            Some((_, now)) if *now == json => (c.name.clone(), "same"),
            Some(_) => (restored_name(&c.name, &|n| names.iter().any(|x| x == n)), "renamed"),
            None => (c.name.clone(), "new"),
        };
        if status == "same" {
            plan.collections.push(CollectionPlan {
                name: c.name.clone(),
                to,
                file: existing_file(current, &c.name),
                status,
                bytes: Vec::new(),
            });
            continue;
        }
        json["name"] = Value::String(to.clone());
        names.push(to.clone());
        let original = c.file.rsplit('/').next().unwrap_or("Restored.json");
        let wanted = if status == "new" {
            scenes.join(original)
        } else {
            scenes.join(format!("{}.json", safe_file_name(&to)))
        };
        let file = free_path(&wanted, &|p| taken(p, &planned));
        planned.push(file.clone());
        let bytes = serde_json::to_vec_pretty(&json).map_err(|e| e.to_string())?;
        plan.writes.push(Write {
            from: c.file.clone(),
            to: file.clone(),
            size: bytes.len() as u64,
            how: "collection",
            collection: Some(plan.collections.len()),
            profile_name: None,
        });
        plan.collections.push(CollectionPlan {
            name: c.name.clone(),
            to,
            file,
            status,
            bytes,
        });
        for need in &c.needs {
            let ids = inventory::plugin_ids(&plan.obs_root);
            let missing = ids.is_some_and(|ids| !ids.contains(&need.id));
            if missing && !plan.plugins_missing.iter().any(|p| p.id == need.id) {
                plan.plugins_missing.push(need.clone());
            }
        }
        if let Some(families) = families {
            for font in &c.fonts {
                let comes_back = m
                    .files
                    .iter()
                    .any(|f| f.role == "font" && f.face.as_deref() == Some(&font.face));
                let installed = families.contains(&font.face.to_lowercase());
                if !installed && !comes_back && !plan.fonts_missing.contains(font) {
                    plan.fonts_missing.push(font.clone());
                }
            }
        }
    }
    // Profiles: the whole folder, under a new name when one with this name holds other settings.
    for p in &m.profiles {
        let prefix = format!("{}/", p.dir);
        let files: Vec<&Entry> = m.files.iter().filter(|f| f.path.starts_with(&prefix)).collect();
        let now = current.profiles.iter().find(|x| x.name == p.name);
        let same = now.is_some_and(|now| {
            files.iter().all(|f| {
                let rel = &f.path[prefix.len()..];
                let mine = std::fs::read(now.dir.join(rel)).ok();
                let mine = mine.map(|b| store::without_secrets(Path::new(rel), b).0);
                match (mine, store::read_object(root, f)) {
                    (Some(a), Ok(b)) => same_settings(rel, &a, &b),
                    _ => false,
                }
            })
        });
        if same {
            plan.profiles.push(ProfilePlan {
                name: p.name.clone(),
                to: p.name.clone(),
                dir: now.map(|n| n.dir.clone()).unwrap_or_default(),
                status: "same",
            });
            continue;
        }
        let renamed = now.is_some();
        let to = if renamed {
            restored_name(&p.name, &|n| current.profiles.iter().any(|x| x.name == n))
        } else {
            p.name.clone()
        };
        let leaf = p.dir.rsplit('/').next().unwrap_or("Restored");
        let wanted = if renamed {
            profiles_dir.join(safe_file_name(&to))
        } else {
            profiles_dir.join(leaf)
        };
        let dir = free_path(&wanted, &|p| taken(p, &planned));
        planned.push(dir.clone());
        for f in files {
            let rel = &f.path[prefix.len()..];
            plan.writes.push(Write {
                from: f.path.clone(),
                to: dir.join(rel),
                size: f.size,
                how: "profile",
                collection: None,
                profile_name: (renamed && rel == "basic.ini").then(|| to.clone()),
            });
        }
        plan.profiles.push(ProfilePlan {
            name: p.name.clone(),
            to,
            dir,
            status: if renamed { "renamed" } else { "new" },
        });
    }
    // OBS's and plugins' own settings: written when missing, kept when they differ.
    for f in m.files.iter().filter(|f| f.role == "obs.config") {
        let Some(target) = here.resolve(&f.path) else { continue };
        match std::fs::read(&target) {
            Err(_) => {
                planned.push(target.clone());
                plan.writes.push(Write {
                    from: f.path.clone(),
                    to: target,
                    size: f.size,
                    how: "settings",
                    collection: None,
                    profile_name: None,
                });
            }
            Ok(mine) => {
                let mine = store::without_secrets(&target, mine).0;
                if store::read_object(root, f).is_ok_and(|b| same_settings(&f.path, &mine, &b)) {
                    plan.same += 1;
                } else {
                    plan.kept.push(target);
                }
            }
        }
    }
    plan.streamerz = m
        .files
        .iter()
        .filter(|f| f.role == "streamerz")
        .map(|f| f.path.clone())
        .collect();
    if let (Some(then), Some(now)) = (m.obs.as_ref().and_then(|o| o.version.clone()), current.version.clone()) {
        if older(&now, &then) {
            plan.older_obs = Some((then, now));
        }
    }
    Ok(plan)
}

fn existing_file(current: &Inventory, name: &str) -> PathBuf {
    current
        .collections
        .iter()
        .find(|c| c.name == name)
        .map(|c| c.file.clone())
        .unwrap_or_default()
}

/// `a` is an older version than `b` (major and minor).
fn older(a: &str, b: &str) -> bool {
    let parse = |v: &str| -> (u64, u64) {
        let mut it = v.split('.').map(|p| p.trim().parse::<u64>().unwrap_or(0));
        (it.next().unwrap_or(0), it.next().unwrap_or(0))
    };
    parse(a) < parse(b)
}

/// Writes everything the plan says, whole or not at all: each file is staged (and checked against
/// the backup) before any is put in place, and the ones put in place are removed again if a later one
/// fails. Only new files are written, so nothing of the user's is lost either way.
pub fn apply(root: &Path, m: &Manifest, plan: &Plan, secrets: &[SecretValue]) -> Result<usize, String> {
    let mut staged: Vec<(PathBuf, PathBuf)> = Vec::with_capacity(plan.writes.len());
    let clean = |staged: &[(PathBuf, PathBuf)]| {
        for (tmp, _) in staged {
            let _ = std::fs::remove_file(tmp);
        }
    };
    for w in &plan.writes {
        let fail = |e: String| format!("{}: {e}", w.to.display());
        let made = (|| -> Result<PathBuf, String> {
            if w.to.exists() {
                return Err("already there".into());
            }
            crate::fileio::make_parent(&w.to).map_err(|e| e.to_string())?;
            if let Some(i) = w.collection {
                let bytes = &plan.collections[i].bytes;
                return crate::fileio::stage(&w.to, None, |f| std::io::Write::write_all(f, bytes))
                    .map_err(|e| e.to_string());
            }
            let entry = m.entry(&w.from).ok_or("not in the backup")?;
            if w.how == "plain" {
                let mut failed = None;
                let tmp = crate::fileio::stage(&w.to, None, |f| {
                    let mut out = std::io::BufWriter::new(f);
                    if let Err(e) = store::copy_object(root, entry, &mut out) {
                        failed = Some(e);
                        return Err(std::io::ErrorKind::InvalidData.into());
                    }
                    std::io::Write::flush(&mut out)
                });
                return tmp.map_err(|e| failed.unwrap_or_else(|| e.to_string()));
            }
            let mine: Vec<&SecretValue> = secrets.iter().filter(|s| s.file == w.from).collect();
            let mut bytes = store::with_secrets(&w.from, store::read_object(root, entry)?, &mine);
            if let Some(name) = &w.profile_name {
                bytes = super::ini_set(&String::from_utf8_lossy(&bytes), "General", "Name", name).into_bytes();
            }
            private_stage(&w.to, &bytes, !mine.is_empty())
        })();
        match made {
            Ok(tmp) => staged.push((tmp, w.to.clone())),
            Err(e) => {
                clean(&staged);
                return Err(fail(e));
            }
        }
    }
    for i in 0..staged.len() {
        let (tmp, to) = &staged[i];
        if let Err(e) = crate::fileio::commit(tmp, to) {
            clean(&staged[i..]);
            for (_, done) in staged[..i].iter().rev() {
                let _ = std::fs::remove_file(done);
            }
            return Err(format!("{}: {e}", to.display()));
        }
    }
    Ok(staged.len())
}

/// Stages a settings file; one holding secrets is readable by the owner alone.
fn private_stage(to: &Path, bytes: &[u8], secret: bool) -> Result<PathBuf, String> {
    #[cfg(unix)]
    let perms = secret.then(|| std::os::unix::fs::PermissionsExt::from_mode(0o600));
    #[cfg(not(unix))]
    let perms = {
        let _ = secret;
        None
    };
    crate::fileio::stage(to, perms, |f| std::io::Write::write_all(f, bytes)).map_err(|e| e.to_string())
}

/// Streamerz's own files from the snapshot: (file name, bytes), the settings' secrets put back.
pub fn streamerz_files(root: &Path, m: &Manifest, secrets: &[SecretValue]) -> Result<Vec<(String, Vec<u8>)>, String> {
    let mut out = Vec::new();
    for f in m.files.iter().filter(|f| f.role == "streamerz") {
        let name = f.path.rsplit('/').next().unwrap_or_default().to_owned();
        if !matches!(name.as_str(), "streamerz.json" | "community.json") {
            continue;
        }
        let mut bytes = store::read_object(root, f)?;
        let mine: Vec<&SecretValue> = secrets.iter().filter(|s| s.file == f.path).collect();
        if !mine.is_empty() {
            bytes = store::with_secrets(&f.path, bytes, &mine);
        }
        out.push((name, bytes));
    }
    Ok(out)
}

/// The OBS programs running now (their executables, when they can be known).
pub fn obs_processes() -> Vec<PathBuf> {
    #[cfg(target_os = "linux")]
    {
        let mut out = Vec::new();
        for e in std::fs::read_dir("/proc").into_iter().flatten().flatten() {
            let name = e.file_name();
            if !name.to_string_lossy().bytes().all(|b| b.is_ascii_digit()) {
                continue;
            }
            let comm = std::fs::read_to_string(e.path().join("comm")).unwrap_or_default();
            if comm.trim() == "obs" {
                out.push(std::fs::read_link(e.path().join("exe")).unwrap_or_else(|_| PathBuf::from("obs")));
            }
        }
        out
    }
    #[cfg(windows)]
    {
        let found = std::process::Command::new("tasklist")
            .args(["/FI", "IMAGENAME eq obs64.exe", "/NH"])
            .creation_flags_no_window()
            .output()
            .map(|o| {
                String::from_utf8_lossy(&o.stdout)
                    .to_ascii_lowercase()
                    .contains("obs64.exe")
            })
            // Not known: taken for open, so nothing it may hold is replaced.
            .unwrap_or(true);
        if found {
            vec![PathBuf::from("obs64.exe")]
        } else {
            Vec::new()
        }
    }
    #[cfg(target_os = "macos")]
    {
        let found = std::process::Command::new("pgrep")
            .args(["-x", "OBS"])
            .output()
            .is_ok_and(|o| o.status.success());
        if found {
            vec![PathBuf::from("OBS")]
        } else {
            Vec::new()
        }
    }
}

#[cfg(windows)]
trait NoWindow {
    fn creation_flags_no_window(&mut self) -> &mut Self;
}

#[cfg(windows)]
impl NoWindow for std::process::Command {
    fn creation_flags_no_window(&mut self) -> &mut Self {
        use std::os::windows::process::CommandExt;
        self.creation_flags(0x0800_0000)
    }
}

/// The command that starts this install of OBS.
pub fn start_command(install: &Install, places: &crate::agents::Places) -> std::process::Command {
    let mut cmd = match install.kind.as_str() {
        "flatpak" => {
            let mut c = std::process::Command::new("flatpak");
            c.args(["run", "com.obsproject.Studio"]);
            c
        }
        "snap" => {
            let mut c = std::process::Command::new("snap");
            c.args(["run", "obs-studio"]);
            c
        }
        "macos" => {
            let mut c = std::process::Command::new("open");
            c.args(["-a", "OBS"]);
            c
        }
        "portable" | "windows" => {
            let exe = install.exe.clone().unwrap_or_else(|| {
                let base =
                    std::env::var_os("ProgramFiles").map_or_else(|| PathBuf::from("C:\\Program Files"), PathBuf::from);
                base.join("obs-studio").join("bin").join("64bit").join("obs64.exe")
            });
            let mut c = std::process::Command::new(&exe);
            // OBS finds its own files from the folder it starts in.
            if let Some(dir) = exe.parent() {
                c.current_dir(dir);
            }
            c
        }
        _ => std::process::Command::new(places.find("obs").unwrap_or_else(|| PathBuf::from("obs"))),
    };
    cmd.stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    cmd
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::obs_setup::inventory::tests::fake_obs;
    use crate::obs_setup::store::{Kind, StreamerzPart};
    use crate::obs_setup::tests::scratch;

    fn backed_up(d: &Path) -> (crate::agents::Places, Tokens, Manifest, PathBuf) {
        let p = fake_obs(d);
        let inv = inventory::read(&p);
        let tokens = Tokens::here(&p, &inv.install.as_ref().unwrap().root);
        let store = d.join("store");
        let m = store::make(
            &store,
            &inv,
            &tokens,
            StreamerzPart::default(),
            Kind::Manual,
            "",
            1_765_620_000,
        )
        .unwrap();
        (p, tokens, m, store)
    }

    #[test]
    fn windows_media_separators_do_not_change_a_collection() {
        for (path, expected) in [
            (r"C:\Scenes\media/intro.mp4", "C:/Scenes/media/intro.mp4"),
            (r"\\server\share\frame.png", "//server/share/frame.png"),
            (r"/home/user/a\b.png", r"/home/user/a\b.png"),
            (r"file:///C:/a\b", r"file:///C:/a\b"),
        ] {
            let mut value = Value::String(path.into());
            normalize_windows_reference(&mut value);
            assert_eq!(value, expected);
        }
    }

    #[test]
    fn an_unchanged_setup_has_nothing_to_restore() {
        let d = scratch("restore-same");
        let (p, tokens, m, store) = backed_up(&d);
        let plan = plan(&store, &m, &inventory::read(&p), &tokens, Some(&["inter".into()])).unwrap();
        assert!(plan.nothing_for_obs(), "{:?}", plan.writes);
        assert_eq!(plan.collections[0].status, "same");
        assert_eq!(plan.profiles[0].status, "same");
        assert!(plan.moved.is_empty() && plan.kept.is_empty() && plan.fonts_missing.is_empty());
        assert_eq!(plan.secrets, 4);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn a_lost_setup_comes_back_whole_with_its_secrets() {
        let d = scratch("restore-lost");
        let (p, tokens, m, store) = backed_up(&d);
        let root = p.config.join("obs-studio");
        let secrets = store::secrets(&store, &m).unwrap();
        // The whole OBS folder and the pictures are gone.
        std::fs::remove_dir_all(&root).unwrap();
        std::fs::remove_dir_all(p.home.join("Pictures")).unwrap();
        std::fs::remove_dir_all(p.home.join("Overlays")).unwrap();
        let plan = plan(&store, &m, &inventory::read(&p), &tokens, Some(&[])).unwrap();
        assert_eq!(plan.collections[0].status, "new");
        assert_eq!(
            plan.fonts_missing,
            vec![Font {
                face: "Inter".into(),
                style: "Bold".into()
            }]
        );
        assert!(plan.moved.is_empty());
        let written = apply(&store, &m, &plan, &secrets).unwrap();
        assert_eq!(written, plan.writes.len());
        assert_eq!(
            std::fs::read(p.home.join("Pictures/frame.png")).unwrap(),
            b"\x89PNG fake picture"
        );
        assert!(p.home.join("Overlays/alerts/img/a.png").is_file());
        let service = std::fs::read_to_string(root.join("basic/profiles/Main/service.json")).unwrap();
        assert!(service.contains("live_secret_key"));
        let ini = std::fs::read_to_string(root.join("basic/profiles/Main/basic.ini")).unwrap();
        assert!(ini.contains("Token=tok-secret"));
        assert!(
            std::fs::read_to_string(root.join("plugin_config/obs-websocket/config.json"))
                .unwrap()
                .contains("ws-secret")
        );
        // And it is the same setup again.
        let again = super::plan(&store, &m, &inventory::read(&p), &tokens, None).unwrap();
        assert!(again.nothing_for_obs(), "{:?}", again.writes);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn user_files_that_changed_are_never_overwritten() {
        let d = scratch("restore-changed");
        let (p, tokens, m, store) = backed_up(&d);
        let root = p.config.join("obs-studio");
        let frame = p.home.join("Pictures/frame.png");
        std::fs::write(&frame, b"the user's new picture").unwrap();
        std::fs::write(p.home.join("Overlays/alerts/img/a.png"), b"changed too").unwrap();
        // The collection was changed too, and a profile setting.
        let scene = root.join("basic/scenes/Main.json");
        let mut json: Value = serde_json::from_slice(&std::fs::read(&scene).unwrap()).unwrap();
        json["current_scene"] = "Other".into();
        std::fs::write(&scene, serde_json::to_vec(&json).unwrap()).unwrap();
        let ws = root.join("plugin_config/obs-websocket/config.json");
        std::fs::write(&ws, r#"{"server_enabled":false,"server_password":"new"}"#).unwrap();
        let secrets = store::secrets(&store, &m).unwrap();
        let plan = plan(&store, &m, &inventory::read(&p), &tokens, None).unwrap();
        let c = &plan.collections[0];
        assert_eq!((c.status, c.to.as_str()), ("renamed", "Main (restored)"));
        assert_eq!(plan.kept, vec![ws.clone()]);
        let assets = p.home.join("Documents/Streamerz/OBS/Main");
        assert!(plan.moved.contains(&Moved {
            was: "{PICTURES}/frame.png".into(),
            to: assets.join("frame.png")
        }));
        assert!(plan.moved.contains(&Moved {
            was: "{HOME}/Overlays/alerts".into(),
            to: assets.join("alerts")
        }));
        apply(&store, &m, &plan, &secrets).unwrap();
        assert_eq!(std::fs::read(&frame).unwrap(), b"the user's new picture");
        assert_eq!(
            std::fs::read(assets.join("frame.png")).unwrap(),
            b"\x89PNG fake picture"
        );
        assert!(assets.join("alerts/index.html").is_file() && assets.join("alerts/img/a.png").is_file());
        assert!(std::fs::read_to_string(&ws).unwrap().contains("\"new\""));
        let restored: Value =
            serde_json::from_slice(&std::fs::read(root.join("basic/scenes/Main (restored).json")).unwrap()).unwrap();
        assert_eq!(restored["name"], "Main (restored)");
        assert_eq!(
            restored["sources"][0]["settings"]["file"],
            slashed(&assets.join("frame.png"))
        );
        assert_eq!(
            restored["sources"][1]["settings"]["local_file"],
            slashed(&assets.join("alerts/index.html"))
        );
        // The user's own collection is as they left it.
        assert_eq!(
            serde_json::from_slice::<Value>(&std::fs::read(&scene).unwrap()).unwrap(),
            json
        );
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn a_failed_write_leaves_nothing_behind() {
        let d = scratch("restore-fail");
        let (p, tokens, m, store) = backed_up(&d);
        std::fs::remove_dir_all(p.home.join("Pictures")).unwrap();
        std::fs::remove_dir_all(p.home.join("Videos")).unwrap();
        let plan = plan(&store, &m, &inventory::read(&p), &tokens, None).unwrap();
        assert_eq!(plan.writes.len(), 2);
        // The stinger's stored copy is damaged: the picture isn't written either.
        let webm = m.entry("{VIDEOS}/stinger.webm").unwrap();
        let object = store.join("objects").join(&webm.hash[..2]).join(&webm.hash);
        std::fs::write(&object, vec![1u8; 300_000]).unwrap();
        assert!(apply(&store, &m, &plan, &[]).is_err());
        assert!(!p.home.join("Pictures/frame.png").exists());
        assert!(!p.home.join("Videos/stinger.webm").exists());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn names_and_versions() {
        assert_eq!(restored_name("Main", &|n| n == "Main (restored)"), "Main (restored 2)");
        assert!(older("30.2.3", "31.0.0") && !older("33.0.3", "33.0.1"));
        assert!(same_settings("a.json", br#"{"a":1,"b":2}"#, br#"{ "b": 2, "a": 1 }"#));
        assert!(same_settings("a.ini", b"[A]\r\nx=1\n", b"[A]\nx=1\n\n"));
    }
}

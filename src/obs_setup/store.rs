//! Snapshots of the setup, kept beside Streamerz's settings in `setup-backups`:
//!
//! ```text
//! objects/ab/abcdef...(.z)   each file once, named by the SHA-256 of its content; `.z` is deflated
//! index.json.gz              path, size and modified time -> object, so unchanged files aren't read again
//! snapshots/<id>.json.gz     one manifest per snapshot, complete on its own
//! secrets/<id>.bin           that snapshot's secrets, protected for this computer (see secrets.rs)
//! ```
//!
//! Files stream through one buffer: nothing is held whole in memory but small settings files.

use super::inventory::{self, Current, Font, Inventory, PluginNeed};
use super::{Install, Tokens};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

const BUFFER: usize = 64 * 1024;
pub const FORMAT: &str = "streamerz-setup";

/// What made a snapshot.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    #[default]
    Manual,
    /// The setup as it was before a restore.
    Restore,
}

/// One stored file.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Entry {
    /// Where it was, as a token path.
    pub path: String,
    /// obs.collection, obs.profile, obs.config, asset, font or streamerz.
    pub role: String,
    pub hash: String,
    pub size: u64,
    pub deflated: bool,
    /// The folder it came with (a local page's own folder), which is restored together.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    /// For a font file: the face the scenes ask for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub face: Option<String>,
}

/// A setting of a collection that points at a file.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Ref {
    /// Its JSON pointer in the collection.
    pub ptr: String,
    /// The file or folder, as a token path.
    pub file: String,
    /// Written as a `file://` URL.
    #[serde(default)]
    pub url: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct CollectionPart {
    pub name: String,
    pub file: String,
    pub format: u64,
    pub refs: Vec<Ref>,
    #[serde(default)]
    pub fonts: Vec<Font>,
    #[serde(default)]
    pub needs: Vec<PluginNeed>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ProfilePart {
    pub name: String,
    pub dir: String,
}

/// Where a kept secret goes back, never its value.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct SecretPlace {
    pub file: String,
    pub at: String,
    pub what: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ObsPart {
    pub install: Install,
    pub version: Option<String>,
    pub current: Current,
    #[serde(default)]
    pub modules: Vec<String>,
}

/// One snapshot: everything needed to restore it, with no other snapshot.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Manifest {
    pub format: String,
    pub version: u32,
    #[serde(default)]
    pub id: String,
    pub made: i64,
    pub kind: Kind,
    /// Empty on older full backups.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub kinds: Vec<String>,
    #[serde(default)]
    pub label: String,
    pub streamerz: String,
    pub os: String,
    pub obs: Option<ObsPart>,
    /// This computer's places when it was made.
    pub tokens: Tokens,
    pub files: Vec<Entry>,
    pub collections: Vec<CollectionPart>,
    pub profiles: Vec<ProfilePart>,
    pub secrets: Vec<SecretPlace>,
}

impl Manifest {
    /// Its files' size together, as they were.
    pub fn size(&self) -> u64 {
        self.files.iter().map(|f| f.size).sum()
    }

    pub fn entry(&self, path: &str) -> Option<&Entry> {
        self.files.iter().find(|f| f.path == path)
    }
}

/// A secret kept with a snapshot.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct SecretValue {
    pub file: String,
    pub at: String,
    pub value: String,
}

/// Streamerz's own files as the running app has them, secrets taken out (they are in `secrets`).
#[derive(Clone, Debug, Default)]
pub struct StreamerzPart {
    pub kinds: Vec<String>,
    pub assets: Vec<PathBuf>,
    pub files: Vec<(PathBuf, Vec<u8>)>,
    pub secrets: Vec<SecretValue>,
}

/// Where setup snapshots are kept.
pub fn root() -> PathBuf {
    crate::config_path().with_file_name("setup-backups")
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
struct Seen {
    size: u64,
    secs: u64,
    nanos: u32,
    hash: String,
    deflated: bool,
}

/// The object store: puts files in, once each.
pub struct Store {
    root: PathBuf,
    index: HashMap<String, Seen>,
    buf: Vec<u8>,
    /// Objects newly written by this run, with their stored size.
    pub written: u64,
}

/// Files that don't get smaller: stored as they are.
fn compressed(path: &Path) -> bool {
    let ext = path
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase();
    matches!(
        ext.as_str(),
        "png"
            | "jpg"
            | "jpeg"
            | "gif"
            | "webp"
            | "avif"
            | "mp4"
            | "webm"
            | "mkv"
            | "mov"
            | "m4v"
            | "avi"
            | "flv"
            | "mp3"
            | "ogg"
            | "opus"
            | "flac"
            | "m4a"
            | "aac"
            | "woff"
            | "woff2"
            | "zip"
            | "gz"
            | "7z"
            | "jxl"
            | "heic"
    )
}

pub(super) fn object_path(root: &Path, hash: &str, deflated: bool) -> PathBuf {
    let dir = root.join("objects").join(&hash[..2.min(hash.len())]);
    dir.join(if deflated { format!("{hash}.z") } else { hash.to_owned() })
}

fn private_dir(dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
    }
    Ok(())
}

fn gunzip_json<T: serde::de::DeserializeOwned>(path: &Path) -> Option<T> {
    let file = std::fs::File::open(path).ok()?;
    serde_json::from_reader(std::io::BufReader::new(flate2::read::GzDecoder::new(file))).ok()
}

fn gzip_json(path: &Path, value: &impl Serialize) -> Result<(), String> {
    let fail = |e: std::io::Error| format!("{}: {e}", path.display());
    crate::fileio::make_parent(path).map_err(fail)?;
    crate::fileio::replace(path, None, |f| {
        let mut z = flate2::write::GzEncoder::new(std::io::BufWriter::new(f), flate2::Compression::default());
        serde_json::to_writer(&mut z, value)?;
        z.finish()?.flush()
    })
    .map_err(fail)
}

impl Store {
    pub fn open(root: &Path) -> Result<Store, String> {
        private_dir(root)?;
        Ok(Store {
            root: root.to_path_buf(),
            index: gunzip_json(&root.join("index.json.gz")).unwrap_or_default(),
            buf: vec![0; BUFFER],
            written: 0,
        })
    }

    /// The hash of the file at `path` when the index has seen it as it is now.
    pub fn known_hash(&self, path: &Path, meta: &std::fs::Metadata) -> Option<String> {
        let seen = self.index.get(path.to_string_lossy().as_ref())?;
        let (secs, nanos) = meta
            .modified()
            .ok()
            .and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or((0, 0), |d| (d.as_secs(), d.subsec_nanos()));
        (seen.size == meta.len() && seen.secs == secs && seen.nanos == nanos).then(|| seen.hash.clone())
    }

    /// Stores the file at `path` (unless the index says it's unchanged): its hash, size and whether
    /// it's deflated.
    pub fn put_file(&mut self, path: &Path) -> Result<(String, u64, bool), String> {
        let fail = |e: std::io::Error| format!("{}: {e}", path.display());
        let meta = std::fs::metadata(path).map_err(fail)?;
        let (secs, nanos) = meta
            .modified()
            .ok()
            .and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or((0, 0), |d| (d.as_secs(), d.subsec_nanos()));
        let key = path.to_string_lossy().into_owned();
        if let Some(seen) = self.index.get(&key) {
            let same = seen.size == meta.len() && seen.secs == secs && seen.nanos == nanos;
            if same && object_path(&self.root, &seen.hash, seen.deflated).is_file() {
                return Ok((seen.hash.clone(), seen.size, seen.deflated));
            }
        }
        // First the hash: a file already stored under another name is not written again.
        let mut hasher = Sha256::new();
        let mut size = 0u64;
        let mut file = std::fs::File::open(path).map_err(fail)?;
        loop {
            let n = file.read(&mut self.buf).map_err(fail)?;
            if n == 0 {
                break;
            }
            size += n as u64;
            hasher.update(&self.buf[..n]);
        }
        let hash = crate::fmt::hex(&hasher.finalize());
        let deflated = !compressed(path);
        let object = object_path(&self.root, &hash, deflated);
        if !object.is_file() {
            let mut file = std::fs::File::open(path).map_err(fail)?;
            let buf = &mut self.buf;
            let stored = write_object(&object, deflated, |out| loop {
                let n = file.read(buf)?;
                if n == 0 {
                    return Ok(());
                }
                out.write_all(&buf[..n])?;
            })?;
            self.written += stored;
        }
        self.index.insert(
            key,
            Seen {
                size,
                secs,
                nanos,
                hash: hash.clone(),
                deflated,
            },
        );
        Ok((hash, size, deflated))
    }

    /// Stores `bytes` (small settings files, read whole already).
    pub fn put_bytes(&mut self, bytes: &[u8], deflate: bool) -> Result<(String, u64, bool), String> {
        let hash = crate::fmt::hex(&Sha256::digest(bytes));
        let object = object_path(&self.root, &hash, deflate);
        if !object.is_file() {
            self.written += write_object(&object, deflate, |out| out.write_all(bytes))?;
        }
        Ok((hash, bytes.len() as u64, deflate))
    }

    fn save_index(&mut self, keep: &dyn Fn(&str) -> bool) -> Result<(), String> {
        let root = self.root.clone();
        self.index
            .retain(|_, s| keep(&s.hash) && object_path(&root, &s.hash, s.deflated).is_file());
        gzip_json(&self.root.join("index.json.gz"), &self.index)
    }
}

/// Writes an object whole or not at all; its size on disk.
fn write_object(
    object: &Path,
    deflate: bool,
    fill: impl FnOnce(&mut dyn Write) -> std::io::Result<()>,
) -> Result<u64, String> {
    let fail = |e: std::io::Error| format!("{}: {e}", object.display());
    crate::fileio::make_parent(object).map_err(fail)?;
    crate::fileio::replace(object, None, |f| {
        let mut w = std::io::BufWriter::with_capacity(BUFFER, f);
        if deflate {
            let mut z = flate2::write::DeflateEncoder::new(&mut w, flate2::Compression::default());
            fill(&mut z)?;
            z.finish()?;
        } else {
            fill(&mut w)?;
        }
        w.flush()
    })
    .map_err(fail)?;
    Ok(std::fs::metadata(object).map(|m| m.len()).unwrap_or(0))
}

/// Copies an object's content into `out`, checking it is what was stored.
pub fn copy_object(root: &Path, entry: &Entry, out: &mut dyn Write) -> Result<(), String> {
    let object = object_path(root, &entry.hash, entry.deflated);
    copy_file(&object, entry, out)
}

pub(super) fn verify_file(object: &Path, entry: &Entry) -> Result<(), String> {
    copy_file(object, entry, &mut std::io::sink())
}

fn copy_file(object: &Path, entry: &Entry, out: &mut dyn Write) -> Result<(), String> {
    let fail = |e: std::io::Error| format!("{}: {e}", object.display());
    let file = std::fs::File::open(object).map_err(fail)?;
    let mut read: Box<dyn Read> = if entry.deflated {
        Box::new(flate2::read::DeflateDecoder::new(std::io::BufReader::new(file)))
    } else {
        Box::new(file)
    };
    let mut buf = vec![0; BUFFER];
    let mut hasher = Sha256::new();
    let mut size = 0u64;
    loop {
        let n = read.read(&mut buf).map_err(fail)?;
        if n == 0 {
            break;
        }
        size += n as u64;
        hasher.update(&buf[..n]);
        out.write_all(&buf[..n]).map_err(fail)?;
    }
    if size != entry.size || crate::fmt::hex(&hasher.finalize()) != entry.hash {
        return Err(format!("{}: damaged, its content doesn't match", entry.path));
    }
    Ok(())
}

/// An object's content (settings files), checked.
pub fn read_object(root: &Path, entry: &Entry) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(entry.size as usize);
    copy_object(root, entry, &mut out)?;
    Ok(out)
}

/// The SHA-256 of a file here, a buffer at a time.
pub fn hash_file(path: &Path) -> Option<String> {
    let mut file = std::fs::File::open(path).ok()?;
    let mut buf = vec![0; BUFFER];
    let mut hasher = Sha256::new();
    loop {
        let n = file.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Some(crate::fmt::hex(&hasher.finalize()))
}

/// Folders that are too wide to take whole for a page that sits in them.
fn too_wide(dir: &Path, tokens: &Tokens) -> bool {
    let t = tokens.tokenize(&super::slashed(dir));
    t.starts_with('{') && !t.contains('/') || dir.parent().is_none()
}

/// A settings file as stored: its secrets emptied, and where they were.
pub fn without_secrets(path: &Path, bytes: Vec<u8>) -> (Vec<u8>, Vec<(String, String)>) {
    let ext = path
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase();
    let Ok(text) = String::from_utf8(bytes.clone()) else {
        return (bytes, Vec::new());
    };
    match ext.as_str() {
        "json" => {
            let Ok(mut v) = serde_json::from_str::<serde_json::Value>(text.trim_start_matches('\u{feff}')) else {
                return (bytes, Vec::new());
            };
            let found = inventory::json_secrets(&mut v, true);
            if found.is_empty() {
                return (bytes, Vec::new());
            }
            let out = serde_json::to_vec_pretty(&v).unwrap_or(bytes);
            (out, found.into_iter().map(|(at, _, value)| (at, value)).collect())
        }
        "ini" => {
            let found = inventory::ini_secrets(&text);
            let mut out = text.clone();
            for (section, key, _) in &found {
                out = super::ini_set(&out, section, key, "");
            }
            (
                out.into_bytes(),
                found.into_iter().map(|(s, k, v)| (format!("{s}/{k}"), v)).collect(),
            )
        }
        _ => (bytes, Vec::new()),
    }
}

/// `bytes` of a settings file with its secrets put back.
pub fn with_secrets(path: &str, bytes: Vec<u8>, secrets: &[&SecretValue]) -> Vec<u8> {
    if secrets.is_empty() {
        return bytes;
    }
    let lower = path.to_ascii_lowercase();
    let Ok(text) = String::from_utf8(bytes.clone()) else {
        return bytes;
    };
    if lower.ends_with(".ini") {
        let mut out = text;
        for s in secrets {
            if let Some((section, key)) = s.at.split_once('/') {
                out = super::ini_set(&out, section, key, &s.value);
            }
        }
        return out.into_bytes();
    }
    let Ok(mut v) = serde_json::from_str::<serde_json::Value>(text.trim_start_matches('\u{feff}')) else {
        return bytes;
    };
    for s in secrets {
        if let Some(slot) = v.pointer_mut(&s.at) {
            *slot = serde_json::Value::String(s.value.clone());
        }
    }
    serde_json::to_vec_pretty(&v).unwrap_or(bytes)
}

/// What a snapshot run gathered.
struct Gather<'a> {
    store: Store,
    tokens: &'a Tokens,
    files: Vec<Entry>,
    secrets: Vec<SecretValue>,
}

impl Gather<'_> {
    fn has(&self, path: &str) -> bool {
        self.files.iter().any(|f| f.path == path)
    }

    fn file(&mut self, path: &Path, role: &str, group: Option<&str>) -> Result<String, String> {
        let token = self.tokens.tokenize(&super::slashed(path));
        if !self.has(&token) {
            let (hash, size, deflated) = self.store.put_file(path)?;
            self.files.push(Entry {
                path: token.clone(),
                role: role.into(),
                hash,
                size,
                deflated,
                group: group.map(str::to_owned),
                face: None,
            });
        }
        Ok(token)
    }

    /// A settings file: read whole, its secrets kept apart.
    fn settings(&mut self, path: &Path, role: &str) -> Result<(), String> {
        let token = self.tokens.tokenize(&super::slashed(path));
        if self.has(&token) {
            return Ok(());
        }
        let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let (bytes, found) = without_secrets(path, bytes);
        for (at, value) in found {
            self.secrets.push(SecretValue {
                file: token.clone(),
                at,
                value,
            });
        }
        let (hash, size, deflated) = self.store.put_bytes(&bytes, true)?;
        self.files.push(Entry {
            path: token,
            role: role.into(),
            hash,
            size,
            deflated,
            group: None,
            face: None,
        });
        Ok(())
    }
}

fn what(at: &str) -> String {
    let l = at.to_ascii_lowercase();
    if l.contains("password") {
        "password"
    } else if l.ends_with("key") {
        "stream key"
    } else {
        "login"
    }
    .into()
}

/// Makes a snapshot of the OBS setup `inv` found and of Streamerz's own files, in `root`.
pub fn make(
    root: &Path,
    inv: &Inventory,
    tokens: &Tokens,
    streamerz: StreamerzPart,
    kind: Kind,
    label: &str,
    made: i64,
) -> Result<Manifest, String> {
    let mut g = Gather {
        store: Store::open(root)?,
        tokens,
        files: Vec::new(),
        secrets: Vec::new(),
    };
    let selected = |name: &str| streamerz.kinds.is_empty() || streamerz.kinds.iter().any(|k| k == name);
    let mut collections = Vec::new();
    let fonts_dir = tokens.resolve("{FONTS}").unwrap_or_default();
    for c in &inv.collections {
        if selected("scenes") {
            g.file(&c.file, "obs.collection", None)?;
        } else if !selected("media") {
            continue;
        }
        let mut refs = Vec::new();
        for f in &c.files {
            let file = tokens.tokenize(&super::slashed(&f.path));
            refs.push(Ref {
                ptr: f.ptr.clone(),
                file: file.clone(),
                url: f.url,
            });
            if !selected("media") || !f.exists {
                continue;
            }
            // A local page brings its own folder (its pictures, scripts and styles sit beside it).
            let page_dir = (f.label == "Local page")
                .then(|| f.path.parent().map(Path::to_path_buf))
                .flatten()
                .filter(|d| !too_wide(d, tokens));
            let folder = if f.folder { Some(f.path.clone()) } else { page_dir };
            match folder {
                Some(dir) => {
                    let (members, cut) = inventory::walk(&dir, inventory::FOLDER_FILES, inventory::FOLDER_BYTES);
                    if cut && !f.folder {
                        g.file(&f.path, "asset", None)?;
                        continue;
                    }
                    let group = tokens.tokenize(&super::slashed(&dir));
                    for m in members {
                        g.file(&m, "asset", Some(&group))?;
                    }
                }
                None => {
                    g.file(&f.path, "asset", None)?;
                }
            }
        }
        for font in c.fonts.iter().filter(|_| selected("media")) {
            if let Some(file) = inventory::user_font_file(font, &fonts_dir) {
                let token = g.file(&file, "font", None)?;
                if let Some(e) = g.files.iter_mut().find(|e| e.path == token) {
                    e.face = Some(font.face.clone());
                }
            }
        }
        if !selected("scenes") {
            continue;
        }
        collections.push(CollectionPart {
            name: c.name.clone(),
            file: tokens.tokenize(&super::slashed(&c.file)),
            format: c.format,
            refs,
            fonts: c.fonts.clone(),
            needs: inv
                .plugins
                .iter()
                .filter(|p| c.needs.contains(&p.id))
                .cloned()
                .collect(),
        });
    }
    let mut profiles = Vec::new();
    for p in inv.profiles.iter().filter(|_| selected("profiles")) {
        for f in &p.files {
            g.settings(f, "obs.profile")?;
        }
        profiles.push(ProfilePart {
            name: p.name.clone(),
            dir: tokens.tokenize(&super::slashed(&p.dir)),
        });
    }
    for f in inv.plugin_files.iter().filter(|_| selected("profiles")) {
        g.settings(f, "obs.config")?;
    }
    for path in &streamerz.assets {
        g.file(path, "asset", None)?;
    }
    for (path, bytes) in &streamerz.files {
        let (hash, size, deflated) = g.store.put_bytes(bytes, true)?;
        g.files.push(Entry {
            path: tokens.tokenize(&super::slashed(path)),
            role: "streamerz".into(),
            hash,
            size,
            deflated,
            group: None,
            face: None,
        });
    }
    if g.files.is_empty() {
        return Err(crate::i18n::tr("obs_setup.empty").to_owned());
    }
    g.secrets.extend(streamerz.secrets);
    let id = free_id(root, made);
    let manifest = Manifest {
        format: FORMAT.into(),
        version: 1,
        id: id.clone(),
        made,
        kind,
        kinds: streamerz.kinds,
        label: label.into(),
        streamerz: crate::brand::VERSION.into(),
        os: std::env::consts::OS.into(),
        obs: inv.install.as_ref().map(|install| ObsPart {
            install: install.clone(),
            version: inv.version.clone(),
            current: inv.current.clone(),
            modules: inv.loaded_modules.clone(),
        }),
        tokens: tokens.clone(),
        files: g.files,
        collections,
        profiles,
        secrets: g
            .secrets
            .iter()
            .map(|s| SecretPlace {
                file: s.file.clone(),
                at: s.at.clone(),
                what: what(&s.at),
            })
            .collect(),
    };
    if !g.secrets.is_empty() {
        let bytes = serde_json::to_vec(&g.secrets).map_err(|e| e.to_string())?;
        crate::secrets::save_protected(&secrets_path(root, &id), &bytes)?;
    }
    gzip_json(&manifest_path(root, &id), &manifest)?;
    let kept = referenced(root);
    g.store.save_index(&|h| kept.contains(h))?;
    Ok(manifest)
}

/// Publish the downloaded manifest last. A partial transfer never appears in the list.
pub(super) fn publish(root: &Path, mut m: Manifest, secrets: &[SecretValue]) -> Result<Manifest, String> {
    m.id = free_id(root, m.made);
    if !secrets.is_empty() {
        let bytes = serde_json::to_vec(secrets).map_err(|e| e.to_string())?;
        crate::secrets::save_protected(&secrets_path(root, &m.id), &bytes)?;
    }
    gzip_json(&manifest_path(root, &m.id), &m)?;
    Ok(m)
}

fn manifest_path(root: &Path, id: &str) -> PathBuf {
    root.join("snapshots").join(format!("{id}.json.gz"))
}

fn secrets_path(root: &Path, id: &str) -> PathBuf {
    root.join("secrets").join(format!("{id}.bin"))
}

/// A name for a new snapshot: its local time, with a number when one was made the same second.
fn free_id(root: &Path, made: i64) -> String {
    let stamp = crate::fmt::date(&crate::fmt::local_time(made), "yyyyMMdd-HHmmss");
    let mut id = stamp.clone();
    let mut n = 1;
    while manifest_path(root, &id).exists() {
        n += 1;
        id = format!("{stamp}-{n}");
    }
    id
}

/// A snapshot id names a file directly in its folder, never another place.
fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() < 64 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// Every snapshot, newest first.
pub fn list(root: &Path) -> Vec<Manifest> {
    let Ok(rd) = std::fs::read_dir(root.join("snapshots")) else {
        return Vec::new();
    };
    let mut out: Vec<Manifest> = rd
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let id = name.strip_suffix(".json.gz")?.to_owned();
            let mut m: Manifest = gunzip_json(&e.path())?;
            (m.format == FORMAT).then(|| {
                m.id = id;
                m
            })
        })
        .collect();
    out.sort_by(|a, b| b.made.cmp(&a.made).then_with(|| b.id.cmp(&a.id)));
    out
}

pub fn get(root: &Path, id: &str) -> Result<Manifest, String> {
    if !valid_id(id) {
        return Err("no such setup backup".into());
    }
    let mut m: Manifest = gunzip_json(&manifest_path(root, id)).ok_or("no such setup backup")?;
    m.id = id.into();
    Ok(m)
}

/// A snapshot's secrets, opened with this computer's protection.
pub fn secrets(root: &Path, m: &Manifest) -> Result<Vec<SecretValue>, String> {
    if m.secrets.is_empty() {
        return Ok(Vec::new());
    }
    let bytes = crate::secrets::load_protected(&secrets_path(root, &m.id))?;
    serde_json::from_slice(&bytes).map_err(|e| e.to_string())
}

/// The objects some snapshot still names.
fn referenced(root: &Path) -> std::collections::HashSet<String> {
    list(root)
        .into_iter()
        .flat_map(|m| m.files.into_iter().map(|f| f.hash))
        .collect()
}

/// Deletes a snapshot, then every object no other snapshot names.
pub fn delete(root: &Path, id: &str) -> Result<(), String> {
    if !valid_id(id) || !manifest_path(root, id).is_file() {
        return Err("no such setup backup".into());
    }
    std::fs::remove_file(manifest_path(root, id)).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file(secrets_path(root, id));
    let kept = referenced(root);
    if let Ok(rd) = std::fs::read_dir(root.join("objects")) {
        for dir in rd.flatten() {
            for obj in std::fs::read_dir(dir.path()).into_iter().flatten().flatten() {
                let name = obj.file_name().to_string_lossy().into_owned();
                let hash = name.trim_end_matches(".z");
                if !kept.contains(hash) {
                    let _ = std::fs::remove_file(obj.path());
                }
            }
            let _ = std::fs::remove_dir(dir.path());
        }
    }
    if let Ok(mut store) = Store::open(root) {
        let _ = store.save_index(&|h| kept.contains(h));
    }
    Ok(())
}

/// A snapshot for MCP and the page: no paths of secrets' values, only counts and names.
pub fn summary(m: &Manifest) -> serde_json::Value {
    serde_json::json!({
        "id": m.id, "made": m.made, "kind": m.kind, "kinds": m.kinds, "label": m.label, "streamerz": m.streamerz,
        "obs": m.obs.as_ref().map(|o| serde_json::json!({"install": o.install.kind, "version": o.version})),
        "collections": m.collections.iter().map(|c| &c.name).collect::<Vec<_>>(),
        "profiles": m.profiles.iter().map(|p| &p.name).collect::<Vec<_>>(),
        "files": m.files.len(), "size": m.size(),
        "secrets": m.secrets.iter().map(|s| serde_json::json!({"file": s.file, "what": s.what})).collect::<Vec<_>>(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::obs_setup::inventory::tests::fake_obs;
    use crate::obs_setup::tests::scratch;

    pub fn snapshot(d: &Path) -> (crate::agents::Places, Tokens, Manifest) {
        let p = fake_obs(d);
        let inv = inventory::read(&p);
        let tokens = Tokens::here(&p, &inv.install.as_ref().unwrap().root);
        let streamerz = StreamerzPart {
            kinds: vec![],
            assets: vec![],
            files: vec![(
                d.join("streamerz-config/streamerz.json"),
                br#"{"locale":"en"}"#.to_vec(),
            )],
            secrets: vec![SecretValue {
                file: "{STREAMERZ_CONFIG}/streamerz.json".into(),
                at: "/twitch/token".into(),
                value: "s-secret".into(),
            }],
        };
        let m = make(
            &d.join("store"),
            &inv,
            &tokens,
            streamerz,
            Kind::Manual,
            "",
            1_765_620_000,
        )
        .unwrap();
        (p, tokens, m)
    }

    #[test]
    fn a_snapshot_keeps_each_file_once_with_tokens_and_no_secret_in_the_clear() {
        let d = scratch("store");
        let (p, _, m) = snapshot(&d);
        let store = d.join("store");
        let paths: Vec<&str> = m.files.iter().map(|f| f.path.as_str()).collect();
        assert!(paths.contains(&"{OBS_CONFIG}/basic/scenes/Main.json"), "{paths:?}");
        assert!(paths.contains(&"{PICTURES}/frame.png"), "{paths:?}");
        assert!(paths.contains(&"{VIDEOS}/stinger.webm"), "{paths:?}");
        // The local page came with its whole folder.
        assert!(paths.contains(&"{HOME}/Overlays/alerts/img/a.png"), "{paths:?}");
        assert!(!paths.iter().any(|p| p.contains("obs-browser")), "{paths:?}");
        let c = &m.collections[0];
        let frame = c.refs.iter().find(|r| r.file == "{PICTURES}/frame.png").unwrap();
        assert_eq!(frame.ptr, "/sources/0/settings/file");
        // Media stored as it is, text deflated.
        let webm = m.entry("{VIDEOS}/stinger.webm").unwrap();
        assert!(!webm.deflated && object_path(&store, &webm.hash, false).is_file());
        let scene = m.entry("{OBS_CONFIG}/basic/scenes/Main.json").unwrap();
        assert!(scene.deflated);
        // Nothing in the store holds a secret in the clear.
        let (files, _) = inventory::walk(&store, 10_000, u64::MAX);
        for f in files {
            let mut bytes = std::fs::read(&f).unwrap();
            if f.extension().is_some_and(|e| e == "z") {
                let mut out = Vec::new();
                flate2::read::DeflateDecoder::new(&bytes[..])
                    .read_to_end(&mut out)
                    .unwrap();
                bytes = out;
            }
            if f.to_string_lossy().ends_with(".gz") {
                let mut out = Vec::new();
                flate2::read::GzDecoder::new(&bytes[..]).read_to_end(&mut out).unwrap();
                bytes = out;
            }
            let text = String::from_utf8_lossy(&bytes);
            for secret in ["tok-secret", "ref-secret", "live_secret_key", "ws-secret", "s-secret"] {
                assert!(!text.contains(secret), "{secret} in {}", f.display());
            }
        }
        // The secrets come back with this computer's protection.
        let kept = secrets(&store, &m).unwrap();
        let values: Vec<&str> = kept.iter().map(|s| s.value.as_str()).collect();
        for secret in ["tok-secret", "ref-secret", "live_secret_key", "ws-secret", "s-secret"] {
            assert!(values.contains(&secret), "{values:?}");
        }
        drop(p);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn unchanged_files_are_not_read_again_and_deleting_sweeps_objects() {
        let d = scratch("store-again");
        let (p, tokens, first) = snapshot(&d);
        let store = d.join("store");
        let inv = inventory::read(&p);
        // Same size and time but other bytes: the index says unchanged, so it isn't read.
        let webm = p.home.join("Videos/stinger.webm");
        let time = std::fs::metadata(&webm).unwrap().modified().unwrap();
        std::fs::write(&webm, vec![9u8; 300_000]).unwrap();
        std::fs::File::options()
            .write(true)
            .open(&webm)
            .unwrap()
            .set_modified(time)
            .unwrap();
        let second = make(
            &store,
            &inv,
            &tokens,
            StreamerzPart::default(),
            Kind::Manual,
            "",
            1_765_620_100,
        )
        .unwrap();
        assert_eq!(
            first.entry("{VIDEOS}/stinger.webm").unwrap().hash,
            second.entry("{VIDEOS}/stinger.webm").unwrap().hash
        );
        // A changed time is read again.
        std::fs::write(&webm, vec![8u8; 300_001]).unwrap();
        let third = make(
            &store,
            &inv,
            &tokens,
            StreamerzPart::default(),
            Kind::Manual,
            "",
            1_765_620_200,
        )
        .unwrap();
        let new = third.entry("{VIDEOS}/stinger.webm").unwrap().clone();
        assert_ne!(new.hash, first.entry("{VIDEOS}/stinger.webm").unwrap().hash);
        assert_eq!(list(&store).len(), 3);
        assert_eq!(list(&store)[0].id, third.id);
        delete(&store, &first.id).unwrap();
        delete(&store, &second.id).unwrap();
        assert!(!object_path(&store, &first.entry("{VIDEOS}/stinger.webm").unwrap().hash, false).exists());
        assert!(object_path(&store, &new.hash, false).is_file());
        assert!(delete(&store, "../x").is_err() && get(&store, "../x").is_err());
        // A damaged object is refused when read.
        std::fs::write(object_path(&store, &new.hash, false), b"bad").unwrap();
        assert!(read_object(&store, &new).is_err());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn secrets_go_back_where_they_were() {
        let ini = "[General]\nName=Main\n[Twitch]\nToken=abc\n";
        let (bytes, found) = without_secrets(Path::new("basic.ini"), ini.as_bytes().to_vec());
        assert_eq!(
            String::from_utf8_lossy(&bytes),
            "[General]\nName=Main\n[Twitch]\nToken=\n"
        );
        let values: Vec<SecretValue> = found
            .into_iter()
            .map(|(at, value)| SecretValue {
                file: "x/basic.ini".into(),
                at,
                value,
            })
            .collect();
        let back = with_secrets("x/basic.ini", bytes, &values.iter().collect::<Vec<_>>());
        assert_eq!(String::from_utf8_lossy(&back), ini);
        let json = br#"{"settings":{"key":"k1","server":"s"}}"#.to_vec();
        let (bytes, found) = without_secrets(Path::new("service.json"), json);
        assert_eq!(found, vec![("/settings/key".to_owned(), "k1".to_owned())]);
        let values = [SecretValue {
            file: "service.json".into(),
            at: "/settings/key".into(),
            value: "k1".into(),
        }];
        let back: serde_json::Value = serde_json::from_slice(&with_secrets(
            "a/service.json",
            bytes,
            &values.iter().collect::<Vec<_>>(),
        ))
        .unwrap();
        assert_eq!(back["settings"]["key"], "k1");
    }
}

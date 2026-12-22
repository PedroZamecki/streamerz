//! Add-ons: the parts of Streamerz that run in another program (the OBS module, the browser extension).
//! Each has its own repository and releases. This finds the newest release that fits this Streamerz,
//! downloads it and checks it; putting it in place belongs to `obs_setup::module` and `tiktok_bridge`.
//!
//! Nothing here trusts the network: a release counts only when its `SHA256SUMS` is signed by a key
//! pinned for that repository, and every file read later is checked against it again.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    cell::RefCell,
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

pub struct Addon {
    pub id: &'static str,
    repo: &'static str,
    /// What its release tags start with, before the version.
    tag: &'static str,
    /// The version of its requests this Streamerz speaks.
    protocol: u64,
}

pub const OBS: Addon = Addon {
    id: "obs-module",
    repo: "PedroZamecki/streamerz-obs",
    tag: "v",
    protocol: 2,
};
pub const BROWSER: Addon = Addon {
    id: "browser-extension",
    repo: crate::tiktok_bridge::EXTENSION_REPO,
    tag: "tiktok-extension-v",
    protocol: 2,
};
pub const ALL: [&Addon; 2] = [&OBS, &BROWSER];

const KEYS: &str = include_str!("../assets/component-keys.json");
const MANIFEST: &str = "component.json";
const SUMS: &str = "SHA256SUMS";
const SIGNATURE: &str = "SHA256SUMS.sig";
const API: &str = "https://api.github.com/repos";
/// The largest manifest or checksum list, and the largest file, taken.
const SMALL: usize = 16 * 1024;
const LARGE: u64 = 16 << 20;
/// How many releases are looked at for one that fits.
const LOOKED_AT: usize = 5;
/// The waits before a request that failed on the way is made again.
const RETRY: [u64; 2] = if cfg!(test) { [0, 0] } else { [1, 4] };

/// `component.json` of a release: what it is, what it needs and its files.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Manifest {
    schema: u64,
    id: String,
    pub version: String,
    /// Names this exact build, as the add-on itself says it when it runs.
    pub build: String,
    protocol: Range,
    desktop: Minimum,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub obs: Option<Obs>,
    files: Vec<File>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Range {
    min: u64,
    max: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Minimum {
    min: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Obs {
    pub min: String,
    pub max_major: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct File {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    os: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    arch: Option<String>,
    /// Which browser it is for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    target: Option<String>,
    name: String,
    size: u64,
    sha256: String,
}

impl File {
    /// Whether this computer can use it.
    fn here(&self) -> bool {
        let is = |want: &Option<String>, have: &str| want.as_deref().is_none_or(|want| want == have);
        is(&self.os, std::env::consts::OS) && is(&self.arch, std::env::consts::ARCH)
    }
}

fn version(v: &str) -> Option<(u64, u64, u64)> {
    let mut parts = v.split('.').map(|n| n.parse::<u64>().ok());
    let version = (parts.next()??, parts.next()??, parts.next()??);
    parts.next().is_none().then_some(version)
}

/// A file name of a release, never a path.
fn plain_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 80
        && !name.starts_with('.')
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
}

fn sha256(data: &[u8]) -> String {
    crate::fmt::hex(&Sha256::digest(data))
}

impl Manifest {
    /// `component` when `sums`, signed by one of `keys`, lists it and it describes `addon`.
    fn signed(addon: &Addon, component: &[u8], sums: &[u8], signature: &[u8], keys: &str) -> Option<Self> {
        let keys: Value = serde_json::from_str(keys).ok()?;
        let keys = keys.get(addon.id)?.to_string();
        let listed = |name: &str| crate::update::signed_digest(sums, signature, name, &keys);
        if listed(MANIFEST)? != sha256(component) {
            return None;
        }
        let made: Self = serde_json::from_slice(component).ok()?;
        let sound = made.schema == 1
            && made.id == addon.id
            && version(&made.version).is_some()
            && !made.files.is_empty()
            && made.files.iter().all(|file| {
                plain_name(&file.name)
                    && (1..=LARGE).contains(&file.size)
                    && listed(&file.name).is_some_and(|sum| sum.eq_ignore_ascii_case(&file.sha256))
            });
        sound.then_some(made)
    }

    /// Whether this Streamerz can work with it, on this computer.
    fn fits(&self, addon: &Addon, desktop: &str) -> bool {
        let new_enough = match (version(desktop.trim_start_matches('v')), version(&self.desktop.min)) {
            (Some(have), Some(need)) => have >= need,
            // A development build is newer than every release.
            (None, Some(_)) => true,
            (_, None) => false,
        };
        new_enough
            && (self.protocol.min..=self.protocol.max).contains(&addon.protocol)
            && self.files.iter().any(File::here)
    }
}

/// A release kept on this computer.
#[derive(Clone, Debug, PartialEq)]
pub struct Package {
    pub manifest: Manifest,
    dir: PathBuf,
}

impl Package {
    /// Its file for this computer (and `target`, a browser), if it is still what was signed.
    pub fn file(&self, target: Option<&str>) -> Option<Vec<u8>> {
        let file = self
            .manifest
            .files
            .iter()
            .find(|file| file.here() && file.target.as_deref() == target)?;
        let data = fs::read(self.dir.join(&file.name)).ok()?;
        sha256(&data).eq_ignore_ascii_case(&file.sha256).then_some(data)
    }
}

/// Why an add-on could not be had, by what the person can do about it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    /// The release server can't be reached: it works again by itself.
    Offline,
    /// The download stopped.
    Download,
    /// The signature isn't ours.
    Signature,
    /// A file isn't the one signed.
    Mismatch,
    /// It can't be kept on this computer.
    Disk,
    /// No release fits this Streamerz.
    None,
}

impl Failure {
    pub fn id(self) -> &'static str {
        match self {
            Self::Offline => "offline",
            Self::Download => "download",
            Self::Signature => "signature",
            Self::Mismatch => "mismatch",
            Self::Disk => "disk",
            Self::None => "none",
        }
    }

    pub fn message(self) -> &'static str {
        crate::i18n::tr(match self {
            Self::Offline => "addons.failed.offline",
            Self::Download => "addons.failed.download",
            Self::Signature => "addons.failed.signature",
            Self::Mismatch => "addons.failed.mismatch",
            Self::Disk => "addons.failed.disk",
            Self::None => "addons.failed.none",
        })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Work {
    #[default]
    Idle,
    Checking,
    Downloading {
        done: u64,
        total: u64,
    },
    Failed(Failure),
}

/// What is known of an add-on's releases, as last seen.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct State {
    pub work: Work,
    /// The newest version that fits this Streamerz.
    pub latest: Option<String>,
    /// A newer one that needs a newer Streamerz: (its version, the Streamerz it needs).
    pub needs: Option<(String, String)>,
}

thread_local! {
    static STATES: RefCell<HashMap<&'static str, State>> = RefCell::new(HashMap::new());
}

pub fn state(addon: &Addon) -> State {
    STATES.with_borrow(|states| states.get(addon.id).cloned().unwrap_or_default())
}

fn update(addon: &Addon, change: impl FnOnce(&mut State)) {
    STATES.with_borrow_mut(|states| change(states.entry(addon.id).or_default()));
    crate::host::changed();
}

fn root() -> PathBuf {
    crate::default_config_path().with_file_name("addons")
}

/// The releases of `addon` kept on this computer that still verify and fit, newest first.
fn kept(root: &Path, addon: &Addon, keys: &str) -> Vec<Package> {
    let Ok(dirs) = fs::read_dir(root.join(addon.id)) else {
        return Vec::new();
    };
    let mut found: Vec<Package> = dirs
        .flatten()
        .filter_map(|entry| {
            let dir = entry.path();
            version(entry.file_name().to_str()?)?;
            let read = |name: &str| fs::read(dir.join(name)).ok().filter(|data| data.len() <= SMALL);
            let manifest = Manifest::signed(addon, &read(MANIFEST)?, &read(SUMS)?, &read(SIGNATURE)?, keys)?;
            (manifest.fits(addon, crate::brand::VERSION) && entry.file_name().to_str() == Some(&manifest.version))
                .then_some(Package { manifest, dir })
        })
        .collect();
    found.sort_by_key(|package| std::cmp::Reverse(version(&package.manifest.version)));
    found
}

/// The newest release of `addon` on this computer.
pub fn stored(addon: &Addon) -> Option<Package> {
    kept(&root(), addon, KEYS).into_iter().next()
}

/// The one before it, for going back.
pub fn previous(addon: &Addon) -> Option<Package> {
    kept(&root(), addon, KEYS).into_iter().nth(1)
}

/// A release that can be downloaded.
struct Offer {
    manifest: Manifest,
    raw: [(&'static str, Vec<u8>); 3],
    urls: HashMap<String, String>,
}

fn headers() -> [(String, String); 2] {
    [
        ("User-Agent".into(), "Streamerz".into()),
        ("Accept".into(), "application/vnd.github+json, */*".into()),
    ]
}

/// GETs something small, trying again when it fails on the way.
async fn small(url: &str, limit: usize) -> Result<Vec<u8>, Failure> {
    let mut tries = 0;
    loop {
        match crate::http::request("GET", url, &headers(), b"").await {
            Ok(reply) if reply.status == 200 && reply.body.len() <= limit => return Ok(reply.body),
            // Too many requests, or a server that will be back: worth another try. The rest isn't.
            Ok(reply) if reply.status != 429 && reply.status < 500 => return Err(Failure::Download),
            _ if tries < RETRY.len() => tokio::time::sleep(Duration::from_secs(RETRY[tries])).await,
            _ => return Err(Failure::Offline),
        }
        tries += 1;
    }
}

/// The newest release that fits, and a newer one that needs a newer Streamerz.
async fn newest(
    api: &str,
    addon: &Addon,
    keys: &str,
    desktop: &str,
) -> Result<(Option<Offer>, Option<(String, String)>), Failure> {
    let list = small(&format!("{api}/{}/releases?per_page=20", addon.repo), 1 << 20).await?;
    let list: Value = serde_json::from_slice(&list).map_err(|_| Failure::Offline)?;
    let mut releases: Vec<(_, HashMap<String, String>)> = list
        .as_array()
        .into_iter()
        .flatten()
        .filter(|release| release["draft"] != true && release["prerelease"] != true)
        .filter_map(|release| {
            let version = version(release["tag_name"].as_str()?.strip_prefix(addon.tag)?)?;
            let urls = release["assets"].as_array()?.iter().filter_map(|asset| {
                let (name, url) = (asset["name"].as_str()?, asset["browser_download_url"].as_str()?);
                Some((name.to_owned(), url.to_owned()))
            });
            Some((version, urls.collect()))
        })
        // Releases from before Streamerz placed them itself carry no manifest.
        .filter(|(_, urls): &(_, HashMap<String, String>)| urls.contains_key(MANIFEST))
        .collect();
    releases.sort_by_key(|(version, _)| std::cmp::Reverse(*version));
    let mut needs = None;
    for (tagged, urls) in releases.into_iter().take(LOOKED_AT) {
        let get = |name: &'static str| {
            let url = urls.get(name).cloned();
            async move { small(&url.ok_or(Failure::Signature)?, SMALL).await }
        };
        let (component, sums, signature) = (get(MANIFEST).await?, get(SUMS).await?, get(SIGNATURE).await?);
        // One that doesn't verify ends it: an older one is never taken quietly in its place.
        let manifest = Manifest::signed(addon, &component, &sums, &signature, keys)
            .filter(|made| version(&made.version) == Some(tagged))
            .ok_or(Failure::Signature)?;
        if manifest.fits(addon, desktop) {
            let raw = [(MANIFEST, component), (SUMS, sums), (SIGNATURE, signature)];
            return Ok((Some(Offer { manifest, raw, urls }), needs));
        }
        needs.get_or_insert((manifest.version, manifest.desktop.min));
    }
    Ok((None, needs))
}

/// Downloads what this computer needs of `offer` and keeps it, all or nothing.
async fn keep(root: &Path, addon: &Addon, offer: &Offer, mut progress: impl FnMut(u64, u64)) -> Result<(), Failure> {
    let home = root.join(addon.id);
    let part = home.join(format!(".{}", crate::engine::uuid()));
    fs::create_dir_all(&part).map_err(|_| Failure::Disk)?;
    let result = async {
        let files: Vec<&File> = offer.manifest.files.iter().filter(|file| file.here()).collect();
        let total: u64 = files.iter().map(|file| file.size).sum();
        let mut before = 0;
        progress(0, total);
        for file in files {
            let url = offer.urls.get(&file.name).ok_or(Failure::Download)?;
            let to = part.join(&file.name);
            let mut tries = 0;
            let got = loop {
                let got = crate::http::download_resumable(url, &headers(), &to, LARGE, |done, _| {
                    progress(before + done, total);
                    true
                })
                .await;
                match got {
                    Ok(got) if got.complete && matches!(got.status, 200 | 206) => break got,
                    _ if tries < RETRY.len() => tokio::time::sleep(Duration::from_secs(RETRY[tries])).await,
                    _ => return Err(Failure::Download),
                }
                tries += 1;
            };
            if got.len != file.size || !got.sha256.eq_ignore_ascii_case(&file.sha256) {
                return Err(Failure::Mismatch);
            }
            before += file.size;
        }
        for (name, data) in &offer.raw {
            fs::write(part.join(name), data).map_err(|_| Failure::Disk)?;
        }
        let dir = home.join(&offer.manifest.version);
        // The same version is there already only when it no longer verified.
        let _ = fs::remove_dir_all(&dir);
        fs::rename(&part, &dir).map_err(|_| Failure::Disk)
    }
    .await;
    if result.is_err() {
        let _ = fs::remove_dir_all(&part);
    }
    result
}

/// Forgets all but the two newest: the one in use and the one to go back to.
fn prune(root: &Path, addon: &Addon, keys: &str) {
    for old in kept(root, addon, keys).into_iter().skip(2) {
        let _ = fs::remove_dir_all(old.dir);
    }
}

/// Looks for a newer release. Nothing is downloaded.
pub async fn check(addon: &'static Addon) -> Result<(), Failure> {
    look(addon).await.map(|_| ())
}

async fn look(addon: &'static Addon) -> Result<Option<Offer>, Failure> {
    update(addon, |state| state.work = Work::Checking);
    let found = newest(API, addon, KEYS, crate::brand::VERSION).await;
    update(addon, |state| match &found {
        Ok((offer, needs)) => {
            state.work = Work::Idle;
            state.latest = offer.as_ref().map(|offer| offer.manifest.version.clone());
            state.needs.clone_from(needs);
        }
        Err(failure) => state.work = Work::Failed(*failure),
    });
    found.map(|(offer, _)| offer)
}

/// The newest release that fits, downloaded when it isn't here yet. One already here is good enough when
/// the release server can't be reached.
pub async fn get(addon: &'static Addon) -> Result<Package, Failure> {
    if matches!(state(addon).work, Work::Checking | Work::Downloading { .. }) {
        return stored(addon).ok_or(Failure::Download);
    }
    let have = stored(addon);
    let offer = match (look(addon).await, have) {
        (Ok(Some(offer)), Some(have)) if version(&have.manifest.version) >= version(&offer.manifest.version) => {
            return Ok(have)
        }
        (Ok(Some(offer)), _) => offer,
        (Ok(None) | Err(Failure::Offline), Some(have)) => return Ok(have),
        (Ok(None), None) => return Err(Failure::None),
        (Err(failure), _) => return Err(failure),
    };
    let mut shown = 0;
    let kept = keep(&root(), addon, &offer, |done, total| {
        // The window hears of it a hundred times at most.
        if done == 0 || done == total || (done - shown) * 100 >= total {
            shown = done;
            update(addon, |state| state.work = Work::Downloading { done, total });
        }
    })
    .await;
    prune(&root(), addon, KEYS);
    let package = kept.and_then(|()| stored(addon).ok_or(Failure::Mismatch));
    update(addon, |state| {
        state.work = package.as_ref().err().map_or(Work::Idle, |why| Work::Failed(*why));
    });
    if let Ok(package) = &package {
        crate::say(format!("Add-ons: {} {} downloaded", addon.id, package.manifest.version));
    }
    package
}

/// A release as if it had been downloaded.
#[cfg(test)]
pub(crate) fn fixture(version: &str, build: &str) -> Package {
    Package {
        manifest: Manifest {
            schema: 1,
            id: OBS.id.into(),
            version: version.into(),
            build: build.into(),
            protocol: Range { min: 2, max: 2 },
            desktop: Minimum { min: "1.16.0".into() },
            obs: None,
            files: Vec::new(),
        },
        dir: PathBuf::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine as _;
    use ring::signature::{Ed25519KeyPair, KeyPair};
    use serde_json::json;
    use std::{cell::Cell, rc::Rc};

    const ADDON: Addon = Addon {
        id: "obs-module",
        repo: "me/part",
        tag: "v",
        protocol: 2,
    };

    fn key() -> Ed25519KeyPair {
        let pkcs8 = Ed25519KeyPair::generate_pkcs8(&ring::rand::SystemRandom::new()).unwrap();
        Ed25519KeyPair::from_pkcs8(pkcs8.as_ref()).unwrap()
    }

    fn pinned(key: &Ed25519KeyPair) -> String {
        let public = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(key.public_key().as_ref());
        json!({ADDON.id: {"one": public}}).to_string()
    }

    /// A release's files by name, signed by `key`. `change` edits the manifest before signing.
    fn release(key: &Ed25519KeyPair, version: &str, change: impl FnOnce(&mut Value)) -> HashMap<String, Vec<u8>> {
        let data = format!("module {version}").into_bytes();
        let mut manifest = json!({"schema": 1, "id": ADDON.id, "version": version, "build": "b",
            "protocol": {"min": 2, "max": 2}, "desktop": {"min": "1.16.0"},
            "files": [{"os": std::env::consts::OS, "arch": std::env::consts::ARCH, "name": "part.bin",
                "size": data.len(), "sha256": sha256(&data)},
                {"os": "plan9", "arch": "mips", "name": "other.bin", "size": 5, "sha256": sha256(b"other")}]});
        change(&mut manifest);
        let manifest = manifest.to_string().into_bytes();
        let sums = format!(
            "{}  {MANIFEST}\n{}  other.bin\n{}  part.bin\n",
            sha256(&manifest),
            sha256(b"other"),
            sha256(&data)
        );
        let signature = base64::engine::general_purpose::STANDARD.encode(key.sign(sums.as_bytes()));
        [
            (MANIFEST, manifest),
            (SUMS, sums.into_bytes()),
            (SIGNATURE, signature.into_bytes()),
            ("part.bin", data),
        ]
        .map(|(name, data)| (name.to_owned(), data))
        .into()
    }

    /// A release server: each request for a path in `fail` is dropped that many times first.
    async fn serve(
        releases: Vec<(&'static str, HashMap<String, Vec<u8>>)>,
        fail: &'static str,
        times: usize,
    ) -> String {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let list: Vec<Value> = releases
            .iter()
            .map(|(version, files)| {
                let assets: Vec<Value> = files
                    .keys()
                    .map(|name| json!({"name": name, "browser_download_url": format!("{base}/{version}/{name}")}))
                    .collect();
                json!({"tag_name": format!("v{version}"), "assets": assets})
            })
            .collect();
        let left = Rc::new(Cell::new(times));
        let releases = Rc::new(releases);
        tokio::task::spawn_local(async move {
            while let Ok((mut socket, _)) = listener.accept().await {
                let (releases, list, left) = (releases.clone(), json!(list).to_string(), left.clone());
                tokio::task::spawn_local(async move {
                    let mut request = vec![0; 4096];
                    let read = socket.read(&mut request).await.unwrap_or(0);
                    let request = String::from_utf8_lossy(&request[..read]).into_owned();
                    let path = request.split(' ').nth(1).unwrap_or_default().to_owned();
                    if !fail.is_empty() && path.contains(fail) && left.get() > 0 {
                        left.set(left.get() - 1);
                        return;
                    }
                    let body = if path.contains("/releases") {
                        Some(list.into_bytes())
                    } else {
                        let mut parts = path.trim_start_matches('/').split('/');
                        let (version, name) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
                        releases
                            .iter()
                            .find(|(v, _)| *v == version)
                            .and_then(|(_, files)| files.get(name).cloned())
                    };
                    let (status, body) = body.map_or(("404 Not Found", Vec::new()), |body| ("200 OK", body));
                    let head = format!(
                        "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = socket.write_all(head.as_bytes()).await;
                    let _ = socket.write_all(&body).await;
                });
            }
        });
        base
    }

    fn run(test: impl std::future::Future<Output = ()>) {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(tokio::task::LocalSet::new().run_until(test));
    }

    struct Folder(PathBuf);
    impl Folder {
        fn new() -> Self {
            Self(std::env::temp_dir().join(crate::engine::uuid()))
        }
    }
    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn the_newest_release_that_fits_is_downloaded_and_checked_again_on_disk() {
        run(async {
            let key = key();
            let keys = pinned(&key);
            let releases = vec![
                ("1.2.0", release(&key, "1.2.0", |_| {})),
                ("1.10.0", release(&key, "1.10.0", |_| {})),
                (
                    "2.0.0",
                    release(&key, "2.0.0", |m| m["desktop"]["min"] = "9.0.0".into()),
                ),
                (
                    "3.0.0",
                    release(&key, "3.0.0", |m| m["protocol"] = json!({"min": 3, "max": 4})),
                ),
            ];
            // The connection is cut twice on the way: it goes on by itself.
            let api = serve(releases, "part.bin", 2).await;
            let (offer, needs) = newest(&api, &ADDON, &keys, "v1.16.0").await.unwrap();
            let offer = offer.unwrap();
            assert_eq!(offer.manifest.version, "1.10.0", "by number, not by text");
            assert_eq!(needs.unwrap().0, "3.0.0", "and what a newer Streamerz would get");
            let folder = Folder::new();
            let mut last = (0, 0);
            keep(&folder.0, &ADDON, &offer, |done, total| last = (done, total))
                .await
                .unwrap();
            assert_eq!(last, (13, 13));
            let package = kept(&folder.0, &ADDON, &keys).remove(0);
            assert_eq!(package.file(None).unwrap(), b"module 1.10.0");
            assert!(!package.dir.join("other.bin").exists(), "only this computer's file");
            // Changed on disk afterwards: it isn't used.
            fs::write(package.dir.join("part.bin"), b"something else").unwrap();
            assert!(package.file(None).is_none());
            fs::write(package.dir.join(SUMS), b"").unwrap();
            assert!(kept(&folder.0, &ADDON, &keys).is_empty());
        });
    }

    #[test]
    fn a_release_that_does_not_verify_is_refused_and_never_replaced_by_an_older_one() {
        run(async {
            let (ours, theirs) = (key(), key());
            let keys = pinned(&ours);
            let good = || ("1.0.0", release(&ours, "1.0.0", |_| {}));
            let api = serve(vec![good(), ("1.1.0", release(&theirs, "1.1.0", |_| {}))], "", 0).await;
            assert_eq!(newest(&api, &ADDON, &keys, "").await.err(), Some(Failure::Signature));
            // An old release published again under a new number.
            let api = serve(vec![good(), ("1.1.0", release(&ours, "1.0.0", |_| {}))], "", 0).await;
            assert_eq!(newest(&api, &ADDON, &keys, "").await.err(), Some(Failure::Signature));
            // Another repository's release, and a file name that leaves the folder.
            for change in [
                (|m: &mut Value| m["id"] = "browser-extension".into()) as fn(&mut Value),
                |m| m["files"][0]["name"] = "../part.bin".into(),
                |m| m["files"][0]["sha256"] = sha256(b"other").into(),
            ] {
                let api = serve(vec![("1.1.0", release(&ours, "1.1.0", change))], "", 0).await;
                assert_eq!(newest(&api, &ADDON, &keys, "").await.err(), Some(Failure::Signature));
            }
            // The file itself isn't the one signed: nothing is kept.
            let mut swapped = release(&ours, "1.1.0", |_| {});
            swapped.insert("part.bin".into(), b"module 6.6.6".to_vec());
            let api = serve(vec![("1.1.0", swapped)], "", 0).await;
            let offer = newest(&api, &ADDON, &keys, "").await.unwrap().0.unwrap();
            let folder = Folder::new();
            assert_eq!(
                keep(&folder.0, &ADDON, &offer, |_, _| {}).await.err(),
                Some(Failure::Mismatch)
            );
            assert_eq!(fs::read_dir(folder.0.join(ADDON.id)).unwrap().count(), 0);
        });
    }

    #[test]
    fn going_offline_is_not_the_same_as_a_bad_release() {
        run(async {
            let api = serve(vec![], "/releases", 99).await;
            assert_eq!(newest(&api, &ADDON, "{}", "").await.err(), Some(Failure::Offline));
            let api = serve(vec![], "", 0).await;
            let (offer, needs) = newest(&api, &ADDON, "{}", "").await.unwrap();
            assert!(offer.is_none() && needs.is_none());
        });
    }

    #[test]
    fn only_the_two_newest_are_kept() {
        run(async {
            let key = key();
            let keys = pinned(&key);
            let folder = Folder::new();
            for version in ["1.0.0", "1.1.0", "1.2.0"] {
                let api = serve(vec![(version, release(&key, version, |_| {}))], "", 0).await;
                let offer = newest(&api, &ADDON, &keys, "").await.unwrap().0.unwrap();
                keep(&folder.0, &ADDON, &offer, |_, _| {}).await.unwrap();
            }
            prune(&folder.0, &ADDON, &keys);
            let left: Vec<String> = kept(&folder.0, &ADDON, &keys)
                .into_iter()
                .map(|package| package.manifest.version)
                .collect();
            assert_eq!(left, ["1.2.0", "1.1.0"]);
        });
    }

    /// The keys built in are what a release is checked with: one for use and one kept offline.
    #[test]
    fn every_add_on_has_its_own_pinned_keys() {
        let keys: Value = serde_json::from_str(KEYS).unwrap();
        let mut seen = std::collections::HashSet::new();
        for addon in ALL {
            let own = keys[addon.id].as_object().unwrap();
            assert_eq!(own.len(), 2, "{}", addon.id);
            for key in own.values() {
                let key = key.as_str().unwrap();
                let raw = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(key).unwrap();
                assert!(raw.len() == 32 && seen.insert(key.to_owned()), "{}", addon.id);
            }
        }
    }
}

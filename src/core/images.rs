//! Web pictures for a frontend: emotes, badges and profile pictures are downloaded once by the core
//! into `cache/img` next to the settings file, and a frontend is told the file to draw. It decodes
//! only what it shows; the core never decodes a picture.

use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

/// Downloads at a time (a long chat shows a few hundred pictures at once).
const AT_ONCE: usize = 6;
/// The folder is cut down to this many bytes, the least recently written going first.
const KEEP_BYTES: u64 = 50 * 1024 * 1024;
/// Extensions a picture is stored with, as sniffed from its first bytes.
const EXTENSIONS: [&str; 5] = ["png", "gif", "webp", "jpg", "svg"];
/// The most one picture may take (an emote or a badge is a few KB, a big animated one a few MB).
const MAX_PICTURE: u64 = 8 * 1024 * 1024;
/// How long one download may take in all, so a server that trickles can't keep a slot.
const DOWNLOAD_TIME: std::time::Duration = std::time::Duration::from_secs(60);
/// How much of a file is read to tell what kind of picture it is.
const SNIFF_BYTES: usize = 512;
/// Wait before retrying a failed picture download so broken or expired URLs don't spin.
const FAIL_RETRY: std::time::Duration = std::time::Duration::from_secs(120);
/// Most failed URLs remembered at once.
const MAX_FAILED: usize = 2048;
/// Touch a cached picture's mtime on cold load once it is older than a day so LRU pruning keeps active files.
const TOUCH_AFTER: std::time::Duration = std::time::Duration::from_secs(24 * 60 * 60);
/// Abandoned `.part` temp files older than this are removed during pruning.
const ORPHAN_PART_AGE: std::time::Duration = std::time::Duration::from_secs(5 * 60);

thread_local! {
    /// Pictures on disk, by URL (this thread is the engine's: every request comes through it).
    static KNOWN: RefCell<HashMap<String, PathBuf>> = RefCell::default();
    /// URLs being downloaded.
    static ASKED: RefCell<HashSet<String>> = RefCell::default();
    /// URLs whose last download failed, with when it failed.
    static FAILED: RefCell<HashMap<String, std::time::Instant>> = RefCell::default();
    static ARRIVED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn recently_failed(url: &str) -> bool {
    FAILED.with_borrow_mut(|failed| match failed.get(url) {
        Some(at) if at.elapsed() < FAIL_RETRY => true,
        Some(_) => {
            failed.remove(url);
            false
        }
        None => false,
    })
}

fn record_failure(url: &str) {
    FAILED.with_borrow_mut(|failed| {
        if failed.len() >= MAX_FAILED {
            failed.retain(|_, at| at.elapsed() < FAIL_RETRY);
            if failed.len() >= MAX_FAILED {
                failed.clear();
            }
        }
        failed.insert(url.to_owned(), std::time::Instant::now());
    });
}
static FETCHING: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(AT_ONCE);

fn dir() -> PathBuf {
    crate::config_path().with_file_name("cache").join("img")
}

fn stem(url: &str) -> String {
    crate::fmt::hex(&Sha256::digest(url.as_bytes())[..12])
}

/// The extension a picture's bytes call for (none: not a picture).
fn sniff(bytes: &[u8]) -> Option<&'static str> {
    match bytes {
        [0x89, b'P', b'N', b'G', ..] => Some("png"),
        [b'G', b'I', b'F', ..] => Some("gif"),
        [0xFF, 0xD8, ..] => Some("jpg"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some("webp"),
        _ => {
            let head = String::from_utf8_lossy(&bytes[..bytes.len().min(SNIFF_BYTES)]).to_lowercase();
            (head.contains("<svg") || head.contains("<?xml")).then_some("svg")
        }
    }
}

/// The file holding `url`, if it is on disk; the download starts when it is not. `None` until it lands
/// (the core then tells the frontend with the images topic).
pub fn lookup(url: &str) -> Option<PathBuf> {
    if url.starts_with("/overlays/") && !crate::memory_saver() {
        return bundled(url);
    }
    if url.is_empty() || !url.starts_with("http") || crate::memory_saver() {
        return None;
    }
    if let Some(path) = lookup_on_disk(url) {
        return Some(path);
    }
    // Being put on disk ahead of time: that download says when it lands.
    if WARMING_NOW.with_borrow_mut(|now| now.get_mut(url).map(|asked| *asked = true).is_some()) {
        return None;
    }
    if recently_failed(url) {
        return None;
    }
    let stem = stem(url);
    if ASKED.with_borrow_mut(|asked| {
        if asked.len() > 20_000 {
            asked.clear();
        }
        asked.insert(url.to_owned())
    }) {
        fetch(url.to_owned(), stem);
    }
    None
}

/// A picture the program has (a TikTok smiley), put in the folder once so a frontend draws it as a file.
fn bundled(url: &str) -> Option<PathBuf> {
    if let Some(path) = lookup_on_disk(url) {
        return Some(path);
    }
    let bytes = crate::overlays::bundled_picture(url)?;
    let path = dir().join(format!("{}.{}", stem(url), sniff(&bytes)?));
    std::fs::create_dir_all(dir()).ok()?;
    std::fs::write(&path, &bytes).ok()?;
    KNOWN.with_borrow_mut(|known| known.insert(url.to_owned(), path.clone()));
    Some(path)
}

/// The file holding `url`, if it is on disk already.
pub(crate) fn lookup_on_disk(url: &str) -> Option<PathBuf> {
    if let Some(path) = KNOWN.with_borrow(|known| known.get(url).cloned()) {
        if path.is_file() {
            return Some(path);
        }
        KNOWN.with_borrow_mut(|known| known.remove(url));
    }
    let path = on_disk(&stem(url))?;
    // Refresh mtime on cold load if older than a day so pruning evicts unused files first.
    if let Ok(meta) = path.metadata() {
        if meta
            .modified()
            .ok()
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|age| age >= TOUCH_AFTER)
        {
            if let Ok(file) = std::fs::File::options().write(true).open(&path) {
                let _ = file.set_modified(std::time::SystemTime::now());
            }
        }
    }
    KNOWN.with_borrow_mut(|known| {
        if known.len() > 4000 {
            known.clear();
        }
        known.insert(url.to_owned(), path.clone());
    });
    Some(path)
}

#[cfg(test)]
pub(crate) fn cache_for_test(url: &str, path: PathBuf) {
    KNOWN.with_borrow_mut(|known| {
        known.insert(url.to_owned(), path);
    });
}

/// The file named `stem`, whatever kind of picture it is (an empty one is not a picture).
fn on_disk(stem: &str) -> Option<PathBuf> {
    on_disk_in(&dir(), stem)
}

fn on_disk_in(folder: &std::path::Path, stem: &str) -> Option<PathBuf> {
    EXTENSIONS
        .into_iter()
        .map(|extension| folder.join(format!("{stem}.{extension}")))
        .find(|path| path.metadata().is_ok_and(|m| m.is_file() && m.len() > 0))
}

fn fetch(url: String, stem: String) {
    tokio::task::spawn_local(async move {
        let result = finish_fetch(&url, download(&url, &stem)).await;
        if result.is_some() {
            FAILED.with_borrow_mut(|failed| failed.remove(&url));
            crate::host::images_changed();
        } else {
            record_failure(&url);
            // What waits for it with a placeholder shows its name instead.
            crate::host::images_changed();
        }
    });
}

async fn finish_fetch<T>(url: &str, work: impl std::future::Future<Output = T>) -> T {
    let result = work.await;
    ASKED.with_borrow_mut(|asked| asked.remove(url));
    result
}

/// The first bytes of a file, to tell what it holds.
fn head(path: &std::path::Path) -> Option<Vec<u8>> {
    use std::io::Read;
    let mut bytes = Vec::with_capacity(SNIFF_BYTES);
    std::fs::File::open(path)
        .ok()?
        .take(SNIFF_BYTES as u64)
        .read_to_end(&mut bytes)
        .ok()?;
    Some(bytes)
}

/// The kind of picture a finished download holds: none when it didn't all arrive (a half picture
/// would stay broken for good), wasn't a 200, or isn't a picture.
fn kept(download: &crate::http::Download, part: &std::path::Path) -> Option<&'static str> {
    if download.status != 200 || !download.complete {
        return None;
    }
    sniff(&head(part)?)
}

/// Puts `url` on disk as `stem` and its kind; the bytes written, or `None` when it isn't a picture.
/// It goes to the file a piece at a time, so a picture never sits in memory.
async fn download(url: &str, stem: &str) -> Option<u64> {
    let _one = FETCHING.acquire().await;
    let folder = dir();
    {
        let _guard = crate::dev_write_guard().ok()?;
        std::fs::create_dir_all(&folder).ok()?;
    }
    let part = folder.join(format!("{stem}.part"));
    let redirects = super::links::picture_site(url).is_none();
    let got = tokio::time::timeout(
        DOWNLOAD_TIME,
        crate::http::download_with_redirects(url, &[], &part, MAX_PICTURE, redirects),
    )
    .await;
    let _guard = match crate::dev_write_guard() {
        Ok(g) => g,
        Err(_) => {
            let _ = std::fs::remove_file(&part);
            return None;
        }
    };
    let got = match got {
        Ok(Ok(got)) => kept(&got, &part).map(|extension| (extension, got.len)),
        _ => None,
    };
    // Whole or nothing.
    let Some((extension, len)) = got else {
        let _ = std::fs::remove_file(&part);
        return None;
    };
    // Not flushed to the disk first: that would hold up the whole program for each picture. A
    // power cut can leave an empty one, which `on_disk` treats as missing.
    if crate::fileio::commit(&part, &folder.join(format!("{stem}.{extension}"))).is_err() {
        return None;
    }
    drop(_guard);
    let count = ARRIVED.with(|arrived| {
        arrived.set(arrived.get() + 1);
        arrived.get()
    });
    if count % 200 == 1 {
        prune(&folder, KEEP_BYTES);
    }
    Some(len)
}

/// The most the pictures put on disk ahead of time may take: under the folder's budget, so what a
/// chat shows keeps its room and the same pictures stay from one run to the next.
const WARM_BYTES: u64 = KEEP_BYTES / 2;
/// Downloads at a time for them: half the slots, the others stay free for what a page shows.
const WARM_AT_ONCE: usize = AT_ONCE / 2;

thread_local! {
    /// Bumped by each new list to put on disk: the one before stops.
    static WARMING: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    /// The pictures of that list being downloaded now, and whether a page asked for each meanwhile.
    static WARMING_NOW: RefCell<HashMap<String, bool>> = RefCell::default();
}

/// Put the pictures of `urls` on disk in the background, in order, while `wanted` says so: a list
/// opened later draws them at once. Nothing is decoded, and no frontend is woken unless it asked for
/// one of them meanwhile.
pub fn warm(urls: Vec<String>, wanted: impl Fn() -> bool + 'static) {
    if urls.is_empty() || crate::memory_saver() || !wanted() {
        return;
    }
    let run = WARMING.with(|warming| {
        warming.set(warming.get() + 1);
        warming.get()
    });
    let queue = std::rc::Rc::new(RefCell::new(urls.into_iter()));
    let bytes = std::rc::Rc::new(std::cell::Cell::new(0));
    let wanted = std::rc::Rc::new(wanted);
    for _ in 0..WARM_AT_ONCE {
        let (queue, bytes, wanted) = (queue.clone(), bytes.clone(), wanted.clone());
        tokio::task::spawn_local(async move {
            loop {
                if bytes.get() >= WARM_BYTES || WARMING.get() != run || crate::memory_saver() || !wanted() {
                    return;
                }
                let Some(url) = queue.borrow_mut().next() else { return };
                if !url.starts_with("http") {
                    continue;
                }
                let stem = stem(&url);
                if let Some(path) = on_disk(&stem) {
                    bytes.set(bytes.get() + std::fs::metadata(path).map_or(0, |meta| meta.len()));
                    continue;
                }
                // Already being downloaded by a page or a list, or recently failed.
                if ASKED.with_borrow(|asked| asked.contains(&url))
                    || WARMING_NOW.with_borrow(|now| now.contains_key(&url))
                    || recently_failed(&url)
                {
                    continue;
                }
                WARMING_NOW.with_borrow_mut(|now| now.insert(url.clone(), false));
                let got = download(&url, &stem).await;
                if let Some(len) = got {
                    FAILED.with_borrow_mut(|failed| failed.remove(&url));
                    bytes.set(bytes.get() + len);
                } else {
                    record_failure(&url);
                }
                if WARMING_NOW.with_borrow_mut(|now| now.remove(&url)) == Some(true) && got.is_some() {
                    crate::host::images_changed();
                }
            }
        });
    }
}

/// Drop orphaned `.part` files and the least recently used pictures until the folder holds at most `keep` bytes.
fn prune(folder: &std::path::Path, keep: u64) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    let mut files = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if path.extension().and_then(|e| e.to_str()) == Some("part") {
            if meta
                .modified()
                .ok()
                .and_then(|t| t.elapsed().ok())
                .is_some_and(|age| age >= ORPHAN_PART_AGE)
            {
                let _ = std::fs::remove_file(&path);
            }
            continue;
        }
        if let Ok(modified) = meta.modified() {
            files.push((modified, meta.len(), path));
        }
    }
    let mut total: u64 = files.iter().map(|file| file.1).sum();
    files.sort_unstable_by_key(|file| file.0);
    let mut removed = false;
    for (_, length, path) in files {
        if total <= keep {
            break;
        }
        if std::fs::remove_file(&path).is_ok() {
            total -= length;
            removed = true;
        }
    }
    if removed {
        KNOWN.with_borrow_mut(|known| known.retain(|_, p| p.is_file()));
    }
}

/// No picture will come for `url` now: it isn't one, it failed lately, or none are fetched.
pub fn gone(url: &str) -> bool {
    crate::memory_saver() || !(url.starts_with("http") || url.starts_with("/overlays/")) || recently_failed(url)
}

/// `{url: file}` for the pictures that are on disk now, `{url: false}` for the ones that won't come; the others
/// are being fetched.
pub fn files(urls: &[&str]) -> Value {
    let mut found = serde_json::Map::new();
    for url in urls.iter().take(256) {
        if let Some(path) = lookup(url) {
            found.insert((*url).to_owned(), json!(path.display().to_string()));
        } else if gone(url) {
            found.insert((*url).to_owned(), false.into());
        }
    }
    Value::Object(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failed_and_evicted_downloads_can_be_requested_again() {
        crate::engine::tests::run(async {
            let url = "https://example.invalid/test";
            for result in [None, Some(1), Some(1)] {
                assert!(ASKED.with_borrow_mut(|asked| asked.insert(url.into())));
                assert_eq!(finish_fetch(url, async { result }).await, result);
                assert!(!ASKED.with_borrow(|asked| asked.contains(url)));
            }
        });
    }

    #[test]
    fn pictures_are_named_by_what_they_are_not_by_their_address() {
        assert_eq!(sniff(b"\x89PNG\r\n\x1a\n"), Some("png"));
        assert_eq!(sniff(b"GIF89a"), Some("gif"));
        assert_eq!(sniff(b"\xFF\xD8\xFF\xE0"), Some("jpg"));
        assert_eq!(sniff(b"RIFF\0\0\0\0WEBPVP8 "), Some("webp"));
        assert_eq!(sniff(b"<svg xmlns=\"x\"/>"), Some("svg"));
        assert_eq!(sniff(b"<html>nope</html>"), None);
        assert_eq!(stem("https://a/b").len(), 24);
        assert_ne!(stem("https://a/b"), stem("https://a/c"));
    }

    #[test]
    fn a_folder_over_its_budget_loses_the_oldest_pictures() {
        let folder = std::env::temp_dir().join(format!("streamerz-images-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        for (name, age) in [("old.png", 30), ("mid.png", 20), ("new.png", 10)] {
            let path = folder.join(name);
            std::fs::write(&path, [0u8; 100]).unwrap();
            let time = std::time::SystemTime::now() - std::time::Duration::from_secs(age);
            std::fs::File::options()
                .write(true)
                .open(&path)
                .unwrap()
                .set_modified(time)
                .unwrap();
        }
        prune(&folder, 150);
        assert!(!folder.join("old.png").exists() && !folder.join("mid.png").exists());
        assert!(folder.join("new.png").exists());
        let _ = std::fs::remove_dir_all(&folder);
    }

    fn finished(status: u16, complete: bool) -> crate::http::Download {
        crate::http::Download {
            status,
            len: 8,
            complete,
            sha256: String::new(),
            magic: Vec::new(),
        }
    }

    #[test]
    fn only_a_whole_picture_answered_with_200_is_kept() {
        let folder = std::env::temp_dir().join(format!("streamerz-images-kept-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let png = folder.join("a.part");
        std::fs::write(&png, b"\x89PNG\r\n\x1a\n").unwrap();
        assert_eq!(kept(&finished(200, true), &png), Some("png"));
        // Cut off (the connection closed early, or it was bigger than a picture may be).
        assert_eq!(kept(&finished(200, false), &png), None);
        assert_eq!(kept(&finished(404, true), &png), None);
        let page = folder.join("b.part");
        std::fs::write(&page, b"<html>not found</html>").unwrap();
        assert_eq!(kept(&finished(200, true), &page), None);
        // An SVG is told by its first bytes only, however long it is.
        let svg = folder.join("c.part");
        let mut long = b"<svg xmlns=\"http://www.w3.org/2000/svg\">".to_vec();
        long.resize(4 * SNIFF_BYTES, b' ');
        std::fs::write(&svg, &long).unwrap();
        assert_eq!(head(&svg).unwrap().len(), SNIFF_BYTES);
        assert_eq!(kept(&finished(200, true), &svg), Some("svg"));
        assert_eq!(kept(&finished(200, true), &folder.join("missing.part")), None);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn an_empty_picture_left_by_a_power_cut_is_fetched_again() {
        let folder = std::env::temp_dir().join(format!("streamerz-images-empty-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("a.png"), b"").unwrap();
        assert_eq!(on_disk_in(&folder, "a"), None);
        std::fs::write(folder.join("a.gif"), b"GIF89a").unwrap();
        assert_eq!(on_disk_in(&folder, "a"), Some(folder.join("a.gif")));
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn nothing_is_fetched_for_a_non_web_address() {
        assert!(lookup("").is_none());
        assert!(lookup("file:///etc/passwd").is_none());
        // A frontend that holds a place for it is told that nothing will come.
        assert_eq!(files(&["ftp://x"]), json!({"ftp://x": false}));
        assert!(ASKED.with_borrow(|asked| asked.is_empty()));
        let url = "https://example.invalid/gone.png";
        record_failure(url);
        assert_eq!(files(&[url]), json!({url: false}));
        FAILED.with_borrow_mut(|f| f.remove(url));
    }

    #[test]
    fn prune_removes_orphan_part_files_and_failed_urls_back_off() {
        let folder = std::env::temp_dir().join(format!("streamerz-images-part-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let stale_part = folder.join("stale.part");
        let active_part = folder.join("active.part");
        std::fs::write(&stale_part, b"partial").unwrap();
        std::fs::write(&active_part, b"partial").unwrap();
        let old = std::time::SystemTime::now() - ORPHAN_PART_AGE - std::time::Duration::from_secs(60);
        std::fs::File::options()
            .write(true)
            .open(&stale_part)
            .unwrap()
            .set_modified(old)
            .unwrap();
        prune(&folder, 1024);
        assert!(!stale_part.exists(), "abandoned .part file should be removed");
        assert!(active_part.exists(), "in-flight .part file should be kept");
        let _ = std::fs::remove_dir_all(&folder);

        let url = "https://example.invalid/broken-404.png";
        assert!(!recently_failed(url));
        record_failure(url);
        assert!(recently_failed(url));
        FAILED.with_borrow_mut(|f| f.remove(url));
    }
}

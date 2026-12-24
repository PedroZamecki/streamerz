//! The live setup backup: what OBS Studio's setup is made of (`inventory`), snapshots of it kept on this
//! computer with Streamerz's own settings (`store`), and putting one back with a preview first
//! (`restore`). Nothing here runs unless asked: no thread, timer or socket of its own.
//!
//! Paths are recorded as tokens (`{OBS_CONFIG}/basic/scenes/Main.json`, `{PICTURES}/frame.png`), so a
//! restore resolves each one for the computer it runs on and sets the value at its exact place.

pub mod inventory;
pub mod module;
pub mod online;
pub mod restore;
pub mod store;

use crate::agents::Places;
use std::path::{Path, PathBuf};

/// One OBS install's settings folder and how OBS was installed.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Install {
    /// native, flatpak, snap, portable, windows or macos.
    pub kind: String,
    /// The `obs-studio` settings folder.
    pub root: PathBuf,
    /// The program, when it is known (a portable install's executable).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exe: Option<PathBuf>,
}

impl Install {
    /// Where its scene collections are: `global.ini [Locations] SceneCollections` (OBS 31+) when that
    /// folder exists, else the usual one.
    pub fn scenes(&self) -> PathBuf {
        self.located("SceneCollections", "scenes")
    }

    pub fn profiles(&self) -> PathBuf {
        self.located("Profiles", "profiles")
    }

    fn located(&self, key: &str, leaf: &str) -> PathBuf {
        let global = std::fs::read_to_string(self.root.join("global.ini")).unwrap_or_default();
        if let Some(base) = ini_get(&global, "Locations", key).filter(|b| !b.is_empty()) {
            let dir = Path::new(&base).join("obs-studio").join("basic").join(leaf);
            if dir.is_dir() {
                return dir;
            }
        }
        self.root.join("basic").join(leaf)
    }
}

/// The OBS settings folders on this computer, the most recently used first.
pub fn installs(places: &Places) -> Vec<Install> {
    let mut found: Vec<Install> = Vec::new();
    let mut add = |kind: &str, root: PathBuf, exe: Option<PathBuf>| {
        if (root.join("basic").is_dir() || root.join("global.ini").is_file()) && !found.iter().any(|i| i.root == root) {
            found.push(Install {
                kind: kind.into(),
                root,
                exe,
            });
        }
    };
    for (exe, root) in running_portable() {
        add("portable", root, Some(exe));
    }
    let native = if cfg!(windows) {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else {
        "native"
    };
    add(native, places.config.join("obs-studio"), None);
    add(
        "flatpak",
        places.home.join(".var/app/com.obsproject.Studio/config/obs-studio"),
        None,
    );
    add(
        "snap",
        places.home.join("snap/obs-studio/current/.config/obs-studio"),
        None,
    );
    let used = |i: &Install| {
        ["global.ini", "user.ini", "basic/scenes"]
            .iter()
            .filter_map(|f| std::fs::metadata(i.root.join(f)).and_then(|m| m.modified()).ok())
            .max()
    };
    found.sort_by_key(|i| std::cmp::Reverse(used(i)));
    found
}

/// A running OBS started in portable mode: its executable and its own `config/obs-studio`.
fn running_portable() -> Vec<(PathBuf, PathBuf)> {
    let mut out = Vec::new();
    for exe in restore::obs_processes() {
        // bin/64bit/obs64.exe on Windows (two folders up), bin/obs elsewhere (one up).
        let up = if cfg!(windows) { 3 } else { 2 };
        let Some(base) = exe.ancestors().nth(up) else { continue };
        let marked = [
            "portable_mode",
            "obs_portable_mode",
            "portable_mode.txt",
            "obs_portable_mode.txt",
        ]
        .iter()
        .any(|m| base.join(m).exists());
        if marked {
            out.push((exe.clone(), base.join("config").join("obs-studio")));
        }
    }
    out
}

/// A value of an INI file: `[section]` then `key=value`.
pub fn ini_get(text: &str, section: &str, key: &str) -> Option<String> {
    let mut current = String::new();
    for line in text.lines() {
        let line = line.trim().trim_start_matches('\u{feff}');
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            current = name.to_owned();
        } else if current == section {
            if let Some((k, v)) = line.split_once('=') {
                if k.trim() == key {
                    return Some(v.trim().to_owned());
                }
            }
        }
    }
    None
}

/// `text` with `[section] key` set to `value`, every other line kept as it was. Nothing changes when
/// the key isn't there.
pub fn ini_set(text: &str, section: &str, key: &str, value: &str) -> String {
    let mut current = String::new();
    let mut out = String::with_capacity(text.len() + value.len());
    for line in text.split_inclusive('\n') {
        let bare = line.trim().trim_start_matches('\u{feff}');
        if let Some(name) = bare.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            current = name.to_owned();
        } else if current == section {
            if let Some((k, _)) = bare.split_once('=') {
                if k.trim() == key {
                    let end = &line[line.trim_end_matches(['\r', '\n']).len()..];
                    let lead = &line[..line.len() - line.trim_start().len()];
                    out.push_str(&format!("{lead}{}={value}{end}", k.trim()));
                    continue;
                }
            }
        }
        out.push_str(line);
    }
    out
}

/// The OBS version as `global.ini [General] LastVersion` packs it (major << 24 | minor << 16 | patch).
pub fn unpack_version(packed: u64) -> String {
    format!("{}.{}.{}", packed >> 24, (packed >> 16) & 0xff, packed & 0xffff)
}

/// The places a path can be written relative to, longest first when matching.
#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize, PartialEq)]
pub struct Tokens(pub Vec<(String, String)>);

/// `path` with `/` between folders (OBS writes `C:/...` on Windows too).
pub fn slashed(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

impl Tokens {
    /// This computer's tokens: OBS's folder, Streamerz's, the user's folders and home.
    pub fn here(places: &Places, obs: &Path) -> Tokens {
        let mut list = vec![
            ("OBS_CONFIG".to_owned(), obs.to_path_buf()),
            (
                "STREAMERZ_CONFIG".to_owned(),
                crate::config_path().parent().map(Path::to_path_buf).unwrap_or_default(),
            ),
        ];
        let dirs = user_dirs(places);
        for (name, dir) in dirs {
            list.push((name.to_owned(), dir));
        }
        list.push(("FONTS".into(), fonts_dir(places)));
        list.push(("HOME".into(), places.home.clone()));
        Tokens(
            list.into_iter()
                .filter(|(_, p)| !p.as_os_str().is_empty())
                .map(|(n, p)| (n, slashed(&p).trim_end_matches('/').to_owned()))
                .collect(),
        )
    }

    fn get(&self, name: &str) -> Option<&str> {
        self.0.iter().find(|(n, _)| n == name).map(|(_, p)| p.as_str())
    }

    /// `path` as `{TOKEN}/rest` for the longest place it is in, else as it is (with `/`).
    pub fn tokenize(&self, path: &str) -> String {
        let path = path.replace('\\', "/");
        let same = |a: &str, b: &str| {
            if cfg!(windows) {
                a.eq_ignore_ascii_case(b)
            } else {
                a == b
            }
        };
        let best = self
            .0
            .iter()
            .filter(|(_, base)| {
                !base.is_empty()
                    && path.len() >= base.len()
                    && same(&path[..base.len()], base)
                    && (path.len() == base.len() || path.as_bytes()[base.len()] == b'/')
                    && path.is_char_boundary(base.len())
            })
            .max_by_key(|(_, base)| base.len());
        match best {
            Some((name, base)) => format!("{{{name}}}{}", &path[base.len()..]),
            None => path,
        }
    }

    /// Where `tokenized` is on this computer; `None` for a token this computer doesn't have.
    pub fn resolve(&self, tokenized: &str) -> Option<PathBuf> {
        // A recorded path never climbs out of its folder: a changed or foreign manifest can't name one.
        if tokenized.split(['/', '\\']).any(|part| part == "..") {
            return None;
        }
        let Some(rest) = tokenized.strip_prefix('{') else {
            return Some(PathBuf::from(tokenized));
        };
        let (name, rest) = rest.split_once('}')?;
        let base = self.get(name)?;
        let joined = format!("{base}{rest}");
        Some(PathBuf::from(if cfg!(windows) {
            joined.replace('/', "\\")
        } else {
            joined
        }))
    }
}

/// The user's own folders: `~/.config/user-dirs.dirs` on Linux (localized names included), the usual
/// names elsewhere.
fn user_dirs(places: &Places) -> Vec<(&'static str, PathBuf)> {
    let wanted = [
        ("DOCUMENTS", "XDG_DOCUMENTS_DIR", "Documents"),
        ("PICTURES", "XDG_PICTURES_DIR", "Pictures"),
        ("VIDEOS", "XDG_VIDEOS_DIR", "Videos"),
        ("MUSIC", "XDG_MUSIC_DIR", "Music"),
        ("DOWNLOADS", "XDG_DOWNLOAD_DIR", "Downloads"),
        ("DESKTOP", "XDG_DESKTOP_DIR", "Desktop"),
    ];
    let file = std::fs::read_to_string(places.config.join("user-dirs.dirs")).unwrap_or_default();
    wanted
        .iter()
        .map(|(token, key, plain)| {
            let set = file.lines().find_map(|l| {
                let (k, v) = l.trim().split_once('=')?;
                (k.trim() == *key).then(|| v.trim().trim_matches('"').to_owned())
            });
            let dir = match set {
                Some(v) if v.starts_with("$HOME") => {
                    places.home.join(v.trim_start_matches("$HOME").trim_start_matches('/'))
                }
                Some(v) if v.starts_with('/') => PathBuf::from(v),
                _ => places.home.join(plain),
            };
            (*token, dir)
        })
        .collect()
}

/// Fonts installed for this user alone.
fn fonts_dir(places: &Places) -> PathBuf {
    if cfg!(windows) {
        places.local.join("Microsoft").join("Windows").join("Fonts")
    } else if cfg!(target_os = "macos") {
        places.home.join("Library").join("Fonts")
    } else {
        places.home.join(".local").join("share").join("fonts")
    }
}

/// Where restored files go when their old place holds something else: visible in Documents, so a Snap
/// OBS can read it too.
pub fn collection_assets(tokens: &Tokens, collection: &str) -> PathBuf {
    let docs = tokens
        .resolve("{DOCUMENTS}")
        .unwrap_or_else(|| PathBuf::from("Documents"));
    docs.join("Streamerz").join("OBS").join(safe_file_name(collection))
}

/// A name that is a valid file name everywhere (OBS's own rule for collection files).
pub fn safe_file_name(name: &str) -> String {
    let clean: String = name
        .chars()
        .map(|c| {
            if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    let clean = clean.trim().trim_matches('.').to_owned();
    if clean.is_empty() {
        "Untitled".into()
    } else {
        clean
    }
}

/// `value` as a local path when it is an absolute path or a `file://` URL: the path and whether it was
/// a URL.
pub fn as_local_path(value: &str) -> Option<(PathBuf, bool)> {
    let v = value.trim();
    if v.len() < 2 || v.len() > 4096 || v.contains('\n') {
        return None;
    }
    if let Some(rest) = v.strip_prefix("file://") {
        let rest = rest.strip_prefix("localhost").unwrap_or(rest);
        let decoded = percent_decode(rest.split(['?', '#']).next().unwrap_or_default());
        // file:///C:/x on Windows.
        let path = match decoded.as_bytes() {
            [b'/', d, b':', ..] if d.is_ascii_alphabetic() => decoded[1..].to_owned(),
            _ => decoded,
        };
        return absolute(&path).then(|| (PathBuf::from(path), true));
    }
    absolute(v).then(|| (PathBuf::from(v), false))
}

fn absolute(v: &str) -> bool {
    let b = v.as_bytes();
    v.starts_with('/') && !v.starts_with("//")
        || v.starts_with("\\\\")
        || (b.len() > 2 && b[0].is_ascii_alphabetic() && b[1] == b':' && matches!(b[2], b'/' | b'\\'))
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Some(n) = s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok()) {
                out.push(n);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// `path` as a `file://` URL, the way OBS's browser source writes one.
pub fn file_url(path: &Path) -> String {
    let p = slashed(path);
    let p = p.replace(' ', "%20");
    if p.starts_with('/') {
        format!("file://{p}")
    } else {
        format!("file:///{p}")
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("streamerz-obs-setup-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    pub fn places(dir: &Path) -> Places {
        Places {
            home: dir.join("home"),
            config: dir.join("home").join(".config"),
            local: dir.join("home").join(".local"),
            path: vec![],
            codex_home: None,
            claude_dir: None,
        }
    }

    #[test]
    fn paths_become_tokens_and_back() {
        let d = scratch("tokens");
        let p = places(&d);
        std::fs::create_dir_all(&p.config).unwrap();
        std::fs::write(
            p.config.join("user-dirs.dirs"),
            "XDG_VIDEOS_DIR=\"$HOME/Vídeos\"\nXDG_PICTURES_DIR=\"$HOME/Imagens\"\n",
        )
        .unwrap();
        let obs = p.config.join("obs-studio");
        let t = Tokens::here(&p, &obs);
        let home = slashed(&p.home);
        assert_eq!(t.tokenize(&format!("{home}/Vídeos/clip.mp4")), "{VIDEOS}/clip.mp4");
        assert_eq!(t.tokenize(&format!("{home}/Imagens/a b.png")), "{PICTURES}/a b.png");
        assert_eq!(
            t.tokenize(&format!("{home}/.config/obs-studio/x.json")),
            "{OBS_CONFIG}/x.json"
        );
        assert_eq!(t.tokenize(&format!("{home}/elsewhere/x")), "{HOME}/elsewhere/x");
        // Not a folder boundary: stays under HOME.
        assert_eq!(t.tokenize(&format!("{home}/VídeosOld/x")), "{HOME}/VídeosOld/x");
        assert_eq!(t.tokenize("/mnt/media/x.png"), "/mnt/media/x.png");
        assert_eq!(t.resolve("{VIDEOS}/clip.mp4").unwrap(), p.home.join("Vídeos/clip.mp4"));
        assert_eq!(t.resolve("{NOPE}/x"), None);
        assert_eq!(t.resolve("{HOME}/../etc/passwd"), None);
        assert_eq!(t.resolve("/mnt/media/..\\x"), None);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn local_paths_and_file_urls_are_found() {
        assert_eq!(
            as_local_path("/home/a/x.png"),
            Some((PathBuf::from("/home/a/x.png"), false))
        );
        assert_eq!(
            as_local_path("file:///home/a/my%20page.html?x=1"),
            Some((PathBuf::from("/home/a/my page.html"), true))
        );
        assert_eq!(
            as_local_path("file:///C:/Stream/a.html"),
            Some((PathBuf::from("C:/Stream/a.html"), true))
        );
        assert_eq!(
            as_local_path("C:\\Stream\\a.png"),
            Some((PathBuf::from("C:\\Stream\\a.png"), false))
        );
        assert_eq!(as_local_path("https://example.com/a.png"), None);
        assert_eq!(as_local_path("relative/a.png"), None);
        assert_eq!(as_local_path("//"), None);
        assert_eq!(
            file_url(Path::new("/home/a/my page.html")),
            "file:///home/a/my%20page.html"
        );
        assert_eq!(file_url(Path::new("C:/a.html")), "file:///C:/a.html");
    }

    #[test]
    fn ini_values_are_read_and_set_in_place() {
        let text = "\u{feff}[General]\nName=Main\r\n\n[Twitch]\nToken=abc\nRefreshToken=def\n";
        assert_eq!(ini_get(text, "General", "Name").as_deref(), Some("Main"));
        assert_eq!(ini_get(text, "Twitch", "Token").as_deref(), Some("abc"));
        let set = ini_set(text, "General", "Name", "Main (restored)");
        assert_eq!(
            set,
            "\u{feff}[General]\nName=Main (restored)\r\n\n[Twitch]\nToken=abc\nRefreshToken=def\n"
        );
        assert_eq!(ini_set(text, "General", "Missing", "x"), text);
        assert_eq!(unpack_version((33 << 24) | (1 << 16) | 3), "33.1.3");
        assert_eq!(safe_file_name("My: scene?"), "My_ scene_");
    }
}

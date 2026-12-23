//! What the streamer attaches to a message. Pictures and texts are copied into `ai-files`, beside the
//! chats, so they are there when a message waits or goes on after a crash. A sound or a video stays where
//! it is and only its path goes along.

use super::*;
use std::path::{Path, PathBuf};

/// The largest file copied, and files on one message.
const LARGEST: u64 = 20 * 1024 * 1024;
pub(super) const MOST: usize = 10;
/// Text of a file that goes into the message itself.
const TEXT: usize = 48 * 1024;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Attached {
    pub id: String,
    pub name: String,
    /// `image`, `text`, `media` or `file`.
    pub kind: String,
    pub size: u64,
    /// Where it is: in `ai-files`, or its own place for media.
    pub path: PathBuf,
}

fn kind_of(name: &str) -> &'static str {
    let extension = name
        .rsplit_once('.')
        .map(|(_, end)| end.to_ascii_lowercase())
        .unwrap_or_default();
    match extension.as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "webp" => "image",
        "txt" | "md" | "json" | "csv" | "html" | "htm" | "css" | "js" | "ts" | "svg" | "xml" | "yml" | "yaml"
        | "ini" | "toml" | "log" | "srt" | "vtt" | "cs" | "lua" | "py" => "text",
        "mp3" | "wav" | "ogg" | "flac" | "m4a" | "opus" | "mp4" | "mkv" | "mov" | "webm" => "media",
        _ => "file",
    }
}

#[cfg(not(test))]
fn folder() -> PathBuf {
    crate::config_path().with_file_name("ai-files")
}

#[cfg(test)]
fn folder() -> PathBuf {
    store::PATH
        .with_borrow(Clone::clone)
        .unwrap_or_else(|| {
            std::env::temp_dir()
                .join(format!("streamerz-ai-test-{}", std::process::id()))
                .join("x")
        })
        .with_file_name("ai-files")
}

/// A name with nothing a file system or a page's address trips over.
fn clean(name: &str) -> String {
    let last = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let kept: String = last
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '-'
            }
        })
        .collect();
    let kept = kept.trim_matches(['.', '-']);
    let from = kept.char_indices().rev().nth(79).map_or(0, |(at, _)| at);
    if kept.is_empty() {
        "file".into()
    } else {
        kept[from..].to_owned()
    }
}

/// Takes a file in: from its place on this computer (`path`) or as it was pasted (`name`, `base64`).
pub(super) fn attach(value: &Value) -> Result<Attached, String> {
    let id = format!("f{:012x}", crate::math::secure_u64() >> 16);
    let path = string(value, "path");
    if !path.is_empty() {
        let from = Path::new(path);
        let about = std::fs::metadata(from).map_err(|error| error.to_string())?;
        if !about.is_file() {
            return Err(tr("ai.files.folder").into());
        }
        let name = from
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let kind = kind_of(&name);
        if kind == "media" {
            return Ok(Attached {
                id,
                name,
                kind: kind.into(),
                size: about.len(),
                path: from.to_owned(),
            });
        }
        if about.len() > LARGEST {
            return Err(trf("ai.files.large", &[("name", &name)]));
        }
        let bytes = std::fs::read(from).map_err(|error| error.to_string())?;
        return keep(id, name, &bytes);
    }
    use base64::Engine as _;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(string(value, "base64"))
        .map_err(|_| "base64: not base64".to_owned())?;
    let name = string(value, "name").to_owned();
    if bytes.is_empty() || name.is_empty() {
        return Err("path, or name and base64".into());
    }
    if bytes.len() as u64 > LARGEST {
        return Err(trf("ai.files.large", &[("name", &name)]));
    }
    keep(id, name, &bytes)
}

fn keep(id: String, name: String, bytes: &[u8]) -> Result<Attached, String> {
    let path = folder().join(format!("{id}-{}", clean(&name)));
    let failed = |error: std::io::Error| trf("ai.files.failed", &[("name", &name), ("error", &error.to_string())]);
    crate::fileio::make_parent(&path).map_err(failed)?;
    crate::fileio::replace(&path, crate::private_file(), |file| {
        std::io::Write::write_all(file, bytes)
    })
    .map_err(failed)?;
    Ok(Attached {
        id,
        kind: kind_of(&name).into(),
        name,
        size: bytes.len() as u64,
        path,
    })
}

/// The most a picture has for the agent to be shown it: providers refuse larger ones.
const SEEN: u64 = 3_700_000;

fn view_of(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".view.jpg");
    name.into()
}

/// Keeps a smaller copy of an attached picture (`path`, `base64`): the agent sees that one, and an
/// overlay still gets the picture itself.
pub(super) fn attach_view(value: &Value) -> Result<(), String> {
    use base64::Engine as _;
    let path = Path::new(string(value, "path"));
    if path.parent() != Some(folder().as_path()) || !path.is_file() {
        return Err("path: attach the picture first".into());
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(string(value, "base64"))
        .map_err(|_| "base64: not base64".to_owned())?;
    crate::fileio::replace(&view_of(path), crate::private_file(), |file| {
        std::io::Write::write_all(file, &bytes)
    })
    .map_err(|error| error.to_string())
}

/// What the agent is shown of the attached pictures: the smaller copy of a large one. One with neither a
/// copy nor a size a provider takes is only named.
pub(super) fn seen(files: &[Attached]) -> Vec<PathBuf> {
    let pictures = files.iter().filter(|file| file.kind == "image");
    pictures
        .filter_map(|file| {
            let view = view_of(&file.path);
            if view.is_file() {
                Some(view)
            } else {
                (file.size <= SEEN).then(|| file.path.clone())
            }
        })
        .collect()
}

/// The files a message names. One that is gone by now is an error that says which.
pub(super) fn of(value: &Value) -> Result<Vec<Attached>, String> {
    let files: Vec<Attached> = match value {
        Value::Null => Vec::new(),
        value => serde_json::from_value(value.clone()).map_err(|error| format!("files: {error}"))?,
    };
    if files.len() > MOST {
        return Err(trf("ai.files.many", &[("count", &MOST.to_string())]));
    }
    let ours = folder();
    for file in &files {
        // Only what was attached: a made-up path would read any file.
        if file.kind != "media" && (file.path.parent() != Some(ours.as_path()) || file.kind != kind_of(&file.name)) {
            return Err("files: attach them first".into());
        }
        if !file.path.is_file() {
            return Err(trf("ai.files.gone", &[("name", &file.name)]));
        }
    }
    Ok(files)
}

/// The attached files in the words of the message.
pub(super) fn told(files: &[Attached]) -> String {
    let mut out = String::new();
    for file in files {
        let head = format!(
            "<attached id=\"{}\" name=\"{}\" kind=\"{}\"",
            file.id,
            file.name.replace('"', "'"),
            file.kind
        );
        match file.kind.as_str() {
            "text" => {
                let bytes = std::fs::read(&file.path).unwrap_or_default();
                let mut text = String::from_utf8_lossy(&bytes).into_owned();
                let cut = text.len() > TEXT;
                if cut {
                    text.truncate(text.floor_char_boundary(TEXT));
                }
                out.push_str(&format!(
                    "{head}{}>\n{text}\n</attached>\n",
                    if cut { " cut=\"true\"" } else { "" }
                ));
            }
            "media" => out.push_str(&format!("{head} path=\"{}\"/>\n", file.path.display())),
            _ => out.push_str(&format!("{head}/>\n")),
        }
    }
    if !out.is_empty() {
        out.push_str(
            "The streamer attached these. To use one in an overlay, give `overlay_save` its id in `filesFrom` \
             ({\"img/logo.png\": \"the id\"}). An action that plays a sound or a video takes the path.\n\n",
        );
    }
    out
}

/// An attached file by id, for a call of the running turn.
pub fn attachment(req: &Value, id: &str) -> Option<Vec<u8>> {
    gate::approved(req)?;
    let path = with_existing(|assistant| {
        let chat = assistant.turn.as_ref()?.session.clone();
        let chat = assistant.sessions.iter().find(|known| known.id == chat)?;
        used_by(chat).find(|file| file["id"] == id)?["path"]
            .as_str()
            .map(PathBuf::from)
    })
    .flatten()?;
    std::fs::read(path).ok()
}

/// The files a chat has, sent or not.
fn used_by(chat: &Session) -> impl Iterator<Item = Value> + '_ {
    let sent = chat
        .entries
        .iter()
        .filter_map(|entry| entry["files"].as_array().cloned())
        .flatten();
    let waiting = chat.queued.iter().flat_map(|one| &one.request.files);
    let asked = chat.request.iter().flat_map(|request| &request.files);
    let rest = waiting.chain(asked).filter_map(|file| serde_json::to_value(file).ok());
    sent.chain(rest)
        .chain(chat.draft.files.as_array().cloned().into_iter().flatten())
}

/// Lets go of the copies no chat has any more.
pub(super) fn sweep(assistant: &Assistant) {
    let Ok(folder) = std::fs::read_dir(folder()) else {
        return;
    };
    let mut used: std::collections::HashSet<PathBuf> = Default::default();
    let mut keep = |file: Value| file["path"].as_str().map(|path| used.insert(path.into()));
    for chat in &assistant.sessions {
        used_by(chat).for_each(|file| {
            keep(file);
        });
    }
    for file in assistant.unsent.files.as_array().into_iter().flatten() {
        keep(file.clone());
    }
    for file in folder.flatten() {
        // One attached a moment ago is on its way into a message.
        let fresh = file
            .metadata()
            .and_then(|about| about.modified())
            .is_ok_and(|at| at.elapsed().unwrap_or_default() < std::time::Duration::from_secs(3_600));
        let path = file.path();
        let of = path
            .to_str()
            .and_then(|path| path.strip_suffix(".view.jpg"))
            .map(PathBuf::from);
        if !fresh && !used.contains(&path) && !of.is_some_and(|of| used.contains(&of)) {
            let _ = std::fs::remove_file(path);
        }
    }
}

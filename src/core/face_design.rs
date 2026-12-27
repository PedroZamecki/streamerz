//! Editable looks are local folders. Validate a complete draft in OBS before it can
//! replace a working look. A layer carries a path, never a model or a picture.
use super::*;
use base64::{engine::general_purpose::STANDARD, Engine as _};
use std::{fs, path::Path};

#[path = "face_editor.rs"]
pub mod editor;
#[path = "face_model.rs"]
pub mod model;

const MAX_ART: usize = 65536;
const MAX_ASSET: usize = 8 << 20;
/// Files that come with the add-on: a look may name them without having them beside it.
const BUILT_IN: &[&str] = &["lynx.png", "brass.glb"];
const SCHEMA: &str = include_str!("../../assets/look.schema.json");

fn io(e: std::io::Error) -> String {
    e.to_string()
}

pub fn guide() -> Value {
    json!({"guide":crate::docs::guide("FACE-LOOKS"), "schema":serde_json::from_str::<Value>(SCHEMA).unwrap()})
}

pub(super) fn directory(name: &str) -> Result<PathBuf, String> {
    let dir = folder().join(named(name)?);
    fileio::unlinked_dirs(&folder(), &dir).map_err(io)?;
    Ok(dir)
}

fn regular(path: &Path, limit: usize) -> Result<bool, String> {
    match fileio::unlinked(path).map_err(io)? {
        Some(meta) if !meta.is_file() || meta.len() > limit as u64 || meta.len() == 0 => Err(tr("face.art").into()),
        meta => Ok(meta.is_some()),
    }
}

pub(in crate::core) fn path(name: &str) -> Result<Option<PathBuf>, String> {
    let file = directory(name)?.join("look.json");
    Ok(regular(&file, MAX_ART)?.then_some(file))
}

fn asset(art: &Value) -> Result<Option<&str>, String> {
    let (key, extensions) = match (art.get("model"), art.get("image")) {
        (None, None) => return Ok(None),
        (Some(_), None) => ("model", &["glb"][..]),
        (None, Some(_)) => ("image", &["png", "jpg", "jpeg"][..]),
        _ => return Err(tr("face.asset").into()),
    };
    let name = art[key].as_str().ok_or(tr("face.asset"))?;
    if name.len() > 128
        || name.starts_with('.')
        || name.contains("..")
        || name.eq_ignore_ascii_case("preview.png")
        || !name.chars().all(|c| c.is_alphanumeric() || " ._-".contains(c))
        || !extensions.iter().any(|ext| {
            name.rsplit_once('.')
                .is_some_and(|(_, got)| got.eq_ignore_ascii_case(ext))
        })
    {
        return Err(tr("face.asset").into());
    }
    Ok(Some(name))
}

pub(super) type Attached = (String, Vec<u8>);

pub(super) fn read_parts(name: &str, with_file: bool) -> Result<(Value, Option<Attached>), String> {
    let art: Value = serde_json::from_str(&own_art(name)?).map_err(|e| e.to_string())?;
    let mut attached = None;
    if let Some(file) = asset(&art)? {
        let path = directory(name)?.join(file);
        if !regular(&path, MAX_ASSET)? {
            if BUILT_IN.contains(&file) {
                return Ok((art, None));
            }
            return Err(tr("face.asset").into());
        }
        if with_file {
            attached = Some((file.to_owned(), fs::read(path).map_err(io)?));
        }
    }
    Ok((art, attached))
}

pub(super) fn read(name: &str, files: bool) -> Result<Value, String> {
    let (art, attached) = read_parts(name, files)?;
    let mut out = json!({"look":format!("own:{name}"),"art":art,"files":{}});
    if let Some((file, bytes)) = attached {
        out["files"][file] = STANDARD.encode(bytes).into();
    }
    Ok(out)
}

pub(super) fn layer_path(name: &str) -> Result<Option<PathBuf>, String> {
    let path = path(name)?;
    if path.is_some() {
        read(name, false)?;
    }
    Ok(path)
}

pub(super) fn remove(name: &str) -> Result<(), String> {
    if path(name)?.is_some() {
        // Never remove arbitrary files someone may have put beside the design.
        let dir = directory(name)?;
        let data = read(name, false)?;
        fs::remove_file(dir.join("look.json")).map_err(io)?;
        if let Some(file) = asset(&data["art"])? {
            let _ = fs::remove_file(dir.join(file));
        }
        let _ = fs::remove_file(dir.join("preview.png"));
        let _ = fs::remove_dir(dir);
    } else {
        directory(name)?;
        fs::remove_file(own_file(name, "json")).map_err(io)?;
        let _ = fs::remove_file(own_file(name, "png"));
    }
    Ok(())
}

/// This folder is ours alone. Dropping a cancelled or refused draft leaves the saved one alone.
struct Draft(PathBuf);
impl Drop for Draft {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl Draft {
    fn new() -> Result<Draft, String> {
        let draft = folder().join(format!(".draft-{}", crate::engine::uuid()));
        fs::create_dir_all(folder()).map_err(io)?;
        fs::create_dir(&draft).map_err(io)?;
        Ok(Draft(draft))
    }
}

fn free_name(name: &str) -> Result<&str, String> {
    let name = named(name)?;
    let lower = name.to_lowercase();
    if IDS.contains(&lower.replace([' ', '-'], "_").as_str())
        || fileio::unlinked(&own_file(name, "json")).map_err(io)?.is_some()
        || own().iter().any(|n| n != name && n.to_lowercase() == lower)
    {
        return Err(tr("face.own_name").into());
    }
    Ok(name)
}

pub(super) async fn write(port: &dyn ObsPort, connection: &str, req: &Value) -> Result<Value, String> {
    let name = free_name(req["name"].as_str().unwrap_or_default())?;
    let dest = directory(name)?;
    let mut art = req["art"].clone();
    if !art.is_object() || art.to_string().len() > MAX_ART {
        return Err(tr("face.art").into());
    }
    let file = asset(&art)?.map(str::to_owned);
    if req["files"]
        .as_object()
        .is_some_and(|files| files.keys().any(|n| Some(n) != file.as_ref()))
    {
        return Err(tr("face.asset").into());
    }
    let file = file
        .filter(|name| !BUILT_IN.contains(&name.as_str()) || !req["files"][name].is_null() || dest.join(name).exists());
    let mut bytes = None;
    if let Some(file) = file {
        let path = dest.join(&file);
        let existing = regular(&path, MAX_ASSET)?;
        let data = if let Some(data) = req["files"][&file].as_str() {
            if data.len() > MAX_ASSET.div_ceil(3) * 4 {
                return Err(tr("face.art").into());
            }
            let mut data = STANDARD.decode(data).map_err(|_| tr("face.asset"))?;
            if data.is_empty() || data.len() > MAX_ASSET {
                return Err(tr("face.art").into());
            }
            if req["fit"] == true {
                data = editor::fitted(&mut art, data)?;
            }
            if existing && fs::read(&path).map_err(io)? != data {
                return Err(tr("face.asset_conflict").into());
            }
            data
        } else if existing {
            fs::read(&path).map_err(io)?
        } else {
            return Err(tr("face.asset").into());
        };
        bytes = Some((file, data));
    }
    let draft = Draft::new()?;
    let text = art.to_string();
    fileio::write_atomic(&draft.0.join("look.json"), text.as_bytes()).map_err(io)?;
    if let Some((file, bytes)) = &bytes {
        fileio::write_atomic(&draft.0.join(file), bytes).map_err(io)?;
    }
    keep(port, connection, req, &draft, name, &art, &text, req["create"] == true).await?;
    Ok(json!({"saved":format!("own:{name}"),"art":art}))
}

/// What a shared look says of itself, beside `look.json` and the file it names.
const ABOUT: &str = "about.json";

/// One file with all of a look, to give to someone.
pub(in crate::core) fn pack(name: &str) -> Result<Vec<u8>, String> {
    let (art, attached) = read_parts(name, true)?;
    let mut files = vec![
        (
            ABOUT.to_owned(),
            json!({"format": 1, "kind": "look", "name": name})
                .to_string()
                .into_bytes(),
        ),
        (
            "look.json".to_owned(),
            serde_json::to_vec_pretty(&art).map_err(|e| e.to_string())?,
        ),
    ];
    if let Some(attached) = attached {
        files.push(attached);
    }
    crate::zip::write(&files)
}

struct Shared {
    name: String,
    art: Value,
    file: Option<(String, Vec<u8>)>,
}

/// A look somebody shared. Only the file it names is taken from it, and nothing is kept yet.
fn unpack(path: &Path) -> Result<Shared, String> {
    let bad = || tr("face.make.shared.bad").to_owned();
    const MOST: usize = MAX_ASSET + 2 * MAX_ART;
    let meta = fs::metadata(path).map_err(io)?;
    if !meta.is_file() || meta.len() > MOST as u64 {
        return Err(bad());
    }
    let mut files = crate::zip::read(&fs::read(path).map_err(io)?, MOST as u64).map_err(|_| bad())?;
    let mut take = |name: &str| {
        let at = files.iter().position(|(file, _)| file == name)?;
        Some(files.swap_remove(at).1)
    };
    let about: Value = serde_json::from_slice(&take(ABOUT).ok_or_else(bad)?).map_err(|_| bad())?;
    if about["kind"] != "look" {
        return Err(bad());
    }
    if about["format"].as_u64().is_none_or(|format| format > 1) {
        return Err(tr("face.make.shared.newer").into());
    }
    let art = take("look.json")
        .filter(|art| art.len() <= 2 * MAX_ART)
        .ok_or_else(bad)?;
    let art: Value = serde_json::from_slice(&art).map_err(|_| bad())?;
    if !art.is_object() || art.to_string().len() > MAX_ART {
        return Err(bad());
    }
    let file = match asset(&art)? {
        Some(name) => match take(name).filter(|data| !data.is_empty() && data.len() <= MAX_ASSET) {
            Some(data) => Some((name.to_owned(), data)),
            None if BUILT_IN.contains(&name) => None,
            None => return Err(bad()),
        },
        None => None,
    };
    let name = named(about["name"].as_str().unwrap_or_default())
        .map_err(|_| bad())?
        .to_owned();
    Ok(Shared { name, art, file })
}

/// A draft becomes the look `name`, once the add-on has drawn it. What was there stays until then.
#[allow(clippy::too_many_arguments)]
async fn keep(
    port: &dyn ObsPort,
    connection: &str,
    pose: &Value,
    draft: &Draft,
    name: &str,
    art: &Value,
    text: &str,
    create: bool,
) -> Result<(), String> {
    let layer = json!({"design":draft.0.join("look.json"),"key":format!("own:{name}")});
    let (png, _) = drawn(port, connection, pose, vec![layer]).await?;
    fileio::write_atomic(&draft.0.join("preview.png"), &png).map_err(io)?;
    let dest = directory(name)?;
    if !dest.exists() {
        let _ = fs::remove_file(draft.0.join(editor::NOTE));
        fs::rename(&draft.0, &dest).map_err(io)?;
    } else {
        if path(name)?.is_none() || create {
            return Err(tr("face.own_name").into());
        }
        let before = read_parts(name, false).ok();
        let old = before.as_ref().and_then(|(art, _)| asset(art).ok()?);
        let file = asset(art)?;
        if let Some(file) = file.filter(|file| draft.0.join(file).exists()) {
            let target = dest.join(file);
            if !regular(&target, MAX_ASSET)? {
                fs::rename(draft.0.join(file), target).map_err(io)?;
            }
        }
        fileio::unlinked(&dest.join("preview.png")).map_err(io)?;
        fileio::write_atomic(&dest.join("look.json"), text.as_bytes()).map_err(io)?;
        fileio::write_atomic(&dest.join("preview.png"), &png).map_err(io)?;
        // Only now is the file it named before no longer needed.
        if let Some(old) = old.filter(|old| Some(*old) != file) {
            let _ = fs::remove_file(dest.join(old));
        }
    }
    crate::host::changed();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn design_files_are_leaf_names_only() {
        for name in [
            "../secret.glb",
            "C:disk.glb",
            "sub\\file.glb",
            "/tmp/a.glb",
            "foo.png",
            "file.glb\u{0}",
        ] {
            assert!(asset(&json!({"model":name})).is_err());
        }
        assert_eq!(asset(&json!({"model":"brass.glb"})).unwrap(), Some("brass.glb"));
        assert!(guide()["schema"]["properties"]["variables"].is_object());
    }
}

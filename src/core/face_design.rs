//! Editable looks are local folders. Validate a complete draft in OBS before it can
//! replace a working look. A layer carries a path, never a model or a picture.
use super::*;
use base64::{engine::general_purpose::STANDARD, Engine as _};
use std::{fs, path::Path};

const MAX_ART: usize = 65536;
const MAX_ASSET: usize = 8 << 20;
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

pub(super) fn path(name: &str) -> Result<Option<PathBuf>, String> {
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
        || !extensions
            .iter()
            .any(|ext| name.to_lowercase().ends_with(&format!(".{ext}")))
    {
        return Err(tr("face.asset").into());
    }
    Ok(Some(name))
}

pub(super) fn read(name: &str, files: bool) -> Result<Value, String> {
    let art: Value = serde_json::from_str(&own_art(name)?).map_err(|e| e.to_string())?;
    let mut out = json!({"look":format!("own:{name}"),"art":art,"files":{}});
    if let Some(file) = asset(&art)? {
        let path = directory(name)?.join(file);
        if !regular(&path, MAX_ASSET)? {
            if matches!(file, "lynx.png" | "brass.glb") {
                return Ok(out);
            }
            return Err(tr("face.asset").into());
        }
        if files {
            out["files"][file] = STANDARD.encode(fs::read(path).map_err(io)?).into()
        }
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

pub(super) async fn write(port: &dyn ObsPort, connection: &str, req: &Value) -> Result<Value, String> {
    let name = named(req["name"].as_str().unwrap_or_default())?;
    let dest = directory(name)?;
    if IDS.contains(&name.to_lowercase().replace([' ', '-'], "_").as_str())
        || fileio::unlinked(&own_file(name, "json")).map_err(io)?.is_some()
        || own()
            .iter()
            .any(|n| n != name && n.to_lowercase() == name.to_lowercase())
    {
        return Err(tr("face.own_name").into());
    }
    let art = &req["art"];
    if !art.is_object() || art.to_string().len() > MAX_ART {
        return Err(tr("face.art").into());
    }
    let file = asset(art)?;
    if req["files"]
        .as_object()
        .is_some_and(|files| files.keys().any(|n| Some(n.as_str()) != file))
    {
        return Err(tr("face.asset").into());
    }
    let file = file.filter(|name| {
        !matches!(*name, "lynx.png" | "brass.glb") || !req["files"][*name].is_null() || dest.join(name).exists()
    });
    let bytes = if let Some(file) = file {
        let path = dest.join(file);
        let existing = regular(&path, MAX_ASSET)?;
        let bytes = if let Some(data) = req["files"][file].as_str() {
            if data.len() > MAX_ASSET.div_ceil(3) * 4 {
                return Err(tr("face.art").into());
            }
            let bytes = STANDARD.decode(data).map_err(|_| tr("face.asset"))?;
            if bytes.is_empty() || bytes.len() > MAX_ASSET {
                return Err(tr("face.art").into());
            }
            if existing && fs::read(&path).map_err(io)? != bytes {
                return Err(tr("face.asset_conflict").into());
            }
            bytes
        } else if existing {
            fs::read(&path).map_err(io)?
        } else {
            return Err(tr("face.asset").into());
        };
        Some((file, bytes))
    } else {
        None
    };
    let draft = folder().join(format!(".draft-{}", crate::engine::uuid()));
    fs::create_dir_all(folder()).map_err(io)?;
    fs::create_dir(&draft).map_err(io)?;
    let draft = Draft(draft);
    let source = draft.0.join("look.json");
    fileio::write_atomic(&source, art.to_string().as_bytes()).map_err(io)?;
    if let Some((file, bytes)) = &bytes {
        fileio::write_atomic(&draft.0.join(file), bytes).map_err(io)?;
    }
    let layer = json!({"design":source,"key":format!("own:{name}")});
    let (png, side) = drawn(port, connection, req, vec![layer]).await?;
    if req["op"] == "draft" {
        return Ok(
            json!({"inlineImage":{"data":STANDARD.encode(png),"width":side,"height":side,"mimeType":"image/png"}}),
        );
    }
    fileio::write_atomic(&draft.0.join("preview.png"), &png).map_err(io)?;
    let dest = directory(name)?;
    if !dest.exists() {
        fs::rename(&draft.0, &dest).map_err(io)?;
    } else {
        if path(name)?.is_none() || req["create"] == true {
            return Err(tr("face.own_name").into());
        }
        if let Some((file, _)) = &bytes {
            let target = dest.join(file);
            if !regular(&target, MAX_ASSET)? {
                fs::rename(draft.0.join(file), target).map_err(io)?;
            }
        }
        fileio::unlinked(&dest.join("preview.png")).map_err(io)?;
        fileio::write_atomic(&dest.join("look.json"), art.to_string().as_bytes()).map_err(io)?;
        fileio::write_atomic(&dest.join("preview.png"), &png).map_err(io)?;
    }
    crate::host::changed();
    Ok(json!({"saved":format!("own:{name}")}))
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

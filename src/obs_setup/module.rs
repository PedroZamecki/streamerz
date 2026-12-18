//! Install only the module carried by this executable. No caller can supply a
//! path, URL or binary. Never edit OBS settings or replace a mapped file in place.
use super::{ini_get, installs};
use crate::{agents::Places, i18n::tr};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

pub const BUILD: &str = env!("STREAMERZ_OBS_BUILD");
pub const MINIMUM: &str = env!("STREAMERZ_OBS_MINIMUM");
const BINARY: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/obs-module.bin"));
const EXT: &str = if cfg!(windows) { "dll" } else { "so" };

#[derive(Clone, PartialEq, Debug)]
pub struct Plan {
    pub target: PathBuf,
    legacy: PathBuf,
    backup: PathBuf,
    previous: Option<[u8; 32]>,
    profiler: Option<[u8; 32]>,
    pub current: bool,
    pub disabled: bool,
}

fn regular(path: &Path) -> io::Result<Option<fs::Metadata>> {
    match fs::symlink_metadata(path) {
        Ok(m) if m.file_type().is_symlink() => Err(io::ErrorKind::InvalidInput.into()),
        Ok(m) => Ok(Some(m)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

fn check_dirs(root: &Path, path: &Path) -> io::Result<()> {
    for part in path.ancestors().take_while(|p| p.starts_with(root)) {
        if regular(part)?.is_some_and(|m| !m.is_dir()) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
    }
    Ok(())
}

fn digest(path: &Path) -> io::Result<Option<[u8; 32]>> {
    let Some(meta) = regular(path)? else { return Ok(None) };
    if !meta.is_file() || meta.len() > 16 * 1024 * 1024 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(Some(Sha256::digest(fs::read(path)?).into()))
}

fn inspect(root: &Path, binary: &[u8], disabled: bool) -> io::Result<Plan> {
    let file = |name: &str| {
        root.join("plugins")
            .join(name)
            .join("bin/64bit")
            .join(format!("{name}.{EXT}"))
    };
    let target = file("streamerz-obs");
    let legacy = file("streamerz-profiler");
    let backup = root.join("streamerz-backups");
    for dir in [target.parent().unwrap(), legacy.parent().unwrap(), &backup] {
        check_dirs(root, dir)?;
    }
    let previous = digest(&target)?;
    let profiler = digest(&legacy)?;
    let current = previous == Some(Sha256::digest(binary).into());
    Ok(Plan {
        target,
        legacy,
        backup,
        previous,
        profiler,
        current,
        disabled,
    })
}

fn compatible(version: u64, minimum: &str) -> bool {
    let mut parts = minimum.split('.').filter_map(|s| s.parse::<u64>().ok());
    let (Some(major), Some(minor), Some(patch)) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    version >= (major << 24 | minor << 16 | patch) && version >> 24 <= 33
}

/// The setting root and, on Windows, the shared plugin root are distinct.
pub fn detect() -> Result<Plan, &'static str> {
    if BINARY.is_empty() || crate::sandbox::flatpak() {
        return Err("module.unsupported");
    }
    let places = Places::here();
    let found = installs(&places);
    let Some(obs) = found.first() else {
        return Err("module.no_obs");
    };
    if found.len() != 1 || !matches!(obs.kind.as_str(), "native" | "windows") || !obs.root.is_absolute() {
        return Err("module.ambiguous");
    }
    let global = fs::read_to_string(obs.root.join("global.ini")).unwrap_or_default();
    let version = ini_get(&global, "General", "LastVersion")
        .and_then(|n| n.parse().ok())
        .unwrap_or_default();
    if !compatible(version, MINIMUM) {
        return Err("module.incompatible");
    }
    let disabled = fs::read(obs.root.join("plugin_manager/modules.json"))
        .ok()
        .and_then(|data| serde_json::from_slice::<Vec<serde_json::Value>>(&data).ok())
        .is_some_and(|rows| {
            rows.iter()
                .any(|m| m["module_name"] == "streamerz-obs" && m["enabled"] == false)
        });
    #[cfg(windows)]
    let root = std::env::var_os("ProgramData")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .ok_or("module.unsupported")?
        .join("obs-studio");
    #[cfg(not(windows))]
    let root = obs.root.clone();
    // OBS 33 checks the short plugin layout first. Never install a second
    // copy where the earlier module would silently take precedence.
    #[cfg(target_os = "linux")]
    let modern = std::env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| places.home.join(".local/share"))
        .join("obs-studio");
    #[cfg(not(target_os = "linux"))]
    let modern = root.clone();
    for name in ["streamerz-obs", "streamerz-profiler"] {
        let path = modern.join("plugins").join(name).join(format!("{name}.{EXT}"));
        if regular(&path).map_err(|_| "module.unsafe")?.is_some() {
            return Err("module.ambiguous");
        }
    }
    inspect(&root, BINARY, disabled).map_err(|_| "module.unsafe")
}

impl Plan {
    pub fn legacy(&self) -> bool {
        self.profiler.is_some()
    }
    pub fn update(&self) -> bool {
        self.previous.is_some() || self.legacy()
    }
    pub fn needed(&self) -> bool {
        !self.current || self.legacy()
    }

    pub fn install(&self) -> Result<(), String> {
        if detect().as_ref() != Ok(self) || !self.needed() {
            return Err(tr("module.changed").into());
        }
        self.write(BINARY).map_err(|_| tr("module.failed").to_owned())
    }

    fn write(&self, binary: &[u8]) -> io::Result<()> {
        let dir = self.target.parent().unwrap();
        fs::create_dir_all(dir)?;
        let tmp = self.target.with_extension(format!("{}.tmp", crate::engine::uuid()));
        let mut file = fs::File::create_new(&tmp)?;
        let result = (|| {
            file.write_all(binary)?;
            file.sync_all()?;
            drop(file);
            if digest(&tmp)? != Some(Sha256::digest(binary).into())
                || digest(&self.target)? != self.previous
                || digest(&self.legacy)? != self.profiler
            {
                return Err(io::ErrorKind::InvalidData.into());
            }
            // Same volume, unique names. A failed backup leaves both originals intact.
            let save = |path: &Path| -> io::Result<PathBuf> {
                fs::create_dir_all(&self.backup)?;
                let copy = self.backup.join(format!(
                    "{}-{}",
                    crate::engine::uuid(),
                    path.file_name().unwrap().to_string_lossy()
                ));
                fs::hard_link(path, &copy)?;
                Ok(copy)
            };
            if self.previous.is_some() && !self.current {
                save(&self.target)?;
            }
            let saved = self.profiler.map(|_| save(&self.legacy)).transpose()?;
            if saved.is_some() {
                fs::remove_file(&self.legacy)?;
            }
            if !self.current {
                if let Err(e) = fs::rename(&tmp, &self.target) {
                    if let Some(saved) = saved {
                        fs::hard_link(saved, &self.legacy)?;
                    }
                    return Err(e);
                }
            }
            Ok(())
        })();
        let _ = fs::remove_file(tmp);
        result
    }
}

#[cfg(test)]
pub(crate) fn fixture(path: &Path) -> Plan {
    inspect(path, b"fixture", false).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn module_version_includes_patch() {
        assert!(compatible(33 << 24, "32.0.0"));
        assert!(!compatible(33 << 24 | 2, "33.0.3"));
        assert!(!compatible(0, "32.0.0"));
        assert!(!compatible(34 << 24, "32.0.0"));
    }

    #[test]
    fn migration_preserves_old_binaries_and_refuses_changed_targets() {
        let root = std::env::temp_dir().join(crate::engine::uuid());
        let plan = inspect(&root, b"first", false).unwrap();
        assert!(!root.exists());
        plan.write(b"first").unwrap();
        assert!(!inspect(&root, b"first", false).unwrap().needed());
        fs::create_dir_all(plan.legacy.parent().unwrap()).unwrap();
        fs::write(&plan.legacy, b"profiler").unwrap();
        let change = inspect(&root, b"next", false).unwrap();
        fs::write(&plan.target, b"external").unwrap();
        assert!(change.write(b"next").is_err());
        assert_eq!(fs::read(&plan.legacy).unwrap(), b"profiler");
        inspect(&root, b"next", false).unwrap().write(b"next").unwrap();
        assert!(!plan.legacy.exists());
        assert_eq!(fs::read(&plan.target).unwrap(), b"next");
        let backups = fs::read_dir(&plan.backup)
            .unwrap()
            .map(|e| fs::read(e.unwrap().path()).unwrap())
            .collect::<Vec<_>>();
        assert!(backups.contains(&b"profiler".to_vec()) && backups.contains(&b"external".to_vec()));
        fs::remove_dir_all(root).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn module_never_follows_plugin_symlinks() {
        let root = std::env::temp_dir().join(crate::engine::uuid());
        fs::create_dir(&root).unwrap();
        std::os::unix::fs::symlink(&root, root.join("plugins")).unwrap();
        assert!(inspect(&root, b"module", false).is_err());
        fs::remove_dir_all(root).unwrap();
    }
}

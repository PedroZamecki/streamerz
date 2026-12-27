//! Puts the OBS module in place, only from a signed release kept by `addons`. No caller can supply a
//! path, URL or binary. Never edit OBS settings or replace a mapped file in place.
use super::{ini_get, installs};
use crate::{
    addons::{self, Package},
    agents::Places,
    fileio::{unlinked, unlinked_dirs},
    i18n::tr,
};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

/// The OBS versions the module works with, until a release says otherwise.
const MINIMUM: &str = "32.0.0";
const MAX_MAJOR: u64 = 33;
const EXT: &str = if cfg!(windows) { "dll" } else { "so" };

#[derive(Clone, PartialEq, Debug)]
pub struct Plan {
    pub target: PathBuf,
    legacy: PathBuf,
    backup: PathBuf,
    previous: Option<[u8; 32]>,
    profiler: Option<[u8; 32]>,
    /// The release to put there, when one was downloaded.
    pub package: Option<Package>,
    /// It is the one in place.
    pub current: bool,
    /// The version in place when it is another one, if that is known.
    installed: Option<String>,
    pub disabled: bool,
}

fn digest(path: &Path) -> io::Result<Option<[u8; 32]>> {
    let Some(meta) = unlinked(path)? else { return Ok(None) };
    if !meta.is_file() || meta.len() > 16 * 1024 * 1024 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(Some(Sha256::digest(fs::read(path)?).into()))
}

fn is_face(package: &Option<Package>) -> bool {
    package.as_ref().is_some_and(|p| p.manifest.id == addons::FACE.id)
}

fn inspect(root: &Path, package: Option<Package>, binary: Option<&[u8]>, disabled: bool) -> io::Result<Plan> {
    let face = is_face(&package);
    let target = file(root, if face { "streamerz-face" } else { "streamerz-obs" });
    let legacy = file(root, "streamerz-profiler");
    let backup = root.join("streamerz-backups");
    for dir in [target.parent().unwrap(), legacy.parent().unwrap(), &backup] {
        unlinked_dirs(root, dir)?;
    }
    let previous = digest(&target)?;
    let profiler = if face { None } else { digest(&legacy)? };
    let current = previous.is_some() && previous == binary.map(|binary| Sha256::digest(binary).into());
    Ok(Plan {
        target,
        legacy,
        backup,
        previous,
        profiler,
        package,
        current,
        installed: None,
        disabled,
    })
}

fn compatible(version: u64, minimum: &str, max_major: u64) -> bool {
    let mut parts = minimum.split('.').filter_map(|s| s.parse::<u64>().ok());
    let (Some(major), Some(minor), Some(patch)) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    version >= (major << 24 | minor << 16 | patch) && version >> 24 <= max_major
}

/// The oldest OBS a release works with.
pub fn minimum(package: Option<&Package>) -> &str {
    package
        .and_then(|package| package.manifest.obs.as_ref())
        .map_or(MINIMUM, |obs| obs.min.as_str())
}

/// What putting the newest downloaded release in place would do.
pub fn detect() -> Result<Plan, &'static str> {
    plan(addons::stored(&addons::OBS))
}

/// Where the face filters go: beside the ordinary module, in a folder of their own.
pub fn face_target() -> Result<PathBuf, String> {
    let (_, root) = root(&Places::here(), None).map_err(tr)?;
    Ok(file(&root, "streamerz-face"))
}

fn file(root: &Path, name: &str) -> PathBuf {
    root.join("plugins")
        .join(name)
        .join("bin/64bit")
        .join(format!("{name}.{EXT}"))
}

/// The one OBS here that `package` works with, and the folder its modules go in. On Windows those are not in its
/// settings, but in a folder shared by everyone.
fn root(places: &Places, package: Option<&Package>) -> Result<(super::Install, PathBuf), &'static str> {
    let native = cfg!(all(target_arch = "x86_64", any(target_os = "linux", windows)));
    if !native || crate::sandbox::flatpak() {
        return Err("module.unsupported");
    }
    let mut found = installs(places);
    let one = found.len() == 1;
    let obs = found.pop().ok_or("module.no_obs")?;
    if !one || !matches!(obs.kind.as_str(), "native" | "windows") || !obs.root.is_absolute() {
        return Err("module.ambiguous");
    }
    let global = fs::read_to_string(obs.root.join("global.ini")).unwrap_or_default();
    let version = ini_get(&global, "General", "LastVersion")
        .and_then(|n| n.parse().ok())
        .unwrap_or_default();
    let max_major = package
        .and_then(|package| package.manifest.obs.as_ref())
        .map_or(MAX_MAJOR, |obs| obs.max_major);
    if !compatible(version, minimum(package), max_major) {
        return Err("module.incompatible");
    }
    #[cfg(windows)]
    let root = std::env::var_os("ProgramData")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .ok_or("module.unsupported")?
        .join("obs-studio");
    #[cfg(not(windows))]
    let root = obs.root.clone();
    Ok((obs, root))
}

/// What putting `package` in place would do.
pub fn plan(package: Option<Package>) -> Result<Plan, &'static str> {
    let places = Places::here();
    let (obs, root) = root(&places, package.as_ref())?;
    let face = is_face(&package);
    let module = if face { "streamerz-face" } else { "streamerz-obs" };
    let disabled = fs::read(obs.root.join("plugin_manager/modules.json"))
        .ok()
        .and_then(|data| serde_json::from_slice::<Vec<serde_json::Value>>(&data).ok())
        .is_some_and(|rows| rows.iter().any(|m| m["module_name"] == module && m["enabled"] == false));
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
    for name in [Some(module), (!face).then_some("streamerz-profiler")]
        .into_iter()
        .flatten()
    {
        let path = modern.join("plugins").join(name).join(format!("{name}.{EXT}"));
        if unlinked(&path).map_err(|_| "module.unsafe")?.is_some() {
            return Err("module.ambiguous");
        }
    }
    let binary = package.as_ref().and_then(|package| package.file(None));
    let mut plan = inspect(&root, package, binary.as_deref(), disabled).map_err(|_| "module.unsafe")?;
    if !face && !plan.current {
        plan.installed = plan.previous.and_then(|there| addons::version_of(&addons::OBS, &there));
    }
    Ok(plan)
}

impl Plan {
    pub fn legacy(&self) -> bool {
        self.profiler.is_some()
    }
    pub fn update(&self) -> bool {
        self.previous.is_some() || self.legacy()
    }
    pub fn needed(&self) -> bool {
        self.previous.is_none() || (self.package.is_some() && !self.current) || self.legacy()
    }
    /// The version in place, when it is known.
    pub fn version(&self) -> Option<&str> {
        match &self.package {
            Some(package) if self.current => Some(&package.manifest.version),
            _ => self.installed.as_deref(),
        }
    }

    /// The module in place, or the one OBS is `running`, is newer than the release: only going back on
    /// purpose may replace it.
    pub fn older(&self, running: Option<&str>) -> bool {
        self.package
            .as_ref()
            .filter(|package| !package.local)
            .is_some_and(|package| {
                let than = |there: &str| crate::tiktok_bridge::older(&package.manifest.version, there);
                self.version().is_some_and(than) || running.is_some_and(than)
            })
    }

    /// A local build follows the first approved install. OBS keeps running its mapped copy.
    pub fn follow(&self) -> Result<bool, String> {
        let built = self.package.as_ref().is_some_and(|package| package.local);
        if !built || self.previous.is_none() || self.current {
            return Ok(false);
        }
        self.install().map(|()| true)
    }

    pub fn install(&self) -> Result<(), String> {
        let binary = self.package.as_ref().and_then(|package| package.file(None));
        let (Some(binary), true) = (binary, plan(self.package.clone()).as_ref() == Ok(self) && self.needed()) else {
            return Err(tr("module.changed").into());
        };
        self.write(&binary).map_err(|_| tr("module.failed").to_owned())?;
        if let Some(package) = &self.package {
            addons::placed(
                if is_face(&self.package) {
                    &addons::FACE
                } else {
                    &addons::OBS
                },
                &package.manifest.version,
                &binary,
            );
        }
        Ok(())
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
                || (!is_face(&self.package) && digest(&self.legacy)? != self.profiler)
            {
                return Err(io::ErrorKind::InvalidData.into());
            }
            self.replace(&tmp, cfg!(windows))?;
            Ok(())
        })();
        let _ = fs::remove_file(tmp);
        result
    }
    // A mapped DLL can move but cannot be overwritten. Move it straight to
    // its permanent backup, outside plugins. Linux can publish in one rename.
    fn replace(&self, tmp: &Path, move_dll: bool) -> io::Result<()> {
        let save = |path: &Path, take: bool| -> io::Result<PathBuf> {
            fs::create_dir_all(&self.backup)?;
            let backup = self.backup.join(format!(
                "{}-{}",
                crate::engine::uuid(),
                path.file_name().unwrap().to_string_lossy()
            ));
            if take {
                fs::rename(path, &backup)?;
            } else {
                fs::hard_link(path, &backup)?;
            }
            Ok(backup)
        };
        let legacy = self.profiler.map(|_| save(&self.legacy, true)).transpose()?;
        if self.current {
            return Ok(());
        }
        let publish = || {
            let old = self.previous.map(|_| save(&self.target, move_dll)).transpose()?;
            if let Err(error) = fs::rename(tmp, &self.target) {
                if let Some(old) = old.filter(|_| move_dll) {
                    fs::rename(old, &self.target)?;
                }
                return Err(error);
            }
            Ok(())
        };
        let result = publish();
        if result.is_err() {
            if let Some(legacy) = legacy {
                fs::rename(legacy, &self.legacy)?;
            }
        }
        result
    }
}

#[cfg(test)]
pub(crate) fn fixture(path: &Path) -> Plan {
    inspect(path, None, Some(b"fixture"), false).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn module_version_includes_patch() {
        assert!(compatible(33 << 24, "32.0.0", 33));
        assert!(!compatible(33 << 24 | 2, "33.0.3", 33));
        assert!(!compatible(0, "32.0.0", 33));
        assert!(!compatible(34 << 24, "32.0.0", 33));
    }

    #[test]
    fn installing_face_only_touches_its_own_binary() {
        let root = std::env::temp_dir().join(crate::engine::uuid());
        let main = inspect(&root, None, Some(b"obs"), false).unwrap();
        main.write(b"obs").unwrap();
        fs::create_dir_all(main.legacy.parent().unwrap()).unwrap();
        fs::write(&main.legacy, b"legacy").unwrap();
        let mut package = addons::fixture("1.0.0", "local");
        package.manifest.id = addons::FACE.id.into();
        let plan = inspect(&root, Some(package), Some(b"face"), false).unwrap();
        assert_ne!(plan.target, main.target);
        plan.write(b"face").unwrap();
        assert_eq!(fs::read(plan.target).unwrap(), b"face");
        assert_eq!(fs::read(main.target).unwrap(), b"obs");
        assert_eq!(fs::read(main.legacy).unwrap(), b"legacy");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn migration_preserves_old_binaries_and_refuses_changed_targets() {
        let root = std::env::temp_dir().join(crate::engine::uuid());
        let plan = inspect(&root, None, Some(b"first"), false).unwrap();
        assert!(!root.exists());
        plan.write(b"first").unwrap();
        assert!(!inspect(&root, None, Some(b"first"), false).unwrap().needed());
        fs::create_dir_all(plan.legacy.parent().unwrap()).unwrap();
        fs::write(&plan.legacy, b"profiler").unwrap();
        let change = inspect(&root, None, Some(b"next"), false).unwrap();
        fs::write(&plan.target, b"external").unwrap();
        assert!(change.write(b"next").is_err());
        assert_eq!(fs::read(&plan.legacy).unwrap(), b"profiler");
        inspect(&root, None, Some(b"next"), false)
            .unwrap()
            .write(b"next")
            .unwrap();
        assert!(!plan.legacy.exists());
        assert_eq!(fs::read(&plan.target).unwrap(), b"next");
        let backups = fs::read_dir(&plan.backup)
            .unwrap()
            .map(|e| fs::read(e.unwrap().path()).unwrap())
            .collect::<Vec<_>>();
        assert!(backups.contains(&b"profiler".to_vec()) && backups.contains(&b"external".to_vec()));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn updating_an_open_module_keeps_the_old_handle_and_rolls_back_failure() {
        use std::io::Read;
        for moves in [false, true] {
            let root = std::env::temp_dir().join(crate::engine::uuid());
            inspect(&root, None, Some(b"old"), false)
                .unwrap()
                .write(b"old")
                .unwrap();
            let plan = inspect(&root, None, Some(b"new"), false).unwrap();
            let mut handle = fs::File::open(&plan.target).unwrap();
            let tmp = root.join("new");
            assert!(plan.replace(&tmp, moves).is_err());
            assert_eq!(fs::read(&plan.target).unwrap(), b"old");
            fs::write(&tmp, b"new").unwrap();
            plan.replace(&tmp, moves).unwrap();
            let mut bytes = Vec::new();
            handle.read_to_end(&mut bytes).unwrap();
            assert_eq!(bytes, b"old");
            assert_eq!(fs::read(&plan.target).unwrap(), b"new");
            assert_eq!(fs::read_dir(plan.target.parent().unwrap()).unwrap().count(), 1);
            assert!(fs::read_dir(&plan.backup)
                .unwrap()
                .any(|entry| fs::read(entry.unwrap().path()).unwrap() == b"old"));
            drop(handle);
            fs::remove_dir_all(root).unwrap();
        }
    }

    // A module built here waited for a press and for OBS to close, so the old one went on being tested.
    #[test]
    fn only_one_built_here_goes_in_by_itself_and_only_over_another() {
        let root = std::env::temp_dir().join(crate::engine::uuid());
        let plan = |local: bool| {
            let mut plan = inspect(&root, None, Some(b"built"), false).unwrap();
            let mut package = addons::fixture("1.1.0", "b");
            package.local = local;
            plan.package = Some(package);
            plan
        };
        assert_eq!(plan(true).follow(), Ok(false), "the first one is asked for");
        let target = plan(true).target;
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::write(&target, "before").unwrap();
        assert_eq!(plan(false).follow(), Ok(false), "a release is asked for");
        // It got as far as putting it in place: here there is no OBS to put it in.
        assert_eq!(plan(true).follow(), Err(tr("module.changed").into()));
        fs::write(&target, "built").unwrap();
        assert_eq!(plan(true).follow(), Ok(false), "it is there already");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_newer_module_in_place_is_left_alone() {
        let root = std::env::temp_dir().join(crate::engine::uuid());
        let mut plan = inspect(&root, None, Some(b"module"), false).unwrap();
        plan.package = Some(addons::fixture("1.9.0", "b"));
        assert!(!plan.older(None));
        assert!(plan.older(Some("1.10.0")) && !plan.older(Some("1.9.0")));
        plan.installed = Some("2.0.0".into());
        assert!(plan.older(None));
    }

    #[cfg(unix)]
    #[test]
    fn module_never_follows_plugin_symlinks() {
        let root = std::env::temp_dir().join(crate::engine::uuid());
        fs::create_dir(&root).unwrap();
        std::os::unix::fs::symlink(&root, root.join("plugins")).unwrap();
        assert!(inspect(&root, None, Some(b"module"), false).is_err());
        fs::remove_dir_all(root).unwrap();
    }
}

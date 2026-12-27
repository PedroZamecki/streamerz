//! Development builds take the add-ons from the repositories beside this one, as they are built there, and
//! never from the released ones: what is being changed is what runs. Nothing signs those files, so this is
//! only for a build of Streamerz made here (`brand::IS_DEV`).
//!
//! `STREAMERZ_ADDONS` overrides it: `released` for the releases, or the folder with the repositories. The
//! Add-ons page has the same switch.

use super::*;
use std::process::Stdio;

/// How long a build may take. The first one also downloads OBS's headers.
const LONGEST: Duration = Duration::from_secs(600);
/// Says that the releases were picked over the builds here.
const SWITCH: &str = "released";

struct Repo {
    dir: &'static str,
    /// A file every copy of it has.
    has: &'static str,
}

fn repo(addon: &Addon) -> Repo {
    if addon.id == OBS.id || addon.id == FACE.id {
        Repo {
            dir: "streamerz-obs",
            has: "CMakeLists.txt",
        }
    } else {
        Repo {
            dir: "streamerz-extension",
            has: "scripts/build.mjs",
        }
    }
}

/// Whether `STREAMERZ_ADDONS` decides, not the page's switch.
pub fn told() -> bool {
    crate::brand::IS_DEV && std::env::var_os("STREAMERZ_ADDONS").is_some_and(|v| !v.is_empty())
}

/// The folder with the repositories, when add-ons come from there.
fn base() -> Option<PathBuf> {
    if !crate::brand::IS_DEV || cfg!(test) {
        return None;
    }
    match std::env::var_os("STREAMERZ_ADDONS").filter(|v| !v.is_empty()) {
        Some(told) if told == SWITCH => None,
        Some(told) => Some(PathBuf::from(told)),
        None if root().join(SWITCH).exists() => None,
        None => Path::new(env!("CARGO_MANIFEST_DIR")).parent().map(Path::to_owned),
    }
}

/// Where `addon` is built, when it comes from there.
pub fn folder(addon: &Addon) -> Option<PathBuf> {
    base().and_then(|base| within(&base, addon))
}

fn within(base: &Path, addon: &Addon) -> Option<PathBuf> {
    let repo = repo(addon);
    let dir = base.join(repo.dir);
    dir.join(repo.has).is_file().then_some(dir)
}

/// Takes the released add-ons, or the ones built here again.
pub fn pick_released(on: bool) -> std::io::Result<()> {
    let switch = root().join(SWITCH);
    if on {
        fs::create_dir_all(root())?;
        crate::fileio::replace(&switch, None, |_| Ok(()))
    } else {
        match fs::remove_file(switch) {
            Err(err) if err.kind() != std::io::ErrorKind::NotFound => Err(err),
            _ => Ok(()),
        }
    }
}

/// The newest build of `addon` there is in its repository.
pub fn package(addon: &Addon) -> Option<Package> {
    read(addon, &folder(addon)?)
}

fn read(addon: &Addon, repo: &Path) -> Option<Package> {
    let text = |path: PathBuf| fs::read_to_string(path).ok().map(|text| text.trim().to_owned());
    let (dir, version, build, obs, files) = if addon.id == OBS.id || addon.id == FACE.id {
        let module = if addon.id == FACE.id {
            "streamerz-face"
        } else {
            "streamerz-obs"
        };
        let name = format!("{module}.{}", if cfg!(windows) { "dll" } else { "so" });
        // `build`, `build-sdk`...: the one built last.
        let dir = fs::read_dir(repo)
            .ok()?
            .flatten()
            .filter(|entry| entry.file_name().to_string_lossy().starts_with("build"))
            .filter_map(|entry| {
                let dir = entry.path();
                let made = fs::metadata(dir.join(&name)).ok()?.modified().ok()?;
                Some((made, dir))
            })
            .max()?
            .1;
        let obs = Obs {
            min: text(dir.join("minimum-obs"))?,
            max_major: 33,
        };
        let version = text(dir.join("version")).unwrap_or_else(|| "0.0.0".into());
        (
            dir.clone(),
            version,
            text(dir.join("build-id"))?,
            Some(obs),
            vec![(None, name)],
        )
    } else {
        let dir = repo.join("dist");
        let sums: Value = serde_json::from_slice(&fs::read(dir.join("manifest-checksums.json")).ok()?).ok()?;
        let version = sums["version"].as_str()?.to_owned();
        let files = ["chromium", "firefox"].map(|b| (Some(b.to_owned()), format!("streamerz-bridge-{b}.zip")));
        (dir, version, String::new(), None, files.into())
    };
    super::version(&version)?;
    let files: Option<Vec<File>> = files
        .into_iter()
        .map(|(target, name)| {
            let data = fs::read(dir.join(&name)).ok()?;
            Some(File {
                os: None,
                arch: None,
                target,
                name,
                size: data.len() as u64,
                sha256: sha256(&data),
            })
        })
        .collect();
    let manifest = Manifest {
        schema: 1,
        id: addon.id.into(),
        version,
        build,
        protocol: Range {
            min: addon.protocol,
            max: addon.protocol,
        },
        desktop: Minimum { min: "0.0.0".into() },
        obs,
        files: files?,
    };
    Some(Package {
        manifest,
        dir,
        local: true,
    })
}

/// Builds `addon` from the sources as they are now.
pub async fn build(addon: &Addon) -> Result<(), Failure> {
    let repo = folder(addon).ok_or(Failure::None)?;
    let commands: Vec<Vec<String>> = if addon.id == FACE.id {
        let python = if cfg!(windows) { "python" } else { "python3" };
        vec![[python, "-P", "scripts/build-face.py"].map(str::to_owned).into()]
    } else if addon.id == OBS.id {
        let made = package(addon).map(|package| package.dir);
        let dir = made
            .unwrap_or_else(|| repo.join("build"))
            .to_string_lossy()
            .into_owned();
        let mut commands = Vec::new();
        if !Path::new(&dir).join("CMakeCache.txt").is_file() {
            // Against the headers releases are built with: no OBS sources needed here.
            let how = [
                "cmake",
                "-S",
                ".",
                "-B",
                &dir,
                "-DCMAKE_BUILD_TYPE=Release",
                "-DSTREAMERZ_OBS_SDK=ON",
            ];
            commands.push(how.map(str::to_owned).into());
        }
        commands.push(
            ["cmake", "--build", &dir, "--config", "Release"]
                .map(str::to_owned)
                .into(),
        );
        commands
    } else {
        vec![["node", "scripts/build.mjs"].map(str::to_owned).into()]
    };
    let run = async {
        for command in commands {
            let done = tokio::process::Command::new(&command[0])
                .args(&command[1..])
                .current_dir(&repo)
                .stdin(Stdio::null())
                .kill_on_drop(true)
                .output()
                .await;
            let said = match done {
                Ok(done) if done.status.success() => continue,
                Ok(done) => [done.stdout, done.stderr].concat(),
                Err(err) => err.to_string().into_bytes(),
            };
            let said = String::from_utf8_lossy(&said);
            let last: Vec<&str> = said.lines().rev().take(20).collect();
            let last: Vec<&str> = last.into_iter().rev().collect();
            crate::warn(format!("Add-ons: {} failed\n{}", command.join(" "), last.join("\n")));
            return Err(Failure::Build);
        }
        Ok(())
    };
    tokio::time::timeout(LONGEST, run).await.unwrap_or(Err(Failure::Build))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_newest_build_in_the_repository_is_taken_as_it_is() {
        let base = std::env::temp_dir().join(crate::engine::uuid());
        let repo = base.join("streamerz-obs");
        assert!(within(&base, &OBS).is_none());
        fs::create_dir_all(repo.join("build-old")).unwrap();
        fs::write(repo.join("CMakeLists.txt"), "").unwrap();
        assert_eq!(within(&base, &OBS), Some(repo.clone()));
        // There, but never built.
        assert!(read(&OBS, &repo).is_none());
        let name = format!("streamerz-obs.{}", if cfg!(windows) { "dll" } else { "so" });
        for (dir, build, age) in [("build-old", "one", 60), ("build", "two", 0)] {
            let dir = repo.join(dir);
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join(&name), build).unwrap();
            fs::write(dir.join("build-id"), build).unwrap();
            fs::write(dir.join("version"), "1.1.0").unwrap();
            fs::write(dir.join("minimum-obs"), "32.0.0\n").unwrap();
            let made = std::time::SystemTime::now() - Duration::from_secs(age);
            fs::File::options()
                .write(true)
                .open(dir.join(&name))
                .unwrap()
                .set_modified(made)
                .unwrap();
        }
        let package = read(&OBS, &repo).unwrap();
        assert!(package.local);
        assert_eq!(
            (package.manifest.build.as_str(), package.manifest.version.as_str()),
            ("two", "1.1.0")
        );
        assert_eq!(package.file(None).unwrap(), b"two");
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn the_extension_comes_from_its_dist_folder() {
        let repo = std::env::temp_dir().join(crate::engine::uuid());
        let dist = repo.join("dist");
        fs::create_dir_all(&dist).unwrap();
        fs::write(dist.join("manifest-checksums.json"), r#"{"version":"1.6.0"}"#).unwrap();
        fs::write(dist.join("streamerz-bridge-chromium.zip"), "c").unwrap();
        // Half a build isn't one.
        assert!(read(&BROWSER, &repo).is_none());
        fs::write(dist.join("streamerz-bridge-firefox.zip"), "f").unwrap();
        let package = read(&BROWSER, &repo).unwrap();
        assert_eq!(package.file(Some("firefox")).unwrap(), b"f");
        assert_eq!(package.manifest.version, "1.6.0");
        fs::remove_dir_all(repo).unwrap();
    }

    #[test]
    fn tests_and_releases_never_use_the_builds_here() {
        assert!(folder(&OBS).is_none() && package(&BROWSER).is_none());
    }
}

//! Guard the dependency direction while presentation adapters are replaced, and the rules of recovery
//! (`docs/RECOVERY.md`).

#[test]
fn backend_modules_do_not_import_a_frontend_toolkit() {
    fn check(folder: &std::path::Path) {
        for entry in std::fs::read_dir(folder).unwrap().flatten() {
            let path = entry.path();
            if path
                .file_name()
                .is_some_and(|name| name == "ui" || name == "ui.rs" || name == "main.rs" || name == "boundary.rs")
            {
                continue;
            }
            if path.is_dir() {
                check(&path);
                continue;
            }
            if path.extension().is_none_or(|extension| extension != "rs") {
                continue;
            }
            let source = std::fs::read_to_string(&path).unwrap();
            for forbidden in ["gpui::", "gpui_kit::", "streamerz_frontend::"] {
                assert!(!source.contains(forbidden), "{} imports {forbidden}", path.display());
            }
        }
    }
    // The program and its leaf crates. A toolkit belongs in the window alone: `frontend/`, and `streamerz-live`,
    // which the window shares with GPUI's renderers and the program never sees.
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    check(&root.join("src"));
    for leaf in ["streamerz-common", "streamerz-floating", "streamerz-schema"] {
        check(&root.join("crates").join(leaf));
    }
    let program = std::fs::read_to_string(root.join("Cargo.toml")).unwrap();
    assert!(
        !program.contains("streamerz-live ="),
        "the program depends on the window's crate"
    );
}

/// What a program must not do by itself, what to use instead, and the files that may: the one that does it for
/// all, and those where nothing is lost (`docs/RECOVERY.md`).
const BY_HAND: [(&str, &str, &[&str]); 7] = [
    (
        "TcpListener::bind",
        "listen::until_bound",
        // The port of a sign-in, for as long as it is open, and what only development uses.
        &["main.rs", "oauth.rs", "scenario.rs"],
    ),
    (".accept().await", "listen::accept", &["listen.rs", "oauth.rs"]),
    (
        "connect_async",
        "http::ws_connect",
        // A browser on this computer that Streamerz started, each within a time limit of its own.
        &[
            "http.rs",
            "overlay_shot.rs",
            "overlay_preview.rs",
            "stinger.rs",
            "session.rs",
            "browser_feed.rs",
        ],
    ),
    ("fswatch::watch", "fswatch::follow", &[]),
    // Undone when its thread ends, which takes away what other threads still use.
    ("CoInitialize", "com::start", &[]),
    ("RoInitialize", "com::start", &[]),
    (
        "fs::write(",
        "fileio::replace",
        // Reports, exports, downloads and what is made again when it's missing. Never a person's work.
        &[
            "addons.rs",
            "agents.rs",
            "backup.rs",
            "comeback.rs",
            "ai_runtime.rs",
            "images.rs",
            "obs_masks.rs",
            "transitions.rs",
            "crash.rs",
            "speech.rs",
            "voice.rs",
            "neural.rs",
            "film.rs",
            "hotkeys.rs",
            "main.rs",
            "notify.rs",
            "overlay_shot.rs",
            "scenario.rs",
            "pack.rs",
            "stinger.rs",
        ],
    ),
];

#[test]
fn whatever_can_drop_goes_through_what_recovers() {
    fn check(folder: &std::path::Path, found: &mut Vec<String>) {
        for entry in std::fs::read_dir(folder).unwrap().flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if path.is_dir() && name != "tests" {
                check(&path, found);
            }
            let tests = ["boundary.rs", "tests.rs", "mock.rs", "fakes.rs"];
            if !name.ends_with(".rs") || tests.contains(&name.as_str()) {
                continue;
            }
            let source = std::fs::read_to_string(&path).unwrap();
            // The tests' own module comes last in a file, and may do as it likes. A helper for them before it doesn't end
            // the file.
            let module = |at: &usize| {
                let rest = source[*at..].lines().skip(2).find(|line| !line.starts_with("#["));
                rest.is_some_and(|line| line.contains("mod ") && line.ends_with('{'))
            };
            let mut ends = source.match_indices("\n#[cfg(").map(|(at, _)| at);
            let end = ends
                .find(|at| {
                    source[at + 1..]
                        .lines()
                        .next()
                        .is_some_and(|line| line.contains("test"))
                        && module(at)
                })
                .unwrap_or(source.len());
            for (number, line) in source[..end].lines().enumerate() {
                for (call, instead, files) in BY_HAND {
                    if line.contains(call)
                        && !files.contains(&name.as_str())
                        && !(instead == "listen::until_bound" && source.contains(instead))
                    {
                        found.push(format!("{}:{}: use {instead}, not {call}", path.display(), number + 1));
                    }
                }
            }
        }
    }
    let mut found = Vec::new();
    check(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut found,
    );
    assert!(found.is_empty(), "see docs/RECOVERY.md:\n{}", found.join("\n"));
}

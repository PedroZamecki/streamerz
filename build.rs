use std::collections::BTreeMap;
use std::fmt::Write;

#[allow(dead_code)] // the program reads them
#[path = "crates/streamerz-common/src/pack.rs"]
mod pack;

// Puts assets/brand/streamerz.ico into the Windows exe (Explorer, taskbar); no-op on other targets.
// And lists the languages: every assets/locales/<code>.json is built in, so a new language is just a file.
/// The checkout being built, as Cargo says when the script runs. Not `env!`: that is the folder the
/// script was compiled in, and checkouts sharing one target folder would read each other's files.
fn root() -> std::path::PathBuf {
    std::path::PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").expect("Cargo sets CARGO_MANIFEST_DIR"))
}

fn main() {
    println!("cargo:rerun-if-env-changed=STREAMERZ_VOICE_SHA256");
    println!("cargo:rerun-if-env-changed=STREAMERZ_VOICE_SIZE");
    dev_version();
    windows_resources();

    println!("cargo:rerun-if-changed=assets/locales");
    let dir = root().join("assets/locales");
    let mut codes: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .filter_map(|e| e.file_name().to_str()?.strip_suffix(".json").map(str::to_string))
        .collect();
    // en_US first: it is the default and the fallback.
    codes.sort_by_key(|c| (c != "en_US", c.clone()));
    // Every key once, sorted, as one string, then each language's texts in the keys' order, each with where they
    // start: nothing to parse or copy at run time (i18n.rs).
    let out_dir = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let texts: Vec<BTreeMap<String, String>> = codes
        .iter()
        .map(|c| {
            let json = std::fs::read_to_string(dir.join(format!("{c}.json"))).unwrap();
            // A key written twice: the last one counts, as with any JSON reader.
            let pairs = flat_json(&json).unwrap_or_else(|e| panic!("assets/locales/{c}.json: {e}"));
            pairs.into_iter().collect()
        })
        .collect();
    let keys: std::collections::BTreeSet<&String> = texts.iter().flat_map(BTreeMap::keys).collect();
    let mut out = String::new();
    let list = table(&out_dir.join("locale-keys.txt"), keys.iter().map(|k| Some(k.as_str())));
    writeln!(out, "static KEYS: Texts = {list};\nstatic LOCALES: &[Catalog] = &[").unwrap();
    for (c, texts) in codes.iter().zip(&texts) {
        let list = table(
            &out_dir.join(format!("locale-{c}.txt")),
            keys.iter().map(|k| texts.get(*k).map(String::as_str)),
        );
        writeln!(out, "    Catalog {{ code: {c:?}, texts: {list} }},").unwrap();
    }
    out.push_str("];\n");
    std::fs::write(out_dir.join("locales.rs"), out).unwrap();
    docs();
    examples();
}

/// Writes `texts` to `file`, one after the other, and gives them as the `Texts` of src/i18n.rs.
fn table<'a>(file: &std::path::Path, texts: impl Iterator<Item = Option<&'a str>>) -> String {
    let (mut all, mut starts) = (String::new(), String::new());
    for text in texts {
        // The top bit: this language lacks it.
        let missing = if text.is_none() { 1 << 31 } else { 0 };
        write!(starts, "{},", all.len() as u32 | missing).unwrap();
        all.push_str(text.unwrap_or_default());
    }
    write!(starts, "{}", all.len()).unwrap();
    std::fs::write(file, all).unwrap();
    format!(
        "Texts {{ text: include_str!({:?}), starts: &[{starts}] }}",
        file.display()
    )
}

// Windows file metadata uses the same release version as the app and GitHub artifact.
fn windows_resources() {
    println!("cargo:rerun-if-env-changed=STREAMERZ_VERSION");
    println!("cargo:rerun-if-changed=streamerz.rc");
    println!("cargo:rerun-if-changed=assets/brand/streamerz.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    // A page is laid out by functions that call themselves, and Windows gives the main thread 1 MB for them, where
    // Linux gives 8. Only what is used takes memory.
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg=/STACK:8388608");
    }
    let version = std::env::var("STREAMERZ_VERSION").unwrap_or_default();
    let parts: Vec<u16> = version
        .strip_prefix('v')
        .unwrap_or(&version)
        .split('.')
        .map(str::parse)
        .collect::<Result<_, _>>()
        .unwrap_or_default();
    let parts = if parts.len() == 3 {
        parts
    } else if version.is_empty() || version == "dev" {
        vec![0, 0, 0]
    } else {
        panic!("invalid Windows release version: {version}");
    };
    let [major, minor, patch] = parts.as_slice() else {
        unreachable!()
    };
    let numeric = format!("{major},{minor},{patch},0");
    let shown = format!("{major}.{minor}.{patch}.0");
    let icon = root()
        .join("assets/brand/streamerz.ico")
        .to_string_lossy()
        .replace('\\', "/");
    let icon_resource = include_str!("streamerz.rc").replace("assets/brand/streamerz.ico", &icon);
    let rc = format!(
        r#"{icon_resource}
1 VERSIONINFO
 FILEVERSION {numeric}
 PRODUCTVERSION {numeric}
 FILEFLAGSMASK 0x3fL
 FILEFLAGS 0x0L
 FILEOS 0x40004L
 FILETYPE 0x1L
 FILESUBTYPE 0x0L
BEGIN
 BLOCK "StringFileInfo"
 BEGIN
  BLOCK "040904b0"
  BEGIN
   VALUE "FileDescription", "Streamerz\0"
   VALUE "FileVersion", "{shown}\0"
   VALUE "InternalName", "Streamerz\0"
   VALUE "OriginalFilename", "Streamerz.exe\0"
   VALUE "ProductName", "Streamerz\0"
   VALUE "ProductVersion", "{shown}\0"
  END
 END
 BLOCK "VarFileInfo"
 BEGIN
  VALUE "Translation", 0x409, 1200
 END
END
"#
    );
    let path = std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("streamerz-version.rc");
    std::fs::write(&path, rc).unwrap();
    embed_resource::compile(path, embed_resource::NONE)
        .manifest_optional()
        .unwrap();
}

// The reference, as it is (forms read it all the time), and the public guides, packed: src/docs.rs.
fn docs() {
    let root = &root();
    let mut translations = Vec::new();
    let mut translate = |name: &str, path: &std::path::Path| {
        let path = path.with_extension("pt-BR.md");
        println!("cargo:rerun-if-changed={}", path.display());
        if path.exists() {
            translations.push((name.to_owned(), vec![(name.to_owned(), std::fs::read(path).unwrap())]));
        }
    };
    let guides = [
        ("README.md", "README.md"),
        ("CHAT.md", "CHAT.md"),
        ("PLUGINS.md", "PLUGINS.md"),
        ("LOCALIZATION.md", "LOCALIZATION.md"),
        ("OBS-MODULE.md", "docs/OBS-MODULE.md"),
        ("ASK-AI.md", "docs/ASK-AI.md"),
        ("AUTOMATION.md", "docs/AUTOMATION.md"),
        ("docs/CHAT.md", "docs/CHAT.md"),
        ("COMMANDS.md", "docs/COMMANDS.md"),
        ("ERRORS.md", "docs/ERRORS.md"),
        ("FACE-FILTERS.md", "docs/FACE-FILTERS.md"),
        ("FACE-LOOKS.md", "docs/FACE-LOOKS.md"),
        ("FLOATING.md", "docs/FLOATING.md"),
        ("INTEGRATIONS.md", "docs/INTEGRATIONS.md"),
        ("MCP.md", "docs/MCP.md"),
        ("OVERLAYS.md", "docs/OVERLAYS.md"),
        ("SCENARIOS.md", "docs/SCENARIOS.md"),
        ("SOUNDS.md", "docs/SOUNDS.md"),
        ("STREAM-PAGE.md", "docs/STREAM-PAGE.md"),
        ("TIKTOK.md", "docs/TIKTOK.md"),
        ("VOICES.md", "docs/VOICES.md"),
    ];
    let mut guides: Vec<_> = guides
        .into_iter()
        .chain([("reference/README.md", "docs/reference/README.md")])
        .map(|(name, path)| {
            println!("cargo:rerun-if-changed={path}");
            translate(name, &root.join(path));
            (name.to_owned(), std::fs::read(root.join(path)).unwrap())
        })
        .collect();
    guides.sort();
    let out_dir = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let names: Vec<_> = guides.iter().map(|(name, _)| name.clone()).collect();
    let packed: Vec<_> = guides.into_iter().map(|guide| (guide.0.clone(), vec![guide])).collect();
    std::fs::write(out_dir.join("guides.pack"), pack::pack(&packed)).unwrap();
    let mut files = Vec::new();
    println!("cargo:rerun-if-changed=docs/reference");
    let mut dirs = vec![root.join("docs/reference")];
    while let Some(d) = dirs.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                dirs.push(p);
            } else if p.extension().is_some_and(|x| x == "md")
                && !p.ends_with("reference/README.md")
                && !p.to_string_lossy().ends_with(".pt-BR.md")
            {
                let rel = p.strip_prefix(root.join("docs")).unwrap();
                files.push((rel.to_string_lossy().replace('\\', "/"), p));
            }
        }
    }
    files.sort();
    let mut out = format!("pub const GUIDES: &[&str] = &{names:?};\npub const DOCS: &[(&str, &str)] = &[\n");
    let mut entries = Vec::new();
    for (file_index, (rel, p)) in files.into_iter().enumerate() {
        translate(&rel, &p);
        let text = std::fs::read_to_string(&p).unwrap();
        let starts: Vec<usize> = text.match_indices("\n## ").map(|(at, _)| at + 1).collect();
        for (i, start) in starts.iter().copied().enumerate() {
            let end = starts.get(i + 1).copied().unwrap_or(text.len());
            let section = &text[start..end];
            let field = |key: &str| {
                section
                    .lines()
                    .take_while(|l| !l.starts_with("### "))
                    .find_map(|l| l.strip_prefix(key))
            };
            let kind = match field("- Kind: ") {
                Some("trigger") => "trigger",
                Some("sub-action") => "subaction",
                _ => continue,
            };
            let code: u32 = field("- Code: ").unwrap().trim_matches('`').parse().unwrap();
            entries.push((kind, code, file_index, start, end));
        }
        writeln!(out, "    ({rel:?}, include_str!({:?})),", p.display()).unwrap();
    }
    out.push_str("];\n");
    entries.sort_unstable_by_key(|e| (e.0, e.1));
    out.push_str("pub const REFERENCE: &[(&str, u32, usize, usize, usize)] = &[\n");
    for (kind, code, file_index, start, end) in entries {
        writeln!(out, "    ({kind:?}, {code}, {file_index}, {start}, {end}),").unwrap();
    }
    out.push_str("];\n");
    translations.sort_unstable_by(|a, b| a.0.cmp(&b.0));
    std::fs::write(out_dir.join("pt-BR.pack"), pack::pack(&translations)).unwrap();
    std::fs::write(out_dir.join("docs.rs"), out).unwrap();
}

// The example folders for src/examples.rs: their texts packed, a group for each, and their pictures as they are.
fn examples() {
    println!("cargo:rerun-if-changed=assets/examples");
    let mut groups = Vec::new();
    let mut pictures = Vec::new();
    for dir in sorted(&root().join("assets/examples")) {
        let slug = dir.file_name().unwrap().to_str().unwrap().to_owned();
        let mut texts = Vec::new();
        let mut paths = sorted(&dir);
        while let Some(path) = paths.pop() {
            if path.is_dir() {
                paths.extend(sorted(&path));
                continue;
            }
            let name = path.strip_prefix(&dir).unwrap().to_str().unwrap().replace('\\', "/");
            if path.extension().is_some_and(|x| x == "webp" || x == "png") {
                pictures.push((slug.clone(), name, path));
            } else {
                texts.push((name, std::fs::read(&path).unwrap()));
            }
        }
        groups.push((slug, texts));
    }
    let out_dir = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap());
    std::fs::write(out_dir.join("examples.pack"), pack::pack(&groups)).unwrap();
    let mut out = String::from("const PICTURES: &[(&str, &str, &[u8])] = &[\n");
    for (slug, name, path) in pictures {
        writeln!(out, "    ({slug:?}, {name:?}, include_bytes!({:?})),", path.display()).unwrap();
    }
    out.push_str("];\n");
    std::fs::write(out_dir.join("examples.rs"), out).unwrap();
}

fn sorted(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut paths: Vec<_> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).collect();
    paths.sort();
    paths
}

// Identify local builds without changing the version supplied by release CI.
fn dev_version() {
    use std::process::Command;
    for name in ["HEAD", "index"] {
        if let Ok(path) = Command::new("git").args(["rev-parse", "--git-path", name]).output() {
            if path.status.success() {
                println!(
                    "cargo:rerun-if-changed={}",
                    String::from_utf8_lossy(&path.stdout).trim()
                );
            }
        }
    }
    if let Ok(reference) = Command::new("git").args(["symbolic-ref", "-q", "HEAD"]).output() {
        if reference.status.success() {
            let name = String::from_utf8_lossy(&reference.stdout);
            if let Ok(path) = Command::new("git")
                .args(["rev-parse", "--git-path", name.trim()])
                .output()
            {
                if path.status.success() {
                    println!(
                        "cargo:rerun-if-changed={}",
                        String::from_utf8_lossy(&path.stdout).trim()
                    );
                }
            }
        }
    }
    println!("cargo:rerun-if-changed=src");
    println!("cargo:rerun-if-changed=assets");
    let output = Command::new("git").args(["rev-parse", "--short=12", "HEAD"]).output();
    let hash = output
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "unknown".into());
    let dirty = Command::new("git")
        .args(["status", "--porcelain", "--untracked-files=normal"])
        .output()
        .ok()
        .is_some_and(|o| o.status.success() && !o.stdout.is_empty());
    println!(
        "cargo:rustc-env=STREAMERZ_DEV_VERSION={}{}",
        hash,
        if dirty { "-dirty" } else { "" }
    );
}

/// A flat `{"key": "text", ...}` JSON object (the locale files), as its pairs in file order.
fn flat_json(json: &str) -> Result<Vec<(String, String)>, String> {
    let mut p = Json {
        s: json.as_bytes(),
        at: 0,
    };
    p.eat(b'{')?;
    let mut pairs = Vec::new();
    p.space();
    if p.s.get(p.at) == Some(&b'}') {
        p.at += 1;
    } else {
        loop {
            let key = p.string()?;
            p.eat(b':')?;
            pairs.push((key, p.string()?));
            p.space();
            match p.s.get(p.at) {
                Some(b',') => p.at += 1,
                Some(b'}') => {
                    p.at += 1;
                    break;
                }
                _ => return Err(format!("expected , or }} at byte {}", p.at)),
            }
        }
    }
    p.space();
    if p.at != p.s.len() {
        return Err(format!("text after the object at byte {}", p.at));
    }
    Ok(pairs)
}

struct Json<'a> {
    s: &'a [u8],
    at: usize,
}

impl Json<'_> {
    fn space(&mut self) {
        while matches!(self.s.get(self.at), Some(b' ' | b'\n' | b'\r' | b'\t')) {
            self.at += 1;
        }
    }

    fn eat(&mut self, c: u8) -> Result<(), String> {
        self.space();
        if self.s.get(self.at) != Some(&c) {
            return Err(format!("expected {} at byte {}", c as char, self.at));
        }
        self.at += 1;
        Ok(())
    }

    fn hex4(&mut self) -> Result<u32, String> {
        let digits = self
            .s
            .get(self.at..self.at + 4)
            .and_then(|h| std::str::from_utf8(h).ok());
        let n = digits
            .and_then(|h| u32::from_str_radix(h, 16).ok())
            .ok_or(format!("bad \\u at byte {}", self.at))?;
        self.at += 4;
        Ok(n)
    }

    fn string(&mut self) -> Result<String, String> {
        self.eat(b'"')?;
        let mut out = Vec::new();
        loop {
            let c = *self.s.get(self.at).ok_or("a string never ends")?;
            self.at += 1;
            match c {
                b'"' => break,
                b'\\' => {
                    let e = *self.s.get(self.at).ok_or("a string never ends")?;
                    self.at += 1;
                    match e {
                        b'"' | b'\\' | b'/' => out.push(e),
                        b'b' => out.push(8),
                        b'f' => out.push(12),
                        b'n' => out.push(b'\n'),
                        b'r' => out.push(b'\r'),
                        b't' => out.push(b'\t'),
                        b'u' => {
                            let mut code = self.hex4()?;
                            if (0xD800..0xDC00).contains(&code) && self.s.get(self.at..self.at + 2) == Some(b"\\u") {
                                self.at += 2;
                                code = 0x10000 + ((code - 0xD800) << 10) + (self.hex4()?.wrapping_sub(0xDC00) & 0x3FF);
                            }
                            let c = char::from_u32(code).ok_or(format!("bad \\u at byte {}", self.at))?;
                            out.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes());
                        }
                        _ => return Err(format!("bad escape at byte {}", self.at)),
                    }
                }
                c => out.push(c),
            }
        }
        String::from_utf8(out).map_err(|e| e.to_string())
    }
}

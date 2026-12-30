//! TikTok through the user's browser. The extension loads one offscreen TikTok frame and makes
//! requests inside it, so TikTok's own scripts sign them
//! (msToken, X-Bogus, X-Gnarly, X-Dynosaur, ticket guard, csrf) exactly as when the user types in chat.
//! The extension connects to the WebSocket server on [`PATH`] with the
//! token Streamerz wrote next to it, and its hidden context closes when Streamerz does.

mod page;
mod recovery;
pub(crate) use recovery::recover;

use crate::commands::uri_component;
use crate::engine::Engine;
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;
use tokio::sync::{mpsc, oneshot};
use tokio_tungstenite::tungstenite::Message;

/// Where the extension connects, on the WebSocket server's port.
pub const PATH: &str = "/streamerz/tiktok";
/// Fixed by the public key in the extension's manifest.
pub const EXTENSION_ID: &str = "lhijoeeghjcohapolkfkacipklhbnecc";
/// The extension version this Streamerz is built with: what it writes to disk, and the signed Firefox
/// add-on it downloads. Store copies update themselves and may be newer; they work while their
/// protocol is in [`MIN_PROTOCOL`]..=[`PROTOCOL`].
pub const EXTENSION_VERSION: &str = "1.7.3";
/// The published Google Chrome Web Store extension ID.
pub const CHROME_STORE_ID: &str = "anckdakmhognoancpeefjlgicihplcjc";
/// The Chrome Web Store installation URL.
pub const CHROME_STORE_URL: &str = "https://chromewebstore.google.com/detail/anckdakmhognoancpeefjlgicihplcjc";
/// The published Microsoft Edge Add-ons product ID.
pub const EDGE_PRODUCT_ID: &str = "98d0235c-b425-4d57-82f0-26c1f0b7dc71";
/// The Microsoft Edge Add-ons installation URL.
pub const EDGE_STORE_URL: &str =
    "https://microsoftedge.microsoft.com/addons/detail/98d0235c-b425-4d57-82f0-26c1f0b7dc71";
/// The Mozilla Firefox Add-ons (AMO) extension ID.
pub const FIREFOX_GECKO_ID: &str = "tiktok-bridge@streamerz.app";
/// The messages this side speaks: the newest, and the oldest still understood. An extension outside
/// the range is refused with a reason saying which side to update.
const PROTOCOL: u64 = 2;
const MIN_PROTOCOL: u64 = 2;
/// How long one request in the tab may take (the first one opens and loads it).
const CALL: Duration = Duration::from_secs(45);
/// Unauthenticated hello frames are tiny JSON objects (~150 bytes).
const MAX_HELLO_BYTES: usize = 4096;
/// Upper bound for one JSON frame from the authenticated extension.
const MAX_MSG_BYTES: usize = 16 << 20;
/// Send a WebSocket ping after this much silence; close if nothing answers within PING_GRACE.
const IDLE_PING: Duration = Duration::from_secs(60);
const PING_GRACE: Duration = Duration::from_secs(30);
/// TikTok's chat box takes this many characters.
const MAX_CHARS: usize = 150;

/// Firefox's manifest and persistent background page (an event page's socket dies when it idles).
const FIREFOX_MANIFEST: &[u8] = include_bytes!("../assets/tiktok-extension/manifest.firefox.json");
const FIREFOX_BG_HTML: &[u8] = include_bytes!("../assets/tiktok-extension/tiktok/background.html");

/// The extension built into this version: what is placed when no newer release was downloaded.
const FILES: [(&str, &[u8]); 16] = [
    (
        "manifest.json",
        include_bytes!("../assets/tiktok-extension/manifest.json"),
    ),
    ("icon.png", include_bytes!("../assets/tiktok-extension/icon.png")),
    (
        "_locales/en/messages.json",
        include_bytes!("../assets/tiktok-extension/_locales/en/messages.json"),
    ),
    (
        "_locales/pt_BR/messages.json",
        include_bytes!("../assets/tiktok-extension/_locales/pt_BR/messages.json"),
    ),
    (
        "popup/logo.svg",
        include_bytes!("../assets/tiktok-extension/popup/logo.svg"),
    ),
    (
        "popup/model.js",
        include_bytes!("../assets/tiktok-extension/popup/model.js"),
    ),
    (
        "popup/popup.css",
        include_bytes!("../assets/tiktok-extension/popup/popup.css"),
    ),
    (
        "popup/popup.html",
        include_bytes!("../assets/tiktok-extension/popup/popup.html"),
    ),
    (
        "popup/popup.js",
        include_bytes!("../assets/tiktok-extension/popup/popup.js"),
    ),
    (
        "tiktok/background.js",
        include_bytes!("../assets/tiktok-extension/tiktok/background.js"),
    ),
    (
        "tiktok/bridge.js",
        include_bytes!("../assets/tiktok-extension/tiktok/bridge.js"),
    ),
    (
        "tiktok/frame.js",
        include_bytes!("../assets/tiktok-extension/tiktok/frame.js"),
    ),
    (
        "tiktok/offscreen.html",
        include_bytes!("../assets/tiktok-extension/tiktok/offscreen.html"),
    ),
    (
        "tiktok/offscreen.js",
        include_bytes!("../assets/tiktok-extension/tiktok/offscreen.js"),
    ),
    (
        "tiktok/protocol.js",
        include_bytes!("../assets/tiktok-extension/tiktok/protocol.js"),
    ),
    (
        "tiktok/state.js",
        include_bytes!("../assets/tiktok-extension/tiktok/state.js"),
    ),
];

/// The query keys TikTok's page sends with every webcast request (browser, device, region...), as seen
/// on its own chat sends; the rest of a page request's query is particular to it.
const COMMON: [&str; 30] = [
    "WebIdLastTime",
    "aid",
    "app_language",
    "app_name",
    "browser_language",
    "browser_name",
    "browser_online",
    "browser_platform",
    "browser_version",
    "channel",
    "cookie_enabled",
    "data_collection_enabled",
    "device_id",
    "device_platform",
    "focus_state",
    "from_page",
    "history_len",
    "is_fullscreen",
    "is_page_visible",
    "os",
    "priority_region",
    "referer",
    "region",
    "root_referer",
    "screen_height",
    "screen_width",
    "tz_name",
    "user_is_login",
    "verifyFp",
    "webcast_language",
];

/// Whether a WebSocket handshake comes from a browser extension.
pub fn from_extension(origin: Option<&str>) -> bool {
    origin.is_some_and(|o| {
        let clean = o.trim_end_matches('/');
        let host = clean
            .strip_prefix("chrome-extension://")
            .or_else(|| clean.strip_prefix("moz-extension://"));
        host.is_some_and(|h| !h.is_empty() && h.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
    })
}

/// The extension's folder (the browser loads it from there): see `extension_folder`.
pub fn folder() -> PathBuf {
    crate::extension_folder()
}

/// The same files for Firefox, with its own manifest, loaded as a temporary add-on in development.
pub fn firefox_folder() -> PathBuf {
    folder().with_file_name("tiktok-extension-firefox")
}

/// Whether version `a` ("1.2.0") comes before `b`.
pub fn older(a: &str, b: &str) -> bool {
    let mut ai = a.split('.').map(|n| n.parse::<u64>().unwrap_or(0));
    let mut bi = b.split('.').map(|n| n.parse::<u64>().unwrap_or(0));
    loop {
        match (ai.next(), bi.next()) {
            (None, None) => return false,
            (x, y) => match x.unwrap_or(0).cmp(&y.unwrap_or(0)) {
                std::cmp::Ordering::Less => return true,
                std::cmp::Ordering::Greater => return false,
                std::cmp::Ordering::Equal => {}
            },
        }
    }
}

/// Repository that publishes standalone Streamerz Bridge extension releases.
pub const EXTENSION_REPO: &str = "PedroZamecki/streamerz-extension";

/// Downloads Firefox's own add-on: the one of our newest signed release.
pub async fn firefox_xpi() -> Result<PathBuf, String> {
    use crate::{addons::Failure, i18n::trf};
    crate::addons::firefox().await.map_err(|why| {
        let version = &[("version", EXTENSION_VERSION)];
        match why {
            Failure::None => trf("accounts.tiktok_sending.firefox_missing", version),
            Failure::Mismatch => trf("accounts.tiktok_sending.firefox_bad", version),
            why => why.message().to_owned(),
        }
    })
}

/// A development restart reuses only the pairing explicitly created by Set up.
pub(crate) fn restore_pairing(c: &mut crate::Config) {
    if c.tiktok.bridge_token.is_empty() {
        if let Ok(bytes) = std::fs::read(folder().join("config.json")) {
            if let Ok(v) = serde_json::from_slice::<Value>(&bytes) {
                if let Some(token) = v["token"]
                    .as_str()
                    .filter(|t| t.len() == 64 && t.bytes().all(|b| b.is_ascii_hexdigit()))
                {
                    c.tiktok.bridge_token = token.into();
                }
            }
        }
    }
}

/// Whether sending through the browser is set up.
pub fn set_up(c: &crate::Config) -> bool {
    !c.tiktok.bridge_token.is_empty()
}

pub(crate) fn new_token() -> String {
    (0..4).map(|_| format!("{:016x}", crate::math::secure_u64())).collect()
}

/// The address the extension connects to: the WebSocket server's, on this machine.
pub(crate) fn server_url(c: &crate::Config) -> String {
    let w = &c.websockets;
    let host = match w.address.trim() {
        "" | "0.0.0.0" | "::" | "[::]" | "*" | "+" => "127.0.0.1",
        a => a,
    };
    if host.contains(':') && !host.starts_with('[') {
        format!("ws://[{host}]:{}{PATH}", w.port)
    } else {
        format!("ws://{host}:{}{PATH}", w.port)
    }
}

/// Sets sending up (a token, if there's none yet, and the local WebSocket server it connects to) and
/// writes the extension, with its settings, to [`folder`]. Returns the folder.
pub fn install(e: &Rc<Engine>) -> Result<PathBuf, String> {
    let need_change = {
        let c = e.config();
        !set_up(&c) || !c.websockets.auto_start
    };
    if need_change {
        let token = new_token();
        e.change(|c| {
            if c.tiktok.bridge_token.is_empty() {
                c.tiktok.bridge_token = token;
            }
            c.websockets.auto_start = true;
        });
    }
    write_files(&e.config())
}

/// What follows the setup page's address so the extension can pair with this Streamerz: where its
/// WebSocket server is and the token. A copy from a store reads it there; a copy written to disk also
/// has it in its config.json.
pub fn pairing(c: &crate::Config) -> String {
    format!(
        "#url={}&token={}",
        crate::commands::url_encode(&server_url(c)),
        c.tiktok.bridge_token
    )
}

/// The local setup guide opened as a tab in the chosen browser (and closed by the extension on pair).
pub fn setup_path() -> PathBuf {
    folder().with_file_name("tiktok-setup.html")
}

fn escape_html(s: &str) -> String {
    crate::fmt::escape_html(s).replace('\'', "&#39;")
}

fn escape_js(s: &str) -> String {
    serde_json::to_string(s)
        .unwrap_or_default()
        .replace('&', r"\u0026")
        .replace('<', r"\u003c")
        .replace('>', r"\u003e")
}

/// What the setup tab offers, by how the extension gets into the browser.
pub enum Setup<'a> {
    /// Chromium: its store, or the copy Streamerz keeps, loaded unpacked.
    Chromium { store: &'a str },
    /// Firefox: the signed add-on Streamerz downloaded; Firefox asks to add it.
    Firefox { addon: &'a std::path::Path },
    /// Firefox in development: the copy Streamerz keeps, as a temporary add-on.
    FirefoxTemporary,
}

/// One step of the setup tab: its text, then a value to copy or a link to follow.
struct Step {
    text: String,
    copy: Option<(String, String)>,
    link: Option<(String, String)>,
}

fn setup_html(browser: &str, extensions_page: &str, ext_folder: &std::path::Path, setup: &Setup) -> String {
    use crate::i18n::{tr, trf};
    let b = [("browser", browser)];
    let folder = ext_folder.display().to_string();
    let copy_addr = tr("accounts.tiktok_sending.page_copy_address").to_owned();
    let copy_dir = tr("accounts.tiktok_sending.page_copy_folder").to_owned();
    let step = |text: String| Step {
        text,
        copy: None,
        link: None,
    };
    let manual = |open: String, load: String, page: &str| {
        [
            Step {
                copy: Some((page.to_owned(), copy_addr.clone())),
                ..step(open)
            },
            Step {
                copy: Some((folder.clone(), copy_dir.clone())),
                ..step(load)
            },
        ]
    };
    let (lead, steps): (String, Vec<Step>) = match setup {
        Setup::Chromium { store } => {
            let mut steps = Vec::new();
            if !store.is_empty() {
                steps.push(Step {
                    link: Some((
                        (*store).to_owned(),
                        trf("accounts.tiktok_sending.page_store_button", &b),
                    )),
                    ..step(trf("accounts.tiktok_sending.page_store", &b))
                });
            }
            steps.extend(manual(
                trf("accounts.tiktok_sending.page_step_open", &b),
                tr("accounts.tiktok_sending.page_step_load").to_owned(),
                extensions_page,
            ));
            (tr("accounts.tiktok_sending.page_lead").to_owned(), steps)
        }
        Setup::Firefox { addon } => (
            trf("accounts.tiktok_sending.page_firefox_lead", &b),
            vec![Step {
                link: Some((
                    crate::browsers::file_url(addon),
                    trf("accounts.tiktok_sending.page_firefox_button", &b),
                )),
                ..step(trf("accounts.tiktok_sending.page_firefox_again", &b))
            }],
        ),
        Setup::FirefoxTemporary => (
            trf("accounts.tiktok_sending.page_firefox_temp_lead", &b),
            manual(
                tr("accounts.tiktok_sending.page_firefox_temp_open").to_owned(),
                tr("accounts.tiktok_sending.page_firefox_temp_load").to_owned(),
                FIREFOX_DEBUGGING,
            )
            .into(),
        ),
    };
    let title = escape_html(&trf("accounts.tiktok_sending.page_title", &b));
    let lead = escape_html(&lead);
    let copied_js = escape_js(tr("accounts.tiktok_sending.page_copied"));
    let mut sections = String::new();
    let mut binds = String::new();
    for (index, step) in steps.iter().enumerate() {
        sections += &format!("  <section>\n    <p class=\"step\">{}</p>\n", escape_html(&step.text));
        if let Some((value, label)) = &step.copy {
            let value_html = escape_html(value);
            sections += &format!(
                "    <div class=\"bar\"><code title=\"{value_html}\">{value_html}</code><button type=\"button\" id=\"copy-{index}\">{}</button></div>\n",
                escape_html(label)
            );
            binds += &format!("  bind(\"copy-{index}\", {});\n", escape_js(value));
        }
        if let Some((href, label)) = &step.link {
            sections += &format!(
                "    <div class=\"bar\"><a class=\"go\" href=\"{}\" target=\"_blank\" rel=\"noopener noreferrer\">{}</a></div>\n",
                escape_html(href),
                escape_html(label)
            );
        }
        sections += "  </section>\n";
    }
    format!(
        r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>{title}</title>
<style>
  :root {{ color-scheme: dark light; --bg:#09090b; --card:#18181b; --line:#27272a; --ink:#fafafa; --muted:#a1a1aa; --btn:#27272a; --btn-hover:#3f3f46; }}
  @media (prefers-color-scheme: light) {{
    :root {{ --bg:#fafafa; --card:#ffffff; --line:#e4e4e7; --ink:#09090b; --muted:#52525b; --btn:#f4f4f5; --btn-hover:#e4e4e7; }}
  }}
  * {{ box-sizing:border-box; }}
  body {{ margin:0; min-height:100vh; display:flex; align-items:center; justify-content:center; padding:24px; background:var(--bg); color:var(--ink); font:14px/1.5 system-ui,-apple-system,Segoe UI,Roboto,sans-serif; }}
  main {{ width:100%; max-width:620px; background:var(--card); border:1px solid var(--line); border-radius:12px; padding:24px; }}
  h1 {{ margin:0 0 6px; font-size:18px; font-weight:600; }}
  p.lead {{ margin:0 0 20px; color:var(--muted); }}
  section {{ border-top:1px solid var(--line); padding-top:16px; margin-top:16px; }}
  p.step {{ margin:0 0 10px; }}
  .bar {{ display:flex; gap:8px; align-items:center; }}
  code {{ flex:1; min-width:0; overflow:hidden; text-overflow:ellipsis; white-space:nowrap; padding:8px 10px; background:var(--bg); border:1px solid var(--line); border-radius:6px; font:13px/1.3 ui-monospace,SFMono-Regular,Consolas,monospace; }}
  button, a.go {{ flex:none; padding:8px 14px; background:var(--btn); color:var(--ink); border:1px solid var(--line); border-radius:6px; font:inherit; font-weight:500; cursor:pointer; text-decoration:none; }}
  button:hover, a.go:hover {{ background:var(--btn-hover); }}
</style>
</head>
<body>
<main>
  <h1>{title}</h1>
  <p class="lead">{lead}</p>
{sections}</main>
<script>
  const copied = {copied_js};
  function bind(id, text) {{
    const btn = document.getElementById(id);
    const label = btn.textContent;
    btn.addEventListener("click", async () => {{
      try {{
        await navigator.clipboard.writeText(text);
      }} catch {{
        const t = document.createElement("textarea");
        t.value = text;
        document.body.appendChild(t);
        t.select();
        document.execCommand("copy");
        t.remove();
      }}
      btn.textContent = copied;
      setTimeout(() => {{ btn.textContent = label; }}, 1400);
    }});
  }}
{binds}</script>
</body>
</html>
"#
    )
}

/// Firefox's page for temporary add-ons.
const FIREFOX_DEBUGGING: &str = "about:debugging#/runtime/this-firefox";

pub fn write_setup_page(
    browser: &str,
    extensions_page: &str,
    ext_folder: &std::path::Path,
    setup: &Setup,
) -> Result<PathBuf, String> {
    let path = setup_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|err| format!("can't create {}: {err}", parent.display()))?;
    }
    let html = setup_html(browser, extensions_page, ext_folder, setup);
    write_private(&path, html.as_bytes()).map_err(|err| format!("can't write {}: {err}", path.display()))?;
    Ok(path)
}

fn write_files(c: &crate::Config) -> Result<PathBuf, String> {
    write_dir(&folder(), c, "chromium")
}

/// Writes the Firefox copy (its own manifest) for a temporary add-on. Returns its folder.
pub fn write_firefox_files(c: &crate::Config) -> Result<PathBuf, String> {
    write_dir(&firefox_folder(), c, "firefox")
}

type Files = Vec<(String, std::borrow::Cow<'static, [u8]>)>;

/// The extension's files for `browser`, of the newest version there is: the release downloaded by
/// `addons`, or the one built into this Streamerz. An update of Streamerz never puts an older one back.
fn files(browser: &str) -> Files {
    let newer = crate::addons::stored(&crate::addons::BROWSER)
        .filter(|package| package.local || older(EXTENSION_VERSION, &package.manifest.version));
    if let Some(files) = newer.and_then(|package| unpacked(&package.file(Some(browser))?)) {
        return files;
    }
    let own = |(name, data): (&'static str, &'static [u8])| (name.to_owned(), data.into());
    if browser != "firefox" {
        return FILES.into_iter().map(own).collect();
    }
    FILES
        .into_iter()
        .filter(|(name, _)| !name.starts_with("tiktok/offscreen."))
        .map(|(name, data)| {
            (
                name,
                if name == "manifest.json" {
                    FIREFOX_MANIFEST
                } else {
                    data
                },
            )
        })
        .chain([("tiktok/background.html", FIREFOX_BG_HTML)])
        .map(own)
        .collect()
}

/// A downloaded extension's files, when every name stays inside its folder.
fn unpacked(archive: &[u8]) -> Option<Files> {
    let files = crate::zip::read(archive, 8 << 20).ok()?;
    let inside = |name: &str| {
        name.split('/').all(|part| {
            !part.is_empty()
                && !part.starts_with('.')
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
        })
    };
    (files.iter().any(|(name, _)| name == "manifest.json")
        && files.iter().all(|(name, _)| inside(name) && name != "config.json"))
    .then(|| files.into_iter().map(|(name, data)| (name, data.into())).collect())
}

/// The version of the extension in the folder the browser loads it from.
pub fn placed_version() -> Option<String> {
    version_in(&folder()).or_else(|| version_in(&firefox_folder()))
}

/// Puts the newest extension in its folder. One running from there restarts itself with the new files
/// when it connects again, so its connection is ended for it to do that now.
pub fn place(e: &Rc<Engine>) {
    let before = placed_build(&folder());
    refresh(&e.config());
    let running = e.tiktok_bridge.version();
    // The same version built again here has other files.
    let other = placed_build(&folder()) != before;
    if e.tiktok_bridge.is_connected() && (other || placed_version().is_some_and(|placed| older(&running, &placed))) {
        e.tiktok_bridge.restart();
    }
}

/// Which files were written to `dir` last.
fn placed_build(dir: &std::path::Path) -> Option<String> {
    let settings: Value = serde_json::from_slice(&std::fs::read(dir.join("config.json")).ok()?).ok()?;
    settings["build"].as_str().map(str::to_owned)
}

/// Whether the files in place aren't the ones there are now (built again here with the same version).
pub fn behind() -> bool {
    placed_build(&folder()).is_some_and(|placed| placed != build(&files("chromium")))
}

fn version_in(dir: &std::path::Path) -> Option<String> {
    let manifest: Value = serde_json::from_slice(&std::fs::read(dir.join("manifest.json")).ok()?).ok()?;
    manifest["version"].as_str().map(str::to_owned)
}

fn write_dir(dir: &std::path::Path, c: &crate::Config, browser: &str) -> Result<PathBuf, String> {
    write_files_to(dir, c, files(browser))
}

fn write_files_to(dir: &std::path::Path, c: &crate::Config, mut files: Files) -> Result<PathBuf, String> {
    let safe = |path: &std::path::Path| {
        crate::fileio::unlinked_dirs(dir, path).map_err(|err| format!("can't use {}: {err}", path.display()))
    };
    safe(dir)?;
    std::fs::create_dir_all(dir).map_err(|err| format!("can't create {}: {err}", dir.display()))?;
    let version = files
        .iter()
        .find(|(name, _)| name == "manifest.json")
        .and_then(|(_, bytes)| serde_json::from_slice::<Value>(bytes).ok())
        .and_then(|manifest| manifest["version"].as_str().map(str::to_owned));
    let mut made = build(&files);
    // A newer extension there stays (its download may be gone): only its settings are written.
    let local = crate::addons::local::folder(&crate::addons::BROWSER).is_some();
    if !local && matches!((&version, &version_in(dir)), (Some(ours), Some(there)) if older(ours, there)) {
        files.clear();
        made = placed_build(dir).unwrap_or(made);
    }
    let settings = json!({"url": server_url(c), "token": c.tiktok.bridge_token, "build": made});
    // Last: the new build in it is what tells the extension that every other file is there.
    files.push(("config.json".into(), settings.to_string().into_bytes().into()));
    for (name, bytes) in &files {
        let path = dir.join(name);
        safe(path.parent().unwrap_or(dir))?;
        // Unchanged files stay as they are: the browser notices nothing.
        if std::fs::read(&path).is_ok_and(|old| old == bytes.as_ref()) {
            continue;
        }
        crate::fileio::make_parent(&path)
            .map_err(|err| format!("can't create parent for {}: {err}", path.display()))?;
        write_private(&path, bytes).map_err(|err| format!("can't write {}: {err}", path.display()))?;
    }
    let _ = std::fs::remove_file(dir.join("config.js"));
    Ok(dir.to_path_buf())
}

/// A fingerprint of the extension's files: the extension restarts itself when it changes (a new
/// Streamerz wrote new ones), so the browser never runs old code against this version.
fn build(files: &Files) -> String {
    use sha2::Digest;
    let mut hash = sha2::Sha256::new();
    for (name, bytes) in files {
        hash.update(name.as_bytes());
        hash.update(bytes);
    }
    crate::fmt::hex(&hash.finalize()[..6])
}

/// Only the owner can read them: config.json holds the token. Written atomically via a temp file.
pub(crate) fn write_private(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    #[cfg(unix)]
    let private = Some(std::os::unix::fs::PermissionsExt::from_mode(0o600));
    #[cfg(not(unix))]
    let private = None;
    crate::fileio::replace(path, private, |f| std::io::Write::write_all(f, bytes))
}

/// At start, and when the WebSocket server's address changes: the extension's files follow this
/// version and the server's address (the browser reads them when it starts the extension).
pub fn refresh(c: &crate::Config) {
    if set_up(c) && folder().is_dir() {
        if let Err(err) = write_files(c) {
            crate::warn(format!("TikTok extension: {err}"));
        }
    }
    if set_up(c) && firefox_folder().is_dir() {
        if let Err(err) = write_firefox_files(c) {
            crate::warn(format!("TikTok extension: {err}"));
        }
    }
}

/// Turns sending off: the token goes (the extension is refused from then on) and so does its folder.
pub fn remove(e: &Rc<Engine>) {
    e.tiktok_bridge.stop_recovery();
    e.change(|c| {
        c.tiktok.bridge_token.clear();
        c.tiktok.bridge_browser.clear();
    });
    e.tiktok_bridge.disconnect();
    e.tiktok_bridge.refused.borrow_mut().clear();
    e.tiktok_bridge.refusal_kind.borrow_mut().take();
    let _ = std::fs::remove_dir_all(folder());
    let _ = std::fs::remove_dir_all(firefox_folder());
    let _ = std::fs::remove_file(setup_path());
}

/// For the MCP tool and the WebSocket request.
pub fn status(e: &Engine) -> Value {
    let b = &e.tiktok_bridge;
    json!({
        "setUp": set_up(&e.config()),
        "connected": b.is_connected(),
        "socketConnected": b.is_connected(),
        "loggedIn": b.logged_in(),
        "wsUrl": server_url(&e.config()),
        "protocol": {"minimum": MIN_PROTOCOL, "maximum": PROTOCOL},
        "user": b.user(),
        "avatar": b.avatar(),
        "ready": b.ready(),
        "loginRequired": b.login_required(),
        "error": b.sending_warning().map(str::to_owned).unwrap_or_else(|| b.error()),
        "version": b.version(),
        "latestVersion": EXTENSION_VERSION,
        "outdated": b.is_outdated(),
        "relays": b.relays(),
        "moderationHandoff": b.supports_moderation_handoff(),
        "telemetry": b.supports_telemetry(),
        // The ways the live is read, while it is: native, extension, browser.
        "feeds": e.tiktok().map(|t| t.feeds().iter().map(|(feed, state)| json!({
            "feed": feed.id(), "state": state.id()
        })).collect::<Vec<_>>()).unwrap_or_default(),
        "refused": b.refused(),
        "refusalKind": *b.refusal_kind.borrow(),
        "folder": folder().display().to_string(),
        "extensionId": EXTENSION_ID,
        "browsers": crate::browsers::installed().iter().map(|browser| json!({
            "name": browser.name, "running": browser.is_running(),
            "installs": browser.extension_installs(EXTENSION_ID, &folder())
        })).collect::<Vec<_>>()
    })
}

struct Link {
    tx: mpsc::UnboundedSender<String>,
    pending: HashMap<u64, oneshot::Sender<Value>>,
    next: u64,
    /// Which connection this is (a newer one replaces it).
    serial: u64,
}

struct PendingCall<'a> {
    bridge: &'a Bridge,
    serial: u64,
    id: u64,
}
impl Drop for PendingCall<'_> {
    fn drop(&mut self) {
        if let Some(link) = self
            .bridge
            .link
            .borrow_mut()
            .as_mut()
            .filter(|link| link.serial == self.serial)
        {
            link.pending.remove(&self.id);
        }
    }
}

/// What was known of the extension's TikTok page when its connection was lost, for when it comes back
/// with that same page.
struct Parked {
    page: String,
    params: Vec<(String, String)>,
    user: String,
    uid: String,
    avatar: String,
}

/// The waits before the account is read again after a failure: it recovers without anyone's help.
const REWARM: [u64; 4] = [if cfg!(test) { 1 } else { 5 }, 15, 30, 60];

/// How long one try at sending a message may take. The extension keeps the answer for the next try.
const SEND: Duration = Duration::from_secs(20);

/// Why a message wasn't sent, by what can be done about it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SendError {
    /// It never left: sending it again is safe.
    NotSent(String),
    /// It may have reached TikTok.
    Unknown(String),
    /// TikTok's side turned the request away without a word about the message: its page needs replacing.
    /// `sure` when the answer itself says that nothing was posted.
    Blocked { why: String, sure: bool },
    /// TikTok said no.
    Refused(String),
    /// Only the person can fix it (log in, set the extension up).
    NeedsPerson(String),
}

impl SendError {
    pub fn reason(&self) -> &str {
        match self {
            Self::NotSent(why)
            | Self::Unknown(why)
            | Self::Blocked { why, .. }
            | Self::Refused(why)
            | Self::NeedsPerson(why) => why,
        }
    }
}

/// The connected extension, if any, and what was learnt from its tab.
#[derive(Default)]
pub struct Bridge {
    recovery: recovery::Recovery,
    care: page::Care,
    /// The room and title saved at the start of this live, until an attempt may have reached TikTok.
    pub(crate) pending_title: RefCell<Option<(String, String)>>,
    link: RefCell<Option<Link>>,
    serial: std::cell::Cell<u64>,
    /// The page's common query, once read.
    params: RefCell<Option<Vec<(String, String)>>>,
    /// The browser's TikTok account (its @handle), once known.
    user: RefCell<String>,
    uid: RefCell<String>,
    avatar: RefCell<String>,
    version: RefCell<String>,
    ready: std::cell::Cell<bool>,
    login_required: std::cell::Cell<bool>,
    error: RefCell<String>,
    /// Why the last extension that tried was turned away (another protocol), until one connects.
    refused: RefCell<String>,
    refusal_kind: RefCell<Option<&'static str>>,
    warming: std::cell::Cell<bool>,
    refresh_pending: std::cell::Cell<bool>,
    /// The extension can relay a live's WebSocket (it said "relay" in its hello).
    relays: std::cell::Cell<bool>,
    /// The extension can explicitly hand off moderation to a signed-in TikTok tab.
    moderation_handoff: std::cell::Cell<bool>,
    /// The extension announced `"telemetry"` in `hello.features` (protocol v2 telemetry).
    telemetry: std::cell::Cell<bool>,
    /// Bumped whenever the connection, browser session cookie, or signed-in account changes.
    session_epoch: std::cell::Cell<u64>,
    /// Where the relayed socket's frames go, while one is open.
    relay: RefCell<Option<mpsc::Sender<Relayed>>>,
    /// The browser run's memory of keyed requests, by its own name for it: each runs once, and asked
    /// again gets the same answer. Empty for an extension that has none.
    ledger: RefCell<String>,
    /// The last account known, for what is written while it is read again.
    last_user: RefCell<String>,
    /// The TikTok page the extension has open (its own name for it).
    page: RefCell<String>,
    parked: RefCell<Option<Parked>>,
    /// Failed reads of the account in a row.
    rewarms: std::cell::Cell<usize>,
}

/// Validates a TikTok handle (strip leading `@`, 1..=64 ASCII alphanumeric/dot/underscore, not `.` or `..`).
pub fn validate_tiktok_handle(raw: &str) -> Option<String> {
    let clean = raw.trim().trim_start_matches('@');
    if clean.is_empty()
        || clean.len() > 64
        || matches!(clean, "." | "..")
        || !clean
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_'))
    {
        return None;
    }
    Some(clean.to_owned())
}

/// Which native TikTok page an explicit moderation handoff should focus or open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HandoffTarget {
    /// The channel's LIVE room (`https://www.tiktok.com/@<channel>/live`).
    Live,
    /// A specific viewer's TikTok profile (`https://www.tiktok.com/@<user>`).
    UserProfile(String),
}

/// Confirmed browser tab handoff returned by the opt-in TikTok extension.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HandoffOutcome {
    pub url: String,
    pub reused_tab: bool,
}

/// Explicit failure categories for a TikTok moderation handoff (never silently retried).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HandoffError {
    NotConnected,
    UnsupportedExtension,
    LoginRequired,
    InvalidTarget,
    StaleSession,
    Timeout,
    Failed(String),
}

/// What the extension's relayed WebSocket says.
pub enum Relayed {
    Frame(Vec<u8>),
    Closed(String),
}

const RELAY_FRAMES: usize = 4;
const RELAY_FRAME_BYTES: usize = 1 << 20;

impl Bridge {
    pub fn is_connected(&self) -> bool {
        self.link.borrow().is_some()
    }

    /// The TikTok account logged in to the browser ("" until known).
    pub fn user(&self) -> String {
        self.user.borrow().clone()
    }

    pub fn avatar(&self) -> String {
        self.avatar.borrow().clone()
    }

    pub fn version(&self) -> String {
        self.version.borrow().clone()
    }

    /// Older than the version this Streamerz is built with (a newer store copy is fine).
    pub fn is_outdated(&self) -> bool {
        let v = self.version.borrow();
        !v.is_empty() && older(&v, EXTENSION_VERSION)
    }

    pub fn refused(&self) -> String {
        self.refused.borrow().clone()
    }

    /// Invalid clients cannot replace the status of an already authenticated extension.
    fn note_refusal(&self, kind: &'static str, reason: String) {
        if self.is_connected() || *self.refused.borrow() == reason {
            return;
        }
        *self.refusal_kind.borrow_mut() = Some(kind);
        *self.refused.borrow_mut() = reason;
        crate::host::changed();
    }

    pub fn ready(&self) -> bool {
        self.ready.get()
    }
    pub fn login_required(&self) -> bool {
        self.login_required.get()
    }
    /// Whether the connected browser extension has a logged-in TikTok user (`None` until known).
    pub fn logged_in(&self) -> Option<bool> {
        if !self.is_connected() {
            None
        } else if self.login_required() {
            Some(false)
        } else if self.ready() {
            Some(!self.user().is_empty())
        } else {
            None
        }
    }
    pub fn error(&self) -> String {
        self.error.borrow().clone()
    }
    pub fn uid(&self) -> String {
        self.uid.borrow().clone()
    }
    #[cfg(test)]
    pub(crate) fn test_account(&self, user: &str, uid: &str) {
        *self.user.borrow_mut() = user.into();
        *self.uid.borrow_mut() = uid.into();
    }
    #[cfg(test)]
    pub(crate) fn test_state(&self, connected: bool, ready: bool, login_required: bool, user: &str) {
        if connected {
            let (tx, _rx) = mpsc::unbounded_channel();
            let serial = self.serial.get() + 1;
            self.serial.set(serial);
            *self.link.borrow_mut() = Some(Link {
                tx,
                pending: HashMap::new(),
                next: 0,
                serial,
            });
        } else {
            self.link.borrow_mut().take();
        }
        self.ready.set(ready);
        self.login_required.set(login_required);
        *self.user.borrow_mut() = user.into();
    }

    #[cfg(test)]
    pub(crate) fn test_handoff_link(
        &self,
        ready: bool,
        login_required: bool,
        user: &str,
        supports_handoff: bool,
    ) -> mpsc::UnboundedReceiver<String> {
        let (tx, rx) = mpsc::unbounded_channel();
        let serial = self.serial.get().wrapping_add(1);
        self.serial.set(serial);
        self.session_epoch.set(self.session_epoch.get().wrapping_add(1));
        *self.link.borrow_mut() = Some(Link {
            tx,
            pending: HashMap::new(),
            next: 0,
            serial,
        });
        self.ready.set(ready);
        self.login_required.set(login_required);
        self.moderation_handoff.set(supports_handoff);
        *self.user.borrow_mut() = user.into();
        self.error.borrow_mut().clear();
        rx
    }

    /// A ready extension that can send, and what it is asked.
    #[cfg(test)]
    pub(crate) fn test_sender(&self, ledger: &str) -> mpsc::UnboundedReceiver<String> {
        let rx = self.test_handoff_link(true, false, "pedrozamecki", false);
        *self.ledger.borrow_mut() = ledger.into();
        *self.params.borrow_mut() = Some(vec![("aid".into(), "1988".into())]);
        rx
    }

    #[cfg(test)]
    pub(crate) fn test_bump_session_epoch(&self) {
        self.session_epoch.set(self.session_epoch.get().wrapping_add(1));
    }

    #[cfg(test)]
    pub(crate) fn test_reply(&self, id: u64, reply: Value) -> bool {
        let waiting = self
            .link
            .borrow_mut()
            .as_mut()
            .and_then(|link| link.pending.remove(&id));
        match waiting {
            Some(tx) => tx.send(reply).is_ok(),
            None => false,
        }
    }

    #[cfg(test)]
    pub(crate) fn test_disconnect(&self) {
        self.disconnect();
    }

    /// Whether the connected extension can relay a live's WebSocket (1.5.0 and newer).
    pub fn relays(&self) -> bool {
        self.is_connected() && self.relays.get()
    }

    /// Whether the connected extension supports explicit native moderation handoff.
    pub fn supports_moderation_handoff(&self) -> bool {
        self.is_connected() && self.moderation_handoff.get()
    }

    /// Whether the connected extension negotiated protocol v2 telemetry (`hello_ack`/`pong`/`desktop_state`).
    pub fn supports_telemetry(&self) -> bool {
        self.is_connected() && self.telemetry.get()
    }

    /// A name for a message no other one had, in this run or an earlier one.
    pub fn message_id(&self) -> String {
        new_token()[..32].to_owned()
    }

    /// The memory of sent messages the connected browser has, if it has one. A lost answer can be asked
    /// for again without sending twice only while it is the one the message was first sent to.
    pub fn ledger(&self) -> Option<String> {
        let ledger = self.ledger.borrow().clone();
        (self.is_connected() && !ledger.is_empty()).then_some(ledger)
    }

    /// The account a message written now is for: the browser's, or the last one while it is read again.
    pub fn writing_as(&self) -> String {
        let user = self.user();
        if user.is_empty() {
            self.last_user.borrow().clone()
        } else {
            user
        }
    }

    fn forget_user(&self) {
        let user = std::mem::take(&mut *self.user.borrow_mut());
        if !user.is_empty() {
            *self.last_user.borrow_mut() = user;
        }
    }

    pub fn serial(&self) -> u64 {
        self.serial.get()
    }

    pub fn session_epoch(&self) -> u64 {
        self.session_epoch.get()
    }

    /// Explicitly opens or focuses the signed-in user's native TikTok LIVE moderation page or
    /// user profile in the authorized browser. Never exports cookies or triggers moderation actions.
    pub async fn open_moderation_handoff(
        &self,
        channel: &str,
        target: HandoffTarget,
        timeout: Duration,
    ) -> Result<HandoffOutcome, HandoffError> {
        let Some(clean_channel) = validate_tiktok_handle(channel) else {
            return Err(HandoffError::InvalidTarget);
        };
        if !self.is_connected() {
            return Err(HandoffError::NotConnected);
        }
        if !self.supports_moderation_handoff() {
            return Err(HandoffError::UnsupportedExtension);
        }
        if self.login_required() || !self.ready() || self.user().is_empty() {
            return Err(HandoffError::LoginRequired);
        }
        let expected_serial = self.serial.get();
        let expected_epoch = self.session_epoch.get();
        let expected_user = self.user();
        let (target_kind, user_handle) = match target {
            HandoffTarget::Live => ("live", None),
            HandoffTarget::UserProfile(raw) => {
                let Some(clean_user) = validate_tiktok_handle(&raw) else {
                    return Err(HandoffError::InvalidTarget);
                };
                ("user_profile", Some(clean_user))
            }
        };
        let mut msg = json!({
            "op": "moderation_handoff",
            "channel": clean_channel,
            "target": target_kind,
        });
        if let Some(ref user) = user_handle {
            msg["user"] = json!(user);
        }
        let reply = self.call_raw_with_timeout(msg, timeout).await?;
        if self.serial.get() != expected_serial
            || self.session_epoch.get() != expected_epoch
            || self.user() != expected_user
        {
            return Err(HandoffError::StaleSession);
        }
        if let Some(err) = reply.get("error").and_then(Value::as_str) {
            return match reply["code"].as_str() {
                Some("stale_session") => Err(HandoffError::StaleSession),
                Some("invalid_target") => Err(HandoffError::InvalidTarget),
                Some("login_required") => Err(HandoffError::LoginRequired),
                _ => Err(HandoffError::Failed(err.to_string())),
            };
        }
        let ok = reply["ok"].as_bool().unwrap_or(false);
        let url = reply["url"].as_str().unwrap_or_default();
        if !ok || !url.starts_with("https://www.tiktok.com/@") {
            return Err(HandoffError::Failed("invalid handoff reply from extension".into()));
        }
        Ok(HandoffOutcome {
            url: url.to_owned(),
            reused_tab: reply["reused"].as_bool().unwrap_or(false),
        })
    }

    /// Opens `url` (a live's WebSocket) in the extension's TikTok frame. Its frames come on the
    /// receiver until it closes, the extension goes, or another relay replaces it.
    pub async fn relay_open(&self, url: &str) -> Result<mpsc::Receiver<Relayed>, String> {
        if !self.relays() {
            return Err(NOT_CONNECTED.into());
        }
        let (tx, rx) = mpsc::channel(RELAY_FRAMES);
        *self.relay.borrow_mut() = Some(tx);
        // The frame gives the socket 20 seconds to open.
        let opened = tokio::time::timeout(
            Duration::from_secs(25),
            self.call_with(json!({"op": "relay_open", "url": url}), true),
        )
        .await
        .unwrap_or_else(|_| Err("the extension's TikTok frame didn't answer".into()));
        if let Err(err) = opened {
            self.relay.borrow_mut().take();
            return Err(err);
        }
        Ok(rx)
    }

    /// Sends `bytes` on the relayed socket (a heartbeat, an ack). No answer is awaited: a socket that
    /// stopped working shows in what it no longer receives.
    pub fn relay_send(&self, bytes: &[u8]) {
        use base64::Engine as _;
        if let Some(link) = self.link.borrow().as_ref() {
            let data = base64::engine::general_purpose::STANDARD.encode(bytes);
            let _ = link.tx.send(json!({"op": "relay_send", "data": data}).to_string());
        }
    }

    pub fn relay_close(&self) {
        self.relay.borrow_mut().take();
        if let Some(link) = self.link.borrow().as_ref() {
            let _ = link.tx.send(json!({"op": "relay_close"}).to_string());
        }
    }

    /// The extension's frame missed what the other ways got, more than once: it starts over with a new
    /// TikTok frame (and a new relay).
    pub fn relay_reset(&self) {
        self.relay.borrow_mut().take();
        if let Some(link) = self.link.borrow().as_ref() {
            let _ = link.tx.send(json!({"op": "relay_close", "reset": true}).to_string());
        }
    }

    /// Ends the extension's connection: it connects again by itself within seconds, with everything
    /// started over (for an extension whose reads keep falling behind).
    pub fn restart(&self) {
        if self.is_connected() {
            self.disconnect();
            self.parked.borrow_mut().take();
            crate::say("TikTok: Streamerz asked the browser extension to reconnect".into());
        }
    }

    /// A pushed relay message from the extension (no request ID). False when it isn't one.
    fn relayed(&self, v: &Value) -> bool {
        use base64::Engine as _;
        let message = match v["op"].as_str() {
            Some("relay_frame") => {
                let data = v["data"].as_str().unwrap_or_default();
                if data.len() > RELAY_FRAME_BYTES.div_ceil(3) * 4 {
                    self.relay.borrow_mut().take();
                    return true;
                }
                let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(data) else {
                    return true;
                };
                if bytes.len() > RELAY_FRAME_BYTES {
                    self.relay.borrow_mut().take();
                    return true;
                }
                Relayed::Frame(bytes)
            }
            Some("relay_closed") => {
                let why = v["reason"].as_str().filter(|r| !r.is_empty()).unwrap_or("closed");
                Relayed::Closed(format!("the extension's connection {why}"))
            }
            _ => return false,
        };
        let closed = matches!(message, Relayed::Closed(_));
        let mut relay = self.relay.borrow_mut();
        if relay.as_ref().is_some_and(|tx| tx.try_send(message).is_err()) || closed {
            relay.take();
        }
        true
    }

    /// Browser cookies stay in memory and are requested only when the reader connects.
    pub async fn session(&self) -> String {
        if !self.is_connected() {
            return String::new();
        }
        self.call(json!({"op": "session"}))
            .await
            .ok()
            .and_then(|v| v["cookie"].as_str().map(str::to_string))
            .unwrap_or_default()
    }

    pub async fn login(&self) -> Result<(), String> {
        self.call(json!({"op": "login"})).await.map(drop)
    }

    fn disconnect(&self) {
        crate::tiktok::gifts::invalidate();
        // Dropping the sender ends the connection's task, which closes the socket.
        self.link.borrow_mut().take();
        let params = self.params.borrow_mut().take();
        let page = std::mem::take(&mut *self.page.borrow_mut());
        if let (Some(params), false, true, false) = (params, page.is_empty(), self.ready(), self.user().is_empty()) {
            *self.parked.borrow_mut() = Some(Parked {
                page,
                params,
                user: self.user(),
                uid: self.uid(),
                avatar: self.avatar(),
            });
        }
        self.ledger.borrow_mut().clear();
        self.forget_user();
        self.uid.borrow_mut().clear();
        self.avatar.borrow_mut().clear();
        self.version.borrow_mut().clear();
        crate::roles::clear("tiktok");
        self.ready.set(false);
        self.login_required.set(false);
        self.warming.set(false);
        self.refresh_pending.set(false);
        self.relays.set(false);
        self.moderation_handoff.set(false);
        self.telemetry.set(false);
        self.session_epoch.set(self.session_epoch.get().wrapping_add(1));
        if let Some(relay) = self.relay.borrow_mut().take() {
            let _ = relay.try_send(Relayed::Closed("the extension disconnected".into()));
        }
        self.error.borrow_mut().clear();
        crate::host::changed();
    }

    /// Takes back what was known before the connection was lost, when the extension still has the same
    /// TikTok page open. False when it is another one: everything is read again.
    fn resume(&self, page: &str) -> bool {
        let parked = self.parked.borrow_mut().take();
        let Some(known) = parked.filter(|known| !page.is_empty() && known.page == page) else {
            return false;
        };
        *self.page.borrow_mut() = known.page;
        *self.params.borrow_mut() = Some(known.params);
        *self.user.borrow_mut() = known.user;
        *self.uid.borrow_mut() = known.uid;
        *self.avatar.borrow_mut() = known.avatar;
        self.ready.set(true);
        true
    }

    /// Sends one raw request with an explicit timeout and no side effects on the reader's `ready` flag.
    async fn call_raw_with_timeout(&self, mut msg: Value, timeout: Duration) -> Result<Value, HandoffError> {
        let (rx, id, serial) = {
            let mut link = self.link.borrow_mut();
            let l = link.as_mut().ok_or(HandoffError::NotConnected)?;
            l.next += 1;
            let id = l.next;
            msg["id"] = id.into();
            let (tx, rx) = oneshot::channel();
            l.pending.insert(id, tx);
            if l.tx.send(msg.to_string()).is_err() {
                l.pending.remove(&id);
                return Err(HandoffError::NotConnected);
            }
            (rx, id, l.serial)
        };
        let _pending = PendingCall {
            bridge: self,
            serial,
            id,
        };
        match tokio::time::timeout(timeout, rx).await {
            Ok(Ok(v)) => Ok(v),
            Ok(Err(_)) => Err(HandoffError::StaleSession),
            Err(_) => Err(HandoffError::Timeout),
        }
    }

    /// One request to the extension; its answer, or its error.
    async fn call(&self, msg: Value) -> Result<Value, String> {
        self.call_with(msg, false).await
    }

    /// `quiet`: a failure says nothing about the account or signing (a relay that didn't open), so it
    /// leaves the extension's state alone.
    async fn call_with(&self, msg: Value, quiet: bool) -> Result<Value, String> {
        // The path says what was asked. The query has the account's own signs.
        let url = msg["url"].as_str().unwrap_or_default();
        let path = url.split(['?', '#']).next().unwrap_or_default();
        let what = format!(
            "{} {}",
            msg["op"].as_str().unwrap_or_default(),
            path.trim_start_matches("https://")
        );
        let what = format!("TikTok: asked the browser for {}", what.trim());
        let began = std::time::Instant::now();
        let answer = self.answer_to(msg, quiet).await;
        let ms = began.elapsed().as_millis();
        match &answer {
            Ok(answer) => {
                let status = answer["status"].as_u64();
                let unusual = status.is_some_and(|s| {
                    s != 200
                        || answer["body"] == ""
                        || answer["trace"]["type"] == "text/html"
                        || answer["trace"]["check"].is_string()
                });
                let left_out = if !unusual {
                    crate::logs::seldom(&what, Duration::from_secs(60))
                } else {
                    Some(0)
                };
                if let Some(left_out) = left_out {
                    let detail = if unusual {
                        format!(", {}", page::describe(answer))
                    } else {
                        status.map_or_else(String::new, |s| format!(", HTTP {s}"))
                    };
                    crate::debug(format!(
                        "{what}: answered in {ms} ms{detail}{}",
                        crate::logs::more(left_out)
                    ));
                }
            }
            Err(error) => crate::debug(format!("{what}: failed after {ms} ms ({error})")),
        }
        answer
    }

    async fn answer_to(&self, mut msg: Value, quiet: bool) -> Result<Value, String> {
        let (rx, id, serial) = {
            let mut link = self.link.borrow_mut();
            let l = link.as_mut().ok_or(NOT_CONNECTED)?;
            l.next += 1;
            let id = l.next;
            msg["id"] = id.into();
            let (tx, rx) = oneshot::channel();
            l.pending.insert(id, tx);
            if l.tx.send(msg.to_string()).is_err() {
                l.pending.remove(&id);
                return Err(NOT_CONNECTED.into());
            }
            (rx, id, l.serial)
        };
        let _pending = PendingCall {
            bridge: self,
            serial,
            id,
        };
        let v = match tokio::time::timeout(CALL, rx).await {
            Ok(Ok(v)) => v,
            Ok(Err(_)) => return Err(NOT_CONNECTED.into()),
            Err(_) => {
                if self.serial.get() == serial && !quiet {
                    if let Some(l) = self.link.borrow_mut().as_mut().filter(|l| l.serial == serial) {
                        l.pending.retain(|_, tx| !tx.is_closed());
                    }
                    self.ready.set(false);
                    crate::host::changed();
                }
                return Err("TikTok didn't answer. Try again, or check Accounts > TikTok.".into());
            }
        };
        match v.get("error").and_then(Value::as_str) {
            Some(err) => {
                if self.serial.get() == serial && !quiet {
                    self.ready.set(false);
                    self.login_required
                        .set(v["code"] == "login_required" || err.starts_with("Log in to TikTok"));
                    *self.error.borrow_mut() = err.to_string();
                    crate::host::changed();
                }
                Err(err.to_string())
            }
            None => {
                if self.serial.get() == serial && (v.get("params").is_some() || v.get("status").is_some()) {
                    self.ready.set(true);
                    self.error.borrow_mut().clear();
                    crate::host::changed();
                }
                Ok(v)
            }
        }
    }

    /// The page's common query, kept until the session changes or a send fails.
    async fn params(&self) -> Result<Vec<(String, String)>, String> {
        if let Some(p) = self.params.borrow().clone() {
            return Ok(p);
        }
        let v = self.call(json!({"op": "page"})).await?;
        let p = common_params(&v["params"]);
        if p.iter().all(|(k, _)| k != "device_id") {
            return Err("TikTok's page didn't say which device it is".into());
        }
        *self.params.borrow_mut() = Some(p.clone());
        *self.page.borrow_mut() = v["page"].as_str().unwrap_or_default().chars().take(64).collect();
        Ok(p)
    }

    /// A request made inside the hidden frame: (HTTP status, body as JSON).
    async fn fetch(&self, url: &str, init: Value) -> Result<(u64, Value), String> {
        let v = self.call(json!({"op": "fetch", "url": url, "init": init})).await?;
        let status = v["status"].as_u64().unwrap_or(0);
        let body = v["body"].as_str().unwrap_or("");
        let json = serde_json::from_str(body).unwrap_or(Value::Null);
        Ok((status, json))
    }
}

const NOT_CONNECTED: &str = "the Streamerz for TikTok extension isn't connected (Accounts > TikTok)";
const NO_ANSWER: &str = "TikTok didn't answer";
const LINK_LOST: &str = "the connection to the browser was lost";

pub(crate) async fn gift_list(e: &Rc<Engine>, room: &str) -> Result<Value, String> {
    let b = &e.tiktok_bridge;
    let mut params = b.params().await?;
    params.retain(|(key, _)| key != "room_id");
    params.push(("room_id".into(), room.into()));
    let query = params
        .iter()
        .map(|(k, v)| format!("{}={}", uri_component(k), uri_component(v)))
        .collect::<Vec<_>>()
        .join("&");
    let url = format!("https://webcast.tiktok.com/webcast/gift/list/?{query}");
    let (status, body) = b.fetch(&url, json!({})).await?;
    if status != 200 {
        return Err(format!("TikTok gift list answered HTTP {status}"));
    }
    Ok(body)
}

/// The common keys of a page request's query, in the page's order.
fn common_params(v: &Value) -> Vec<(String, String)> {
    let Some(o) = v.as_object() else { return Vec::new() };
    o.iter()
        .filter(|(k, _)| COMMON.contains(&k.as_str()))
        .map(|(k, v)| (k.clone(), v.as_str().unwrap_or_default().to_string()))
        .collect()
}

/// TikTok's chat send, as its live page makes it: (URL, JSON body). The page's common query, with the
/// live's page as referer, then the message (TikTok's page puts it in both).
pub fn chat_request(
    params: &[(String, String)],
    channel: &str,
    room: &str,
    text: &str,
    now_ms: u64,
) -> (String, String) {
    let page = format!("https://www.tiktok.com/@{channel}/live");
    let mut query: Vec<(&str, String)> = params
        .iter()
        .map(|(k, v)| {
            let v = match k.as_str() {
                "referer" | "root_referer" => page.clone(),
                // A message is only ever typed into a page that's in front.
                "focus_state" | "is_page_visible" => "true".into(),
                _ => v.clone(),
            };
            (k.as_str(), v)
        })
        .collect();
    let now = now_ms.to_string();
    query.extend([
        ("room_id", room.to_string()),
        ("content", text.to_string()),
        ("emotes_with_index", String::new()),
        ("input_type", "0".into()),
        ("client_start_timestamp_millisecond", now),
    ]);
    query.sort_by(|a, b| a.0.cmp(b.0));
    let q: Vec<String> = query.iter().map(|(k, v)| format!("{k}={}", uri_component(v))).collect();
    let url = format!("https://webcast.tiktok.com/webcast/room/chat/?{}", q.join("&"));
    let body = json!({"room_id": room, "content": text, "emotes_with_index": "", "input_type": 0,
        "client_start_timestamp_millisecond": now_ms});
    (url, body.to_string())
}

/// TikTok's answer to a request: Ok, or why it refused.
fn answer(status: u64, body: &Value) -> Result<(), String> {
    match body["status_code"].as_i64() {
        Some(0) => Ok(()),
        Some(code) => {
            let d = &body["data"];
            let why = [&d["prompts"], &d["message"], &body["message"]]
                .into_iter()
                .filter_map(Value::as_str)
                .find(|s| !s.is_empty())
                .map_or_else(|| format!("error {code}"), str::to_string);
            Err(format!("TikTok: {why}"))
        }
        None if status != 200 => Err(format!("TikTok answered HTTP {status}")),
        None => Err("TikTok's answer was empty".into()),
    }
}

/// Native sticker encoding is not implemented. Never post an internal picture ID as chat text.
pub(crate) fn validate_message(text: &str) -> Result<(), String> {
    if text.trim().is_empty() {
        Err(crate::i18n::tr("chat.tiktok_empty").to_string())
    } else if text.chars().count() > MAX_CHARS {
        Err(crate::i18n::tr("chat.tiktok_too_long").to_string())
    } else if text.split("[tiktok:").skip(1).any(|tail| tail.contains(']')) {
        Err(crate::i18n::tr("chat.tiktok_stickers_unavailable").to_string())
    } else {
        Ok(())
    }
}

/// Tries once to send `text` to the live being read, as the browser's TikTok account. `key` names this
/// message: a second try with the same key can't post it twice (`Bridge::ledger`).
pub async fn send_message(e: &Rc<Engine>, text: &str, key: &str) -> Result<(), SendError> {
    validate_message(text).map_err(SendError::Refused)?;
    crate::engine::chatlog::sending("tiktok", text);
    let no_live = || SendError::NotSent("TikTok isn't connected to a live".into());
    if !e.tiktok_connected() {
        return Err(no_live());
    }
    let room = e.tiktok().and_then(|t| t.room_id()).ok_or_else(no_live)?;
    let channel = crate::tiktok::clean_tiktok_channel(&e.config().tiktok.channel);
    let b = &e.tiktok_bridge;
    let params = match tokio::time::timeout(SEND, b.params()).await {
        Ok(Ok(params)) => params,
        Ok(Err(why)) if b.login_required() => return Err(SendError::NeedsPerson(why)),
        Ok(Err(why)) => return Err(SendError::NotSent(why)),
        Err(_) => return Err(SendError::NotSent(NO_ANSWER.into())),
    };
    let (url, body) = chat_request(&params, &channel, &room, text, crate::templates::clock::now_ms());
    let mut request = json!({"op": "fetch", "url": url, "init": {"method": "POST",
        "headers": {"content-type": "application/json; charset=UTF-8"}, "body": body}});
    if b.ledger().is_some() {
        request["key"] = key.into();
    }
    let reply = match b.call_raw_with_timeout(request, SEND).await {
        Ok(reply) => reply,
        Err(HandoffError::NotConnected) => return Err(SendError::NotSent(NOT_CONNECTED.into())),
        Err(HandoffError::Timeout) => {
            b.note_said(format!("no answer from the browser in {} s", SEND.as_secs()));
            return Err(SendError::Unknown(NO_ANSWER.into()));
        }
        Err(_) => {
            b.note_said(LINK_LOST.into());
            return Err(SendError::Unknown(LINK_LOST.into()));
        }
    };
    let detail = page::describe(&reply);
    crate::debug(format!(
        "TikTok extension: chat reply on connection {}: {detail}",
        b.serial()
    ));
    b.note_said(detail);
    let result = sent(&reply);
    match &result {
        Ok(()) => {
            b.ready.set(true);
            b.error.borrow_mut().clear();
            b.page_worked();
        }
        Err(SendError::NeedsPerson(why)) => {
            b.ready.set(false);
            b.login_required.set(true);
            *b.error.borrow_mut() = why.clone();
            crate::host::changed();
        }
        // Read the page's query again next time, in case it was what TikTok didn't like.
        Err(_) => {
            b.params.borrow_mut().take();
        }
    }
    result
}

/// What the extension's answer says became of a message.
fn sent(reply: &Value) -> Result<(), SendError> {
    if let Some(why) = reply["error"].as_str() {
        let why = why.to_owned();
        return Err(match reply["code"].as_str() {
            Some("login_required") => SendError::NeedsPerson(why),
            Some("not_sent") => SendError::NotSent(why),
            _ if why.starts_with("Log in to TikTok") => SendError::NeedsPerson(why),
            _ => SendError::Unknown(why),
        });
    }
    let status = reply["status"].as_u64().unwrap_or(0);
    let body = serde_json::from_str(reply["body"].as_str().unwrap_or("")).unwrap_or(Value::Null);
    answer(status, &body).map_err(|why| {
        // A status code is TikTok's word on it. Without one, nobody knows.
        if body["status_code"].is_i64() {
            SendError::Refused(why)
        } else if (400..500).contains(&status) {
            SendError::Blocked { why, sure: true }
        } else if (200..300).contains(&status) && body.is_null() {
            SendError::Blocked { why, sure: false }
        } else {
            SendError::Unknown(why)
        }
    })
}

async fn webcast_post(e: &Rc<Engine>, endpoint: &str, body: Value) -> Result<(), String> {
    webcast_try(e, endpoint, body)
        .await
        .map_err(|failed| failed.reason().to_owned())
}

/// [`webcast_post`], saying whether a failed request may still have reached TikTok.
async fn webcast_try(e: &Rc<Engine>, endpoint: &str, mut body: Value) -> Result<(), SendError> {
    let no_live = || SendError::NotSent("TikTok isn't connected to a live".into());
    if !e.tiktok_connected() {
        return Err(no_live());
    }
    let room = e.tiktok().and_then(|t| t.room_id()).ok_or_else(no_live)?;
    let b = &e.tiktok_bridge;
    let params = b.params().await.map_err(SendError::NotSent)?;
    if !b.is_connected() {
        return Err(SendError::NotSent(NOT_CONNECTED.into()));
    }
    let mut query: Vec<(&str, String)> = params
        .iter()
        .filter(|(k, _)| k != "room_id")
        .map(|(k, v)| (k.as_str(), v.clone()))
        .collect();
    query.push(("room_id", room.clone()));
    query.sort_by(|a, b| a.0.cmp(b.0));
    let q: Vec<String> = query.iter().map(|(k, v)| format!("{k}={}", uri_component(v))).collect();
    let url = format!("https://webcast.tiktok.com/webcast/room/{endpoint}/?{}", q.join("&"));
    body["room_id"] = room.into();
    let init = json!({"method": "POST", "headers": {"content-type": "application/json; charset=UTF-8"}, "body": body.to_string()});
    let serial = b.serial();
    let (status, json) = match b.fetch(&url, init).await {
        Ok(answer) => answer,
        Err(why) => {
            b.note_said(format!("{endpoint}: {why}"));
            if b.serial() == serial {
                b.replace_page().await;
            }
            return Err(SendError::Unknown(why));
        }
    };
    let r = answer(status, &json);
    if r.is_err() {
        b.params.borrow_mut().take();
        // Nothing TikTok would say: the page is what fails, for this and for the messages too.
        if json.is_null() && status < 500 {
            b.note_said(format!("{endpoint}: TikTok answered HTTP {status} with nothing in it"));
            b.replace_page().await;
        }
    }
    r.map_err(SendError::Refused)
}

/// Sets stream title on TikTok LIVE for the broadcaster.
pub async fn set_stream_title(e: &Rc<Engine>, title: &str) -> Result<(), String> {
    webcast_post(e, "update_room", json!({"title": title})).await
}

/// [`set_stream_title`] for the title saved for a live, which is tried again when that is safe.
pub(crate) async fn set_saved_title(e: &Rc<Engine>, title: &str) -> Result<(), SendError> {
    webcast_try(e, "update_room", json!({"title": title})).await
}

/// Pins a chat comment in TikTok LIVE chat.
pub async fn pin_comment(e: &Rc<Engine>, comment_id: &str) -> Result<(), String> {
    webcast_post(e, "pin_comment", json!({"comment_id": comment_id, "action_type": 1})).await
}

/// Unpins the current pinned comment in TikTok LIVE chat.
pub async fn unpin_comment(e: &Rc<Engine>) -> Result<(), String> {
    webcast_post(e, "pin_comment", json!({"action_type": 2})).await
}

/// How long a TikTok LIVE mute lasts: TikTok's own choices (5 s, 30 s, 1 min, 5 min) or the whole
/// live (0). A longer timeout becomes the whole live, a shorter one the next choice up.
pub fn mute_seconds(secs: u64) -> u64 {
    match secs {
        0 => 0,
        1..=5 => 5,
        6..=30 => 30,
        31..=60 => 60,
        61..=300 => 300,
        _ => 0,
    }
}

/// The mute TikTok's live page sends: (silence type, duration). Type 0 is the whole live.
fn silence(secs: u64) -> (u8, u64) {
    match mute_seconds(secs) {
        0 => (0, 0),
        secs => (1, secs),
    }
}

/// Mutes a viewer in the live being read, as TikTok's live page does for its host and moderators.
pub async fn mute(e: &Rc<Engine>, user_id: &str, sec_uid: &str, secs: u64) -> Result<(), String> {
    let (silence_type, duration) = silence(secs);
    webcast_post(
        e,
        "silence",
        json!({"user_id": user_id, "sec_user_id": sec_uid, "silence_type": silence_type, "duration": duration}),
    )
    .await
}

/// Lets a muted viewer comment again.
pub async fn unmute(e: &Rc<Engine>, user_id: &str, sec_uid: &str) -> Result<(), String> {
    webcast_post(e, "unsilence", json!({"user_id": user_id, "sec_user_id": sec_uid})).await
}

/// Removes a viewer from the live and keeps them out of it (TikTok's Block in a live).
pub async fn block(e: &Rc<Engine>, user_id: &str, sec_uid: &str) -> Result<(), String> {
    webcast_post(e, "kick/user", json!({"kick_uid": user_id, "sec_kick_uid": sec_uid})).await
}

/// What TikTok's profile card says about `target_uid` in the live being read: `sec_uid`, and under
/// `user_attr` whether they moderate it (`is_admin`, `admin_permissions`: 2 mute, 3 block) or are muted.
pub async fn profile_card(e: &Rc<Engine>, target_uid: &str) -> Result<Value, String> {
    let room = e
        .tiktok()
        .and_then(|t| t.room_id())
        .ok_or("TikTok isn't connected to a live")?;
    let b = &e.tiktok_bridge;
    let mut params = b.params().await?;
    params.retain(|(key, _)| !["room_id", "aid"].contains(&key.as_str()));
    params.extend([
        ("current_room_id".into(), room),
        ("owner_user_id".into(), crate::webcast::room_facts().owner),
        ("target_uid".into(), target_uid.into()),
        ("aid".into(), "1988".into()),
        ("request_from".into(), "profile_card_v2".into()),
    ]);
    let query = params
        .iter()
        .map(|(k, v)| format!("{}={}", uri_component(k), uri_component(v)))
        .collect::<Vec<_>>()
        .join("&");
    let (status, body) = b
        .fetch(&format!("https://webcast.tiktok.com/webcast/user/?{query}"), json!({}))
        .await?;
    answer(status, &body)?;
    Ok(body["data"].clone())
}

/// The public reader's room endpoint, signed by the browser when public lookup fails.
pub(crate) async fn room_id(e: &Rc<Engine>, channel: &str) -> Result<u64, crate::webcast::RoomLookupError> {
    use crate::webcast::RoomLookupError;
    let b = &e.tiktok_bridge;
    let url = crate::webcast::user_room_url(channel).replace("user_is_login=false", "user_is_login=true");
    let (status, body) = b.fetch(&url, json!({})).await.map_err(RoomLookupError::Transient)?;
    if status != 200 {
        return Err(RoomLookupError::Transient(format!("TikTok answered HTTP {status}")));
    }
    crate::webcast::room_from_response(channel, &body, b.user().eq_ignore_ascii_case(channel)).await
}

/// Search uses TikTok's signed web request, in the same hidden context as sending.
pub async fn search(e: &Rc<Engine>, query: &str) -> Result<Vec<crate::search::Found>, String> {
    let v = e
        .tiktok_bridge
        .call(json!({"op": "search", "query": query.trim()}))
        .await?;
    let body: Value = serde_json::from_str(v["body"].as_str().unwrap_or_default())
        .map_err(|_| "TikTok's search didn't answer. Try again.".to_string())?;
    answer(v["status"].as_u64().unwrap_or(0), &body)?;
    Ok(crate::search::tiktok_found(&body))
}

/// Explicit recovery reloads identity and signing state, never a chat send.
pub(crate) fn retry(e: &Rc<Engine>) -> Result<(), String> {
    if !e.tiktok_bridge.is_connected() {
        return Err(NOT_CONNECTED.into());
    }
    warm(e, e.tiktok_bridge.serial.get());
    Ok(())
}

fn warm(e: &Rc<Engine>, serial: u64) {
    let b = &e.tiktok_bridge;
    if b.serial.get() != serial || !b.is_connected() {
        return;
    }
    if b.warming.replace(true) {
        b.refresh_pending.set(true);
        return;
    }
    crate::tiktok::gifts::invalidate();
    b.ready.set(false);
    b.login_required.set(false);
    let previous = b.user();
    b.session_epoch.set(b.session_epoch.get().wrapping_add(1));
    b.forget_user();
    b.uid.borrow_mut().clear();
    b.avatar.borrow_mut().clear();
    crate::roles::clear("tiktok");
    b.params.borrow_mut().take();
    b.error.borrow_mut().clear();
    crate::host::changed();
    let e = e.clone();
    tokio::task::spawn_local(async move {
        let b = &e.tiktok_bridge;
        let r = async {
            b.params().await?;
            let (status, v) = b
                .fetch("https://www.tiktok.com/passport/web/account/info/?aid=1988", json!({}))
                .await?;
            if status != 200 {
                return Err(format!("TikTok answered HTTP {status}"));
            }
            Ok(v)
        }
        .await;
        if b.serial.get() != serial || !b.is_connected() {
            return;
        }
        match r {
            Ok(v) => {
                *b.user.borrow_mut() = v["data"]["username"].as_str().unwrap_or_default().to_string();
                *b.uid.borrow_mut() = v["data"]["user_id_str"].as_str().unwrap_or_default().to_string();
                *b.avatar.borrow_mut() = crate::webcast::json_avatar_url(
                    &v["data"],
                    &["avatar_url", "avatar_thumb", "avatar_medium", "avatar_larger"],
                )
                .unwrap_or_default();
                let user = b.user();
                if user.is_empty() {
                    b.uid.borrow_mut().clear();
                    b.login_required.set(true);
                }
                if previous != user {
                    b.session_epoch.set(b.session_epoch.get().wrapping_add(1));
                }
                // Passport sometimes omits the avatar. Reuse signed search, then public profile once.
                if b.avatar().is_empty() && !user.is_empty() {
                    let mut picture = search(&e, &user)
                        .await
                        .ok()
                        .and_then(|found| found.into_iter().find(|p| p.handle.eq_ignore_ascii_case(&user)))
                        .map(|p| p.picture)
                        .filter(|url| crate::webcast::pick_image_url([url.as_str()]).is_some())
                        .unwrap_or_default();
                    if picture.is_empty() {
                        picture = crate::webcast::public_profile(&user).await.0.unwrap_or_default();
                    }
                    if b.serial.get() != serial || !b.is_connected() {
                        return;
                    }
                    *b.avatar.borrow_mut() = picture;
                }
                let avatar = b.avatar();
                if !user.is_empty() && !avatar.is_empty() {
                    crate::core::accounts::remember_channel_profile("tiktok", &user, Some(&avatar), Some(&user));
                }
                b.error.borrow_mut().clear();
                b.ready.set(true);
                b.rewarms.set(0);
                crate::core::stream::tiktok_title_ready(&e);
                let _ = crate::tiktok::gifts::refresh(&e).await;
                if b.serial.get() != serial || !b.is_connected() {
                    return;
                }
                e.settle_role("tiktok");
                let user = b.user();
                if !user.is_empty() && e.config().tiktok.channel.trim().is_empty() {
                    e.change(|c| c.tiktok.channel = user);
                    if !e.dev() && !e.config().tiktok.manual_connect {
                        e.tiktok_start().send(crate::tiktok::TikTokCmd::Connect);
                    }
                }
                if previous != b.user() && (e.tiktok_connected() || e.tiktok_standby()) {
                    if let Some(t) = e.tiktok() {
                        t.send(crate::tiktok::TikTokCmd::Connect);
                    }
                }
            }
            Err(err) => {
                b.ready.set(false);
                let tries = b.rewarms.get();
                b.rewarms.set(tries + 1);
                // Said once: the tries after it are quiet until one works.
                if tries == 0 || b.login_required() {
                    crate::warn(format!("TikTok extension: {err}"));
                }
                *b.error.borrow_mut() = err;
                if !b.login_required() {
                    warm_again(&e, serial, REWARM[tries.min(REWARM.len() - 1)]);
                }
                if !previous.is_empty() && (e.tiktok_connected() || e.tiktok_standby()) {
                    if let Some(t) = e.tiktok() {
                        t.send(crate::tiktok::TikTokCmd::Connect);
                    }
                }
            }
        }
        crate::host::changed();
        push_desktop_state(&e);
        b.warming.set(false);
        if b.refresh_pending.replace(false) {
            warm(&e, serial);
        }
    });
}

/// The same TikTok page is back: only what the lost connection cleared elsewhere is read again.
fn resumed(e: &Rc<Engine>, serial: u64) {
    crate::core::stream::tiktok_title_ready(e);
    push_desktop_state(e);
    let e = e.clone();
    tokio::task::spawn_local(async move {
        let _ = crate::tiktok::gifts::refresh(&e).await;
        if e.tiktok_bridge.serial.get() == serial && e.tiktok_bridge.is_connected() {
            e.settle_role("tiktok");
        }
    });
}

/// Reads the account again in a while, unless something else got there first.
fn warm_again(e: &Rc<Engine>, serial: u64, secs: u64) {
    let e = e.clone();
    let epoch = e.tiktok_bridge.session_epoch();
    crate::debug(format!("TikTok extension: checking the account again in {secs} s"));
    tokio::task::spawn_local(async move {
        tokio::time::sleep(Duration::from_secs(secs)).await;
        let b = &e.tiktok_bridge;
        if b.session_epoch() == epoch && !b.ready() && !b.login_required() {
            warm(&e, serial);
        }
    });
}

pub(crate) fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// Why an extension's hello can't be served: a protocol this Streamerz doesn't speak, and which side
/// to update.
fn refusal(hello: &Value) -> Option<String> {
    use crate::i18n::trf;
    let protocol = hello["protocol"].as_u64().unwrap_or(0);
    let version = hello["version"].as_str().unwrap_or("?");
    if protocol > PROTOCOL {
        Some(trf(
            "accounts.tiktok_sending.streamerz_too_old",
            &[("version", version)],
        ))
    } else if protocol < MIN_PROTOCOL {
        Some(trf(
            "accounts.tiktok_sending.extension_too_old",
            &[("version", version), ("latest", EXTENSION_VERSION)],
        ))
    } else {
        None
    }
}

/// Build the protocol v2 `desktop_state` telemetry message matching `protocol/v2.schema.json`.
pub fn desktop_state_message(e: &Engine) -> Value {
    let room = if e.tiktok_connected() {
        validate_tiktok_handle(&e.config().tiktok.channel).map(|handle| json!({"handle": handle}))
    } else {
        None
    };
    let (depth, limit, state, next_send_at) = e.tiktok_queue_telemetry();
    let twitch = usize::from(e.moderator_bridge.feed("twitch") == Some(true));
    let youtube = usize::from(e.moderator_bridge.feed("youtube") == Some(true));
    json!({
        "op": "desktop_state",
        "room": room,
        "queue": {
            "depth": depth,
            "limit": limit,
            "state": state,
            "nextSendAt": next_send_at,
        },
        "moderation": {
            "twitch": twitch,
            "youtube": youtube,
        },
    })
}

/// Push `desktop_state` to the connected extension if it negotiated `"telemetry"` in `hello.features`.
pub fn push_desktop_state(e: &Engine) {
    let b = &e.tiktok_bridge;
    if !b.supports_telemetry() {
        return;
    }
    if let Some(link) = b.link.borrow().as_ref() {
        let _ = link.tx.send(desktop_state_message(e).to_string());
    }
}

/// One connection from the extension, until it closes. The first message must be its hello, with
/// this install's token.
pub async fn serve<S>(e: Rc<Engine>, ws: tokio_tungstenite::WebSocketStream<S>)
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
{
    let (mut sink, mut stream) = ws.split();
    let hello = match tokio::time::timeout(
        Duration::from_millis(if cfg!(test) { 250 } else { 10000 }),
        stream.next(),
    )
    .await
    {
        Ok(Some(Ok(Message::Text(t)))) if t.len() <= MAX_HELLO_BYTES => {
            serde_json::from_str::<Value>(&t).unwrap_or(Value::Null)
        }
        Ok(Some(Ok(Message::Text(_)))) => {
            crate::warn("TikTok extension: hello too large".into());
            let _ = tokio::time::timeout(PING_GRACE, sink.close()).await;
            return;
        }
        other => {
            let why = match other {
                Err(_) => "timed out waiting for hello".to_owned(),
                Ok(Some(Err(err))) => format!("read failed before hello ({err})"),
                Ok(Some(Ok(Message::Close(_)))) | Ok(None) => "connection closed before hello".to_owned(),
                _ => "expected a text hello".to_owned(),
            };
            crate::warn(format!("TikTok extension: {why}"));
            return;
        }
    };
    // Even on loopback a browser can stop reading while the socket is still open.
    macro_rules! send {
        ($message:expr) => {
            match tokio::time::timeout(PING_GRACE, sink.send($message)).await {
                Ok(Ok(())) => Ok(()),
                Ok(Err(err)) => Err(format!("write failed ({err})")),
                Err(_) => Err("write timed out".to_owned()),
            }
        };
    }
    let token = e.config().tiktok.bridge_token.clone();
    if token.is_empty() || hello["op"] != "hello" || !same(hello["token"].as_str().unwrap_or(""), &token) {
        e.tiktok_bridge.note_refusal(
            "pairing",
            crate::i18n::tr("accounts.tiktok_sending.pairing_refused").into(),
        );
        crate::warn(
            "TikTok extension: refused a connection with a wrong token (set it up again in Accounts > TikTok)".into(),
        );
        let refused = json!({"op": "hello_refused", "reason": "pairing"}).to_string();
        let _ = send!(Message::Text(refused.into()));
        let _ = tokio::time::timeout(PING_GRACE, sink.close()).await;
        return;
    }
    // Turned off in Settings: the browser keeps its pairing and opens nothing for it.
    if !e.uses("tiktok") {
        let off = json!({"op": "hello_refused", "reason": "disabled"}).to_string();
        let _ = send!(Message::Text(off.into()));
        let _ = tokio::time::timeout(PING_GRACE, sink.close()).await;
        return;
    }
    if let Some(why) = refusal(&hello) {
        crate::warn(format!("TikTok extension: {why}"));
        e.tiktok_bridge.note_refusal("protocol", why);
        let refused = json!({
            "op": "hello_refused",
            "reason": "protocol",
            "minimum": MIN_PROTOCOL,
            "maximum": PROTOCOL,
        })
        .to_string();
        let _ = send!(Message::Text(refused.into()));
        let _ = tokio::time::timeout(PING_GRACE, sink.close()).await;
        return;
    }
    let b = &e.tiktok_bridge;
    b.stop_recovery();
    b.refused.borrow_mut().clear();
    b.refusal_kind.borrow_mut().take();
    let serial = b.serial.get() + 1;
    b.serial.set(serial);
    let (tx, mut rx) = mpsc::unbounded_channel::<String>();
    b.disconnect();
    let ver = hello["version"].as_str().unwrap_or("").to_string();
    *b.version.borrow_mut() = ver;
    let has_feature = |name: &str| {
        hello["features"]
            .as_array()
            .is_some_and(|f| f.iter().any(|f| f == name))
    };
    let wants_telemetry = has_feature("telemetry");
    let diagnostics = wants_telemetry && has_feature("diagnostics");
    b.relays.set(has_feature("relay"));
    b.moderation_handoff.set(has_feature("moderation_handoff"));
    b.telemetry.set(wants_telemetry);
    if has_feature("once") {
        *b.ledger.borrow_mut() = hello["ledger"].as_str().unwrap_or_default().to_owned();
    }
    b.rewarms.set(0);
    if wants_telemetry {
        let ack = json!({
            "op": "hello_ack",
            "protocol": PROTOCOL,
            "minimum": MIN_PROTOCOL,
            "maximum": PROTOCOL,
            "features": ["telemetry", "relay", "moderation_handoff", "once", "resume", "diagnostics"],
        })
        .to_string();
        let _ = tx.send(ack);
    }
    *b.link.borrow_mut() = Some(Link {
        tx,
        pending: HashMap::new(),
        next: 0,
        serial,
    });
    if wants_telemetry {
        push_desktop_state(&e);
    }
    let version = hello["version"]
        .as_str()
        .filter(|s| crate::addons::version(s).is_some())
        .unwrap_or("unknown");
    crate::debug(format!(
        "TikTok extension: connection {serial}, version {version}, protocol {PROTOCOL}, diagnostics {diagnostics}, saved answers {}, relay {}",
        b.ledger().is_some(), b.relays()
    ));
    if b.resume(hello["resume"].as_str().unwrap_or_default()) {
        crate::say("TikTok: the browser extension is back".into());
        resumed(&e, serial);
    } else {
        crate::say("TikTok: the browser extension connected".into());
        warm(&e, serial);
    }
    crate::host::changed();
    let idle = tokio::time::sleep(IDLE_PING);
    tokio::pin!(idle);
    let mut pinged = false;
    let reason = loop {
        tokio::select! {
            out = rx.recv() => match out {
                Some(text) => if let Err(why) = send!(Message::Text(text.into())) { break why },
                None => break "closed by Streamerz".to_owned(),
            },
            _ = &mut idle => {
                if pinged {
                    break "no reply to ping".to_owned();
                }
                if let Err(why) = send!(Message::Ping(Vec::new().into())) {
                    break why;
                }
                pinged = true;
                idle.as_mut().reset(tokio::time::Instant::now() + PING_GRACE);
            }
            m = stream.next() => match m {
                Some(Ok(Message::Text(t))) => {
                    pinged = false;
                    idle.as_mut().reset(tokio::time::Instant::now() + IDLE_PING);
                    if !b.link.borrow().as_ref().is_some_and(|l| l.serial == serial) {
                        break "replaced by another connection".to_owned();
                    }
                    if t.len() > MAX_MSG_BYTES {
                        continue;
                    }
                    let Ok(v) = serde_json::from_str::<Value>(&t) else { continue };
                    if v["op"] == "ping" {
                        if let Some(seq) = v["seq"].as_u64() {
                            let pong = json!({"op": "pong", "seq": seq}).to_string();
                            if let Err(why) = send!(Message::Text(pong.into())) {
                                break why;
                            }
                        }
                        continue;
                    }
                    if v["op"] == "diagnostic" {
                        if diagnostics {
                            if let Some(event) = v["code"].as_str().and_then(page::diagnostic) {
                                crate::debug(format!("TikTok extension: connection {serial}, {event}"));
                            }
                        }
                        continue;
                    }
                    if v["op"] == "session_changed" {
                        crate::debug("TikTok extension: checking the account again after a session change".into());
                        b.session_epoch.set(b.session_epoch.get().wrapping_add(1));
                        warm(&e, serial);
                        continue;
                    }
                    if b.relayed(&v) { continue; }
                    let Some(id) = v["id"].as_u64() else { continue };
                    let waiting = b
                        .link
                        .borrow_mut()
                        .as_mut()
                        .filter(|l| l.serial == serial)
                        .and_then(|l| l.pending.remove(&id));
                    if let Some(w) = waiting {
                        let _ = w.send(v);
                    }
                }
                Some(Ok(Message::Ping(payload))) => {
                    pinged = false;
                    idle.as_mut().reset(tokio::time::Instant::now() + IDLE_PING);
                    if let Err(why) = send!(Message::Pong(payload)) {
                        break why;
                    }
                }
                Some(Ok(Message::Pong(_))) => {
                    pinged = false;
                    idle.as_mut().reset(tokio::time::Instant::now() + IDLE_PING);
                }
                Some(Ok(Message::Close(Some(frame)))) => break format!("browser closed the socket, code {}", u16::from(frame.code)),
                Some(Ok(Message::Close(None))) => break "browser closed the socket".to_owned(),
                None => break "end of stream".to_owned(),
                Some(Err(err)) => break format!("read failed ({err})"),
                _ => {
                    pinged = false;
                    idle.as_mut().reset(tokio::time::Instant::now() + IDLE_PING);
                }
            },
        }
    };
    if b.link.borrow().as_ref().is_some_and(|l| l.serial == serial) {
        b.disconnect();
        crate::say(format!("TikTok: the browser extension disconnected ({reason})"));
    }
    recover(&e, false);
    let _ = tokio::time::timeout(PING_GRACE, sink.close()).await;
}

#[cfg(test)]
mod moderation_tests {
    use super::*;

    #[test]
    fn a_timeout_becomes_one_of_tiktoks_mutes() {
        assert_eq!(silence(0), (0, 0), "0 is the whole live");
        assert_eq!(silence(1), (1, 5));
        assert_eq!(silence(30), (1, 30));
        assert_eq!(silence(45), (1, 60));
        assert_eq!(silence(300), (1, 300));
        assert_eq!(silence(600), (0, 0), "longer than TikTok offers: the whole live");
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn pairing_refusals_explain_the_repair_without_exposing_supplied_tokens() {
        let bridge = super::Bridge::default();
        bridge.note_refusal(
            "pairing",
            crate::i18n::tr("accounts.tiktok_sending.pairing_refused").into(),
        );
        assert_eq!(*bridge.refusal_kind.borrow(), Some("pairing"));
        assert!(!bridge.refused().is_empty());
        let (tx, _) = tokio::sync::mpsc::unbounded_channel();
        *bridge.link.borrow_mut() = Some(super::Link {
            tx,
            pending: Default::default(),
            next: 0,
            serial: 1,
        });
        bridge.note_refusal("protocol", "an unrelated connection failed".into());
        assert_eq!(*bridge.refusal_kind.borrow(), Some("pairing"));
        assert_ne!(bridge.refused(), "an unrelated connection failed");
        assert!(super::older("1.3.0", super::EXTENSION_VERSION));
        assert!(!super::older(super::EXTENSION_VERSION, super::EXTENSION_VERSION));
    }

    #[test]
    fn a_relayed_live_passes_its_frames_and_ends_with_the_extension() {
        let bridge = super::Bridge::default();
        let (tx, mut wire) = tokio::sync::mpsc::unbounded_channel();
        *bridge.link.borrow_mut() = Some(super::Link {
            tx,
            pending: Default::default(),
            next: 0,
            serial: 1,
        });
        bridge.relays.set(true);
        let (sink, mut frames) = tokio::sync::mpsc::channel(RELAY_FRAMES);
        *bridge.relay.borrow_mut() = Some(sink);
        assert!(bridge.relayed(&serde_json::json!({"op": "relay_frame", "data": "AP8K"})));
        assert!(matches!(frames.try_recv(), Ok(super::Relayed::Frame(b)) if b == [0, 255, 10]));
        assert!(!bridge.relayed(&serde_json::json!({"id": 4})), "answers aren't pushes");
        // Heartbeats and acks go out with no answer awaited.
        bridge.relay_send(&[1, 2]);
        let sent: serde_json::Value = serde_json::from_str(&wire.try_recv().unwrap()).unwrap();
        assert_eq!(sent, serde_json::json!({"op": "relay_send", "data": "AQI="}));
        // The extension going ends the relay.
        bridge.disconnect();
        assert!(matches!(frames.try_recv(), Ok(super::Relayed::Closed(_))));
        assert!(!bridge.relays());
    }

    #[test]
    fn the_setup_page_link_carries_where_streamerz_is_and_its_token() {
        let mut c = crate::Config::default();
        c.websockets.address = "0.0.0.0".into();
        c.websockets.port = 8080;
        c.tiktok.bridge_token = "ab".repeat(32);
        let link = super::pairing(&c);
        assert!(link.starts_with("#url="), "{link}");
        assert!(link.contains("127.0.0.1%3A8080%2Fstreamerz%2Ftiktok"), "{link}");
        assert!(link.ends_with(&format!("&token={}", "ab".repeat(32))));
    }

    use super::*;

    #[test]
    fn cancelling_a_browser_read_releases_pending_state_and_keeps_replacement_connections() {
        tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
            let bridge = Bridge::default();
            let (send, mut wire) = mpsc::unbounded_channel();
            *bridge.link.borrow_mut() = Some(Link { tx: send.clone(), pending: HashMap::new(), next: 0, serial: 1 });
            let mut request = Box::pin(bridge.call(json!({"op":"fetch"})));
            tokio::select! { _ = &mut request => panic!("request should wait"), _ = wire.recv() => {} }
            assert_eq!(bridge.link.borrow().as_ref().unwrap().pending.len(), 1);
            drop(request);
            assert!(bridge.link.borrow().as_ref().unwrap().pending.is_empty());
            let mut request = Box::pin(bridge.call(json!({"op":"fetch"})));
            let message = tokio::select! { _ = &mut request => panic!("request should wait"), message = wire.recv() => message.unwrap() };
            let id = serde_json::from_str::<Value>(&message).unwrap()["id"].as_u64().unwrap();
            let (reply, _received) = oneshot::channel();
            *bridge.link.borrow_mut() = Some(Link { tx: send, pending: HashMap::from([(id, reply)]), next: id, serial: 2 });
            drop(request);
            assert!(bridge.link.borrow().as_ref().unwrap().pending.contains_key(&id));
        });
    }

    fn params() -> Vec<(String, String)> {
        let page = json!({"aid": "1988", "device_id": "42", "channel_id": "86", "max_time": "0",
            "referer": "https://www.tiktok.com/live/history/center", "focus_state": "false",
            "is_page_visible": "false", "browser_version": "5.0 (X11; Linux x86_64)",
            "msToken": "m", "X-Bogus": "b", "X-Gnarly": "g", "X-Dynosaur": "d"});
        common_params(&page)
    }

    /// What the extension says became of a message, so nothing is posted twice nor dropped when it
    /// could still go.
    #[test]
    fn a_failed_message_says_whether_it_may_have_been_posted() {
        let said = |reply: Value| sent(&reply);
        assert_eq!(said(json!({"status": 200, "body": "{\"status_code\":0}"})), Ok(()));
        let not_sent = json!({"error": "TikTok's page isn't open", "code": "not_sent"});
        assert!(matches!(said(not_sent), Err(SendError::NotSent(_))));
        for code in ["unknown", "request_failed", "timeout"] {
            let lost = json!({"error": "no answer", "code": code});
            assert!(matches!(said(lost), Err(SendError::Unknown(_))), "{code}");
        }
        let login = json!({"error": "Log in to TikTok in this browser", "code": "login_required"});
        assert!(matches!(said(login), Err(SendError::NeedsPerson(_))));
        let refused = json!({"status": 200, "body": "{\"status_code\":4003,\"data\":{\"prompts\":\"muted\"}}"});
        assert!(matches!(said(refused), Err(SendError::Refused(_))));
        // TikTok's side answered, and not about the message.
        for (status, body, sure) in [
            (200, "", false),
            (200, "<html>", false),
            (403, "<html>", true),
            (403, "{}", true),
        ] {
            let blocked = said(json!({"status": status, "body": body}));
            assert!(
                matches!(blocked, Err(SendError::Blocked { sure: said, .. }) if said == sure),
                "{status} {body}"
            );
        }
        assert!(matches!(
            said(json!({"status": 502, "body": "<html>"})),
            Err(SendError::Unknown(_))
        ));
    }

    type FakeExtension = tokio_tungstenite::WebSocketStream<tokio::io::DuplexStream>;

    /// An extension connected to the real server side, after its hello.
    pub(super) async fn extension(e: &Rc<Engine>, resume: Option<&str>) -> FakeExtension {
        use tokio_tungstenite::{tungstenite::protocol::Role, WebSocketStream};
        let (ours, theirs) = tokio::io::duplex(1 << 16);
        let server = WebSocketStream::from_raw_socket(theirs, Role::Server, None).await;
        tokio::task::spawn_local(serve(e.clone(), server));
        let mut ws = WebSocketStream::from_raw_socket(ours, Role::Client, None).await;
        let mut hello = json!({"op": "hello", "token": e.config().tiktok.bridge_token, "protocol": PROTOCOL,
            "version": EXTENSION_VERSION, "features": ["telemetry", "once", "resume"], "ledger": "run-1"});
        if let Some(page) = resume {
            hello["resume"] = page.into();
        }
        ws.send(Message::Text(hello.to_string().into())).await.unwrap();
        ws
    }

    /// The next thing the extension is asked for within a second, past the pushes that want no answer.
    pub(super) async fn asked(ws: &mut FakeExtension) -> Option<Value> {
        loop {
            match tokio::time::timeout(Duration::from_millis(1500), ws.next()).await {
                Ok(Some(Ok(Message::Text(text)))) => {
                    let message: Value = serde_json::from_str(&text).unwrap();
                    if message["id"].is_u64() {
                        return Some(message);
                    }
                }
                Ok(Some(Ok(_))) => {}
                _ => return None,
            }
        }
    }

    pub(super) fn paired() -> Rc<Engine> {
        let mut c = crate::Config::default();
        c.tiktok.bridge_token = "ab".repeat(32);
        Engine::new(std::sync::Arc::new(tokio::sync::watch::channel(c).0), |_| {})
    }

    #[test]
    fn a_silent_extension_is_released_and_a_later_one_can_connect() {
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            use tokio_tungstenite::{tungstenite::protocol::Role, WebSocketStream};
            let e = paired();
            let (_silent, theirs) = tokio::io::duplex(256);
            let server = WebSocketStream::from_raw_socket(theirs, Role::Server, None).await;
            tokio::time::timeout(Duration::from_secs(2), serve(e.clone(), server))
                .await
                .unwrap();
            assert!(!e.tiktok_bridge.is_connected());
            let mut next = extension(&e, None).await;
            assert_eq!(asked(&mut next).await.unwrap()["op"], "page");
        });
    }

    #[test]
    fn a_saved_title_waits_for_its_owner_and_is_never_replayed_on_a_lost_answer() {
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            use crate::core::stream::{tiktok_live_started, tiktok_title_ready};
            let e = paired();
            e.change(|c| {
                c.tiktok.channel = "pedrozamecki".into();
                c.tiktok.next_title = "Friday".into();
            });
            let live = crate::tiktok::TikTokHandle::test_live("123");
            e.set_tiktok(live.clone());
            let b = &e.tiktok_bridge;
            tiktok_live_started(&e);
            assert!(b.pending_title.borrow().is_some());
            let mut wire = b.test_sender("run-1");
            b.test_account("someone_else", "8");
            tiktok_title_ready(&e);
            tokio::task::yield_now().await;
            assert!(wire.try_recv().is_err());
            b.test_account("pedrozamecki", "42");
            tiktok_title_ready(&e);
            tiktok_title_ready(&e);
            let sent = tokio::time::timeout(Duration::from_secs(1), wire.recv())
                .await
                .unwrap()
                .unwrap();
            assert!(sent.contains("/update_room/") && sent.contains("Friday") && sent.contains("room_id=123"));
            assert!(wire.try_recv().is_err());
            b.test_disconnect();
            let mut back = b.test_sender("run-2");
            tiktok_title_ready(&e);
            tokio::task::yield_now().await;
            assert!(back.try_recv().is_err());
            assert_eq!(e.config().tiktok.next_title, "Friday");
            live.set_room(Some("456"));
            tiktok_live_started(&e);
            let sent = tokio::time::timeout(Duration::from_secs(1), back.recv())
                .await
                .unwrap()
                .unwrap();
            assert!(sent.contains("room_id=456"));
            let answer = |sent: &str, reply: Value| {
                let request: Value = serde_json::from_str(sent).unwrap();
                assert!(b.test_reply(request["id"].as_u64().unwrap(), reply));
            };
            // TikTok said no and the browser went before the next try: it waits for the browser.
            answer(&sent, json!({"status":503,"body":""}));
            tokio::task::yield_now().await;
            b.test_disconnect();
            tokio::time::sleep(Duration::from_millis(100)).await;
            assert!(b.pending_title.borrow().is_some());
            let mut again = b.test_sender("run-3");
            b.test_account("pedrozamecki", "42");
            tiktok_title_ready(&e);
            let sent = tokio::time::timeout(Duration::from_secs(1), again.recv())
                .await
                .unwrap()
                .unwrap();
            // A refusal with the browser still there is tried again by itself.
            answer(&sent, json!({"status":503,"body":""}));
            let sent = loop {
                let sent = tokio::time::timeout(Duration::from_secs(1), again.recv())
                    .await
                    .unwrap()
                    .unwrap();
                if sent.contains("/update_room/") {
                    break sent;
                }
                answer(
                    &sent,
                    json!({"params": {"aid": "1988", "device_id": "42"}, "page": "page-1"}),
                );
            };
            answer(&sent, json!({"status":200,"body":"{\"status_code\":0}"}));
            tokio::task::yield_now().await;
            assert!(e.config().tiktok.next_title.is_empty());
        });
    }

    /// The link to the browser drops for a moment: with the same TikTok page still open, the account is
    /// known at once. Another page is read from the start.
    #[test]
    fn the_same_page_is_taken_back_after_the_link_drops() {
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let e = paired();
            let b = &e.tiktok_bridge;
            let known = |b: &Bridge| {
                *b.page.borrow_mut() = "page-1".into();
                *b.params.borrow_mut() = Some(params());
                b.test_account("pedrozamecki", "42");
                b.ready.set(true);
            };
            let first = extension(&e, None).await;
            tokio::time::sleep(Duration::from_millis(50)).await;
            assert!(b.is_connected());
            known(b);
            drop(first);
            tokio::time::sleep(Duration::from_millis(50)).await;
            assert!(!b.is_connected() && !b.ready() && b.user().is_empty());

            let back = extension(&e, Some("page-1")).await;
            tokio::time::sleep(Duration::from_millis(50)).await;
            assert!(b.ready(), "nothing to read again");
            assert_eq!((b.user().as_str(), b.uid().as_str()), ("pedrozamecki", "42"));
            assert!(b.params.borrow().is_some() && b.ledger().is_some());
            drop(back);
            tokio::time::sleep(Duration::from_millis(50)).await;

            let mut other = extension(&e, Some("page-2")).await;
            assert_eq!(asked(&mut other).await.unwrap()["op"], "page", "another page is read");
            assert!(!b.ready() && b.user().is_empty());
        });
    }

    /// A page that failed to load once is asked again without anyone's help.
    #[test]
    fn the_account_is_read_again_after_a_failure() {
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let e = paired();
            let mut ws = extension(&e, None).await;
            let first = asked(&mut ws).await.unwrap();
            let failed = json!({"id": first["id"], "error": "TikTok's page didn't load", "code": "timeout"});
            ws.send(Message::Text(failed.to_string().into())).await.unwrap();
            assert_eq!(asked(&mut ws).await.expect("asked again")["op"], "page");
            // A logout is the person's to fix: it isn't asked for again and again.
            let mut ws = extension(&e, None).await;
            let first = asked(&mut ws).await.unwrap();
            let out = json!({"id": first["id"], "error": "Log in to TikTok", "code": "login_required"});
            ws.send(Message::Text(out.to_string().into())).await.unwrap();
            assert_eq!(asked(&mut ws).await, None);
        });
    }

    #[test]
    fn native_sticker_tokens_cannot_leak_into_outgoing_text() {
        assert!(validate_message("hello 🙂 :)").is_ok());
        assert!(validate_message("[tiktok:123]").is_err());
        assert!(validate_message("hello[tiktok:123]!").is_err());
    }

    #[test]
    fn messages_are_validated_without_truncating_unicode() {
        assert!(validate_message("").is_err());
        assert!(validate_message(" \n ").is_err());
        assert!(validate_message(&"🙂".repeat(150)).is_ok());
        assert!(validate_message(&"🙂".repeat(151)).is_err());
        assert!(validate_message(&format!("@creator {}", "a".repeat(150))).is_err());
    }

    #[test]
    fn keeps_only_the_common_query() {
        let keys: Vec<_> = params().into_iter().map(|(k, _)| k).collect();
        assert_eq!(
            keys,
            [
                "aid",
                "device_id",
                "referer",
                "focus_state",
                "is_page_visible",
                "browser_version"
            ]
        );
    }

    #[test]
    fn chat_request_is_the_pages() {
        let (url, body) = chat_request(&params(), "some.one", "7704", "hi & ção", 1_700_000_000_123);
        let u = url
            .strip_prefix("https://webcast.tiktok.com/webcast/room/chat/?")
            .unwrap();
        let q: HashMap<&str, &str> = u.split('&').filter_map(|kv| kv.split_once('=')).collect();
        assert_eq!(q["room_id"], "7704");
        assert_eq!(q["content"], "hi%20%26%20%C3%A7%C3%A3o");
        assert_eq!(q["referer"], "https%3A%2F%2Fwww.tiktok.com%2F%40some.one%2Flive");
        assert_eq!(q["focus_state"], "true");
        assert_eq!(q["is_page_visible"], "true");
        assert_eq!(q["browser_version"], "5.0%20%28X11%3B%20Linux%20x86_64%29");
        assert_eq!(q["client_start_timestamp_millisecond"], "1700000000123");
        assert!(!q.contains_key("channel_id") && !q.contains_key("X-Bogus"));
        let b: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(
            b,
            json!({"room_id": "7704", "content": "hi & ção", "emotes_with_index": "",
            "input_type": 0, "client_start_timestamp_millisecond": 1_700_000_000_123u64})
        );
    }

    #[test]
    fn answers() {
        assert!(answer(200, &json!({"status_code": 0, "data": {"content": "hi"}})).is_ok());
        assert_eq!(
            answer(
                200,
                &json!({"status_code": 4003110, "data": {"prompts": "You're commenting too fast"}})
            ),
            Err("TikTok: You're commenting too fast".into())
        );
        assert_eq!(answer(200, &json!({"status_code": 7})), Err("TikTok: error 7".into()));
        assert_eq!(answer(403, &Value::Null), Err("TikTok answered HTTP 403".into()));
    }

    #[test]
    fn only_the_extension_and_its_token() {
        assert!(from_extension(Some(
            "chrome-extension://lhijoeeghjcohapolkfkacipklhbnecc"
        )));
        assert!(from_extension(Some(
            "chrome-extension://storeextensionid1234567890abcdef"
        )));
        assert!(from_extension(Some(
            "moz-extension://a3b2c1d0-1234-5678-9abc-def012345678"
        )));
        assert!(!from_extension(Some("https://www.tiktok.com")));
        assert!(!from_extension(Some("http://localhost:8080")));
        assert!(!from_extension(None));
        assert!(same("abc", "abc") && !same("abc", "abd") && !same("abc", "ab"));
    }

    #[test]
    fn the_extension_id_is_its_keys() {
        use base64::Engine as _;
        use sha2::{Digest, Sha256};
        let m: Value = serde_json::from_slice(FILES[0].1).unwrap();
        let der = base64::engine::general_purpose::STANDARD
            .decode(m["key"].as_str().unwrap())
            .unwrap();
        let id: String = Sha256::digest(&der)[..16]
            .iter()
            .flat_map(|b| [b >> 4, b & 15])
            .map(|n| (b'a' + n) as char)
            .collect();
        assert_eq!(id, EXTENSION_ID);
    }

    #[test]
    fn server_url_is_local() {
        let mut c = crate::Config::default();
        c.websockets.address = "0.0.0.0".into();
        c.websockets.port = 8090;
        assert_eq!(server_url(&c), "ws://127.0.0.1:8090/streamerz/tiktok");
        c.websockets.address = "::1".into();
        assert_eq!(server_url(&c), "ws://[::1]:8090/streamerz/tiktok");
    }

    #[test]
    fn setup_page_escapes_paths_and_includes_both_copy_targets() {
        let folder = std::path::Path::new(r"/tmp/a&b<c>\tiktok-extension");
        let html = setup_html(
            "Chromium",
            "chrome://extensions",
            folder,
            &Setup::Chromium {
                store: CHROME_STORE_URL,
            },
        );
        assert!(html.contains("chrome://extensions"));
        assert!(html.contains("/tmp/a&amp;b&lt;c&gt;\\tiktok-extension"));
        assert!(!html.contains("/tmp/a&b<c>"));
        assert!(html.contains(r#"bind("copy-2", "/tmp/a\u0026b\u003cc\u003e\\tiktok-extension");"#));
        assert!(html.contains(CHROME_STORE_URL));
        // Everything on it is the user's language (it once had English of its own).
        assert!(!html.contains("Option 1"));
        let firefox = setup_html(
            "Zen Browser",
            "about:addons",
            folder,
            &Setup::Firefox {
                addon: std::path::Path::new("/tmp/streamerz-tiktok-1.4.0.xpi"),
            },
        );
        assert!(firefox.contains("file:///tmp/streamerz-tiktok-1.4.0.xpi"));
        assert!(!firefox.contains("chrome://"));
        let temporary = setup_html("Mozilla Firefox", "about:addons", folder, &Setup::FirefoxTemporary);
        assert!(temporary.contains(FIREFOX_DEBUGGING));
    }

    #[test]
    fn a_newer_extension_in_place_keeps_its_files_and_gets_the_settings() {
        let dir = std::env::temp_dir().join(crate::engine::uuid());
        let files = |version: &str| -> Files {
            let manifest = json!({"version": version}).to_string();
            vec![
                ("manifest.json".into(), manifest.into_bytes().into()),
                ("tiktok/bridge.js".into(), version.as_bytes().to_vec().into()),
            ]
        };
        let read = |name: &str| std::fs::read_to_string(dir.join(name)).unwrap();
        let mut c = crate::Config::default();
        c.tiktok.bridge_token = "one".into();
        write_files_to(&dir, &c, files("1.9.0")).unwrap();
        let build = |text: String| serde_json::from_str::<Value>(&text).unwrap()["build"].clone();
        let newest = build(read("config.json"));
        c.tiktok.bridge_token = "two".into();
        write_files_to(&dir, &c, files("1.8.0")).unwrap();
        assert_eq!(read("tiktok/bridge.js"), "1.9.0");
        assert!(read("config.json").contains("two") && build(read("config.json")) == newest);
        write_files_to(&dir, &c, files("1.10.0")).unwrap();
        assert_eq!(read("tiktok/bridge.js"), "1.10.0");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn the_extension_is_never_written_through_a_link() {
        let root = std::env::temp_dir().join(crate::engine::uuid());
        let (outside, dir) = (root.join("outside"), root.join("extension"));
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::create_dir_all(&dir).unwrap();
        std::os::unix::fs::symlink(&outside, dir.join("tiktok")).unwrap();
        let files = || -> Files { vec![("tiktok/bridge.js".into(), b"x".to_vec().into())] };
        let c = crate::Config::default();
        assert!(write_files_to(&dir, &c, files()).is_err());
        std::os::unix::fs::symlink(&outside, root.join("linked")).unwrap();
        assert!(write_files_to(&root.join("linked"), &c, files()).is_err());
        assert_eq!(std::fs::read_dir(&outside).unwrap().count(), 0);
        std::fs::remove_dir_all(root).unwrap();
    }

    /// A downloaded extension stays inside its folder and never brings its own pairing.
    #[test]
    fn a_downloaded_extension_is_only_its_own_files() {
        let archive = |names: &[&str]| {
            let files: Vec<_> = names.iter().map(|name| ((*name).to_owned(), b"{}".to_vec())).collect();
            crate::zip::write(&files).unwrap()
        };
        let good = unpacked(&archive(&[
            "manifest.json",
            "_locales/en/messages.json",
            "tiktok/bridge.js",
        ]));
        assert_eq!(good.unwrap().len(), 3);
        // Names that leave the folder are refused by `zip::read` itself, and `zip::write` can't make one.
        for bad in [".hidden", "tiktok/.git/config", "a b.js", "config.json"] {
            assert!(unpacked(&archive(&["manifest.json", bad])).is_none(), "{bad}");
        }
        assert!(unpacked(&archive(&["tiktok/bridge.js"])).is_none(), "no manifest");
        assert!(unpacked(b"not a zip".as_slice()).is_none());
    }

    #[test]
    fn extension_manifests_match_extension_version() {
        let chrome: Value = serde_json::from_slice(FILES[0].1).unwrap();
        let firefox: Value = serde_json::from_slice(FIREFOX_MANIFEST).unwrap();
        assert_eq!(chrome["version"].as_str(), Some(EXTENSION_VERSION));
        assert_eq!(firefox["version"].as_str(), Some(EXTENSION_VERSION));
    }

    #[test]
    fn extensions_outside_the_protocol_range_are_told_which_side_to_update() {
        let hello = |protocol: u64| json!({"op": "hello", "protocol": protocol, "version": "9.9.9"});
        assert!(refusal(&hello(PROTOCOL)).is_none());
        assert!(refusal(&hello(MIN_PROTOCOL)).is_none());
        let newer = refusal(&hello(PROTOCOL + 1)).unwrap();
        let older_one = refusal(&hello(MIN_PROTOCOL - 1)).unwrap();
        assert_ne!(newer, older_one);
        assert!(newer.contains("9.9.9"));
        assert!(older(EXTENSION_VERSION, "99.0.0") && !older("2.0.0", "1.10.0") && older("1.9.0", "1.10.0"));
    }

    #[test]
    fn tiktok_stream_title_and_pin_metadata() {
        // Verify trigger
        assert_eq!(crate::types::name(crate::types::TRIGGERS, 41013), Some("TikTokRoomPin"));

        // Verify subactions
        assert_eq!(
            crate::types::name(crate::types::SUB_ACTIONS, 43010),
            Some("TikTokSetStreamTitle")
        );
        assert_eq!(
            crate::types::name(crate::types::SUB_ACTIONS, 43011),
            Some("TikTokPinComment")
        );
        assert_eq!(
            crate::types::name(crate::types::SUB_ACTIONS, 43012),
            Some("TikTokUnpinComment")
        );

        let title_of = |code| {
            crate::types::SUB_ACTION_INFO
                .binary_search_by_key(&code, |x| x.0)
                .ok()
                .map(|i| crate::types::SUB_ACTION_INFO[i].1)
        };
        assert_eq!(title_of(43010), Some("Set Stream Title"));
        assert_eq!(title_of(43011), Some("Pin Comment"));
        assert_eq!(title_of(43012), Some("Unpin Comment"));

        // Verify update_room payload
        let title_body = json!({"room_id": "123456789", "title": "New Stream Title"});
        assert_eq!(title_body["title"], "New Stream Title");

        // Verify pin payload (action_type 1) and unpin payload (action_type 2)
        let pin_body = json!({"room_id": "123456789", "comment_id": "c1", "action_type": 1});
        assert_eq!(pin_body["action_type"], 1);
        let unpin_body = json!({"room_id": "123456789", "action_type": 2});
        assert_eq!(unpin_body["action_type"], 2);
    }

    #[test]
    fn extension_origins_reject_empty_hosts_paths_and_queries() {
        assert!(from_extension(Some("chrome-extension://abc123/")));
        assert!(from_extension(Some("moz-extension://1234-abcd")));
        assert!(!from_extension(Some("chrome-extension://")));
        assert!(!from_extension(Some("moz-extension://")));
        assert!(!from_extension(Some("chrome-extension://abc/evil")));
        assert!(!from_extension(Some("chrome-extension://abc?x=1")));
        assert!(!from_extension(Some("chrome-extension://abc def")));
        assert!(!older("1.4", "1.4.0"));
        assert!(!older("1.4.0", "1.4"));
        assert!(older("1.4", "1.4.1"));
    }

    #[test]
    fn write_private_writes_atomically_with_owner_only_permissions() {
        let dir = std::env::temp_dir().join(format!("streamerz-bridge-priv-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let target = dir.join("config.json");
        std::fs::write(&target, b"old").unwrap();
        write_private(&target, b"secret-token").unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), b"secret-token");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&target).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn serve_rejects_oversized_hello_wrong_token_and_isolates_reconnects() {
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let e = crate::engine::tests::engine(json!({"actions": []}));
            let token = "ab".repeat(32);
            e.change(|c| c.tiktok.bridge_token = token.clone());

            let ws_pair = || async {
                let (client_io, server_io) = tokio::io::duplex(64 << 10);
                let client_ws = tokio_tungstenite::WebSocketStream::from_raw_socket(
                    client_io,
                    tokio_tungstenite::tungstenite::protocol::Role::Client,
                    None,
                )
                .await;
                let server_ws = tokio_tungstenite::WebSocketStream::from_raw_socket(
                    server_io,
                    tokio_tungstenite::tungstenite::protocol::Role::Server,
                    None,
                )
                .await;
                (client_ws, server_ws)
            };

            // 1. Oversized hello is closed without connecting.
            let (mut c, s) = ws_pair().await;
            let server = tokio::task::spawn_local(serve(e.clone(), s));
            let big = format!(r#"{{"op":"hello","pad":"{}"}}"#, "x".repeat(MAX_HELLO_BYTES + 64));
            let _ = c.send(Message::Text(big.into())).await;
            let _ = tokio::time::timeout(Duration::from_secs(2), server).await.unwrap();
            assert!(!e.tiktok_bridge.is_connected());

            // 2. Wrong token records a pairing refusal and stays disconnected.
            let (mut c, s) = ws_pair().await;
            let server = tokio::task::spawn_local(serve(e.clone(), s));
            c.send(Message::Text(
                json!({"op": "hello", "token": "wrong", "protocol": PROTOCOL, "version": EXTENSION_VERSION})
                    .to_string()
                    .into(),
            ))
            .await
            .unwrap();
            let _ = tokio::time::timeout(Duration::from_secs(2), server).await.unwrap();
            assert!(!e.tiktok_bridge.is_connected());
            assert_eq!(*e.tiktok_bridge.refusal_kind.borrow(), Some("pairing"));

            // 3. Valid connection followed by a replacement connection: stale reply on old socket
            // cannot resolve the new connection's pending call or corrupt its warming flag.
            let (mut c1, s1) = ws_pair().await;
            let srv1 = tokio::task::spawn_local(serve(e.clone(), s1));
            c1.send(Message::Text(
                json!({"op": "hello", "token": token, "protocol": PROTOCOL, "version": EXTENSION_VERSION})
                    .to_string()
                    .into(),
            ))
            .await
            .unwrap();
            // Receive the warm-up "page" request on c1 so we know serve #1 registered Link(serial=1).
            let req1 = tokio::time::timeout(Duration::from_secs(2), c1.next())
                .await
                .unwrap()
                .unwrap()
                .unwrap();
            let req1_id = serde_json::from_str::<Value>(req1.to_text().unwrap()).unwrap()["id"]
                .as_u64()
                .unwrap();

            // Connect replacement socket #2 while #1 is still open.
            let (mut c2, s2) = ws_pair().await;
            let srv2 = tokio::task::spawn_local(serve(e.clone(), s2));
            c2.send(Message::Text(
                json!({"op": "hello", "token": token, "protocol": PROTOCOL, "version": EXTENSION_VERSION})
                    .to_string()
                    .into(),
            ))
            .await
            .unwrap();
            let req2 = tokio::time::timeout(Duration::from_secs(2), c2.next())
                .await
                .unwrap()
                .unwrap()
                .unwrap();
            let req2_id = serde_json::from_str::<Value>(req2.to_text().unwrap()).unwrap()["id"]
                .as_u64()
                .unwrap();
            assert_eq!(req1_id, req2_id);

            // Send a spoofed/late reply on old socket c1 using the same id.
            let _ = c1
                .send(Message::Text(
                    json!({"id": req1_id, "error": "stale error"}).to_string().into(),
                ))
                .await;
            let _ = tokio::time::timeout(Duration::from_secs(2), srv1).await.unwrap();
            // Connection #2 is still connected and its pending request was NOT consumed by #1.
            assert!(e.tiktok_bridge.is_connected());
            assert!(e
                .tiktok_bridge
                .link
                .borrow()
                .as_ref()
                .unwrap()
                .pending
                .contains_key(&req2_id));

            let _ = c2.close(None).await;
            let _ = tokio::time::timeout(Duration::from_secs(2), srv2).await.unwrap();
            assert!(!e.tiktok_bridge.is_connected());
        });
    }

    #[test]
    fn write_dir_writes_config_json_and_removes_legacy_config_js() {
        let dir = std::env::temp_dir().join(format!("streamerz-bridge-dir-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let legacy = dir.join("config.js");
        std::fs::write(&legacy, b"self.STREAMERZ = {};\n").unwrap();

        let mut c = crate::Config::default();
        c.tiktok.bridge_token = "ab".repeat(32);
        write_dir(&dir, &c, "chromium").unwrap();

        assert!(dir.join("config.json").is_file());
        assert!(!legacy.exists());
        let parsed: Value = serde_json::from_slice(&std::fs::read(dir.join("config.json")).unwrap()).unwrap();
        assert_eq!(parsed["token"], c.tiktok.bridge_token);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn moderation_handoff_validates_handles_capabilities_timeout_and_stale_sessions() {
        assert_eq!(validate_tiktok_handle(" @Creator.1_ "), Some("Creator.1_".into()));
        assert_eq!(validate_tiktok_handle(""), None);
        assert_eq!(validate_tiktok_handle(".."), None);
        assert_eq!(validate_tiktok_handle("a/b"), None);
        assert_eq!(validate_tiktok_handle("a b"), None);

        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(async {
                let bridge = Bridge::default();
                assert_eq!(
                    bridge
                        .open_moderation_handoff("creator", HandoffTarget::Live, Duration::from_millis(50))
                        .await,
                    Err(HandoffError::NotConnected)
                );

                // Connected without moderation_handoff feature.
                let _rx = bridge.test_handoff_link(true, false, "creator", false);
                assert!(!bridge.supports_moderation_handoff());
                assert_eq!(
                    bridge
                        .open_moderation_handoff("creator", HandoffTarget::Live, Duration::from_millis(50))
                        .await,
                    Err(HandoffError::UnsupportedExtension)
                );

                // Connected with feature, but signed out.
                let _rx = bridge.test_handoff_link(true, true, "", true);
                assert!(bridge.supports_moderation_handoff());
                assert_eq!(
                    bridge
                        .open_moderation_handoff("creator", HandoffTarget::Live, Duration::from_millis(50))
                        .await,
                    Err(HandoffError::LoginRequired)
                );

                // Invalid channel or user handle.
                let mut rx = bridge.test_handoff_link(true, false, "creator", true);
                assert_eq!(
                    bridge
                        .open_moderation_handoff("../bad", HandoffTarget::Live, Duration::from_millis(50))
                        .await,
                    Err(HandoffError::InvalidTarget)
                );
                assert_eq!(
                    bridge
                        .open_moderation_handoff(
                            "creator",
                            HandoffTarget::UserProfile("bad user".into()),
                            Duration::from_millis(50),
                        )
                        .await,
                    Err(HandoffError::InvalidTarget)
                );

                // Successful handoff reusing an existing tab.
                let call = bridge.open_moderation_handoff("creator", HandoffTarget::Live, Duration::from_millis(200));
                let (res, ()) = tokio::join!(call, async {
                    let raw = rx.recv().await.unwrap();
                    let sent: Value = serde_json::from_str(&raw).unwrap();
                    assert_eq!(sent["op"], "moderation_handoff");
                    assert_eq!(sent["channel"], "creator");
                    assert_eq!(sent["target"], "live");
                    let id = sent["id"].as_u64().unwrap();
                    assert!(bridge.test_reply(
                        id,
                        json!({"id": id, "ok": true, "reused": true, "url": "https://www.tiktok.com/@creator/live"})
                    ));
                });
                assert_eq!(
                    res,
                    Ok(HandoffOutcome {
                        url: "https://www.tiktok.com/@creator/live".into(),
                        reused_tab: true,
                    })
                );

                // Timeout when extension does not answer.
                assert_eq!(
                    bridge
                        .open_moderation_handoff("creator", HandoffTarget::Live, Duration::from_millis(20))
                        .await,
                    Err(HandoffError::Timeout)
                );
                let _ = rx.try_recv();

                // Stale session mid-flight (session_epoch bumps before reply arrives).
                let call = bridge.open_moderation_handoff(
                    "creator",
                    HandoffTarget::UserProfile("viewer".into()),
                    Duration::from_millis(200),
                );
                let (res, ()) = tokio::join!(call, async {
                    let raw = rx.recv().await.unwrap();
                    let sent: Value = serde_json::from_str(&raw).unwrap();
                    assert_eq!(sent["target"], "user_profile");
                    assert_eq!(sent["user"], "viewer");
                    let id = sent["id"].as_u64().unwrap();
                    bridge.test_bump_session_epoch();
                    assert!(bridge.test_reply(
                        id,
                        json!({"id": id, "ok": true, "reused": false, "url": "https://www.tiktok.com/@viewer"})
                    ));
                });
                assert_eq!(res, Err(HandoffError::StaleSession));

                // Disconnect mid-flight resolves to StaleSession and clears handoff support.
                let call = bridge.open_moderation_handoff("creator", HandoffTarget::Live, Duration::from_millis(200));
                let (res, ()) = tokio::join!(call, async {
                    let _ = rx.recv().await.unwrap();
                    bridge.test_disconnect();
                });
                assert_eq!(res, Err(HandoffError::StaleSession));
                assert!(!bridge.supports_moderation_handoff());
            });
    }

    #[test]
    fn protocol_v2_negotiates_hello_ack_pong_refused_and_desktop_state() {
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let e = crate::engine::tests::engine(json!({"actions": []}));
            let token = "cd".repeat(32);
            e.change(|c| {
                c.tiktok.bridge_token = token.clone();
                c.tiktok.channel = "creator_live".into();
            });

            let ws_pair = || async {
                let (client_io, server_io) = tokio::io::duplex(64 << 10);
                let client_ws = tokio_tungstenite::WebSocketStream::from_raw_socket(
                    client_io,
                    tokio_tungstenite::tungstenite::protocol::Role::Client,
                    None,
                )
                .await;
                let server_ws = tokio_tungstenite::WebSocketStream::from_raw_socket(
                    server_io,
                    tokio_tungstenite::tungstenite::protocol::Role::Server,
                    None,
                )
                .await;
                (client_ws, server_ws)
            };

            // 1. Pairing refusal sends hello_refused with reason "pairing" and never echoes token.
            let (mut c, s) = ws_pair().await;
            let srv = tokio::task::spawn_local(serve(e.clone(), s));
            c.send(Message::Text(
                json!({"op": "hello", "token": "bad-token-secret", "protocol": PROTOCOL, "version": "1.6.0", "features": ["telemetry"]})
                    .to_string()
                    .into(),
            ))
            .await
            .unwrap();
            let refused_msg = tokio::time::timeout(Duration::from_secs(2), c.next())
                .await
                .unwrap()
                .unwrap()
                .unwrap();
            let refused_json: Value = serde_json::from_str(refused_msg.to_text().unwrap()).unwrap();
            assert_eq!(refused_json, json!({"op": "hello_refused", "reason": "pairing"}));
            assert!(!refused_msg.to_text().unwrap().contains("bad-token-secret"));
            let _ = tokio::time::timeout(Duration::from_secs(2), srv).await.unwrap();

            // 2. Protocol refusal sends hello_refused with reason "protocol" and supported range.
            let (mut c, s) = ws_pair().await;
            let srv = tokio::task::spawn_local(serve(e.clone(), s));
            c.send(Message::Text(
                json!({"op": "hello", "token": token, "protocol": PROTOCOL + 1, "version": "2.0.0", "features": ["telemetry"]})
                    .to_string()
                    .into(),
            ))
            .await
            .unwrap();
            let proto_msg = tokio::time::timeout(Duration::from_secs(2), c.next())
                .await
                .unwrap()
                .unwrap()
                .unwrap();
            let proto_json: Value = serde_json::from_str(proto_msg.to_text().unwrap()).unwrap();
            assert_eq!(
                proto_json,
                json!({"op": "hello_refused", "reason": "protocol", "minimum": MIN_PROTOCOL, "maximum": PROTOCOL})
            );
            let _ = tokio::time::timeout(Duration::from_secs(2), srv).await.unwrap();

            // 3. Valid v2 telemetry client receives hello_ack, desktop_state, and pong for ping seq.
            let (mut c, s) = ws_pair().await;
            let srv = tokio::task::spawn_local(serve(e.clone(), s));
            c.send(Message::Text(
                json!({"op": "hello", "token": token, "protocol": PROTOCOL, "version": "1.6.0", "features": ["relay", "moderation_handoff", "telemetry", "diagnostics"]})
                    .to_string()
                    .into(),
            ))
            .await
            .unwrap();
            let f1 = tokio::time::timeout(Duration::from_secs(2), c.next())
                .await
                .unwrap()
                .unwrap()
                .unwrap();
            let ack: Value = serde_json::from_str(f1.to_text().unwrap()).unwrap();
            assert_eq!(ack["op"], "hello_ack");
            assert_eq!(ack["protocol"], PROTOCOL);
            assert_eq!(ack["minimum"], MIN_PROTOCOL);
            assert_eq!(ack["maximum"], PROTOCOL);
            assert!(ack["features"].as_array().unwrap().iter().any(|v| v == "telemetry"));

            let f2 = tokio::time::timeout(Duration::from_secs(2), c.next())
                .await
                .unwrap()
                .unwrap()
                .unwrap();
            let state: Value = serde_json::from_str(f2.to_text().unwrap()).unwrap();
            assert_eq!(state["op"], "desktop_state");
            assert_eq!(state["room"], Value::Null);
            assert_eq!(state["queue"]["limit"], 10);
            assert_eq!(state["moderation"], json!({"twitch": 0, "youtube": 0}));

            assert!(ack["features"].as_array().unwrap().iter().any(|v| v == "diagnostics"));
            for code in ["page.unreachable", "secret-event"] {
                c.send(Message::Text(
                    json!({"op":"diagnostic","code":code,"id":1,"extra":"secret-event"})
                        .to_string()
                        .into(),
                ))
                .await
                .unwrap();
            }
            // Send ping with seq=7 and verify matching pong arrives.
            c.send(Message::Text(json!({"op": "ping", "seq": 7}).to_string().into()))
                .await
                .unwrap();
            let mut got_pong = false;
            for _ in 0..4 {
                let frame = tokio::time::timeout(Duration::from_secs(2), c.next())
                    .await
                    .unwrap()
                    .unwrap()
                    .unwrap();
                let v: Value = serde_json::from_str(frame.to_text().unwrap()).unwrap();
                if v["op"] == "pong" {
                    assert_eq!(v, json!({"op": "pong", "seq": 7}));
                    got_pong = true;
                    break;
                }
            }
            assert!(got_pong, "desktop must answer ping seq with pong seq");
            let log = crate::log_lines(100, crate::Level::Debug, 0);
            assert!(log
                .iter()
                .any(|line| line["text"].as_str().unwrap().ends_with("lost contact with the page")));
            assert!(!log
                .iter()
                .any(|line| line["text"].as_str().unwrap().contains("secret-event")));
            assert!(e.tiktok_bridge.supports_telemetry());

            let _ = c.close(None).await;
            let _ = tokio::time::timeout(Duration::from_secs(2), srv).await.unwrap();
            assert!(!e.tiktok_bridge.supports_telemetry());
        });
    }
}

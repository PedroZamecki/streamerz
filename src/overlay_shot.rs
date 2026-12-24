//! A picture of an overlay page as a browser draws it, for whoever builds one without looking at OBS (an
//! assistant over MCP, a script): a Chromium browser found on this computer is started with no window
//! and a profile of its own, opens the page, and is asked for a PNG over its debugging socket. What the
//! page wrote to its console and the errors of its script come back with the picture.
//!
//! Nothing here runs unless a picture is asked for, and the browser is gone when it is taken.

use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;
use tokio_tungstenite::tungstenite::Message;

/// What to take a picture of.
pub struct Ask {
    pub url: String,
    pub width: u32,
    pub height: u32,
    /// How long the page is left to draw (and to animate) before the picture.
    pub wait_ms: u64,
    /// What is behind the page: `#rrggbb`, or `transparent` for none (as OBS shows it). Empty: dark grey,
    /// so white text shows in a picture viewer.
    pub background: String,
    /// Where the PNG goes (empty: the temporary folder).
    pub path: String,
    /// How many lines Streamerz's own script adds above the page's first: taken off an error's line,
    /// so it is the line of the file.
    pub script_lines: u64,
    /// Also give the picture in the answer (`inlineImage`), small enough for an assistant to look at.
    pub inline: bool,
}

/// The longest side of a picture given in the answer: a larger page is scaled down to it.
pub const INLINE_SIDE: u32 = 1280;
/// The most base64 a picture in the answer may take (about 2 MB of PNG); past it, a JPEG is given.
pub const INLINE_BASE64: usize = 2_800_000;

/// How much a picture of `width` by `height` is scaled for the answer.
pub fn inline_scale(width: u32, height: u32) -> f64 {
    let longest = width.max(height).max(1);
    if longest <= INLINE_SIDE {
        1.0
    } else {
        f64::from(INLINE_SIDE) / f64::from(longest)
    }
}

static NEXT: AtomicU32 = AtomicU32::new(0);

/// A browser started by `launch`, with its own profile folder. `close` ends it; dropped instead (an
/// error, a request given up), it is killed, and its folder goes once it has ended: a browser still
/// running would write to the folder again, and on Windows it holds the folder so it can't go.
pub(crate) struct Browser {
    child: Option<tokio::process::Child>,
    pub(crate) profile: PathBuf,
    pub(crate) name: String,
    /// Ends the browser with Streamerz, also when Streamerz is killed.
    #[cfg(windows)]
    _job: Option<crate::core::renderer_job::RendererJob>,
}

impl Browser {
    /// Leaves the browser `grace` to end by itself (after `Browser.close`), kills it if it hasn't, and
    /// removes its folder.
    pub(crate) async fn close(mut self, grace: Duration) {
        if let Some(mut child) = self.child.take() {
            if tokio::time::timeout(grace, child.wait()).await.is_err() {
                let _ = child.kill().await;
            }
        }
        remove_profile(std::mem::take(&mut self.profile)).await;
    }
}

/// Removes a browser's folder once it has ended. Its helper processes end a moment after it and may
/// still write there, so it is tried a few times.
async fn remove_profile(profile: PathBuf) {
    if profile.as_os_str().is_empty() {
        return;
    }
    for _ in 0..10 {
        if clear_profile(&profile).is_ok() || !profile.exists() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
}

/// Removes a browser's folder, and the one Chromium makes in the temporary folder for its socket and
/// leaves behind when it is killed. The browser's folder has a link to it.
fn clear_profile(profile: &std::path::Path) -> std::io::Result<()> {
    if let Ok(socket) = std::fs::read_link(profile.join("SingletonSocket")) {
        // Only what Chromium puts there, and the folder when nothing else is in it.
        if let Some(dir) = socket.parent().filter(|dir| dir.is_absolute()) {
            for file in ["SingletonSocket", "SingletonCookie"] {
                let _ = std::fs::remove_file(dir.join(file));
            }
            let _ = std::fs::remove_dir(dir);
        }
    }
    std::fs::remove_dir_all(profile)
}

const PROFILE_PREFIX: &str = "streamerz-shot-";

/// The folders of browsers whose Streamerz is gone (it was killed, so nothing removed them). Linux
/// only: there a running Streamerz shows in /proc, so another one's browser is never touched.
fn sweep_stale_profiles() {
    #[cfg(target_os = "linux")]
    {
        static SWEPT: std::sync::Once = std::sync::Once::new();
        SWEPT.call_once(|| sweep_in(&std::env::temp_dir()));
    }
}

#[cfg(target_os = "linux")]
fn sweep_in(dir: &std::path::Path) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(pid) = name
            .to_str()
            .and_then(|n| n.strip_prefix(PROFILE_PREFIX))
            .and_then(|rest| rest.split('-').next())
            .and_then(|pid| pid.parse::<u32>().ok())
        else {
            continue;
        };
        if pid != std::process::id() && !std::path::Path::new("/proc").join(pid.to_string()).exists() {
            let _ = clear_profile(&entry.path());
        }
    }
}

impl Drop for Browser {
    fn drop(&mut self) {
        let profile = std::mem::take(&mut self.profile);
        let Some(mut child) = self.child.take() else {
            let _ = clear_profile(&profile);
            return;
        };
        let _ = child.start_kill();
        match tokio::runtime::Handle::try_current() {
            Ok(runtime) => {
                runtime.spawn(async move {
                    let _ = child.wait().await;
                    remove_profile(profile).await;
                });
            }
            Err(_) => {
                let _ = clear_profile(&profile);
            }
        }
    }
}

/// The colour behind the page, as the browser takes it.
pub(crate) fn backdrop(text: &str) -> Value {
    let hex = text.trim().trim_start_matches('#');
    if text.trim().eq_ignore_ascii_case("transparent") {
        return json!({"r": 0, "g": 0, "b": 0, "a": 0});
    }
    let part = |at: usize| u8::from_str_radix(hex.get(at..at + 2).unwrap_or(""), 16).ok();
    match (hex.len(), part(0), part(2), part(4)) {
        (6, Some(r), Some(g), Some(b)) => json!({"r": r, "g": g, "b": b, "a": 1}),
        _ => json!({"r": 31, "g": 31, "b": 35, "a": 1}),
    }
}

/// One line of what a page's console got: its words, whatever they were.
fn console_text(args: &Value) -> String {
    args.as_array()
        .into_iter()
        .flatten()
        .map(|a| match (&a["value"], a["description"].as_str()) {
            (Value::String(s), _) => s.clone(),
            (Value::Null, Some(d)) => d.to_owned(),
            (v, _) if !v.is_null() => v.to_string(),
            _ => a["type"].as_str().unwrap_or_default().to_owned(),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Open the page with no window, call `ready` once it is loaded and listening (to send it made-up
/// events), wait, and take the picture. Gives `{path, width, height, console, errors}`.
pub async fn take(ask: Ask, ready: impl FnOnce()) -> Result<Value, String> {
    let browser = launch(ask.width, ask.height, true)?;
    let result = tokio::time::timeout(
        Duration::from_millis(40_000 + ask.wait_ms),
        drive(&browser.profile, &ask, ready),
    )
    .await
    .unwrap_or_else(|_| Err(format!("{} took too long to draw the page", browser.name)));
    browser.close(Duration::ZERO).await;
    result
}

/// A Chromium browser found on this computer, started with no window, a profile of its own (removed
/// with it) and its debugging socket open.
pub(crate) fn launch(width: u32, height: u32, mute: bool) -> Result<Browser, String> {
    launch_with(width, height, mute, drawn_by())
}

/// The same, not waiting for a screen's next turn between pictures: for one that is asked for hundreds.
pub(crate) fn launch_quick(width: u32, height: u32) -> Result<Browser, String> {
    let extra = [drawn_by(), &["--disable-gpu-vsync", "--disable-frame-rate-limit"]].concat();
    launch_with(width, height, true, &extra)
}

/// What a browser with no window draws 3D with. Chromium on Linux gives such pages no WebGL unless it is
/// told: a 3D overlay then drew itself on the processor. Mesa's own software driver answers when there is
/// no graphics card.
fn drawn_by() -> &'static [&'static str] {
    if cfg!(target_os = "linux") {
        &["--use-angle=gl"]
    } else {
        &[]
    }
}

/// `launch`, with `extra` switches for the browser.
pub(crate) fn launch_with(width: u32, height: u32, mute: bool, extra: &[&str]) -> Result<Browser, String> {
    let browser = chromium()?;
    sweep_stale_profiles();
    let profile = std::env::temp_dir().join(format!(
        "{PROFILE_PREFIX}{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&profile).map_err(|e| format!("cannot make a folder for the browser: {e}"))?;
    let mut command = std::process::Command::new(&browser.exe);
    command
        .arg("--headless=new")
        .arg("--remote-debugging-port=0")
        .arg(format!("--user-data-dir={}", profile.display()))
        .arg(format!("--window-size={width},{height}"))
        .args([
            "--no-first-run",
            "--no-default-browser-check",
            "--disable-extensions",
            // It is open for moments: it fetches nothing for itself.
            "--disable-component-update",
            "--disable-background-networking",
            "--hide-scrollbars",
            "--autoplay-policy=no-user-gesture-required",
            "about:blank",
        ]);
    if mute {
        command.arg("--mute-audio");
    }
    command.args(extra);
    start(command, profile, browser.name)
}

/// A Chromium browser found on this computer.
fn chromium() -> Result<crate::browsers::Browser, String> {
    use crate::browsers::BrowserEngine;
    crate::browsers::installed()
        .into_iter()
        .find(|b| matches!(b.engine, BrowserEngine::Chromium | BrowserEngine::Edge))
        .ok_or_else(|| "This needs Chrome, Chromium, Brave or Edge on this computer, and none was found.".into())
}

/// A Chromium browser's window on `url`, for the person to use, with the profile folder `profile`
/// (new, removed with the browser) and its debugging socket open.
pub(crate) fn launch_window(profile: PathBuf, url: &str) -> Result<Browser, String> {
    let browser = chromium()?;
    std::fs::create_dir(&profile).map_err(|e| format!("cannot make a folder for the browser: {e}"))?;
    let mut command = std::process::Command::new(&browser.exe);
    command
        .arg("--remote-debugging-port=0")
        .arg(format!("--user-data-dir={}", profile.display()))
        .args(["--no-first-run", "--no-default-browser-check", "--new-window", url]);
    start(command, profile, browser.name)
}

fn start(command: std::process::Command, profile: PathBuf, name: &str) -> Result<Browser, String> {
    // In Flatpak, the browser is the host's. It ends with Streamerz, also when Streamerz is killed
    // (a TikTok live's browser runs for hours).
    let mut command = tokio::process::Command::from(crate::sandbox::on_host_tied(command));
    command
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true);
    #[cfg(target_os = "linux")]
    // SAFETY: only an async-signal-safe system call runs between fork and exec.
    unsafe {
        command.pre_exec(|| {
            libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL);
            Ok(())
        });
    }
    let child = command.spawn();
    // Made before the start, so the folder goes also when the browser does not start.
    let mut started = Browser {
        child: None,
        profile,
        name: name.to_string(),
        #[cfg(windows)]
        _job: None,
    };
    let child = child.map_err(|e| format!("cannot start {name}: {e}"))?;
    #[cfg(windows)]
    {
        started._job = crate::core::renderer_job::RendererJob::attach(&child).ok();
    }
    started.child = Some(child);
    Ok(started)
}

/// Where a browser started by `launch` listens, once it is up: its DevTools WebSocket address.
pub(crate) async fn devtools_address(profile: &std::path::Path) -> Result<String, String> {
    // The browser writes where it listens once it is up: the port, then the socket's path.
    let port_file = profile.join("DevToolsActivePort");
    for _ in 0..150 {
        if let Ok(text) = tokio::fs::read_to_string(&port_file).await {
            let mut lines = text.lines();
            if let (Some(port), Some(path)) = (lines.next(), lines.next()) {
                return Ok(format!("ws://127.0.0.1:{port}{path}"));
            }
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    Err("the browser did not start".into())
}

async fn drive(profile: &std::path::Path, ask: &Ask, ready: impl FnOnce()) -> Result<Value, String> {
    let address = devtools_address(profile).await?;
    let (mut ws, _) = tokio_tungstenite::connect_async(address)
        .await
        .map_err(|e| format!("cannot talk to the browser: {e}"))?;
    let mut next = 0u64;
    let mut console: Vec<Value> = Vec::new();
    let mut errors: Vec<String> = Vec::new();
    let mut loaded = false;
    // What the page says arrives between the answers: kept as it comes.
    let (page_url, script_lines) = (ask.url.clone(), ask.script_lines);
    let mut note = |message: &Value, loaded: &mut bool| match message["method"].as_str().unwrap_or_default() {
        "Runtime.consoleAPICalled" if console.len() < 50 => {
            let p = &message["params"];
            console.push(json!({"type": p["type"], "text": console_text(&p["args"])}));
        }
        "Runtime.exceptionThrown" if errors.len() < 50 => {
            let d = &message["params"]["exceptionDetails"];
            // What went wrong, without the browser's trail of addresses, and the line of the file.
            let what = d["exception"]["description"]
                .as_str()
                .or(d["text"].as_str())
                .unwrap_or("error")
                .lines()
                .next()
                .unwrap_or("error");
            let line = d["lineNumber"].as_u64().unwrap_or(0) + 1;
            let own = d["url"].as_str().is_none_or(|url| url.is_empty() || url == page_url);
            errors.push(if own {
                format!("{what} (line {})", line.saturating_sub(script_lines).max(1))
            } else {
                let file = d["url"]
                    .as_str()
                    .unwrap_or_default()
                    .rsplit('/')
                    .next()
                    .unwrap_or_default();
                format!("{what} ({file}:{line})")
            });
        }
        "Page.loadEventFired" => *loaded = true,
        _ => {}
    };
    macro_rules! call {
        ($session:expr, $method:expr, $params:expr) => {{
            next += 1;
            let mut request = json!({"id": next, "method": $method, "params": $params});
            if let Some(session) = $session {
                request["sessionId"] = Value::String(String::clone(session));
            }
            ws.send(Message::text(request.to_string()))
                .await
                .map_err(|e| format!("the browser went away: {e}"))?;
            loop {
                let message = ws.next().await.ok_or("the browser went away")?;
                let message = message.map_err(|e| format!("the browser went away: {e}"))?;
                let Message::Text(text) = message else { continue };
                let message: Value = serde_json::from_str(&text).unwrap_or_default();
                if message["id"] == next {
                    if let Some(error) = message["error"]["message"].as_str() {
                        break Err(format!("{}: {error}", $method));
                    }
                    break Ok(message["result"].clone());
                }
                note(&message, &mut loaded);
            }
        }};
    }
    let none: Option<&String> = None;
    let target = call!(none, "Target.createTarget", json!({"url": "about:blank"}))?;
    let attached = call!(
        none,
        "Target.attachToTarget",
        json!({"targetId": target["targetId"], "flatten": true})
    )?;
    let session = attached["sessionId"]
        .as_str()
        .ok_or("the browser opened no page")?
        .to_owned();
    let page = Some(&session);
    call!(page, "Page.enable", json!({}))?;
    call!(page, "Runtime.enable", json!({}))?;
    call!(
        page,
        "Emulation.setDeviceMetricsOverride",
        json!({"width": ask.width, "height": ask.height, "deviceScaleFactor": 1, "mobile": false})
    )?;
    call!(
        page,
        "Emulation.setDefaultBackgroundColorOverride",
        json!({"color": backdrop(&ask.background)})
    )?;
    let went = call!(page, "Page.navigate", json!({"url": ask.url}))?;
    if let Some(error) = went["errorText"].as_str().filter(|e| !e.is_empty()) {
        return Err(format!("the page did not open: {error}"));
    }
    // Until the page has loaded, then a moment for it to connect to its feed; `ready` sends it the
    // made-up events, and the wait lets it draw them.
    let mut waits = vec![Duration::from_millis(600), Duration::from_millis(ask.wait_ms)];
    let mut ready = Some(ready);
    let started = tokio::time::Instant::now();
    while !loaded && started.elapsed() < Duration::from_secs(20) {
        match tokio::time::timeout(Duration::from_millis(250), ws.next()).await {
            Ok(Some(Ok(Message::Text(text)))) => note(&serde_json::from_str(&text).unwrap_or_default(), &mut loaded),
            Ok(None) | Ok(Some(Err(_))) => return Err("the browser went away".into()),
            _ => {}
        }
    }
    for wait in waits.drain(..) {
        let until = tokio::time::Instant::now() + wait;
        while let Ok(message) = tokio::time::timeout_at(until, ws.next()).await {
            match message {
                Some(Ok(Message::Text(text))) => note(&serde_json::from_str(&text).unwrap_or_default(), &mut loaded),
                Some(Ok(_)) => {}
                _ => return Err("the browser went away".into()),
            }
        }
        if let Some(ready) = ready.take() {
            ready();
        }
    }
    let shot = call!(
        page,
        "Page.captureScreenshot",
        json!({"format": "png", "captureBeyondViewport": false})
    )?;
    use base64::Engine as _;
    let png = base64::engine::general_purpose::STANDARD
        .decode(shot["data"].as_str().unwrap_or_default())
        .map_err(|_| "the browser gave no picture".to_string())?;
    let path = if ask.path.trim().is_empty() {
        std::env::temp_dir().join(format!(
            "streamerz-overlay-{}-{}.png",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ))
    } else {
        let mut path = PathBuf::from(ask.path.trim());
        if path.extension().is_none() {
            path.set_extension("png");
        }
        path
    };
    tokio::fs::write(&path, &png)
        .await
        .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    let mut inline = Value::Null;
    if ask.inline {
        // The browser scales the picture down itself: no image code in Streamerz.
        let scale = inline_scale(ask.width, ask.height);
        let size = |side: u32| ((f64::from(side) * scale).round() as u32).max(1);
        let clip = json!({"x": 0, "y": 0, "width": ask.width, "height": ask.height, "scale": scale});
        let mut data = if scale < 1.0 {
            call!(page, "Page.captureScreenshot", json!({"format": "png", "clip": clip}))?["data"].clone()
        } else {
            shot["data"].clone()
        };
        let mut mime = "image/png";
        let see_through = backdrop(&ask.background)["a"] == 0;
        if data.as_str().map_or(0, str::len) > INLINE_BASE64 && !see_through {
            data = call!(
                page,
                "Page.captureScreenshot",
                json!({"format": "jpeg", "quality": 80, "clip": clip})
            )?["data"]
                .clone();
            mime = "image/jpeg";
        }
        if data.as_str().is_some_and(|d| !d.is_empty() && d.len() <= INLINE_BASE64) {
            inline = json!({"data": data, "mimeType": mime, "width": size(ask.width), "height": size(ask.height)});
        }
    }
    let _ = call!(none, "Browser.close", json!({}));
    let mut out = json!({"path": path.display().to_string(), "width": ask.width, "height": ask.height, "bytes": png.len(),
        "console": console, "errors": errors});
    if !inline.is_null() {
        out["inlineImage"] = inline;
    }
    Ok(out)
}

/// Request parameters for capturing a timed animation contact sheet (`overlay_frames`).
pub struct FramesAsk {
    pub url: String,
    pub width: u32,
    pub height: u32,
    /// Capture offsets in milliseconds after the test events fire (sorted, deduplicated, 1..=8).
    pub timestamps_ms: Vec<u64>,
    pub background: String,
    pub path: String,
    pub script_lines: u64,
    pub inline: bool,
}

/// Computes the percentage of pixels that changed meaningfully between two equal-sized RGBA frames.
pub fn frame_movement_pct(a: &[u8], b: &[u8]) -> f64 {
    let pixels = (a.len().min(b.len())) / 4;
    if pixels == 0 {
        return 0.0;
    }
    let mut changed = 0usize;
    for i in 0..pixels {
        let o = i * 4;
        let diff = (i16::from(a[o]) - i16::from(b[o])).abs()
            + (i16::from(a[o + 1]) - i16::from(b[o + 1])).abs()
            + (i16::from(a[o + 2]) - i16::from(b[o + 2])).abs()
            + (i16::from(a[o + 3]) - i16::from(b[o + 3])).abs();
        if diff > 16 {
            changed += 1;
        }
    }
    ((changed as f64 / pixels as f64) * 10_000.0).round() / 100.0
}

/// Automated text & layout linter for `overlay_frames`: detects broken tokens (`[object Object]`,
/// `undefined`, `NaN`) in rendered text, viewport overflow, and script errors.
pub fn lint_frame_report(visible_text: &str, overflow: &Value, errors: &[String]) -> Vec<Value> {
    let mut issues = Vec::new();
    for token in ["[object Object]", "undefined", "NaN"] {
        if visible_text.contains(token) {
            issues.push(json!({
                "kind": "broken_text",
                "severity": "error",
                "token": token,
                "message": format!("rendered overlay text contains '{token}'"),
            }));
        }
    }
    let ox = overflow["overflowX"].as_i64().unwrap_or(0);
    let oy = overflow["overflowY"].as_i64().unwrap_or(0);
    if ox > 2 || oy > 2 {
        issues.push(json!({
            "kind": "overflow",
            "severity": "warning",
            "overflowX": ox,
            "overflowY": oy,
            "message": format!("overlay content overflows viewport by {ox}x{oy} px"),
        }));
    }
    if let Some(clipped) = overflow["clippedCount"].as_u64().filter(|n| *n > 0) {
        issues.push(json!({
            "kind": "clipped",
            "severity": "warning",
            "count": clipped,
            "message": format!("{clipped} visible element(s) extend outside the overlay frame"),
        }));
    }
    for err in errors {
        issues.push(json!({
            "kind": "script_error",
            "severity": "error",
            "message": err,
        }));
    }
    issues
}

/// Normalizes and bounds requested animation timestamps (ms).
pub fn normalize_timestamps(raw: &[u64]) -> Vec<u64> {
    let mut times: Vec<u64> = if raw.is_empty() {
        vec![0, 400, 900, 1600]
    } else {
        raw.iter().copied().map(|t| t.min(15_000)).collect()
    };
    times.sort_unstable();
    times.dedup();
    times.truncate(8);
    if times.is_empty() {
        times.push(0);
    }
    times
}

/// Captures a timed sequence of frames in headless Chromium, composes them into one contact-sheet
/// PNG, computes inter-frame movement metrics, and checks for broken text and layout overflow.
pub async fn take_frames(ask: FramesAsk, ready: impl FnOnce()) -> Result<Value, String> {
    let total_wait = ask.timestamps_ms.iter().copied().max().unwrap_or(1600);
    let browser = launch(ask.width, ask.height, true)?;
    let result = tokio::time::timeout(
        Duration::from_millis(45_000 + total_wait),
        drive_frames(&browser.profile, &ask, ready),
    )
    .await
    .unwrap_or_else(|_| Err(format!("{} took too long to capture frames", browser.name)));
    browser.close(Duration::ZERO).await;
    result
}

async fn drive_frames(profile: &std::path::Path, ask: &FramesAsk, ready: impl FnOnce()) -> Result<Value, String> {
    let address = devtools_address(profile).await?;
    let (mut ws, _) = tokio_tungstenite::connect_async(address)
        .await
        .map_err(|e| format!("cannot talk to the browser: {e}"))?;
    let mut next = 0u64;
    let mut console: Vec<Value> = Vec::new();
    let mut errors: Vec<String> = Vec::new();
    let mut loaded = false;
    let (page_url, script_lines) = (ask.url.clone(), ask.script_lines);
    let mut note = |message: &Value, loaded: &mut bool| match message["method"].as_str().unwrap_or_default() {
        "Runtime.consoleAPICalled" if console.len() < 50 => {
            let p = &message["params"];
            console.push(json!({"type": p["type"], "text": console_text(&p["args"])}));
        }
        "Runtime.exceptionThrown" if errors.len() < 50 => {
            let d = &message["params"]["exceptionDetails"];
            let what = d["exception"]["description"]
                .as_str()
                .or(d["text"].as_str())
                .unwrap_or("error")
                .lines()
                .next()
                .unwrap_or("error");
            let line = d["lineNumber"].as_u64().unwrap_or(0) + 1;
            let own = d["url"].as_str().is_none_or(|url| url.is_empty() || url == page_url);
            errors.push(if own {
                format!("{what} (line {})", line.saturating_sub(script_lines).max(1))
            } else {
                let file = d["url"]
                    .as_str()
                    .unwrap_or_default()
                    .rsplit('/')
                    .next()
                    .unwrap_or_default();
                format!("{what} ({file}:{line})")
            });
        }
        "Page.loadEventFired" => *loaded = true,
        _ => {}
    };
    macro_rules! call {
        ($session:expr, $method:expr, $params:expr) => {{
            next += 1;
            let mut request = json!({"id": next, "method": $method, "params": $params});
            if let Some(session) = $session {
                request["sessionId"] = Value::String(String::clone(session));
            }
            ws.send(Message::text(request.to_string()))
                .await
                .map_err(|e| format!("the browser went away: {e}"))?;
            loop {
                let message = ws.next().await.ok_or("the browser went away")?;
                let message = message.map_err(|e| format!("the browser went away: {e}"))?;
                let Message::Text(text) = message else { continue };
                let message: Value = serde_json::from_str(&text).unwrap_or_default();
                if message["id"] == next {
                    if let Some(error) = message["error"]["message"].as_str() {
                        break Err(format!("{}: {error}", $method));
                    }
                    break Ok(message["result"].clone());
                }
                note(&message, &mut loaded);
            }
        }};
    }
    let none: Option<&String> = None;
    let target = call!(none, "Target.createTarget", json!({"url": "about:blank"}))?;
    let attached = call!(
        none,
        "Target.attachToTarget",
        json!({"targetId": target["targetId"], "flatten": true})
    )?;
    let session = attached["sessionId"]
        .as_str()
        .ok_or("the browser opened no page")?
        .to_owned();
    let page = Some(&session);
    call!(page, "Page.enable", json!({}))?;
    call!(page, "Runtime.enable", json!({}))?;
    call!(
        page,
        "Emulation.setDeviceMetricsOverride",
        json!({"width": ask.width, "height": ask.height, "deviceScaleFactor": 1, "mobile": false})
    )?;
    call!(
        page,
        "Emulation.setDefaultBackgroundColorOverride",
        json!({"color": backdrop(&ask.background)})
    )?;
    let went = call!(page, "Page.navigate", json!({"url": ask.url}))?;
    if let Some(error) = went["errorText"].as_str().filter(|e| !e.is_empty()) {
        return Err(format!("the page did not open: {error}"));
    }
    let started = tokio::time::Instant::now();
    while !loaded && started.elapsed() < Duration::from_secs(20) {
        match tokio::time::timeout(Duration::from_millis(250), ws.next()).await {
            Ok(Some(Ok(Message::Text(text)))) => note(&serde_json::from_str(&text).unwrap_or_default(), &mut loaded),
            Ok(None) | Ok(Some(Err(_))) => return Err("the browser went away".into()),
            _ => {}
        }
    }
    // Brief settle for window.streamerz WebSocket subscription before firing test events.
    let settle_until = tokio::time::Instant::now() + Duration::from_millis(500);
    while let Ok(message) = tokio::time::timeout_at(settle_until, ws.next()).await {
        if let Some(Ok(Message::Text(text))) = message {
            note(&serde_json::from_str(&text).unwrap_or_default(), &mut loaded);
        }
    }
    ready();

    let times = normalize_timestamps(&ask.timestamps_ms);
    let tile_side = 420u32;
    let scale = (f64::from(tile_side) / f64::from(ask.width.max(ask.height).max(1))).min(1.0);
    let clip = json!({"x": 0, "y": 0, "width": ask.width, "height": ask.height, "scale": scale});
    let mut tiles: Vec<(u32, u32, Vec<u8>)> = Vec::with_capacity(times.len());
    let mut frame_reports: Vec<Value> = Vec::with_capacity(times.len());
    let mut all_issues: Vec<Value> = Vec::new();
    let mut elapsed_ms = 0u64;
    use base64::Engine as _;

    for &target_ms in &times {
        let delta = target_ms.saturating_sub(elapsed_ms);
        if delta > 0 {
            let until = tokio::time::Instant::now() + Duration::from_millis(delta);
            while let Ok(message) = tokio::time::timeout_at(until, ws.next()).await {
                if let Some(Ok(Message::Text(text))) = message {
                    note(&serde_json::from_str(&text).unwrap_or_default(), &mut loaded);
                }
            }
            elapsed_ms = target_ms;
        }
        let shot = call!(page, "Page.captureScreenshot", json!({"format": "png", "clip": clip}))?;
        let png = base64::engine::general_purpose::STANDARD
            .decode(shot["data"].as_str().unwrap_or_default())
            .map_err(|_| "the browser gave no picture".to_string())?;
        let (_, tw, th, rgba) = streamerz_common::picture::decode_scaled(&png, 16_000_000, tile_side)
            .map_err(|e| format!("cannot decode frame: {e}"))?;
        let movement = tiles
            .last()
            .map(|prev| frame_movement_pct(&prev.2, &rgba))
            .unwrap_or(0.0);
        tiles.push((tw, th, rgba));

        // Inspect visible text and overflow on this frame.
        let dom_js = r#"(() => {
            const doc = document.documentElement;
            const text = (document.body && document.body.innerText) ? document.body.innerText : "";
            const vw = window.innerWidth || 0;
            const vh = window.innerHeight || 0;
            let clipped = 0;
            if (document.body) {
                for (const el of document.body.querySelectorAll('*')) {
                    const cs = getComputedStyle(el);
                    if (cs.display === 'none' || cs.visibility === 'hidden' || Number(cs.opacity) === 0) continue;
                    const r = el.getBoundingClientRect();
                    if (r.width === 0 || r.height === 0) continue;
                    if (r.right > vw + 2 || r.bottom > vh + 2 || r.left < -2 || r.top < -2) clipped++;
                }
            }
            return {
                text: text.slice(0, 4000),
                overflowX: Math.max(0, Math.round((doc ? doc.scrollWidth : 0) - vw)),
                overflowY: Math.max(0, Math.round((doc ? doc.scrollHeight : 0) - vh)),
                clippedCount: clipped
            };
        })()"#;
        let eval = call!(
            page,
            "Runtime.evaluate",
            json!({"expression": dom_js, "returnByValue": true})
        )?;
        let info = &eval["result"]["value"];
        let frame_issues = lint_frame_report(info["text"].as_str().unwrap_or_default(), info, &[]);
        for mut issue in frame_issues {
            issue["atMs"] = json!(target_ms);
            all_issues.push(issue);
        }
        frame_reports.push(json!({
            "atMs": target_ms,
            "width": tw,
            "height": th,
            "movementPct": movement,
            "overflowX": info["overflowX"].as_i64().unwrap_or(0),
            "overflowY": info["overflowY"].as_i64().unwrap_or(0),
        }));
    }

    let _ = call!(none, "Browser.close", json!({}));
    for err in &errors {
        all_issues.push(json!({"kind": "script_error", "severity": "error", "message": err}));
    }
    let cols = if tiles.len() <= 2 {
        tiles.len() as u32
    } else {
        2.max((tiles.len() as f64).sqrt().ceil() as u32)
    };
    let (sheet_w, sheet_h, sheet_rgba) = streamerz_common::picture::contact_sheet(&tiles, cols, 8, [24, 24, 27, 255]);
    let sheet_png = streamerz_common::picture::write_png(sheet_w, sheet_h, &sheet_rgba);
    let path = if ask.path.trim().is_empty() {
        std::env::temp_dir().join(format!(
            "streamerz-frames-{}-{}.png",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ))
    } else {
        let mut p = PathBuf::from(ask.path.trim());
        if p.extension().is_none() {
            p.set_extension("png");
        }
        p
    };
    tokio::fs::write(&path, &sheet_png)
        .await
        .map_err(|e| format!("cannot write {}: {e}", path.display()))?;

    let mut inline = Value::Null;
    if ask.inline {
        let b64 = base64::engine::general_purpose::STANDARD.encode(&sheet_png);
        if b64.len() <= INLINE_BASE64 {
            inline = json!({"data": b64, "mimeType": "image/png", "width": sheet_w, "height": sheet_h});
        }
    }

    let animated = frame_reports
        .iter()
        .skip(1)
        .any(|f| f["movementPct"].as_f64().unwrap_or(0.0) > 0.1);
    let max_movement = frame_reports
        .iter()
        .filter_map(|f| f["movementPct"].as_f64())
        .fold(0.0f64, f64::max);

    let mut out = json!({
        "path": path.display().to_string(),
        "width": sheet_w,
        "height": sheet_h,
        "bytes": sheet_png.len(),
        "frames": frame_reports,
        "animated": animated,
        "maxMovementPct": max_movement,
        "issues": all_issues,
        "passed": all_issues.is_empty(),
        "console": console,
        "errors": errors,
    });
    if !inline.is_null() {
        out["inlineImage"] = inline;
    }
    Ok(out)
}

/// Decodes a JPEG or WebP image into a small scaled PNG using headless Chromium's `<canvas>`
/// (local data URL only, zero network).
pub async fn transcode_to_png(bytes: &[u8], mime: &str, max_side: u32) -> Result<Vec<u8>, String> {
    let script = r#"const [img] = await pictures();
        const scale = Math.min(1, input.side / Math.max(1, img.naturalWidth, img.naturalHeight));
        const c = document.createElement("canvas");
        c.width = Math.max(1, Math.round(img.naturalWidth * scale));
        c.height = Math.max(1, Math.round(img.naturalHeight * scale));
        c.getContext("2d").drawImage(img, 0, 0, c.width, c.height);
        return c.toDataURL("image/png");"#;
    canvas(script, &[(mime, bytes)], json!({"side": max_side})).await
}

/// Runs `script` in an empty page of the headless browser and gives back the picture it returns as a data
/// address. `await pictures()` is `images` (type, bytes) decoded, `input` what it is told. Nothing of it
/// touches the network.
pub async fn canvas(script: &str, images: &[(&str, &[u8])], input: Value) -> Result<Vec<u8>, String> {
    use base64::Engine as _;
    let addresses: Vec<String> = images
        .iter()
        .map(|(mime, bytes)| {
            let data = base64::engine::general_purpose::STANDARD.encode(bytes);
            format!("data:{mime};base64,{data}")
        })
        .collect();
    let script = format!(
        r#"(async () => {{
            const input = {input}, addresses = {};
            const pictures = () => Promise.all(addresses.map(src => new Promise((resolve, reject) => {{
                const img = new Image();
                img.onload = () => resolve(img);
                img.onerror = () => reject("broken image");
                img.src = src;
            }})));
            {script}
        }})()"#,
        json!(addresses)
    );
    let browser = launch(64, 64, true)?;
    let done = tokio::time::timeout(Duration::from_secs(20), evaluate(&browser.profile, &script)).await;
    browser.close(Duration::ZERO).await;
    done.unwrap_or_else(|_| Err("image decode timed out".into()))
}

async fn evaluate(profile: &std::path::Path, script: &str) -> Result<Vec<u8>, String> {
    use base64::Engine as _;
    let address = devtools_address(profile).await?;
    let (mut ws, _) = tokio_tungstenite::connect_async(address)
        .await
        .map_err(|e| format!("cannot talk to the browser: {e}"))?;
    let mut next = 0u64;
    macro_rules! call {
        ($session:expr, $method:expr, $params:expr) => {{
            next += 1;
            let mut request = json!({"id": next, "method": $method, "params": $params});
            if let Some(session) = $session {
                request["sessionId"] = Value::String(String::clone(session));
            }
            ws.send(Message::text(request.to_string()))
                .await
                .map_err(|e| format!("the browser went away: {e}"))?;
            loop {
                let message = ws.next().await.ok_or("the browser went away")?;
                let message = message.map_err(|e| format!("the browser went away: {e}"))?;
                let Message::Text(text) = message else { continue };
                let message: Value = serde_json::from_str(&text).unwrap_or_default();
                if message["id"] == next {
                    if let Some(error) = message["error"]["message"].as_str() {
                        break Err(format!("{}: {error}", $method));
                    }
                    break Ok(message["result"].clone());
                }
            }
        }};
    }
    let none: Option<&String> = None;
    let target = call!(none, "Target.createTarget", json!({"url": "about:blank"}))?;
    let attached = call!(
        none,
        "Target.attachToTarget",
        json!({"targetId": target["targetId"], "flatten": true})
    )?;
    let session = attached["sessionId"].as_str().ok_or("no page session")?.to_owned();
    let page = Some(&session);
    call!(page, "Runtime.enable", json!({}))?;
    let eval = call!(
        page,
        "Runtime.evaluate",
        json!({"expression": script, "awaitPromise": true, "returnByValue": true})
    )?;
    let _ = call!(none, "Browser.close", json!({}));
    let data = eval["result"]["value"]
        .as_str()
        .and_then(|address| address.split_once("base64,"))
        .map(|(_, data)| data)
        .filter(|data| !data.is_empty())
        .ok_or("could not decode image")?;
    base64::engine::general_purpose::STANDARD
        .decode(data)
        .map_err(|_| "the browser gave back a broken picture".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "linux")]
    #[test]
    fn a_page_with_no_window_can_draw_in_3d() {
        assert_eq!(!drawn_by().is_empty(), cfg!(target_os = "linux"));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_killed_streamerz_leaves_no_browser_folder_behind_but_a_running_ones_stay() {
        let dir = std::env::temp_dir().join(format!("streamerz-sweep-test-{}", std::process::id()));
        let gone = dir.join(format!("{PROFILE_PREFIX}{}-0", u32::MAX - 1));
        let own = dir.join(format!("{PROFILE_PREFIX}{}-0", std::process::id()));
        let running = dir.join(format!("{PROFILE_PREFIX}1-0"));
        let other = dir.join("unrelated-1-0");
        for folder in [&gone, &own, &running, &other] {
            std::fs::create_dir_all(folder.join("Default")).unwrap();
        }
        sweep_in(&dir);
        assert!(!gone.exists());
        assert!(own.exists() && running.exists() && other.exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_closed_browser_folder_goes_even_when_it_was_busy_a_moment() {
        crate::engine::tests::run(async {
            let dir = std::env::temp_dir().join(format!("streamerz-remove-test-{}", std::process::id()));
            std::fs::create_dir_all(dir.join("Default")).unwrap();
            remove_profile(dir.clone()).await;
            assert!(!dir.exists());
            remove_profile(PathBuf::new()).await;
        });
    }

    #[test]
    fn the_backdrop_is_a_colour_or_nothing() {
        assert_eq!(backdrop("transparent")["a"], 0);
        assert_eq!(backdrop("#ff0080"), json!({"r": 255, "g": 0, "b": 128, "a": 1}));
        assert_eq!(backdrop(""), json!({"r": 31, "g": 31, "b": 35, "a": 1}));
        assert_eq!(backdrop("#zzz")["r"], 31);
    }

    #[cfg(target_os = "linux")]
    fn socket_folder(profile: &std::path::Path) -> PathBuf {
        profile.with_extension("socket")
    }

    /// A process that waits, in a profile folder of its own, standing in for a browser.
    #[cfg(target_os = "linux")]
    fn sleeper(tag: &str) -> (Browser, u32) {
        let profile = std::env::temp_dir().join(format!("streamerz-shot-test-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&profile).unwrap();
        std::fs::write(profile.join("Local State"), "{}").unwrap();
        // Chromium's socket is in a folder of its own.
        let socket = socket_folder(&profile);
        std::fs::create_dir_all(&socket).unwrap();
        std::fs::write(socket.join("SingletonSocket"), "").unwrap();
        std::os::unix::fs::symlink("1", socket.join("SingletonCookie")).unwrap();
        std::os::unix::fs::symlink(socket.join("SingletonSocket"), profile.join("SingletonSocket")).unwrap();
        let child = tokio::process::Command::new("sleep")
            .arg("30")
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        let pid = child.id().unwrap();
        let browser = Browser {
            child: Some(child),
            profile,
            name: "test".into(),
        };
        (browser, pid)
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_browser_given_up_is_killed_and_then_its_folder_goes() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        tokio::task::LocalSet::new().block_on(&runtime, async {
            let (browser, pid) = sleeper("drop");
            let profile = browser.profile.clone();
            drop(browser);
            for _ in 0..250 {
                if !profile.exists() {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            assert!(!profile.exists(), "the folder goes");
            assert!(!socket_folder(&profile).exists(), "the socket's folder goes");
            assert!(
                !std::path::Path::new(&format!("/proc/{pid}")).exists(),
                "the process is gone"
            );

            let (browser, pid) = sleeper("close");
            let profile = browser.profile.clone();
            browser.close(Duration::ZERO).await;
            assert!(!profile.exists() && !std::path::Path::new(&format!("/proc/{pid}")).exists());
            assert!(!socket_folder(&profile).exists());
        });
    }

    #[test]
    fn a_large_page_is_scaled_down_for_the_answer() {
        assert_eq!(inline_scale(1280, 720), 1.0);
        assert_eq!(inline_scale(320, 180), 1.0);
        assert_eq!(inline_scale(1920, 1080), 1280.0 / 1920.0);
        assert_eq!(inline_scale(1080, 1920), 1280.0 / 1920.0);
        assert_eq!(inline_scale(0, 0), 1.0);
    }

    #[test]
    fn console_lines_read_as_text() {
        let args = json!([{"type": "string", "value": "spun"}, {"type": "number", "value": 3},
            {"type": "object", "description": "Object"}]);
        assert_eq!(console_text(&args), "spun 3 Object");
    }

    #[test]
    fn frame_linter_flags_broken_tokens_overflow_and_measures_movement() {
        let a = vec![10, 10, 10, 255, 10, 10, 10, 255];
        let b = vec![10, 10, 10, 255, 220, 220, 220, 255];
        assert_eq!(frame_movement_pct(&a, &a), 0.0);
        assert_eq!(frame_movement_pct(&a, &b), 50.0);

        assert_eq!(normalize_timestamps(&[]), vec![0, 400, 900, 1600]);
        assert_eq!(normalize_timestamps(&[500, 100, 500, 99_999]), vec![100, 500, 15_000]);

        let clean = lint_frame_report(
            "Hello Ana!",
            &json!({"overflowX": 0, "overflowY": 0, "clippedCount": 0}),
            &[],
        );
        assert!(clean.is_empty());

        let bad = lint_frame_report(
            "User: [object Object] score: NaN msg: undefined",
            &json!({"overflowX": 42, "overflowY": 0, "clippedCount": 2}),
            &["ReferenceError: x is not defined (line 4)".into()],
        );
        assert!(bad.iter().any(|i| i["token"] == "[object Object]"));
        assert!(bad.iter().any(|i| i["token"] == "undefined"));
        assert!(bad.iter().any(|i| i["token"] == "NaN"));
        assert!(bad.iter().any(|i| i["kind"] == "overflow"));
        assert!(bad.iter().any(|i| i["kind"] == "clipped"));
        assert!(bad.iter().any(|i| i["kind"] == "script_error"));
    }
}

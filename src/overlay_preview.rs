//! The live preview on an overlay's own page: a Chromium browser with no window opens the page and
//! sends a picture only when the page repaints (`Page.startScreencast`), at most 30 a second, each one
//! acknowledged. The window asks for the newest picture when told one came, and draws it.
//!
//! Nothing runs until the window shows an overlay's page. The browser is closed when the page is left,
//! when another overlay is opened, and when the window closes (it is gone while Streamerz is hidden).

use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::sync::Mutex;
use std::time::Duration;
use tokio::sync::{mpsc, oneshot};
use tokio_tungstenite::tungstenite::Message;

/// The fastest the pictures come: one each 50 ms (20 a second), smooth enough to judge a motion.
const FRAME_GAP: Duration = Duration::from_millis(50);

/// The gap with another program in front: the page may be edited there, so it still follows.
const AWAY_GAP: Duration = Duration::from_millis(200);
/// How long a picture waits to be taken by the window before the next one is made all the same.
const TAKEN: Duration = Duration::from_millis(250);
/// The longest side of the pictures until the window says how large it draws them.
const FIRST_EDGE: u32 = 1280;

/// How long the browser has to answer a request while the preview starts.
const ANSWER: Duration = Duration::from_secs(15);

/// What is shown, and how to reach the browser that shows it.
struct Session {
    /// The page and its size, so asking again for the same one keeps the browser.
    key: String,
    /// The overlay row (`<group>:<file>`) the preview was started for.
    item: String,
    /// Clicks, the wheel and keys for the page, a reload and a test.
    input: mpsc::UnboundedSender<Command>,
    _stop: oneshot::Sender<()>,
}

/// What the window or the core asks of the running preview.
#[derive(Debug, PartialEq)]
pub(crate) enum Command {
    /// A click, the wheel or a key, as `input_request` reads it.
    Input(Value),
    /// Load the page again, skipping the cache.
    Reload,
    /// A test (`{events, topics}`) for this preview page alone.
    Test(Value),
    Media(&'static str),
    /// The window draws the pictures at another size.
    Fit,
}

/// What the window said when it took the last picture.
#[derive(Clone, Copy, Default)]
struct Want {
    /// The longest side of the page as it is drawn, in pixels. 0: not said yet.
    edge: u32,
    away: bool,
    /// How far OBS is behind (`strain`): the pictures wait for it.
    strain: u8,
}

impl Want {
    /// The longest side asked of the browser for a page this large: in steps, so a window being resized
    /// doesn't start over at every pixel.
    fn edge(self, page: u32) -> u32 {
        if self.edge == 0 {
            FIRST_EDGE
        } else {
            self.edge.div_ceil(64) * 64
        }
        .min(page)
        .max(64)
    }
    fn gap(self) -> Duration {
        let gap = if self.away { AWAY_GAP } else { FRAME_GAP };
        gap * [1, 3, 10, 30][usize::from(self.strain.min(3))]
    }
}

/// The state of the page in the preview browser, for the core's checks and the window's buttons.
#[derive(Clone, Copy, Default)]
struct PageState {
    /// The page's main frame has a script context the test can be handed to.
    ready: bool,
    /// A reload was asked and its new page has not been drawn yet.
    reloading: bool,
}

thread_local! {
    static SESSION: RefCell<Option<Session>> = const { RefCell::new(None) };
    static WANT: std::cell::Cell<Want> = const { std::cell::Cell::new(Want { edge: 0, away: false, strain: 0 }) };
    static TOOK: std::rc::Rc<tokio::sync::Notify> = std::rc::Rc::default();
    static PAGE: std::cell::Cell<PageState> = const { std::cell::Cell::new(PageState { ready: false, reloading: false }) };
}

fn set_page(change: impl FnOnce(&mut PageState)) {
    let mut page = PAGE.get();
    change(&mut page);
    PAGE.set(page);
}

/// The one function the preview runs in the page for a test: it hands the test to the handler the
/// overlay client sets on a preview page, and says whether there was one. Fixed: nothing typed
/// anywhere is ever made into code, the test goes in as an argument.
const TEST_FUNCTION: &str = "function (test) { const handle = window.__streamerzPreviewTest; if (typeof handle !== 'function') return false; handle(test); return true; }";

/// The newest picture: its number, its format (`jpeg` or `png`) and its base64 payload (kept
/// encoded as Chromium DevTools delivered it, avoiding a decode + re-encode on every frame).
struct Frame {
    seq: u64,
    format: &'static str,
    data: String,
    width: u32,
    height: u32,
}

static FRAME: Mutex<Frame> = Mutex::new(Frame {
    seq: 0,
    format: "jpeg",
    data: String::new(),
    width: 0,
    height: 0,
});

/// What the preview is asked to show.
pub struct Ask {
    pub url: String,
    pub width: u32,
    pub height: u32,
    /// `transparent` (drawn on a checkerboard by the window), `#rrggbb`, or empty for dark grey.
    pub background: String,
}

/// Shows `ask` in the preview for the overlay row `item`: the browser starts, or keeps going when it
/// already shows the same.
#[cfg(test)]
pub fn start(item: &str, ask: Ask) {
    start_with(item, ask, false);
}

/// `start`; `again` starts a new browser even for the page already shown (a reload with no session).
pub fn start_with(item: &str, ask: Ask, again: bool) {
    let key = format!("{}|{}x{}|{}", ask.url, ask.width, ask.height, ask.background);
    if !again && SESSION.with_borrow(|s| s.as_ref().is_some_and(|s| s.key == key && !s.input.is_closed())) {
        return;
    }
    ERROR.with_borrow_mut(String::clear);
    PAGE.set(PageState::default());
    let (stop_tx, stop_rx) = oneshot::channel();
    let (input_tx, input_rx) = mpsc::unbounded_channel();
    // The one before goes with its Session: its stop sender is dropped, and its task ends.
    SESSION.with_borrow_mut(|s| {
        *s = Some(Session {
            key,
            item: item.to_owned(),
            input: input_tx,
            _stop: stop_tx,
        })
    });
    if let Ok(mut frame) = FRAME.lock() {
        frame.data = String::new();
    }
    tokio::task::spawn_local(async move {
        if let Err(error) = run(ask, stop_rx, input_rx, None).await {
            crate::warn(format!("Overlay preview: {error}"));
            set_error(error);
        }
    });
}

/// Stops the preview and closes its browser. Its last picture and the scene's go too: nothing of it
/// stays in memory once the window has left the overlay.
pub fn stop() {
    SESSION.with_borrow_mut(|s| s.take());
    PAGE.set(PageState::default());
    if let Ok(mut frame) = FRAME.lock() {
        frame.data = String::new();
    }
    forget_scene();
    ERROR.with_borrow_mut(String::clear);
}

/// Drops the scene's picture, keeping its number.
pub fn forget_scene() {
    if let Ok(mut scene) = SCENE.lock() {
        scene.1 = String::new();
    }
    SCENE_ERROR.with_borrow_mut(String::clear);
}

/// Whether a preview is running.
pub fn running() -> bool {
    SESSION.with_borrow(|s| s.as_ref().is_some_and(|s| !s.input.is_closed()))
}

/// The overlay row the running preview shows.
pub fn item() -> Option<String> {
    SESSION.with_borrow(|s| s.as_ref().filter(|s| !s.input.is_closed()).map(|s| s.item.clone()))
}

/// Whether the preview's page can take a test now.
pub fn ready() -> bool {
    running() && PAGE.get().ready && !PAGE.get().reloading
}

fn send(command: Command) -> bool {
    SESSION.with_borrow(|s| s.as_ref().is_some_and(|s| s.input.send(command).is_ok()))
}

/// A click, the wheel or a key, at the page's own coordinates: `{"type": "mouse", "event":
/// "mousePressed", "x", "y", "button"}`, `{"type": "wheel", "x", "y", "deltaY"}`, `{"type": "key",
/// "event": "keyDown", "key", "text"}`.
pub fn input(event: Value) {
    send(Command::Input(event));
}

/// Loads the preview's page again (its draft, zoom and backdrop stay: they live in the core and the
/// window). False when no preview runs, so the caller starts one. A reload already on its way is
/// the same reload.
pub fn reload() -> bool {
    if !running() {
        return false;
    }
    if PAGE.get().reloading {
        return true;
    }
    set_page(|page| {
        page.reloading = true;
        page.ready = false;
    });
    send(Command::Reload)
}

/// Hands a test to the preview's page alone: no other page, browser or OBS gets it.
pub fn test(payload: Value) -> Result<(), String> {
    if !ready() || !send(Command::Test(payload)) {
        return Err(crate::i18n::tr("overlays.preview.unavailable").into());
    }
    Ok(())
}

/// Whether a preview runs, for what, and whether a test or a reload can be asked now.
pub fn status() -> Value {
    let page = PAGE.get();
    json!({"running": running(), "item": item().unwrap_or_default(), "ready": ready(), "reloading": page.reloading,
        "error": ERROR.with_borrow(Clone::clone)})
}

thread_local! {
    static ERROR: RefCell<String> = const { RefCell::new(String::new()) };
}

fn set_error(error: String) {
    ERROR.with_borrow_mut(|e| *e = error);
    crate::host::preview();
}

/// A picture of the OBS scene, drawn behind a see-through page: its number and its data (base64 JPEG).
static SCENE: Mutex<(u64, String)> = Mutex::new((0, String::new()));

thread_local! {
    /// Why the last still could not be taken (empty once one comes).
    static SCENE_ERROR: RefCell<String> = const { RefCell::new(String::new()) };
}

/// Keeps a picture of the scene (`data:image/jpg;base64,...` as OBS gives it) and tells the window.
pub fn set_scene(data_uri: &str) {
    let data = data_uri.split_once("base64,").map_or(data_uri, |(_, d)| d);
    if let Ok(mut scene) = SCENE.lock() {
        scene.0 += 1;
        scene.1 = data.to_owned();
    }
    SCENE_ERROR.with_borrow_mut(String::clear);
    crate::host::preview();
}

/// No still this time: the old one goes (it no longer shows the scene) and the window hears why.
pub fn scene_failed(error: String) {
    if let Ok(mut scene) = SCENE.lock() {
        scene.0 += 1;
        scene.1 = String::new();
    }
    SCENE_ERROR.with_borrow_mut(|e| *e = error);
    crate::host::preview();
}

/// The scene's picture when it is newer than `have`.
pub fn scene(have: u64) -> Value {
    let error = SCENE_ERROR.with_borrow(Clone::clone);
    let mut out = match SCENE.lock() {
        Ok(scene) if scene.0 > have && !scene.1.is_empty() => json!({"sceneSeq": scene.0, "scene": scene.1}),
        Ok(scene) => json!({"sceneSeq": scene.0}),
        Err(_) => json!({}),
    };
    if !error.is_empty() {
        out["sceneError"] = error.into();
    }
    out
}

#[cfg(test)]
pub(crate) fn test_preview(item: &str) -> mpsc::UnboundedReceiver<Command> {
    let (stop_tx, _stop_rx) = oneshot::channel();
    let (input_tx, input_rx) = mpsc::unbounded_channel();
    SESSION.with_borrow_mut(|s| {
        *s = Some(Session {
            key: item.into(),
            item: item.into(),
            input: input_tx,
            _stop: stop_tx,
        });
    });
    set_page(|page| {
        page.ready = true;
        page.reloading = false;
    });
    input_rx
}

/// How the window draws the pictures now: the longest side in pixels, whether another program is in front,
/// and how far OBS is behind.
pub fn fit(edge: u32, away: bool, strain: u8) {
    let before = WANT.replace(Want { edge, away, strain });
    if before.edge(u32::MAX) != WANT.get().edge(u32::MAX) {
        send(Command::Fit);
    }
}

/// The newest picture when it is newer than `have`, base64 encoded; else just where it is.
pub fn frame(have: u64) -> Value {
    let error = ERROR.with_borrow(Clone::clone);
    let Ok(frame) = FRAME.lock() else {
        return json!({"seq": have});
    };
    let page = PAGE.get();
    if frame.seq <= have || frame.data.is_empty() {
        return json!({"seq": frame.seq, "running": running(), "error": error, "ready": page.ready, "reloading": page.reloading});
    }
    // The browser makes the next one now, not before: a window that is slow or gone costs nothing.
    TOOK.with(|took| took.notify_one());
    json!({"seq": frame.seq, "format": frame.format, "width": frame.width, "height": frame.height,
        "data": frame.data.as_str(), "running": true, "error": error,
        "ready": page.ready, "reloading": page.reloading})
}

fn keep(format: &'static str, data: &str, width: u32, height: u32) {
    if data.is_empty() {
        return;
    }
    if let Ok(mut frame) = FRAME.lock() {
        frame.seq += 1;
        frame.format = format;
        frame.data.clear();
        frame.data.push_str(data);
        frame.width = width;
        frame.height = height;
    }
    crate::host::preview();
}

/// The DevTools request for a command: the reload, the test in the page's main frame (only once it
/// has a script context), or an input event.
fn command_request(command: &Command, context: Option<u64>) -> Option<(&'static str, Value)> {
    match command {
        Command::Reload => Some(("Page.reload", json!({"ignoreCache": true}))),
        Command::Test(payload) => context.map(|context| {
            (
                "Runtime.callFunctionOn",
                json!({"functionDeclaration": TEST_FUNCTION, "executionContextId": context,
                    "arguments": [{"value": payload}], "returnByValue": true, "awaitPromise": false}),
            )
        }),
        Command::Input(event) => input_request(event),
        // Two requests: the loop sends them.
        Command::Fit => None,
        Command::Media(op) => {
            let expression = match *op {
                "play" => "document.querySelector('video')?.play()",
                "pause" => "document.querySelector('video')?.pause()",
                "restart" => "document.querySelector('video').currentTime=0;document.querySelector('video').play()",
                "stop" => "document.querySelector('video').pause();document.querySelector('video').currentTime=0",
                _ => return None,
            };
            Some(("Runtime.evaluate", json!({"expression":expression})))
        }
    }
}

/// The main frame's script context as the browser tells it: a new one (`Some(Some(id))`), gone
/// (`Some(None)`), or a message about something else (`None`).
fn context_change(message: &Value, frame: &str, current: Option<u64>) -> Option<Option<u64>> {
    let params = &message["params"];
    match message["method"].as_str()? {
        "Runtime.executionContextCreated" => {
            let context = &params["context"];
            let aux = &context["auxData"];
            (aux["isDefault"] == true && aux["frameId"] == frame).then(|| context["id"].as_u64())
        }
        "Runtime.executionContextDestroyed" => {
            (params["executionContextId"].as_u64() == current && current.is_some()).then_some(None)
        }
        "Runtime.executionContextsCleared" => Some(None),
        _ => None,
    }
}

/// The DevTools request for one input event, or none when it isn't one.
fn input_request(event: &Value) -> Option<(&'static str, Value)> {
    let number = |k: &str| event[k].as_f64().unwrap_or(0.0);
    match event["type"].as_str()? {
        "mouse" => Some((
            "Input.dispatchMouseEvent",
            json!({"type": event["event"].as_str().unwrap_or("mouseMoved"), "x": number("x"), "y": number("y"),
                "button": event["button"].as_str().unwrap_or("left"), "clickCount": event["clickCount"].as_u64().unwrap_or(1)}),
        )),
        "wheel" => Some((
            "Input.dispatchMouseEvent",
            json!({"type": "mouseWheel", "x": number("x"), "y": number("y"), "deltaX": number("deltaX"), "deltaY": number("deltaY")}),
        )),
        "key" => {
            let mut params = json!({"type": event["event"].as_str().unwrap_or("keyDown"), "key": event["key"]});
            if let Some(text) = event["text"].as_str().filter(|t| !t.is_empty()) {
                params["text"] = text.into();
            }
            Some(("Input.dispatchKeyEvent", params))
        }
        _ => None,
    }
}

/// A Stream layer uses the same screencast as the editor, in its own window of a
/// shared muted browser. A full channel holds back the next acknowledgement.
pub(crate) struct Stage {
    pub browser: std::rc::Rc<crate::overlay_shot::Browser>,
    pub frames: mpsc::Sender<String>,
    pub video: Option<bool>, // Some(looping) for a local video
    pub edge: u32,
    pub gap: Duration,
}

pub(crate) async fn run(
    ask: Ask,
    mut stop: oneshot::Receiver<()>,
    mut input: mpsc::UnboundedReceiver<Command>,
    stage: Option<Stage>,
) -> Result<(), String> {
    // The preview has sound: the page plays it as OBS would.
    let browser = match &stage {
        Some(layer) => layer.browser.clone(),
        None => std::rc::Rc::new(crate::overlay_shot::launch(ask.width, ask.height, false)?),
    };
    let address = crate::overlay_shot::devtools_address(&browser.profile).await?;
    let (mut ws, _) = tokio::time::timeout(Duration::from_secs(10), tokio_tungstenite::connect_async(address))
        .await
        .map_err(|_| "the browser doesn't answer".to_owned())?
        .map_err(|e| format!("cannot talk to the browser: {e}"))?;
    let mut next = 0u64;
    let mut frame_id = String::new();
    let mut context = None;
    let mut loaded = false;
    // Requests are sent in order and their answers waited for, until the screencast starts. A browser
    // that stops answering is given up (and closed) rather than waited for while the window waits too.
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
            let answer = tokio::time::timeout(ANSWER, async {
                loop {
                    let message = match ws.next().await {
                        Some(Ok(message)) => message,
                        Some(Err(e)) => break Err(format!("the browser went away: {e}")),
                        None => break Err("the browser went away".to_string()),
                    };
                    let Message::Text(text) = message else { continue };
                    let message: Value = serde_json::from_str(&text).unwrap_or_default();
                    // Navigation and context notifications can precede a command reply.
                    if !frame_id.is_empty() {
                        if let Some(change) = context_change(&message, &frame_id, context) {
                            context = change;
                        }
                        if message["method"] == "Page.loadEventFired" {
                            loaded = true;
                        }
                    }
                    if message["id"] == next {
                        if let Some(error) = message["error"]["message"].as_str() {
                            break Err(format!("{}: {error}", $method));
                        }
                        break Ok(message["result"].clone());
                    }
                }
            })
            .await;
            answer.unwrap_or_else(|_| Err(format!("{}: the browser did not answer", $method)))
        }};
    }
    let none: Option<&String> = None;
    // The tab the browser opened with: a page made by Target.createTarget gets no screencast.
    let target = if stage.is_some() {
        call!(
            none,
            "Target.createTarget",
            json!({"url":"about:blank","newWindow":true,
            "width":ask.width,"height":ask.height})
        )?
    } else {
        let targets = call!(none, "Target.getTargets", json!({}))?;
        let first = targets["targetInfos"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|t| t["type"] == "page")
            .cloned();
        let target = match first {
            Some(t) => t,
            None => call!(none, "Target.createTarget", json!({"url": "about:blank"}))?,
        };
        target
    };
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
    // A window the browser opens for a Stream layer counts as hidden, and a hidden page never loads
    // its video: it is shown as focused instead.
    if stage.is_some() {
        call!(page, "Emulation.setFocusEmulationEnabled", json!({"enabled": true}))?;
    }
    // The page's script contexts, to hand a test to the main frame's (and only to it).
    if stage.is_none() {
        call!(page, "Runtime.enable", json!({}))?;
    }
    frame_id = target["targetId"].as_str().unwrap_or_default().to_owned();
    call!(
        page,
        "Emulation.setDeviceMetricsOverride",
        json!({"width": ask.width, "height": ask.height, "deviceScaleFactor": 1, "mobile": false})
    )?;
    let see_through = ask.background.trim().eq_ignore_ascii_case("transparent");
    call!(
        page,
        "Emulation.setDefaultBackgroundColorOverride",
        json!({"color": crate::overlay_shot::backdrop(&ask.background)})
    )?;
    let video = stage.as_ref().and_then(|s| s.video);
    if let Some(looping) = video {
        let script = r#"document.addEventListener('DOMContentLoaded', () => {
            const v = document.querySelector('video');
            if (!v) return;
            v.controls = false; v.muted = true; v.loop = LOOP;
            v.style.cssText = 'position:fixed;inset:0;width:100%;height:100%;object-fit:fill';
            v.play();
        });"#
            .replace("LOOP", if looping { "true" } else { "false" });
        call!(page, "Page.addScriptToEvaluateOnNewDocument", json!({"source":script}))?;
    }
    let went = call!(page, "Page.navigate", json!({"url": ask.url}))?;
    if let Some(error) = went["errorText"].as_str().filter(|e| !e.is_empty()) {
        return Err(format!("the page did not open: {error}"));
    }
    // The screencast only runs for the page in front.
    call!(none, "Target.activateTarget", json!({"targetId": target["targetId"]}))?;
    call!(page, "Page.bringToFront", json!({}))?;
    // A see-through page needs PNG (JPEG has no transparency); else JPEG, much smaller.
    let format = if see_through { "png" } else { "jpeg" };
    // While the page is still being put in place the browser says it has none: asked again a moment later.
    let page_edge = ask.width.max(ask.height);
    let mut edge = stage.as_ref().map_or_else(|| WANT.get().edge(page_edge), |s| s.edge);
    let took = TOOK.with(std::rc::Rc::clone);
    let cast =
        |edge: u32| json!({"format": format, "quality": 80, "maxWidth": edge, "maxHeight": edge, "everyNthFrame": 1});
    let mut tries = 0;
    loop {
        let started = call!(page, "Page.startScreencast", cast(edge));
        match started {
            Ok(_) => break,
            Err(error) if tries < 40 && error.contains("Not attached") => {
                tries += 1;
                tokio::time::sleep(Duration::from_millis(250)).await;
            }
            Err(error) => return Err(error),
        }
    }
    let mut last = tokio::time::Instant::now() - FRAME_GAP;
    // The requests whose answers matter after the start: the reload's and the test's.
    let (mut reload_id, mut test_id) = (0u64, 0u64);
    // The reloaded page has loaded: its next picture is the new page.
    let mut probe_id = 0;
    let mut probed = None;
    loop {
        if let Some(id) = context.filter(|_| stage.is_none() && loaded && probed != context) {
            next += 1;
            probe_id = next;
            probed = context;
            let request = json!({"id":next,"sessionId":session,"method":"Runtime.callFunctionOn",
                "params":{"executionContextId":id,"returnByValue":true,"awaitPromise":true,"functionDeclaration":"async function () { await window.streamerz?.ready; return typeof window.__streamerzPreviewTest === 'function'; }"}});
            ws.send(Message::text(request.to_string()))
                .await
                .map_err(|e| format!("the browser went away: {e}"))?;
        }
        tokio::select! {
            _ = &mut stop => break,
            command = input.recv() => {
                let Some(command) = command else { break };
                if command == Command::Fit {
                    let now = WANT.get().edge(page_edge);
                    if stage.is_none() && std::mem::replace(&mut edge, now) != now {
                        for (method, params) in [("Page.stopScreencast", json!({})), ("Page.startScreencast", cast(edge))] {
                            next += 1;
                            let request = json!({"id": next, "method": method, "params": params, "sessionId": session});
                            ws.send(Message::text(request.to_string())).await.map_err(|e| format!("the browser went away: {e}"))?;
                        }
                    }
                    continue;
                }
                let Some((method, params)) = command_request(&command, context) else {
                    if matches!(command, Command::Test(_)) {
                        set_error(crate::i18n::tr("overlays.preview.unavailable").into());
                    }
                    continue;
                };
                next += 1;
                match command {
                    Command::Reload => {
                        reload_id = next;
                        loaded = false;
                    }
                    Command::Test(_) => test_id = next,
                    Command::Input(_) | Command::Media(_) | Command::Fit => {}
                }
                let request = json!({"id": next, "method": method, "params": params, "sessionId": session});
                ws.send(Message::text(request.to_string())).await.map_err(|e| format!("the browser went away: {e}"))?;
            }
            message = ws.next() => {
                let Some(Ok(message)) = message else { return Err("the browser went away".into()) };
                let Message::Text(text) = message else { continue };
                let message: Value = serde_json::from_str(&text).unwrap_or_default();
                if let Some(change) = context_change(&message, &frame_id, context) {
                    context = change;
                    probed=None;
                    probe_id=0;
                    set_page(|page| page.ready = false);
                    crate::host::preview();
                    continue;
                }
                let id = message["id"].as_u64().unwrap_or(0);
                if id!=0 && id==probe_id{
                    probe_id=0;
                    set_page(|page|page.ready=message["result"]["result"]["value"]==true);
                    crate::host::preview();
                    continue;
                }
                if id != 0 && id == reload_id {
                    reload_id = 0;
                    if stage.is_some() { continue; }
                    if let Some(error) = message["error"]["message"].as_str() {
                        set_page(|page| page.reloading = false);
                        set_error(format!("Page.reload: {error}"));
                    }
                    continue;
                }
                if id != 0 && id == test_id {
                    test_id = 0;
                    if message["result"]["result"]["value"] != true {
                        set_error(crate::i18n::tr("overlays.preview.unavailable").into());
                    }
                    continue;
                }
                if message["method"] == "Page.loadEventFired" {
                    loaded = true;
                    continue;
                }
                if message["method"] != "Page.screencastFrame" {
                    continue;
                }
                // The first picture of the reloaded page ends the reload.
                if stage.is_none() && loaded && PAGE.get().reloading {
                    set_page(|page| page.reloading = false);
                    ERROR.with_borrow_mut(String::clear);
                }
                let params = &message["params"];
                let meta = &params["metadata"];
                let (width, height) = (
                    meta["deviceWidth"].as_f64().map_or(ask.width, |w| w as u32),
                    meta["deviceHeight"].as_f64().map_or(ask.height, |h| h as u32),
                );
                let data = params["data"].as_str().unwrap_or_default();
                if let Some(layer) = &stage {
                    if data.len() > 6_000_000 { break; }
                    if loaded && !data.is_empty() {
                        tokio::select! {
                            _ = &mut stop => break,
                            sent = layer.frames.send(format!("data:image/{format};base64,{data}")) => if sent.is_err() { break; },
                        }
                    }
                } else {
                    keep(format, data, width, height);
                    let _ = tokio::time::timeout(TAKEN, took.notified()).await;
                }
                // The next picture only once this one is acknowledged: at most 20 a second.
                let gap = stage.as_ref().map_or_else(|| WANT.get().gap(), |s| s.gap);
                tokio::time::sleep_until(last + gap).await;
                last = tokio::time::Instant::now();
                next += 1;
                let ack = json!({"id": next, "method": "Page.screencastFrameAck",
                    "params": {"sessionId": params["sessionId"]}, "sessionId": session});
                ws.send(Message::text(ack.to_string())).await.map_err(|e| format!("the browser went away: {e}"))?;
            }
        }
    }
    next += 1;
    if stage.is_some() {
        let _ = ws
            .send(Message::text(
                json!({"id":next,"method":"Target.closeTarget",
            "params":{"targetId":target["targetId"]}})
                .to_string(),
            ))
            .await;
        return Ok(());
    }
    let _ = ws
        .send(Message::text(
            json!({"id": next, "method": "Browser.close"}).to_string(),
        ))
        .await;
    if let Ok(browser) = std::rc::Rc::try_unwrap(browser) {
        browser.close(Duration::from_secs(2)).await;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clicks_wheel_and_keys_become_devtools_input() {
        let (method, params) =
            input_request(&json!({"type": "mouse", "event": "mousePressed", "x": 10, "y": 20})).unwrap();
        assert_eq!(method, "Input.dispatchMouseEvent");
        assert_eq!(params["type"], "mousePressed");
        assert_eq!(params["button"], "left");
        let (_, wheel) = input_request(&json!({"type": "wheel", "x": 1, "y": 2, "deltaY": -120})).unwrap();
        assert_eq!(wheel["type"], "mouseWheel");
        assert_eq!(wheel["deltaY"], -120.0);
        let (method, key) =
            input_request(&json!({"type": "key", "event": "keyDown", "key": "a", "text": "a"})).unwrap();
        assert_eq!(method, "Input.dispatchKeyEvent");
        assert_eq!(key["text"], "a");
        assert!(input_request(&json!({"type": "nothing"})).is_none());
    }

    #[test]
    fn a_reload_skips_the_cache_and_a_test_goes_only_to_the_main_frames_context() {
        let (method, params) = command_request(&Command::Reload, None).unwrap();
        assert_eq!(method, "Page.reload");
        assert_eq!(params["ignoreCache"], true);
        let test = Command::Test(json!({"events": [["Chat.Line", {"text": "hi"}]]}));
        assert!(command_request(&test, None).is_none(), "no context, no test");
        let (method, params) = command_request(&test, Some(7)).unwrap();
        assert_eq!(method, "Runtime.callFunctionOn");
        assert_eq!(params["executionContextId"], 7);
        assert_eq!(params["functionDeclaration"], TEST_FUNCTION, "always the same function");
        assert_eq!(
            params["arguments"][0]["value"]["events"][0][1]["text"], "hi",
            "the test is an argument"
        );
        let click = Command::Input(json!({"type": "mouse", "event": "mousePressed"}));
        assert_eq!(command_request(&click, None).unwrap().0, "Input.dispatchMouseEvent");
    }

    #[test]
    fn the_main_frames_context_is_followed_and_others_are_not() {
        let created = |id: u64, frame: &str, default: bool| {
            json!({"method": "Runtime.executionContextCreated",
                "params": {"context": {"id": id, "auxData": {"isDefault": default, "frameId": frame}}}})
        };
        assert_eq!(context_change(&created(3, "main", true), "main", None), Some(Some(3)));
        assert_eq!(context_change(&created(4, "ad-frame", true), "main", Some(3)), None);
        assert_eq!(
            context_change(&created(5, "main", false), "main", Some(3)),
            None,
            "an extension's world"
        );
        let destroyed =
            |id: u64| json!({"method": "Runtime.executionContextDestroyed", "params": {"executionContextId": id}});
        assert_eq!(context_change(&destroyed(9), "main", Some(3)), None);
        assert_eq!(context_change(&destroyed(3), "main", Some(3)), Some(None));
        let cleared = json!({"method": "Runtime.executionContextsCleared", "params": {}});
        assert_eq!(context_change(&cleared, "main", Some(3)), Some(None));
        assert_eq!(
            context_change(&json!({"method": "Page.loadEventFired"}), "main", Some(3)),
            None
        );
    }

    #[test]
    fn with_no_preview_a_test_fails_and_a_reload_asks_for_a_new_start() {
        stop();
        assert!(!reload(), "nothing to reload: the core starts a preview instead");
        assert!(test(json!({"events": []})).is_err(), "no fallback to the open pages");
        assert_eq!(status()["running"], false);
        let (stop_tx, _stop_rx) = oneshot::channel();
        let (input_tx, mut input_rx) = mpsc::unbounded_channel();
        SESSION.with_borrow_mut(|s| {
            *s = Some(Session {
                key: "k".into(),
                item: "Kit:index.html".into(),
                input: input_tx,
                _stop: stop_tx,
            })
        });
        assert_eq!(item().as_deref(), Some("Kit:index.html"));
        assert!(test(json!({})).is_err(), "the page has no script context yet");
        set_page(|page| page.ready = true);
        test(json!({"events": []})).unwrap();
        assert_eq!(input_rx.try_recv().unwrap(), Command::Test(json!({"events": []})));
        assert!(reload());
        assert!(reload(), "a second reload while one is on its way");
        assert_eq!(input_rx.try_recv().unwrap(), Command::Reload);
        assert!(input_rx.try_recv().is_err(), "the reloads were one");
        assert!(test(json!({})).is_err(), "no test while the page reloads");
        stop();
        assert!(item().is_none());
    }

    #[test]
    fn samples_use_the_attached_page_and_snapshot_refresh_never_reloads() {
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            use crate::core::overlays::{edit_form, preview};
            let engine = crate::engine::tests::engine(json!({"actions":[]}));
            let made = edit_form(
                &engine,
                &json!({"kind":"overlay:new","changes":[{"field":0,"value":"Routing"},{"field":1,"value":false}]}),
                false,
            )
            .unwrap();
            let item = made["saved"].as_str().unwrap();
            let (stop_tx, _stop_rx) = oneshot::channel();
            let (input, mut commands) = mpsc::unbounded_channel();
            SESSION.with_borrow_mut(|s| {
                *s = Some(Session {
                    key: "test".into(),
                    item: item.into(),
                    input,
                    _stop: stop_tx,
                })
            });
            set_page(|page| page.ready = true);
            let ask = |op: &str| preview(&engine, &json!({"op":op,"itemId":item}));
            assert_eq!(ask("test").unwrap()["scope"], "preview");
            let Command::Test(payload) = commands.try_recv().unwrap() else {
                panic!("expected a preview sample")
            };
            let gift = payload["events"]
                .as_array()
                .unwrap()
                .iter()
                .find(|e| e[0] == "TikTok.Gift")
                .unwrap();
            assert!(gift[1]["giftPictureUrl"].is_string());
            assert!(gift[1]["repeatCount"].as_u64().unwrap() > 0);
            let custom = json!({"kind":format!("overlay:test:{item}"),"changes":[]});
            edit_form(&engine, &custom, true).unwrap();
            assert!(commands.try_recv().is_err());
            edit_form(&engine, &custom, false).unwrap();
            assert!(matches!(commands.try_recv(), Ok(Command::Test(_))));
            assert!(preview(&engine, &json!({"op":"test","itemId":item,"scope":"openPages"})).is_err());
            assert!(preview(&engine, &json!({"op":"test","itemId":item,"preset":"unknown"})).is_err());
            assert!(ask("scene").is_err());
            let obs = std::rc::Rc::new(crate::ports::fakes::FakeObs::default());
            obs.connected.set(true);
            obs.answer("GetCurrentProgramScene", json!({"currentProgramSceneName":"Stage"}));
            obs.answer("GetSourceScreenshot", json!({"imageData":"data:image/jpg;base64,AAEC"}));
            engine.set_obs(obs.clone());
            ask("scene").unwrap();
            assert_eq!(ask("scene").unwrap()["pending"], true);
            tokio::task::yield_now().await;
            assert_eq!(obs.requests("GetSourceScreenshot").len(), 1);
            assert_eq!(scene(0)["scene"], "AAEC");
            assert!(commands.try_recv().is_err());
            ask("reload").unwrap();
            assert_eq!(commands.try_recv().unwrap(), Command::Reload);
            assert_eq!(obs.requests("GetSourceScreenshot").len(), 1);
            assert_eq!(scene(0)["scene"], "AAEC");
            preview(&engine, &json!({"op":"live","itemId":item,"on":true,"confirmed":true})).unwrap();
            assert_eq!(ask("status").unwrap()["live"], true);
            ask("stop").unwrap();
            assert!(!crate::core::overlays::live_edit_on("Routing"));
            assert!(scene(0)["scene"].is_null());
            let _ = crate::groups::set_meta(&mut crate::Config::default(), "Routing", crate::groups::Meta::default());
        });
    }

    #[test]
    fn a_failed_still_drops_the_old_one_and_says_why() {
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        set_scene("data:image/jpg;base64,AAEC");
        scene_failed("OBS is gone".into());
        let got = scene(0);
        assert!(got["scene"].is_null());
        assert_eq!(got["sceneError"], "OBS is gone");
        set_scene("data:image/jpg;base64,AAED");
        assert!(scene(0)["sceneError"].is_null());
        forget_scene();
    }

    /// Needs a Chromium browser: run by hand.
    #[test]
    #[ignore]
    fn a_real_page_streams_pictures() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        tokio::task::LocalSet::new().block_on(&runtime, async {
            // A page from a server, as the overlays are (a data: page loads without changing process).
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let port = listener.local_addr().unwrap().port();
            tokio::task::spawn_local(async move {
                use tokio::io::{AsyncReadExt, AsyncWriteExt};
                while let Ok((mut socket, _)) = listener.accept().await {
                    let mut buffer = [0u8; 2048];
                    let _ = socket.read(&mut buffer).await;
                    let body = "<script>window.__streamerzPreviewTest = t => document.body.append(t.text)</script><h1 style='color:white'>hi</h1><script>setInterval(()=>document.body.append('.'),200)</script>";
                    let reply = format!("HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
                    let _ = socket.write_all(reply.as_bytes()).await;
                }
            });
            start("test:index.html", Ask {
                url: std::env::var("PREVIEW_URL").unwrap_or(format!("http://127.0.0.1:{port}/")),
                width: 420,
                height: 160,
                background: String::new(),
            });
            let mut got = Value::Null;
            for _ in 0..100 {
                tokio::time::sleep(Duration::from_millis(100)).await;
                got = frame(0);
                if got["data"].is_string() && ready() {
                    break;
                }
            }
            let error = ERROR.with_borrow(Clone::clone);
            assert!(ready(),"the handler must be ready before testing: {error}");
            test(json!({"text":"preview"})).unwrap();
            assert!(reload());
            for _ in 0..100{
                tokio::time::sleep(Duration::from_millis(100)).await;
                if ready() && frame(got["seq"].as_u64().unwrap())["data"].is_string(){break}
            }
            assert!(ready(),"reload must restore the handler");
            stop();
            assert!(got["data"].is_string(), "no picture: {got} {error}");
            assert_eq!(got["width"], 420);
        });
    }

    #[test]
    fn the_scene_picture_comes_once_per_shot_and_goes_with_the_preview() {
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        set_scene("data:image/jpg;base64,AAEC");
        let got = scene(0);
        let seq = got["sceneSeq"].as_u64().unwrap();
        assert_eq!(got["scene"], "AAEC", "the data without its prefix");
        assert!(scene(seq)["scene"].is_null());
        forget_scene();
        assert!(scene(0)["scene"].is_null(), "no picture kept once the preview stops");
        assert_eq!(
            scene(0)["sceneSeq"],
            seq,
            "its number stays, so the window never takes an old one"
        );
    }

    #[test]
    fn pictures_are_no_larger_or_faster_than_what_is_shown() {
        let want = |edge, away, strain| Want { edge, away, strain };
        assert_eq!(want(0, false, 0).edge(1920), FIRST_EDGE);
        assert_eq!(want(1000, false, 0).edge(1920), 1024);
        assert_eq!(want(4000, false, 0).edge(1920), 1920);
        assert_eq!(want(0, false, 0).edge(420), 420);
        assert!(want(0, true, 0).gap() > want(0, false, 0).gap());
        assert!(want(0, false, 3).gap() > want(0, true, 0).gap());
        // The browser hears of a size only when it is another one.
        let mut input = test_preview("group:sized.html");
        fit(900, false, 0);
        while input.try_recv().is_ok() {}
        fit(910, true, 0);
        assert!(input.try_recv().is_err());
        fit(300, false, 0);
        assert_eq!(input.try_recv(), Ok(Command::Fit));
        WANT.set(Want::default());
        SESSION.with_borrow_mut(|s| *s = None);
    }

    #[test]
    fn a_frame_is_given_only_when_newer() {
        use base64::Engine as _;
        let data = base64::engine::general_purpose::STANDARD.encode([1u8, 2, 3]);
        keep("jpeg", &data, 4, 3);
        let seq = frame(0)["seq"].as_u64().unwrap();
        assert!(seq > 0);
        assert_eq!(frame(seq - 1)["data"], data);
        assert!(frame(seq)["data"].is_null(), "nothing newer than what the window has");
    }
}

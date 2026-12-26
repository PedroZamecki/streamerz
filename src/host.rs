//! Toolkit-independent presentation notifications. No timers, threads or UI objects live here.
//! The frontend registers a sink and decides whether a notification requires a redraw.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

/// How the window's colours are picked.
#[derive(Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Theme {
    System,
    Dark,
    Light,
}

pub fn dark_of(config: &crate::Config) -> bool {
    match config
        .theme
        .unwrap_or(if config.dark { Theme::Dark } else { Theme::Light })
    {
        Theme::Dark => true,
        Theme::Light => false,
        Theme::System => system_is_dark(),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Dev,
    Changed,
    Chat,
    Log,
    Image,
    /// A new picture of the overlay preview.
    Preview,
    /// The assistant's chat moved on (a reply, a tool call, a finished turn).
    Assistant,
    /// The assistant was turned on from a page: its chat opens there.
    Ask,
    Theme,
    Input,
    Toggle,
    /// Show the window if it's hidden (another copy was started).
    Show,
    /// Close the window and open it again (how it is drawn changed).
    Reopen,
    Restart,
    Quit,
}

type Sink = Box<dyn Fn(Event) + Send + Sync>;

struct Events {
    sink: OnceLock<Sink>,
    pending_show: Mutex<bool>,
}

impl Events {
    const fn new() -> Self {
        Self {
            sink: OnceLock::new(),
            pending_show: Mutex::new(false),
        }
    }

    fn subscribe(&self, sink: Sink) {
        let _ = self.sink.set(sink);
        let pending = std::mem::take(&mut *self.pending_show.lock().unwrap());
        if pending {
            self.show();
        }
    }

    fn show(&self) {
        let sink = {
            let mut pending = self.pending_show.lock().unwrap();
            let Some(sink) = self.sink.get() else {
                *pending = true;
                return;
            };
            sink
        };
        sink(Event::Show);
    }
}

static EVENTS: Events = Events::new();

/// Install the frontend's event sink once during startup. A headless core needs no subscriber.
pub fn subscribe(sink: impl Fn(Event) + Send + Sync + 'static) {
    EVENTS.subscribe(Box::new(sink));
}

fn emit(event: Event) {
    if let Some(sink) = EVENTS.sink.get() {
        sink(event);
    }
}

#[cfg(test)]
thread_local! {
    /// How many changes this test thread reported: the sink is process-wide and set only once.
    pub static CHANGES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

pub fn changed() {
    #[cfg(test)]
    CHANGES.set(CHANGES.get() + 1);
    emit(Event::Changed);
}

pub fn chat() {
    emit(Event::Chat);
}

pub fn assistant() {
    emit(Event::Assistant);
}

/// Opens the assistant's chat in the window.
pub fn ask() {
    emit(Event::Ask);
}

pub fn logged() {
    emit(Event::Log);
}

pub static POLLS_DIRTY: AtomicBool = AtomicBool::new(true);

pub fn polls_changed() {
    POLLS_DIRTY.store(true, Ordering::Relaxed);
    changed();
}

use tokio::sync::oneshot;

pub(crate) type Relogin = (&'static str, bool);
pub(crate) static RELOGINS: Mutex<Vec<Relogin>> = Mutex::new(Vec::new());
static RELOGIN_ASKED: Mutex<Vec<Relogin>> = Mutex::new(Vec::new());
/// Get Input is a core interaction. Any presentation adapter or MCP may supply its answer.
pub fn input(title: String, prompt: String, text: String) -> oneshot::Receiver<Option<String>> {
    let receiver = crate::core::prompts::input(title, prompt, text);
    emit(Event::Input);
    receiver
}
pub fn confirm(text: String, no: &'static str, yes: &'static str) -> oneshot::Receiver<bool> {
    let receiver = crate::core::prompts::confirm(text, no, yes);
    emit(Event::Input);
    receiver
}
pub fn prompts_changed() {
    emit(Event::Input);
}

pub fn relogin(platform: &'static str, bot: bool) -> bool {
    let Ok(mut asked) = RELOGIN_ASKED.lock() else {
        return false;
    };
    if asked.contains(&(platform, bot)) {
        return false;
    }
    asked.push((platform, bot));
    if let Ok(mut questions) = RELOGINS.lock() {
        questions.push((platform, bot));
    }
    emit(Event::Input);
    true
}

pub fn relogin_done(platform: &'static str, bot: bool) {
    if let Ok(mut asked) = RELOGIN_ASKED.lock() {
        asked.retain(|entry| *entry != (platform, bot));
    }
}

pub fn ask_youtube_stream(streams: Vec<(String, String)>) -> oneshot::Receiver<Option<String>> {
    let receiver = crate::core::prompts::youtube(streams);
    emit(Event::Input);
    receiver
}

pub fn quit() {
    emit(Event::Quit);
}

pub fn toggle() {
    emit(Event::Toggle);
}
/// Shows the window, leaving it as it is when it's up already.
pub fn show() {
    EVENTS.show();
}
pub fn restart() {
    emit(Event::Restart);
}
/// Opens the window again if it is open, so a change in how it is drawn applies.
pub fn reopen() {
    emit(Event::Reopen);
}

static VIEWERS_VISIBLE: AtomicBool = AtomicBool::new(false);

/// Whether the window is showing the Chat page, which draws each platform's viewer count: the platforms
/// poll it only then (or for a trigger or an overlay).
pub fn viewers_visible() -> bool {
    VIEWERS_VISIBLE.load(Ordering::Relaxed)
}
pub fn set_viewers_visible(visible: bool) {
    VIEWERS_VISIBLE.store(visible, Ordering::Relaxed);
}

static CHAT_VISIBLE: AtomicBool = AtomicBool::new(false);
static WINDOWS_CLOSED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Whether the window is showing the Chat page (a Twitch pin is asked about again only then).
pub fn chat_visible() -> bool {
    CHAT_VISIBLE.load(Ordering::Relaxed)
}
pub fn set_chat_visible(visible: bool) {
    CHAT_VISIBLE.store(visible, Ordering::Relaxed);
}
/// How many windows have closed: the first page of the next one is opened again, even if it's the
/// page the last one showed.
pub fn windows_closed() -> u64 {
    WINDOWS_CLOSED.load(Ordering::Relaxed)
}

/// The pixel density emote and avatar pictures are asked for (the renderer scales them).
pub fn image_scale() -> u8 {
    1
}
pub fn preview() {
    emit(Event::Preview);
}
pub fn images_changed() {
    crate::core::floating::IMAGES.notify_waiters();
    emit(Event::Image);
}

#[derive(Clone, Copy)]
pub enum Message {
    /// Tray click: show or hide the window.
    Toggle,
    /// No tray icon (e.g. no StatusNotifier host on Linux): keep the window up, closing it quits.
    NoTray,
    /// Show the window, in front (another copy was started).
    Show,
    /// New log lines (sent only while the window is up).
    Log,
    /// A Get Input sub-action wants an answer (see `input`).
    Input,
    /// The engine changed the config (an action's state, a global...).
    Changed,
    /// New chat lines (sent only while the window is up).
    Chat,
    /// A picture from the web is on disk now (see `img`).
    Image,
    /// An update is in place: restart into it.
    Restart,
    /// Open the window again, if it is open.
    Reopen,
    /// The tray's Software rendering: turn it the other way.
    SoftwareRender,
    FloatingChat(bool),
    /// The desktop's colour scheme changed.
    Theme,
    /// A dev command for the window (see `dev`).
    Dev,
    /// The tray's Quit: save what the window keeps, then quit.
    Quit,
}

/// A colour as red, green and blue.
pub type Rgb = [u8; 3];

/// A desktop's own palette (an Omarchy theme, a KDE colour scheme): the window paints with it when it
/// follows the system. The optional colours are the ones a theme may name; the window derives the rest.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Palette {
    pub dark: bool,
    pub background: Rgb,
    pub foreground: Rgb,
    /// Recessed surfaces (the sidebar, then lists) and a raised one (buttons, hovers).
    pub sidebar: Option<Rgb>,
    pub table: Option<Rgb>,
    pub raised: Option<Rgb>,
    pub accent: Option<Rgb>,
    pub red: Option<Rgb>,
    pub green: Option<Rgb>,
    pub yellow: Option<Rgb>,
    pub blue: Option<Rgb>,
}

/// What the desktop says about how windows should look.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Look {
    /// Dark or light; `None` when the desktop has no preference (dark, like most panels).
    pub dark: Option<bool>,
    pub accent: Option<Rgb>,
    pub high_contrast: bool,
    pub reduce_motion: bool,
    pub palette: Option<Palette>,
}

static LOOK: Mutex<Look> = Mutex::new(Look {
    dark: None,
    accent: None,
    high_contrast: false,
    reduce_motion: false,
    palette: None,
});

/// Wakes what follows the desktop's look besides the window (the tray's icon; one waiter).
pub static LOOK_CHANGED: tokio::sync::Notify = tokio::sync::Notify::const_new();

/// The desktop's look changed: a window following it changes too.
pub fn set_look(change: impl FnOnce(&mut Look)) {
    let changed = {
        let Ok(mut look) = LOOK.lock() else { return };
        let before = look.clone();
        change(&mut look);
        *look != before
    };
    if changed {
        emit(Event::Theme);
        LOOK_CHANGED.notify_one();
        crate::core::floating::LOOK.notify_waiters();
    }
}

/// The desktop's look now.
pub fn look() -> Look {
    LOOK.lock().map(|look| look.clone()).unwrap_or_default()
}

/// The desktop's colour scheme is `dark` now.
pub fn system_dark(dark: bool) {
    set_look(|look| look.dark = Some(dark));
}

/// The desktop's accent colour changed (or it has none).
#[cfg(windows)]
pub fn system_accent(rgb: Option<(u8, u8, u8)>) {
    set_look(|look| look.accent = rgb.map(|(r, g, b)| [r, g, b]));
}

/// Whether the desktop is dark: its palette's own, else its colour scheme, else dark.
pub fn system_is_dark() -> bool {
    let look = look();
    look.palette.map(|palette| palette.dark).or(look.dark).unwrap_or(true)
}

/// `#rrggbb`.
pub fn hex([r, g, b]: Rgb) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// How the window looks with these settings, for the renderer: dark or light, whether it moves, and (with
/// Desktop colours on) the desktop's accent and its palette when that palette is the one in use.
pub fn appearance(config: &crate::Config) -> serde_json::Value {
    appearance_of(config, &look())
}

fn appearance_of(config: &crate::Config, look: &Look) -> serde_json::Value {
    let dark = dark_of(config);
    let desktop = config.desktop_colors;
    let palette = look.palette.as_ref().filter(|palette| desktop && palette.dark == dark);
    let accent = if desktop {
        palette.and_then(|palette| palette.accent).or(look.accent)
    } else {
        None
    };
    let palette = palette.map(|p| {
        let mut colors = serde_json::json!({"background": hex(p.background), "foreground": hex(p.foreground)});
        for (key, color) in [
            ("sidebar", p.sidebar),
            ("table", p.table),
            ("raised", p.raised),
            ("red", p.red),
            ("green", p.green),
            ("yellow", p.yellow),
            ("blue", p.blue),
        ] {
            if let Some(color) = color {
                colors[key] = hex(color).into();
            }
        }
        colors
    });
    serde_json::json!({
        "dark": dark,
        "animations": config.animations && !look.reduce_motion,
        "contrast": look.high_contrast,
        "accent": accent.map(hex),
        "palette": palette,
    })
}

/// A native shell adapter can send messages without importing the frontend toolkit.
#[derive(Clone)]
pub struct Sender(std::sync::Arc<dyn Fn(Message) + Send + Sync>);
impl Sender {
    pub fn new(send: impl Fn(Message) + Send + Sync + 'static) -> Self {
        Self(std::sync::Arc::new(send))
    }
    pub fn send(&self, message: Message) {
        (self.0)(message);
    }
}

pub(crate) type DevCmd = (String, oneshot::Sender<String>);
pub(crate) static DEV: Mutex<Vec<DevCmd>> = Mutex::new(Vec::new());

/// Forward development instrumentation to the attached frontend adapter.
pub fn dev(command: String) -> Option<oneshot::Receiver<String>> {
    EVENTS.sink.get()?;
    if !ATTACHED.load(Ordering::Relaxed) {
        return None;
    }
    let (tx, rx) = oneshot::channel();
    DEV.lock().ok()?.push((command, tx));
    emit(Event::Dev);
    Some(rx)
}

static ATTACHED: AtomicBool = AtomicBool::new(false);
pub fn set_attached(attached: bool) {
    ATTACHED.store(attached, Ordering::Relaxed);
}
/// Whether a window is open.
pub fn attached() -> bool {
    ATTACHED.load(Ordering::Relaxed)
}

/// The frontend is gone: dev commands still queued for it get no answer, so their callers
/// (a WebSocket connection answers one request at a time) stop waiting instead of hanging.
pub fn detach() {
    set_attached(false);
    set_viewers_visible(false);
    set_chat_visible(false);
    WINDOWS_CLOSED.fetch_add(1, Ordering::Relaxed);
    if let Ok(mut commands) = DEV.lock() {
        commands.clear();
    }
}

#[cfg(test)]
mod detach_tests {
    use super::*;
    #[test]
    fn early_show_is_delivered_once_when_the_sink_is_installed() {
        let events = Events::new();
        events.show();
        events.show();
        let (sent, received) = std::sync::mpsc::channel();
        events.subscribe(Box::new(move |event| sent.send(event).unwrap()));
        assert_eq!(received.try_recv().unwrap(), Event::Show);
        assert!(received.try_recv().is_err());
        events.show();
        assert_eq!(received.try_recv().unwrap(), Event::Show);
    }

    #[test]
    fn a_dev_command_queued_while_the_frontend_ends_is_released() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        subscribe(|_| {});
        set_attached(true);
        let mut reply = dev("windows".into()).expect("attached");
        detach();
        assert!(matches!(reply.try_recv(), Err(oneshot::error::TryRecvError::Closed)));
        assert!(dev("windows".into()).is_none());
    }
}

#[cfg(test)]
mod theme_tests {
    use super::*;
    #[test]
    fn an_explicit_theme_overrides_the_legacy_dark_flag() {
        let mut config = crate::Config {
            dark: true,
            theme: Some(Theme::Light),
            ..Default::default()
        };
        assert!(!dark_of(&config));
        config.dark = false;
        config.theme = Some(Theme::Dark);
        assert!(dark_of(&config));
        config.theme = None;
        assert!(!dark_of(&config));
    }

    fn omarchy(dark: bool) -> Palette {
        Palette {
            dark,
            background: if dark { [0x1e, 0x1e, 0x2e] } else { [0xef, 0xf1, 0xf5] },
            foreground: if dark { [0xcd, 0xd6, 0xf4] } else { [0x4c, 0x4f, 0x69] },
            accent: Some([0x89, 0xb4, 0xfa]),
            red: Some([0xf3, 0x8b, 0xa8]),
            ..Default::default()
        }
    }

    #[test]
    fn the_desktop_palette_and_accent_reach_the_window_only_when_they_fit() {
        let mut config = crate::Config {
            theme: Some(Theme::System),
            ..Default::default()
        };
        let look = Look {
            dark: Some(true),
            accent: Some([0x35, 0x84, 0xe4]),
            palette: Some(omarchy(true)),
            ..Default::default()
        };
        // Following the system: the theme's palette, and its accent over the portal's.
        let value = appearance_of(&config, &look);
        assert_eq!(value["palette"]["background"], "#1e1e2e");
        assert_eq!(value["palette"]["red"], "#f38ba8");
        assert!(
            value["palette"].get("green").is_none(),
            "colours the theme doesn't name are left to derive"
        );
        assert_eq!(value["accent"], "#89b4fa");
        // Forced light over a dark palette: zinc colours, the desktop's accent still.
        config.theme = Some(Theme::Light);
        let value = appearance_of(
            &config,
            &Look {
                palette: Some(omarchy(true)),
                accent: Some([1, 2, 3]),
                ..Default::default()
            },
        );
        assert!(value["palette"].is_null());
        assert_eq!(value["accent"], "#010203");
        // Desktop colours off: Streamerz's own.
        config.desktop_colors = false;
        let value = appearance_of(&config, &look);
        assert!(value["palette"].is_null() && value["accent"].is_null());
    }

    #[test]
    fn the_desktop_asking_for_less_motion_turns_animations_off_and_contrast_on() {
        let config = crate::Config::default();
        let look = Look {
            reduce_motion: true,
            high_contrast: true,
            ..Default::default()
        };
        let value = appearance_of(&config, &look);
        assert_eq!(value["animations"], false);
        assert_eq!(value["contrast"], true);
        assert_eq!(appearance_of(&config, &Look::default())["animations"], true);
    }
}

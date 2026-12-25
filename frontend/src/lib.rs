mod app;
mod assets;
#[cfg(feature = "test-support")]
mod capture;
mod controls;
#[cfg(feature = "test-support")]
mod dev;
mod diag;
pub mod error;
mod i18n;
mod sidebar;
mod theme;

// Presentation process. It exchanges data with the core through inherited pipes only.

use gpui_kit::*;
use serde_json::json;
use serde_json::Value;
use std::io::{BufRead, Write};
use std::sync::{Arc, Mutex};

use app::Frontend;
pub use error::{ActiveError, ErrorAction, StreamerzError};

gpui_kit::actions!(
    streamerz,
    [
        CoreUndo,
        CoreRedo,
        CoreSave,
        OpenPalette,
        ToggleAssistant,
        OpenAiSettings
    ]
);

/// Opens a page at something of it (`page` or its `domain`, the `view` to read it with, a table's `row`):
/// what the assistant changed, or a link in its answer.
#[derive(Clone, Debug, PartialEq, gpui_kit::Action)]
#[action(namespace = streamerz, no_json)]
pub struct OpenPage(pub Value);

/// A picture the app is built with, by the path the window loads it from: a platform's logo
/// (`brands/twitch.svg`), a badge (`badges/kick-vip.svg`) or a Lucide icon (`icons/heart.svg`).
/// Overlay pages are served the same ones, so they are in the program once.
pub fn asset(path: &str) -> Option<std::borrow::Cow<'static, [u8]>> {
    assets::Assets.load(path).ok().flatten()
}

fn send(value: Value) {
    #[cfg(test)]
    SENT.with_borrow_mut(|sent| sent.push(value.clone()));
    let mut output = std::io::stdout().lock();
    if serde_json::to_writer(&mut output, &value).is_ok() {
        let _ = output.write_all(b"\n");
        let _ = output.flush();
    }
}

#[cfg(test)]
thread_local! {
    /// What the window sent to the core, for tests to read.
    pub(crate) static SENT: std::cell::RefCell<Vec<Value>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Enter only in the renderer child. Stdout is reserved for the private core protocol.
/// What the window reads its texts with: the core's translation tables, in the same program file.
pub struct Texts {
    /// Picks the language by its code (the handshake's `locale`).
    pub choose: fn(&str),
    pub lookup: i18n::Lookup,
}

pub fn run(texts: Texts) -> Result<(), Box<StreamerzError>> {
    diag::init();
    let mut input = std::io::BufReader::new(std::io::stdin());
    let mut line = String::new();
    input.read_line(&mut line).map_err(|error| {
        Box::new(StreamerzError::unexpected(format!(
            "Core handshake read failed: {error}"
        )))
    })?;
    let ready: Value = serde_json::from_str(&line)
        .map_err(|error| Box::new(StreamerzError::validation(format!("Invalid core handshake: {error}"))))?;
    if ready["event"] != "core.ready" || ready["protocol"] != 1 {
        return Err(Box::new(StreamerzError::unexpected("incompatible core protocol")));
    }
    // Software rendering is chosen before GPUI starts: the graphics libraries read these as they load.
    for (key, value) in ready["software"]["env"].as_object().into_iter().flatten() {
        if let Some(value) = value.as_str() {
            std::env::set_var(key, value);
        }
    }
    diag::forward_gpui_log();
    (texts.choose)(ready["locale"].as_str().unwrap_or_default());
    i18n::init(texts.lookup).map_err(|error| Box::new(StreamerzError::from(error)))?;
    diag::mark_ready(
        ready["logDir"].as_str(),
        ready["version"].as_str(),
        ready["debugLog"].as_bool().unwrap_or(false),
    );
    let recovered_crash = ready["recoveredCrash"]
        .is_object()
        .then(|| ready["recoveredCrash"].clone());
    let active_errors = ActiveError::list_from_value(&ready["activeErrors"]);
    let startup_error: Arc<Mutex<Option<StreamerzError>>> = Arc::new(Mutex::new(None));
    let startup_error_out = startup_error.clone();
    let input = Arc::new(Mutex::new(input));
    application().with_assets(assets::Assets).run(move |cx| {
        cx.set_app_identity("streamerz", "Streamerz");
        gpui_kit::init(cx);
        cx.bind_keys([
            KeyBinding::new("ctrl-s", CoreSave, None),
            KeyBinding::new("ctrl-z", CoreUndo, None),
            KeyBinding::new("ctrl-y", CoreRedo, None),
            KeyBinding::new("ctrl-shift-z", CoreRedo, None),
            KeyBinding::new("ctrl-k", OpenPalette, None),
            KeyBinding::new("ctrl-shift-a", ToggleAssistant, None),
            KeyBinding::new("ctrl-j", ToggleAssistant, None),
            #[cfg(target_os = "macos")]
            KeyBinding::new("cmd-k", OpenPalette, None),
            #[cfg(target_os = "macos")]
            KeyBinding::new("cmd-z", CoreUndo, None),
            #[cfg(target_os = "macos")]
            KeyBinding::new("cmd-shift-z", CoreRedo, None),
            #[cfg(not(target_os = "macos"))]
            KeyBinding::new("ctrl-shift-z", gpui_kit::base::input::Redo, Some("Input")),
        ]);
        // One static sans in two weights: the system font may be a variable font that GPUI cannot make bold.
        let _ = cx.text_system().add_fonts(vec![
            std::borrow::Cow::Borrowed(include_bytes!("../../assets/fonts/StreamerzSans-Regular.ttf").as_slice()),
            std::borrow::Cow::Borrowed(include_bytes!("../../assets/fonts/StreamerzSans-Bold.ttf").as_slice()),
        ]);
        theme::follow(&ready["appearance"], cx);
        let win_cfg = &ready["window"];
        let w = win_cfg["w"]
            .as_f64()
            .map(|v| v as f32)
            .filter(|&v| v >= 400.0)
            .unwrap_or(1100.0);
        let h = win_cfg["h"]
            .as_f64()
            .map(|v| v as f32)
            .filter(|&v| v >= 300.0)
            .unwrap_or(800.0);
        let x = win_cfg["x"].as_f64().map(|v| v as f32);
        let y = win_cfg["y"].as_f64().map(|v| v as f32);
        let maximized = win_cfg["maximized"].as_bool().unwrap_or(false);
        let initial_tab = win_cfg["tab"]
            .as_str()
            .filter(|t| !t.is_empty())
            .unwrap_or("Chat")
            .to_owned();

        let screens: Vec<Bounds<Pixels>> = cx.displays().iter().map(|d| d.visible_bounds()).collect();
        let primary = cx.primary_display().map(|d| d.visible_bounds());
        let saved = x.zip(y).map(|(x, y)| point(px(x), px(y)));
        let bounds = fit(saved, size(px(w), px(h)), &screens, primary);

        let window_bounds = if maximized {
            WindowBounds::Maximized(bounds)
        } else {
            WindowBounds::Windowed(bounds)
        };

        let open_result = gpui_kit::open_window(
            WindowOptions {
                app_id: Some("streamerz".into()),
                window_bounds: Some(window_bounds),
                titlebar: Some(TitlebarOptions {
                    title: Some(ready["title"].as_str().unwrap_or("Streamerz").to_owned().into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            cx,
            |window, cx| {
                let initial_tab_clone = initial_tab.clone();
                let recovered = recovered_crash.clone();
                let initial_errors = active_errors.clone();
                let frontend = cx.new(|cx| {
                    cx.observe_window_bounds(window, move |this: &mut Frontend, window, cx| {
                        this.window_bounds_changed(window, cx);
                    })
                    .detach();
                    cx.observe_window_activation(window, |this: &mut Frontend, window, _| this.in_use(window))
                        .detach();
                    Frontend::new(
                        ready["navigation"].clone(),
                        ready["title"].as_str().unwrap_or("Streamerz").to_owned(),
                        initial_tab_clone,
                        recovered,
                        initial_errors,
                    )
                });
                window.on_window_should_close(cx, move |window, _| {
                    if let Some(state) = app::window_state(window.window_bounds()) {
                        send(state);
                    }
                    true
                });
                frontend
            },
        );
        let (window_handle, view) = match open_result {
            Ok(opened) => opened,
            Err(error) => {
                let message = i18n::trf("crash.ui_open_window_failed", &[("error", &error.to_string())]);
                let structured = StreamerzError::unexpected(message);
                diag::log_error(structured.to_string());
                if let Ok(mut slot) = startup_error_out.lock() {
                    *slot = Some(structured);
                }
                // Once the event loop runs: Linux's loop forgets a quit asked for before it starts, and the
                // process would stay with no window, so the core never tries software rendering.
                cx.spawn(async |cx| cx.update(|cx| cx.quit())).detach();
                return;
            }
        };
        report_renderer(window_handle, cx);
        diag::fact("UI page", &initial_tab);
        diag::step(format!("opened window on page {initial_tab}"));
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        let assistant = ready["assistant"] == true;
        view.update(cx, |view, cx| {
            view.set_assistant(assistant, cx);
            view.assistant_status(&ready["assistantStatus"], cx);
            view.request_read();
            view.request_status();
        });
        send(json!({"request":"StreamerzPrompts", "id":"prompts"}));
        let executor = cx.background_executor().clone();
        cx.spawn(async move |cx| loop {
            let input = input.clone();
            let result = executor
                .spawn(async move {
                    let mut input = input.lock().map_err(|_| "frontend input lock failed".to_owned())?;
                    read_message(&mut *input)
                })
                .await;
            match result {
                // A line the window can't read is skipped: one bad message must not close it.
                Ok(Incoming::Skip(reason)) => {
                    if !reason.is_empty() {
                        diag::log_warn(reason);
                    }
                }
                Ok(Incoming::Message(value)) => {
                    // The GPU stopped drawing and the window went on in software: say what draws it now.
                    if diag::RENDERER_CHANGED.swap(false, std::sync::atomic::Ordering::Relaxed) {
                        cx.update(|cx| report_renderer(window_handle, cx));
                    }
                    if value["event"] == "frontend.dev" {
                        #[cfg(feature = "test-support")]
                        dev::dispatch(&value, window_handle, &view, cx);
                        #[cfg(not(feature = "test-support"))]
                        send(json!({"request": "FrontendDevResult", "commandId": value["commandId"], "result": "frontend instrumentation requires dev-ui"}));
                    } else if value["event"] == "core.changed" {
                        if let Some(debug) = value["debugLog"].as_bool() {
                            diag::set_debug(debug);
                        }
                        if value["appearance"].is_object() {
                            cx.update(|cx| theme::follow(&value["appearance"], cx));
                        }
                        if value["topics"].as_array().is_some_and(|topics| topics.iter().any(|topic| topic == "prompts")) {
                            send(json!({"request":"StreamerzPrompts", "id":"prompts"}));
                        }
                        // The user asked for the window (a start, the tray, a second start): in front of the others.
                        if value["topics"].as_array().is_some_and(|topics| topics.iter().any(|topic| topic == "raise")) {
                            let _ = window_handle.update(cx, |_, window, _| window.activate_window());
                        }
                        if value["assistant"].is_boolean() || value["assistantStatus"].is_object() {
                            view.update(cx, |view, cx| {
                                if let Some(on) = value["assistant"].as_bool() {
                                    view.set_assistant(on, cx);
                                }
                                view.assistant_status(&value["assistantStatus"], cx);
                            });
                        }
                        if value["topics"].as_array().is_some_and(|topics| topics.iter().any(|topic| topic == "assistant")) {
                            view.update(cx, |view, cx| view.assistant_changed(cx));
                        }
                        // Turned on from a page: its chat opens there.
                        if value["topics"].as_array().is_some_and(|topics| topics.iter().any(|topic| topic == "ask")) {
                            let _ = window_handle.update(cx, |_, window, cx| {
                                view.update(cx, |view, cx| view.ask_with_context(window, cx))
                            });
                        }
                        if value["navigation"].is_array() {
                            let navigation = value["navigation"].clone();
                            let _ = window_handle.update(cx, |_, window, cx| {
                                view.update(cx, |view, cx| view.set_navigation(navigation, window, cx))
                            });
                        }
                        view.update(cx, |view, cx| {
                            let topics = value["topics"].as_array();
                            if status_may_change(topics.map(Vec::as_slice)) {
                                view.status_changed(cx);
                            }
                            view.images_for_forms(topics, cx);
                            if topics.is_some_and(|topics| topics.iter().any(|topic| topic == "preview")) {
                                view.preview_changed(cx);
                            }
                            if view.chat_changed(topics, cx) {
                                return;
                            }
                            let relevant = topics.is_none_or(|topics| topics.iter().any(|topic| topic == "config" || (topic == "chat" && view.selected == "Chat") || (topic == "log" && view.selected == "Log") || (topic == "images" && view.selected == "Accounts") || (topic == "theme" && view.selected == "Settings")));
                            if relevant { view.page_changed(cx); }
                        });
                    } else {
                        if value["status"] == "error" && value["id"].as_str().is_some_and(|id| id.starts_with("page:")) {
                            let detail = StreamerzError::from_response(&value)
                                .map(|err| err.summary_line())
                                .unwrap_or_else(|| value["error"].as_str().unwrap_or_default().to_owned());
                            diag::log_warn(format!(
                                "Page error ({}): {}",
                                value["id"].as_str().unwrap_or_default(),
                                detail
                            ));
                        }
                        let _ = window_handle.update(cx, |_, window, cx| {
                            view.update(cx, |view, cx| view.apply(value, window, cx))
                        });
                    }
                }
                Ok(Incoming::End) => {
                    cx.update(|cx| cx.quit());
                    break;
                }
                Err(error) => {
                    let structured = StreamerzError::from_message(&format!("Core pipe error: {error}"));
                    diag::log_error(structured.to_string());
                    if let Ok(mut slot) = startup_error_out.lock() {
                        *slot = Some(structured);
                    }
                    cx.update(|cx| cx.quit());
                    break;
                }
            }
        })
        .detach();
    });
    if let Some(error) = startup_error.lock().ok().and_then(|mut s| s.take()) {
        return Err(Box::new(error));
    }
    Ok(())
}

/// Chat lines, preview frames and other presentation updates do not change the connection summary:
/// a connection going up or down reports a config change.
fn status_may_change(topics: Option<&[Value]>) -> bool {
    topics.is_none_or(|topics| {
        topics.iter().any(|topic| {
            // Some transports report their state changes through the unified log.
            !matches!(
                topic.as_str(),
                Some("chat" | "preview" | "images" | "prompts" | "theme" | "raise")
            )
        })
    })
}

/// What the next line from the core is.
#[derive(Debug, PartialEq)]
enum Incoming {
    Message(Value),
    /// A line that is not a message (empty, not JSON, not UTF-8), with why, to log.
    Skip(String),
    /// The core closed the pipe.
    End,
}

/// Reads one line of the core protocol. Only a failing pipe is an error.
fn read_message(input: &mut impl BufRead) -> Result<Incoming, String> {
    let mut line = String::new();
    match input.read_line(&mut line) {
        Ok(0) => Ok(Incoming::End),
        Ok(_) if line.trim().is_empty() => Ok(Incoming::Skip(String::new())),
        Ok(_) => Ok(serde_json::from_str::<Value>(&line).map_or_else(
            |error| Incoming::Skip(format!("Skipped an unreadable core message: {error}")),
            Incoming::Message,
        )),
        // The line was read to its end, so the next one starts clean.
        Err(error) if error.kind() == std::io::ErrorKind::InvalidData => Ok(Incoming::Skip(format!(
            "Skipped a core message that is not UTF-8: {error}"
        ))),
        Err(error) => Err(error.to_string()),
    }
}

/// Tells the core what draws the window (a GPU, or software rendering).
fn report_renderer(window: AnyWindowHandle, cx: &mut App) {
    if let Ok(Some(gpu)) = window.update(cx, |_, window, _| window.gpu_specs()) {
        send(json!({"request": "FrontendRenderer", "device": gpu.device_name, "software": gpu.is_software_emulated}));
    }
}

/// Room around the window for what the system draws: Windows' title bar and borders sit outside the
/// size asked for.
const FRAME: f32 = 48.;

/// Where the window opens: where it was, if that is still on a screen, else centred on the primary
/// one; never larger than the screen's free area (without the taskbar) with room for the frame.
fn fit(
    saved: Option<Point<Pixels>>,
    wanted: Size<Pixels>,
    screens: &[Bounds<Pixels>],
    primary: Option<Bounds<Pixels>>,
) -> Bounds<Pixels> {
    let on = |screen: &Bounds<Pixels>, at: Point<Pixels>| {
        let centre = point(at.x + wanted.width / 2., at.y + wanted.height / 2.);
        screen.contains(&centre)
    };
    let screen = saved
        .and_then(|at| screens.iter().find(|s| on(s, at)).copied())
        .or(primary)
        .or_else(|| screens.first().copied());
    let Some(screen) = screen else {
        return Bounds::new(saved.unwrap_or_default(), wanted);
    };
    let room = size(
        (screen.size.width - px(FRAME / 3.)).max(px(400.)),
        (screen.size.height - px(FRAME)).max(px(300.)),
    );
    let size = size(wanted.width.min(room.width), wanted.height.min(room.height));
    let top = screen.origin.y + px(FRAME * 2. / 3.);
    let origin = match saved.filter(|at| on(&screen, *at)) {
        Some(at) => point(
            at.x.max(screen.origin.x).min(screen.right() - size.width),
            at.y.max(top).min(screen.bottom() - size.height),
        ),
        None => point(
            screen.center().x - size.width / 2.,
            (screen.center().y - size.height / 2.).max(top),
        ),
    };
    Bounds::new(origin, size)
}

#[cfg(test)]
mod read_tests {
    use super::{read_message, Incoming};
    use serde_json::json;

    #[test]
    fn presentation_updates_skip_connection_status_round_trips() {
        use super::status_may_change;
        assert!(!status_may_change(Some(&[json!("preview"), json!("images")])));
        assert!(!status_may_change(Some(&[json!("prompts"), json!("theme")])));
        assert!(!status_may_change(Some(&[json!("chat"), json!("raise")])));
        assert!(status_may_change(Some(&[json!("preview"), json!("config")])));
        assert!(status_may_change(Some(&[json!("log")])));
        assert!(status_may_change(None));
    }

    #[test]
    fn a_bad_line_from_the_core_is_skipped_and_the_next_one_read() {
        let mut input = std::io::Cursor::new(b"{\"id\":1}\nnot json\n\n\xff\xfe\n{\"id\":2}\n".to_vec());
        assert_eq!(read_message(&mut input), Ok(Incoming::Message(json!({"id": 1}))));
        assert!(matches!(read_message(&mut input), Ok(Incoming::Skip(reason)) if reason.contains("unreadable")));
        assert_eq!(read_message(&mut input), Ok(Incoming::Skip(String::new())));
        assert!(matches!(read_message(&mut input), Ok(Incoming::Skip(reason)) if reason.contains("UTF-8")));
        assert_eq!(read_message(&mut input), Ok(Incoming::Message(json!({"id": 2}))));
        assert_eq!(read_message(&mut input), Ok(Incoming::End));
    }

    #[test]
    fn a_last_line_without_a_newline_still_counts() {
        let mut input = std::io::Cursor::new(b"{\"event\":\"core.changed\"}".to_vec());
        assert_eq!(
            read_message(&mut input),
            Ok(Incoming::Message(json!({"event": "core.changed"})))
        );
        assert_eq!(read_message(&mut input), Ok(Incoming::End));
    }
}

#[cfg(test)]
mod fit_tests {
    use super::{fit, FRAME};
    use gpui_kit::{point, px, size, Bounds, Pixels};

    /// 1920x1080 at 125% with a 60 px taskbar: 1536x816 logical, where the default 1100x800 window once
    /// opened with its title bar above the screen.
    fn screen() -> Bounds<Pixels> {
        Bounds::new(point(px(0.), px(0.)), size(px(1536.), px(816.)))
    }

    #[test]
    fn the_window_and_its_frame_fit_the_free_area() {
        let b = fit(None, size(px(1100.), px(800.)), &[screen()], Some(screen()));
        assert!(b.origin.y >= px(FRAME * 2. / 3.), "{b:?}");
        assert!(b.bottom() <= screen().bottom(), "{b:?}");
        assert!(b.origin.x >= px(0.) && b.right() <= screen().right(), "{b:?}");
    }

    #[test]
    fn a_saved_place_on_a_screen_gone_comes_back_to_one() {
        let b = fit(
            Some(point(px(3000.), px(-200.))),
            size(px(1100.), px(700.)),
            &[screen()],
            Some(screen()),
        );
        assert!(screen().contains(&b.center()), "{b:?}");
        // On a screen, it stays where it was.
        let kept = fit(
            Some(point(px(100.), px(80.))),
            size(px(800.), px(600.)),
            &[screen()],
            Some(screen()),
        );
        assert_eq!(kept.origin, point(px(100.), px(80.)));
    }
}

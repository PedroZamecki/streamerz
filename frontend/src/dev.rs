//! Development instrumentation reads the actual GPUI frame and captures the renderer's own window.

use crate::Frontend;
use gpui_kit::component::WindowExt;
use gpui_kit::test::TestWindowExt;
use gpui_kit::*;
use serde_json::json;

pub fn dispatch(message: &serde_json::Value, handle: AnyWindowHandle, view: &Entity<Frontend>, cx: &mut AsyncApp) {
    let command = message["command"].as_str().unwrap_or_default().to_owned();
    let id = message["commandId"].clone();
    let view = view.clone();
    // How many times the window was drawn. Asking draws nothing, or no page would ever be at rest.
    if command == "frames" {
        let drawn = crate::app::DRAWN.load(std::sync::atomic::Ordering::Relaxed);
        crate::send(json!({"request": "FrontendDevResult", "commandId": id, "result": drawn.to_string()}));
        return;
    }
    let failed_id = id.clone();
    // A picture of the window is drawn without OBS's pictures (the overlay preview's still, the Stream
    // Studio's live preview): what OBS shows (a camera, a desktop) never ends up in a file an assistant
    // reads.
    let shot = command.split_whitespace().next() == Some("shot");
    let hide = move |on: bool| {
        if shot {
            crate::controls::overlay::WINDOW_SHOT.store(on, std::sync::atomic::Ordering::Relaxed);
        }
    };
    hide(true);
    if let Err(error) = handle.update(cx, move |_, window, _| {
        window.refresh();
        // Let the normal platform loop draw and present. Calling draw here would consume the dirty
        // state without presenting it, leaving native captures one page behind the semantic tree.
        window.on_next_frame(move |window, _| {
            window.on_next_frame(move |window, cx| {
                let result = run(&command, &view, window, cx);
                hide(false);
                if shot {
                    window.refresh();
                }
                crate::send(json!({"request": "FrontendDevResult", "commandId": id, "result": result}));
            })
        });
    }) {
        hide(false);
        crate::send(json!({"request": "FrontendDevResult", "commandId": failed_id, "result": error.to_string()}));
    }
}

fn run(command: &str, view: &Entity<Frontend>, window: &mut Window, cx: &mut App) -> String {
    let (name, argument) = command.split_once(' ').unwrap_or((command, ""));
    match name {
        "floating-proof" if std::env::var_os("STREAMERZ_FLOAT_COMPARE").is_some() => {
            crate::floating::proof::compare(cx)
        }
        "floating-only" if std::env::var_os("STREAMERZ_FLOAT_COMPARE").is_some() && cx.windows().len() == 2 => {
            window.remove_window();
            "ok".into()
        }
        "page" => {
            let known = view
                .read(cx)
                .navigation
                .as_array()
                .into_iter()
                .flatten()
                .any(|section| {
                    section["pages"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .any(|page| page["id"] == argument)
                });
            if !known {
                return "page not found".into();
            }
            view.update(cx, |view, cx| view.select(argument, window, cx));
            "ok".into()
        }
        "resize" => {
            let mut parts = argument.split_whitespace().map(str::parse::<f32>);
            match (parts.next(), parts.next()) {
                (Some(Ok(width)), Some(Ok(height))) => {
                    window.resize(size(px(width), px(height)));
                    "ok".into()
                }
                _ => "usage: resize WIDTH HEIGHT".into(),
            }
        }
        "form" => {
            if view.read(cx).inspect_form(argument) {
                "ok".into()
            } else {
                "open a sections page first".into()
            }
        }
        "process" => std::process::id().to_string(),
        // The colours the window paints with now, as `#rrggbb`, and whether it moves.
        "theme" => {
            use gpui_kit::component::ActiveTheme;
            let hex = |colour: Hsla| {
                let c: Rgba = colour.into();
                let byte = |v: f32| (v.clamp(0., 1.) * 255.).round() as u8;
                format!("#{:02x}{:02x}{:02x}", byte(c.r), byte(c.g), byte(c.b))
            };
            let theme = cx.theme();
            json!({
                "dark": theme.is_dark(),
                "reduceMotion": cx.reduce_motion(),
                "background": hex(theme.background),
                "foreground": hex(theme.foreground),
                "sidebar": hex(theme.sidebar),
                "border": hex(theme.border),
                "primary": hex(theme.primary),
                "primaryForeground": hex(theme.primary_foreground),
                "buttonPrimary": hex(theme.button_primary),
                "popover": hex(theme.popover),
                "quiet": hex(crate::theme::quiet(cx)),
                "link": hex(crate::theme::link_color(cx)),
                "up": hex(crate::theme::health("up", cx)),
                "down": hex(crate::theme::health("down", cx)),
            })
            .to_string()
        }
        "currentpage" => view.read(cx).selected.clone(),
        // The page's data as the window last read it (stale data shows here before it shows on screen).
        "pagedata" => view.read(cx).data.to_string(),
        "pageready" => view.read(cx).page_ready().to_string(),
        "visiblelists" => view
            .read(cx)
            .visible_lists(cx)
            .iter()
            .map(|list| list.read(cx).kind().to_string())
            .collect::<Vec<_>>()
            .join(","),
        "renderer" => format!("{:?}", window.gpu_specs()),
        // A mouse button going down or up at window coordinates, through the window's input like a
        // real one (a test can hold it, as a person does between pressing and letting go).
        "press" | "release" => {
            let mut xy = argument.split_whitespace().filter_map(|v| v.parse::<f32>().ok());
            let (Some(x), Some(y)) = (xy.next(), xy.next()) else {
                return "usage: press X Y".into();
            };
            // The same screen coordinates `find` gives: inside the window from its corner.
            let origin = window.bounds().origin;
            let position = point(px(x) - origin.x, px(y) - origin.y);
            window.dispatch_event(
                PlatformInput::MouseMove(MouseMoveEvent {
                    position,
                    pressed_button: (name == "release").then_some(MouseButton::Left),
                    modifiers: Modifiers::default(),
                }),
                cx,
            );
            let event = if name == "press" {
                PlatformInput::MouseDown(MouseDownEvent {
                    button: MouseButton::Left,
                    position,
                    modifiers: Modifiers::default(),
                    click_count: 1,
                    first_mouse: false,
                })
            } else {
                PlatformInput::MouseUp(MouseUpEvent {
                    button: MouseButton::Left,
                    position,
                    modifiers: Modifiers::default(),
                    click_count: 1,
                })
            };
            window.dispatch_event(event, cx);
            "ok".into()
        }
        // A whole click: 1 is the left button, 3 the right one, 4 and 5 the wheel up and down.
        "click" => {
            let mut parts = argument.split_whitespace().filter_map(|v| v.parse::<f32>().ok());
            let (Some(x), Some(y)) = (parts.next(), parts.next()) else {
                return "usage: click X Y [BUTTON [COUNT]]".into();
            };
            let (button, count) = (
                parts.next().unwrap_or(1.) as usize,
                parts.next().unwrap_or(1.).clamp(1., 100.) as usize,
            );
            let origin = window.bounds().origin;
            let position = point(px(x) - origin.x, px(y) - origin.y);
            let modifiers = Modifiers::default();
            window.dispatch_event(
                PlatformInput::MouseMove(MouseMoveEvent {
                    position,
                    pressed_button: None,
                    modifiers,
                }),
                cx,
            );
            for click_count in 1..=count {
                if button > 3 {
                    let delta = ScrollDelta::Lines(point(0., if button == 4 { 3. } else { -3. }));
                    let turn = ScrollEvent {
                        position,
                        delta,
                        ..Default::default()
                    };
                    window.dispatch_event(PlatformInput::Scroll(turn), cx);
                    continue;
                }
                let button = [MouseButton::Left, MouseButton::Middle, MouseButton::Right][button.max(1) - 1];
                let down = MouseDownEvent {
                    button,
                    position,
                    modifiers,
                    click_count,
                    first_mouse: false,
                };
                window.dispatch_event(PlatformInput::MouseDown(down), cx);
                let up = MouseUpEvent {
                    button,
                    position,
                    modifiers,
                    click_count,
                };
                window.dispatch_event(PlatformInput::MouseUp(up), cx);
            }
            "ok".into()
        }
        // A key as GPUI writes it: enter, escape, f2, ctrl-a.
        "key" => {
            let Ok(key) = Keystroke::parse_with_os(argument.trim(), cx.platform_info().os) else {
                return "no such key".into();
            };
            window.dispatch_keystroke(key, cx);
            "ok".into()
        }
        // Words into the field that has the focus, a letter at a time.
        "type" => {
            for letter in argument.chars() {
                let key = Keystroke {
                    modifiers: Modifiers::default(),
                    key: letter.to_lowercase().to_string(),
                    key_char: Some(letter.to_string()),
                };
                window.dispatch_keystroke(key, cx);
            }
            "ok".into()
        }
        // The wheel over a place, by this many points: 300 goes down a page.
        "wheel" => {
            let mut parts = argument.split_whitespace().filter_map(|v| v.parse::<f32>().ok());
            let (Some(x), Some(y), Some(down)) = (parts.next(), parts.next(), parts.next()) else {
                return "usage: wheel X Y DOWN".into();
            };
            let origin = window.bounds().origin;
            window.dispatch_event(
                PlatformInput::Scroll(ScrollEvent {
                    position: point(px(x) - origin.x, px(y) - origin.y),
                    delta: ScrollDelta::Pixels(point(px(0.), px(-down))),
                    ..Default::default()
                }),
                cx,
            );
            "ok".into()
        }
        // The picture cache: how many decoded pictures it holds and their bytes.
        "pictures" => {
            let cache = crate::controls::picture::cache(cx);
            let cache = cache.read(cx);
            json!({"count": cache.len(), "bytes": cache.bytes()}).to_string()
        }
        "shot" if view.read(cx).camera_on(cx) => "Stop the camera preview first".into(),
        "shot" => {
            let path = argument.trim();
            match window.render_to_image() {
                Ok(image) => image
                    .save(path)
                    .map_or_else(|error| error.to_string(), |()| format!("saved {path}")),
                Err(error) if error.to_string().contains("render_to_image not implemented") => {
                    crate::capture::save(window, path).map_or_else(|error| error, |()| format!("saved {path}"))
                }
                Err(error) => error.to_string(),
            }
        }
        "windows" => {
            let bounds = window.bounds();
            format!(
                "0: 'Streamerz' at {},{} {}x{} shown",
                f32::from(bounds.origin.x),
                f32::from(bounds.origin.y),
                f32::from(bounds.size.width),
                f32::from(bounds.size.height)
            )
        }
        "tree" | "find" | "bounds" => {
            let origin = window.bounds().origin;
            let snapshots = gpui_kit::base::test_support::snapshots(window);
            let dialog_open = window.has_active_dialog(cx);
            let modal = snapshots
                .iter()
                .filter(|entry| {
                    entry.visible()
                        && (entry.role() == Some(Role::Menu)
                            || dialog_open && matches!(entry.role(), Some(Role::Dialog | Role::AlertDialog)))
                })
                .max_by_key(|entry| (usize::from(entry.role() == Some(Role::Menu)), entry.path().len()))
                .map(|entry| entry.bounds());
            let modal = modal.or_else(|| {
                dialog_open
                    .then(|| {
                        ["delete-confirmation", "prompt-form", "editor-form"]
                            .into_iter()
                            .find_map(|id| {
                                snapshots
                                    .iter()
                                    .find(|entry| entry.visible() && entry.path().last() == Some(&ElementId::from(id)))
                                    .map(|entry| entry.bounds())
                            })
                    })
                    .flatten()
            });
            let mut snapshots = snapshots
                .into_iter()
                .filter(|entry| modal.is_none_or(|bounds| bounds.contains(&entry.bounds().center())))
                .collect::<Vec<_>>();
            snapshots.sort_by_key(|entry| {
                let priority = match entry.role() {
                    Some(Role::TextInput | Role::MultilineTextInput | Role::ComboBox) => 0,
                    Some(Role::Button | Role::Switch | Role::CheckBox) => 1,
                    _ => 2,
                };
                (priority, entry.bounds().origin.y, entry.bounds().origin.x)
            });
            if name == "bounds" {
                let entries: Vec<_> = snapshots.iter().filter(|entry| entry.visible() && entry.label().is_some_and(|label| label.to_lowercase().contains(&argument.to_lowercase()))).map(|entry| {
                        let bounds = entry.bounds();
                        json!({"label": entry.label(), "enabled": entry.disabled() != Some(true), "role": format!("{:?}", entry.role()), "path": format!("{:?}", entry.path()), "x": f32::from(bounds.origin.x + origin.x), "y": f32::from(bounds.origin.y + origin.y), "w": f32::from(bounds.size.width), "h": f32::from(bounds.size.height)})
                    }).collect();
                return json!(entries).to_string();
            }
            snapshots
                .iter()
                .filter(|entry| entry.visible())
                .filter_map(|entry| {
                    let label = entry.label()?;
                    let bounds = entry.bounds();
                    if name == "find" {
                        if !label.to_lowercase().contains(&argument.to_lowercase()) {
                            return None;
                        }
                        Some(format!(
                            "{label:?} at {},{}",
                            f32::from(origin.x + bounds.origin.x + bounds.size.width / 2.).round() as i32,
                            f32::from(origin.y + bounds.origin.y + bounds.size.height / 2.).round() as i32
                        ))
                    } else {
                        Some(format!(
                            "{label:?} {},{} {}x{}{}",
                            f32::from(bounds.origin.x),
                            f32::from(bounds.origin.y),
                            f32::from(bounds.size.width),
                            f32::from(bounds.size.height),
                            if entry.disabled() == Some(true) {
                                " (disabled)"
                            } else {
                                ""
                            }
                        ))
                    }
                })
                .collect::<Vec<_>>()
                .join("\n")
        }
        // A new frame, so the buttons drawn now report the ones cut off.
        "overflow" => {
            crate::controls::body::clipped_bodies();
            window.render_frame(cx);
            let cut = crate::controls::body::clipped_bodies().into_iter().map(|at| {
                json!({"cut button": true, "x": f32::from(at.origin.x).round(), "y": f32::from(at.origin.y).round(),
                    "w": f32::from(at.size.width).round()})
            });
            let mut found = overflow(window);
            found.extend(cut);
            json!(found).to_string()
        }
        "panic" => {
            let msg = argument.trim();
            panic!("{}", if msg.is_empty() { "simulated ui panic" } else { msg });
        }
        _ => "unknown frontend command".into(),
    }
}

/// What the frame cuts off sideways: buttons, boxes and fields that their clip (a dialog, a card, the
/// window) only partly shows, such as a button pushed past a dialog's edge. Up and down is a scroll's
/// business, so only left and right count. Each finding is a box in window pixels.
fn overflow(window: &Window) -> Vec<serde_json::Value> {
    let scale = window.scale_factor();
    let width = f32::from(window.viewport_size().width) * scale;
    let mut found = Vec::new();
    for quad in window.painted_quads() {
        let (bounds, mask) = (quad.bounds, quad.content_mask.bounds);
        let (left, right) = (bounds.origin.x.0, bounds.origin.x.0 + bounds.size.width.0);
        let (from, to) = (
            mask.origin.x.0.max(0.),
            (mask.origin.x.0 + mask.size.width.0).min(width),
        );
        // A quad that paints nothing hides nothing; a rounded corner is a quad seen through a slice of
        // its own width, not a clip.
        let widths = &quad.border_widths;
        let bordered = !quad.border_color.is_transparent()
            && [widths.top, widths.right, widths.bottom, widths.left]
                .iter()
                .any(|w| w.0 > 0.);
        if (quad.background.is_transparent() && !bordered) || to - from < 16. * scale {
            continue;
        }
        // A table's header runs under its scrollbar's gutter, from the table's own left edge.
        if (left - from).abs() <= scale && right - to <= 14. * scale {
            continue;
        }
        // Only what is partly shown: wholly hidden is a scrolled-away row or a closed drawer.
        if right > from && left < to && (left < from - scale || right > to + scale) {
            let seen = |f: &serde_json::Value| {
                f["x"] == (left / scale).round() && f["y"] == (bounds.origin.y.0 / scale).round()
            };
            if found.iter().any(seen) {
                continue;
            }
            found.push(json!({
                "x": (left / scale).round(), "y": (bounds.origin.y.0 / scale).round(),
                "w": (bounds.size.width.0 / scale).round(), "h": (bounds.size.height.0 / scale).round(),
                "clip": [(from / scale).round(), (to / scale).round()],
            }));
        }
    }
    found
}

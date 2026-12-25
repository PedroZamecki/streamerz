//! The other side of dev/floating.py's renderer comparison. Same pipe, font, size and row count.
use gpui_kit::*;
use std::{collections::VecDeque, io::BufRead};

#[derive(Default)]
struct Proof {
    rows: VecDeque<String>,
    frames: u64,
    report: bool,
}
impl Render for Proof {
    fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        if self.frames == 0 {
            eprintln!("GPUI adapter {:?}", window.gpu_specs());
        }
        self.frames += 1;
        if self.report {
            println!("{}", serde_json::json!({"frame":self.frames}));
        }
        div()
            .size_full()
            .flex()
            .flex_col()
            .justify_end()
            .font_family("Streamerz Sans")
            .text_size(px(16.))
            .line_height(px(24.))
            .text_color(rgb(0xfafafa))
            .children(self.rows.iter().map(|s| {
                div()
                    .w_full()
                    .h(px(40.))
                    .px(px(8.))
                    .py(px(8.))
                    .bg(rgba(0x18181bc0))
                    .child(s.clone())
            }))
    }
}
pub fn run() {
    application().run(|cx| {
        let _ = cx.text_system().add_fonts(vec![std::borrow::Cow::Borrowed(
            include_bytes!("../../../assets/fonts/StreamerzSans-Regular.ttf").as_slice(),
        )]);
        let window = cx
            .open_window(options(), |_, cx| {
                cx.new(|_| Proof {
                    report: true,
                    ..Default::default()
                })
            })
            .unwrap();
        let executor = cx.background_executor().clone();
        cx.spawn(async move |cx| loop {
            let line = executor.spawn(async { std::io::stdin().lock().lines().next() }).await;
            let Some(Ok(line)) = line else {
                cx.update(|cx| cx.quit());
                break;
            };
            let v: serde_json::Value = serde_json::from_str(&line).unwrap();
            let _ = window.update(cx, |p, _, cx| {
                if let Some(t) = v["line"]["text"].as_str() {
                    if p.rows.len() == 12 {
                        p.rows.pop_front();
                    }
                    p.rows.push_back(t.into());
                    cx.notify();
                }
            });
        })
        .detach();
    });
}

fn options() -> WindowOptions {
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(
            point(px(32.), px(32.)),
            size(px(400.), px(480.)),
        ))),
        focus: false,
        titlebar: None,
        window_background: WindowBackgroundAppearance::Transparent,
        #[cfg(target_os = "linux")]
        kind: if std::env::var_os("WAYLAND_DISPLAY").is_some() {
            WindowKind::LayerShell(layer_shell::LayerShellOptions {
                namespace: "Streamerz Chat".into(),
                keyboard_interactivity: layer_shell::KeyboardInteractivity::None,
                ..Default::default()
            })
        } else {
            WindowKind::PopUp
        },
        ..Default::default()
    }
}

/// Measure what a second window keeps resident after the main window closes.
pub(crate) fn compare(cx: &mut App) -> String {
    cx.open_window(options(), |_, cx| {
        cx.new(|_| Proof {
            rows: (0..12).map(|i| format!("Sam  Welcome to the stream {i}")).collect(),
            ..Default::default()
        })
    })
    .map_or_else(|e| e.to_string(), |_| "ok".into())
}

//! The log page: recent lines, filtered by the core for a level and some words.
use crate::send;
use crate::theme::{CONTROL_HEIGHT, FONT_BODY, LINE_BODY, SPACE_MD, SPACE_SM, SPACE_XS};
use gpui_kit::component::{
    button::Button,
    input::{Input, InputEvent, InputState},
    message_scroller::{MessageScroller, MessageScrollerState},
    select::{Select, SelectEvent, SelectState},
    ActiveTheme, Icon, IndexPath, Sizable,
};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use serde_json::{json, Value};

/// The filters changed: the page asks the core again.
pub struct Filter {
    pub level: usize,
    pub search: String,
}
impl EventEmitter<Filter> for LogView {}

pub struct LogView {
    /// The words and filters of the page.
    model: Value,
    lines: Vec<Value>,
    level: Option<Entity<SelectState<Vec<String>>>>,
    search: Entity<InputState>,
    /// Follows the newest line until the reader scrolls up.
    scroller: Entity<MessageScrollerState>,
    _subscriptions: Vec<Subscription>,
}
impl LogView {
    pub fn new(model: Value, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let hint = model["searchHint"].as_str().unwrap_or_default().to_owned();
        let initial_search = model["search"].as_str().unwrap_or_default().to_owned();
        let search = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(initial_search)
                .placeholder(hint)
        });
        let subscriptions = vec![cx.subscribe(&search, |view, input, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                view.changed(input.read(cx).value().to_string(), cx);
            }
        })];
        let mut view = Self {
            model: Value::Null,
            level: None,
            search,
            lines: Vec::new(),
            scroller: cx.new(|cx| MessageScrollerState::new(0, cx)),
            _subscriptions: subscriptions,
        };
        view.update_model(model, window, cx);
        view
    }
    fn changed(&mut self, search: String, cx: &mut Context<Self>) {
        let level = self
            .level
            .as_ref()
            .and_then(|level| level.read(cx).selected_index(cx))
            .map_or(1, |index| index.row);
        cx.emit(Filter { level, search });
    }
    /// All the lines, or with `more` the ones logged since and the oldest still kept.
    pub fn update_model(&mut self, mut model: Value, window: &mut Window, cx: &mut Context<Self>) {
        if self.level.is_none() {
            let options: Vec<String> = model["levels"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect();
            let level = cx.new(|cx| {
                SelectState::new(
                    options,
                    Some(IndexPath::new(model["level"].as_u64().unwrap_or(1) as usize)),
                    window,
                    cx,
                )
            });
            self._subscriptions
                .push(cx.subscribe(&level, |view, _, event: &SelectEvent<Vec<String>>, cx| {
                    let SelectEvent::Confirm(_) = event;
                    let search = view.search.read(cx).value().to_string();
                    view.changed(search, cx);
                }));
            self.level = Some(level);
        }
        let Value::Array(mut lines) = model["lines"].take() else {
            return;
        };
        if model["more"] == true {
            let first = model["first"].as_u64().unwrap_or(0);
            let gone = self
                .lines
                .partition_point(|line| line["n"].as_u64().unwrap_or(0) < first);
            // The new ones are all of a kind that isn't shown.
            if gone == 0 && lines.is_empty() {
                return;
            }
            self.lines.drain(..gone);
            self.scroller.update(cx, |scroller, cx| {
                if gone > 0 {
                    scroller.splice(0..gone, 0, cx);
                }
                scroller.append(lines.len(), cx);
            });
            self.lines.append(&mut lines);
        } else {
            // Another filter shows other lines: they start at the bottom.
            self.scroller.update(cx, |scroller, cx| scroller.reset(lines.len(), cx));
            self.lines = lines;
            self.model = model;
        }
        cx.notify();
    }

    fn row(&self, at: usize, cx: &App) -> AnyElement {
        let line = &self.lines[at];
        let color: Hsla = match line["level"].as_str().unwrap_or_default() {
            "debug" => crate::theme::quiet(cx),
            "warn" => cx.theme().warning,
            "error" | "fatal" => cx.theme().danger,
            _ => cx.theme().info,
        };
        div()
            .flex()
            .gap(px(SPACE_SM))
            .child(
                div()
                    .flex_shrink_0()
                    .min_w(px(72.))
                    .whitespace_nowrap()
                    .text_color(crate::theme::quiet(cx))
                    .child(line["time"].as_str().unwrap_or_default().to_owned()),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .w(px(47.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(color)
                    .child(line["tag"].as_str().unwrap_or_default().to_owned()),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(line["text"].as_str().unwrap_or_default().to_owned()),
            )
            .into_any_element()
    }
}

impl Render for LogView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let narrow = f32::from(window.viewport_size().width) < 600.;
        let log = &self.model;
        let mut bar = div().flex().items_center().gap(px(SPACE_SM)).flex_shrink_0();
        if !narrow {
            bar = bar.child(
                div()
                    .min_w(px(44.))
                    .flex_shrink_0()
                    .whitespace_nowrap()
                    .child(log["show"].as_str().unwrap_or_default().to_owned()),
            );
        }
        if let Some(level) = &self.level {
            bar = bar.child(
                div().w(px(if narrow { 120. } else { 160. })).child(
                    Select::new(level)
                        .small()
                        .icon(Icon::empty().path("icons/chevrons-up-down.svg").size(px(16.)))
                        .h(px(CONTROL_HEIGHT)),
                ),
            );
        }
        bar = bar.child(div().flex_1().min_w_0().child(Input::new(&self.search).small().h(px(CONTROL_HEIGHT)).aria_label(log["searchHint"].as_str().unwrap_or_default().to_owned()))).child(
            Button::new("open-logs")
                .small()
                .h(px(CONTROL_HEIGHT))
                .when(!narrow, |button| button.min_w(px(140.)))
                .map(|button| {
                    super::body::with_body(
                        button,
                        Some("folder-open"),
                        (!narrow).then(|| log["folder"].as_str().unwrap_or_default().to_owned()),
                        cx,
                    )
                })
                .accessibility_label(log["folder"].as_str().unwrap_or_default().to_owned())
                .on_click(|_, _, _| send(json!({"request": "StreamerzCoreAction", "domain": "log", "action": "open_folder", "id": "log:open"}))),
        );
        let edge = StyleRefinement::default().pt(px(SPACE_XS)).pb(px(SPACE_XS));
        let view = cx.entity();
        let lines = div()
            .flex_1()
            .min_h_0()
            .px(px(SPACE_MD))
            .rounded(cx.theme().radius)
            .border_1()
            .border_color(cx.theme().input)
            .bg(cx.theme().table)
            .text_size(px(FONT_BODY))
            .line_height(px(LINE_BODY))
            .child(
                MessageScroller::new("log-lines", self.scroller.clone(), move |at, _, cx| {
                    view.read(cx).row(at, cx)
                })
                .with_row_style(StyleRefinement::default().px_0().pb_0())
                .with_list_style(edge)
                .scrollbar(false)
                .jump_button(false),
            );
        div()
            .size_full()
            .flex()
            .flex_col()
            .gap(px(SPACE_SM))
            .child(bar)
            .child(lines)
    }
}

#[cfg(all(test, feature = "test-support"))]
mod tests {
    use super::{Filter, LogView};
    use gpui_kit::test::{TestEventExt, TestWindowExt};
    use gpui_kit::{
        div, px, size, AppContext, Bounds, Entity, IntoElement, ParentElement, Render, Styled, TestAppContext, Window,
        WindowBounds, WindowOptions,
    };
    use serde_json::json;

    struct LogHost(Entity<LogView>);
    impl Render for LogHost {
        fn render(&mut self, _: &mut Window, _: &mut gpui_kit::Context<Self>) -> impl IntoElement {
            div().size_full().p_4().child(self.0.clone())
        }
    }

    // Every new line made the page build all 200 again, and a reader further up must stay there.
    #[gpui_kit::test]
    fn new_lines_join_the_others_and_only_the_end_follows_them(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::theme::apply(true, cx);
        });
        let line =
            |n: u64| json!({"n": n, "time": "12:00:00", "level": "info", "tag": "INFO ", "text": format!("line {n}")});
        let all = json!({"levels": ["All"], "level": 0, "first": 0, "lines": (0..100).map(line).collect::<Vec<_>>()});
        let slot = std::rc::Rc::new(std::cell::RefCell::new(None));
        let keep = slot.clone();
        let window = cx.update(|cx| {
            cx.open_window(WindowOptions::default(), |window, cx| {
                let view = cx.new(|cx| LogView::new(all, window, cx));
                *keep.borrow_mut() = Some(view.clone());
                cx.new(|_| LogHost(view))
            })
            .expect("open test window")
        });
        let view: Entity<LogView> = slot.borrow().clone().expect("log view created");
        let more = |first: u64, lines: std::ops::Range<u64>| json!({"more": true, "first": first, "lines": lines.map(line).collect::<Vec<_>>()});
        cx.update_window(window.into(), |_, window, cx| {
            window.render_frame(cx);
            let follows = |cx: &gpui_kit::App| !view.read(cx).scroller.read(cx).is_scrolled_up();
            assert!(follows(cx), "it opens on the newest line");
            view.update(cx, |view, cx| view.update_model(more(2, 100..102), window, cx));
            window.render_frame(cx);
            assert!(follows(cx));
            let held: Vec<u64> = view
                .read(cx)
                .lines
                .iter()
                .filter_map(|line| line["n"].as_u64())
                .collect();
            assert_eq!(held, (2..102).collect::<Vec<_>>());
            assert_eq!(view.read(cx).scroller.read(cx).item_count(), 100);
            view.update(cx, |view, cx| {
                view.scroller.update(cx, |scroller, cx| {
                    scroller.scroll_to_item(10, cx);
                });
                view.update_model(more(5, 102..105), window, cx);
            });
            window.render_frame(cx);
            assert!(!follows(cx), "the reader was further up");
            assert_eq!(
                view.read(cx).scroller.read(cx).logical_scroll_top().item_ix,
                7,
                "the same line on top"
            );
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn search_and_level_changes_emit_filter_events(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::theme::apply(true, cx);
        });
        let model = json!({
                "show": "Show",
                "levels": ["Debug", "Info", "Warn", "Error"],
                "level": 1,
                "searchHint": "Filter logs",
                "folder": "Open folder",
                "lines": []
        });
        let slot: std::rc::Rc<std::cell::RefCell<Option<Entity<LogView>>>> =
            std::rc::Rc::new(std::cell::RefCell::new(None));
        let emitted: std::rc::Rc<std::cell::RefCell<Vec<(usize, String)>>> =
            std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let s = slot.clone();
        let e = emitted.clone();
        let window = cx.update(|cx| {
            let bounds = Bounds {
                origin: gpui_kit::Point::default(),
                size: size(px(800.), px(500.)),
            };
            let (window, _) = gpui_kit::open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    ..Default::default()
                },
                cx,
                move |window, cx| {
                    let view = cx.new(|cx| LogView::new(model, window, cx));
                    *s.borrow_mut() = Some(view.clone());
                    let e = e.clone();
                    let sub = cx.subscribe(&view, move |_, filter: &Filter, _| {
                        e.borrow_mut().push((filter.level, filter.search.clone()));
                    });
                    std::mem::forget(sub);
                    cx.new(|_| LogHost(view))
                },
            )
            .expect("open test window");
            window.downcast::<gpui_kit::base::Root>().expect("root window")
        });
        let view = slot.borrow().clone().expect("log view created");

        cx.update_window(window.into(), |_, window, cx| {
            window.render_frame(cx);
            let search = view.read(cx).search.clone();
            search.update(cx, |input, cx| input.focus(window, cx));
            window.input("twitch", cx);
        })
        .unwrap();
        cx.run_until_parked();
        assert_eq!(emitted.borrow().last(), Some(&(1, "twitch".to_owned())));

        cx.update_window(window.into(), |_, window, cx| {
            window.render_frame(cx);
            let level = view.read(cx).level.clone().expect("level select");
            let id = level.entity_id();
            window.within(("select", id)).click("input", cx);
            window.render_frame(cx);
            window.key_down("down", false, cx);
            window.key_up("down", cx);
            window.key_down("enter", false, cx);
            window.key_up("enter", cx);
        })
        .unwrap();
        cx.run_until_parked();
        assert_eq!(emitted.borrow().last(), Some(&(2, "twitch".to_owned())));
    }

    #[gpui_kit::test]
    fn restores_persisted_search_and_level_from_model_without_spurious_filter(cx: &mut TestAppContext) {
        use gpui_kit::component::IndexPath;
        use gpui_kit::test::TestQueryExt;
        use gpui_kit::Role;

        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::theme::apply(true, cx);
        });
        let model = json!({
                "show": "Show",
                "levels": ["Debug", "Info", "Warn", "Error"],
                "level": 2,
                "search": "twitch",
                "searchHint": "Filter logs",
                "folder": "Open folder",
                "lines": [
                    {"time": "12:00:00", "level": "warn", "tag": "WARN ", "text": "twitch reconnect"}
                ]
        });
        let slot: std::rc::Rc<std::cell::RefCell<Option<Entity<LogView>>>> =
            std::rc::Rc::new(std::cell::RefCell::new(None));
        let emitted: std::rc::Rc<std::cell::RefCell<Vec<(usize, String)>>> =
            std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let s = slot.clone();
        let e = emitted.clone();
        let window = cx.update(|cx| {
            let bounds = Bounds {
                origin: gpui_kit::Point::default(),
                size: size(px(800.), px(500.)),
            };
            let (window, _) = gpui_kit::open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    ..Default::default()
                },
                cx,
                move |window, cx| {
                    let view = cx.new(|cx| LogView::new(model, window, cx));
                    *s.borrow_mut() = Some(view.clone());
                    let e = e.clone();
                    let sub = cx.subscribe(&view, move |_, filter: &Filter, _| {
                        e.borrow_mut().push((filter.level, filter.search.clone()));
                    });
                    std::mem::forget(sub);
                    cx.new(|_| LogHost(view))
                },
            )
            .expect("open test window");
            window.downcast::<gpui_kit::base::Root>().expect("root window")
        });
        let view = slot.borrow().clone().expect("log view created");

        cx.update_window(window.into(), |_, window, cx| {
            window.render_frame(cx);
            assert_eq!(view.read(cx).search.read(cx).value(), "twitch");
            let inputs = window.find_all_by_role(Role::TextInput);
            assert_eq!(inputs.len(), 1);
            assert_eq!(inputs[0].value(), Some("twitch"));
            let level = view.read(cx).level.clone().expect("level select");
            assert_eq!(level.read(cx).selected_index(cx), Some(IndexPath::new(2)));
        })
        .unwrap();
        cx.run_until_parked();
        assert!(
            emitted.borrow().is_empty(),
            "initializing from model must not emit a redundant Filter event"
        );

        // Changing level after returning to the Log page keeps the restored search text.
        cx.update_window(window.into(), |_, window, cx| {
            window.render_frame(cx);
            let level = view.read(cx).level.clone().expect("level select");
            let id = level.entity_id();
            window.within(("select", id)).click("input", cx);
            window.render_frame(cx);
            window.key_down("down", false, cx);
            window.key_up("down", cx);
            window.key_down("enter", false, cx);
            window.key_up("enter", cx);
        })
        .unwrap();
        cx.run_until_parked();
        assert_eq!(emitted.borrow().last(), Some(&(3, "twitch".to_owned())));

        // Clearing the restored search box emits an empty search filter.
        cx.update_window(window.into(), |_, window, cx| {
            window.render_frame(cx);
            let search = view.read(cx).search.clone();
            search.update(cx, |input, cx| input.focus(window, cx));
            window.key_down("ctrl-a", false, cx);
            window.key_up("ctrl-a", cx);
            window.key_down("backspace", false, cx);
            window.key_up("backspace", cx);
        })
        .unwrap();
        cx.run_until_parked();
        assert_eq!(emitted.borrow().last(), Some(&(3, String::new())));
    }
}

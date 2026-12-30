//! The log page: the lines of this run, an earlier one or a file somebody sent, filtered by the core for a level, a
//! part of Streamerz and some words. A problem stands out, and what happened around a line is one step away.
use super::{
    body::{brand_logo, with_body},
    form::ChoiceItem,
};
use crate::i18n::{tr, trf};
use crate::theme::{CONTROL_HEIGHT, FONT_BODY, FONT_CAPTION, LINE_BODY, LINE_CAPTION, SPACE_MD, SPACE_SM, SPACE_XS};
use crate::{send, theme::quiet};
use gpui_kit::component::{
    button::Button,
    input::{Input, InputEvent, InputState},
    menu::{ContextMenuExt, PopupMenuItem},
    message_scroller::{MessageScroller, MessageScrollerState},
    select::{Select, SelectEvent, SelectState},
    ActiveTheme, Disableable, Icon, IndexPath, Sizable,
};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use serde_json::{json, Value};

/// A page left open holds this many lines, then lets go of the oldest down to `KEPT`.
const MOST: usize = 4000;
const KEPT: usize = 3000;

/// What is asked for: the page asks the core again when it changes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Filter {
    pub level: usize,
    pub search: String,
    /// The run, the part and the line whose surroundings are shown (`session`, `source`, `around`).
    pub view: Value,
}
impl EventEmitter<Filter> for LogView {}

type Choice = Entity<SelectState<Vec<ChoiceItem>>>;

pub struct LogView {
    filter: Filter,
    lines: Vec<Value>,
    /// Lines left out at the top, and what stands there with no line at all.
    older: u64,
    empty: String,
    /// The ids behind each choice.
    sessions: Vec<Value>,
    sources: Vec<Value>,
    session: Choice,
    source: Choice,
    level: Choice,
    search: Entity<InputState>,
    /// The line picked, by its place in the log.
    marked: Option<u64>,
    /// Follows the newest line until the reader scrolls up.
    scroller: Entity<MessageScrollerState>,
    _subscriptions: Vec<Subscription>,
}

fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value[key].as_str().unwrap_or_default()
}

fn problem(line: &Value) -> bool {
    matches!(text(line, "level"), "warn" | "error" | "fatal")
}

fn copied(line: &Value) -> String {
    format!(
        "{} {} [{}] {}",
        text(line, "day"),
        text(line, "clock"),
        text(line, "level").to_uppercase(),
        text(line, "text")
    )
}

/// The places of `words` in `text`, whatever their case.
fn found(text: &str, words: &str) -> Vec<std::ops::Range<usize>> {
    if words.is_empty() {
        return Vec::new();
    }
    let (text, words) = (text.to_ascii_lowercase(), words.to_ascii_lowercase());
    text.match_indices(&words)
        .map(|(at, found)| at..at + found.len())
        .collect()
}

impl LogView {
    pub fn new(model: Value, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let first = text(&model, "search").to_owned();
        let search = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(first)
                .placeholder(tr("log.search"))
        });
        let mut choice = || cx.new(|cx| SelectState::new(Vec::new(), None, window, cx));
        let (session, source, level) = (choice(), choice(), choice());
        let picked = |view: &Self, state: &Choice, list: &[Value], cx: &App| {
            let _ = view;
            let row = state.read(cx).selected_index(cx).map_or(0, |index| index.row);
            list.get(row).map(|item| item["id"].clone()).unwrap_or_default()
        };
        let subscriptions = vec![
            cx.subscribe(&search, |view, input, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    let search = input.read(cx).value().to_string();
                    view.ask(|filter| filter.search = search, cx);
                }
            }),
            cx.subscribe(&session, move |view, state, _: &SelectEvent<Vec<ChoiceItem>>, cx| {
                let id = picked(view, &state, &view.sessions, cx);
                view.ask(|filter| filter.view["session"] = id, cx);
            }),
            cx.subscribe(&source, move |view, state, _: &SelectEvent<Vec<ChoiceItem>>, cx| {
                let id = picked(view, &state, &view.sources, cx);
                view.ask(|filter| filter.view["source"] = id, cx);
            }),
            cx.subscribe(&level, |view, state, _: &SelectEvent<Vec<ChoiceItem>>, cx| {
                let level = state.read(cx).selected_index(cx).map_or(1, |index| index.row);
                view.ask(|filter| filter.level = level, cx);
            }),
        ];
        let mut view = Self {
            filter: Filter::default(),
            lines: Vec::new(),
            older: 0,
            empty: String::new(),
            sessions: Vec::new(),
            sources: Vec::new(),
            session,
            source,
            level,
            search,
            marked: None,
            scroller: cx.new(|cx| MessageScrollerState::new(0, cx)),
            _subscriptions: subscriptions,
        };
        view.update_model(model, window, cx);
        view
    }

    /// Asks for other lines. What was around a line is only shown until something else is asked for.
    fn ask(&mut self, change: impl FnOnce(&mut Filter), cx: &mut Context<Self>) {
        let mut wanted = self.filter.clone();
        change(&mut wanted);
        if wanted != self.filter {
            wanted.view["around"] = Value::Null;
            self.show(wanted, cx);
        }
    }

    fn show(&mut self, wanted: Filter, cx: &mut Context<Self>) {
        self.filter = wanted.clone();
        cx.emit(wanted);
    }

    /// Everything that happened around a line, whatever its level and part.
    fn show_around(&mut self, line: u64, cx: &mut Context<Self>) {
        self.marked = Some(line);
        let view = json!({"session": self.filter.view["session"], "source": "", "around": line});
        self.show(
            Filter {
                level: 0,
                search: String::new(),
                view,
            },
            cx,
        );
    }

    /// All the lines, or with `more` the ones written since.
    pub fn update_model(&mut self, mut model: Value, window: &mut Window, cx: &mut Context<Self>) {
        let Value::Array(mut lines) = model["lines"].take() else {
            return;
        };
        if model["more"] == true {
            if lines.is_empty() {
                return;
            }
            self.scroller
                .update(cx, |scroller, cx| scroller.append(lines.len(), cx));
            self.lines.append(&mut lines);
            if self.lines.len() > MOST {
                let gone = self.lines.len() - KEPT;
                self.lines.drain(..gone);
                self.older += gone as u64;
                self.scroller.update(cx, |scroller, cx| scroller.splice(0..gone, 0, cx));
            }
            cx.notify();
            return;
        }
        let around = model["around"].as_u64();
        self.filter = Filter {
            level: model["level"].as_u64().unwrap_or(1) as usize,
            search: text(&model, "search").to_owned(),
            view: json!({"session": model["session"], "source": model["source"], "around": model["around"]}),
        };
        let list = |key: &str| model[key].as_array().cloned().unwrap_or_default();
        let levels: Vec<Value> = list("levels")
            .into_iter()
            .map(|label| json!({ "label": label }))
            .collect();
        (self.sessions, self.sources) = (list("sessions"), list("sources"));
        let at = |list: &[Value], id: &Value| list.iter().position(|item| item["id"] == *id).unwrap_or(0);
        for (state, list, row) in [
            (&self.session, &self.sessions, at(&self.sessions, &model["session"])),
            (&self.source, &self.sources, at(&self.sources, &model["source"])),
            (&self.level, &levels, self.filter.level),
        ] {
            let items = list.iter().enumerate().map(|(index, item)| ChoiceItem {
                index,
                label: text(item, "label").to_owned(),
                brand: item["brand"]
                    .as_str()
                    .map(str::to_owned)
                    .or_else(|| item["icon"].as_str().map(|icon| format!("icon:{icon}"))),
            });
            state.update(cx, |state, cx| {
                state.set_items(items.collect(), window, cx);
                state.set_selected_index(Some(IndexPath::new(row)), window, cx);
            });
        }
        // Typing goes on while the lines of the last word come.
        if around.is_some() && !self.search.read(cx).value().is_empty() {
            self.search.update(cx, |input, cx| input.set_value("", window, cx));
        }
        self.older = model["older"].as_u64().unwrap_or(0);
        self.empty = text(&model, "empty").to_owned();
        // Another filter shows other lines: they start at the bottom.
        self.scroller.update(cx, |scroller, cx| scroller.reset(lines.len(), cx));
        self.lines = lines;
        match around {
            Some(line) => self.scroll_to(self.lines.partition_point(|l| l["n"].as_u64() < Some(line)), cx),
            None => self.marked = None,
        }
        cx.notify();
    }

    /// Shows a line with a few before it.
    fn scroll_to(&self, at: usize, cx: &mut Context<Self>) {
        self.scroller.update(cx, |scroller, cx| {
            scroller.scroll_to_item(at.saturating_sub(4), cx);
        });
    }

    /// The warning or error before or after the line picked (from the newest line when none is).
    fn problem_beside(&self, forward: bool) -> Option<usize> {
        let at = self
            .marked
            .map(|line| self.lines.partition_point(|l| l["n"].as_u64() < Some(line)));
        if forward {
            let from = at? + 1;
            let rest = self.lines.get(from..)?;
            rest.iter().position(problem).map(|found| from + found)
        } else {
            self.lines[..at.unwrap_or(self.lines.len()).min(self.lines.len())]
                .iter()
                .rposition(problem)
        }
    }

    fn go_to_problem(&mut self, forward: bool, cx: &mut Context<Self>) {
        if let Some(at) = self.problem_beside(forward) {
            self.marked = self.lines[at]["n"].as_u64();
            self.scroll_to(at, cx);
            cx.notify();
        }
    }

    fn open_file(&mut self, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
        });
        cx.spawn(async move |view, cx| {
            if let Ok(Ok(Some(paths))) = paths.await {
                let Some(path) = paths.first() else { return };
                let id = format!("file:{}", path.display());
                let _ = view.update(cx, |view, cx| {
                    view.ask(|filter| filter.view = json!({"session": id, "source": ""}), cx)
                });
            }
        })
        .detach();
    }

    fn row(&self, at: usize, this: &Entity<Self>, cx: &App) -> AnyElement {
        let Some(line) = self.lines.get(at) else {
            return div().into_any_element();
        };
        let theme = cx.theme();
        let n = line["n"].as_u64().unwrap_or(0);
        let marked = self.marked == Some(n);
        let (mark, colour) = match text(line, "level") {
            "warn" => (Some("triangle-alert"), theme.warning),
            "error" | "fatal" => (Some("circle-x"), theme.danger),
            _ => (None, theme.foreground),
        };
        let words = text(line, "text").to_owned();
        let hits: Vec<_> = found(&words, &self.filter.search)
            .into_iter()
            .map(|range| {
                (
                    range,
                    HighlightStyle {
                        background_color: Some(theme.warning.opacity(0.35)),
                        ..Default::default()
                    },
                )
            })
            .collect();
        let part = match line["brand"].as_str() {
            Some(brand) => Some(brand_logo(("log-part", n), brand, px(14.), cx)),
            None => line["icon"].as_str().map(|icon| {
                Icon::empty()
                    .path(format!("icons/{icon}.svg"))
                    .size(px(14.))
                    .text_color(quiet(cx))
                    .into_any_element()
            }),
        };
        let slot = |child: Option<AnyElement>| {
            div()
                .w(px(14.))
                .h(px(LINE_BODY))
                .flex()
                .items_center()
                .flex_shrink_0()
                .children(child)
        };
        let label = format!(
            "{} {} {}: {words}",
            text(line, "time"),
            text(line, "level"),
            text(line, "source")
        );
        let (to_copy, pick, menu_of) = (copied(line), this.clone(), this.clone());
        let mut row = div()
            .id(("log-line", n))
            .aria_label(label)
            .test_support()
            .flex()
            .gap(px(SPACE_SM))
            .px(px(SPACE_SM))
            .py(px(1.))
            .when(mark.is_some(), |row| row.bg(colour.opacity(0.08)))
            .when(marked, |row| row.bg(theme.accent))
            .on_click(move |_, _, cx| {
                pick.update(cx, |view, cx| {
                    view.marked = (view.marked != Some(n)).then_some(n);
                    cx.notify();
                })
            })
            .child(slot(mark.map(|icon| {
                Icon::empty()
                    .path(format!("icons/{icon}.svg"))
                    .size(px(14.))
                    .text_color(colour)
                    .into_any_element()
            })))
            .child(
                div()
                    .flex_shrink_0()
                    .min_w(px(60.))
                    .whitespace_nowrap()
                    .text_color(quiet(cx))
                    .child(text(line, "time").to_owned()),
            )
            .child(slot(part))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .when(text(line, "level") == "debug", |words| words.text_color(quiet(cx)))
                    .child(StyledText::new(words).with_highlights(hits)),
            );
        if marked {
            let (copy, around) = (to_copy.clone(), this.clone());
            let small = |id: &'static str, icon: &'static str, label: &'static str| {
                with_body(Button::new((id, n)).small().h(px(LINE_BODY)), Some(icon), None, cx)
                    .accessibility_label(label)
                    .tooltip(label)
            };
            // The press must not reach the line, which would let go of it.
            row = row.child(
                small("log-copy", "copy", tr("log.copy_line")).on_click(move |_, _, cx| {
                    cx.stop_propagation();
                    cx.write_to_clipboard(ClipboardItem::new_string(copy.clone()));
                }),
            );
            row = row.child(
                small("log-around", "history", tr("log.show_around")).on_click(move |_, _, cx| {
                    cx.stop_propagation();
                    around.update(cx, |view, cx| view.show_around(n, cx));
                }),
            );
        }
        let row = row.context_menu(move |menu, _, _| {
            let (copy, all, around) = (to_copy.clone(), menu_of.clone(), menu_of.clone());
            menu.item(
                PopupMenuItem::new(tr("log.show_around"))
                    .icon(Icon::empty().path("icons/history.svg"))
                    .on_click(move |_, _, cx| around.update(cx, |view, cx| view.show_around(n, cx))),
            )
            .item(
                PopupMenuItem::new(tr("log.copy_line"))
                    .icon(Icon::empty().path("icons/copy.svg"))
                    .on_click(move |_, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(copy.clone()))),
            )
            .item(
                PopupMenuItem::new(tr("log.copy_all"))
                    .icon(Icon::empty().path("icons/list.svg"))
                    .on_click(move |_, _, cx| {
                        let lines: Vec<String> = all.read(cx).lines.iter().map(copied).collect();
                        cx.write_to_clipboard(ClipboardItem::new_string(lines.join("\n")))
                    }),
            )
        });
        // Each day begins under its date, as a log can run for days.
        let new_day = at == 0 || self.lines[at - 1]["day"] != line["day"];
        div()
            .when(new_day, |rows| {
                rows.child(
                    div()
                        .px(px(SPACE_SM))
                        .pt(px(if at == 0 { 0. } else { SPACE_SM }))
                        .pb(px(SPACE_XS))
                        .text_size(px(FONT_CAPTION))
                        .line_height(px(LINE_CAPTION))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(quiet(cx))
                        .child(text(line, "day").to_owned()),
                )
            })
            .child(row)
            .into_any_element()
    }

    fn picker(&self, state: &Choice, label: &'static str) -> Select<Vec<ChoiceItem>> {
        Select::new(state)
            .small()
            .icon(Icon::empty().path("icons/chevrons-up-down.svg").size(px(16.)))
            .h(px(CONTROL_HEIGHT))
            .accessibility_label(label)
    }
}

/// A button of the bar: with its words when there is room, else they are its tooltip.
fn button(id: &'static str, icon: &str, label: &'static str, words: bool, cx: &App) -> Button {
    with_body(
        Button::new(id).small().h(px(CONTROL_HEIGHT)),
        Some(icon),
        words.then(|| label.to_owned()),
        cx,
    )
    .accessibility_label(label)
    .when(!words, |button| button.tooltip(label))
}

impl Render for LogView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let width = f32::from(window.viewport_size().width);
        let (narrow, words) = (width < 760., width >= 1000.);
        let act = |action: &'static str| {
            move |_: &ClickEvent, _: &mut Window, _: &mut App| {
                send(
                    json!({"request": "StreamerzCoreAction", "domain": "log", "action": action,
                    "id": format!("log:{action}")}),
                )
            }
        };
        let bar = || div().flex().items_center().gap(px(SPACE_SM)).flex_shrink_0();
        let run = div().min_w_0().flex_1().when(!narrow, |run| run.max_w(px(340.)));
        let files = bar()
            .child(run.child(self.picker(&self.session, tr("log.pick_session"))))
            .when(!narrow, |bar| bar.child(div().flex_1()))
            .child(
                button("log-open", "file-text", tr("log.open"), words, cx)
                    .on_click(cx.listener(|view, _, _, cx| view.open_file(cx))),
            )
            .child(button("log-save", "save", tr("log.save"), words, cx).on_click(act("save")))
            .child(button("open-logs", "folder-open", tr("btn.open_folder"), words, cx).on_click(act("open_folder")));
        let choices = [
            (&self.source, tr("log.pick_source")),
            (&self.level, tr("log.pick_level")),
        ]
        .map(|(state, label)| {
            div()
                .map(|slot| {
                    if narrow {
                        slot.flex_1().min_w_0()
                    } else {
                        slot.w(px(190.))
                    }
                })
                .child(self.picker(state, label))
        });
        let step = |id, icon: &str, label, forward: bool| {
            button(id, icon, label, false, cx)
                .disabled(self.problem_beside(forward).is_none())
                .on_click(cx.listener(move |view, _, _, cx| view.go_to_problem(forward, cx)))
        };
        let search = [
            div()
                .flex_1()
                .min_w_0()
                .child(
                    Input::new(&self.search)
                        .small()
                        .h(px(CONTROL_HEIGHT))
                        .aria_label(tr("log.search")),
                )
                .into_any_element(),
            step("log-before", "arrow-up", tr("log.previous_problem"), false).into_any_element(),
            step("log-after", "arrow-down", tr("log.next_problem"), true).into_any_element(),
        ];
        let filters = if narrow {
            div()
                .flex()
                .flex_col()
                .gap(px(SPACE_SM))
                .flex_shrink_0()
                .child(bar().children(choices))
                .child(bar().children(search))
        } else {
            bar().children(choices).children(search)
        };
        let around = self.filter.view["around"].is_u64();
        let hint = if around {
            Some(tr("log.around").to_owned())
        } else {
            (self.older > 0).then(|| trf("log.older", &[("count", &self.older.to_string())]))
        };
        let view = cx.entity();
        let lines = div()
            .relative()
            .flex_1()
            .min_h_0()
            .rounded(cx.theme().radius)
            .border_1()
            .border_color(cx.theme().input)
            .bg(cx.theme().table)
            .overflow_hidden()
            .text_size(px(FONT_BODY))
            .line_height(px(LINE_BODY))
            .map(|lines| {
                if self.lines.is_empty() {
                    return lines
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(div().p(px(SPACE_MD)).text_color(quiet(cx)).child(self.empty.clone()));
                }
                lines.child(
                    MessageScroller::new("log-lines", self.scroller.clone(), move |at, _, cx| {
                        view.read(cx).row(at, &view, cx)
                    })
                    .with_row_style(StyleRefinement::default().px_0().pb_0())
                    .with_list_style(StyleRefinement::default().pt(px(SPACE_XS)).pb(px(SPACE_XS)))
                    .with_jump_button_label(tr("log.newest")),
                )
            });
        div()
            .size_full()
            .flex()
            .flex_col()
            .gap(px(SPACE_SM))
            .child(files)
            .child(filters)
            .when_some(hint, |page, hint| {
                page.child(
                    bar()
                        .text_size(px(FONT_CAPTION))
                        .line_height(px(LINE_CAPTION))
                        .text_color(quiet(cx))
                        .child(div().min_w_0().child(hint))
                        .when(around, |bar| {
                            bar.child(
                                with_body(
                                    Button::new("log-all").small().h(px(CONTROL_HEIGHT)),
                                    Some("list"),
                                    Some(tr("log.show_all").to_owned()),
                                    cx,
                                )
                                .accessibility_label(tr("log.show_all"))
                                .on_click(cx.listener(|view, _, _, cx| {
                                    let mut wanted = view.filter.clone();
                                    wanted.view["around"] = Value::Null;
                                    view.show(wanted, cx);
                                })),
                            )
                        }),
                )
            })
            .child(lines)
    }
}

#[cfg(all(test, feature = "test-support"))]
mod tests {
    use super::{found, Filter, LogView, KEPT, MOST};
    use gpui_kit::base::Root;
    use gpui_kit::component::IndexPath;
    use gpui_kit::test::{TestEventExt, TestWindowExt};
    use gpui_kit::{
        div, px, size, AppContext, Bounds, Entity, IntoElement, ParentElement, Render, Styled, TestAppContext, Window,
        WindowBounds, WindowHandle, WindowOptions,
    };
    use serde_json::{json, Value};

    struct LogHost(Entity<LogView>);
    impl Render for LogHost {
        fn render(&mut self, _: &mut Window, _: &mut gpui_kit::Context<Self>) -> impl IntoElement {
            div().size_full().p_4().child(self.0.clone())
        }
    }

    type Slot = std::rc::Rc<std::cell::RefCell<Option<Entity<LogView>>>>;
    type Asked = std::rc::Rc<std::cell::RefCell<Vec<Filter>>>;

    fn line(n: u64) -> Value {
        json!({"n": n, "time": "12:00:00", "clock": "12:00:00.000", "day": "2026-12-30", "source": "Kick",
            "level": if n % 10 == 3 { "error" } else { "info" }, "text": format!("line {n}")})
    }

    fn model(lines: std::ops::Range<u64>) -> Value {
        json!({"levels": ["Debug", "Info", "Warn", "Error"], "level": 1, "search": "", "session": "now", "source": "",
            "sessions": [{"id": "now", "label": "Now"}, {"id": "17", "label": "Before"}],
            "sources": [{"id": "", "label": "All"}, {"id": "kick", "label": "Kick"}],
            "lines": lines.map(line).collect::<Vec<_>>()})
    }

    fn open(cx: &mut TestAppContext, model: Value) -> (WindowHandle<Root>, Entity<LogView>, Asked) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::theme::apply(true, cx);
        });
        let (slot, asked) = (Slot::default(), Asked::default());
        let (s, e) = (slot.clone(), asked.clone());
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
                    cx.subscribe(&view, move |_, filter: &Filter, _| e.borrow_mut().push(filter.clone()))
                        .detach();
                    cx.new(|_| LogHost(view))
                },
            )
            .expect("open test window");
            window.downcast::<Root>().expect("root window")
        });
        let view = slot.borrow().clone().expect("log view created");
        (window, view, asked)
    }

    fn next_choice(window: &mut Window, state: gpui_kit::EntityId, cx: &mut gpui_kit::App) {
        window.render_frame(cx);
        window.within(("select", state)).click("input", cx);
        window.render_frame(cx);
        window.key_down("down", false, cx);
        window.key_up("down", cx);
        window.key_down("enter", false, cx);
        window.key_up("enter", cx);
    }

    // Every new line made the page build all of them again, and a reader further up must stay there.
    #[gpui_kit::test]
    fn new_lines_join_the_others_and_only_the_end_follows_them(cx: &mut TestAppContext) {
        let (window, view, _) = open(cx, model(0..100));
        let more = |lines: std::ops::Range<u64>| json!({"more": true, "lines": lines.map(line).collect::<Vec<_>>()});
        cx.update_window(window.into(), |_, window, cx| {
            window.render_frame(cx);
            let follows = |cx: &gpui_kit::App| !view.read(cx).scroller.read(cx).is_scrolled_up();
            assert!(follows(cx), "it opens on the newest line");
            view.update(cx, |view, cx| view.update_model(more(100..102), window, cx));
            window.render_frame(cx);
            assert!(follows(cx));
            assert_eq!(view.read(cx).scroller.read(cx).item_count(), 102);
            view.update(cx, |view, cx| {
                view.scroller.update(cx, |scroller, cx| {
                    scroller.scroll_to_item(10, cx);
                });
                view.update_model(more(102..105), window, cx);
            });
            window.render_frame(cx);
            assert!(!follows(cx), "the reader was further up");
            let top = |cx: &gpui_kit::App| view.read(cx).scroller.read(cx).logical_scroll_top().item_ix;
            assert_eq!(top(cx), 10, "the same line on top");
            // A page left open lets go of the oldest lines, and says so.
            view.update(cx, |view, cx| view.update_model(more(105..MOST as u64 + 1), window, cx));
            window.render_frame(cx);
            let view = view.read(cx);
            assert_eq!((view.lines.len(), view.older), (KEPT, (MOST + 1 - KEPT) as u64));
            assert_eq!(view.scroller.read(cx).item_count(), KEPT);
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn a_choice_asks_for_other_lines(cx: &mut TestAppContext) {
        let (window, view, asked) = open(cx, model(0..5));
        cx.run_until_parked();
        assert!(asked.borrow().is_empty(), "showing what came asks for nothing");
        cx.update_window(window.into(), |_, window, cx| {
            window.render_frame(cx);
            let search = view.read(cx).search.clone();
            search.update(cx, |input, cx| input.focus(window, cx));
            window.input("twitch", cx);
        })
        .unwrap();
        cx.run_until_parked();
        assert_eq!(asked.borrow().last().unwrap().search, "twitch");
        for (at, what) in ["session", "source", "level"].into_iter().enumerate() {
            cx.update_window(window.into(), |_, window, cx| {
                let view = view.read(cx);
                let state = [&view.session, &view.source, &view.level][at].entity_id();
                next_choice(window, state, cx);
            })
            .unwrap();
            cx.run_until_parked();
            let last = asked.borrow().last().unwrap().clone();
            match what {
                "session" => assert_eq!(last.view["session"], "17"),
                "source" => assert_eq!(last.view["source"], "kick"),
                _ => assert_eq!(last.level, 2),
            }
            assert_eq!(last.search, "twitch", "the rest stays");
        }
    }

    #[gpui_kit::test]
    fn coming_back_to_the_page_restores_what_was_picked(cx: &mut TestAppContext) {
        let mut before = model(0..5);
        (before["search"], before["level"], before["source"]) = (json!("twitch"), json!(2), json!("kick"));
        let (window, view, asked) = open(cx, before);
        cx.update_window(window.into(), |_, window, cx| {
            window.render_frame(cx);
            let view = view.read(cx);
            assert_eq!(view.search.read(cx).value(), "twitch");
            assert_eq!(view.level.read(cx).selected_index(cx), Some(IndexPath::new(2)));
            assert_eq!(view.source.read(cx).selected_index(cx), Some(IndexPath::new(1)));
        })
        .unwrap();
        cx.run_until_parked();
        assert!(asked.borrow().is_empty());
    }

    #[gpui_kit::test]
    fn problems_are_stepped_through_and_their_surroundings_shown(cx: &mut TestAppContext) {
        let (window, view, asked) = open(cx, model(0..100));
        cx.update_window(window.into(), |_, window, cx| {
            window.render_frame(cx);
            let step = |forward: bool, cx: &mut gpui_kit::App| {
                view.update(cx, |view, cx| view.go_to_problem(forward, cx));
                view.read(cx).marked
            };
            assert_eq!(step(false, cx), Some(93));
            assert_eq!(step(false, cx), Some(83));
            assert_eq!(step(true, cx), Some(93));
            assert_eq!(step(true, cx), Some(93), "there is no later one");
            window.render_frame(cx);
            window.click(("log-around", 93u64), cx);
        })
        .unwrap();
        cx.run_until_parked();
        let last = asked.borrow().last().unwrap().clone();
        assert_eq!((last.level, last.view["around"].as_u64()), (0, Some(93)));
        // The line stays in sight, and the next choice goes back to the newest.
        let mut around = model(80..100);
        (around["level"], around["around"]) = (json!(0), json!(93));
        cx.update_window(window.into(), |_, window, cx| {
            view.update(cx, |view, cx| view.update_model(around, window, cx));
            window.render_frame(cx);
            assert_eq!(view.read(cx).marked, Some(93));
            view.update(cx, |view, cx| view.ask(|filter| filter.level = 1, cx));
        })
        .unwrap();
        cx.run_until_parked();
        assert!(asked.borrow().last().unwrap().view["around"].is_null());
    }

    #[test]
    fn words_are_found_whatever_their_case() {
        assert_eq!(found("Kick: a kick", "KICK"), [0..4, 8..12]);
        assert_eq!(found("não", "ã"), [1..3]);
        assert!(found("a", "").is_empty());
    }
}

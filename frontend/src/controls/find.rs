//! Finding a channel: a search box, the channels that match with their picture, followers
//! and whether they are live, as the platforms' own sites show them, and "Use my own channel". A link or an
//! @name typed in the box works too (for what can't be searched). The core supplies the model (`finder`),
//! searches (`StreamerzSearchChannels`) and reads the pick (`<platform>.set_channel`, `.own_channel`).
use super::form::footer_button;
use super::images::{Pictures, MAX_PENDING};
use super::slot::Slot;
use crate::send;
use crate::theme::{CONTROL_HEIGHT, FONT_CAPTION, LINE_CAPTION, SPACE_LG, SPACE_MD, SPACE_SM, SPACE_XS};
use gpui_kit::base::actions::Confirm;
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    input::{Input, InputEvent, InputState},
    ActiveTheme, Disableable, Icon, Sizable,
};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use serde_json::{json, Value};
use std::collections::HashSet;

/// How long typing rests before the search is asked.
const REST: std::time::Duration = std::time::Duration::from_millis(350);
const BATCH: usize = 64;
const REMEMBERED: usize = 512;

pub struct Finder {
    model: Value,
    /// Where the answers to its requests come back, as an id prefix.
    route: String,
    input: Entity<InputState>,
    /// Holds the keyboard after a click on a row, so Enter still reaches the finder.
    focus: FocusHandle,
    rows: Vec<Value>,
    selected: Option<usize>,
    /// What the list says when it has no rows (type to search, searching, nothing found, an error).
    status: String,
    /// The number of the latest search: an older answer is dropped.
    asked: u64,
    images: Pictures,
    confirmed: bool,
    search_task: Option<Task<()>>,
    buttons_view: Entity<Slot<Self>>,
    _subscriptions: Vec<Subscription>,
}

impl Finder {
    pub fn new(model: Value, route: String, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let placeholder = model["placeholder"].as_str().unwrap_or_default().to_owned();
        let typed = model["typed"].as_str().unwrap_or_default().to_owned();
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(placeholder)
                .default_value(typed)
        });
        let subscriptions = vec![cx.subscribe_in(&input, window, |finder, _, event: &InputEvent, _, cx| {
            if matches!(event, InputEvent::Change) {
                finder.typed(cx);
            }
        })];
        let status = model["labels"]["empty"].as_str().unwrap_or_default().to_owned();
        let buttons_view = Slot::new(|finder, _, cx| finder.buttons(cx).into_any_element(), cx);
        let images = Pictures::new(format!("{route}:find-images"), BATCH, REMEMBERED, MAX_PENDING);
        let mut finder = Self {
            model,
            route,
            input,
            focus: cx.focus_handle(),
            rows: Vec::new(),
            selected: None,
            status,
            asked: 0,
            images,
            confirmed: false,
            search_task: None,
            buttons_view,
            _subscriptions: subscriptions,
        };
        // A channel already set is searched at once, so its row is there to see.
        finder.typed(cx);
        finder
    }

    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        self.input.update(cx, |input, cx| input.focus(window, cx));
    }

    fn label(&self, key: &str) -> String {
        self.model["labels"][key].as_str().unwrap_or_default().to_owned()
    }

    fn platform(&self) -> String {
        self.model["platform"].as_str().unwrap_or_default().to_owned()
    }

    /// The box changed: search what it holds once typing rests.
    fn typed(&mut self, cx: &mut Context<Self>) {
        self.asked += 1;
        self.search_task = None;
        let number = self.asked;
        let query = self.input.read(cx).value().trim().to_owned();
        if self.model["searchable"] != true {
            cx.notify();
            return;
        }
        self.selected = None;
        if query.is_empty() {
            self.rows.clear();
            self.images.clear_pending();
            self.status = self.label("empty");
            cx.notify();
            return;
        }
        cx.notify();
        self.search_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(REST).await;
            let _ = this.update(cx, |finder, cx| {
                if finder.asked != number {
                    return;
                }
                finder.status = finder.label("searching");
                send(
                    json!({"request": "StreamerzSearchChannels", "platform": finder.platform(), "query": query,
                    "id": format!("{}:find:{number}", finder.route)}),
                );
                cx.notify();
            });
        }));
    }

    /// The channels a search found (`number` is the search's; an older one's answer is dropped).
    pub fn found(&mut self, number: u64, value: Value, cx: &mut Context<Self>) {
        if number != self.asked {
            return;
        }
        if let Some(err) = crate::error::StreamerzError::from_response(&value) {
            self.rows.clear();
            self.images.clear_pending();
            self.selected = None;
            let text = err.summary_line();
            let mut chars = text.chars();
            self.status = chars
                .next()
                .map(|first| first.to_uppercase().chain(chars).collect())
                .unwrap_or_default();
        } else {
            self.rows = value["channels"].as_array().cloned().unwrap_or_default();
            self.selected = (!self.rows.is_empty()).then_some(0);
            self.status = if self.rows.is_empty() {
                self.label("none")
            } else {
                String::new()
            };
            self.images.clear_pending();
            let urls: Vec<String> = self
                .rows
                .iter()
                .filter_map(|row| row["picture"].as_str().map(str::to_owned))
                .collect();
            self.images.want_all(urls.iter().map(String::as_str));
            self.images.ask();
        }
        cx.notify();
    }

    /// Pictures that are on disk now (the core says when it has downloaded the others).
    pub fn images(&mut self, value: &Value, cx: &mut Context<Self>) {
        let rows = &self.rows;
        self.images.apply(value, || {
            rows.iter()
                .filter_map(|row| row["picture"].as_str().map(str::to_owned))
                .collect::<HashSet<_>>()
        });
        cx.notify();
    }

    /// The core downloaded pictures: ask for the ones still missing.
    pub fn images_arrived(&mut self) {
        self.images.arrived();
    }

    #[cfg(all(test, feature = "test-support"))]
    fn images_request(&self) -> Option<Value> {
        self.images
            .request_for(self.rows.iter().filter_map(|row| row["picture"].as_str()))
    }

    /// The handle that OK would submit right now (selected row, else typed handle/link).
    fn picked_handle(&self, cx: &App) -> Option<String> {
        self.selected
            .and_then(|at| self.rows.get(at))
            .and_then(|row| row["handle"].as_str())
            .map(str::to_owned)
            .or_else(|| Some(self.input.read(cx).value().trim().to_owned()).filter(|typed| !typed.is_empty()))
    }

    /// OK: the channel picked, else what was typed (a link or an @name); nothing to read, nothing done.
    fn confirm(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.confirmed {
            return;
        }
        let Some(picked) = self.picked_handle(cx) else { return };
        self.confirmed = true;
        send(json!({"request": "StreamerzCoreAction", "domain": "accounts",
            "action": format!("{}.set_channel", self.platform()), "itemId": picked, "id": format!("{}:act", self.route)}));
        crate::controls::dialog::dismiss(window, cx);
    }

    fn own(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.confirmed {
            return;
        }
        self.confirmed = true;
        send(json!({"request": "StreamerzCoreAction", "domain": "accounts",
            "action": format!("{}.own_channel", self.platform()), "id": format!("{}:act", self.route)}));
        crate::controls::dialog::dismiss(window, cx);
    }

    /// The finder's buttons, for its dialog's footer: "Use my own channel" apart, Cancel and OK at the right.
    fn buttons(&self, cx: &mut Context<Self>) -> Div {
        let own = Button::new("find-own")
            .h(px(CONTROL_HEIGHT))
            .icon(Icon::empty().path("icons/user.svg"))
            .label(self.label("own"));
        let own = footer_button(own, cx, |finder: &mut Self, window, cx| finder.own(window, cx)).into_any_element();
        let typed = !self.input.read(cx).value().trim().is_empty();
        let cancel = Button::new("find-cancel")
            .h(px(CONTROL_HEIGHT))
            .label(self.label("cancel"));
        let ok = Button::new("find-ok")
            .h(px(CONTROL_HEIGHT))
            .primary()
            .label(self.label("ok"))
            .disabled(self.selected.is_none() && !typed);
        let right = div()
            .flex()
            .gap(px(SPACE_SM))
            .child(footer_button(cancel, cx, |_: &mut Self, window, cx| {
                crate::controls::dialog::dismiss(window, cx)
            }))
            .child(footer_button(ok, cx, |finder: &mut Self, window, cx| {
                finder.confirm(window, cx)
            }));
        super::dialog::footer(Some(own), right, cx)
    }

    pub fn buttons_view(&self) -> Entity<Slot<Self>> {
        self.buttons_view.clone()
    }
}

impl Render for Finder {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let muted = theme.muted_foreground;
        let header = div()
            .flex()
            .items_center()
            .gap(px(SPACE_SM))
            .px(px(SPACE_MD))
            .text_size(px(FONT_CAPTION))
            .line_height(px(LINE_CAPTION))
            .font_weight(FontWeight::BOLD)
            .text_color(muted)
            .child(div().w(px(24.)).flex_shrink_0())
            .child(div().flex_1().min_w_0().child(self.label("channel")))
            .child(div().w(px(120.)).flex_shrink_0().child(self.label("followers")))
            .child(div().w(px(56.)).flex_shrink_0());
        let mut list = div()
            .id("find-rows")
            .h(px(super::dialog::fit_height(280., 140., 300., window)))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.border)
            .bg(theme.table);
        if self.rows.is_empty() {
            list = list.child(
                div()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .px(px(SPACE_LG))
                    .text_color(muted)
                    // A long message (an error) wraps inside the list, centred.
                    .child(div().w_full().text_center().child(self.status.clone())),
            );
        }
        for (at, row) in self.rows.iter().enumerate() {
            let selected = self.selected == Some(at);
            let picture = row["picture"].as_str().and_then(|url| self.images.get(url)).cloned();
            list = list.child(
                div()
                    .id(("find-row", at))
                    .test_support()
                    .flex()
                    .items_center()
                    .gap(px(SPACE_SM))
                    .h(px(CONTROL_HEIGHT))
                    .px(px(SPACE_MD))
                    .flex_shrink_0()
                    .cursor_pointer()
                    .when(selected, |line| line.bg(theme.muted))
                    .hover(|line| line.bg(theme.muted.opacity(0.6)))
                    .child(match picture {
                        Some(file) => img(file)
                            .size(px(24.))
                            .rounded_full()
                            .flex_shrink_0()
                            .object_fit(ObjectFit::Cover)
                            .with_fallback(move || {
                                Icon::empty()
                                    .path("icons/circle-user-round.svg")
                                    .size(px(24.))
                                    .text_color(muted)
                                    .into_any_element()
                            })
                            .into_any_element(),
                        None => Icon::empty()
                            .path("icons/circle-user-round.svg")
                            .size(px(24.))
                            .text_color(muted)
                            .into_any_element(),
                    })
                    .child({
                        let name = row["name"].as_str().unwrap_or_default().to_owned();
                        let name_tip = name.clone();
                        div()
                            .id(SharedString::from(format!("find-name-{at}")))
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(name)
                            .when(!name_tip.is_empty(), |el| {
                                el.tooltip(move |window, cx| {
                                    gpui_kit::component::tooltip::Tooltip::new(name_tip.clone()).build(window, cx)
                                })
                            })
                    })
                    .child({
                        let detail = row["detail"].as_str().unwrap_or_default().to_owned();
                        let detail_tip = detail.clone();
                        div()
                            .id(SharedString::from(format!("find-detail-{at}")))
                            .w(px(120.))
                            .flex_shrink_0()
                            .truncate()
                            .text_color(muted)
                            .child(detail)
                            .when(!detail_tip.is_empty(), |el| {
                                el.tooltip(move |window, cx| {
                                    gpui_kit::component::tooltip::Tooltip::new(detail_tip.clone()).build(window, cx)
                                })
                            })
                    })
                    .child(div().w(px(56.)).flex_shrink_0().when(row["live"] == true, |live| {
                        live.flex()
                            .items_center()
                            .gap(px(SPACE_XS))
                            .text_color(theme.danger)
                            .child(div().size(px(7.)).rounded_full().bg(theme.danger))
                            .child(self.label("live"))
                    }))
                    // A click picks the row; a double click reads it.
                    .on_click(cx.listener(move |finder, event: &ClickEvent, window, cx| {
                        finder.selected = Some(at);
                        if event.click_count() > 1 {
                            finder.confirm(window, cx);
                        }
                        cx.notify();
                    })),
            );
        }
        let note = self.model["note"]
            .as_str()
            .filter(|note| !note.is_empty())
            .map(str::to_owned);
        div()
            .id("channel-finder")
            .track_focus(&self.focus)
            // Enter is OK. It stops here: the dialog would close itself with nothing picked, and the
            // finder's own close would then reach the dialog under it.
            .on_action(cx.listener(|finder, _: &Confirm, window, cx| finder.confirm(window, cx)))
            .flex()
            .flex_col()
            .gap(px(SPACE_SM))
            .child(Input::new(&self.input).small().min_h(px(CONTROL_HEIGHT)))
            .when(self.model["searchable"] == true, |column| {
                column.child(header).child(list)
            })
            .when_some(note, |column, note| {
                column.child(
                    div()
                        .text_size(px(FONT_CAPTION))
                        .line_height(px(LINE_CAPTION))
                        .text_color(muted)
                        .child(note),
                )
            })
    }
}

#[cfg(all(test, feature = "test-support"))]
mod tests {
    use super::Finder;
    use gpui_kit::component::WindowExt;
    use gpui_kit::test::{TestEventExt, TestWindowExt};
    use gpui_kit::{
        div, px, size, AppContext, Bounds, Entity, IntoElement, ParentElement, Render, Styled, TestAppContext, Window,
        WindowBounds, WindowOptions,
    };
    use serde_json::json;
    use std::{cell::Cell, rc::Rc};

    struct FinderHost(Entity<Finder>);
    impl Render for FinderHost {
        fn render(&mut self, _: &mut Window, _: &mut gpui_kit::Context<Self>) -> impl IntoElement {
            div().size_full().p_4().child(self.0.clone())
        }
    }

    #[gpui_kit::test]
    fn channel_finder_drops_stale_results_and_clears_on_empty_query(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::theme::apply(true, cx);
        });
        let model = json!({
            "platform": "twitch",
            "searchable": true,
            "placeholder": "Search channels",
            "typed": "",
            "labels": {
                "empty": "Type to search.",
                "searching": "Searching...",
                "none": "Nothing found.",
                "channel": "Channel",
                "followers": "Followers",
                "live": "LIVE",
                "own": "Use my own channel",
                "ok": "OK",
                "cancel": "Cancel"
            }
        });
        let slot: std::rc::Rc<std::cell::RefCell<Option<Entity<Finder>>>> =
            std::rc::Rc::new(std::cell::RefCell::new(None));
        let s = slot.clone();
        let window = cx.update(|cx| {
            let bounds = Bounds {
                origin: gpui_kit::Point::default(),
                size: size(px(640.), px(520.)),
            };
            let (window, _) = gpui_kit::open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    ..Default::default()
                },
                cx,
                move |window, cx| {
                    let finder = cx.new(|cx| Finder::new(model, "accounts".into(), window, cx));
                    *s.borrow_mut() = Some(finder.clone());
                    cx.new(|_| FinderHost(finder))
                },
            )
            .expect("open test window");
            window.downcast::<gpui_kit::base::Root>().expect("root window")
        });
        let finder = slot.borrow().clone().expect("finder created");

        cx.update_window(window.into(), |_, window, cx| {
            window.render_frame(cx);
            finder.update(cx, |finder, cx| finder.focus(window, cx));
            window.input("streamer", cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(window.into(), |_, window, cx| {
            let asked = finder.read(cx).asked;
            // Stale response with older search number is ignored.
            finder.update(cx, |finder, cx| {
                finder.found(
                    asked.saturating_sub(1),
                    json!({"channels": [{"handle": "old", "name": "Old"}]}),
                    cx,
                );
            });
            assert!(finder.read(cx).rows.is_empty());

            // Matching response populates rows and selects the first result.
            finder.update(cx, |finder, cx| {
                finder.found(
                    asked,
                    json!({"channels": [{"handle": "streamerz", "name": "Streamerz", "detail": "100"}]}),
                    cx,
                );
            });
            assert_eq!(finder.read(cx).rows.len(), 1);
            assert_eq!(finder.read(cx).selected, Some(0));

            // Pictures: the ones not on disk yet are asked for again only when the core says some arrived.
            finder.update(cx, |finder, cx| {
                finder.rows = vec![
                    json!({"handle": "a", "picture": "https://a/1.png"}),
                    json!({"handle": "b", "picture": "https://b/2.png"}),
                ];
                finder.images(&json!({"files": {"https://a/1.png": "/tmp/1.png"}}), cx);
            });
            let request = finder.read(cx).images_request().expect("one picture still missing");
            assert_eq!(request["urls"], json!(["https://b/2.png"]));
            assert_eq!(request["id"], "accounts:find-images");
            finder.update(cx, |finder, cx| {
                finder.images(&json!({"files": {"https://b/2.png": "/tmp/2.png"}}), cx);
            });
            assert!(finder.read(cx).images_request().is_none());
            finder.update(cx, |finder, cx| {
                finder.found(
                    asked,
                    json!({"channels": [{"handle": "streamerz", "name": "Streamerz", "detail": "100"}]}),
                    cx,
                );
            });

            // Clearing the query clears rows and restores the empty prompt.
            window.key_down("ctrl-a", false, cx);
            window.key_up("ctrl-a", cx);
            window.key_down("backspace", false, cx);
            window.key_up("backspace", cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(window.into(), |_, _, cx| {
            assert!(finder.read(cx).rows.is_empty());
            assert_eq!(finder.read(cx).selected, None);
            assert_eq!(finder.read(cx).status, "Type to search.");
        })
        .unwrap();
    }

    struct FinderWithButtons(Entity<Finder>);
    impl Render for FinderWithButtons {
        fn render(&mut self, _: &mut Window, cx: &mut gpui_kit::Context<Self>) -> impl IntoElement {
            div()
                .size_full()
                .p_4()
                .flex()
                .flex_col()
                .child(self.0.clone())
                .child(self.0.read(cx).buttons_view())
        }
    }

    #[gpui_kit::test]
    fn typing_new_query_clears_stale_selection_and_non_searchable_enables_ok(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::theme::apply(true, cx);
        });
        let make_model = |searchable: bool| {
            json!({
                "platform": "youtube",
                "searchable": searchable,
                "placeholder": "Handle or link",
                "typed": "",
                "labels": {
                    "empty": "Type to search.",
                    "searching": "Searching...",
                    "none": "Nothing found.",
                    "channel": "Channel",
                    "followers": "Followers",
                    "live": "LIVE",
                    "own": "Use my own channel",
                    "ok": "OK",
                    "cancel": "Cancel"
                }
            })
        };
        let slot: std::rc::Rc<std::cell::RefCell<Option<Entity<Finder>>>> =
            std::rc::Rc::new(std::cell::RefCell::new(None));
        let s = slot.clone();
        let searchable_model = make_model(true);
        let window = cx.update(|cx| {
            let bounds = Bounds {
                origin: gpui_kit::Point::default(),
                size: size(px(640.), px(520.)),
            };
            let (window, _) = gpui_kit::open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    ..Default::default()
                },
                cx,
                move |window, cx| {
                    let finder = cx.new(|cx| Finder::new(searchable_model, "accounts".into(), window, cx));
                    *s.borrow_mut() = Some(finder.clone());
                    cx.new(|_| FinderWithButtons(finder))
                },
            )
            .expect("open test window");
            window.downcast::<gpui_kit::base::Root>().expect("root window")
        });
        let finder = slot.borrow().clone().expect("finder created");

        cx.update_window(window.into(), |_, window, cx| {
            window.render_frame(cx);
            finder.update(cx, |finder, cx| finder.focus(window, cx));
            window.input("first", cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(window.into(), |_, window, cx| {
            let asked = finder.read(cx).asked;
            finder.update(cx, |finder, cx| {
                finder.found(
                    asked,
                    json!({"channels": [{"handle": "first_handle", "name": "First"}]}),
                    cx,
                );
            });
            assert_eq!(finder.read(cx).picked_handle(cx).as_deref(), Some("first_handle"));

            // Typing a new handle clears stale row selection so Enter picks what was typed.
            window.key_down("ctrl-a", false, cx);
            window.key_up("ctrl-a", cx);
            window.input("@second", cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(window.into(), |_, _, cx| {
            assert_eq!(finder.read(cx).selected, None);
            assert_eq!(finder.read(cx).picked_handle(cx).as_deref(), Some("@second"));
        })
        .unwrap();

        // Non-searchable finder: typing enables OK immediately via Slot observer.
        let slot2: std::rc::Rc<std::cell::RefCell<Option<Entity<Finder>>>> =
            std::rc::Rc::new(std::cell::RefCell::new(None));
        let s2 = slot2.clone();
        let non_searchable = make_model(false);
        let window2 = cx.update(|cx| {
            let bounds = Bounds {
                origin: gpui_kit::Point::default(),
                size: size(px(640.), px(520.)),
            };
            let (window, _) = gpui_kit::open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    ..Default::default()
                },
                cx,
                move |window, cx| {
                    let finder = cx.new(|cx| Finder::new(non_searchable, "accounts".into(), window, cx));
                    *s2.borrow_mut() = Some(finder.clone());
                    cx.new(|_| FinderWithButtons(finder))
                },
            )
            .expect("open test window");
            window.downcast::<gpui_kit::base::Root>().expect("root window")
        });
        let finder2 = slot2.borrow().clone().expect("finder2 created");
        cx.update_window(window2.into(), |_, window, cx| {
            window.render_frame(cx);
            assert_eq!(finder2.read(cx).picked_handle(cx), None);
            finder2.update(cx, |finder, cx| finder.focus(window, cx));
            window.input("@manual", cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(window2.into(), |_, window, cx| {
            window.render_frame(cx);
            assert_eq!(finder2.read(cx).picked_handle(cx).as_deref(), Some("@manual"));
            assert!(!finder2.read(cx).confirmed);
            // The footer's main action comes last (docs/UI.md, "Dialogs").
            let (cancel, ok) = (window.find("find-cancel").bounds(), window.find("find-ok").bounds());
            assert!(
                cancel.right() <= ok.left(),
                "Cancel {cancel:?} must come before OK {ok:?}"
            );
            window.click("find-ok", cx);
            assert!(finder2.read(cx).confirmed);
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn enter_is_ok_and_never_closes_the_dialog_under_the_finder(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::theme::apply(true, cx);
        });
        let model = json!({"platform": "twitch", "searchable": true, "typed": "",
            "labels": {"empty": "Type to search.", "own": "Own", "ok": "OK", "cancel": "Cancel"}});
        let window = cx.update(|cx| {
            let bounds = Bounds {
                origin: gpui_kit::Point::default(),
                size: size(px(640.), px(520.)),
            };
            let (window, _) = gpui_kit::open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    ..Default::default()
                },
                cx,
                |_, cx| cx.new(|_| gpui_kit::Empty),
            )
            .expect("open test window");
            window.downcast::<gpui_kit::base::Root>().expect("root window")
        });
        let under_closed = Rc::new(Cell::new(false));
        let finder_closed = Rc::new(Cell::new(false));
        let (under, closed) = (under_closed.clone(), finder_closed.clone());
        let finder = cx
            .update_window(window.into(), |_, window, cx| {
                window.open_dialog(cx, move |dialog, _, _| {
                    let under = under.clone();
                    dialog.child("Under").on_cancel(move |_, _, _| {
                        under.set(true);
                        true
                    })
                });
                let finder = cx.new(|cx| Finder::new(model, "accounts".into(), window, cx));
                let shown = finder.clone();
                window.open_dialog(cx, move |dialog, window, cx| {
                    let closed = closed.clone();
                    crate::controls::dialog::shell(dialog, "Find", 560., window, cx)
                        .child(crate::controls::dialog::body(shown.clone()))
                        .footer(shown.read(cx).buttons_view())
                        .on_cancel(move |_, _, _| {
                            closed.set(true);
                            true
                        })
                });
                let focus = finder.clone();
                window.defer(cx, move |window, cx| {
                    focus.update(cx, |finder, cx| finder.focus(window, cx));
                });
                finder
            })
            .unwrap();
        let settle = |cx: &mut TestAppContext| {
            cx.run_until_parked();
            cx.update_window(window.into(), |_, window, cx| window.render_frame(cx))
                .unwrap();
            cx.run_until_parked();
        };
        let enter = |cx: &mut TestAppContext| {
            cx.update_window(window.into(), |_, window, cx| {
                window.key_down("enter", false, cx);
                window.key_up("enter", cx);
            })
            .unwrap();
            settle(cx);
        };
        settle(cx);

        // Nothing typed or picked: OK is disabled, and Enter does nothing.
        enter(cx);
        assert!(!finder_closed.get() && !under_closed.get());
        cx.update_window(window.into(), |_, _, cx| assert!(!finder.read(cx).confirmed))
            .unwrap();

        // A click on a row takes the focus from the box: Enter still reads the row.
        cx.update_window(window.into(), |_, _, cx| {
            finder.update(cx, |finder, cx| {
                let asked = finder.asked;
                finder.found(asked, json!({"channels": [{"handle": "a", "name": "A"}]}), cx);
            })
        })
        .unwrap();
        settle(cx);
        cx.update_window(window.into(), |_, window, cx| window.click(("find-row", 0usize), cx))
            .unwrap();
        settle(cx);
        enter(cx);
        cx.update_window(window.into(), |_, window, cx| {
            assert!(finder.read(cx).confirmed);
            assert!(window.has_active_dialog(cx), "the dialog under it stays");
        })
        .unwrap();
        assert!(finder_closed.get(), "the finder closes");
        assert!(!under_closed.get(), "the dialog under it is not dismissed");
    }
}

//! Click order: a press goes to the topmost thing under the pointer, and only to it (docs/UI.md, Click
//! order). GPUI hands a press to every element under the pointer that listens, from the front back, until
//! one stops it; and a panel that closes "on a press outside" measures its own rectangle, not what is in
//! front of it. These keep one press to one thing everywhere.
use gpui_kit::{div, App, Div, InteractiveElement, MouseButton, MouseDownEvent, Styled, Window};

/// Something that sits over or inside another thing that takes clicks: a line's hover bar over the
/// sender's name, a button in a table row that selects on a click and edits on a double click.
pub trait OnTop: InteractiveElement + Sized {
    /// A press on it (its buttons included) stops here: what is under or around it never also acts.
    /// For what shows only on hover, where `occlude` would hide it (its own row stops being hovered) and
    /// keep blocking while hidden. The right button still reaches the row, for its menu.
    fn keeps_presses(self) -> Self {
        self.on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Middle, |_, _, cx| cx.stop_propagation())
    }
}

impl<E: InteractiveElement> OnTop for E {}

/// The layer under a floating panel (the Ask AI bubble) that closes it on a press anywhere else. Put it
/// before the panel: the panel, its open menus and dialogs are in front of it, so a press on them never
/// lands here, even where a menu hangs past the panel's edge. A press that does land here still reaches
/// the page under it.
pub fn dismiss_layer(on_dismiss: impl Fn(&mut Window, &mut App) + 'static) -> Div {
    div()
        .absolute()
        .inset_0()
        .on_any_mouse_down(move |_: &MouseDownEvent, window, cx| on_dismiss(window, cx))
}

#[cfg(all(test, feature = "test-support"))]
mod tests {
    use super::{dismiss_layer, OnTop};
    use gpui_kit::test::TestWindowExt;
    use gpui_kit::{
        anchored, deferred, div, point, px, size, AppContext, Bounds, Context, InteractiveElement, IntoElement,
        ParentElement, Render, StatefulInteractiveElement, Styled, TestAppContext, TestSupportExt, Window,
        WindowBounds, WindowHandle, WindowOptions,
    };
    use std::{cell::Cell, rc::Rc};

    #[derive(Clone, Default)]
    struct Hits {
        name: Rc<Cell<u32>>,
        reply: Rc<Cell<u32>>,
        page: Rc<Cell<u32>>,
        item: Rc<Cell<u32>>,
        dismissed: Rc<Cell<u32>>,
    }

    fn count(cell: &Rc<Cell<u32>>) -> impl Fn(&gpui_kit::ClickEvent, &mut Window, &mut gpui_kit::App) + 'static {
        let cell = cell.clone();
        move |_, _, _| cell.set(cell.get() + 1)
    }

    /// A chat line: the sender's name opens their card; the hover bar over it holds Reply.
    struct Line(Hits);
    impl Render for Line {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size_full().child(
                div()
                    .id("line")
                    .group("line")
                    .relative()
                    .w(px(300.))
                    .h(px(40.))
                    .child(
                        div()
                            .id("name")
                            .test_support()
                            .size_full()
                            .on_click(count(&self.0.name)),
                    )
                    .child(
                        div()
                            .absolute()
                            .top_0()
                            .right_0()
                            .invisible()
                            .group_hover("line", |style| style.visible())
                            .keeps_presses()
                            .child(
                                div()
                                    .id("reply")
                                    .test_support()
                                    .size(px(24.))
                                    .on_click(count(&self.0.reply)),
                            ),
                    ),
            )
        }
    }

    /// A floating panel that closes on a press outside, with a menu hanging past its edge.
    struct Panel(Hits);
    impl Render for Panel {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let dismissed = self.0.dismissed.clone();
            div()
                .size_full()
                .child(
                    div()
                        .id("page")
                        .test_support()
                        .size_full()
                        .on_click(count(&self.0.page)),
                )
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .child(dismiss_layer(move |_, _| dismissed.set(dismissed.get() + 1)))
                        .child(
                            div()
                                .absolute()
                                .left(px(100.))
                                .top(px(100.))
                                .size(px(200.))
                                .occlude()
                                .child(deferred(
                                    anchored().position(point(px(150.), px(290.))).child(
                                        div()
                                            .id("item")
                                            .test_support()
                                            .occlude()
                                            .w(px(120.))
                                            .h(px(30.))
                                            .on_click(count(&self.0.item)),
                                    ),
                                )),
                        ),
                )
        }
    }

    fn open<V: Render>(cx: &mut TestAppContext, view: impl FnOnce() -> V + 'static) -> WindowHandle<V> {
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::theme::apply(true, cx);
            let bounds = Bounds {
                origin: gpui_kit::Point::default(),
                size: size(px(800.), px(600.)),
            };
            cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    ..Default::default()
                },
                |_, cx| cx.new(|_| view()),
            )
            .expect("open test window")
        })
    }

    #[gpui_kit::test]
    fn a_press_on_a_hover_bar_never_reaches_the_name_under_it(cx: &mut TestAppContext) {
        let hits = Hits::default();
        let shown = hits.clone();
        let window = open(cx, move || Line(shown));
        cx.update_window(window.into(), |_, window, cx| {
            window.click("reply", cx);
            assert_eq!(
                (hits.reply.get(), hits.name.get()),
                (1, 0),
                "Reply also opened the card"
            );
            // Off the bar, the name still takes its click.
            window.click_at("name", point(px(20.), px(20.)), cx);
            assert_eq!((hits.reply.get(), hits.name.get()), (1, 1));
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn a_menu_past_a_panels_edge_takes_its_click_and_the_panel_stays(cx: &mut TestAppContext) {
        let hits = Hits::default();
        let shown = hits.clone();
        let window = open(cx, move || Panel(shown));
        cx.update_window(window.into(), |_, window, cx| {
            window.click("item", cx);
            assert_eq!(
                (hits.item.get(), hits.dismissed.get()),
                (1, 0),
                "the menu's click closed the panel"
            );
            // A press on the page closes it, and the page still gets its click.
            window.click_at("page", point(px(20.), px(20.)), cx);
            assert_eq!((hits.dismissed.get(), hits.page.get()), (1, 1));
        })
        .unwrap();
    }

    /// The Ask AI bubble as it is: the toolkit's dropdown at its foot, the dismiss layer under it.
    struct Bubble(Hits);
    impl Render for Bubble {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            use gpui_kit::component::button::{Button, ButtonVariants};
            use gpui_kit::component::menu::{DropdownMenu, PopupMenuItem};
            let (dismissed, item) = (self.0.dismissed.clone(), self.0.item.clone());
            div()
                .size_full()
                .child(dismiss_layer(move |_, _| dismissed.set(dismissed.get() + 1)))
                .child(
                    div()
                        .absolute()
                        .left(px(400.))
                        .top(px(100.))
                        .w(px(300.))
                        .h(px(400.))
                        .occlude()
                        .child(
                            div()
                                .id("mode")
                                .test_support()
                                .absolute()
                                .bottom(px(8.))
                                .left(px(8.))
                                .child(
                                    Button::new("mode-button")
                                        .ghost()
                                        .label("Confirm changes")
                                        .dropdown_menu_with_anchor(gpui_kit::Anchor::BottomLeft, move |menu, _, _| {
                                            let item = item.clone();
                                            menu.item(
                                                PopupMenuItem::element(|_, _| {
                                                    div().id("apply").test_support().w(px(120.)).h(px(20.))
                                                })
                                                .on_click(move |_, _, _| item.set(item.get() + 1)),
                                            )
                                        }),
                                ),
                        ),
                )
        }
    }

    #[gpui_kit::test]
    fn the_toolkit_dropdown_in_a_floating_panel_picks_and_the_panel_stays(cx: &mut TestAppContext) {
        let hits = Hits::default();
        let shown = hits.clone();
        let window = open(cx, move || Bubble(shown));
        cx.update_window(window.into(), |_, window, cx| {
            window.click("mode", cx);
            window.render_frame(cx);
            assert!(
                window.find("apply").bounds().size.width > px(0.),
                "the menu didn't open"
            );
            window.click("apply", cx);
            assert_eq!((hits.item.get(), hits.dismissed.get()), (1, 0));
        })
        .unwrap();
    }
}

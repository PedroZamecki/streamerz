//! The button stays alive while enabled. No view requests until the chat opens.
use super::*;
pub(super) fn status_color(status: &Value) -> Option<&'static str> {
    match field(status, "state") {
        "working" => Some("busy"),
        "asking" => Some("attention"),
        "done" => Some("up"),
        "failed" => Some("down"),
        "waiting" => Some("standby"),
        _ => None,
    }
}
pub(super) const BUTTON: f32 = 44.;
pub(super) const INSET: f32 = 12.;
pub(super) const BOTTOM: f32 = 52.;
pub(super) const GAP: f32 = 8.;
/// At rest it is in the bottom bar, where it covers nothing of the page.
pub const DOCKED: f32 = 34.;
const BAR: f32 = CONTROL_HEIGHT + 2. * SPACE_SM;

#[derive(Default)]
pub struct AiLauncher {
    pub drawer: Option<Entity<AiDrawer>>,
    anchor: Option<Point<f32>>,
    press: Option<Press>,
    pub(crate) status: Value,
    pub(super) panel: Size<f32>,
    pub(super) resize: Option<resize::Resize>,
}

struct Press {
    pointer: Point<Pixels>,
    button: Point<Pixels>,
    dragged: bool,
}

impl Press {
    fn moved(&mut self, position: Point<Pixels>) -> Option<Point<Pixels>> {
        let delta = position - self.pointer;
        self.dragged |= f32::from(delta.x).powi(2) + f32::from(delta.y).powi(2) >= 25.;
        self.dragged.then(|| self.button + delta)
    }
}

/// The range of top-left positions, excluding the bottom bar.
fn travel(viewport: Size<Pixels>) -> Point<f32> {
    point(
        (f32::from(viewport.width) - BUTTON - INSET * 2.).max(0.),
        (f32::from(viewport.height) - BUTTON - INSET - BOTTOM).max(0.),
    )
}

fn anchor(position: Point<Pixels>, viewport: Size<Pixels>) -> Point<f32> {
    let span = travel(viewport);
    let ratio = |p: Pixels, max: f32| ((f32::from(p) - INSET) / max.max(1.)).clamp(0., 1.);
    point(ratio(position.x, span.x), ratio(position.y, span.y))
}

fn button_position(anchor: Option<Point<f32>>, viewport: Size<Pixels>) -> Point<Pixels> {
    let span = travel(viewport);
    match anchor {
        Some(ratio) => point(
            px(INSET + (span.x * ratio.x).round()),
            px(INSET + (span.y * ratio.y).round()),
        ),
        None => point(
            viewport.width - px(crate::theme::PAGE_PAD_X + DOCKED),
            viewport.height - px((BAR + DOCKED) / 2.),
        ),
    }
}

/// Where the chat hangs from: the button, or the bottom bar's edge above it.
fn chat_corner(anchor: Option<Point<f32>>, viewport: Size<Pixels>) -> Point<Pixels> {
    let at = button_position(anchor, viewport);
    match anchor {
        Some(_) => at,
        None => point(at.x + px(DOCKED - BUTTON), viewport.height - px(BOTTOM)),
    }
}

impl AiLauncher {
    pub fn docked(&self) -> bool {
        self.anchor.is_none()
    }

    pub fn set_status(&mut self, status: &Value, cx: &mut Context<Self>) {
        if status.is_object() && self.status != *status {
            self.status = status.clone();
            cx.notify();
        }
    }

    fn move_button(&mut self, position: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(position) = self.press.as_mut().and_then(|press| press.moved(position)) {
            let viewport = window.viewport_size();
            // Let go over the bottom bar, it goes back to its place there.
            let next = (position.y + px(BUTTON / 2.) < viewport.height - px(BAR)).then(|| anchor(position, viewport));
            if next != self.anchor {
                if next.is_some() != self.anchor.is_some() {
                    // The bottom bar keeps room for it, or doesn't.
                    window.refresh();
                }
                self.anchor = next;
                cx.notify();
            }
        }
    }

    fn release(&mut self, event: &MouseUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.press.is_none() {
            return;
        }
        self.move_button(event.position, window, cx);
        if self.press.take().is_some_and(|press| !press.dragged) {
            window.dispatch_action(Box::new(crate::ToggleAssistant), cx);
        }
        cx.stop_propagation();
        cx.notify();
    }
}

impl Render for AiLauncher {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let viewport = window.viewport_size();
        let at = button_position(self.anchor, viewport);
        let open = self.drawer.is_some();
        let surface = cx.theme().background;
        let accent = cx.theme().primary;
        let state = status_color(&self.status);
        let tooltip = if state.is_some() {
            format!("{}\n{}", tr("ai.ask_tooltip"), field(&self.status, "text"))
        } else {
            tr("ai.ask_tooltip").to_owned()
        };
        let mut layer = div().absolute().inset_0();
        if let Some(drawer) = &self.drawer {
            let layout = resize::Layout::new(chat_corner(self.anchor, viewport), viewport, self.panel);
            let bounds = layout.bounds;
            // A press outside closes it, but not one on its own menus where they hang past its edge.
            layer = layer
                .child(layer::dismiss_layer(|window, cx| {
                    if !window.has_active_dialog(cx) {
                        window.dispatch_action(Box::new(crate::ToggleAssistant), cx);
                    }
                }))
                .child(
                    div()
                        .absolute()
                        .left(bounds.origin.x)
                        .top(bounds.origin.y)
                        .w(bounds.size.width)
                        .h(bounds.size.height)
                        .occlude()
                        .rounded(px(12.))
                        .shadow_lg()
                        .child(AiDrawer::surface(drawer, bounds.size, cx))
                        .children(self.handles(layout, cx)),
                );
        }
        let fab = div()
            .id("ask-ai")
            .test_support()
            .role(Role::Button)
            .aria_label(tr("ai.ask"))
            .absolute()
            .left(at.x)
            .top(at.y)
            .size(px(if self.docked() { DOCKED } else { BUTTON }))
            .occlude()
            .cursor_pointer()
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .border_1()
            .border_color(if open { accent } else { cx.theme().border })
            .when(!self.docked(), |fab| fab.shadow_md())
            .bg(if open { accent } else { surface })
            .text_color(if open {
                cx.theme().primary_foreground
            } else {
                cx.theme().foreground
            })
            .hover(move |style| style.border_color(accent))
            .tooltip(tip::tip(tooltip, true))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    // Out of the bar it is bigger, around the same middle.
                    let grows = px(if this.docked() { (BUTTON - DOCKED) / 2. } else { 0. });
                    this.press = Some(Press {
                        pointer: event.position,
                        button: at - point(grows, grows),
                        dragged: false,
                    });
                    cx.notify();
                }),
            )
            .on_mouse_up(MouseButton::Left, cx.listener(Self::release))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::release))
            .on_click(|event, window, cx| {
                if !matches!(event, ClickEvent::Mouse(_)) {
                    window.dispatch_action(Box::new(crate::ToggleAssistant), cx);
                }
            })
            .child(
                Icon::empty()
                    .path("icons/sparkles.svg")
                    .size(px(if self.docked() { 16. } else { 20. })),
            )
            .when_some(state, |fab, state| {
                fab.child(
                    div()
                        .absolute()
                        .right(px(if self.docked() { 0. } else { 4. }))
                        .bottom(px(if self.docked() { 0. } else { 4. }))
                        .size(px(12.))
                        .rounded_full()
                        .border_2()
                        .border_color(surface)
                        .bg(crate::theme::health(state, cx)),
                )
            });
        layer
            .child(fab)
            .when_some(self.resize, |layer, resize| layer.child(self.capture(resize, cx)))
            .when(self.press.is_some(), |layer| {
                // Capture motion across the page only while the primary button is down.
                layer.child(
                    div()
                        .absolute()
                        .inset_0()
                        .occlude()
                        .cursor(CursorStyle::ClosedHand)
                        .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, window, cx| {
                            if event.pressed_button == Some(MouseButton::Left) {
                                this.move_button(event.position, window, cx);
                            } else {
                                this.press = None;
                                cx.notify();
                            }
                        })),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use super::{anchor, button_position, chat_corner, Press, BAR, BOTTOM, BUTTON, DOCKED, GAP, INSET};
    use gpui_kit::{point, px, size};

    #[test]
    fn a_five_pixel_move_commits_to_a_drag_even_if_the_pointer_returns() {
        let mut press = Press {
            pointer: point(px(30.), px(40.)),
            button: point(px(20.), px(20.)),
            dragged: false,
        };
        assert_eq!(press.moved(point(px(34.), px(42.))), None);
        assert_eq!(press.moved(point(px(33.), px(44.))), Some(point(px(23.), px(24.))));
        assert_eq!(press.moved(press.pointer), Some(press.button));
    }

    #[test]
    fn dragging_outside_the_window_and_resizing_keep_the_button_in_reach() {
        let wide = size(px(1280.), px(820.));
        let narrow = size(px(620.), px(760.));
        for viewport in [wide, narrow] {
            // Docked: inside the bottom bar, with the chat right above it.
            let at = button_position(None, viewport);
            assert!(at.y >= viewport.height - px(BAR) && at.y + px(DOCKED) <= viewport.height);
            assert!(at.x + px(DOCKED) <= viewport.width);
            let chat = super::resize::Layout::new(chat_corner(None, viewport), viewport, Default::default()).bounds;
            assert_eq!(chat.bottom(), viewport.height - px(BOTTOM + GAP));
            assert_eq!(chat.right(), at.x + px(DOCKED));
        }
        let start = point(px(962.), px(318.));
        let relative = anchor(start, wide);
        for viewport in [wide, narrow, wide] {
            let min = point(px(INSET), px(INSET));
            let max = point(
                viewport.width - px(INSET + BUTTON),
                viewport.height - px(BOTTOM + BUTTON),
            );
            for (p, expected) in [(point(px(-900.), px(-700.)), min), (point(px(4000.), px(5000.)), max)] {
                assert_eq!(button_position(Some(anchor(p, viewport)), viewport), expected);
            }
            let at = button_position(Some(relative), viewport);
            assert!((min.x..=max.x).contains(&at.x) && (min.y..=max.y).contains(&at.y));
            if viewport == wide {
                assert_eq!(at, start);
            }
        }
    }

    #[test]
    fn the_chat_clears_the_button_and_bottom_bar_at_every_corner_and_in_the_middle() {
        for viewport in [size(px(1280.), px(820.)), size(px(620.), px(760.))] {
            for rx in [0., 0.5, 1.] {
                for ry in [0., 0.5, 1.] {
                    let at = button_position(Some(point(rx, ry)), viewport);
                    let chat = super::resize::Layout::new(at, viewport, Default::default()).bounds;
                    assert!(chat.left() >= px(INSET) && chat.right() <= viewport.width - px(INSET));
                    assert!(chat.top() >= px(INSET) && chat.bottom() <= viewport.height - px(BOTTOM));
                    assert!(
                        chat.right() <= at.x - px(GAP)
                            || chat.left() >= at.x + px(BUTTON + GAP)
                            || chat.bottom() <= at.y - px(GAP)
                            || chat.top() >= at.y + px(BUTTON + GAP)
                    );
                    if ry != 0.5 {
                        // Up to 480 by 680, leaving the button and the bottom bar clear.
                        let (w, h) = (f32::from(viewport.width), f32::from(viewport.height));
                        let want = size(px((w - 32.).clamp(300., 480.)), px((h - 180.).clamp(340., 680.)));
                        assert_eq!(chat.size, want);
                        if rx == 0. {
                            assert_eq!(chat.left(), at.x);
                        } else if rx == 1. {
                            assert_eq!(chat.right(), at.x + px(BUTTON));
                        }
                        if ry == 0. {
                            assert_eq!(chat.top(), at.y + px(BUTTON + GAP));
                        } else {
                            assert_eq!(chat.bottom(), at.y - px(GAP));
                        }
                    }
                }
            }
        }
    }
}

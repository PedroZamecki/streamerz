//! The button stays alive while enabled. No view requests until the chat opens.
use super::*;
use gpui_kit::{canvas, ease_out_quint, Animation, AnimationExt, PathBuilder};
use std::time::Duration;
#[cfg(target_os = "linux")]
use {
    crate::controls::moving::{paint, present_again, seen, Sprite, Takes},
    std::{sync::Arc, time::Instant},
};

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
/// What the button shows instead of its own icon once there is something to see or answer.
fn status_icon(state: &str) -> Option<&'static str> {
    match state {
        "asking" => Some("icons/message-circle-question.svg"),
        "done" => Some("icons/check.svg"),
        "failed" => Some("icons/triangle-alert.svg"),
        "waiting" => Some("icons/clock.svg"),
        _ => None,
    }
}

/// How often the ring moves where each step draws the window.
const RING_FPS: f32 = 10.;
const RING: f32 = 2.;
/// How long a turn takes, and how much of the button's edge it fills.
const TURN: Duration = Duration::from_secs(2);
const PART: f32 = 0.3;

/// The ring as a picture that changes by itself (`controls::moving`), with the button's own fill inside it: the
/// window draws nothing while it turns.
#[cfg(target_os = "linux")]
struct Ring {
    sprite: Sprite,
    /// The state's, the button's border and its fill.
    colours: [Hsla; 3],
    /// The button with no ring.
    base: Vec<u8>,
    /// Each pixel of the edge: where it is, how much of it the ring covers, and how far around.
    edge: Vec<(usize, f32, f32)>,
    began: Instant,
}

#[cfg(target_os = "linux")]
impl Ring {
    /// A step of it, and how often one is made when nobody sees it.
    const STEP: Duration = Duration::from_millis(50);
    const HIDDEN: Duration = Duration::from_millis(500);

    /// `size` pixels wide, `scale` to a point.
    fn new(size: u32, scale: f32, colours: [Hsla; 3]) -> Self {
        let [_, border, fill] = [colours[0], colours[2].blend(colours[1]), colours[2]].map(Self::tone);
        let (mut base, mut edge) = (vec![], vec![]);
        let radius = size as f32 / 2.;
        for at in 0..size * size {
            let (x, y) = ((at % size) as f32 + 0.5 - radius, (at / size) as f32 + 0.5 - radius);
            let depth = radius - x.hypot(y);
            // How much of the pixel is on this side of a circle `line` deep.
            let past = |line: f32| (depth - line + 0.5).clamp(0., 1.);
            // The round corners are cut where it is painted: it covers everything.
            base.extend(Self::mix(border, fill, past(scale)));
            let ring = 1. - past(RING * scale);
            if past(0.) > 0. && ring > 0. {
                edge.push((at as usize * 4, ring, x.atan2(-y) / std::f32::consts::TAU));
            }
        }
        Self {
            sprite: Sprite::new(size, size),
            colours,
            base,
            edge,
            began: Instant::now(),
        }
    }

    fn tone(colour: Hsla) -> [u8; 4] {
        let c = Rgba::from(colour);
        [c.b, c.g, c.r, 1.].map(|part| (part * 255.).round() as u8)
    }

    fn mix(from: [u8; 4], to: [u8; 4], much: f32) -> [u8; 4] {
        std::array::from_fn(|i| (f32::from(from[i]) + (f32::from(to[i]) - f32::from(from[i])) * much).round() as u8)
    }

    /// The button with the ring `turn` (0 to 1) of the way around, brightest where it is going.
    fn pixels(&self, turn: f32) -> Vec<u8> {
        let tone = Self::tone(self.colours[0]);
        let mut out = self.base.clone();
        for (at, much, angle) in &self.edge {
            let along = (angle - turn).rem_euclid(1.);
            if along < PART {
                let pixel = &mut out[*at..*at + 4];
                let before = [pixel[0], pixel[1], pixel[2], pixel[3]];
                pixel.copy_from_slice(&Self::mix(before, tone, much * along / PART));
            }
        }
        out
    }

    fn step(&self) -> Takes {
        let turn = self.began.elapsed().as_secs_f32() / TURN.as_secs_f32();
        self.sprite.show(self.pixels(turn.fract()))
    }
}

/// A part of the button's edge in the state's colour, `turn` (0 to 1) of the way around.
fn ring(turn: f32, colour: Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let radius = f32::from(bounds.size.width) / 2. - RING / 2.;
            let middle = bounds.center();
            let at = |part: f32| {
                let angle = (turn + part) * std::f32::consts::TAU;
                middle + point(px(radius * angle.sin()), px(-radius * angle.cos()))
            };
            let mut path = PathBuilder::stroke(px(RING));
            path.move_to(at(0.));
            path.arc_to(point(px(radius), px(radius)), px(0.), false, true, at(PART));
            if let Ok(path) = path.build() {
                window.paint_path(path, colour);
            }
        },
    )
    // Over the button's own border.
    .absolute()
    .inset(px(-1.))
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
    #[cfg(target_os = "linux")]
    ring: Option<Ring>,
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

    /// Its ring turns by itself: the page behind stays as last drawn.
    pub fn moves(&self) -> bool {
        field(&self.status, "state") == "working"
    }

    pub fn set_status(&mut self, status: &Value, cx: &mut Context<Self>) {
        if status.is_object() && self.status != *status {
            self.status = status.clone();
            cx.notify();
        }
    }

    /// The ring's picture, which turns by itself from here until the work ends.
    #[cfg(target_os = "linux")]
    fn turning(&mut self, size: u32, scale: f32, colours: [Hsla; 3], cx: &mut Context<Self>) -> Arc<RenderImage> {
        let old = self
            .ring
            .take_if(|ring| (ring.sprite.width, ring.colours) != (size, colours));
        let turns = old.is_some() || self.ring.is_some();
        let began = old.map(|old| {
            old.sprite.let_go(cx);
            old.began
        });
        let ring = self.ring.get_or_insert_with(|| Ring::new(size, scale, colours));
        ring.began = began.unwrap_or(ring.began);
        ring.step();
        let image = ring.sprite.image.clone();
        if !turns {
            cx.spawn(async move |this, cx| {
                while let Ok(Some(wait)) = this.update(cx, |this, cx| this.turn(cx)) {
                    cx.background_executor().timer(wait).await;
                }
            })
            .detach();
        }
        image
    }

    /// The ring's next step, and how long until the one after it.
    #[cfg(target_os = "linux")]
    fn turn(&mut self, cx: &mut Context<Self>) -> Option<Duration> {
        if !self.moves() || cx.reduce_motion() {
            self.ring.take()?.sprite.let_go(cx);
            cx.notify();
            return None;
        }
        let ring = self.ring.as_ref()?;
        if !seen(&ring.sprite.image, 0) {
            return Some(Ring::HIDDEN);
        }
        if ring.step() == Takes::Present {
            present_again(cx);
        }
        Some(Ring::STEP)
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
        let colour = status_color(&self.status).map(|state| crate::theme::health(state, cx));
        let tooltip = if colour.is_some() {
            format!("{}\n{}", tr("ai.ask_tooltip"), field(&self.status, "text"))
        } else {
            tr("ai.ask_tooltip").to_owned()
        };
        // The ring that turns by itself, where it can.
        #[cfg(target_os = "linux")]
        let ring_picture = colour.filter(|_| self.moves() && !cx.reduce_motion()).map(|colour| {
            let scale = window.scale_factor();
            let size = (if self.docked() { DOCKED } else { BUTTON } * scale).round() as u32;
            let fill = if open { accent } else { surface };
            self.turning(size, scale, [colour, cx.theme().border, fill], cx)
        });
        #[cfg(not(target_os = "linux"))]
        let ring_picture = None::<()>;
        let turns = ring_picture.is_some();
        // Under the icon, over the button's own fill and border.
        #[cfg(target_os = "linux")]
        let ring_layer = ring_picture.map(|image| {
            canvas(
                |_, _, _| (),
                move |bounds, _, window, _| paint(&image, bounds, Corners::all(bounds.size.width / 2.), window),
            )
            .absolute()
            .inset(px(-1.))
        });
        #[cfg(not(target_os = "linux"))]
        let ring_layer = ring_picture.map(|_| div());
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
            .border_color(match colour {
                _ if open => accent,
                Some(colour) if !self.moves() => colour,
                _ => cx.theme().border,
            })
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
            .children(ring_layer)
            .child({
                let state = field(&self.status, "state").to_owned();
                let size = px(if self.docked() { 16. } else { 20. });
                let icon = Icon::empty().size(size);
                match status_icon(&state) {
                    // Fades in once, so the change is seen.
                    Some(path) => div()
                        .flex()
                        .child(
                            icon.path(path)
                                .when_some(colour.filter(|_| !open), |icon, colour| icon.text_color(colour)),
                        )
                        .with_animation(
                            SharedString::from(format!("ask-ai-{state}")),
                            Animation::new(Duration::from_millis(250)).with_easing(ease_out_quint()),
                            |icon, shown| icon.opacity(shown),
                        )
                        .into_any_element(),
                    None => icon.path("icons/sparkles.svg").into_any_element(),
                }
            })
            .when_some(colour.filter(|_| self.moves() && !turns), |fab, colour| {
                fab.child(div().absolute().inset_0().with_animation(
                    "ask-ai-ring",
                    Animation::new(TURN).repeat().with_max_fps(RING_FPS),
                    move |edge, turn| edge.child(ring(turn, colour)),
                ))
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
    use gpui_kit::{point, px, size, AssetSource};

    #[test]
    fn every_state_worth_a_look_has_its_own_icon_and_working_has_the_ring() {
        let launcher = |state: &str| super::AiLauncher {
            status: serde_json::json!({"state": state}),
            ..Default::default()
        };
        assert!(launcher("working").moves() && super::status_icon("working").is_none());
        let states = ["asking", "done", "failed", "waiting"];
        let icons: std::collections::HashSet<_> = states.iter().map(|s| super::status_icon(s).unwrap()).collect();
        assert_eq!(icons.len(), states.len());
        for icon in icons {
            assert!(crate::assets::Assets.load(icon).unwrap().is_some(), "{icon}");
        }
        assert!(states.iter().all(|s| !launcher(s).moves()) && !launcher("idle").moves());
        assert!(super::status_icon("idle").is_none());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_ring_goes_around_the_edge_and_covers_everything() {
        let [tone, border, fill] = [gpui_kit::red(), gpui_kit::blue(), gpui_kit::black()];
        let ring = super::Ring::new(40, 1., [tone, border, fill]);
        // How red the edge is at the top, right, bottom and left.
        let around = |turn: f32| {
            let pixels = ring.pixels(turn);
            assert!(pixels.as_chunks::<4>().0.iter().all(|pixel| pixel[3] == 255));
            assert_eq!(
                pixels[(20 * 40 + 20) * 4..][..4],
                [0, 0, 0, 255],
                "the middle is the button's"
            );
            [(20, 0), (39, 20), (20, 39), (0, 20)].map(|(x, y)| pixels[(y * 40 + x) * 4 + 2])
        };
        let [top, right, bottom, left] = around(0.);
        assert!(
            right > 150 && [top, bottom, left].iter().all(|side| *side < 50),
            "{top} {right} {bottom} {left}"
        );
        assert!(around(0.25)[2] > 150 && around(0.5)[3] > 150 && around(0.75)[0] > 150);
    }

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

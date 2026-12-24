//! Keep the two edges nearest the launcher fixed while resizing.
use super::{
    launcher::{BOTTOM, BUTTON, GAP, INSET},
    *,
};

#[derive(Clone, Copy)]
pub(super) struct Layout {
    pub bounds: Bounds<Pixels>,
    left: bool,
    up: bool,
    limit: Size<f32>,
}

fn fit(request: f32, automatic: f32, min: f32, available: f32) -> f32 {
    (if request > 0. { request } else { automatic })
        .max(min)
        .min(available.max(0.))
}

impl Layout {
    pub fn new(button: Point<Pixels>, viewport: Size<Pixels>, panel: Size<f32>) -> Self {
        let (w, h) = (f32::from(viewport.width), f32::from(viewport.height));
        let (x, y) = (f32::from(button.x), f32::from(button.y));
        let left = x + BUTTON / 2. >= w / 2.;
        let above = y - GAP - INSET;
        let below = h - BOTTOM - y - BUTTON - GAP;
        let up = above > below;
        let side = if left {
            x - GAP - INSET
        } else {
            w - INSET - x - BUTTON - GAP
        };
        // Prefer a full-height panel beside a centrally placed launcher when it fits.
        // The chosen side depends on the anchor, never the current drag distance.
        let auto_h = (h - 180.).clamp(380., 680.);
        let beside = above.max(below) < auto_h && side >= 340.;
        let limit = size(
            if beside { side } else { w - 2. * INSET },
            if beside { h - BOTTOM - INSET } else { above.max(below) },
        );
        let width = fit(panel.width, (w - 32.).clamp(340., 480.), 340., limit.width);
        let height = fit(panel.height, auto_h, 380., limit.height);
        let x = match (beside, left) {
            (true, true) => x - GAP - width,
            (true, false) => x + BUTTON + GAP,
            (false, true) => x + BUTTON - width,
            (false, false) => x,
        }
        .clamp(INSET, (w - width - INSET).max(INSET));
        let y = match (beside, up) {
            (true, true) => y + BUTTON - height,
            (true, false) => y,
            (false, true) => y - GAP - height,
            (false, false) => y + BUTTON + GAP,
        }
        .clamp(INSET, (h - height - BOTTOM).max(INSET));
        Self {
            bounds: Bounds::new(point(px(x), px(y)), size(px(width), px(height))),
            left,
            up,
            limit,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Resize {
    start: Point<Pixels>,
    layout: Layout,
    horizontal: bool,
    vertical: bool,
    cursor: CursorStyle,
}
impl Resize {
    fn moved(self, position: Point<Pixels>) -> Size<f32> {
        let delta = position - self.start;
        let l = self.layout;
        let axis = |length: Pixels, change: Pixels, enabled: bool, negative: bool| {
            f32::from(length)
                + if !enabled {
                    0.
                } else if negative {
                    -f32::from(change)
                } else {
                    f32::from(change)
                }
        };
        size(
            fit(
                axis(l.bounds.size.width, delta.x, self.horizontal, l.left).max(1.),
                0.,
                340.,
                l.limit.width,
            ),
            fit(
                axis(l.bounds.size.height, delta.y, self.vertical, l.up).max(1.),
                0.,
                380.,
                l.limit.height,
            ),
        )
    }
}

impl AiLauncher {
    pub fn close(&mut self) {
        self.drawer = None;
        self.resize = None;
    }

    pub fn sync_panel(&mut self, drawer: &Entity<AiDrawer>, cx: &mut Context<Self>) {
        let panel = &drawer.read(cx).model["panel"];
        if self.resize.is_some() || !panel.is_object() {
            return;
        }
        let next = size(
            panel["w"].as_f64().unwrap_or_default() as f32,
            panel["h"].as_f64().unwrap_or_default() as f32,
        );
        if next != self.panel {
            self.panel = next;
            cx.notify();
        }
    }
    fn save(&self) {
        if self.drawer.is_some() {
            send(
                json!({"request":"StreamerzCoreAction","domain":"ai_assistant","action":"panel",
                "value":{"w":self.panel.width.round() as u32,"h":self.panel.height.round() as u32},
                "id":"assistant-act:panel"}),
            );
        }
    }

    pub(super) fn handles(&self, layout: Layout, cx: &mut Context<Self>) -> [Div; 3] {
        let handle = |horizontal: bool, vertical: bool| {
            let corner = horizontal && vertical;
            let edge = if corner { px(16.) } else { px(7.) };
            let cursor = match (horizontal, vertical) {
                (true, false) => CursorStyle::ResizeLeftRight,
                (false, true) => CursorStyle::ResizeUpDown,
                _ if layout.left == layout.up => CursorStyle::ResizeUpLeftDownRight,
                _ => CursorStyle::ResizeUpRightDownLeft,
            };
            div()
                .absolute()
                .occlude()
                .cursor(cursor)
                .when(horizontal, |e| {
                    e.w(edge)
                        .when(layout.left, |e| e.left(px(-3.)))
                        .when(!layout.left, |e| e.right(px(-3.)))
                })
                .when(vertical, |e| {
                    e.h(edge)
                        .when(layout.up, |e| e.top(px(-3.)))
                        .when(!layout.up, |e| e.bottom(px(-3.)))
                })
                .when(!horizontal, |e| e.left(px(8.)).right(px(8.)))
                .when(!vertical, |e| e.top(px(8.)).bottom(px(8.)))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        if event.click_count == 2 {
                            this.resize = None;
                            this.panel = Size::default();
                            this.save();
                        } else {
                            this.resize = Some(Resize {
                                start: event.position,
                                layout,
                                horizontal,
                                vertical,
                                cursor,
                            });
                        }
                        cx.notify();
                    }),
                )
        };
        [handle(true, false), handle(false, true), handle(true, true)]
    }
    pub(super) fn capture(&self, resize: Resize, cx: &mut Context<Self>) -> Div {
        div()
            .absolute()
            .inset_0()
            .occlude()
            .cursor(resize.cursor)
            .on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
                if event.pressed_button != Some(MouseButton::Left) {
                    this.resize = None;
                    cx.notify();
                    return;
                }
                let next = resize.moved(event.position);
                if next != this.panel {
                    this.panel = next;
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseUpEvent, _, cx| {
                    cx.stop_propagation();
                    this.resize = None;
                    if event.position != resize.start {
                        this.panel = resize.moved(event.position);
                        this.save();
                    }
                    cx.notify();
                }),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{point, px, size, Bounds, Layout, BOTTOM, BUTTON, INSET};
    #[test]
    fn manual_sizes_stay_inside_the_window_and_clear_of_the_button() {
        for viewport in [size(px(620.), px(640.)), size(px(1320.), px(850.))] {
            for x in 0..=10 {
                for y in 0..=10 {
                    let p = point(
                        px(INSET) + (viewport.width - px(2. * INSET + BUTTON)) * (x as f32 / 10.),
                        px(INSET) + (viewport.height - px(INSET + BOTTOM + BUTTON)) * (y as f32 / 10.),
                    );
                    for requested in [1., 6000.] {
                        let b = Layout::new(p, viewport, size(requested, requested)).bounds;
                        assert!(b.left() >= px(INSET) && b.right() <= viewport.width - px(INSET));
                        assert!(b.top() >= px(INSET) && b.bottom() <= viewport.height - px(BOTTOM));
                        assert!(!b.intersects(&Bounds::new(p, size(px(BUTTON), px(BUTTON)))));
                    }
                }
            }
        }
    }
}

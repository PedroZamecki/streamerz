//! What moves by itself on the Stream page (OBS's picture, the sound levels) is painted in two layers of
//! its own, under and over the page, at the places the page left for it. A new picture then redraws only
//! that: the page, which costs far more, is shown as last drawn (`app::page_body`).
//!
//! On Linux not even that is drawn again: what moves is an image whose texture changes by itself, and the
//! window presents the scene it has (`gpui_wgpu::external`, `feed::present_again`).
use super::*;
use std::cell::RefCell;

#[derive(Clone)]
pub(super) enum Show {
    /// The mat behind the pictures: the page's own would cover them.
    Mat(Hsla),
    Picture(Entity<StagePicture>),
    Meter(Entity<Vu>),
}

struct Place {
    bounds: Bounds<Pixels>,
    clip: ContentMask<Pixels>,
    show: Show,
}

/// The height of a meter: a bar for each side, and the gap between them.
#[cfg(target_os = "linux")]
const METER: f32 = 14.;

fn level_colours(cx: &App) -> [Hsla; 3] {
    ["up", "attention", "down"].map(|state| theme::health(state, cx))
}

/// The picture of an input's levels, as large as it shows on screen.
#[cfg(target_os = "linux")]
pub(super) struct Strip {
    pub image: Arc<RenderImage>,
    width: u32,
    height: u32,
    colours: [Hsla; 3],
}

/// What a bar shows at `at` (0 to 1): the part of the scale (0 to 2), and whether it is lit.
#[cfg(any(target_os = "linux", test))]
fn bar_at(at: f32, level: u8, peak: u8, marker: f32) -> (usize, bool) {
    let part = usize::from(at >= 0.67) + usize::from(at >= 0.85);
    let peak = f32::from(peak) / 255.;
    let lit = at < f32::from(level) / 255. || peak > 0. && at >= peak - marker && at < peak;
    (part, lit)
}

#[cfg(target_os = "linux")]
impl Strip {
    fn pixels(&self, levels: [u8; 4]) -> Vec<u8> {
        let row = self.width as usize * 4;
        let mut out = vec![0; row * self.height as usize];
        let tones = self.colours.map(|colour| {
            let c = Rgba::from(colour);
            [c.b, c.g, c.r].map(|part| (part * 255.).round() as u8)
        });
        let scale = self.height as f32 / METER;
        for (side, [level, peak]) in levels.as_chunks::<2>().0.iter().enumerate() {
            let mut bar = Vec::with_capacity(row);
            for x in 0..self.width {
                let at = (x as f32 + 0.5) / self.width as f32;
                let (part, lit) = bar_at(at, *level, *peak, 2. * scale / self.width as f32);
                bar.extend(tones[part]);
                bar.push(if lit { 255 } else { 56 });
            }
            let top = (side as f32 * 8. * scale).round() as usize;
            let bottom = ((side as f32 * 8. + 6.) * scale).round() as usize;
            for y in top..bottom.min(self.height as usize) {
                out[y * row..][..row].copy_from_slice(&bar);
            }
        }
        out
    }

    /// Shows these levels. None when they are the ones it shows, else whether presenting is enough.
    fn show(&self, levels: [u8; 4]) -> Option<bool> {
        use gpui_wgpu::external::{draw, Drawn};
        match draw(self.image.id, self.pixels(levels)) {
            Drawn::Same => None,
            drawn => Some(drawn == Drawn::Live),
        }
    }
}

#[cfg(target_os = "linux")]
fn paint_meter(meter: &Entity<Vu>, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
    let scale = window.scale_factor();
    let device = |length: f32| ((length * scale).round() as u32).clamp(1, 4096);
    let (width, height) = (device(bounds.size.width.into()), device(METER));
    let colours = level_colours(cx);
    let (image, old) = meter.update(cx, |vu, _| {
        let fits = |s: &Strip| (s.width, s.height, s.colours) == (width, height, colours);
        let old = vu.1.take_if(|s| !fits(s));
        let strip = vu.1.get_or_insert_with(|| {
            let image = feed::blank(width, height);
            gpui_wgpu::external::offer_pixels(image.id, width, height);
            Strip {
                image,
                width,
                height,
                colours,
            }
        });
        strip.show(vu.0);
        (strip.image.clone(), old)
    });
    feed::let_go(old.into_iter().map(|s| s.image).collect(), cx);
    let bounds = Bounds::new(bounds.origin, size(bounds.size.width, px(METER)));
    let _ = window.paint_image(bounds, bounds, Corners::default(), image, 0, false);
}

#[cfg(not(target_os = "linux"))]
fn paint_meter(meter: &Entity<Vu>, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
    let colors = level_colours(cx);
    let w = f32::from(bounds.size.width);
    for (i, [mag, peak]) in meter.read(cx).0.as_chunks::<2>().0.iter().enumerate() {
        let y = bounds.origin.y + px(i as f32 * 8.);
        let bar = |a: f32, b: f32| Bounds::new(point(bounds.origin.x + px(a), y), size(px(b - a), px(6.)));
        let end = w * f32::from(*mag) / 255.;
        let marker = w * f32::from(*peak) / 255.;
        for ((lo, hi), color) in [(0., 0.67), (0.67, 0.85), (0.85, 1.)].into_iter().zip(colors) {
            let (x, r) = (lo * w, hi * w);
            window.paint_quad(fill(bar(x, r), color.opacity(0.22)));
            if end > x {
                window.paint_quad(fill(bar(x, end.min(r)), color));
            }
            if marker > x && marker <= r {
                window.paint_quad(fill(bar((marker - 2.).max(0.), marker), color));
            }
        }
    }
}

/// An input's meter: its picture goes with it.
pub(super) fn meter(cx: &mut App) -> Entity<Vu> {
    cx.new(|_cx: &mut Context<Vu>| {
        #[cfg(target_os = "linux")]
        _cx.on_release(|vu, cx| feed::let_go(vu.1.take().into_iter().map(|s| s.image).collect(), cx))
            .detach();
        Vu::default()
    })
}

/// One layer, and the places the page left for it when it was last laid out.
#[derive(Default)]
pub(crate) struct Live(Rc<RefCell<Vec<Place>>>);

impl Render for Live {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let places = self.0.clone();
        // Read while painting: the page is laid out by then, in this same frame.
        canvas(
            |_, _, _| (),
            move |_, _, window, cx| {
                for Place { bounds, clip, show } in places.borrow().iter() {
                    window.with_content_mask(Some(*clip), |window| match show {
                        Show::Mat(colour) => {
                            window.paint_quad(fill(*bounds, *colour).corner_radii(px(SPACE_SM)));
                        }
                        Show::Picture(picture) => {
                            if let Some(image) = picture.read(cx).image.clone() {
                                let _ = window.paint_image(*bounds, *bounds, Corners::default(), image, 0, false);
                            }
                        }
                        Show::Meter(meter) => paint_meter(meter, *bounds, window, cx),
                    });
                }
            },
        )
        .absolute()
        .inset_0()
    }
}

impl Live {
    /// Leaves a place, filling its parent, where `show` appears.
    pub(super) fn place(&self, show: Show) -> impl IntoElement {
        let places = self.0.clone();
        canvas(
            move |bounds, window, _| {
                places.borrow_mut().push(Place {
                    bounds,
                    clip: window.content_mask(),
                    show,
                });
            },
            |_, _, _, _| (),
        )
        .absolute()
        .inset_0()
    }
}

impl Sections {
    /// The layers under and over the page, on the Stream page.
    pub(crate) fn layers(&mut self, cx: &mut Context<Self>) -> Option<[Entity<Live>; 2]> {
        self.model["studio"].is_object().then(|| {
            self.studio
                .layers
                .get_or_insert_with(|| std::array::from_fn(|_| cx.new(|_| Live::default())))
                .clone()
        })
    }

    /// Something on the page moves by itself now.
    pub(crate) fn is_live(&self) -> bool {
        !self.studio.pictures.is_empty() || self.studio.meter_ticket.is_some()
    }

    /// The page is laid out again: it leaves its places anew.
    pub(super) fn clear_places(&self, cx: &App) {
        for layer in self.studio.layers.iter().flatten() {
            layer.read(cx).0.borrow_mut().clear();
        }
    }

    /// Shows the new sound levels. True when the window only has to present them.
    pub(super) fn show_levels(&self, cx: &mut Context<Self>) -> bool {
        #[cfg(target_os = "linux")]
        {
            let mut live = false;
            for fader in self.studio.faders.values() {
                let vu = fader.meter.read(cx);
                // One not painted yet is painted with these levels.
                live |= vu.1.as_ref().and_then(|strip| strip.show(vu.0)) == Some(true);
            }
            live
        }
        #[cfg(not(target_os = "linux"))]
        {
            self.redraw_layer(true, cx);
            false
        }
    }

    #[cfg_attr(target_os = "linux", allow(dead_code))]
    pub(super) fn redraw_layer(&self, over: bool, cx: &mut Context<Self>) {
        if let Some(layers) = &self.studio.layers {
            layers[usize::from(over)].update(cx, |_, cx| cx.notify());
        }
    }

    #[cfg(test)]
    pub(crate) fn test_picture(&mut self, canvas: &str, scene: &str, cx: &mut Context<Self>) {
        let image = RenderImage::new(vec![image::Frame::new(image::RgbaImage::new(2, 2))]);
        self.show_picture(canvas, Arc::new(image), scene.into(), None, cx);
    }

    /// How many places the page left under and over it.
    #[cfg(test)]
    pub(crate) fn test_places(&self, cx: &App) -> [usize; 2] {
        let layers = self.studio.layers.as_ref().unwrap();
        [0, 1].map(|n| layers[n].read(cx).0.borrow().len())
    }
}

#[cfg(test)]
mod tests {
    use super::bar_at;

    #[test]
    fn a_meter_lights_up_to_its_level_and_marks_the_peak() {
        let bar = |level, peak| -> String {
            let at = |i| bar_at((i as f32 + 0.5) / 20., level, peak, 0.05);
            (0..20)
                .map(at)
                .map(|(part, lit)| ["gyr", "GYR"][usize::from(lit)].as_bytes()[part] as char)
                .collect()
        };
        assert_eq!(bar(0, 0), "gggggggggggggyyyyrrr");
        assert_eq!(bar(128, 204), "GGGGGGGGGGgggyyYyrrr");
        assert_eq!(bar(255, 255), "GGGGGGGGGGGGGYYYYRRR");
    }
}

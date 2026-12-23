//! What moves by itself on the Stream page (OBS's picture, the sound levels) is painted in two layers of
//! its own, under and over the page, at the places the page left for it. A new picture then redraws only
//! that: the page, which costs far more, is shown as last drawn (`app::page_body`).
//!
//! On Linux not even that is drawn again: what moves is an image whose texture changes by itself, and the
//! window presents the scene it has (`gpui_wgpu::external`, `controls::moving`).
use super::*;
use crate::controls::moving::paint;
#[cfg(target_os = "linux")]
use crate::controls::moving::{Sprite, Takes};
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

/// How much of a part's colour shows where no sound reaches.
const DIM: f32 = 0.22;

fn level_colours(cx: &App) -> [Hsla; 3] {
    ["up", "attention", "down"].map(|state| theme::health(state, cx))
}

/// A row of a level bar: a part of its scale each, as dim as with no sound and lit. A bar is copied from the
/// two, so a new level costs next to nothing.
#[cfg(any(target_os = "linux", test))]
struct Rows {
    dim: Vec<u8>,
    lit: Vec<u8>,
    /// How wide the mark at the peak is, in pixels.
    mark: usize,
}

#[cfg(any(target_os = "linux", test))]
impl Rows {
    /// Of these colours for the three parts, on `ground`. Nothing is see-through: what is behind it is not the
    /// page.
    fn new(width: usize, mark: usize, parts: [Hsla; 3], ground: Hsla) -> Self {
        let row = |opacity: f32| {
            let tones = parts.map(|colour| {
                let c = Rgba::from(ground.blend(colour.opacity(opacity)));
                [c.b, c.g, c.r, 1.].map(|part| (part * 255.).round() as u8)
            });
            let ends = [0.67, 0.85, 1.].map(|end: f32| (end * width as f32).round() as usize);
            let mut row = Vec::with_capacity(width * 4);
            for (tone, end) in tones.iter().zip(ends) {
                row.extend(tone.repeat(end - row.len() / 4));
            }
            row
        };
        Self {
            dim: row(DIM),
            lit: row(1.),
            mark,
        }
    }

    /// The bar of a level and a peak, both up to 255.
    fn bar(&self, level: u8, peak: u8) -> Vec<u8> {
        let at = |part: u8| self.dim.len() / 4 * usize::from(part) / 255 * 4;
        let (level, peak) = (at(level), at(peak));
        let mut bar = self.dim.clone();
        bar[..level].copy_from_slice(&self.lit[..level]);
        let mark = peak.saturating_sub(self.mark * 4)..peak;
        bar[mark.clone()].copy_from_slice(&self.lit[mark]);
        bar
    }
}

/// The picture of an input's levels, as large as it shows on screen.
#[cfg(target_os = "linux")]
pub(super) struct Strip {
    pub sprite: Sprite,
    /// Of its three parts, and of the card it is on.
    colours: [Hsla; 4],
    rows: Rows,
    /// Between the bars.
    ground: Vec<u8>,
}

#[cfg(target_os = "linux")]
impl Strip {
    fn new(width: u32, height: u32, colours: [Hsla; 4]) -> Self {
        let [low, middle, high, ground] = colours;
        let mark = (2. * height as f32 / METER).round() as usize;
        Self {
            sprite: Sprite::new(width, height),
            colours,
            rows: Rows::new(width as usize, mark, [low, middle, high], ground),
            ground: Rows::new(width as usize, 0, [ground; 3], ground).lit,
        }
    }

    fn pixels(&self, levels: [u8; 4]) -> Vec<u8> {
        let height = self.sprite.height;
        let scale = height as f32 / METER;
        let edge = |at: f32| ((at * scale).round() as usize).min(height as usize);
        let bars = levels
            .as_chunks::<2>()
            .0
            .iter()
            .map(|[level, peak]| self.rows.bar(*level, *peak));
        let mut out = Vec::with_capacity(self.ground.len() * height as usize);
        for (side, bar) in bars.enumerate() {
            let top = side as f32 * 8.;
            out.extend(bar.repeat(edge(top + 6.) - edge(top)));
            out.extend(self.ground.repeat(edge(top + 8.) - edge(top + 6.)));
        }
        out
    }

    /// Shows these levels.
    fn show(&self, levels: [u8; 4]) -> Takes {
        self.sprite.show(self.pixels(levels))
    }
}

#[cfg(target_os = "linux")]
fn paint_meter(meter: &Entity<Vu>, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
    let scale = window.scale_factor();
    let device = |length: f32| ((length * scale).round() as u32).clamp(1, 4096);
    let (width, height) = (device(bounds.size.width.into()), device(METER));
    let [low, middle, high] = level_colours(cx);
    let ground = cx.theme().background.blend(theme::row_surface(cx));
    let colours = [low, middle, high, ground];
    let (image, old) = meter.update(cx, |vu, _| {
        let fits = |s: &Strip| (s.sprite.width, s.sprite.height, s.colours) == (width, height, colours);
        let old = vu.1.take_if(|s| !fits(s));
        let strip = vu.1.get_or_insert_with(|| Strip::new(width, height, colours));
        strip.show(vu.0);
        (strip.sprite.image.clone(), old)
    });
    if let Some(old) = old {
        old.sprite.let_go(cx);
    }
    let bounds = Bounds::new(bounds.origin, size(bounds.size.width, px(METER)));
    paint(&image, bounds, Corners::default(), window);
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
            window.paint_quad(fill(bar(x, r), color.opacity(DIM)));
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
        _cx.on_release(|vu, cx| {
            if let Some(strip) = vu.1.take() {
                strip.sprite.let_go(cx);
            }
        })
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
                                paint(&image, *bounds, Corners::default(), window);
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
                live |= vu.1.as_ref().map(|strip| strip.show(vu.0)) == Some(Takes::Present);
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

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::Rows;

    #[test]
    fn a_meter_lights_up_to_its_level_and_marks_the_peak() {
        let parts = [0., 0.1, 0.2].map(|hue| gpui_kit::hsla(hue, 1., 0.5, 1.));
        let rows = Rows::new(20, 1, parts, gpui_kit::black());
        let look = |row: &[u8]| row.as_chunks::<4>().0.to_vec();
        let (dim, lit) = (look(&rows.dim), look(&rows.lit));
        assert_eq!((dim.len(), lit.len()), (20, 20));
        assert!(
            dim.iter().chain(&lit).all(|pixel| pixel[3] == 255),
            "nothing is see-through"
        );
        let parts: Vec<_> = lit.chunk_by(|a, b| a == b).map(<[_]>::len).collect();
        assert_eq!(parts, [13, 4, 3]);
        let bar = |level, peak| -> String {
            let bar = look(&rows.bar(level, peak));
            (0..20).map(|i| if bar[i] == lit[i] { '#' } else { '.' }).collect()
        };
        assert_eq!(bar(0, 0), "....................");
        assert_eq!(bar(128, 204), "##########.....#....");
        assert_eq!(bar(255, 255), "####################");
    }
}

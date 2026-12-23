//! What moves by itself on the Stream page (OBS's picture, the sound levels) is painted in two layers of
//! its own, under and over the page, at the places the page left for it. A new picture then redraws only
//! that: the page, which costs far more, is shown as last drawn (`app::page_body`).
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
                        Show::Meter(meter) => {
                            let levels = meter.read(cx).0;
                            paint_levels(levels, *bounds, window, cx);
                        }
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

    pub(super) fn redraw_layer(&self, over: bool, cx: &mut Context<Self>) {
        if let Some(layers) = &self.studio.layers {
            layers[usize::from(over)].update(cx, |_, cx| cx.notify());
        }
    }

    #[cfg(test)]
    pub(crate) fn test_picture(&mut self, canvas: &str, scene: &str, cx: &mut Context<Self>) {
        let image = RenderImage::new(vec![image::Frame::new(image::RgbaImage::new(2, 2))]);
        self.show_picture(canvas, Arc::new(image), scene.into(), &[], cx);
    }

    /// How many places the page left under and over it.
    #[cfg(test)]
    pub(crate) fn test_places(&self, cx: &App) -> [usize; 2] {
        let layers = self.studio.layers.as_ref().unwrap();
        [0, 1].map(|n| layers[n].read(cx).0.borrow().len())
    }
}

//! Pictures that change by themselves: OBS's own, the sound levels, the ring around the assistant's button.
//!
//! Each is an image painted once. After that a new picture of it doesn't draw the window: on Wayland the image is a
//! surface of its own that the desktop puts under the window, seen through a hole in it, and elsewhere on Linux a
//! texture the window presents again (`gpui_wgpu::external`). So whatever moves on its own belongs here, and
//! never in an animation of the toolkit, which draws the whole window for every step.
//!
//! What is behind such an image isn't the page: its pixels may not be see-through, but at rounded corners cut by
//! the `corners` it is painted with.
use gpui_kit::*;
#[cfg(target_os = "linux")]
use image::{Frame, RgbaImage};
use std::sync::Arc;

/// What a new picture takes to be seen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Takes {
    /// Nothing: its image is a surface of its own.
    Nothing,
    /// The window presents the scene it has: the picture is in the image on screen already.
    Present,
    /// The image is drawn in the window.
    Draw,
}

#[cfg(target_os = "linux")]
impl From<gpui_wgpu::external::Drawn> for Takes {
    fn from(drawn: gpui_wgpu::external::Drawn) -> Self {
        use gpui_wgpu::external::Drawn;
        match drawn {
            Drawn::Same | Drawn::Done => Self::Nothing,
            Drawn::Live => Self::Present,
            Drawn::Waiting => Self::Draw,
        }
    }
}

/// An image whose texture comes from elsewhere (`gpui_wgpu::external`): its own pixels are never read, so
/// their room is never really taken.
#[cfg(target_os = "linux")]
pub(crate) fn blank(width: u32, height: u32) -> Arc<RenderImage> {
    Arc::new(RenderImage::new(vec![Frame::new(RgbaImage::new(width, height))]))
}

/// Frees pictures no longer shown, and OBS's memory behind them. Later, as a window being drawn can't.
pub(crate) fn let_go(images: Vec<Arc<RenderImage>>, cx: &mut App) {
    if images.is_empty() {
        return;
    }
    cx.defer(move |cx| {
        for image in images {
            #[cfg(target_os = "linux")]
            gpui_wgpu::external::withdraw(image.id);
            cx.drop_image(image, None);
        }
    });
}

/// Has the window present the scene it already has: an image of it changed by itself.
pub(crate) fn present_again(cx: &mut App) {
    for window in cx.windows() {
        let _ = window.update(cx, |_, window, _| window.on_next_frame(|_, _| ()));
    }
}

/// The last change of an image was seen: the next is worth making. Never while its window is hidden.
#[cfg(target_os = "linux")]
pub(crate) fn seen(image: &RenderImage, file: usize) -> bool {
    gpui_wgpu::external::free(image.id, file)
}

/// A picture we draw ourselves (BGRA).
#[cfg(target_os = "linux")]
pub(crate) struct Sprite {
    pub image: Arc<RenderImage>,
    pub width: u32,
    pub height: u32,
}

/// Paints such an image in all of `bounds`.
pub(crate) fn paint(image: &Arc<RenderImage>, bounds: Bounds<Pixels>, corners: Corners<Pixels>, window: &mut Window) {
    let _ = window.paint_image(bounds, bounds, corners, image.clone(), 0, false);
}

#[cfg(target_os = "linux")]
impl Sprite {
    /// In pixels of the screen.
    pub fn new(width: u32, height: u32) -> Self {
        let image = blank(width, height);
        gpui_wgpu::external::offer_pixels(image.id, width, height);
        Self { image, width, height }
    }

    pub fn show(&self, pixels: Vec<u8>) -> Takes {
        gpui_wgpu::external::draw(self.image.id, pixels).into()
    }

    /// Frees it once no frame shows it.
    pub fn let_go(self, cx: &mut App) {
        let_go(vec![self.image], cx);
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::blank;
    use gpui_kit::{point, size, Bounds, DevicePixels, ScaledPixels};
    use gpui_wgpu::external::*;
    use std::sync::{Arc, Mutex};

    /// The place of a picture of 100 by 50 pixels.
    fn place(all: [f32; 4], clip: [f32; 4], scale: f32) -> Option<Place> {
        let area = |[x, y, wide, high]: [f32; 4]| {
            Bounds::new(
                point(ScaledPixels(x), ScaledPixels(y)),
                size(ScaledPixels(wide), ScaledPixels(high)),
            )
        };
        let tile = Bounds::new(
            point(DevicePixels(0), DevicePixels(0)),
            size(DevicePixels(100), DevicePixels(50)),
        );
        place_of(area(all), area(clip), tile, scale)
    }

    #[test]
    fn a_plane_fills_its_hole_and_shows_the_part_that_is_in_sight() {
        let window = [0., 0., 1000., 1000.];
        let whole = Place {
            at: [10, 20, 200, 100],
            part: [0., 0., 100., 50.],
        };
        assert_eq!(place([10., 20., 200., 100.], window, 1.), Some(whole));
        assert_eq!(
            place([20., 40., 400., 200.], window, 2.),
            Some(whole),
            "in the window's units"
        );
        let scrolled = Place {
            at: [10, 40, 200, 80],
            part: [0., 10., 100., 40.],
        };
        assert_eq!(
            place([10., 20., 200., 100.], [0., 40., 1000., 960.], 1.),
            Some(scrolled)
        );
        assert_eq!(place([10., -200., 200., 100.], window, 1.), None);
        assert_eq!(
            place([15., 15., 125., 62.5], window, 1.25).unwrap().at,
            [12, 12, 100, 50]
        );
        // Between two units it reaches under the window: a line of the desktop would show otherwise.
        let Place { at, part } = place([16., 15., 125., 62.5], window, 1.25).unwrap();
        assert_eq!(at, [12, 12, 101, 50]);
        assert!(part[0] < 0. && part[0] + part[2] > 100.);
    }

    #[test]
    fn a_part_never_leaves_the_picture_which_would_end_the_connection() {
        for part in [
            [-0.8, 0., 101., 50.],
            [99.999, 49.999, 5., 5.],
            [200., -90., 1., 1.],
            [30.1, 7.3, 0., 0.],
        ] {
            let [left, top, wide, high] = inside(part, (100, 50));
            assert!(left >= 0. && top >= 0. && wide > 0. && high > 0., "{part:?}");
            assert!(left + wide <= 100. && top + high <= 50., "{part:?}");
        }
        assert_eq!(inside([-0.8, 0., 101., 50.], (100, 50)), [0., 0., 100., 50.]);
    }

    /// What the platform was told. It shows nothing until it has a place.
    struct Fake(Arc<Mutex<Vec<String>>>, Option<Place>);

    impl Fake {
        fn told(&self, what: String) -> bool {
            self.0.lock().unwrap().push(what);
            self.1.is_some()
        }
    }

    impl Plane for Fake {
        fn turn(&mut self, slot: usize) -> bool {
            self.told(format!("file {slot}"))
        }
        fn draw(&mut self, pixels: &[u8]) -> bool {
            self.told(format!("pixels {}", pixels[0]))
        }
        fn ready(&mut self) {
            self.told("ready".into());
        }
        fn released(&mut self) {}
        fn free(&self, _: usize) -> bool {
            self.1.is_some()
        }
        fn mapped(&self) -> bool {
            self.1.is_some()
        }
        fn place(&mut self, place: Option<Place>) {
            self.1 = place;
        }
        fn raise(&self) {}
        fn follow(&mut self) {}
    }

    #[test]
    fn a_plane_takes_new_pictures_without_a_frame_of_the_window() {
        let id = blank(1, 1).id;
        offer_pixels(id, 1, 1);
        assert_eq!((hole(id), draw(id, vec![1; 4])), (None, Drawn::Waiting));
        cut(id);
        assert_eq!(
            hole(id),
            Some(false),
            "nothing is cut out before there is something to see through it"
        );
        assert_eq!(frame(id), Some(vec![255; 4]));
        assert_eq!(
            draw(id, vec![2; 4]),
            Drawn::Done,
            "out of sight, a new picture costs nothing"
        );
        assert!(!free(id, 0), "and none is asked for");

        let told = Arc::<Mutex<Vec<String>>>::default();
        let make = |content: Content| {
            let Content::Pixels { bytes, .. } = content else {
                panic!()
            };
            assert_eq!(bytes, [2; 4], "it starts with the newest");
            Some(Box::new(Fake(told.clone(), None)) as Box<dyn Plane>)
        };
        with_plane(id, make, |plane| {
            plane.place(place([0., 0., 1., 1.], [0., 0., 1., 1.], 1.))
        });
        assert_eq!((hole(id), free(id, 0)), (Some(true), true));
        assert_eq!((draw(id, vec![3; 4]), draw(id, vec![3; 4])), (Drawn::Done, Drawn::Same));
        assert_eq!(frame(id), None);
        ready(id);
        assert_eq!(*told.lock().unwrap(), ["pixels 3", "ready"]);

        withdraw(id);
        assert_eq!(
            Arc::strong_count(&told),
            2,
            "the window's last frame may still show its hole"
        );
        take_gone();
        assert_eq!(Arc::strong_count(&told), 1);
    }
}

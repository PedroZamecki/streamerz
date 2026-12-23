//! Pictures that change by themselves: OBS's own, the sound levels, the ring around the assistant's button.
//!
//! Each is an image painted once. After that a new picture of it doesn't draw the window: on Wayland the image is a
//! surface of its own that the desktop puts under the window, seen through a hole in it, and elsewhere on Linux a
//! texture the window presents again (`gpui_wgpu::external`). So whatever moves on its own belongs here, and
//! never in an animation of the toolkit, which draws the whole window for every step.
//!
//! An animation with frames of its own (an emote, a GIF) shows what is under it ([`play`]). Its surfaces, one for
//! each copy on the page, are over the window, and it is a texture while something of the window covers it.
//!
//! Behind the other kind there is the desktop, not the page: they are opaque, but at rounded corners cut by
//! the `corners` it is painted with.
use gpui_kit::*;
use std::sync::Arc;
#[cfg(target_os = "linux")]
use {
    super::picture::{clock, frame_at},
    image::{Frame, RgbaImage},
    std::cell::{Cell, RefCell},
    std::time::{Duration, Instant},
};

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

    /// One the page shows through, and which may be painted many times.
    fn see_through(width: u32, height: u32) -> Self {
        let image = blank(width, height);
        gpui_wgpu::external::offer_see_through(image.id, width, height);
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

/// A picture replaced again and again by newer ones, which the page may show through.
#[derive(Default)]
pub(crate) struct Newest {
    pub image: Option<Arc<RenderImage>>,
    #[cfg(target_os = "linux")]
    size: (u32, u32),
}

impl Newest {
    /// Whether the page has to be drawn with it.
    pub fn show(&mut self, picture: Arc<RenderImage>, cx: &mut App) -> bool {
        #[cfg(target_os = "linux")]
        if let Some(pixels) = picture.as_bytes(0).map(<[u8]>::to_vec) {
            let size = picture.size(0);
            let size = (size.width.0.max(1) as u32, size.height.0.max(1) as u32);
            if let Some(image) = self.image.as_ref().filter(|_| self.size == size) {
                let takes = Takes::from(gpui_wgpu::external::draw(image.id, pixels));
                if takes == Takes::Present {
                    present_again(cx);
                }
                return takes == Takes::Draw;
            }
            let sprite = Sprite::see_through(size.0, size.1);
            sprite.show(pixels);
            self.size = size;
            let_go(self.image.replace(sprite.image).into_iter().collect(), cx);
            return true;
        }
        let_go(self.image.replace(picture).into_iter().collect(), cx);
        true
    }

    /// The last one waits to be seen: the window is on another workspace, or covered.
    pub fn hidden(&self) -> bool {
        #[cfg(target_os = "linux")]
        return self.image.as_ref().is_some_and(|image| !seen(image, 0));
        #[cfg(not(target_os = "linux"))]
        false
    }

    pub fn let_go(&mut self, cx: &mut App) {
        let_go(self.image.take().into_iter().collect(), cx);
    }
}

/// An animation on screen.
#[cfg(target_os = "linux")]
struct Reel {
    frames: Arc<RenderImage>,
    sprite: Sprite,
    shown: usize,
    /// Painted since the last step: the frame with it is still to come.
    painted: bool,
}

#[cfg(target_os = "linux")]
impl Reel {
    fn show(&mut self, frame: usize) -> bool {
        let pixels = self.frames.as_bytes(frame).filter(|_| self.shown != frame);
        self.shown = frame;
        pixels.is_some_and(|pixels| self.sprite.show(pixels.to_vec()) != Takes::Nothing)
    }
}

/// Animations take a step at most this often, all together: each step is a frame.
#[cfg(target_os = "linux")]
const STEP: Duration = Duration::from_millis(33);
/// How often one nobody sees is looked at, after this many steps.
#[cfg(target_os = "linux")]
const HIDDEN: (u32, Duration) = (15, Duration::from_millis(500));

#[cfg(target_os = "linux")]
thread_local! {
    static REELS: RefCell<Vec<Reel>> = const { RefCell::new(Vec::new()) };
    /// When the next step is due.
    static STEPS: Cell<Option<Instant>> = const { Cell::new(None) };
    /// Steps in a row that nobody saw.
    static UNSEEN: Cell<u32> = const { Cell::new(0) };
}

/// The image to paint for an animation, which plays by itself from here on. None when it can't.
#[cfg(target_os = "linux")]
pub(crate) fn play(frames: &Arc<RenderImage>, window: &mut Window, cx: &mut App) -> Option<Arc<RenderImage>> {
    let size = frames.size(0);
    if (1..frames.frame_count()).any(|frame| frames.size(frame) != size) {
        return None;
    }
    let (frame, next) = frame_at(frames, clock());
    let image = REELS.with_borrow_mut(|reels| {
        let known = reels.iter().position(|reel| Arc::ptr_eq(&reel.frames, frames));
        let at = known.unwrap_or_else(|| {
            reels.push(Reel {
                frames: frames.clone(),
                sprite: Sprite::see_through(size.width.0.max(1) as u32, size.height.0.max(1) as u32),
                shown: usize::MAX,
                painted: true,
            });
            reels.len() - 1
        });
        reels[at].painted = true;
        reels[at].show(frame);
        reels[at].sprite.image.clone()
    });
    step_in(next, window, cx);
    Some(image)
}

/// Takes the next step after `wait`, once for all of them.
#[cfg(target_os = "linux")]
fn step_in(wait: Duration, window: &mut Window, cx: &mut App) {
    let now = Instant::now();
    let due = now + wait.max(STEP);
    if STEPS.get().is_some_and(|step| step <= due && step > now) {
        return;
    }
    STEPS.set(Some(due));
    window
        .spawn(cx, async move |cx| {
            cx.background_executor()
                .timer(due.saturating_duration_since(Instant::now()))
                .await;
            // An earlier step took its place.
            if STEPS.get() == Some(due) {
                STEPS.set(None);
                let _ = cx.update(step);
            }
        })
        .detach();
}

/// Shows the frames that are due, and lets go of the animations the window's last frame didn't have.
#[cfg(target_os = "linux")]
fn step(window: &mut Window, cx: &mut App) {
    let (mut gone, mut next, mut changed, mut watched) = (vec![], Duration::MAX, false, false);
    REELS.with_borrow_mut(|reels| {
        for mut reel in std::mem::take(reels) {
            if !std::mem::take(&mut reel.painted) && !gpui_wgpu::external::in_sight(reel.sprite.image.id) {
                gone.push(reel.sprite.image);
                continue;
            }
            let (frame, wait) = frame_at(&reel.frames, clock());
            if seen(&reel.sprite.image, 0) {
                watched = true;
                changed |= reel.show(frame);
            }
            next = next.min(wait);
            reels.push(reel);
        }
    });
    let_go(gone, cx);
    if next == Duration::MAX {
        return;
    }
    UNSEEN.set(if watched { 0 } else { UNSEEN.get() + 1 });
    if UNSEEN.get() > HIDDEN.0 {
        next = HIDDEN.1;
    }
    if changed {
        // Counted from the frame that shows this one. A hidden window has none, and nothing goes on there.
        window.on_next_frame(move |window, cx| step_in(next, window, cx));
    } else {
        step_in(next, window, cx);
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
        place_of(area(all), area(clip), tile, scale, true)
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
        fn place(&mut self, places: &[Place]) {
            self.1 = places.first().copied();
        }
        fn raise(&self) {}
        fn follow(&mut self) {}
    }

    /// Every step of an emote drew the whole chat again.
    #[cfg(feature = "test-support")]
    #[gpui_kit::test]
    fn an_animation_plays_without_its_page_and_stops_out_of_sight(cx: &mut gpui_kit::TestAppContext) {
        use gpui_kit::{test::TestWindowExt, AppContext, Context, IntoElement, Render, RenderImage, Window};
        struct Page(Arc<RenderImage>, usize);
        impl Render for Page {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                self.1 += 1;
                super::super::picture::played(self.0.clone())
            }
        }
        cx.update(gpui_kit::init);
        let frames = [1, 2].map(|n| image::Frame::new(image::RgbaImage::from_pixel(1, 1, image::Rgba([n; 4]))));
        let frames = Arc::new(RenderImage::new(frames.to_vec()));
        let page = cx.update(|cx| cx.new(|_| Page(frames.clone(), 0)));
        let shown = page.clone();
        let (window, _) =
            cx.update(|cx| gpui_kit::open_window(Default::default(), cx, move |_, _| shown).expect("open test window"));
        cx.update_window(window, |_, window, cx| window.render_frame(cx))
            .unwrap();
        let drawn = page.read_with(cx, |page, _| page.1);
        let reel = || super::REELS.with_borrow(|reels| reels.first().map(|reel| (reel.shown, reel.sprite.image.id)));
        let (first, id) = reel().expect("it plays");
        assert_ne!(id, frames.id);
        assert_eq!(frame(id), Some(vec![first as u8 + 1; 4]));
        // This window has no renderer, so nothing says the picture is in its frames.
        cx.executor().advance_clock(std::time::Duration::from_secs(1));
        cx.run_until_parked();
        assert_eq!(reel(), None);
        assert_eq!(shown_as(id), None, "its texture goes too");
        assert_eq!(page.read_with(cx, |page, _| page.1), drawn);
    }

    fn shown_as(id: gpui_kit::ImageId) -> Option<Shown> {
        gpui_wgpu::external::shown(id)
    }

    #[test]
    fn a_plane_takes_new_pictures_without_a_frame_of_the_window() {
        let id = blank(1, 1).id;
        offer_pixels(id, 1, 1);
        assert_eq!((hole(id), draw(id, vec![1; 4])), (Hole::None, Drawn::Waiting));
        cut(id);
        assert_eq!(
            hole(id),
            Hole::Out,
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
            plane.place(&[place([0., 0., 1., 1.], [0., 0., 1., 1.], 1.).unwrap()])
        });
        assert_eq!((hole(id), free(id, 0)), (Hole::Cut, true));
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

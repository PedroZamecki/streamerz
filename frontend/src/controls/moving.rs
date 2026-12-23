//! Pictures that change by themselves: OBS's own, the sound levels, the ring around the assistant's button.
//!
//! Each is an image painted once. After that a new picture of it doesn't draw the window: on Wayland the image is a
//! surface of its own that the desktop puts under the window, seen through a hole in it, and elsewhere on Linux a
//! texture the window presents again (`gpui_wgpu::external`). So whatever moves on its own belongs here, and
//! never in an animation of the toolkit, which draws the whole window for every step.
//!
//! An animation with frames of its own (an emote, a GIF) shows what is under it ([`play`]). It is on a surface over
//! the window, which all the small ones share, and it is a texture while something of the window covers it.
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
                gpui_wgpu::external::flush();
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
    // The small ones share a surface: one change of it has them all.
    gpui_wgpu::external::flush();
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
mod tests;

//! Downloaded pictures (emotes, badges, avatars, stickers): one bounded cache for the whole window,
//! and animated ones played by one shared clock.
//!
//! GPUI keeps every decoded picture, with all its frames and its tiles on the GPU, until the window
//! closes, and an animated one asks for a new frame on every refresh of the screen while the window is
//! focused. Here decoded pictures past a budget are let go (the oldest not drawn lately first), and a
//! window with animations is drawn again only when one of them reaches its next frame, focused or not.
use gpui_kit::*;
use std::cell::Cell;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Decoded bytes kept for pictures not on screen (what's on screen always stays).
const BUDGET: usize = 48 << 20;
/// A picture drawn this recently counts as on screen.
const IN_USE: Duration = Duration::from_secs(2);
/// GIFs ask for 0 or 10 ms between frames meaning "as fast as you like"; browsers play those at 100 ms.
const FASTEST: Duration = Duration::from_millis(20);
const DEFAULT_DELAY: Duration = Duration::from_millis(100);

struct Entry {
    item: ImageCacheItem,
    used: Instant,
    bytes: usize,
}

/// The window's picture cache (see the module).
#[derive(Default)]
pub struct PictureCache {
    items: HashMap<u64, Entry>,
    bytes: usize,
    budget: usize,
}

struct Shared(Entity<PictureCache>);
impl Global for Shared {}

/// The window's one picture cache, made on first use.
pub fn cache(cx: &mut App) -> Entity<PictureCache> {
    if let Some(shared) = cx.try_global::<Shared>() {
        return shared.0.clone();
    }
    let entity = cx.new(|_| PictureCache {
        budget: BUDGET,
        ..Default::default()
    });
    cx.observe_release(&entity, |cache, cx| {
        for (_, entry) in cache.items.drain() {
            if let Some(Ok(image)) = entry.item.get() {
                cx.drop_image(image, None);
            }
        }
    })
    .detach();
    cx.set_global(Shared(entity.clone()));
    entity
}

fn key(resource: &Resource) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    resource.hash(&mut hasher);
    hasher.finish()
}

fn decoded_bytes(image: &RenderImage) -> usize {
    (0..image.frame_count())
        .map(|frame| {
            let size = image.size(frame);
            size.width.0.max(0) as usize * size.height.0.max(0) as usize * 4
        })
        .sum()
}

impl PictureCache {
    /// Decoded bytes held now (the dev `pictures` command).
    #[cfg(feature = "test-support")]
    pub fn bytes(&self) -> usize {
        self.bytes
    }

    #[cfg(feature = "test-support")]
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Lets go of the pictures not drawn lately, oldest first, until the rest fits the budget.
    fn trim(&mut self, now: Instant, window: &mut Window, cx: &mut App) {
        if self.bytes <= self.budget {
            return;
        }
        let mut old: Vec<(Instant, u64)> = self
            .items
            .iter()
            .filter(|(_, entry)| now.duration_since(entry.used) > IN_USE)
            .map(|(key, entry)| (entry.used, *key))
            .collect();
        old.sort_unstable();
        for (_, key) in old {
            if self.bytes <= self.budget {
                break;
            }
            if let Some(entry) = self.items.remove(&key) {
                self.bytes -= entry.bytes;
                if let Some(Ok(image)) = entry.item.get() {
                    cx.drop_image(image, Some(window));
                }
            }
        }
    }
}

impl ImageCache for PictureCache {
    fn load(
        &mut self,
        resource: &Resource,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Result<Arc<RenderImage>, ImageCacheError>> {
        let now = Instant::now();
        let entry = self.items.entry(key(resource)).or_insert_with(|| Entry {
            item: ImageCacheItem::new(resource, cx),
            used: now,
            bytes: 0,
        });
        entry.used = now;
        let result = entry.item.use_image(window);
        if entry.bytes == 0 {
            if let Some(Ok(image)) = &result {
                entry.bytes = decoded_bytes(image).max(1);
                self.bytes += entry.bytes;
                self.trim(now, window, cx);
            }
        }
        result
    }
}

thread_local! {
    /// When the window has already been asked to draw again for an animation.
    static WAKE: Cell<Option<Instant>> = const { Cell::new(None) };
    /// The clock every animated picture plays by, so copies of one emote move together.
    static EPOCH: Cell<Option<Instant>> = const { Cell::new(None) };
    /// Animated pictures show their first frame only (the user's choice in the chat options).
    static STILL: Cell<bool> = const { Cell::new(false) };
}

/// Stops or plays animated pictures from now on.
pub fn set_still(still: bool) {
    STILL.set(still);
}

fn delay(image: &RenderImage, frame: usize) -> Duration {
    let delay = Duration::from(image.delay(frame));
    if delay < FASTEST {
        DEFAULT_DELAY
    } else {
        delay
    }
}

/// The frame to show at `elapsed` on the shared clock, and how long until the next one.
fn frame_at(image: &RenderImage, elapsed: Duration) -> (usize, Duration) {
    let count = image.frame_count();
    if count < 2 {
        return (0, Duration::MAX);
    }
    let total: Duration = (0..count).map(|frame| delay(image, frame)).sum();
    let mut at = Duration::from_nanos((elapsed.as_nanos() % total.as_nanos().max(1)) as u64);
    for frame in 0..count {
        let d = delay(image, frame);
        if at < d {
            return (frame, d - at);
        }
        at -= d;
    }
    (0, delay(image, 0))
}

/// Draws the window again when the next animation frame is due (once, however many pictures move).
fn wake_at(due: Instant, window: &mut Window, cx: &mut App) {
    if WAKE.get().is_some_and(|wake| wake <= due && wake > Instant::now()) {
        return;
    }
    WAKE.set(Some(due));
    window
        .spawn(cx, async move |cx| {
            cx.background_executor()
                .timer(due.saturating_duration_since(Instant::now()))
                .await;
            if WAKE.get() == Some(due) {
                WAKE.set(None);
            }
            let _ = cx.update(|window, _| window.refresh());
        })
        .detach();
}

/// A downloaded picture `height` tall (its width follows its shape), played if it moves and `still`
/// is off. Drawn from the window's picture cache.
pub fn picture(file: impl Into<PathBuf>, height: Pixels) -> Picture {
    Picture {
        resource: Resource::Path(Arc::from(file.into())),
        height,
        width: None,
        still: STILL.get(),
        fallback: None,
    }
}

pub struct Picture {
    resource: Resource,
    height: Pixels,
    width: Option<Pixels>,
    still: bool,
    fallback: Option<Box<dyn Fn() -> AnyElement>>,
}

impl Picture {
    /// A fixed box (the picture fits inside it, keeping its shape).
    pub fn square(mut self) -> Self {
        self.width = Some(self.height);
        self
    }

    /// Shown instead when the picture can't be read.
    pub fn fallback(mut self, fallback: impl Fn() -> AnyElement + 'static) -> Self {
        self.fallback = Some(Box::new(fallback));
        self
    }

    fn load(&self, window: &mut Window, cx: &mut App) -> Option<Result<Arc<RenderImage>, ImageCacheError>> {
        let cache = cache(cx);
        cache.update(cx, |cache, cx| cache.load(&self.resource, window, cx))
    }

    fn data(&self, window: &mut Window, cx: &mut App) -> Option<Arc<RenderImage>> {
        self.load(window, cx).and_then(Result::ok)
    }
}

impl IntoElement for Picture {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

impl Element for Picture {
    /// The fallback, when it's shown.
    type RequestLayoutState = Option<AnyElement>;
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Option<AnyElement>) {
        let loaded = self.load(window, cx);
        if let (Some(Err(_)), Some(fallback)) = (&loaded, &self.fallback) {
            let mut element = fallback();
            return (element.request_layout(window, cx), Some(element));
        }
        let width = self.width.unwrap_or_else(|| match loaded.and_then(Result::ok) {
            Some(data) if data.frame_count() > 0 => {
                let size = data.size(0);
                if size.height.0 > 0 {
                    px(f32::from(self.height) * size.width.0 as f32 / size.height.0 as f32)
                } else {
                    self.height
                }
            }
            _ => self.height,
        });
        let mut style = Style::default();
        style.size.width = width.into();
        style.size.height = self.height.into();
        style.flex_shrink = 0.;
        (window.request_layout(style, [], cx), None)
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        fallback: &mut Option<AnyElement>,
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(fallback) = fallback {
            fallback.prepaint(window, cx);
        }
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        fallback: &mut Option<AnyElement>,
        _prepaint: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(fallback) = fallback {
            fallback.paint(window, cx);
            return;
        }
        let Some(data) = self.data(window, cx) else {
            return;
        };
        if data.frame_count() == 0 {
            return;
        }
        let now = Instant::now();
        let epoch = EPOCH.get().unwrap_or_else(|| {
            EPOCH.set(Some(now));
            now
        });
        let (frame, next) = if self.still || cx.reduce_motion() {
            (0, Duration::MAX)
        } else {
            frame_at(&data, now - epoch)
        };
        if next != Duration::MAX {
            wake_at(now + next, window, cx);
        }
        let fitted = ObjectFit::Contain.get_bounds(bounds, data.size(frame));
        let _ = window.paint_image(bounds, fitted, Corners::default(), data, frame, false);
    }
}

// The `image` crate comes with the test support feature (how CI runs these tests).
#[cfg(all(test, feature = "test-support"))]
mod tests {
    use super::{decoded_bytes, frame_at};
    use gpui_kit::RenderImage;
    use std::time::Duration;

    fn gif(delays_ms: &[u64]) -> RenderImage {
        let frames: Vec<image::Frame> = delays_ms
            .iter()
            .map(|ms| {
                image::Frame::from_parts(
                    image::RgbaImage::new(2, 2),
                    0,
                    0,
                    image::Delay::from_saturating_duration(Duration::from_millis(*ms)),
                )
            })
            .collect();
        RenderImage::new(frames)
    }

    #[test]
    fn animated_pictures_play_by_one_clock_and_fast_frames_slow_to_what_browsers_play() {
        let image = gif(&[50, 100, 0]);
        assert_eq!(frame_at(&image, Duration::ZERO), (0, Duration::from_millis(50)));
        assert_eq!(
            frame_at(&image, Duration::from_millis(60)),
            (1, Duration::from_millis(90))
        );
        // The 0 ms frame plays for 100 ms, then it starts over.
        assert_eq!(
            frame_at(&image, Duration::from_millis(160)),
            (2, Duration::from_millis(90))
        );
        assert_eq!(
            frame_at(&image, Duration::from_millis(250)),
            (0, Duration::from_millis(50))
        );
        assert_eq!(frame_at(&gif(&[40]), Duration::from_secs(3)).1, Duration::MAX);
    }

    #[test]
    fn a_picture_costs_its_decoded_frames() {
        assert_eq!(decoded_bytes(&gif(&[50, 50, 50])), 3 * 2 * 2 * 4);
    }
}

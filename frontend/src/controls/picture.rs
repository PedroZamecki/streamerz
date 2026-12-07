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
/// Pictures kept, at most, whatever their size (one that can't be read costs nothing but its place).
const MOST: usize = 4096;
/// A picture drawn this recently counts as on screen.
const IN_USE: Duration = Duration::from_secs(2);
/// Every so many loads, pictures decoded since they were last drawn are counted too.
const RECOUNT: u32 = 64;
/// GIFs ask for 0 or 10 ms between frames meaning "as fast as you like"; browsers play those at 100 ms.
const FASTEST: Duration = Duration::from_millis(20);
const DEFAULT_DELAY: Duration = Duration::from_millis(100);

struct Entry {
    item: ImageCacheItem,
    used: Instant,
    bytes: usize,
    /// One of the program's own pictures (the logo, a brand): small, and drawn by views that may not
    /// draw again soon, so never let go.
    keep: bool,
}

/// The window's picture cache (see the module).
#[derive(Default)]
pub struct PictureCache {
    items: HashMap<u64, Entry>,
    bytes: usize,
    budget: usize,
    loads: u32,
    /// Pictures asked for and still being decoded: counted once they're done.
    uncounted: Vec<u64>,
    /// The last picture asked for: what was drawn lately counts from the last frame, not from now (after
    /// a quiet while, the pictures later in this frame haven't been asked for yet).
    last: Option<Instant>,
    /// A trim is due once the pictures held now are no longer on screen.
    retrim: bool,
    /// The last picture asked for when a trim was last tried again: with none asked for since (the
    /// window stays as it is), trying once more would let go of nothing.
    retried: Option<Instant>,
    /// When the last page was left: what was drawn before it is off screen, however recent.
    left: Option<Instant>,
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

/// A picture last drawn at `used` is off screen, when the window last drew pictures at `drawn`.
fn stale(drawn: Instant, used: Instant) -> bool {
    drawn.saturating_duration_since(used) > IN_USE
}

/// A picture last drawn at `used` is off screen: drawn before the last page was left, or not lately.
fn off_screen(left: Option<Instant>, drawn: Instant, used: Instant) -> bool {
    left.is_some_and(|left| used < left) || stale(drawn, used)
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

    fn over(&self) -> bool {
        self.bytes > self.budget || self.items.len() > MOST
    }

    /// Counts the pictures decoded since they were last asked for (they finish in the background, and
    /// may not be drawn again before they're let go).
    fn recount(&mut self) {
        let items = &mut self.items;
        let bytes = &mut self.bytes;
        self.uncounted.retain(|key| {
            let Some(entry) = items.get_mut(key).filter(|entry| entry.bytes == 0) else {
                return false;
            };
            entry.bytes = match entry.item.get() {
                Some(Ok(image)) => decoded_bytes(&image).max(1),
                Some(Err(_)) => 1,
                None => return true,
            };
            *bytes += entry.bytes;
            false
        });
    }

    /// Lets go of the pictures not drawn lately, oldest first, until the rest fits the budget. Over it
    /// still (everything held was on screen), it tries again once they've had time to leave it, so the
    /// cache shrinks back even when no new picture comes.
    fn trim(&mut self, drawn: Instant, window: &mut Window, cx: &mut App) {
        if !self.over() {
            return;
        }
        let mut old: Vec<(Instant, u64)> = self
            .items
            .iter()
            .filter(|(_, entry)| !entry.keep && off_screen(self.left, drawn, entry.used))
            .map(|(key, entry)| (entry.used, *key))
            .collect();
        old.sort_unstable();
        for (_, key) in old {
            if !self.over() {
                break;
            }
            if let Some(entry) = self.items.remove(&key) {
                self.bytes -= entry.bytes;
                if let Some(Ok(image)) = entry.item.get() {
                    cx.drop_image(image, Some(window));
                }
            }
        }
        if self.over() && !self.retrim && self.retried != self.last {
            self.retrim = true;
            let Some(shared) = cx.try_global::<Shared>() else {
                return;
            };
            let cache = shared.0.downgrade();
            window
                .spawn(cx, async move |cx| {
                    cx.background_executor().timer(IN_USE * 2).await;
                    let _ = cx.update(|window, cx| {
                        let _ = cache.update(cx, |cache, cx| {
                            cache.retrim = false;
                            cache.retried = cache.last;
                            let drawn = cache.last.unwrap_or_else(Instant::now);
                            cache.trim(drawn, window, cx);
                        });
                    });
                })
                .detach();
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
        let drawn = self.last.replace(now).unwrap_or(now);
        let key = key(resource);
        let entry = self.items.entry(key).or_insert_with(|| Entry {
            item: ImageCacheItem::new(resource, cx),
            used: now,
            bytes: 0,
            keep: matches!(resource, Resource::Embedded(_)),
        });
        entry.used = now;
        let result = entry.item.use_image(window);
        let mut grew = false;
        if entry.bytes == 0 {
            match &result {
                Some(Ok(image)) => entry.bytes = decoded_bytes(image).max(1),
                Some(Err(_)) => entry.bytes = 1,
                None if !self.uncounted.contains(&key) => self.uncounted.push(key),
                None => {}
            }
            self.bytes += entry.bytes;
            grew = entry.bytes > 0;
        }
        self.loads = self.loads.wrapping_add(1);
        if self.loads.is_multiple_of(RECOUNT) {
            self.recount();
            grew = true;
        }
        if grew {
            self.trim(drawn, window, cx);
        }
        result
    }
}

/// The page shown was left: its pictures go first once the cache is over its budget.
pub fn page_left() {
    LEFT.set(Some(Instant::now()));
}

/// After a page was left (called while the window draws): over the budget, its pictures are let go now,
/// since the next page may draw none and nothing else would.
pub fn trim_after_page_left(window: &mut Window, cx: &mut App) {
    let Some(at) = LEFT.take() else { return };
    let Some(shared) = cx.try_global::<Shared>() else {
        return;
    };
    shared.0.clone().update(cx, |cache, cx| {
        cache.left = Some(at);
        let drawn = cache.last.unwrap_or(at);
        cache.trim(drawn, window, cx);
    });
}

thread_local! {
    /// A page was left since the window last drew.
    static LEFT: Cell<Option<Instant>> = const { Cell::new(None) };
    /// When the window has already been asked to draw again for an animation.
    static WAKE: Cell<Option<Instant>> = const { Cell::new(None) };
    /// The views that drew a moving picture since the last wake: only they draw again (a cached view
    /// beside them, the navigation, stays as it is).
    static MOVING: std::cell::RefCell<Vec<EntityId>> = const { std::cell::RefCell::new(Vec::new()) };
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
            // An earlier frame took this wake's place: that one draws.
            if WAKE.get() != Some(due) {
                return;
            }
            WAKE.set(None);
            let views = MOVING.take();
            let _ = cx.update(|_, cx| {
                for view in views {
                    cx.notify(view);
                }
            });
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
            let view = window.current_view();
            MOVING.with_borrow_mut(|views| {
                if !views.contains(&view) {
                    views.push(view);
                }
            });
            wake_at(now + next, window, cx);
        }
        let fitted = ObjectFit::Contain.get_bounds(bounds, data.size(frame));
        let _ = window.paint_image(bounds, fitted, Corners::default(), data, frame, false);
    }
}

// The `image` crate comes with the test support feature (how CI runs these tests).
#[cfg(all(test, feature = "test-support"))]
mod tests {
    use super::{decoded_bytes, frame_at, off_screen, stale};
    use gpui_kit::RenderImage;
    use std::time::{Duration, Instant};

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
    fn after_a_quiet_while_the_pictures_of_the_last_frame_still_count_as_on_screen() {
        let last_frame = Instant::now();
        let earlier = last_frame - Duration::from_secs(5);
        // Ten seconds of nothing drawn: the first picture of the next frame counts from the last frame.
        assert!(!stale(last_frame, last_frame));
        assert!(stale(last_frame, earlier));
        // A picture asked for after the frame it's measured from is on screen too.
        assert!(!stale(earlier, last_frame));
    }

    // Pictures of a page left for one that draws none were held over the budget for good.
    #[test]
    fn a_picture_of_a_page_left_is_off_screen_at_once() {
        let drawn = Instant::now();
        let left = drawn + Duration::from_millis(10);
        assert!(
            off_screen(Some(left), drawn, drawn),
            "drawn just before the page was left"
        );
        assert!(!off_screen(None, drawn, drawn));
        assert!(
            !off_screen(Some(left), drawn, left + Duration::from_millis(5)),
            "drawn on the new page"
        );
    }

    #[test]
    fn a_picture_costs_its_decoded_frames() {
        assert_eq!(decoded_bytes(&gif(&[50, 50, 50])), 3 * 2 * 2 * 4);
    }
}

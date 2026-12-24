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
/// Decoded pixels and frame storage kept for modified emotes (flipped, sepia, cursed, hyperRed).
const MOD_BUDGET: usize = 4 << 20;
/// Pixel-modified emote variants kept, at most.
const MOD_MOST: usize = 64;
/// Work submitted to the shared background executor at once.
const MOD_JOBS: usize = 4;
/// A picture drawn this recently counts as on screen.
const IN_USE: Duration = Duration::from_secs(2);
/// Every so many loads, pictures decoded since they were last drawn are counted too.
const RECOUNT: u32 = 64;
/// GIFs ask for 0 or 10 ms between frames meaning "as fast as you like"; browsers play those at 100 ms.
const FASTEST: Duration = Duration::from_millis(20);
const DEFAULT_DELAY: Duration = Duration::from_millis(100);

/// Visual modifiers applied to an emote picture (FFZ modifier flags).
#[derive(Clone, Copy, Default, PartialEq, Eq, Hash, Debug)]
pub struct Mods(u8);

impl Mods {
    pub const FLIP_X: u8 = 1 << 0;
    pub const FLIP_Y: u8 = 1 << 1;
    pub const WIDE: u8 = 1 << 2;
    pub const GREY: u8 = 1 << 3;
    pub const SEPIA: u8 = 1 << 4;
    pub const HYPER_RED: u8 = 1 << 5;
    pub const CURSED: u8 = 1 << 6;
    const PIXEL_MASK: u8 = Self::FLIP_X | Self::FLIP_Y | Self::SEPIA | Self::HYPER_RED | Self::CURSED;

    pub fn from_json(value: &serde_json::Value) -> Self {
        let mut bits = 0u8;
        for name in value
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(serde_json::Value::as_str)
        {
            bits |= match name {
                "flipX" => Self::FLIP_X,
                "flipY" => Self::FLIP_Y,
                "wide" => Self::WIDE,
                "grey" => Self::GREY,
                "sepia" => Self::SEPIA,
                "hyperRed" => Self::HYPER_RED,
                "cursed" => Self::CURSED,
                _ => 0,
            };
        }
        Self(bits)
    }

    pub fn is_wide(self) -> bool {
        self.0 & Self::WIDE != 0
    }

    pub fn is_grey(self) -> bool {
        self.0 & Self::GREY != 0
    }

    pub fn pixel_bits(self) -> u8 {
        self.0 & Self::PIXEL_MASK
    }

    pub fn without_wide(self) -> Self {
        Self(self.0 & !Self::WIDE)
    }
}

struct Entry {
    item: ImageCacheItem,
    used: Instant,
    bytes: usize,
    /// One of the program's own pictures (the logo, a brand): small, and drawn by views that may not
    /// draw again soon, so never let go.
    keep: bool,
}

struct ModEntry {
    base_id: ImageId,
    image: Option<Arc<RenderImage>>,
    used: Instant,
    bytes: usize,
}

/// The window's picture cache (see the module).
#[derive(Default)]
pub struct PictureCache {
    items: HashMap<u64, Entry>,
    bytes: usize,
    budget: usize,
    /// Bounded cache of pixel-transformed variants (flipped, sepia, cursed, hyperRed) for on-screen emotes.
    modified: HashMap<(u64, u8), ModEntry>,
    /// Includes reserved output bytes for transforms still in progress.
    mod_bytes: usize,
    mod_jobs: usize,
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
        for (_, entry) in cache.modified.drain() {
            if let Some(image) = entry.image {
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
    KEPT.get().is_none() && (left.is_some_and(|left| used < left) || stale(drawn, used))
}

impl PictureCache {
    /// Decoded bytes held now (the dev `pictures` command).
    #[cfg(feature = "test-support")]
    pub fn bytes(&self) -> usize {
        self.bytes + self.mod_bytes
    }

    #[cfg(feature = "test-support")]
    pub fn len(&self) -> usize {
        self.items.len() + self.modified.len()
    }

    fn over(&self) -> bool {
        self.bytes > self.budget || self.items.len() > MOST
    }

    fn mod_fits(&self, bytes: usize) -> bool {
        bytes <= MOD_BUDGET - self.mod_bytes && self.modified.len() < MOD_MOST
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

    /// Shows the base while its transform is in progress or the cache is full.
    fn load_modified(
        &mut self,
        resource: &Resource,
        pixel_bits: u8,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Arc<RenderImage>> {
        let previous = self.last;
        let base = self.load(resource, window, cx).and_then(Result::ok)?;
        if pixel_bits == 0 || base.frame_count() == 0 {
            return Some(base);
        }
        let now = self.last.unwrap_or_else(Instant::now);
        let resource_key = key(resource);
        let mod_key = (resource_key, pixel_bits);
        if let Some(entry) = self.modified.get_mut(&mod_key) {
            if entry.base_id == base.id {
                entry.used = now;
                return Some(entry.image.clone().unwrap_or(base));
            }
            if entry.image.is_none() {
                return Some(base);
            }
            let old = self.modified.remove(&mod_key).unwrap();
            self.mod_bytes -= old.bytes;
            cx.drop_image(old.image.unwrap(), Some(window));
        }
        let bytes = self
            .items
            .get(&resource_key)
            .map_or_else(|| decoded_bytes(&base).max(1), |entry| entry.bytes)
            .saturating_add(base.frame_count().saturating_mul(std::mem::size_of::<image::Frame>()));
        if bytes > MOD_BUDGET || self.mod_jobs == MOD_JOBS {
            return Some(base);
        }
        for image in self.make_room_for_modified(previous.unwrap_or(now), bytes) {
            cx.drop_image(image, Some(window));
        }
        if !self.mod_fits(bytes) {
            return Some(base);
        }
        let cache = cx.global::<Shared>().0.downgrade();
        self.mod_bytes += bytes;
        self.mod_jobs += 1;
        self.modified.insert(
            mod_key,
            ModEntry {
                base_id: base.id,
                image: None,
                used: now,
                bytes,
            },
        );
        let source = base.clone();
        let task = cx
            .background_executor()
            .spawn(async move { transform_image(&source, pixel_bits) });
        cx.spawn(async move |cx| {
            let image = task.await;
            if cache
                .update(cx, |cache, _| {
                    cache.mod_jobs -= 1;
                    cache.modified.get_mut(&mod_key).unwrap().image = Some(image);
                })
                .is_ok()
            {
                cx.refresh();
            }
        })
        .detach();
        Some(base)
    }

    /// Removes finished off-screen variants, oldest first, to fit a new reservation.
    fn make_room_for_modified(&mut self, drawn: Instant, bytes: usize) -> Vec<Arc<RenderImage>> {
        if self.mod_fits(bytes) {
            return Vec::new();
        }
        let mut old: Vec<(Instant, (u64, u8))> = self
            .modified
            .iter()
            .filter(|(_, entry)| entry.image.is_some() && off_screen(self.left, drawn, entry.used))
            .map(|(k, entry)| (entry.used, *k))
            .collect();
        old.sort_unstable();
        let mut dropped = Vec::new();
        for (_, mod_key) in old {
            if self.mod_fits(bytes) {
                break;
            }
            if let Some(entry) = self.modified.remove(&mod_key) {
                self.mod_bytes -= entry.bytes;
                dropped.push(entry.image.unwrap());
            }
        }
        dropped
    }

    /// Lets go of the pictures not drawn lately, oldest first, until the rest fits the budget. Over it
    /// still (everything held was on screen), it tries again once they've had time to leave it, so the
    /// cache shrinks back even when no new picture comes.
    fn trim(&mut self, drawn: Instant, window: &mut Window, cx: &mut App) {
        if self.over() {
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

/// Whether the page is shown as last drawn from now on (called while the window draws). What was on screen
/// when that began still counts as just drawn when it ends.
pub fn keep_page(kept: bool, cx: &mut App) {
    if kept {
        KEPT.set(KEPT.get().or_else(|| Some(Instant::now())));
        return;
    }
    let Some(since) = KEPT.take() else { return };
    if LEFT.get().is_some() {
        return;
    }
    let Some(shared) = cx.try_global::<Shared>() else {
        return;
    };
    shared.0.clone().update(cx, |cache, _| {
        let now = Instant::now();
        let used = cache.items.values_mut().map(|entry| &mut entry.used);
        for used in used.chain(cache.modified.values_mut().map(|entry| &mut entry.used)) {
            if !stale(since, *used) {
                *used = now;
            }
        }
    });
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
        cache.recount();
        let drawn = cache.last.unwrap_or(at);
        cache.trim(drawn, window, cx);
    });
}

thread_local! {
    /// A page was left since the window last drew.
    static LEFT: Cell<Option<Instant>> = const { Cell::new(None) };
    /// Since when the page is shown as last drawn: its pictures are on screen without being drawn.
    static KEPT: Cell<Option<Instant>> = const { Cell::new(None) };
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

/// The time on the clock every animated picture plays by.
pub(super) fn clock() -> Duration {
    let now = Instant::now();
    now - EPOCH.get().unwrap_or_else(|| {
        EPOCH.set(Some(now));
        now
    })
}

/// The frame to show at `elapsed` on the shared clock, and how long until the next one.
pub(super) fn frame_at(image: &RenderImage, elapsed: Duration) -> (usize, Duration) {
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

/// What to paint of a picture now: itself or, when it moves, an image that plays by itself where one can
/// (`moving.rs`). Elsewhere its view is drawn again for each frame.
fn playing(data: Arc<RenderImage>, still: bool, window: &mut Window, cx: &mut App) -> (Arc<RenderImage>, usize) {
    if still || data.frame_count() < 2 {
        return (data, 0);
    }
    if let Some(image) = super::moving::play(&data, window, cx) {
        return (image, 0);
    }
    let (frame, next) = frame_at(&data, clock());
    let view = window.current_view();
    MOVING.with_borrow_mut(|views| {
        if !views.contains(&view) {
            views.push(view);
        }
    });
    wake_at(Instant::now() + next, window, cx);
    (data, frame)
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

/// Applies pixel-level FFZ modifiers to every frame of a BGRA `RenderImage`, keeping frame delays.
fn transform_image(src: &RenderImage, bits: u8) -> Arc<RenderImage> {
    let flip_x = bits & Mods::FLIP_X != 0;
    let flip_y = bits & Mods::FLIP_Y != 0;
    let sepia = bits & Mods::SEPIA != 0;
    let hyper_red = bits & Mods::HYPER_RED != 0;
    let cursed = bits & Mods::CURSED != 0;
    let mut frames = Vec::with_capacity(src.frame_count());
    for frame in 0..src.frame_count() {
        let size = src.size(frame);
        let w = size.width.0.max(0) as u32;
        let h = size.height.0.max(0) as u32;
        let Some(raw) = src.as_bytes(frame) else {
            continue;
        };
        if w == 0 || h == 0 || raw.len() < (w as usize) * (h as usize) * 4 {
            continue;
        }
        let mut buf = vec![0u8; (w as usize) * (h as usize) * 4];
        for y in 0..h {
            let sy = if flip_y { h - 1 - y } else { y };
            for x in 0..w {
                let sx = if flip_x { w - 1 - x } else { x };
                let s = ((sy * w + sx) * 4) as usize;
                let d = ((y * w + x) * 4) as usize;
                let (mut b, mut g, mut r, a) = (raw[s] as f32, raw[s + 1] as f32, raw[s + 2] as f32, raw[s + 3]);
                if a > 0 {
                    if cursed {
                        let lum = 0.2126 * r + 0.7152 * g + 0.0722 * b;
                        let v = ((lum * 0.7 - 127.5) * 2.5 + 127.5).clamp(0.0, 255.0);
                        r = v;
                        g = v;
                        b = v;
                    }
                    if sepia {
                        let nr = (0.393 * r + 0.769 * g + 0.189 * b).clamp(0.0, 255.0);
                        let ng = (0.349 * r + 0.686 * g + 0.168 * b).clamp(0.0, 255.0);
                        let nb = (0.272 * r + 0.534 * g + 0.131 * b).clamp(0.0, 255.0);
                        r = nr;
                        g = ng;
                        b = nb;
                    }
                    if hyper_red {
                        let lum = 0.2126 * r + 0.7152 * g + 0.0722 * b;
                        r = (lum * 1.4 + 60.0).clamp(0.0, 255.0);
                        g = (g * 0.25).clamp(0.0, 255.0);
                        b = (b * 0.25).clamp(0.0, 255.0);
                    }
                }
                buf[d] = b.round() as u8;
                buf[d + 1] = g.round() as u8;
                buf[d + 2] = r.round() as u8;
                buf[d + 3] = a;
            }
        }
        if let Some(rgba) = image::RgbaImage::from_raw(w, h, buf) {
            frames.push(image::Frame::from_parts(rgba, 0, 0, src.delay(frame)));
        }
    }
    Arc::new(RenderImage::new(frames))
}

/// A downloaded picture `height` tall (its width follows its shape), played if it moves and `still`
/// is off. Drawn from the window's picture cache.
pub fn picture(file: impl Into<PathBuf>, height: Pixels) -> Picture {
    Picture {
        resource: Resource::Path(Arc::from(file.into())),
        height,
        width: None,
        max_width: None,
        still: STILL.get(),
        mods: Mods::default(),
        fallback: None,
    }
}

/// Starts loading `file` into the shared picture cache and reports whether its decoded frames are ready.
pub fn ready(file: impl Into<PathBuf>, window: &mut Window, cx: &mut App) -> bool {
    let resource = Resource::Path(Arc::from(file.into()));
    let cache = cache(cx);
    cache
        .update(cx, |cache, cx| cache.load(&resource, window, cx))
        .is_some_and(|result| result.is_ok())
}

pub struct Picture {
    resource: Resource,
    height: Pixels,
    width: Option<Pixels>,
    max_width: Option<Pixels>,
    still: bool,
    mods: Mods,
    fallback: Option<Box<dyn Fn() -> AnyElement>>,
}

impl Picture {
    /// A fixed box (the picture fits inside it, keeping its shape).
    pub fn square(mut self) -> Self {
        self.width = Some(self.height);
        self
    }

    /// Caps the laid-out width (the picture still fits inside with `ObjectFit::Contain`).
    pub fn max_width(mut self, width: Pixels) -> Self {
        self.max_width = Some(width);
        self
    }

    /// Applies emote modifiers (flip, wide, greyscale, sepia, hyperRed, cursed).
    pub fn mods(mut self, mods: Mods) -> Self {
        self.mods = mods;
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
        let cache = cache(cx);
        cache.update(cx, |cache, cx| {
            cache.load_modified(&self.resource, self.mods.pixel_bits(), window, cx)
        })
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
        let mut width = self.width.unwrap_or_else(|| match loaded.and_then(Result::ok) {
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
        if self.mods.is_wide() {
            width = px(f32::from(width) * 2.0);
        }
        if let Some(max_width) = self.max_width {
            width = width.min(max_width);
        }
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
        let still = self.still || cx.reduce_motion();
        let (data, frame) = playing(data, still, window, cx);
        let fit = if self.mods.is_wide() {
            ObjectFit::Fill
        } else {
            ObjectFit::Contain
        };
        let fitted = fit.get_bounds(bounds, data.size(frame));
        let _ = window.paint_image(bounds, fitted, Corners::default(), data, frame, self.mods.is_grey());
    }
}

/// A decoded picture filling its parent, played on the shared clock when it moves (the Stream page's
/// layers: files, and OBS's own pictures).
pub fn played(image: Arc<RenderImage>) -> Played {
    Played(image)
}

pub struct Played(Arc<RenderImage>);

impl IntoElement for Played {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

impl Element for Played {
    type RequestLayoutState = ();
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
    ) -> (LayoutId, ()) {
        let mut style = Style {
            position: Position::Absolute,
            ..Default::default()
        };
        style.inset.top = px(0.).into();
        style.inset.left = px(0.).into();
        style.size.width = relative(1.).into();
        style.size.height = relative(1.).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _: &mut (),
        _window: &mut Window,
        _cx: &mut App,
    ) {
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        _prepaint: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let data = self.0.clone();
        if data.frame_count() == 0 {
            return;
        }
        let still = cx.reduce_motion();
        let (data, frame) = playing(data, still, window, cx);
        let _ = window.paint_image(bounds, bounds, Corners::default(), data, frame, false);
    }
}

/// A picture file decoded for the Stream page: no side longer than `edge`, and every frame together
/// within `budget` bytes (a long animation keeps every other frame, as often as needed, each kept
/// frame lasting as long as the ones it stands for). None when it can't be read.
pub fn decode_stage(bytes: &[u8], edge: u32, budget: usize) -> Option<RenderImage> {
    use image::{codecs::gif::GifDecoder, codecs::webp::WebPDecoder, AnimationDecoder, ImageFormat};
    use std::io::Cursor;
    let format = image::guess_format(bytes).ok()?;
    let fit = |w: u32, h: u32| {
        let k = (f64::from(edge) / f64::from(w.max(h).max(1))).min(1.0);
        (
            ((f64::from(w) * k).round() as u32).max(1),
            ((f64::from(h) * k).round() as u32).max(1),
        )
    };
    let shrink = |img: image::RgbaImage| {
        let (w, h) = fit(img.width(), img.height());
        let mut img = if (w, h) == img.dimensions() {
            img
        } else {
            image::imageops::resize(&img, w, h, image::imageops::FilterType::Triangle)
        };
        // GPUI draws BGRA.
        for pixel in img.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
        }
        img
    };
    let frames: Option<image::Frames> = match format {
        ImageFormat::Gif => GifDecoder::new(Cursor::new(bytes)).ok().map(|d| d.into_frames()),
        ImageFormat::WebP => WebPDecoder::new(Cursor::new(bytes))
            .ok()
            .filter(|d| d.has_animation())
            .map(|d| d.into_frames()),
        _ => None,
    };
    let Some(frames) = frames else {
        let img = image::load_from_memory_with_format(bytes, format).ok()?.into_rgba8();
        return Some(RenderImage::new(vec![image::Frame::new(shrink(img))]));
    };
    let mut kept: Vec<(image::RgbaImage, u32)> = vec![];
    let (mut step, mut seen) = (1_usize, 0_usize);
    for frame in frames.take(4000) {
        let Ok(frame) = frame else { break };
        let (n, d) = frame.delay().numer_denom_ms();
        let ms = n / d.max(1);
        if seen % step == 0 || kept.is_empty() {
            kept.push((shrink(frame.into_buffer()), ms));
        } else if let Some(last) = kept.last_mut() {
            last.1 += ms;
        }
        seen += 1;
        let bytes: usize = kept.iter().map(|(f, _)| f.len()).sum();
        if bytes > budget && kept.len() > 1 {
            let mut halved = Vec::with_capacity(kept.len() / 2 + 1);
            let mut pairs = std::mem::take(&mut kept).into_iter();
            while let Some((first, a)) = pairs.next() {
                let b = pairs.next().map_or(0, |(_, b)| b);
                halved.push((first, a + b));
            }
            kept = halved;
            step *= 2;
        }
    }
    if kept.is_empty() {
        return None;
    }
    Some(RenderImage::new(
        kept.into_iter()
            .map(|(buffer, ms)| image::Frame::from_parts(buffer, 0, 0, image::Delay::from_numer_denom_ms(ms, 1)))
            .collect::<Vec<_>>(),
    ))
}

#[cfg(test)]
mod tests {
    use super::{
        decode_stage, decoded_bytes, frame_at, off_screen, stale, transform_image, ModEntry, Mods, PictureCache,
        MOD_BUDGET,
    };
    use gpui_kit::RenderImage;
    use std::sync::Arc;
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

    #[test]
    fn mods_parse_and_transform_flips_and_recolours_animated_frames() {
        let mods = Mods::from_json(&serde_json::json!(["flipX", "wide", "grey"]));
        assert!(mods.is_wide() && mods.is_grey());
        assert_eq!(mods.pixel_bits(), Mods::FLIP_X);
        assert!(!mods.without_wide().is_wide());

        // 2x2 BGRA image: top-left blue, top-right green, bottom-left red, bottom-right white.
        let frame_buf = |tag: u8| {
            image::RgbaImage::from_raw(
                2,
                2,
                vec![
                    255, 0, 0, 255, // (0,0) B=255
                    0, 255, 0, 255, // (1,0) G=255
                    0, 0, 255, 255, // (0,1) R=255
                    tag, tag, tag, 255, // (1,1) grey
                ],
            )
            .unwrap()
        };
        let src = RenderImage::new(vec![
            image::Frame::from_parts(frame_buf(100), 0, 0, image::Delay::from_numer_denom_ms(40, 1)),
            image::Frame::from_parts(frame_buf(200), 0, 0, image::Delay::from_numer_denom_ms(90, 1)),
        ]);

        let fx = transform_image(&src, Mods::FLIP_X);
        assert_eq!(fx.frame_count(), 2);
        assert_eq!(Duration::from(fx.delay(0)), Duration::from_millis(40));
        assert_eq!(Duration::from(fx.delay(1)), Duration::from_millis(90));
        let b0 = fx.as_bytes(0).unwrap();
        assert_eq!(&b0[0..4], &[0, 255, 0, 255]); // former (1,0) moved to (0,0)
        assert_eq!(&b0[4..8], &[255, 0, 0, 255]); // former (0,0) moved to (1,0)

        let fy = transform_image(&src, Mods::FLIP_Y);
        let b0y = fy.as_bytes(0).unwrap();
        assert_eq!(&b0y[0..4], &[0, 0, 255, 255]); // former (0,1) moved to (0,0)

        let cursed = transform_image(&src, Mods::CURSED);
        let bc = cursed.as_bytes(0).unwrap();
        assert_eq!(bc[0], bc[1]);
        assert_eq!(bc[1], bc[2]);
        assert_eq!(bc[3], 255);

        let red = transform_image(&src, Mods::HYPER_RED);
        let br = red.as_bytes(0).unwrap();
        // Former green pixel (0,255,0) becomes strongly red-shifted (r > b and r > g).
        assert!(br[6] > br[4] && br[6] > br[5]);
    }

    /// A page shown as last drawn doesn't draw its pictures, yet they are on screen.
    #[cfg(feature = "test-support")]
    #[gpui_kit::test]
    fn a_kept_page_keeps_its_pictures(cx: &mut gpui_kit::TestAppContext) {
        let now = Instant::now();
        let long_ago = now.checked_sub(Duration::from_secs(60)).unwrap();
        cx.update(|cx| {
            assert!(off_screen(None, now, long_ago));
            super::keep_page(true, cx);
            assert!(!off_screen(None, now, long_ago) && !off_screen(Some(now), now, long_ago));
            super::keep_page(false, cx);
            assert!(off_screen(None, now, long_ago));
        });
    }

    #[test]
    fn modified_cache_evicts_only_off_screen_variants_and_keeps_in_use_ones() {
        let now = Instant::now();
        let old = now - Duration::from_secs(10);
        let mut cache = PictureCache::default();
        let half = MOD_BUDGET / 2;
        let put = |cache: &mut PictureCache, key: u64, used: Instant| {
            let image = Arc::new(gif(&[50]));
            cache.mod_bytes += half;
            cache.modified.insert(
                (key, Mods::FLIP_X),
                ModEntry {
                    base_id: image.id,
                    image: Some(image),
                    used,
                    bytes: half,
                },
            );
        };
        put(&mut cache, 1, old);
        put(&mut cache, 2, now);
        assert!(!cache.mod_fits(half));

        let dropped = cache.make_room_for_modified(now, half);
        assert_eq!(dropped.len(), 1);
        assert!(!cache.modified.contains_key(&(1, Mods::FLIP_X)));
        assert!(cache.modified.contains_key(&(2, Mods::FLIP_X)));
        assert_eq!(cache.mod_bytes, half);

        // Both places are in use, so a third transform cannot reserve space.
        put(&mut cache, 3, now);
        assert!(cache.make_room_for_modified(now, half).is_empty());
        assert!(!cache.mod_fits(half));

        // A pending job keeps its reservation after scrolling, until the transform completes.
        let pending = cache.modified.get_mut(&(3, Mods::FLIP_X)).unwrap();
        pending.image = None;
        pending.used = old;
        assert!(cache.make_room_for_modified(now, half).is_empty());
        assert!(!cache.mod_fits(half));
        assert_eq!(cache.modified.len(), 2);
    }

    fn animated(frames: usize, side: u32) -> Vec<u8> {
        let mut out = vec![];
        {
            let mut encoder = image::codecs::gif::GifEncoder::new(&mut out);
            for i in 0..frames {
                let buffer = image::RgbaImage::from_pixel(side, side, image::Rgba([i as u8, 0, 0, 255]));
                let frame = image::Frame::from_parts(buffer, 0, 0, image::Delay::from_numer_denom_ms(100, 1));
                encoder.encode_frame(frame).unwrap();
            }
        }
        out
    }

    #[test]
    fn a_stage_picture_is_decoded_at_the_size_it_is_drawn_within_its_budget() {
        // 400 px frames drawn at 100 px: four frames of 100 x 100.
        let small = decode_stage(&animated(4, 400), 100, 1 << 20).unwrap();
        assert_eq!(small.frame_count(), 4);
        assert_eq!((small.size(0).width.0, small.size(0).height.0), (100, 100));
        // 40 frames of 40 KB in a 400 KB budget: every other frame, then every fourth, each lasting
        // as long as the frames it stands for (the animation keeps its length).
        let long = decode_stage(&animated(40, 100), 100, 400_000).unwrap();
        assert!(long.frame_count() <= 10, "{}", long.frame_count());
        let total: u128 = (0..long.frame_count())
            .map(|f| Duration::from(long.delay(f)).as_millis())
            .sum();
        assert_eq!(total, 4000);
        assert!(decode_stage(b"not a picture", 100, 1 << 20).is_none());
    }
}

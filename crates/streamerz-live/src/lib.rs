//! Images that change by themselves, shown without drawing the window's elements again.
//!
//! GPUI builds the whole window anew for any change in it, which costs milliseconds of processor. A picture
//! that comes thirty times a second changes nothing but itself. The platform shows it the cheapest way it has:
//!
//! 1. As a surface of its own ([`Plane`], Wayland). The window is above it with a hole in it, and the
//!    compositor shows both. A new picture is one message to the compositor: the window draws nothing.
//!    One the page shows through is above the window instead, for as long as nothing of the window covers it.
//!    The small ones share a surface there ([`layer`]).
//! 2. As a texture changed in place (X11, Windows). The window presents the scene it already has ([`turned`]).
//!
//! [`offer`]: pictures another program drew, as DMA-BUFs of the graphics card (Vulkan). Nothing is copied or
//! uploaded. A picture has several, and [`turn`] says which is shown.
//! [`offer_pixels`]: a small image of our own, changed with [`draw`].
//! [`offer_see_through`]: the same, for one the window shows through, which may be in it many times.
//!
//! The owner of a `RenderImage` offers it before it is first painted. The image's own pixels are never read.
//! A renderer asks [`wanted`] when it needs the image's texture, calls [`begin`] and [`frame`] before each frame, and
//! [`slot`] when it draws the image. This crate knows no graphics library.
pub mod layer;
pub mod refresh;
pub mod shortcut;
#[cfg(test)]
mod tests;

use crate::layer::{Newest, Room, Spot};
use gpui::{Bounds, DevicePixels, ImageId, ScaledPixels};
use parking_lot::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

/// One texture's memory, as the other program described it.
#[cfg(target_os = "linux")]
#[derive(Debug)]
pub struct External {
    pub file: std::os::fd::OwnedFd,
    pub width: u32,
    pub height: u32,
    /// The DRM name of its pixel format (`AB24`...), and how the pixels are laid out.
    pub format: u32,
    pub modifier: u64,
    pub stride: u32,
    pub offset: u32,
}

/// Programs share no textures here.
#[cfg(not(target_os = "linux"))]
#[derive(Debug)]
pub enum External {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shown {
    /// Not painted yet.
    Waiting,
    Yes,
    /// This card or driver can't open it.
    No,
}

enum Source {
    Files(Vec<External>),
    /// BGRA, whether the texture has them yet, and whether what is under the image is seen through it.
    Pixels {
        width: u32,
        height: u32,
        bytes: Vec<u8>,
        sent: bool,
        see_through: bool,
    },
}

type Area = Bounds<ScaledPixels>;

/// Where a plane is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    /// Left, top, width and height in the window.
    pub at: [i32; 4],
    /// The part of the picture it shows, in its pixels.
    pub part: [f64; 4],
}

/// A part of a picture as the compositor takes it: in steps of 1/256, never empty nor past the picture's edge
/// (which would end the connection).
pub fn inside(part: [f64; 4], size: (u32, u32)) -> [f64; 4] {
    let span = |from: f64, length: f64, whole: u32| {
        let most = f64::from(whole) * 256.;
        let start = (from * 256.).floor().clamp(0., most - 1.);
        let end = ((from + length) * 256.).ceil().clamp(start + 1., most);
        (start / 256., (end - start) / 256.)
    };
    let (left, wide) = span(part[0], part[2], size.0);
    let (top, high) = span(part[1], part[3], size.1);
    [left, top, wide, high]
}

/// Where a plane goes: whole units of the window. To fill its `hole` it may reach a little under the edge. Without
/// one it goes to the nearest.
///
/// `all` is where the whole picture would be, `clip` what may be seen of it, `tile` the picture in its texture.
pub fn place_of(all: Area, clip: Area, tile: Bounds<DevicePixels>, scale: f32, hole: bool) -> Option<Place> {
    let clip = all.intersect(&clip);
    if clip.is_empty() {
        return None;
    }
    let scale = f64::from(scale);
    let axis = |from: f32, length: f32, whole: f32, wide: f32, tile: i32, texels: i32| {
        let (start, end) = (f64::from(from) / scale, f64::from(from + length) / scale);
        let (start, end) = if hole {
            (start.floor(), end.ceil())
        } else {
            (start.round(), end.round().max(start.round() + 1.))
        };
        let texel = |at: f64| f64::from(tile) + (at * scale - f64::from(whole)) / f64::from(wide) * f64::from(texels);
        (
            start as i32,
            (end - start) as i32,
            texel(start),
            texel(end) - texel(start),
        )
    };
    let (origin, size) = (clip.origin, clip.size);
    let (all, full) = (all.origin, all.size);
    let across = axis(
        origin.x.0,
        size.width.0,
        all.x.0,
        full.width.0,
        tile.origin.x.0,
        tile.size.width.0,
    );
    let down = axis(
        origin.y.0,
        size.height.0,
        all.y.0,
        full.height.0,
        tile.origin.y.0,
        tile.size.height.0,
    );
    Some(Place {
        at: [across.0, down.0, across.1, down.1],
        part: [across.2, down.2, across.3, down.3],
    })
}

/// An image's own surface, which the platform made.
pub trait Plane: Send {
    /// Shows a file. False when only the window's next frame can.
    fn turn(&mut self, slot: usize) -> bool;
    /// Shows these pixels. False when only the window's next frame can.
    fn draw(&mut self, pixels: &[u8]) -> bool;
    /// The compositor showed the last change, and wants the next.
    fn ready(&mut self);
    /// The compositor is done with one of its buffers: what waited for one goes on.
    fn released(&mut self);
    /// The last change was seen and nothing reads the file: the other program may draw in it.
    fn free(&self, slot: usize) -> bool;
    /// It has a picture and a place: the window has a hole for it, or leaves it out.
    fn mapped(&self) -> bool;
    /// Where it is from the window's next frame on, as many times as the window has it. Nowhere takes it off
    /// the screen.
    fn place(&mut self, places: &[Place]);
    /// Over the planes raised before it.
    fn raise(&self);
    /// The window's frame is on its way: it shows new pictures by itself again.
    fn follow(&mut self);
}

/// The surface over the window that small images share.
pub trait Sheet: Send {
    /// Where they are from the window's next frame on. False when it can't show them.
    fn place(&mut self, spots: Vec<Spot>, room: Option<Room>, images: &Images) -> bool;
    /// Some of them may have new pixels.
    fn changed(&mut self, images: &Images);
    /// The compositor showed the last change, and wants the next.
    fn ready(&mut self, images: &Images);
    /// The compositor is done with one of its buffers.
    fn released(&mut self, images: &Images);
    /// The last change was seen.
    fn free(&self) -> bool;
    fn has(&self, id: ImageId) -> bool;
    fn room(&self) -> Option<Room>;
    /// The window's frame is on its way: it shows changes by itself again.
    fn follow(&mut self);
}

/// The images there are, for a [`Sheet`].
pub struct Images<'a>(&'a [Live]);

impl Images<'_> {
    pub fn newest(&self, id: ImageId) -> Option<Newest<'_>> {
        let live = self.0.iter().find(|live| live.id == id)?;
        let Source::Pixels {
            width, height, bytes, ..
        } = &live.source
        else {
            return None;
        };
        Some(Newest {
            width: *width,
            height: *height,
            bytes,
            version: live.version,
        })
    }
}

/// What a plane is made of.
pub enum Content<'a> {
    Files(&'a [External], usize),
    Pixels {
        width: u32,
        height: u32,
        bytes: &'a [u8],
        see_through: bool,
    },
}

enum Way {
    /// A texture of the window's.
    Texture,
    /// The window has a hole for it. None until the platform made the plane.
    Plane(Option<Box<dyn Plane>>),
    /// Over the window while it is `up`, which leaves it out. Else a texture. `shared`: on the window's [`Sheet`],
    /// not on a plane of its own.
    Above {
        plane: Option<Box<dyn Plane>>,
        up: bool,
        shared: bool,
    },
}

impl Way {
    fn plane(&mut self) -> Option<&mut Option<Box<dyn Plane>>> {
        match self {
            Way::Texture => None,
            Way::Plane(plane) | Way::Above { plane, .. } => Some(plane),
        }
    }
}

pub struct Live {
    id: ImageId,
    way: Way,
    source: Source,
    /// The file shown.
    slot: usize,
    shown: Shown,
    /// It changed since its window's last frame.
    turned: bool,
    /// Its hole's texture is still empty.
    fresh: bool,
    /// The last frame that had it.
    frame: u64,
    /// Counts its pixels' changes.
    version: u64,
}

impl Live {
    /// The window has a hole for it from now on, whose texture is still empty.
    fn cut(&mut self) {
        if let Way::Texture = self.way {
            self.way = Way::Plane(None);
        }
        (self.fresh, self.shown) = (true, Shown::Yes);
    }
}

static ALL: Mutex<Vec<Live>> = Mutex::new(Vec::new());
/// Planes of images that are gone. The window may still show its hole: they go with its next frame.
static GONE: Mutex<Vec<Box<dyn Plane>>> = Mutex::new(Vec::new());
/// Each window's. Locked after [`ALL`].
static SHEETS: Mutex<Vec<(u64, Box<dyn Sheet>)>> = Mutex::new(Vec::new());
/// Whether the platform can make a plane of these files.
type Can = fn(&[External]) -> bool;
/// None: it makes no planes.
static PLANES: Mutex<Option<Can>> = Mutex::new(None);

/// From now on images get planes, those with files when `can` says so.
pub fn planes(can: Can) {
    *PLANES.lock() = Some(can);
}

/// Calls `then` with the plane of the image `id`, which `make` makes if there is none yet.
pub fn with_plane(
    id: ImageId,
    make: impl FnOnce(Content) -> Option<Box<dyn Plane>>,
    then: impl FnOnce(&mut dyn Plane),
) {
    let mut all = ALL.lock();
    let Some(live) = all.iter_mut().find(|live| live.id == id) else {
        return;
    };
    let Some(plane) = live.way.plane() else { return };
    if plane.is_none() {
        *plane = make(match &live.source {
            Source::Files(files) => Content::Files(files, live.slot),
            Source::Pixels {
                width,
                height,
                bytes,
                see_through,
                ..
            } => Content::Pixels {
                width: *width,
                height: *height,
                bytes,
                see_through: *see_through,
            },
        });
    }
    if let Some(plane) = plane {
        then(plane.as_mut());
    }
}

/// The compositor showed the last change of the image `id`.
pub fn ready(id: ImageId) {
    with_plane(id, |_| None, |plane| plane.ready());
}

/// The compositor let go of a buffer of the image `id`.
pub fn released(id: ImageId) {
    with_plane(id, |_| None, |plane| plane.released());
}

/// A plane can't show its files after all.
pub fn refuse(id: ImageId) {
    painted(id, Shown::No);
}

/// The planes whose image is gone, after a frame without them.
pub fn take_gone() -> Vec<Box<dyn Plane>> {
    std::mem::take(&mut *GONE.lock())
}

/// What the window does where an image is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hole {
    /// Draws it: it is a texture.
    None,
    Cut,
    /// Leaves it out: it is above the window, or its plane has nothing to show yet.
    Out,
}

pub fn hole(id: ImageId) -> Hole {
    ALL.lock()
        .iter()
        .find(|live| live.id == id)
        .map_or(Hole::None, |live| match &live.way {
            Way::Plane(Some(plane)) if plane.mapped() => Hole::Cut,
            Way::Plane(_) | Way::Above { up: true, .. } => Hole::Out,
            Way::Texture | Way::Above { .. } => Hole::None,
        })
}

/// Whether the image `id` has planes, and whether they are above the window.
pub fn above(id: ImageId) -> Option<bool> {
    ALL.lock()
        .iter()
        .find(|live| live.id == id)
        .and_then(|live| match &live.way {
            Way::Texture => None,
            Way::Plane(_) => Some(false),
            Way::Above { .. } => Some(true),
        })
}

/// Shows an image that can be above the window there, at `places`, or lets the window draw it.
pub fn lift(id: ImageId, make: impl FnOnce(Content) -> Option<Box<dyn Plane>>, places: Option<&[Place]>) {
    let mut lifted = false;
    let make = |content: Content| if places.is_some() { make(content) } else { None };
    with_plane(id, make, |plane| {
        plane.place(places.unwrap_or_default());
        lifted = plane.mapped();
    });
    if let Some(Live {
        way: Way::Above { up, shared, .. },
        ..
    }) = ALL.lock().iter_mut().find(|live| live.id == id)
    {
        (*up, *shared) = (lifted, false);
    }
}

/// Puts small images on the sheet of the window `key`, which `make` makes if there is none yet. Those of `spots`
/// are over the window from its next frame on, or are the window's again when this isn't possible.
pub fn spread(
    key: u64,
    make: impl FnOnce() -> Option<Box<dyn Sheet>>,
    spots: Vec<Spot>,
    room: impl FnOnce(Option<Room>) -> Option<Room>,
) {
    let mut all = ALL.lock();
    let mut sheets = SHEETS.lock();
    let at = sheets.iter().position(|(known, _)| *known == key);
    let sheet = match at {
        Some(at) => Some(at),
        None if spots.is_empty() => return,
        None => make().map(|sheet| {
            sheets.push((key, sheet));
            sheets.len() - 1
        }),
    };
    let there: Vec<ImageId> = spots.iter().map(|spot| spot.image).collect();
    let shown = sheet.is_some_and(|at| {
        let sheet = &mut sheets[at].1;
        let room = room(sheet.room());
        sheet.place(spots, room, &Images(&all))
    });
    for live in all.iter_mut().filter(|live| there.contains(&live.id)) {
        if let Way::Above { plane, up, shared } = &mut live.way {
            (*up, *shared) = (shown, true);
            GONE.lock().extend(plane.take());
        }
    }
}

/// Calls `then` with the sheet of the window `key`, or with all of them.
pub fn with_sheets(key: Option<u64>, mut then: impl FnMut(&mut dyn Sheet, &Images)) {
    let all = ALL.lock();
    for (known, sheet) in SHEETS.lock().iter_mut() {
        if key.is_none_or(|key| key == *known) {
            then(sheet.as_mut(), &Images(&all));
        }
    }
}

/// Shows the changes of the images that share a surface, all at once.
pub fn flush() {
    with_sheets(None, |sheet, images| sheet.changed(images));
}

/// The window `key` is gone.
pub fn drop_sheet(key: u64) {
    let gone = {
        let mut sheets = SHEETS.lock();
        sheets
            .iter()
            .position(|(known, _)| *known == key)
            .map(|at| sheets.swap_remove(at))
    };
    drop(gone);
}

/// The window has a hole for the image `id` from now on. For tests: the window does it with the first frame.
#[doc(hidden)]
pub fn cut(id: ImageId) {
    if let Some(live) = ALL.lock().iter_mut().find(|live| live.id == id) {
        live.cut();
    }
}

fn add(id: ImageId, source: Source) {
    withdraw(id);
    let see_through = matches!(source, Source::Pixels { see_through: true, .. });
    let way = if see_through && PLANES.lock().is_some() {
        Way::Above {
            plane: None,
            up: false,
            shared: false,
        }
    } else {
        Way::Texture
    };
    let mut all = ALL.lock();
    all.push(Live {
        id,
        way,
        source,
        slot: 0,
        shown: Shown::Waiting,
        turned: false,
        fresh: false,
        frame: 0,
        version: 0,
    });
}

/// Uses `files` as the textures of the image `id`, until [`withdraw`].
pub fn offer(id: ImageId, files: Vec<External>) {
    add(id, Source::Files(files));
}

/// Gives the image `id` a texture of its own, empty until [`draw`].
pub fn offer_pixels(id: ImageId, width: u32, height: u32) {
    pixels(id, width, height, false);
}

/// The same for an image that isn't opaque: what the window has under it shows through.
pub fn offer_see_through(id: ImageId, width: u32, height: u32) {
    pixels(id, width, height, true);
}

fn pixels(id: ImageId, width: u32, height: u32, see_through: bool) {
    let bytes = vec![0; width as usize * height as usize * 4];
    add(
        id,
        Source::Pixels {
            width,
            height,
            bytes,
            sent: true,
            see_through,
        },
    );
}

pub fn withdraw(id: ImageId) {
    let mut all = ALL.lock();
    let Some(at) = all.iter().position(|live| live.id == id) else {
        return;
    };
    if let Some(Some(plane)) = all.swap_remove(at).way.plane().map(Option::take) {
        GONE.lock().push(plane);
    }
}

/// How it went with an image given to [`offer`].
pub fn shown(id: ImageId) -> Option<Shown> {
    ALL.lock().iter().find(|live| live.id == id).map(|live| live.shown)
}

/// Its textures are made (or can't be): what [`shown`] says from now on.
pub fn painted(id: ImageId, how: Shown) {
    if let Some(live) = ALL.lock().iter_mut().find(|live| live.id == id) {
        live.shown = how;
    }
}

/// What became of a new picture or new pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Drawn {
    /// They are the ones it had.
    Same,
    /// On their way to the screen: there is nothing left to do.
    Done,
    /// A frame is all it takes: the caller asks for one.
    Live,
    /// The image wasn't painted yet.
    Waiting,
}

fn changed(live: &mut Live) -> Drawn {
    let told = match (&mut live.way, &live.source) {
        (Way::Plane(Some(plane)), Source::Files(_)) => plane.turn(live.slot),
        // Shown by `flush`, with the others that changed.
        (
            Way::Above {
                up: true, shared: true, ..
            },
            _,
        ) => true,
        (
            Way::Plane(Some(plane))
            | Way::Above {
                plane: Some(plane),
                up: true,
                ..
            },
            Source::Pixels { bytes, .. },
        ) => plane.draw(bytes),
        // Out of sight since its first frame: its plane is made with the newest when it comes in.
        (Way::Plane(None), _) => true,
        _ => false,
    };
    if told {
        return Drawn::Done;
    }
    live.turned = live.shown == Shown::Yes;
    if live.turned {
        Drawn::Live
    } else {
        Drawn::Waiting
    }
}

/// Shows another of the image's files.
pub fn turn(id: ImageId, slot: usize) -> Drawn {
    let mut all = ALL.lock();
    all.iter_mut()
        .find(|live| live.id == id)
        .map_or(Drawn::Waiting, |live| {
            live.slot = slot;
            changed(live)
        })
}

/// The last change was seen, and nothing reads this file: the other program may draw in it.
pub fn free(id: ImageId, slot: usize) -> bool {
    ALL.lock()
        .iter()
        .find(|live| live.id == id)
        .is_none_or(|live| match &live.way {
            Way::Above {
                up: true, shared: true, ..
            } => SHEETS.lock().iter().any(|(_, sheet)| sheet.has(id) && sheet.free()),
            Way::Plane(plane) | Way::Above { plane, up: true, .. } => {
                plane.as_ref().is_some_and(|plane| plane.free(slot))
            }
            Way::Texture | Way::Above { .. } => true,
        })
}

/// Gives an image of [`offer_pixels`] new pixels (BGRA, as large as offered).
pub fn draw(id: ImageId, pixels: Vec<u8>) -> Drawn {
    let mut all = ALL.lock();
    let Some(live) = all.iter_mut().find(|live| live.id == id) else {
        return Drawn::Waiting;
    };
    match &mut live.source {
        Source::Pixels { bytes, sent, .. } if bytes.len() == pixels.len() && *bytes != pixels => {
            (*bytes, *sent) = (pixels, false);
            live.version += 1;
        }
        _ => return Drawn::Same,
    }
    changed(live)
}

/// An image changed since its window's last frame: the window has to present, even with nothing to draw anew.
pub fn turned() -> bool {
    ALL.lock().iter().any(|live| live.turned)
}

/// The window's frames so far.
static FRAMES: AtomicU64 = AtomicU64::new(0);

/// A frame of the window begins.
pub fn begin() {
    FRAMES.fetch_add(1, Ordering::Relaxed);
}

/// The image `id` is in this frame: the file to show of it.
pub fn slot(id: ImageId) -> usize {
    ALL.lock().iter_mut().find(|live| live.id == id).map_or(0, |live| {
        live.frame = FRAMES.load(Ordering::Relaxed);
        live.slot
    })
}

/// Whether the image `id` was in the window's last frame, or over it.
pub fn in_sight(id: ImageId) -> bool {
    let last = FRAMES.load(Ordering::Relaxed);
    let all = ALL.lock();
    let Some(live) = all.iter().find(|live| live.id == id) else {
        return false;
    };
    matches!(live.way, Way::Above { up: true, .. }) || last > 0 && live.frame == last
}

/// A frame with the image `id` begins, and has every change up to here. `send` gets the pixels its texture doesn't
/// have yet, if there are any, after their width and height.
pub fn frame(id: ImageId, send: impl FnOnce(u32, u32, &[u8])) {
    let mut all = ALL.lock();
    let Some(live) = all.iter_mut().find(|live| live.id == id) else {
        return;
    };
    live.turned = false;
    match (&live.way, &mut live.source) {
        // The hole's one pixel.
        (Way::Plane(_), _) => {
            if std::mem::take(&mut live.fresh) {
                send(1, 1, &[255; 4]);
            }
        }
        // Its texture gets the newest once it is needed.
        (Way::Above { up: true, .. }, _) => {}
        (
            _,
            Source::Pixels {
                width,
                height,
                bytes,
                sent,
                ..
            },
        ) => {
            if !std::mem::replace(sent, true) {
                send(*width, *height, bytes);
            }
        }
        (_, Source::Files(_)) => {}
    }
}

/// What the renderer makes for an image, the first time it is painted.
pub enum Wanted<'a> {
    /// One white pixel: the window has a hole there.
    Hole,
    /// A texture as large as this. Its pixels come with [`frame`].
    Own { width: u32, height: u32 },
    /// One of each.
    Files(&'a [External]),
}

/// The textures of the image `id`, when it is one of these, as `make` makes them. None from it: this card or driver
/// can't. They are made again when the graphics device was lost, so the files and pixels stay with the image.
pub fn wanted<T>(id: ImageId, make: impl FnOnce(Wanted) -> Option<T>) -> Option<T> {
    let mut all = ALL.lock();
    let live = all.iter_mut().find(|live| live.id == id)?;
    let can = *PLANES.lock();
    let plane = matches!(live.way, Way::Plane(_))
        || can.is_some_and(|can| match &live.source {
            Source::Files(files) => !files.is_empty() && can(files),
            Source::Pixels { see_through, .. } => !see_through,
        });
    if plane {
        live.cut();
        return make(Wanted::Hole);
    }
    let made = make(match &mut live.source {
        Source::Files(files) => Wanted::Files(files),
        Source::Pixels {
            width, height, sent, ..
        } => {
            *sent = false;
            Wanted::Own {
                width: *width,
                height: *height,
            }
        }
    });
    live.shown = if made.is_some() { Shown::Yes } else { Shown::No };
    made
}

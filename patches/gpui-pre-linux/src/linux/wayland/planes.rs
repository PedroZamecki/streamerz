//! Images that change by themselves, as surfaces of their own under or over the window (Streamerz patch, see
//! `external.rs` of gpui-pre-wgpu).
//!
//! The window has a hole where such an image is, and the compositor shows both together. What the window
//! draws over the image (an outline, a menu, a dialog) stays over it. A new picture is a few bytes written to
//! the compositor: no frame of the window, no graphics card work of ours, and nothing at all while the
//! window is hidden, as the compositor then stops asking.
//!
//! The places come from the scene being drawn, so scrolling, clipping and pages shown as last drawn need
//! nothing of their own. A plane moves with the very frame that moves its hole.
//!
//! The small ones over the window share a surface ([`Layer`]).
use std::{
    os::fd::{AsFd as _, AsRawFd as _, FromRawFd as _, OwnedFd},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
};

use gpui::{ImageId, Scene};
use gpui_wgpu::{
    WgpuAtlas,
    external::{self, Content, External, Images, Place, Plane, Sheet},
    layer::{self, Blocks, Rect, Room, Spot},
};
use wayland_client::{
    Connection, Dispatch, Proxy, QueueHandle,
    protocol::{
        wl_buffer::{self, WlBuffer},
        wl_callback::{self, WlCallback},
        wl_compositor::WlCompositor,
        wl_shm::{Format, WlShm},
        wl_subcompositor::WlSubcompositor,
        wl_subsurface::WlSubsurface,
        wl_surface::WlSurface,
    },
};
use wayland_protocols::wp::{
    linux_dmabuf::zv1::client::{
        zwp_linux_buffer_params_v1::{self, Flags, ZwpLinuxBufferParamsV1},
        zwp_linux_dmabuf_v1::{self, ZwpLinuxDmabufV1},
    },
    viewporter::client::{wp_viewport::WpViewport, wp_viewporter::WpViewporter},
};

use super::client::{Globals, WaylandClientStatePtr};

/// The pixel layouts the compositor reads.
static LAYOUTS: Mutex<Vec<(u32, u64)>> = Mutex::new(Vec::new());
/// Pixels are written in turn to this many buffers.
const BUFFERS: usize = 3;

type Queue = QueueHandle<WaylandClientStatePtr>;

/// From now on images that change by themselves are planes, if the compositor can.
pub(super) fn start(globals: &Globals) {
    let can = globals.subcompositor.is_some() && globals.viewporter.is_some();
    // Both ways are measured and tested on one computer.
    if can && std::env::var_os("STREAMERZ_NO_PLANES").is_none() {
        external::planes(readable);
    }
}

/// The same bytes without their alpha: OBS's pictures cover everything.
fn opaque(format: u32) -> u32 {
    match &format.to_le_bytes() {
        b"AB24" => u32::from_le_bytes(*b"XB24"),
        b"AR24" => u32::from_le_bytes(*b"XR24"),
        _ => format,
    }
}

fn layout(file: &External) -> Option<u32> {
    let layouts = LAYOUTS.lock().ok()?;
    [opaque(file.format), file.format]
        .into_iter()
        .find(|format| layouts.contains(&(*format, file.modifier)))
}

fn readable(files: &[External]) -> bool {
    files.iter().all(|file| layout(file).is_some())
}

/// Who hears what became of a surface.
#[derive(Clone, Copy)]
enum Owner {
    Image(ImageId),
    /// The layer of the window with this key.
    Layer(u64),
}

/// Whether the compositor still reads a buffer, and whose it is when that one waits for it.
#[derive(Default)]
pub(crate) struct Held(AtomicBool, Option<Owner>);

/// A buffer, which the compositor reads from when it is shown until it says it is done.
struct Buffer {
    it: WlBuffer,
    held: Arc<Held>,
}

impl Buffer {
    fn show(&self, on: &WlSurface) {
        self.held.0.store(true, Ordering::Release);
        on.attach(Some(&self.it), 0, 0);
    }
    fn free(&self) -> bool {
        !self.held.0.load(Ordering::Acquire)
    }
}

impl Drop for Buffer {
    fn drop(&mut self) {
        self.it.destroy();
    }
}

/// A file on its way to be a buffer.
pub(crate) struct Making {
    image: ImageId,
    made: Mutex<Option<WlBuffer>>,
}

enum Pictures {
    /// Of another program: `made` until all of them are buffers.
    Files { made: Vec<Arc<Making>>, all: Vec<Buffer> },
    /// Ours, in one piece of memory.
    Pixels { memory: std::fs::File, all: Vec<Buffer>, bytes: Vec<u8>, row: usize },
}

impl Pictures {
    fn buffer(&self, shown: Option<usize>) -> Option<&Buffer> {
        let (Self::Files { all, .. } | Self::Pixels { all, .. }) = self;
        all.get(shown?)
    }
}

/// One place of the image. Those with none are kept for the next that comes in sight.
struct View {
    it: WlSurface,
    sub: WlSubsurface,
    viewport: WpViewport,
    place: Option<Place>,
}

/// What makes them.
struct Maker {
    qh: Queue,
    compositor: WlCompositor,
    subcompositor: WlSubcompositor,
    viewporter: WpViewporter,
    parent: WlSurface,
    /// Over the window, not under it.
    above: bool,
}

impl Maker {
    fn view(&self) -> View {
        let Self { qh, compositor, subcompositor, viewporter, parent, above } = self;
        let it = compositor.create_surface(qh, ());
        let sub = subcompositor.get_subsurface(&it, parent, qh, ());
        let viewport = viewporter.get_viewport(&it, qh, ());
        if *above {
            // The mouse goes to the window behind it.
            let nothing = compositor.create_region(qh, ());
            it.set_input_region(Some(&nothing));
            nothing.destroy();
        } else {
            sub.place_below(parent);
        }
        View { it, sub, viewport, place: None }
    }
}

impl View {
    fn show(&self, buffer: &Buffer, (top, height): (i32, i32)) {
        buffer.show(&self.it);
        self.it.damage_buffer(0, top, i32::MAX, height);
    }
}

impl Drop for View {
    fn drop(&mut self) {
        self.viewport.destroy();
        self.sub.destroy();
        self.it.destroy();
    }
}

struct Surface {
    image: ImageId,
    maker: Maker,
    views: Vec<View>,
    size: (u32, u32),
    pictures: Pictures,
    /// The file to show.
    slot: usize,
    /// The buffer shown, while it is in sight.
    shown: Option<usize>,
    /// The compositor hasn't shown the last change yet.
    waiting: bool,
    /// Changed meanwhile.
    late: bool,
    /// What it was told waits for the window's next frame.
    tied: bool,
}

const ALL: (i32, i32) = (0, i32::MAX);

impl Surface {
    /// Makes the newest picture the one shown. False when there is none to show now.
    fn fill(&mut self) -> bool {
        match &mut self.pictures {
            Pictures::Files { made, all } => {
                if all.is_empty() {
                    let ready = |one: &Arc<Making>| one.made.lock().ok()?.clone();
                    if made.iter().any(|one| ready(one).is_none()) {
                        // The compositor still looks at them.
                        return false;
                    }
                    let taken = made.drain(..).filter_map(|one| {
                        let it = ready(&one)?;
                        let held = it.data::<Arc<Held>>()?.clone();
                        Some(Buffer { it, held })
                    });
                    *all = taken.collect();
                }
                if self.slot >= all.len() {
                    return false;
                }
                self.shown = Some(self.slot);
            }
            Pictures::Pixels { memory, all, bytes, .. } => {
                let Some(free) = all.iter().position(Buffer::free) else { return false };
                let at = (free * bytes.len()) as u64;
                if std::os::unix::fs::FileExt::write_all_at(memory, bytes, at).is_err() {
                    return false;
                }
                self.shown = Some(free);
            }
        }
        self.late = false;
        true
    }

    fn placed(&self) -> bool {
        self.views.iter().any(|view| view.place.is_some())
    }

    /// It has something new. False when only the window's next frame can show it.
    fn change(&mut self, damage: (i32, i32)) -> bool {
        if self.mapped() {
            self.update(damage);
        }
        // With no place it is out of sight, and shows the newest when it comes back.
        self.shown.is_some() || !self.placed()
    }

    /// Shows the newest picture now, by itself.
    fn update(&mut self, damage: (i32, i32)) {
        if self.waiting || !self.fill() {
            self.late = true;
            return;
        }
        // Sent by the event loop before it waits, together with the other planes'.
        let Some(buffer) = self.pictures.buffer(self.shown) else { return };
        for view in self.views.iter().filter(|view| view.place.is_some()) {
            view.show(buffer, damage);
        }
        self.ask();
        for view in self.views.iter().filter(|view| view.place.is_some()) {
            view.it.commit();
        }
    }

    /// Has the compositor say when the next commit of the first view was shown.
    fn ask(&mut self) {
        if let Some(view) = self.views.iter().find(|view| view.place.is_some()) {
            view.it.frame(&self.maker.qh, PlaneFrame(Owner::Image(self.image)));
            self.waiting = true;
        }
    }
}

impl Plane for Surface {
    fn turn(&mut self, slot: usize) -> bool {
        self.slot = slot;
        self.change(ALL)
    }

    fn draw(&mut self, pixels: &[u8]) -> bool {
        let Pictures::Pixels { bytes, row, .. } = &mut self.pictures else { return false };
        if bytes.len() != pixels.len() {
            return false;
        }
        let new = own(pixels, self.maker.above);
        // Only the rows that changed are read again.
        let mut rows = bytes.chunks_exact(*row).zip(new.chunks_exact(*row));
        let top = rows.position(|(old, new)| old != new).unwrap_or(0);
        let more = rows.rposition(|(old, new)| old != new).map_or(1, |last| last + 2);
        let damage = if self.late { ALL } else { (top as i32, more as i32) };
        bytes.copy_from_slice(&new);
        self.change(damage)
    }

    fn ready(&mut self) {
        self.waiting = false;
        self.released();
    }

    fn released(&mut self) {
        if self.late && !self.waiting && self.mapped() {
            self.update(ALL);
        }
    }

    fn free(&self, slot: usize) -> bool {
        // Not shown yet, the compositor still has the last one: asking for more is no use.
        self.placed()
            && !self.waiting
            && match &self.pictures {
                Pictures::Files { all, .. } => all.get(slot).is_none_or(Buffer::free),
                Pictures::Pixels { .. } => true,
            }
    }

    fn mapped(&self) -> bool {
        self.shown.is_some() && self.placed()
    }

    fn place(&mut self, places: &[Place]) {
        while self.views.len() < places.len() {
            self.views.push(self.maker.view());
        }
        let known = self.shown.is_some();
        let now = |n: usize| places.get(n).copied();
        if (0..self.views.len()).all(|n| self.views[n].place == now(n)) && (known || places.is_empty()) {
            return;
        }
        if places.is_empty() {
            (self.shown, self.waiting) = (None, false);
        } else if !known {
            self.fill();
        }
        let buffer = self.pictures.buffer(self.shown);
        let mut asked = false;
        for (n, view) in self.views.iter_mut().enumerate() {
            let place = now(n);
            if view.place == place && known {
                continue;
            }
            view.place = place;
            view.sub.set_sync();
            self.tied = true;
            match (place, buffer) {
                (None, _) => view.it.attach(None, 0, 0),
                (_, None) => continue,
                (Some(Place { at: [x, y, width, height], part }), Some(buffer)) => {
                    let [left, top, wide, high] = external::inside(part, self.size);
                    view.sub.set_position(x, y);
                    view.viewport.set_source(left, top, wide, high);
                    view.viewport.set_destination(width, height);
                    view.show(buffer, ALL);
                    if n == 0 {
                        // Its last change may never be shown now.
                        view.it.frame(&self.maker.qh, PlaneFrame(Owner::Image(self.image)));
                        asked = true;
                    }
                }
            }
            view.it.commit();
        }
        self.waiting |= asked;
    }

    fn raise(&self) {
        if !self.maker.above {
            // Right below the window, so over the planes raised before it.
            for view in &self.views {
                view.sub.place_below(&self.maker.parent);
            }
        }
    }

    fn follow(&mut self) {
        if std::mem::take(&mut self.tied) {
            for view in &self.views {
                view.sub.set_desync();
            }
        }
    }
}

/// Pixels as the compositor takes them. Under the window they cover everything, so there is nothing to change.
fn own(pixels: &[u8], see_through: bool) -> std::borrow::Cow<'_, [u8]> {
    if !see_through {
        return pixels.into();
    }
    // A colour is as strong as its pixel covers.
    let mut out = pixels.to_vec();
    for [blue, green, red, alpha] in out.as_chunks_mut().0 {
        for part in [blue, green, red] {
            *part = ((u16::from(*part) * u16::from(*alpha) + 127) / 255) as u8;
        }
    }
    out.into()
}

/// Memory the compositor can read too.
fn memory(length: usize) -> Option<std::fs::File> {
    // SAFETY: the name is a constant, and the file is owned once.
    let file = unsafe {
        let fd = libc::memfd_create(c"streamerz-plane".as_ptr(), libc::MFD_CLOEXEC);
        (fd >= 0).then(|| OwnedFd::from_raw_fd(fd))?
    };
    let file = std::fs::File::from(file);
    file.set_len(length as u64).ok()?;
    Some(file)
}

fn maker(globals: &Globals, parent: &WlSurface, above: bool) -> Option<Maker> {
    Some(Maker {
        qh: globals.qh.clone(),
        compositor: globals.compositor.clone(),
        subcompositor: globals.subcompositor.clone()?,
        viewporter: globals.viewporter.clone()?,
        parent: parent.clone(),
        above,
    })
}

fn surface(globals: &Globals, parent: &WlSurface, image: ImageId, content: Content) -> Option<Surface> {
    let qh = globals.qh.clone();
    let mut above = false;
    let (size, slot, pictures) = match content {
        Content::Files(files, slot) => {
            let dmabuf = globals.dmabuf.as_ref()?;
            let mut all = vec![];
            for file in files {
                let making = Arc::new(Making { image, made: Mutex::new(None) });
                let params = dmabuf.create_params(&qh, making.clone());
                let (high, low) = ((file.modifier >> 32) as u32, file.modifier as u32);
                params.add(file.file.as_fd(), 0, file.offset, file.stride, high, low);
                params.create(file.width as i32, file.height as i32, layout(file)?, Flags::empty());
                all.push(making);
            }
            let first = files.first()?;
            ((first.width, first.height), slot, Pictures::Files { made: all, all: vec![] })
        }
        Content::Pixels { width, height, bytes, see_through } => {
            above = see_through;
            let whole = bytes.len() * BUFFERS;
            let memory = memory(whole)?;
            let pool = globals.shm.create_pool(memory.as_fd(), i32::try_from(whole).ok()?, &qh, ());
            let row = width as usize * 4;
            let all = (0..BUFFERS)
                .map(|n| {
                    let held = Arc::new(Held(AtomicBool::default(), Some(Owner::Image(image))));
                    let at = (n * bytes.len()) as i32;
                    let (width, height) = (width as i32, height as i32);
                    let it = pool.create_buffer(at, width, height, row as i32, Format::Argb8888, &qh, held.clone());
                    Buffer { it, held }
                })
                .collect();
            pool.destroy();
            let bytes = own(bytes, see_through).into_owned();
            ((width, height), 0, Pictures::Pixels { memory, all, bytes, row })
        }
    };
    Some(Surface {
        image,
        maker: maker(globals, parent, above)?,
        views: vec![],
        size,
        pictures,
        slot,
        shown: None,
        waiting: false,
        late: false,
        tied: false,
    })
}

/// Memory of a buffer, open here as well.
struct Memory(std::ptr::NonNull<u8>, usize);

// SAFETY: nobody else in this process has the address.
unsafe impl Send for Memory {}

impl Memory {
    fn of(file: &std::fs::File, length: usize) -> Option<Self> {
        // SAFETY: a new mapping of a file that is `length` long and never becomes shorter.
        let at = unsafe {
            let how = libc::PROT_READ | libc::PROT_WRITE;
            libc::mmap(std::ptr::null_mut(), length, how, libc::MAP_SHARED, file.as_raw_fd(), 0)
        };
        (at != libc::MAP_FAILED).then_some(Self(std::ptr::NonNull::new(at.cast())?, length))
    }

    fn bytes(&mut self) -> &mut [u8] {
        // SAFETY: mapped until it is dropped. The compositor only reads, and not while the buffer is free.
        unsafe { std::slice::from_raw_parts_mut(self.0.as_ptr(), self.1) }
    }
}

impl Drop for Memory {
    fn drop(&mut self) {
        // SAFETY: mapped by `of`, once.
        unsafe { libc::munmap(self.0.as_ptr().cast(), self.1) };
    }
}

/// One buffer of a [`Layer`].
struct Page {
    buffer: Buffer,
    memory: Memory,
    /// What changed since it was painted.
    stale: Vec<Rect>,
}

/// The surface over the window that its small images share.
struct Layer {
    key: u64,
    maker: Maker,
    shm: WlShm,
    view: View,
    spots: Vec<Spot>,
    room: Option<Room>,
    blocks: Blocks,
    /// The images' versions on it.
    versions: Vec<(ImageId, u64)>,
    pages: Vec<Page>,
    /// Those the compositor may show until the window's next frame.
    old: Vec<Page>,
    /// What changed since the last commit.
    news: Vec<Rect>,
    /// It is on the screen.
    mapped: bool,
    /// As in [`Surface`].
    waiting: bool,
    late: bool,
    tied: bool,
}

/// A compositor that keeps more buffers than this isn't given new ones for a change of the images alone.
const PAGES: usize = 4;

impl Layer {
    fn new(globals: &Globals, parent: &WlSurface, key: u64) -> Option<Self> {
        let maker = maker(globals, parent, true)?;
        let view = maker.view();
        let (blocks, room) = (Blocks::default(), None);
        let (spots, versions, pages, old, news) = (vec![], vec![], vec![], vec![], vec![]);
        let (mapped, waiting, late, tied) = (false, false, false, false);
        let shm = globals.shm.clone();
        Some(Self { key, maker, shm, view, spots, room, blocks, versions, pages, old, news, mapped, waiting, late, tied })
    }

    fn page(&self, room: Room) -> Option<Page> {
        let [left, top, right, bottom] = room.at;
        let (width, height) = (right - left, bottom - top);
        let length = width as usize * height as usize * 4;
        let (qh, size) = (&self.maker.qh, i32::try_from(length).ok()?);
        let file = memory(length)?;
        let memory = Memory::of(&file, length)?;
        let held = Arc::new(Held(AtomicBool::default(), Some(Owner::Layer(self.key))));
        let pool = self.shm.create_pool(file.as_fd(), size, qh, ());
        let it = pool.create_buffer(0, width, height, width * 4, Format::Argb8888, qh, held.clone());
        pool.destroy();
        Some(Page { buffer: Buffer { it, held }, memory, stale: vec![room.at] })
    }

    /// Notes where images have pixels it doesn't show yet.
    fn look(&mut self, images: &Images) {
        let mut versions = Vec::with_capacity(self.versions.len());
        for spot in &self.spots {
            let Some(newest) = images.newest(spot.image) else { continue };
            let version = (spot.image, newest.version);
            if !self.versions.contains(&version) {
                layer::note(&mut self.news, spot.seen);
            }
            if !versions.contains(&version) {
                versions.push(version);
            }
        }
        self.versions = versions;
    }

    /// Shows all that is new. False when every buffer is still read, and there may be no more than `most`.
    fn push(&mut self, images: &Images, most: usize) -> bool {
        let Some(room) = self.room else { return false };
        let free = self.pages.iter().position(|page| page.buffer.free()).or_else(|| {
            let page = (self.pages.len() < most).then(|| self.page(room))??;
            self.pages.push(page);
            Some(self.pages.len() - 1)
        });
        let Some(free) = free else { return false };
        let news = std::mem::take(&mut self.news);
        for page in &mut self.pages {
            for part in &news {
                layer::note(&mut page.stale, *part);
            }
        }
        for spot in &self.spots {
            self.blocks.ready(spot, images.newest(spot.image));
        }
        let page = &mut self.pages[free];
        for part in std::mem::take(&mut page.stale) {
            self.blocks.paint(page.memory.bytes(), room.at, part, &self.spots);
        }
        let it = &self.view.it;
        page.buffer.show(it);
        for [left, top, right, bottom] in news.into_iter().filter_map(|part| layer::meet(part, room.at)) {
            it.damage_buffer(left - room.at[0], top - room.at[1], right - left, bottom - top);
        }
        it.frame(&self.maker.qh, PlaneFrame(Owner::Layer(self.key)));
        it.commit();
        (self.mapped, self.waiting, self.late) = (true, true, false);
        true
    }
}

impl Sheet for Layer {
    fn place(&mut self, spots: Vec<Spot>, room: Option<Room>, images: &Images) -> bool {
        self.old.clear();
        let room = room.filter(|_| !spots.is_empty());
        if spots == self.spots && room == self.room && self.mapped == room.is_some() {
            return true;
        }
        for (one, others) in [(&self.spots, &spots), (&spots, &self.spots)] {
            for spot in one.iter().filter(|spot| !others.contains(spot)) {
                layer::note(&mut self.news, spot.seen);
            }
        }
        self.spots = spots;
        self.blocks.keep(&self.spots);
        self.view.sub.set_sync();
        self.tied = true;
        if room != self.room {
            self.old.append(&mut self.pages);
            self.room = room;
            if let Some(room) = room {
                let [left, top, wide, high] = room.units;
                self.view.sub.set_position(left, top);
                self.view.viewport.set_destination(wide, high);
                self.news = vec![room.at];
            }
        }
        if room.is_some() {
            self.look(images);
            // It has to go with the window's frame.
            if self.push(images, 2 * PAGES) {
                return true;
            }
        }
        self.old.append(&mut self.pages);
        (self.spots, self.versions, self.news) = Default::default();
        (self.room, self.mapped, self.waiting, self.late) = (None, false, false, false);
        self.blocks.keep(&[]);
        self.view.it.attach(None, 0, 0);
        self.view.it.commit();
        room.is_none()
    }

    fn changed(&mut self, images: &Images) {
        if !self.mapped {
            return;
        }
        self.look(images);
        if !self.news.is_empty() && (self.waiting || !self.push(images, PAGES)) {
            self.late = true;
        }
    }

    fn ready(&mut self, images: &Images) {
        self.waiting = false;
        self.released(images);
    }

    fn released(&mut self, images: &Images) {
        if self.late && !self.waiting {
            self.changed(images);
        }
    }

    fn free(&self) -> bool {
        self.mapped && !self.waiting
    }

    fn has(&self, id: ImageId) -> bool {
        self.spots.iter().any(|spot| spot.image == id)
    }

    fn room(&self) -> Option<Room> {
        self.room
    }

    fn follow(&mut self) {
        if std::mem::take(&mut self.tied) {
            self.view.sub.set_desync();
        }
    }
}

/// Whether the scene draws something over a sprite of it, other than the sprites at `besides`. Each kind is in the
/// order it is drawn.
fn covered(scene: &Scene, index: usize, besides: &[usize]) -> bool {
    let sprite = &scene.polychrome_sprites[index];
    let area = sprite.bounds.intersect(&sprite.content_mask.bounds);
    macro_rules! over {
        ($($kind:ident)*) => {
            $({
                let from = scene.$kind.partition_point(|one| one.order <= sprite.order);
                scene.$kind[from..]
                    .iter()
                    .any(|one| !one.bounds.intersect(&one.content_mask.bounds).intersect(&area).is_empty())
            })||*
        };
    }
    over!(shadows quads paths underlines monochrome_sprites subpixel_sprites surfaces)
        || scene.polychrome_sprites.iter().enumerate().skip(index + 1).any(|(at, one)| {
            !one.bounds.intersect(&one.content_mask.bounds).intersect(&area).is_empty()
                && besides.binary_search(&at).is_err()
        })
}

/// The planes of a window.
pub(super) struct Planes {
    /// Its layer's.
    key: u64,
    /// From the lowest.
    shown: Vec<ImageId>,
    /// What the window doesn't cover because of them.
    pub holes: Vec<[i32; 4]>,
}

impl Default for Planes {
    fn default() -> Self {
        static KEYS: AtomicU64 = AtomicU64::new(0);
        Self { key: KEYS.fetch_add(1, Ordering::Relaxed), shown: vec![], holes: vec![] }
    }
}

impl Drop for Planes {
    fn drop(&mut self) {
        external::drop_sheet(self.key);
    }
}

/// More places than this over the window, each a surface, cost the compositor more than they save here.
const MOST: usize = 8;
/// Images up to this many pixels wide and high share a surface.
const SMALL: f32 = 256.;

/// An image of the scene that changes by itself.
struct Found {
    image: ImageId,
    above: bool,
    /// None when the window has to draw one of them.
    places: Option<Vec<Place>>,
    /// All of them are small: where they are in the scene.
    small: Option<Vec<usize>>,
}

/// A sprite's place on the layer.
fn spot(scene: &Scene, index: usize, image: ImageId) -> Option<Spot> {
    let sprite = &scene.polychrome_sprites[index];
    let (all, clip) = (sprite.bounds, sprite.content_mask.bounds);
    let round = |at: f32| at.round() as i32;
    // As large wherever it is, so that moving it doesn't resize it.
    let (left, top) = (round(all.origin.x.0), round(all.origin.y.0));
    let all = [left, top, left + round(all.size.width.0).max(1), top + round(all.size.height.0).max(1)];
    let (from, to) = (clip.origin, clip.bottom_right());
    let seen = layer::meet(all, [round(from.x.0), round(from.y.0), round(to.x.0), round(to.y.0)])?;
    Some(Spot { image, all, seen })
}

impl Planes {
    /// Puts the planes where `scene` has their images, with the frame about to be drawn, in a window of `size`
    /// pixels. True when the holes changed.
    pub fn place(
        &mut self,
        globals: &Globals,
        parent: &WlSurface,
        atlas: &WgpuAtlas,
        scene: &Scene,
        scale: f32,
        size: (i32, i32),
    ) -> bool {
        let known = atlas.planes();
        if known.is_empty() && self.shown.is_empty() {
            external::spread(self.key, || None, vec![], |_| None);
            return false;
        }
        let mut found: Vec<Found> = vec![];
        let mut over = 0;
        for (index, sprite) in scene.polychrome_sprites.iter().enumerate() {
            let Some((_, image, above)) = known.iter().find(|(texture, ..)| *texture == sprite.tile.texture_id) else {
                continue;
            };
            let (all, clip) = (sprite.bounds, sprite.content_mask.bounds);
            let Some(place) = external::place_of(all, clip, sprite.tile.bounds, scale, !above) else { continue };
            let at = found.iter().position(|one| one.image == *image).unwrap_or_else(|| {
                found.push(Found { image: *image, above: *above, places: Some(vec![]), small: above.then(Vec::new) });
                found.len() - 1
            });
            let one = &mut found[at];
            let Some(places) = &mut one.places else { continue };
            places.push(place);
            if *above {
                let round = sprite.corner_radii != Default::default();
                if sprite.opacity != 1. || sprite.grayscale != false.into() || round {
                    (one.places, one.small) = (None, None);
                } else if all.size.width.0.max(all.size.height.0) > SMALL {
                    one.small = None;
                } else if let Some(small) = &mut one.small {
                    small.push(index);
                }
            }
        }
        // Those on the layer don't cover each other: it has them in the scene's order. One less may cover others.
        let mut together;
        loop {
            together = found.iter().filter_map(|one| one.small.as_deref()).flatten().copied().collect::<Vec<_>>();
            together.sort_unstable();
            let mut less = false;
            for one in &mut found {
                if one.small.as_ref().is_some_and(|all| all.iter().any(|at| covered(scene, *at, &together))) {
                    (one.places, one.small, less) = (None, None, true);
                }
            }
            if !less {
                break;
            }
        }
        let own = |one: &Found| one.above && one.small.is_none();
        for (index, sprite) in scene.polychrome_sprites.iter().enumerate() {
            let Some((_, image, _)) = known.iter().find(|(texture, ..)| *texture == sprite.tile.texture_id) else {
                continue;
            };
            let Some(one) = found.iter_mut().find(|one| one.image == *image && own(one)) else { continue };
            over += usize::from(one.places.is_some());
            if over > MOST || covered(scene, index, &[]) {
                one.places = None;
            }
        }
        for (_, image, above) in &known {
            if !found.iter().any(|one| one.image == *image) {
                found.push(Found { image: *image, above: *above, places: None, small: None });
            }
        }
        let spots = together.iter().filter_map(|index| {
            let one = found.iter().find(|one| one.small.as_ref().is_some_and(|small| small.contains(index)))?;
            spot(scene, *index, one.image)
        });
        let spots: Vec<_> = spots.collect();
        let (mut shown, mut holes) = (vec![], vec![]);
        for Found { image, above, places, small } in found {
            let make = |content: Content| Some(Box::new(surface(globals, parent, image, content)?) as Box<dyn Plane>);
            if above {
                if small.is_none() {
                    external::lift(image, make, places.as_deref());
                }
                shown.extend(places.map(|_| image));
                continue;
            }
            let Some(places) = places else {
                external::with_plane(image, |_| None, |plane| plane.place(&[]));
                continue;
            };
            external::with_plane(image, make, |plane| {
                plane.place(&places);
                shown.push(image);
                if plane.mapped() {
                    holes.extend(places.iter().map(|place| place.at));
                }
            });
        }
        let layer = || Some(Box::new(Layer::new(globals, parent, self.key)?) as Box<dyn Sheet>);
        let whole = spots.clone();
        external::spread(self.key, layer, spots, |had| layer::room(&whole, had, scale, size));
        if shown != self.shown {
            for image in &shown {
                external::with_plane(*image, |_| None, |plane| plane.raise());
            }
            self.shown = shown;
        }
        std::mem::replace(&mut self.holes, holes.clone()) != holes
    }

    /// The window's frame is on its way: the planes go on by themselves, and those without an image go.
    pub fn follow(&self, atlas: &WgpuAtlas) {
        for (_, image, _) in atlas.planes() {
            external::with_plane(image, |_| None, |plane| plane.follow());
        }
        external::with_sheets(Some(self.key), |sheet, _| sheet.follow());
        drop(external::take_gone());
    }
}

/// Who asked to hear when it was shown.
pub(crate) struct PlaneFrame(Owner);

impl Dispatch<WlCallback, PlaneFrame> for WaylandClientStatePtr {
    fn event(_: &mut Self, _: &WlCallback, event: wl_callback::Event, plane: &PlaneFrame, _: &Connection, _: &Queue) {
        if let wl_callback::Event::Done { .. } = event {
            match plane.0 {
                Owner::Image(image) => external::ready(image),
                Owner::Layer(key) => external::with_sheets(Some(key), |sheet, images| sheet.ready(images)),
            }
        }
    }
}

impl Dispatch<WlBuffer, Arc<Held>> for WaylandClientStatePtr {
    fn event(_: &mut Self, _: &WlBuffer, event: wl_buffer::Event, held: &Arc<Held>, _: &Connection, _: &Queue) {
        if let wl_buffer::Event::Release = event {
            held.0.store(false, Ordering::Release);
            match held.1 {
                Some(Owner::Image(image)) => external::released(image),
                Some(Owner::Layer(key)) => external::with_sheets(Some(key), |sheet, images| sheet.released(images)),
                None => {}
            }
        }
    }
}

impl Dispatch<ZwpLinuxBufferParamsV1, Arc<Making>> for WaylandClientStatePtr {
    fn event(
        _: &mut Self,
        params: &ZwpLinuxBufferParamsV1,
        event: zwp_linux_buffer_params_v1::Event,
        making: &Arc<Making>,
        _: &Connection,
        _: &Queue,
    ) {
        match event {
            zwp_linux_buffer_params_v1::Event::Created { buffer } => {
                if let Ok(mut made) = making.made.lock() {
                    *made = Some(buffer);
                }
            }
            zwp_linux_buffer_params_v1::Event::Failed => external::refuse(making.image),
            _ => {}
        }
        params.destroy();
    }

    fn event_created_child(_: u16, qh: &Queue) -> Arc<dyn wayland_client::backend::ObjectData> {
        qh.make_data::<WlBuffer, Arc<Held>>(Arc::default())
    }
}

impl Dispatch<ZwpLinuxDmabufV1, ()> for WaylandClientStatePtr {
    fn event(
        _: &mut Self,
        _: &ZwpLinuxDmabufV1,
        event: zwp_linux_dmabuf_v1::Event,
        _: &(),
        _: &Connection,
        _: &Queue,
    ) {
        if let zwp_linux_dmabuf_v1::Event::Modifier { format, modifier_hi, modifier_lo } = event {
            let modifier = u64::from(modifier_hi) << 32 | u64::from(modifier_lo);
            if let Ok(mut layouts) = LAYOUTS.lock() {
                layouts.push((format, modifier));
            }
        }
    }
}

wayland_client::delegate_noop!(WaylandClientStatePtr: ignore WlSubcompositor);
wayland_client::delegate_noop!(WaylandClientStatePtr: ignore WlSubsurface);

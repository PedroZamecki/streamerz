//! Images that change by themselves, as surfaces of their own under the window (Streamerz patch, see
//! `external.rs` of gpui-pre-wgpu).
//!
//! The window has a hole where such an image is, and the compositor shows both together. What the window
//! draws over the image (an outline, a menu, a dialog) stays over it. A new picture is a few bytes written to
//! the compositor: no frame of the window, no graphics card work of ours, and nothing at all while the
//! window is hidden, as the compositor then stops asking.
//!
//! The places come from the scene being drawn, so scrolling, clipping and pages shown as last drawn need
//! nothing of their own. A plane moves with the very frame that moves its hole.
use std::{
    io::Write as _,
    os::fd::{AsFd as _, FromRawFd as _, OwnedFd},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

use gpui::{ImageId, Scene};
use gpui_wgpu::{
    WgpuAtlas,
    external::{self, Content, External, Place, Plane},
};
use wayland_client::{
    Connection, Dispatch, Proxy, QueueHandle,
    protocol::{
        wl_buffer::{self, WlBuffer},
        wl_callback::{self, WlCallback},
        wl_compositor::WlCompositor,
        wl_shm::Format,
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

/// Whether the compositor still reads a buffer, and the image it is of when that image waits for one.
#[derive(Default)]
pub(crate) struct Held(AtomicBool, Option<ImageId>);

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
            view.it.frame(&self.maker.qh, PlaneFrame(self.image));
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
                        view.it.frame(&self.maker.qh, PlaneFrame(self.image));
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
            // SAFETY: the name is a constant, and the file is owned once.
            let memory = unsafe {
                let fd = libc::memfd_create(c"streamerz-plane".as_ptr(), libc::MFD_CLOEXEC);
                (fd >= 0).then(|| OwnedFd::from_raw_fd(fd))?
            };
            let whole = bytes.len() * BUFFERS;
            let mut memory = std::fs::File::from(memory);
            memory.set_len(whole as u64).ok()?;
            memory.flush().ok()?;
            let pool = globals.shm.create_pool(memory.as_fd(), i32::try_from(whole).ok()?, &qh, ());
            let row = width as usize * 4;
            let all = (0..BUFFERS)
                .map(|n| {
                    let held = Arc::new(Held(AtomicBool::default(), Some(image)));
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
        maker: Maker {
            qh,
            compositor: globals.compositor.clone(),
            subcompositor: globals.subcompositor.clone()?,
            viewporter: globals.viewporter.clone()?,
            parent: parent.clone(),
            above,
        },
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

/// Whether the scene draws something over a sprite of it. Each kind is in the order it is drawn.
fn covered(scene: &Scene, index: usize) -> bool {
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
        || scene.polychrome_sprites[index + 1..]
            .iter()
            .any(|one| !one.bounds.intersect(&one.content_mask.bounds).intersect(&area).is_empty())
}

/// The planes of a window.
#[derive(Default)]
pub(super) struct Planes {
    /// From the lowest.
    shown: Vec<ImageId>,
    /// What the window doesn't cover because of them.
    pub holes: Vec<[i32; 4]>,
}

/// More places than this over the window cost the compositor more than they save here.
const MOST: usize = 256;

impl Planes {
    /// Puts the planes where `scene` has their images, with the frame about to be drawn. True when the holes
    /// changed.
    pub fn place(&mut self, globals: &Globals, parent: &WlSurface, atlas: &WgpuAtlas, scene: &Scene, scale: f32) -> bool {
        let known = atlas.planes();
        if known.is_empty() && self.shown.is_empty() {
            return false;
        }
        // Each image in the scene with its places. None when one of them has to be the window's.
        let mut found: Vec<(ImageId, bool, Option<Vec<Place>>)> = vec![];
        let mut over = 0;
        for (index, sprite) in scene.polychrome_sprites.iter().enumerate() {
            let Some((_, image, above)) = known.iter().find(|(texture, ..)| *texture == sprite.tile.texture_id) else {
                continue;
            };
            let (all, clip) = (sprite.bounds, sprite.content_mask.bounds);
            let Some(place) = external::place_of(all, clip, sprite.tile.bounds, scale, !above) else { continue };
            let at = found.iter().position(|(known, ..)| known == image).unwrap_or_else(|| {
                found.push((*image, *above, Some(vec![])));
                found.len() - 1
            });
            let Some(places) = &mut found[at].2 else { continue };
            places.push(place);
            over += usize::from(*above);
            let round = sprite.corner_radii != Default::default();
            let plain = sprite.opacity == 1. && sprite.grayscale == false.into() && !round;
            if *above && (!plain || over > MOST || covered(scene, index)) {
                found[at].2 = None;
            }
        }
        for (_, image, above) in &known {
            if !found.iter().any(|(there, ..)| there == image) {
                found.push((*image, *above, None));
            }
        }
        let (mut shown, mut holes) = (vec![], vec![]);
        for (image, above, places) in found {
            let make = |content: Content| Some(Box::new(surface(globals, parent, image, content)?) as Box<dyn Plane>);
            if above {
                external::lift(image, make, places.as_deref());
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
        drop(external::take_gone());
    }
}

/// The image whose plane asked to hear when it was shown.
pub(crate) struct PlaneFrame(ImageId);

impl Dispatch<WlCallback, PlaneFrame> for WaylandClientStatePtr {
    fn event(_: &mut Self, _: &WlCallback, event: wl_callback::Event, plane: &PlaneFrame, _: &Connection, _: &Queue) {
        if let wl_callback::Event::Done { .. } = event {
            external::ready(plane.0);
        }
    }
}

impl Dispatch<WlBuffer, Arc<Held>> for WaylandClientStatePtr {
    fn event(_: &mut Self, _: &WlBuffer, event: wl_buffer::Event, held: &Arc<Held>, _: &Connection, _: &Queue) {
        if let wl_buffer::Event::Release = event {
            held.0.store(false, Ordering::Release);
            if let Some(image) = held.1 {
                external::released(image);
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

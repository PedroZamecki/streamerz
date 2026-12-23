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
    viewporter::client::wp_viewport::WpViewport,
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

struct Surface {
    image: ImageId,
    it: WlSurface,
    sub: WlSubsurface,
    parent: WlSurface,
    viewport: WpViewport,
    qh: Queue,
    size: (u32, u32),
    pictures: Pictures,
    slot: usize,
    place: Option<Place>,
    /// Something was shown on it, and wasn't taken away.
    filled: bool,
    /// The compositor hasn't shown the last change yet.
    waiting: bool,
    /// Changed meanwhile.
    late: bool,
    /// What it was told waits for the window's next frame.
    tied: bool,
}

impl Surface {
    /// Puts the current picture on the surface. False when there is none to put now.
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
                let Some(buffer) = all.get(self.slot) else { return false };
                buffer.show(&self.it);
            }
            Pictures::Pixels { memory, all, bytes, .. } => {
                let Some(free) = all.iter().position(Buffer::free) else { return false };
                let at = (free * bytes.len()) as u64;
                if std::os::unix::fs::FileExt::write_all_at(memory, bytes, at).is_err() {
                    return false;
                }
                all[free].show(&self.it);
            }
        }
        self.filled = true;
        true
    }

    fn commit(&mut self, damage: (i32, i32)) {
        let (top, height) = damage;
        self.it.damage_buffer(0, top, i32::MAX, height);
        self.it.frame(&self.qh, PlaneFrame(self.image));
        self.it.commit();
        self.waiting = true;
        self.late = false;
    }

    /// It has something new. False when only the window's next frame can show it.
    fn change(&mut self, damage: (i32, i32)) -> bool {
        if self.mapped() {
            self.update(damage);
        }
        // With no place it is out of sight, and shows the newest when it comes back.
        self.filled || self.place.is_none()
    }

    /// Shows the newest picture now, by itself.
    fn update(&mut self, damage: (i32, i32)) {
        if self.waiting {
            self.late = true;
        } else if self.fill() {
            // Sent by the event loop before it waits, together with the other planes'.
            self.commit(damage);
        } else {
            self.late = true;
        }
    }
}

impl Plane for Surface {
    fn turn(&mut self, slot: usize) -> bool {
        self.slot = slot;
        self.change((0, i32::MAX))
    }

    fn draw(&mut self, pixels: &[u8]) -> bool {
        let Pictures::Pixels { bytes, row, .. } = &mut self.pictures else { return false };
        if bytes.len() != pixels.len() {
            return false;
        }
        // Only the rows that changed are read again.
        let mut rows = bytes.chunks_exact(*row).zip(pixels.chunks_exact(*row));
        let top = rows.position(|(old, new)| old != new).unwrap_or(0);
        let more = rows.rposition(|(old, new)| old != new).map_or(1, |last| last + 2);
        let damage = if self.late { (0, i32::MAX) } else { (top as i32, more as i32) };
        bytes.copy_from_slice(pixels);
        self.change(damage)
    }

    fn ready(&mut self) {
        self.waiting = false;
        self.released();
    }

    fn released(&mut self) {
        if self.late && !self.waiting && self.mapped() {
            self.update((0, i32::MAX));
        }
    }

    fn free(&self, slot: usize) -> bool {
        // Not shown yet, the compositor still has the last one: asking for more is no use.
        self.place.is_some()
            && !self.waiting
            && match &self.pictures {
                Pictures::Files { all, .. } => all.get(slot).is_none_or(Buffer::free),
                Pictures::Pixels { .. } => true,
            }
    }

    fn mapped(&self) -> bool {
        self.filled && self.place.is_some()
    }

    fn place(&mut self, place: Option<Place>) {
        if place == self.place && (self.filled || place.is_none()) {
            return;
        }
        self.tie();
        self.place = place;
        // Its last change may never be shown now.
        self.waiting = false;
        let Some(Place { at: [x, y, width, height], part }) = place else {
            self.it.attach(None, 0, 0);
            self.it.commit();
            self.filled = false;
            return;
        };
        if !self.filled && !self.fill() {
            return;
        }
        let [left, top, wide, high] = external::inside(part, self.size);
        self.sub.set_position(x, y);
        self.viewport.set_source(left, top, wide, high);
        self.viewport.set_destination(width, height);
        self.commit((0, i32::MAX));
    }

    fn raise(&self) {
        // Right below the window, so over the planes raised before it.
        self.sub.place_below(&self.parent);
    }

    fn follow(&mut self) {
        if std::mem::take(&mut self.tied) {
            self.sub.set_desync();
        }
    }
}

impl Surface {
    fn tie(&mut self) {
        self.sub.set_sync();
        self.tied = true;
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        self.viewport.destroy();
        self.sub.destroy();
        self.it.destroy();
    }
}

fn surface(globals: &Globals, parent: &WlSurface, image: ImageId, content: Content) -> Option<Surface> {
    let qh = globals.qh.clone();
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
        Content::Pixels { width, height, bytes } => {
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
            ((width, height), 0, Pictures::Pixels { memory, all, bytes: bytes.to_vec(), row })
        }
    };
    let it = globals.compositor.create_surface(&qh, ());
    let sub = globals.subcompositor.as_ref()?.get_subsurface(&it, parent, &qh, ());
    sub.place_below(parent);
    let viewport = globals.viewporter.as_ref()?.get_viewport(&it, &qh, ());
    Some(Surface {
        image,
        it,
        sub,
        parent: parent.clone(),
        viewport,
        qh,
        size,
        pictures,
        slot,
        place: None,
        filled: false,
        waiting: false,
        late: false,
        tied: false,
    })
}

/// The planes of a window.
#[derive(Default)]
pub(super) struct Planes {
    /// From the lowest.
    shown: Vec<ImageId>,
    /// What the window doesn't cover because of them.
    pub holes: Vec<[i32; 4]>,
}

impl Planes {
    /// Puts the planes where `scene` has their holes, with the frame about to be drawn. True when the holes
    /// changed.
    pub fn place(&mut self, globals: &Globals, parent: &WlSurface, atlas: &WgpuAtlas, scene: &Scene, scale: f32) -> bool {
        let known = atlas.planes();
        if known.is_empty() && self.shown.is_empty() {
            return false;
        }
        let (mut shown, mut holes) = (vec![], vec![]);
        for sprite in &scene.polychrome_sprites {
            let Some((_, image)) = known.iter().find(|(texture, _)| *texture == sprite.tile.texture_id) else {
                continue;
            };
            let place = external::place_of(sprite.bounds, sprite.content_mask.bounds, sprite.tile.bounds, scale).filter(|_| !shown.contains(image));
            let Some(place) = place else { continue };
            let make = |content: Content| Some(Box::new(surface(globals, parent, *image, content)?) as Box<dyn Plane>);
            external::with_plane(*image, make, |plane| {
                plane.place(Some(place));
                shown.push(*image);
                if plane.mapped() {
                    holes.push(place.at);
                }
            });
        }
        for (_, image) in known.iter().filter(|(_, image)| !shown.contains(image)) {
            external::with_plane(*image, |_| None, |plane| plane.place(None));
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
    pub fn follow(&self) {
        for image in &self.shown {
            external::with_plane(*image, |_| None, |plane| plane.follow());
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

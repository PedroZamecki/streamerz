//! Wayland: a surface on the overlay layer (Hyprland, Sway, KDE Plasma and others). It never takes the keyboard, and
//! nor the pointer while locked. Then it is as large as the window, so that a game around it costs nothing more. Unlocked,
//! it is one clear pixel stretched over the screen and the window a part of it: a compositor may animate a surface that
//! changes place (Hyprland does), which would trail behind the hand. One is made when the other is needed, and takes
//! its place once it is there. A web page is another part, under the bar and the edges, and gets the clicks and the
//! keys while unlocked. With nothing to show there is no surface at all, so a fullscreen game goes back to the screen
//! by itself.
use crate::paint::{pixels, Frame, BAR};
use crate::pixels::{Area, Canvas};
use crate::{say, wait, web::Web, Chat, Hold, Result, EDGE};
use serde_json::json;
use std::os::fd::{AsFd, AsRawFd, FromRawFd, OwnedFd};
use wayland_client::backend::{Backend, ObjectId, WaylandError};
use wayland_client::{
    delegate_noop,
    protocol::{
        wl_buffer::{self, WlBuffer},
        wl_compositor::WlCompositor,
        wl_output::{self, WlOutput},
        wl_pointer::{self, WlPointer},
        wl_region::WlRegion,
        wl_registry::{self, WlRegistry},
        wl_seat::{self, WlSeat},
        wl_shm::{self, WlShm},
        wl_shm_pool::WlShmPool,
        wl_subcompositor::WlSubcompositor,
        wl_subsurface::WlSubsurface,
        wl_surface::WlSurface,
    },
    Connection, Dispatch, Proxy, QueueHandle, WEnum,
};
use wayland_protocols::wp::{
    cursor_shape::v1::client::{
        wp_cursor_shape_device_v1::{Shape, WpCursorShapeDeviceV1},
        wp_cursor_shape_manager_v1::WpCursorShapeManagerV1,
    },
    fractional_scale::v1::client::{
        wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1,
        wp_fractional_scale_v1::{self, WpFractionalScaleV1},
    },
    relative_pointer::zv1::client::{
        zwp_relative_pointer_manager_v1::ZwpRelativePointerManagerV1,
        zwp_relative_pointer_v1::{self, ZwpRelativePointerV1},
    },
    single_pixel_buffer::v1::client::wp_single_pixel_buffer_manager_v1::WpSinglePixelBufferManagerV1,
    viewporter::client::{wp_viewport::WpViewport, wp_viewporter::WpViewporter},
};
use wayland_protocols::xdg::xdg_output::zv1::client::{
    zxdg_output_manager_v1::ZxdgOutputManagerV1,
    zxdg_output_v1::{self, ZxdgOutputV1},
};
use wayland_protocols_wlr::layer_shell::v1::client::{
    zwlr_layer_shell_v1::{Layer, ZwlrLayerShellV1},
    zwlr_layer_surface_v1::{self as layer, Anchor, KeyboardInteractivity, ZwlrLayerSurfaceV1},
};

struct Output {
    id: u32,
    name: String,
    proxy: WlOutput,
    /// In the desktop's own points, turned and scaled. Zero until told.
    size: (i32, i32),
    mode: (i32, i32),
    scale: i32,
}
impl Output {
    fn bounds(&self) -> (i32, i32) {
        if self.size.0 > 0 {
            self.size
        } else {
            (self.mode.0 / self.scale, self.mode.1 / self.scale)
        }
    }
}
enum Move {
    At((i32, i32), Option<bool>),
    Left,
    /// The wheel, or two fingers: down is more than nothing.
    Wheel(f32),
}
#[derive(Default)]
struct State {
    outputs: Vec<Output>,
    shell: Option<ZwlrLayerShellV1>,
    compositor: Option<WlCompositor>,
    parts: Option<WlSubcompositor>,
    shm: Option<WlShm>,
    pixels: Option<WpSinglePixelBufferManagerV1>,
    fractions: Option<WpFractionalScaleManagerV1>,
    viewports: Option<WpViewporter>,
    shapes: Option<WpCursorShapeManagerV1>,
    relatives: Option<ZwpRelativePointerManagerV1>,
    descriptions: Option<ZxdgOutputManagerV1>,
    pointer: Option<(WlPointer, Option<WpCursorShapeDeviceV1>, Option<ZwpRelativePointerV1>)>,
    entered: u32,
    /// What we draw. The page hears of its own surface by itself.
    ours: Option<WlSurface>,
    inside: bool,
    at: (i32, i32),
    /// How far the pointer went in all: it isn't measured from the window, which moves under it.
    went: (f64, f64),
    moves: Vec<Move>,
    /// The compositor said how large the screen's surface is: it can be drawn.
    configured: Vec<ZwlrLayerSurfaceV1>,
    closed: bool,
    screens_changed: bool,
    scale: Option<f32>,
    /// Buffers the compositor has finished with.
    free: Vec<u32>,
}

delegate_noop!(State: ignore WlCompositor);
delegate_noop!(State: ignore WlSurface);
delegate_noop!(State: ignore WlSubcompositor);
delegate_noop!(State: ignore WlSubsurface);
delegate_noop!(State: ignore WlShm);
delegate_noop!(State: ignore WlShmPool);
delegate_noop!(State: ignore WlRegion);
delegate_noop!(State: ignore ZwlrLayerShellV1);
delegate_noop!(State: ignore WpSinglePixelBufferManagerV1);
delegate_noop!(State: ignore WpFractionalScaleManagerV1);
delegate_noop!(State: ignore WpViewporter);
delegate_noop!(State: ignore WpViewport);
delegate_noop!(State: ignore WpCursorShapeManagerV1);
delegate_noop!(State: ignore WpCursorShapeDeviceV1);
delegate_noop!(State: ignore ZwpRelativePointerManagerV1);
delegate_noop!(State: ignore ZxdgOutputManagerV1);

macro_rules! dispatch {
    ($proxy:ty, $data:ty, |$state:ident, $from:ident, $event:ident, $with:ident, $q:ident| $body:block) => {
        impl Dispatch<$proxy, $data> for State {
            fn event(
                $state: &mut Self,
                $from: &$proxy,
                $event: <$proxy as Proxy>::Event,
                $with: &$data,
                _: &Connection,
                $q: &QueueHandle<Self>,
            ) $body
        }
    };
}
dispatch!(WlRegistry, (), |state, registry, event, _data, q| {
    match event {
        wl_registry::Event::Global {
            name,
            interface,
            version,
        } => match interface.as_str() {
            "wl_compositor" => state.compositor = Some(registry.bind(name, version.min(4), q, ())),
            "wl_subcompositor" => state.parts = Some(registry.bind(name, 1, q, ())),
            "wl_shm" => state.shm = Some(registry.bind(name, 1, q, ())),
            "wl_seat" => {
                registry.bind::<WlSeat, _, _>(name, version.min(5), q, ());
            }
            "wl_output" => {
                let proxy: WlOutput = registry.bind(name, version.min(4), q, ());
                if let Some(manager) = &state.descriptions {
                    manager.get_xdg_output(&proxy, q, name);
                }
                state.outputs.push(Output {
                    id: name,
                    name: String::new(),
                    proxy,
                    size: (0, 0),
                    mode: (0, 0),
                    scale: 1,
                });
            }
            "zxdg_output_manager_v1" => {
                let manager: ZxdgOutputManagerV1 = registry.bind(name, version.min(3), q, ());
                for output in &state.outputs {
                    manager.get_xdg_output(&output.proxy, q, output.id);
                }
                state.descriptions = Some(manager);
            }
            "zwlr_layer_shell_v1" => state.shell = Some(registry.bind(name, version.min(4), q, ())),
            "wp_fractional_scale_manager_v1" => state.fractions = Some(registry.bind(name, 1, q, ())),
            "wp_single_pixel_buffer_manager_v1" => state.pixels = Some(registry.bind(name, 1, q, ())),
            "wp_viewporter" => state.viewports = Some(registry.bind(name, 1, q, ())),
            "wp_cursor_shape_manager_v1" => state.shapes = Some(registry.bind(name, 1, q, ())),
            "zwp_relative_pointer_manager_v1" => state.relatives = Some(registry.bind(name, 1, q, ())),
            _ => (),
        },
        wl_registry::Event::GlobalRemove { name } => {
            let had = state.outputs.len();
            state.outputs.retain(|output| output.id != name);
            state.screens_changed |= had != state.outputs.len();
        }
        _ => (),
    }
});
dispatch!(WlOutput, (), |state, proxy, event, _data, _q| {
    let Some(output) = state.outputs.iter_mut().find(|output| &output.proxy == proxy) else {
        return;
    };
    match event {
        wl_output::Event::Name { name } => output.name = name,
        wl_output::Event::Mode {
            flags: WEnum::Value(flags),
            width,
            height,
            ..
        } if flags.contains(wl_output::Mode::Current) => output.mode = (width, height),
        wl_output::Event::Scale { factor } => output.scale = factor.max(1),
        wl_output::Event::Done => state.screens_changed = true,
        _ => (),
    }
});
dispatch!(ZxdgOutputV1, u32, |state, _proxy, event, id, _q| {
    let Some(output) = state.outputs.iter_mut().find(|output| output.id == *id) else {
        return;
    };
    match event {
        zxdg_output_v1::Event::LogicalSize { width, height } => {
            output.size = (width, height);
            state.screens_changed = true;
        }
        zxdg_output_v1::Event::Name { name } if output.name.is_empty() => output.name = name,
        _ => (),
    }
});
dispatch!(WlSeat, (), |state, seat, event, _data, q| {
    if let wl_seat::Event::Capabilities {
        capabilities: WEnum::Value(has),
    } = event
    {
        if !has.contains(wl_seat::Capability::Pointer) {
            state.pointer = None;
        } else if state.pointer.is_none() {
            let pointer = seat.get_pointer(q, ());
            let shape = state.shapes.as_ref().map(|shapes| shapes.get_pointer(&pointer, q, ()));
            let relative = state
                .relatives
                .as_ref()
                .map(|all| all.get_relative_pointer(&pointer, q, ()));
            state.pointer = Some((pointer, shape, relative));
        }
    }
});
dispatch!(ZwpRelativePointerV1, (), |state, _proxy, event, _data, _q| {
    if let zwp_relative_pointer_v1::Event::RelativeMotion { dx, dy, .. } = event {
        state.went.0 += dx;
        state.went.1 += dy;
    }
});
dispatch!(WlPointer, (), |state, _proxy, event, _data, _q| {
    if !state.inside && !matches!(event, wl_pointer::Event::Enter { .. }) {
        return;
    }
    let press = match event {
        wl_pointer::Event::Enter {
            serial,
            surface,
            surface_x,
            surface_y,
        } => {
            state.inside = state.ours.as_ref() == Some(&surface);
            state.entered = serial;
            state.at = (surface_x as i32, surface_y as i32);
            None
        }
        wl_pointer::Event::Motion {
            surface_x, surface_y, ..
        } => {
            state.at = (surface_x as i32, surface_y as i32);
            None
        }
        // The left button.
        wl_pointer::Event::Button {
            button: 272,
            state: WEnum::Value(press),
            ..
        } => Some(press == wl_pointer::ButtonState::Pressed),
        wl_pointer::Event::Axis {
            axis: WEnum::Value(wl_pointer::Axis::VerticalScroll),
            value,
            ..
        } => return state.moves.push(Move::Wheel(value as f32)),
        wl_pointer::Event::Leave { .. } => {
            state.inside = false;
            return state.moves.push(Move::Left);
        }
        _ => return,
    };
    if !state.inside {
        return;
    }
    state.moves.push(Move::At(state.at, press));
});
dispatch!(ZwlrLayerSurfaceV1, (), |state, surface, event, _data, _q| {
    match event {
        layer::Event::Configure { serial, .. } => {
            surface.ack_configure(serial);
            state.configured.push(surface.clone());
        }
        layer::Event::Closed => state.closed = true,
        _ => (),
    }
});
dispatch!(WpFractionalScaleV1, (), |state, _proxy, event, _data, _q| {
    if let wp_fractional_scale_v1::Event::PreferredScale { scale } = event {
        state.scale = Some(scale as f32 / 120.);
    }
});
dispatch!(WlBuffer, u32, |state, _proxy, event, id, _q| {
    if let wl_buffer::Event::Release = event {
        state.free.push(*id);
    }
});

/// Memory the compositor reads too.
struct Memory {
    at: *mut u8,
    long: usize,
    fd: OwnedFd,
}
impl Memory {
    fn new(long: usize) -> Result<Self> {
        // SAFETY: a new descriptor, owned here, of the size that is mapped and nothing else has.
        unsafe {
            let fd = libc::memfd_create(c"streamerz-chat".as_ptr(), libc::MFD_CLOEXEC);
            if fd < 0 {
                return Err(std::io::Error::last_os_error().into());
            }
            let fd = OwnedFd::from_raw_fd(fd);
            if libc::ftruncate(fd.as_raw_fd(), long as i64) < 0 {
                return Err(std::io::Error::last_os_error().into());
            }
            let access = libc::PROT_READ | libc::PROT_WRITE;
            let at = libc::mmap(std::ptr::null_mut(), long, access, libc::MAP_SHARED, fd.as_raw_fd(), 0);
            if at == libc::MAP_FAILED {
                return Err(std::io::Error::last_os_error().into());
            }
            Ok(Self {
                at: at.cast(),
                long,
                fd,
            })
        }
    }
    fn part(&mut self, from: usize, long: usize) -> &mut [u8] {
        assert!(from + long <= self.long);
        // SAFETY: inside the mapping, which lives as long as `self`, borrowed for as long as the slice.
        unsafe { std::slice::from_raw_parts_mut(self.at.add(from), long) }
    }
}
impl Drop for Memory {
    fn drop(&mut self) {
        // SAFETY: mapped in `new` with this length.
        unsafe { libc::munmap(self.at.cast(), self.long) };
    }
}

struct Buffer {
    id: u32,
    proxy: WlBuffer,
    busy: bool,
    /// What changed since this one was last written.
    old: Area,
}
/// Pictures of the window that take turns: one is never written while the compositor may read it.
struct Buffers {
    memory: Memory,
    size: (i32, i32),
    turns: Vec<Buffer>,
}
const TURNS: usize = 3;
impl Buffers {
    fn new(shm: &WlShm, q: &QueueHandle<State>, (w, h): (i32, i32), ids: &mut u32) -> Result<Self> {
        let one = w * h * 4;
        let memory = Memory::new(one as usize * TURNS)?;
        let pool = shm.create_pool(memory.fd.as_fd(), one * TURNS as i32, q, ());
        let turns = (0..TURNS as i32).map(|turn| {
            *ids += 1;
            Buffer {
                id: *ids,
                proxy: pool.create_buffer(one * turn, w, h, w * 4, wl_shm::Format::Argb8888, q, *ids),
                busy: false,
                old: Area::new(0, 0, w, h),
            }
        });
        let turns = turns.collect();
        pool.destroy();
        Ok(Self {
            memory,
            size: (w, h),
            turns,
        })
    }
    /// The next free one, with all of `canvas` in it.
    fn next(&mut self, canvas: &Canvas, damage: &[Area]) -> Option<&WlBuffer> {
        for part in damage {
            self.turns.iter_mut().for_each(|turn| turn.old = turn.old.join(*part));
        }
        let at = self.turns.iter().position(|turn| !turn.busy)?;
        let (w, h) = self.size;
        let one = (w * h * 4) as usize;
        let turn = &mut self.turns[at];
        canvas.copy(turn.old, self.memory.part(one * at, one), w as usize * 4);
        (turn.busy, turn.old) = (true, Area::new(0, 0, 0, 0));
        Some(&turn.proxy)
    }
}
impl Drop for Buffers {
    fn drop(&mut self) {
        self.turns.iter().for_each(|turn| turn.proxy.destroy());
    }
}

struct Surface {
    /// The clear pixel, over the screen or only under the window.
    sheet: WlSurface,
    stretch: Option<WpViewport>,
    layer: ZwlrLayerSurfaceV1,
    /// Where the clear pixel is.
    covers: (i32, i32, i32, i32),
    page: Option<(WlSurface, WlSubsurface)>,
    /// What it was made for: locked, and a preview.
    made: (bool, bool),
    /// The chat, and where it is on that sheet. What it is told counts from the sheet's next commit: all at once.
    surface: WlSurface,
    part: WlSubsurface,
    viewport: Option<WpViewport>,
    fraction: Option<WpFractionalScaleV1>,
    /// What the compositor was told last.
    placed: Option<crate::Place>,
    ready: bool,
}
impl Drop for Surface {
    fn drop(&mut self) {
        if let Some(fraction) = &self.fraction {
            fraction.destroy();
        }
        if let Some(viewport) = &self.viewport {
            viewport.destroy();
        }
        if let Some(stretch) = &self.stretch {
            stretch.destroy();
        }
        self.part.destroy();
        self.surface.destroy();
        if let Some((_, part)) = &self.page {
            part.destroy();
        }
        self.layer.destroy();
        self.sheet.destroy();
    }
}

fn shape(chat: &Chat, at: (i32, i32)) -> Shape {
    match chat
        .drag
        .as_ref()
        .map_or_else(|| chat.hold(at.0, at.1), |drag| drag.hold)
    {
        Hold::Button(_) | Hold::Tool(false) => Shape::Pointer,
        Hold::Tool(true) | Hold::Split(..) => Shape::EwResize,
        Hold::Move(true) if chat.drag.is_none() => Shape::Pointer,
        Hold::Move(_) => Shape::Move,
        Hold::Pull(0, _) => Shape::NsResize,
        Hold::Pull(_, 0) => Shape::EwResize,
        Hold::Pull(a, b) if a == b => Shape::NwseResize,
        Hold::Pull(..) => Shape::NeswResize,
    }
}

/// False: this desktop has no overlay layer (GNOME).
pub(crate) fn run(chat: &mut Chat) -> Result<bool> {
    let mut connection = Connection::connect_to_env()?;
    let mut queue = connection.new_event_queue();
    connection.display().get_registry(&queue.handle(), ());
    let mut state = State::default();
    queue.roundtrip(&mut state)?;
    if state.shell.is_none() {
        return Ok(false);
    }
    let mut page = None;
    if chat.paint.web {
        // GTK's connection: only what is on one connection can be put together.
        let Some(web) = Web::open(c"wayland") else {
            say(json!({"unavailable": "engine"}));
            return Ok(true);
        };
        // SAFETY: GTK never closes its display.
        connection = Connection::from_backend(unsafe { Backend::from_foreign_display(web.display().cast()) });
        page = Some(adopt(&connection, web.surface())?);
        chat.web = Some(web);
        chat.open_page()?;
        queue = connection.new_event_queue();
        state = State::default();
        connection.display().get_registry(&queue.handle(), ());
        queue.roundtrip(&mut state)?;
    }
    let q = queue.handle();
    let shell = state.shell.take().ok_or("No overlay layer")?;
    // The names, sizes and pointers of what was found.
    queue.roundtrip(&mut state)?;
    queue.roundtrip(&mut state)?;
    let compositor = state.compositor.take().ok_or("No compositor")?;
    let shm = state.shm.take().ok_or("No shared memory")?;
    let parts = state.parts.take().ok_or("No parts of a surface")?;
    let clear = if let Some(pixels) = &state.pixels {
        // Some compositors know this one draws nothing.
        pixels.create_u32_rgba_buffer(0, 0, 0, 0, &q, 0)
    } else {
        let memory = Memory::new(4)?;
        let pool = shm.create_pool(memory.fd.as_fd(), 4, &q, ());
        let clear = pool.create_buffer(0, 1, 1, 4, wl_shm::Format::Argb8888, &q, 0);
        pool.destroy();
        clear
    };
    state.screens_changed = true;
    let mut ids = 0;
    let mut surface: Option<Surface> = None;
    let mut next: Option<Surface> = None;
    let mut buffers: Option<Buffers> = None;
    // The screen it is on: which, and how large.
    let mut on: Option<(u32, (i32, i32))> = None;
    let mut wanted = None;
    let mut pointer = None;
    let mut turned = 0.;
    loop {
        queue.dispatch_pending(&mut state)?;
        if std::mem::take(&mut state.screens_changed) {
            let names: Vec<&String> = state.outputs.iter().map(|output| &output.name).collect();
            say(json!({"backend": "wayland", "screens": names}));
            wanted = None;
        }
        if wanted.as_ref() != Some(&chat.screen) || state.closed {
            wanted = Some(chat.screen.clone());
            let mut outputs = state.outputs.iter();
            let output = outputs.find(|o| o.name == chat.screen).or(state.outputs.first());
            let now = output.map(|output| (output.id, output.bounds()));
            if now.map(|now| now.0) != on.map(|on| on.0) || state.closed {
                (surface, next, state.scale) = (None, None, None);
                state.closed = false;
            }
            if now != on {
                on = now;
                chat.again();
            }
        }
        for id in state.free.drain(..) {
            for turn in buffers.iter_mut().flat_map(|all| &mut all.turns) {
                turn.busy &= turn.id != id;
            }
        }
        for moved in state.moves.drain(..) {
            match moved {
                Move::Left => {
                    pointer = None;
                    chat.left();
                }
                Move::Wheel(far) => {
                    // A step of a wheel is this long; a touchpad says many short ones.
                    turned += far / 15.;
                    let steps = turned.trunc();
                    if steps != 0. {
                        turned -= steps;
                        chat.wheel(state.at, steps as i32);
                    }
                }
                Move::At(at, press) => {
                    let global = if state.relatives.is_some() {
                        (state.went.0 as f32, state.went.1 as f32)
                    } else {
                        ((at.0 + chat.place.x) as f32, (at.1 + chat.place.y) as f32)
                    };
                    chat.pointer(at, global, press);
                    let now = shape(chat, at);
                    if let Some((_, Some(device), _)) = &state.pointer {
                        if pointer != Some((state.entered, now)) && !chat.locked {
                            device.set_shape(state.entered, now);
                            pointer = Some((state.entered, now));
                        }
                    }
                }
            }
        }
        let output = on.and_then(|on| state.outputs.iter().find(|output| output.id == on.0));
        if let Some(output) = output {
            chat.bounds = output.bounds();
            let scale = state.scale.unwrap_or(output.scale as f32);
            if chat.scale != scale {
                chat.scale = scale;
                chat.again();
            }
        }
        for layer in state.configured.drain(..) {
            if next.as_ref().is_some_and(|next| next.layer == layer) {
                // The old one goes in the same breath as the new one shows.
                surface = next.take();
                state.ours = surface.as_ref().map(|surface| surface.surface.clone());
                if let (Some(surface), Some(page), Some(web)) = (&mut surface, &page, &chat.web) {
                    let part = parts.get_subsurface(page, &surface.sheet, &q, ());
                    // It draws when it has something, not when the rest does.
                    part.set_desync();
                    part.place_below(&surface.surface);
                    let nowhere = compositor.create_region(&q, ());
                    page.set_input_region(chat.locked.then_some(&nowhere));
                    nowhere.destroy();
                    surface.page = Some((page.clone(), part));
                    web.keys(!chat.locked);
                    web.redraw();
                }
            }
            if let Some(surface) = surface.as_mut().filter(|surface| surface.layer == layer) {
                surface.sheet.attach(Some(&clear), 0, 0);
                // The next picture says it all.
                (surface.placed, surface.ready) = (None, true);
                chat.again();
            }
        }
        // It can't be drawn while the compositor holds every picture of it, or before it said the surface is there.
        let can = output.is_some()
            && next.is_none()
            && surface.as_ref().is_none_or(|surface| surface.ready)
            && buffers
                .as_ref()
                .is_none_or(|all| all.turns.iter().any(|turn| !turn.busy));
        if can && chat.ready() {
            let frame = chat.frame();
            if frame.empty && page.is_none() {
                (surface, buffers, state.ours) = (None, None, None);
            } else if let Some(surface) = surface
                .as_mut()
                .filter(|surface| surface.made == (chat.locked, chat.editing))
            {
                show(chat, surface, &mut buffers, &frame, (&shm, &compositor, &q, &mut ids))?;
            } else if let Some(output) = output {
                let new = |keys| match &chat.web {
                    Some(web) => adopt(
                        &connection,
                        web.other(compositor.id().as_ptr().cast(), compositor.version(), keys),
                    ),
                    None => Ok(compositor.create_surface(&q, ())),
                };
                let made = (new(true)?, new(false)?);
                next = Some(open(&state, chat, output, &shell, (&compositor, &parts), made, &q));
            }
        }
        later(queue.flush())?;
        if chat.web.is_some() {
            // GTK reads the connection, for both.
            wait(chat, -1)?;
        } else if let Some(guard) = queue.prepare_read() {
            // Nothing is due while it can't be drawn: only the compositor can change that.
            let held = (!can).then(|| chat.until.take()).flatten();
            let answered = wait(chat, connection.as_fd().as_raw_fd())?;
            chat.until = chat.until.or(held);
            if answered {
                later(guard.read().map(|_| ()))?;
            }
        }
    }
}

/// Nothing to read or no room to write yet is not a lost connection. What the compositor says of things already gone is
/// read as nothing.
fn later(done: std::result::Result<(), WaylandError>) -> Result {
    match done {
        Err(WaylandError::Io(error)) if error.kind() == std::io::ErrorKind::WouldBlock => Ok(()),
        done => Ok(done?),
    }
}

/// A surface that was made outside of this library.
fn adopt(connection: &Connection, surface: *mut std::ffi::c_void) -> Result<WlSurface> {
    if surface.is_null() {
        return Err("No surface".into());
    }
    // SAFETY: a live surface, of this connection.
    let id = unsafe { ObjectId::from_ptr(WlSurface::interface(), surface.cast()) }?;
    Ok(WlSurface::from_id(connection, id)?)
}

/// Where the clear pixel has to be: under the window, or over the whole screen while the hand may move it.
fn covers(chat: &Chat) -> (i32, i32, i32, i32) {
    let p = chat.place;
    if chat.locked {
        (p.x, p.y, p.w, p.h)
    } else {
        (0, 0, chat.bounds.0, chat.bounds.1)
    }
}

fn open(
    state: &State,
    chat: &Chat,
    output: &Output,
    shell: &ZwlrLayerShellV1,
    (compositor, parts): (&WlCompositor, &WlSubcompositor),
    (sheet, surface): (WlSurface, WlSurface),
    q: &QueueHandle<State>,
) -> Surface {
    let nowhere = compositor.create_region(q, ());
    sheet.set_input_region(Some(&nowhere));
    nowhere.destroy();
    let name = "streamerz-chat".to_owned();
    let layer = shell.get_layer_surface(&sheet, Some(&output.proxy), Layer::Overlay, name, q, ());
    layer.set_anchor(Anchor::Top | Anchor::Left);
    // The keys go to a page the user clicked, and never to anything else of ours.
    let keys = chat.web.is_some() && !chat.locked && layer.version() >= 4;
    layer.set_keyboard_interactivity(if keys {
        KeyboardInteractivity::OnDemand
    } else {
        KeyboardInteractivity::None
    });
    // Its place is the screen's, panels or not.
    layer.set_exclusive_zone(-1);
    let covers = covers(chat);
    layer.set_margin(covers.1, 0, 0, covers.0);
    layer.set_size(covers.2 as u32, covers.3 as u32);
    let part = parts.get_subsurface(&surface, &sheet, q, ());
    let stretch = (state.viewports.as_ref()).map(|viewports| viewports.get_viewport(&sheet, q, ()));
    // Both, or whole scales: a picture in pixels has to be told its size in points.
    let viewport = (state.viewports.as_ref().filter(|_| state.fractions.is_some()))
        .map(|viewports| viewports.get_viewport(&surface, q, ()));
    let fraction = (state.fractions.as_ref().filter(|_| viewport.is_some()))
        .map(|fractions| fractions.get_fractional_scale(&surface, q, ()));
    sheet.commit();
    Surface {
        sheet,
        stretch,
        layer,
        covers,
        page: None,
        made: (chat.locked, chat.editing),
        surface,
        part,
        viewport,
        fraction,
        placed: None,
        ready: false,
    }
}

fn show(
    chat: &mut Chat,
    surface: &mut Surface,
    buffers: &mut Option<Buffers>,
    frame: &Frame,
    (shm, compositor, q, ids): (&WlShm, &WlCompositor, &QueueHandle<State>, &mut u32),
) -> Result {
    let area = pixels(chat.place, chat.scale);
    let full = [Area::new(0, 0, area.w, area.h)];
    let mut damage: &[Area] = &frame.damage;
    if frame.empty {
        // A locked page is by itself on the screen.
        if buffers.take().is_some() {
            surface.surface.attach(None, 0, 0);
            surface.surface.commit();
        }
    } else if buffers.as_ref().is_none_or(|all| all.size != (area.w, area.h)) {
        *buffers = Some(Buffers::new(shm, q, (area.w, area.h), ids)?);
        damage = &full;
    }
    let place = chat.place;
    let moved = surface.placed != Some(place);
    let first = surface.placed.is_none();
    if moved {
        surface.placed = Some(place);
        let covers = covers(chat);
        let (x, y) = (place.x - covers.0, place.y - covers.1);
        surface.part.set_position(x, y);
        if let Some(stretch) = &surface.stretch {
            stretch.set_destination(covers.2, covers.3);
        }
        // Told again, a compositor answers again, and that would never end.
        if surface.covers != covers {
            surface.covers = covers;
            surface.layer.set_margin(covers.1, 0, 0, covers.0);
            surface.layer.set_size(covers.2 as u32, covers.3 as u32);
        }
        let clicks = compositor.create_region(q, ());
        if chat.editing {
            clicks.add(0, 0, place.w, place.h);
        } else if !chat.locked && surface.page.is_some() {
            clicks.add(0, 0, place.w, BAR);
            clicks.add(0, 0, EDGE, place.h);
            clicks.add(place.w - EDGE, 0, EDGE, place.h);
            clicks.add(0, place.h - EDGE, place.w, EDGE);
        } else if !chat.locked {
            clicks.add(0, 0, place.w, place.h);
        }
        surface.surface.set_input_region(Some(&clicks));
        clicks.destroy();
        match &surface.viewport {
            Some(viewport) => viewport.set_destination(place.w, place.h),
            None => surface.surface.set_buffer_scale(chat.scale as i32),
        }
        let top = chat.top();
        if let (Some((_, part)), Some(web)) = (&surface.page, &mut chat.web) {
            part.set_position(x, y + top);
            web.place((place.w, (place.h - top).max(1)), None, 1.);
        }
    }
    if !damage.is_empty() {
        if let Some(buffer) = buffers.as_mut().and_then(|all| all.next(&chat.paint.canvas, damage)) {
            surface.surface.attach(Some(buffer), 0, 0);
            for part in damage {
                surface.surface.damage_buffer(part.x, part.y, part.w, part.h);
            }
        }
    }
    if moved || !damage.is_empty() {
        if !frame.empty {
            surface.surface.commit();
        }
        surface.sheet.commit();
    }
    // Hyprland shows a part that has its picture already only when it is told so after what it is a part of.
    if let Some((page, _)) = surface.page.as_ref().filter(|_| first) {
        page.commit();
    }
    Ok(())
}

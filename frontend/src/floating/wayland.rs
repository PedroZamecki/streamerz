use super::*;
use std::os::fd::{AsFd, AsRawFd, FromRawFd};
use wayland_client::{
    delegate_noop,
    protocol::{
        wl_buffer, wl_compositor, wl_output, wl_pointer, wl_region, wl_registry, wl_seat, wl_shm, wl_shm_pool,
        wl_surface,
    },
    Connection, Dispatch, QueueHandle, WEnum,
};
use wayland_protocols_wlr::layer_shell::v1::client::{zwlr_layer_shell_v1 as shell, zwlr_layer_surface_v1 as layer};

struct Output {
    id: u32,
    name: String,
    proxy: wl_output::WlOutput,
    w: i32,
    h: i32,
    scale: i32,
}
#[derive(Default)]
struct State {
    outputs: Vec<Output>,
    shell: Option<shell::ZwlrLayerShellV1>,
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    ready: bool,
    changed: bool,
    pointer: Option<wl_pointer::WlPointer>,
    cursor: (i32, i32),
    events: Vec<(i32, i32, Option<bool>)>,
    busy: [bool; 2],
}
delegate_noop!(State: ignore wl_compositor::WlCompositor);
delegate_noop!(State: ignore wl_surface::WlSurface);
delegate_noop!(State: ignore wl_shm::WlShm);
delegate_noop!(State: ignore wl_shm_pool::WlShmPool);
delegate_noop!(State: ignore wl_region::WlRegion);
delegate_noop!(State: ignore shell::ZwlrLayerShellV1);
impl Dispatch<wl_registry::WlRegistry, ()> for State {
    fn event(
        state: &mut Self,
        r: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        q: &QueueHandle<Self>,
    ) {
        match event {
            wl_registry::Event::Global {
                name,
                interface,
                version,
            } => match interface.as_str() {
                "wl_compositor" => state.compositor = Some(r.bind(name, version.min(4), q, ())),
                "wl_shm" => state.shm = Some(r.bind(name, 1, q, ())),
                "wl_seat" => {
                    r.bind::<wl_seat::WlSeat, _, _>(name, version.min(5), q, ());
                }
                "wl_output" => state.outputs.push(Output {
                    id: name,
                    name: String::new(),
                    proxy: r.bind(name, version.min(4), q, ()),
                    w: 0,
                    h: 0,
                    scale: 1,
                }),
                "zwlr_layer_shell_v1" => state.shell = Some(r.bind(name, version.min(4), q, ())),
                _ => (),
            },
            wl_registry::Event::GlobalRemove { name } => {
                state.outputs.retain(|o| o.id != name);
                state.changed = true;
            }
            _ => (),
        }
    }
}
impl Dispatch<wl_output::WlOutput, ()> for State {
    fn event(
        state: &mut Self,
        o: &wl_output::WlOutput,
        event: wl_output::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let Some(out) = state.outputs.iter_mut().find(|p| &p.proxy == o) else {
            return;
        };
        match event {
            wl_output::Event::Name { name } => out.name = name,
            wl_output::Event::Mode {
                flags: WEnum::Value(flags),
                width,
                height,
                ..
            } if flags.contains(wl_output::Mode::Current) => {
                out.w = width;
                out.h = height
            }
            wl_output::Event::Scale { factor } => out.scale = factor.max(1),
            wl_output::Event::Done => state.changed = true,
            _ => (),
        }
    }
}
impl Dispatch<wl_seat::WlSeat, ()> for State {
    fn event(
        state: &mut Self,
        s: &wl_seat::WlSeat,
        event: wl_seat::Event,
        _: &(),
        _: &Connection,
        q: &QueueHandle<Self>,
    ) {
        if let wl_seat::Event::Capabilities {
            capabilities: WEnum::Value(c),
        } = event
        {
            if c.contains(wl_seat::Capability::Pointer) {
                state.pointer.get_or_insert_with(|| s.get_pointer(q, ()));
            } else {
                state.pointer = None
            }
        }
    }
}
impl Dispatch<wl_pointer::WlPointer, ()> for State {
    fn event(
        state: &mut Self,
        _: &wl_pointer::WlPointer,
        event: wl_pointer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let press = match event {
            wl_pointer::Event::Enter {
                surface_x, surface_y, ..
            }
            | wl_pointer::Event::Motion {
                surface_x, surface_y, ..
            } => {
                state.cursor = (surface_x as i32, surface_y as i32);
                None
            }
            wl_pointer::Event::Button {
                button: 272,
                state: WEnum::Value(state),
                ..
            } => Some(state == wl_pointer::ButtonState::Pressed),
            _ => return,
        };
        state.events.push((state.cursor.0, state.cursor.1, press));
    }
}
impl Dispatch<layer::ZwlrLayerSurfaceV1, ()> for State {
    fn event(
        state: &mut Self,
        l: &layer::ZwlrLayerSurfaceV1,
        event: layer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            layer::Event::Configure { serial, .. } => {
                l.ack_configure(serial);
                state.ready = true
            }
            layer::Event::Closed => state.changed = true,
            _ => (),
        }
    }
}
impl Dispatch<wl_buffer::WlBuffer, usize> for State {
    fn event(
        state: &mut Self,
        b: &wl_buffer::WlBuffer,
        _: wl_buffer::Event,
        i: &usize,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        b.destroy();
        state.busy[*i] = false;
    }
}

pub(super) fn run(chat: &mut Chat) -> Result<bool> {
    let connection = Connection::connect_to_env()?;
    let mut queue = connection.new_event_queue();
    let q = queue.handle();
    connection.display().get_registry(&q, ());
    let mut state = State::default();
    queue.roundtrip(&mut state)?;
    let Some(shell) = state.shell.take() else {
        return Ok(false);
    };
    queue.roundtrip(&mut state)?;
    let compositor = state.compositor.take().ok_or("No compositor")?;
    let shm = state.shm.take().ok_or("No shared memory")?;
    loop {
        let screen = chat.screen.clone();
        let o = state
            .outputs
            .iter()
            .find(|o| o.name == screen)
            .or_else(|| state.outputs.first())
            .ok_or("No screens")?;
        let (w, h) = (o.w / o.scale, o.h / o.scale);
        println!(
            "{}",
            json!({"backend":"wayland","screens":state.outputs.iter().map(|o|&o.name).collect::<Vec<_>>()})
        );
        let surface = compositor.create_surface(&q, ());
        let layer = shell.get_layer_surface(
            &surface,
            Some(&o.proxy),
            shell::Layer::Overlay,
            "Streamerz Chat".into(),
            &q,
            (),
        );
        layer.set_anchor(layer::Anchor::Top | layer::Anchor::Left);
        layer.set_keyboard_interactivity(layer::KeyboardInteractivity::None);
        layer.set_exclusive_zone(-1);
        chat.place.fit(w, h);
        layer.set_size(chat.place.w as u32, chat.place.h as u32);
        surface.commit();
        state.ready = false;
        state.changed = false;
        chat.dirty = true;
        loop {
            queue.dispatch_pending(&mut state)?;
            if state.changed || screen != chat.screen {
                break;
            }
            for (x, y, b) in state.events.drain(..) {
                chat.pointer(x, y, b)
            }
            if let Some(slot) = state
                .busy
                .iter()
                .position(|b| !*b)
                .filter(|_| state.ready && chat.dirty)
            {
                chat.place.fit(w, h);
                let p = chat.place;
                layer.set_size(p.w as u32, p.h as u32);
                layer.set_margin(p.y, 0, 0, p.x);
                let empty = compositor.create_region(&q, ());
                surface.set_input_region(chat.locked.then_some(&empty));
                empty.destroy();
                // A released slot can be used again. Never overwrite a busy compositor buffer.
                let fd = unsafe { libc::memfd_create(c"Streamerz".as_ptr(), libc::MFD_CLOEXEC) };
                if fd < 0 {
                    return Err(std::io::Error::last_os_error().into());
                }
                // SAFETY: memfd_create handed us this descriptor and no other owner.
                let mut file = unsafe { std::fs::File::from_raw_fd(fd) };
                std::io::Write::write_all(&mut file, chat.frame())?;
                let pool = shm.create_pool(file.as_fd(), p.w * p.h * 4, &q, ());
                let b = pool.create_buffer(0, p.w, p.h, p.w * 4, wl_shm::Format::Argb8888, &q, slot);
                pool.destroy();
                state.busy[slot] = true;
                surface.attach(Some(&b), 0, 0);
                surface.damage(0, 0, p.w, p.h);
                surface.commit();
            }
            queue.flush()?;
            if let Some(guard) = queue.prepare_read() {
                if wait(chat, connection.as_fd().as_raw_fd())? {
                    guard.read()?;
                }
            }
        }
        layer.destroy();
        surface.destroy();
    }
}

use super::*;
use std::os::fd::AsRawFd;
use x11rb::{
    connection::Connection,
    protocol::{
        randr,
        shape::{self, ConnectionExt as _},
        xfixes::{self, SelectionEventMask as Selection},
        xproto::*,
        Event,
    },
    wrapper::ConnectionExt as _,
};

pub(super) fn run(chat: &mut Chat) -> Result {
    let (c, index) = x11rb::connect(None)?;
    let root = &c.setup().roots[index];
    let id = c.generate_id()?;
    let atom = |name: &str| -> Result<u32> { Ok(c.intern_atom(false, name.as_bytes())?.reply()?.atom) };
    let visual = root
        .allowed_depths
        .iter()
        .find(|d| d.depth == 32)
        .and_then(|d| d.visuals.iter().find(|v| v.class == VisualClass::TRUE_COLOR))
        .ok_or("No ARGB visual")?;
    let map = c.generate_id()?;
    c.create_colormap(ColormapAlloc::NONE, map, root.root, visual.visual_id)?;
    c.create_window(
        32,
        id,
        root.root,
        0,
        0,
        1,
        1,
        0,
        WindowClass::INPUT_OUTPUT,
        visual.visual_id,
        &CreateWindowAux::new()
            .background_pixel(0)
            .border_pixel(0)
            .colormap(map)
            .override_redirect(1)
            .event_mask(
                EventMask::EXPOSURE
                    | EventMask::BUTTON_PRESS
                    | EventMask::BUTTON_RELEASE
                    | EventMask::BUTTON_MOTION
                    | EventMask::VISIBILITY_CHANGE,
            ),
    )?
    .check()?;
    c.change_property8(
        PropMode::REPLACE,
        id,
        AtomEnum::WM_NAME,
        AtomEnum::STRING,
        b"Streamerz Chat",
    )?;
    c.change_property32(
        PropMode::REPLACE,
        id,
        atom("_NET_WM_STATE")?,
        AtomEnum::ATOM,
        &[atom("_NET_WM_STATE_ABOVE")?, atom("_NET_WM_STATE_SKIP_TASKBAR")?],
    )?;
    c.change_property32(
        PropMode::REPLACE,
        id,
        AtomEnum::WM_HINTS,
        AtomEnum::WM_HINTS,
        &[1, 0, 0, 0, 0, 0, 0, 0, 0],
    )?;
    let gc = c.generate_id()?;
    c.create_gc(gc, id, &CreateGCAux::default())?;
    let owner = atom(&format!("_NET_WM_CM_S{index}"))?;
    xfixes::query_version(&c, 2, 0)?.reply()?;
    xfixes::select_selection_input(
        &c,
        id,
        owner,
        Selection::SET_SELECTION_OWNER | Selection::SELECTION_WINDOW_DESTROY | Selection::SELECTION_CLIENT_CLOSE,
    )?;
    let mut composite = c.get_selection_owner(owner)?.reply()?.owner != 0;
    randr::select_input(
        &c,
        root.root,
        randr::NotifyMask::SCREEN_CHANGE | randr::NotifyMask::OUTPUT_CHANGE,
    )?;
    let mut origin = (0, 0);
    let mut bounds = (root.width_in_pixels as i32, root.height_in_pixels as i32);
    let mut screen = None;
    let mut mapped = false;
    loop {
        while let Some(event) = c.poll_for_event()? {
            match event {
                Event::ButtonPress(e) if e.detail == 1 => chat.pointer(e.event_x.into(), e.event_y.into(), Some(true)),
                Event::ButtonRelease(e) if e.detail == 1 => {
                    chat.pointer(e.event_x.into(), e.event_y.into(), Some(false))
                }
                Event::MotionNotify(e) => chat.pointer(e.event_x.into(), e.event_y.into(), None),
                Event::Expose(e) if e.count == 0 => chat.dirty = true,
                Event::VisibilityNotify(e) if e.state != Visibility::UNOBSCURED => {
                    c.configure_window(id, &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE))?;
                }
                Event::XfixesSelectionNotify(_) => {
                    composite = c.get_selection_owner(owner)?.reply()?.owner != 0;
                    if composite {
                        c.shape_mask(shape::SO::SET, shape::SK::BOUNDING, id, 0, 0, x11rb::NONE)?;
                    }
                    screen = None;
                    chat.dirty = true;
                }
                Event::RandrScreenChangeNotify(_) | Event::RandrNotify(_) => {
                    screen = None;
                    chat.dirty = true
                }
                Event::Error(e) => return Err(format!("{e:?}").into()),
                _ => (),
            }
        }
        if screen.as_ref() != Some(&chat.screen) {
            let monitors = randr::get_monitors(&c, root.root, true)?.reply()?.monitors;
            let mut names = vec![];
            for m in &monitors {
                names.push(String::from_utf8_lossy(&c.get_atom_name(m.name)?.reply()?.name).into_owned())
            }
            if let Some(m) = monitors.get(
                names
                    .iter()
                    .position(|s| s == &chat.screen)
                    .or_else(|| monitors.iter().position(|m| m.primary))
                    .unwrap_or(0),
            ) {
                origin = (m.x as i32, m.y as i32);
                bounds = (m.width as i32, m.height as i32);
            }
            screen = Some(chat.screen.clone());
            println!("{}", json!({"screens":names,"backend":"x11","composite":composite}));
        }
        if chat.dirty {
            chat.place.fit(bounds.0, bounds.1);
            let p = chat.place;
            let (w, h) = (p.w as u16, p.h as u16);
            c.configure_window(
                id,
                &ConfigureWindowAux::new()
                    .x(p.x + origin.0)
                    .y(p.y + origin.1)
                    .width(w as u32)
                    .height(h as u32)
                    .stack_mode(StackMode::ABOVE),
            )?;
            let full = [Rectangle {
                x: 0,
                y: 0,
                width: w,
                height: h,
            }];
            c.shape_rectangles(
                shape::SO::SET,
                shape::SK::INPUT,
                ClipOrdering::UNSORTED,
                id,
                0,
                0,
                if chat.locked { &[] } else { &full },
            )?;
            let pixels = chat.frame();
            if !composite {
                // Without a compositor transparent pixels would be black. Cut holes in the window.
                let mut spans = vec![];
                for (y, row) in pixels.chunks_exact(w as usize * 4).enumerate() {
                    let mut start = None;
                    for (x, a) in row.as_chunks::<4>().0.iter().map(|p| p[3]).chain([0]).enumerate() {
                        if a >= 96 {
                            start.get_or_insert(x);
                        } else if let Some(s) = start.take() {
                            spans.push(Rectangle {
                                x: s as i16,
                                y: y as i16,
                                width: (x - s) as u16,
                                height: 1,
                            })
                        }
                    }
                }
                c.shape_rectangles(
                    shape::SO::SET,
                    shape::SK::BOUNDING,
                    ClipOrdering::UNSORTED,
                    id,
                    0,
                    0,
                    &spans,
                )?;
            }
            if !mapped {
                c.map_window(id)?;
                mapped = true
            }
            let stride = w as usize * 4;
            let rows = 240000 / stride;
            for (i, chunk) in pixels.chunks(rows * stride).enumerate() {
                c.put_image(
                    ImageFormat::Z_PIXMAP,
                    id,
                    gc,
                    w,
                    (chunk.len() / stride) as u16,
                    0,
                    (i * rows) as i16,
                    0,
                    32,
                    chunk,
                )?;
            }
        }
        c.flush()?;
        wait(chat, c.stream().as_raw_fd())?;
    }
}

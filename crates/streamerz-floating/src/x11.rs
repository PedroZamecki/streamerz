//! X11, and XWayland where the desktop has no overlay layer (GNOME). A window the window manager leaves alone, with
//! a see-through visual and an input shape. Without a compositor it is cut to the lines instead.
use crate::paint::pixels;
use crate::pixels::{Area, Canvas};
use crate::{say, wait, web::Web, Chat, Hold, Result, EDGE};
use serde_json::json;
use std::os::fd::AsRawFd;
use std::time::{Duration, Instant};
use x11rb::{
    connection::Connection,
    cursor::Handle as Cursors,
    protocol::{
        randr,
        shape::{self, ConnectionExt as _},
        xfixes::{self, SelectionEventMask as Selection},
        xproto::*,
        Event,
    },
    rust_connection::RustConnection,
    wrapper::ConnectionExt as _,
};

/// Two programs that both want to be on top must not take turns for ever.
const RAISE: Duration = Duration::from_millis(250);

fn all(w: i32, h: i32) -> [Rectangle; 1] {
    [Rectangle {
        x: 0,
        y: 0,
        width: w as u16,
        height: h as u16,
    }]
}

/// The lines' own shape: where nothing blends windows, a see-through pixel would be black.
fn cut(canvas: &Canvas) -> Vec<Rectangle> {
    let mut spans: Vec<Rectangle> = Vec::new();
    let mut before = 0..0;
    for (y, row) in canvas.px.chunks_exact(canvas.w as usize * 4).enumerate() {
        let from = spans.len();
        let mut start = None;
        for (x, alpha) in (row.as_chunks::<4>().0.iter().map(|p| p[3]).chain([0])).enumerate() {
            if alpha >= 64 {
                start.get_or_insert(x);
            } else if let Some(start) = start.take() {
                spans.push(Rectangle {
                    x: start as i16,
                    y: y as i16,
                    width: (x - start) as u16,
                    height: 1,
                });
            }
        }
        // The same as the line above: one taller piece.
        let same = before.len() == spans.len() - from
            && spans[before.clone()]
                .iter()
                .zip(&spans[from..])
                .all(|(a, b)| (a.x, a.width) == (b.x, b.width));
        if same && !before.is_empty() {
            spans[before.clone()].iter_mut().for_each(|span| span.height += 1);
            spans.truncate(from);
        } else {
            before = from..spans.len();
        }
    }
    spans
}

fn cursor(chat: &Chat, at: (i32, i32)) -> &'static str {
    match chat
        .drag
        .as_ref()
        .map_or_else(|| chat.hold(at.0, at.1), |drag| drag.hold)
    {
        Hold::Button(_) | Hold::Tool(false) => "hand2",
        Hold::Move(true) if chat.drag.is_none() => "hand2",
        Hold::Tool(true) | Hold::Split(..) => "sb_h_double_arrow",
        Hold::Move(_) => "fleur",
        Hold::Pull(0, end) => ["top_side", "bottom_side"][usize::from(end > 0)],
        Hold::Pull(side, 0) => ["left_side", "right_side"][usize::from(side > 0)],
        Hold::Pull(side, end) => [
            ["top_left_corner", "bottom_left_corner"],
            ["top_right_corner", "bottom_right_corner"],
        ][usize::from(side > 0)][usize::from(end > 0)],
    }
}

struct Window<'a> {
    c: &'a RustConnection,
    id: u32,
    gc: u32,
    blends: bool,
    mapped: bool,
    placed: Option<(Area, bool, bool, bool)>,
    page: Option<u32>,
    outline: Option<Vec<Rectangle>>,
}
impl Window<'_> {
    fn raise(&self) -> Result {
        let top = ConfigureWindowAux::new().stack_mode(StackMode::ABOVE);
        self.c.configure_window(self.id, &top)?;
        Ok(())
    }
    fn hide(&mut self) -> Result {
        if std::mem::take(&mut self.mapped) {
            self.c.unmap_window(self.id)?;
        }
        self.outline = None;
        Ok(())
    }
    /// WebKit paints into a child. Cut its parent around both the page and the
    /// controls. Reapplying the same shape would make X expose it again.
    fn page_shape(&mut self, chat: &Chat, web: &Web) -> Result {
        let Some(page) = web.shape() else { return Ok(()) };
        let area = pixels(chat.place, chat.scale);
        let top = (chat.top() as f32 * chat.scale).round() as i32;
        if page.w != area.w || page.h != area.h - top {
            return Ok(());
        }
        let mut spans = cut(&page);
        for r in &mut spans {
            r.y += top as i16;
        }
        if !chat.locked {
            spans.extend(cut(&chat.paint.canvas));
        }
        let bounds = |r: &Rectangle| (r.x, r.y, r.width, r.height);
        if self
            .outline
            .as_ref()
            .is_none_or(|was| was.iter().map(bounds).ne(spans.iter().map(bounds)))
        {
            let c = self.c;
            // Only the first request replaces the previous shape. A detailed picture can be larger than 256 KB.
            let (first, rest) = spans.split_at(spans.len().min(28_000));
            c.shape_rectangles(
                shape::SO::SET,
                shape::SK::BOUNDING,
                ClipOrdering::UNSORTED,
                self.id,
                0,
                0,
                first,
            )?;
            for part in rest.chunks(28_000) {
                c.shape_rectangles(
                    shape::SO::UNION,
                    shape::SK::BOUNDING,
                    ClipOrdering::UNSORTED,
                    self.id,
                    0,
                    0,
                    part,
                )?;
            }
            self.outline = Some(spans);
        }
        Ok(())
    }

    fn show(&mut self, chat: &mut Chat, origin: (i32, i32), damage: &[Area]) -> Result {
        let (c, id) = (self.c, self.id);
        let area = pixels(chat.place, chat.scale);
        let full = [chat.paint.canvas.area()];
        let mut damage = damage;
        let now = Some((
            area,
            chat.locked,
            chat.editing,
            chat.web.as_ref().is_some_and(Web::transparent),
        ));
        if self.placed != now {
            self.placed = now;
            let place = ConfigureWindowAux::new()
                .x(area.x + origin.0)
                .y(area.y + origin.1)
                .width(area.w as u32)
                .height(area.h as u32);
            c.configure_window(id, &place)?;
            let whole = all(area.w, area.h);
            let clicks: &[Rectangle] = if chat.through() { &[] } else { &whole };
            c.shape_rectangles(
                shape::SO::SET,
                shape::SK::INPUT,
                ClipOrdering::UNSORTED,
                id,
                0,
                0,
                clicks,
            )?;
            let top = chat.top();
            if let (Some(page), Some(web)) = (self.page, &mut chat.web) {
                let size = (chat.place.w, (chat.place.h - top).max(1));
                let at = |n: i32| (n as f32 * chat.scale).round() as i32;
                // GTK counts in whole scales, which X11 has none of here.
                let (w, h, edge) = (at(size.0), at(size.1), at(EDGE));
                self.outline = None;
                web.place((w, h), Some(at(top)), chat.scale);
                web.keys(!chat.locked);
                // The edges stay with the window under it, which is what they resize.
                let inner = Rectangle {
                    x: edge as i16,
                    y: 0,
                    width: (w - 2 * edge).max(1) as u16,
                    height: (h - edge).max(1) as u16,
                };
                let inner = if chat.locked { all(w, h)[0] } else { inner };
                // The mouse goes to the page only where a hand may use it.
                let clicks: &[Rectangle] = if chat.editing { &[] } else { &[inner] };
                for (kind, part) in [(shape::SK::INPUT, clicks), (shape::SK::BOUNDING, &[inner][..])] {
                    c.shape_rectangles(shape::SO::SET, kind, ClipOrdering::UNSORTED, page, 0, 0, part)?;
                }
                // Locked, the place of the bar is empty: what it showed goes with its part of the window.
                let gone = if chat.locked { at(top) } else { 0 };
                let left = all(area.w, (area.h - gone).max(1));
                let kind = shape::SK::BOUNDING;
                c.shape_rectangles(shape::SO::SET, kind, ClipOrdering::UNSORTED, id, 0, gone as i16, &left)?;
            }
        }
        if !self.blends && !damage.is_empty() && self.page.is_none() {
            let spans = cut(&chat.paint.canvas);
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
        if !self.mapped {
            // Above the game from its first moment. What it had was lost while it was away.
            self.raise()?;
            c.map_window(id)?;
            self.mapped = true;
            damage = &full;
        }
        if self.page.is_some() && chat.locked {
            damage = &[];
        }
        for &part in damage {
            // A request holds 256 KB.
            let rows = (240_000 / (part.w * 4)).max(1);
            let mut top = part.y;
            while top < part.y + part.h {
                let piece = Area::new(part.x, top, part.w, rows.min(part.y + part.h - top));
                let data = chat.paint.canvas.cut(piece);
                let (w, h) = (piece.w as u16, piece.h as u16);
                c.put_image(
                    ImageFormat::Z_PIXMAP,
                    id,
                    self.gc,
                    w,
                    h,
                    piece.x as i16,
                    top as i16,
                    0,
                    32,
                    &data,
                )?;
                top += rows;
            }
        }
        Ok(())
    }
}

pub(crate) fn run(chat: &mut Chat) -> Result {
    if chat.paint.web {
        chat.web = Web::open(c"x11");
        if chat.web.is_none() {
            say(json!({"unavailable": "engine"}));
            return Ok(());
        }
    }
    let (c, index) = x11rb::connect(None)?;
    let c = &c;
    let root = &c.setup().roots[index];
    let atom = |name: &str| -> Result<u32> { Ok(c.intern_atom(false, name.as_bytes())?.reply()?.atom) };
    let visual = (root.allowed_depths.iter())
        .find(|depth| depth.depth == 32)
        .and_then(|depth| depth.visuals.iter().find(|v| v.class == VisualClass::TRUE_COLOR))
        .ok_or("No see-through visual")?;
    let colors = c.generate_id()?;
    c.create_colormap(ColormapAlloc::NONE, colors, root.root, visual.visual_id)?;
    let id = c.generate_id()?;
    let events = EventMask::EXPOSURE
        | EventMask::BUTTON_PRESS
        | EventMask::BUTTON_RELEASE
        | EventMask::POINTER_MOTION
        | EventMask::LEAVE_WINDOW
        | EventMask::VISIBILITY_CHANGE;
    // Left alone by the window manager: no focus, no taskbar, no frame.
    let with = CreateWindowAux::new()
        .background_pixel(0)
        .border_pixel(0)
        .colormap(colors)
        .override_redirect(1)
        .event_mask(events);
    let (class, see) = (WindowClass::INPUT_OUTPUT, visual.visual_id);
    c.create_window(32, id, root.root, 0, 0, 1, 1, 0, class, see, &with)?
        .check()?;
    let (string, name) = (AtomEnum::STRING, b"Streamerz Chat");
    c.change_property8(PropMode::REPLACE, id, AtomEnum::WM_NAME, string, name)?;
    c.change_property8(
        PropMode::REPLACE,
        id,
        AtomEnum::WM_CLASS,
        string,
        b"streamerz-chat\0Streamerz\0",
    )?;
    let kind = atom("_NET_WM_WINDOW_TYPE")?;
    // Compositors give this kind no shadow and no blur.
    let notification = atom("_NET_WM_WINDOW_TYPE_NOTIFICATION")?;
    c.change_property32(PropMode::REPLACE, id, kind, AtomEnum::ATOM, &[notification])?;
    // It takes no input from the keyboard.
    c.change_property32(
        PropMode::REPLACE,
        id,
        AtomEnum::WM_HINTS,
        AtomEnum::WM_HINTS,
        &[1, 0, 0, 0, 0, 0, 0, 0, 0],
    )?;
    let gc = c.generate_id()?;
    c.create_gc(gc, id, &CreateGCAux::default())?;

    let compositor = atom(&format!("_NET_WM_CM_S{index}"))?;
    xfixes::query_version(c, 2, 0)?.reply()?;
    let owners =
        Selection::SET_SELECTION_OWNER | Selection::SELECTION_WINDOW_DESTROY | Selection::SELECTION_CLIENT_CLOSE;
    xfixes::select_selection_input(c, id, compositor, owners)?;
    let changes = randr::NotifyMask::SCREEN_CHANGE | randr::NotifyMask::OUTPUT_CHANGE | randr::NotifyMask::CRTC_CHANGE;
    randr::select_input(c, root.root, changes)?;
    // What the window manager says when it changes what is on top.
    let stacking = [atom("_NET_CLIENT_LIST_STACKING")?, atom("_NET_ACTIVE_WINDOW")?];
    let root_events = ChangeWindowAttributesAux::new().event_mask(EventMask::PROPERTY_CHANGE);
    c.change_window_attributes(root.root, &root_events)?;
    let database = x11rb::resource_manager::new_from_default(c)?;
    let dpi = database
        .get_value::<f32>("Xft.dpi", "Xft.dpi")
        .ok()
        .flatten()
        .unwrap_or(96.);
    // As the app's own window does.
    chat.scale = (dpi / 96.).clamp(0.5, 8.);
    let cursors = Cursors::new(c, index, &database)?.reply()?;
    let mut cursor_ids: std::collections::HashMap<&'static str, u32> = std::collections::HashMap::new();
    let mut pointer = "";

    let page = chat.web.as_ref().map(Web::xid);
    if let Some(page) = page {
        c.reparent_window(page, id, 0, 0)?.check()?;
        chat.open_page()?;
    }
    // Who had the keyboard before the page.
    let mut before = None;

    let blends = c.get_selection_owner(compositor)?.reply()?.owner != 0;
    let mut window = Window {
        c,
        id,
        gc,
        blends,
        mapped: false,
        placed: None,
        page,
        outline: None,
    };
    let mut origin = (0, 0);
    let mut screen = None;
    let mut raised: Option<Instant> = None;
    let mut raise = false;
    let mut early = None;
    loop {
        while let Some(event) = match early.take() {
            Some(event) => Some(event),
            None => c.poll_for_event()?,
        } {
            let mut press = |x: i16, y: i16, rx: i16, ry: i16, press| {
                let scale = chat.scale;
                let at = ((f32::from(x) / scale) as i32, (f32::from(y) / scale) as i32);
                chat.pointer(at, (f32::from(rx) / scale, f32::from(ry) / scale), press);
                at
            };
            match event {
                Event::ButtonPress(e) if e.detail == 1 => {
                    press(e.event_x, e.event_y, e.root_x, e.root_y, Some(true));
                }
                // The wheel, a press for each step.
                Event::ButtonPress(e) if matches!(e.detail, 4 | 5) => {
                    let at = |n: i16| (f32::from(n) / chat.scale) as i32;
                    chat.wheel((at(e.event_x), at(e.event_y)), if e.detail == 4 { -1 } else { 1 });
                }
                Event::ButtonRelease(e) if e.detail == 1 => {
                    press(e.event_x, e.event_y, e.root_x, e.root_y, Some(false));
                }
                Event::MotionNotify(e) => {
                    let at = press(e.event_x, e.event_y, e.root_x, e.root_y, None);
                    let now = cursor(chat, at);
                    if now != std::mem::replace(&mut pointer, now) {
                        let cid = match cursor_ids.get(now) {
                            Some(&cid) => cid,
                            None => {
                                let cid = cursors.load_cursor(c, now)?;
                                cursor_ids.insert(now, cid);
                                cid
                            }
                        };
                        let shape = ChangeWindowAttributesAux::new().cursor(cid);
                        c.change_window_attributes(id, &shape)?;
                    }
                }
                Event::LeaveNotify(_) => chat.left(),
                Event::Expose(e) if e.count == 0 => chat.again(),
                Event::VisibilityNotify(e) => raise |= e.state != Visibility::UNOBSCURED,
                Event::PropertyNotify(e) => raise |= stacking.contains(&e.atom),
                Event::XfixesSelectionNotify(_) => {
                    window.blends = c.get_selection_owner(compositor)?.reply()?.owner != 0;
                    if window.blends {
                        c.shape_mask(shape::SO::SET, shape::SK::BOUNDING, id, 0, 0, x11rb::NONE)?;
                    }
                    screen = None;
                }
                Event::RandrScreenChangeNotify(_) | Event::RandrNotify(_) => screen = None,
                Event::Error(e) => return Err(format!("{e:?}").into()),
                _ => (),
            }
        }
        if std::mem::take(&mut raise) && window.mapped {
            match raised.map(|at| at + RAISE).filter(|again| *again > Instant::now()) {
                Some(again) => {
                    raise = true;
                    chat.until = Some(chat.until.map_or(again, |at| at.min(again)));
                }
                None => {
                    raised = Some(Instant::now());
                    window.raise()?;
                }
            }
        }
        if screen.as_ref() != Some(&chat.screen) {
            let monitors = randr::get_monitors(c, root.root, true)?.reply()?.monitors;
            let mut names = Vec::new();
            for monitor in &monitors {
                names.push(String::from_utf8_lossy(&c.get_atom_name(monitor.name)?.reply()?.name).into_owned());
            }
            let found = names.iter().position(|name| name == &chat.screen);
            let monitor = monitors.get(found.or_else(|| monitors.iter().position(|m| m.primary)).unwrap_or(0));
            if let Some(m) = monitor {
                origin = (i32::from(m.x), i32::from(m.y));
                let points = |n: u16| (f32::from(n) / chat.scale) as i32;
                chat.bounds = (points(m.width), points(m.height));
            }
            window.placed = None;
            screen = Some(chat.screen.clone());
            say(json!({"screens": names, "backend": "x11", "composite": window.blends}));
            chat.again();
        }
        if chat.ready() {
            let frame = chat.frame();
            if frame.empty && page.is_none() {
                window.hide()?;
            } else {
                window.show(chat, origin, &frame.damage)?;
            }
        }
        if let (Some(page), Some(web)) = (page, &chat.web) {
            if !window.blends && web.transparent() {
                window.page_shape(chat, web)?;
            }
            // The window manager doesn't know this window, so it never gives it the keyboard.
            if web.pressed() && !chat.locked {
                let had = c.get_input_focus()?.reply()?.focus;
                if had != page {
                    before = Some(had);
                    c.set_input_focus(InputFocus::PARENT, page, x11rb::CURRENT_TIME)?;
                }
            }
            if let Some(had) = before.filter(|_| chat.locked) {
                before = None;
                if c.get_input_focus()?.reply()?.focus == page {
                    // It may be gone by now, which is no error of ours.
                    c.set_input_focus(InputFocus::POINTER_ROOT, had, x11rb::CURRENT_TIME)?
                        .ignore_error();
                }
            }
        }
        c.flush()?;
        // What came along with an answer waits in the program: the socket would never say so.
        early = c.poll_for_event()?;
        if early.is_none() {
            wait(chat, c.stream().as_raw_fd())?;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_a_compositor_the_window_is_cut_to_its_lines() {
        let mut canvas = Canvas::new(20, 10);
        canvas.fill(Area::new(0, 4, 20, 6), 0., [0, 0, 0], 200, None);
        canvas.clear(Area::new(5, 9, 2, 1));
        let spans = cut(&canvas);
        let found: Vec<_> = spans.iter().map(|s| (s.x, s.y, s.width, s.height)).collect();
        assert_eq!(found, [(0, 4, 20, 5), (0, 9, 5, 1), (7, 9, 13, 1)]);
        assert!(cut(&Canvas::new(3, 3)).is_empty());
    }
}

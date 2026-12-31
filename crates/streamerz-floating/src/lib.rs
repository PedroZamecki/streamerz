//! The floating chat: a see-through window over a game or any other program. The core starts it as a program of its
//! own, resolves every line (names, badges, emotes) and writes it here as JSON, one object a line. This side connects
//! to nothing. It says back only where the user put it and what they pressed, and ends with the pipe.
mod backdrop;
mod edit;
mod last;
mod paint;
mod pictures;
mod pixels;
mod row;
mod text;
#[cfg(target_os = "linux")]
mod wayland;
#[cfg(target_os = "linux")]
mod web;
#[cfg(windows)]
mod webview;
#[cfg(windows)]
mod windows;
#[cfg(target_os = "linux")]
mod x11;

use paint::{Button, Frame, Paint};
pub use pictures::Assets;
use serde_json::{json, Value};
use std::io::BufRead;
use std::time::{Duration, Instant};

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

/// Lines that come together are drawn together, this often at most.
const PACE: Duration = Duration::from_millis(30);
const LEAST: (i32, i32) = (160, 80);
const MOST: i32 = 1600;
/// Put here by "Center" until the size of the screen is known.
const CENTER: i32 = 65535;
/// A hand isn't still: a press that went no further than this moved nothing.
const SLIP: i32 = 3;
/// How near an edge of the screen the window goes to it by itself.
const NEAR: i32 = 10;
/// How wide the app's form is, which a preview stays clear of, and how long one that dodged the mouse stays put.
const FORM: i32 = 560;
const SETTLE: Duration = Duration::from_millis(300);
/// Around a web page, this much is ours while it is unlocked: the edges that resize it.
const EDGE: i32 = 5;

/// Where the window is on its screen, in points (a pixel at 100%).
#[derive(Clone, Copy, PartialEq, Debug)]
struct Place {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}
impl Place {
    /// Keeps it whole on a screen of `w` by `h`: one that got smaller, or another one, must not hide it.
    fn fit(&mut self, (w, h): (i32, i32)) {
        self.w = self.w.clamp(LEAST.0, MOST).min(w.max(1));
        self.h = self.h.clamp(LEAST.1, MOST).min(h.max(1));
        if self.x == CENTER && self.y == CENTER {
            (self.x, self.y) = ((w - self.w) / 2, (h - self.h) / 2);
        }
        self.x = self.x.clamp(0, (w - self.w).max(0));
        self.y = self.y.clamp(0, (h - self.h).max(0));
    }
}

/// What a point of the unlocked window does.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Hold {
    Button(Button),
    /// The tools that change how the messages look. True: what is there is pulled sideways.
    Tool(bool),
    /// The edge between the names' column and the words: where the box begins and how wide it is.
    Split(f32, f32),
    /// Moves the window. True: a press without moving picks the part of a message that is there.
    Move(bool),
    /// Which sides are pulled: -1 left or top, 1 right or bottom.
    Pull(i32, i32),
}

struct Drag {
    hold: Hold,
    place: Place,
    from: (f32, f32),
    /// It went far enough to be meant.
    moved: bool,
    /// The names' column was already pulled, so this isn't another change to undo.
    split: bool,
    /// The press closed a list of the tools.
    closed: bool,
}

struct Chat {
    #[cfg(target_os = "linux")]
    input: std::io::BufReader<std::fs::File>,
    #[cfg(target_os = "linux")]
    expiry: Option<std::os::fd::OwnedFd>,
    place: Place,
    /// Where it goes back to when it was lent room for the tools.
    rest: Option<Place>,
    /// Of the screen it is on, in points.
    bounds: (i32, i32),
    scale: f32,
    locked: bool,
    /// Its form is open: a preview that stays out of the form's way.
    editing: bool,
    /// That form is about another window.
    aside: bool,
    /// The side of the screen it went to, and when.
    side: (bool, Option<Instant>),
    screen: String,
    capture: bool,
    /// What the web page of this window is, when it shows one.
    page: Value,
    #[cfg(target_os = "linux")]
    web: Option<web::Web>,
    #[cfg(windows)]
    web: Option<webview::Web>,
    paint: Paint,
    dirty: bool,
    /// Under the user's hand: not held back.
    urgent: bool,
    last: Option<Instant>,
    until: Option<Instant>,
    drag: Option<Drag>,
    /// The look the core has.
    told: Value,
    /// Messages nobody wrote keep coming, as far as the core knows.
    flow: bool,
    #[cfg(feature = "test-support")]
    frames: u64,
}

fn say(v: Value) {
    println!("{v}");
}

impl Chat {
    fn new(assets: Assets) -> Result<Self> {
        Ok(Self {
            #[cfg(target_os = "linux")]
            input: std::io::BufReader::new(std::os::fd::AsFd::as_fd(&std::io::stdin()).try_clone_to_owned()?.into()),
            #[cfg(target_os = "linux")]
            expiry: None,
            place: Place {
                x: 32,
                y: 32,
                w: 400,
                h: 480,
            },
            rest: None,
            bounds: (1920, 1080),
            scale: 1.,
            locked: true,
            editing: false,
            aside: false,
            side: (false, None),
            screen: String::new(),
            capture: false,
            page: Value::Null,
            web: None,
            paint: Paint::new(assets),
            dirty: true,
            urgent: false,
            last: None,
            until: None,
            drag: None,
            told: Value::Null,
            flow: false,
            #[cfg(feature = "test-support")]
            frames: 0,
        })
    }

    fn command(&mut self, mut v: Value) {
        last::configure(&v);
        if v["shot"] == true {
            if let Some(web) = &self.web {
                #[cfg(target_os = "linux")]
                return web.shot();
                // SAFETY: on the window's own thread, as everything of it.
                #[cfg(windows)]
                return unsafe { web.shot() };
            }
            return say(json!({"shot": self.paint.shot()}));
        }
        if v["fonts"] == true {
            return say(json!({"fonts": self.paint.fonts()}));
        }
        if v["style"] == true {
            self.paint.edit.show(None);
            self.urgent = true;
        }
        if v["links"].is_object() {
            self.paint.links(&v["links"]);
        }
        if let Some(files) = v.get("files") {
            self.paint.files(files);
        }
        if let Some(gone) = v.get("remove") {
            self.paint.remove(gone);
        }
        if v["clear"] == true {
            self.paint.clear();
        }
        let aside = v["editing"] == "aside";
        let editing = aside || v["editing"] == true;
        if let Some(o) = v.get("settings") {
            let number = |key: &str, unset: i32| o[key].as_i64().map_or(unset, |n| n.clamp(0, 65535) as i32);
            let had = self.place;
            self.place = Place {
                x: number("x", had.x),
                y: number("y", had.y),
                w: number("width", had.w),
                h: number("height", had.h),
            };
            self.rest = None;
            // Its own answer to a change made in the window doesn't take the tool from the hand.
            if !matches!(&self.drag, Some(drag) if matches!(drag.hold, Hold::Tool(_) | Hold::Split(..))) {
                self.drag = None;
            }
            if (self.editing, self.aside) != (editing, aside) {
                // The one the form is about is on the left, the others on the right.
                (self.editing, self.aside, self.side) = (editing, aside, (aside, Some(Instant::now())));
                self.paint.redraw();
            }
            self.locked = editing || o["locked"] != false;
            self.capture = o["excludeCapture"] == true;
            self.screen = o["screen"].as_str().unwrap_or_default().into();
            if editing {
                // Lines of a preview show without anyone writing.
                v["settings"]["locked"] = false.into();
            }
            self.paint.told(&mut v);
            self.told = self.paint.looks();
            self.page = v["page"].take();
            if self.page.is_object() {
                self.page["locked"] = self.locked.into();
            }
            self.urgent = true;
        }
        if v["line"].is_object() {
            let age = Duration::from_millis(v["age"].as_u64().unwrap_or(0));
            self.paint.add(v["line"].take(), age);
        }
        self.dirty = true;
    }

    /// Whether the mouse goes to what is behind it.
    fn through(&self) -> bool {
        self.locked && !self.editing
    }

    /// Gives the engine what the page should be.
    #[cfg(target_os = "linux")]
    fn open_page(&mut self) -> Result {
        match &mut self.web {
            Some(web) if !self.page.is_null() => web.configure(&self.page),
            _ => Ok(()),
        }
    }

    /// Whether there is something to draw, now.
    fn ready(&mut self) -> bool {
        let now = Instant::now();
        if self.until.is_some_and(|at| now >= at) {
            (self.dirty, self.until) = (true, None);
        }
        if !self.dirty {
            return false;
        }
        let free = self
            .last
            .map(|last| last + PACE)
            .filter(|free| *free > now && !self.urgent);
        if let Some(free) = free {
            self.until = Some(self.until.map_or(free, |at| at.min(free)));
        }
        free.is_none()
    }

    fn frame(&mut self) -> Frame {
        (self.dirty, self.urgent) = (false, false);
        let edit = &mut self.paint.edit;
        if std::mem::take(&mut edit.test) {
            say(json!({"test": true}));
        }
        // They end with the tools, however these are closed.
        let flow = edit.open && edit.flow && !self.locked;
        if std::mem::replace(&mut self.flow, flow) != flow {
            say(json!({"flow": flow}));
        }
        self.place.fit(self.bounds);
        if self.paint.edit.open && !self.editing {
            if self.rest.is_none() {
                self.rest = Some(self.place);
            }
            self.place.w = self.place.w.max(edit::LEAST.0);
            self.place.h = self.place.h.max(edit::LEAST.1);
            self.place.fit(self.bounds);
        } else if let Some(rest) = self.rest.take() {
            self.place = rest;
        }
        if self.editing {
            // Beside a form in the middle of the screen. Where the form really is no system tells every program, so
            // it also goes to the other side when the mouse comes to it.
            let room = (self.bounds.0 - FORM) / 2 - NEAR;
            self.place.w = self.place.w.min(room.max(LEAST.0));
            self.place.x = if self.side.0 { self.bounds.0 - self.place.w } else { 0 };
            if !self.aside {
                self.place.y = 0;
            }
        }
        let area = paint::pixels(self.place, self.scale);
        if self.locked && self.paint.web {
            self.until = None;
            if self.editing {
                // As good as nothing, over the page: it feels the mouse.
                self.paint.resize(area.w, area.h, self.scale);
                return self.paint.veil();
            }
            // The page is all there is.
            self.paint.resize(1, 1, self.scale);
            return Frame {
                empty: true,
                ..Default::default()
            };
        }
        self.paint.resize(area.w, area.h, self.scale);
        let frame = self.paint.draw();
        self.until = frame.next;
        if !frame.damage.is_empty() {
            self.last = Some(Instant::now());
        }
        #[cfg(feature = "test-support")]
        if !frame.damage.is_empty() {
            self.frames += 1;
            let drawn: i32 = frame.damage.iter().map(|part| part.w * part.h).sum();
            say(json!({"frame": self.frames, "drawn": drawn, "locked": self.locked, "empty": frame.empty}));
        }
        frame
    }

    /// What the window showed was lost (uncovered, another screen, another scale): all of it is drawn again. A drag
    /// goes on: moving the window uncovers it.
    fn again(&mut self) {
        self.paint.redraw();
        (self.dirty, self.urgent) = (true, true);
    }

    /// Where the web page starts in the window. Locked, it stays where it was under the bar, except at the top of the
    /// screen, where it goes up to the edge.
    fn top(&self) -> i32 {
        if self.locked && self.place.y == 0 {
            0
        } else {
            paint::BAR
        }
    }

    fn hold(&self, x: i32, y: i32) -> Hold {
        if let Some(button) = self.paint.button(x, y) {
            return Hold::Button(button);
        }
        if self.paint.tools_have((x, y)) {
            return Hold::Tool(self.paint.slides((x, y)));
        }
        let (w, h) = (self.place.w, self.place.h);
        let side = |at: i32, long: i32, near: i32| i32::from(at >= long - near) - i32::from(at < near);
        let (mut left, mut top) = (side(x, w, 7), side(y, h, 5));
        // A corner is easier to hit.
        if left != 0 || top != 0 {
            (left, top) = (side(x, w, 16), side(y, h, 16));
        }
        if left != 0 || top != 0 {
            return Hold::Pull(left, top);
        }
        if let Some((left, wide)) = self.paint.splits((x, y)) {
            return Hold::Split(left, wide);
        }
        Hold::Move(self.paint.picks((x, y)))
    }

    /// The pointer at `at` in the window, and at `on` anywhere that doesn't move with it. `press`: the button went
    /// down or up.
    fn pointer(&mut self, at: (i32, i32), on: (f32, f32), press: Option<bool>) {
        if self.editing {
            // What was on its way already is of the place it left, and so is a pointer that isn't over it.
            let over = (0..self.place.w).contains(&at.0) && (0..self.place.h).contains(&at.1);
            if over && self.side.1.is_none_or(|at| at.elapsed() > SETTLE) {
                self.side = (!self.side.0, Some(Instant::now()));
                (self.dirty, self.urgent) = (true, true);
            }
            return;
        }
        if self.locked {
            self.drag = None;
            return;
        }
        match press {
            Some(true) => {
                let hold = self.hold(at.0, at.1);
                let mut closed = false;
                if matches!(hold, Hold::Tool(_)) {
                    self.paint.press(at);
                } else if self.paint.edit.close() {
                    closed = true;
                    self.paint.redraw();
                }
                self.drag = Some(Drag {
                    hold,
                    place: self.place,
                    from: on,
                    moved: false,
                    split: false,
                    closed,
                });
                (self.dirty, self.urgent) = (true, true);
            }
            Some(false) => {
                let Some(drag) = self.drag.take() else { return };
                match drag.hold {
                    // Let go of somewhere else, it wasn't meant.
                    Hold::Button(button) if self.paint.button(at.0, at.1) == Some(button) => match button {
                        Button::Lock => say(json!({"lock": true})),
                        Button::Hide => say(json!({"hide": true})),
                        Button::Look => {
                            if self.paint.edit.open {
                                self.paint.edit.hide();
                            } else {
                                self.paint.edit.show(None);
                            }
                            self.paint.redraw_bar();
                        }
                    },
                    Hold::Button(_) => {}
                    Hold::Tool(_) => {
                        self.paint.edit.release();
                        self.tell_look();
                    }
                    Hold::Split(..) => self.tell_look(),
                    Hold::Move(_) if !drag.moved => {
                        self.paint.pick(at, drag.closed);
                        self.paint.redraw_bar();
                    }
                    hold if drag.place != self.place => {
                        let mut p = self.place;
                        if let Some(rest) = &mut self.rest {
                            // Lent room isn't its own, unless it was pulled to that.
                            if !matches!(hold, Hold::Pull(..)) {
                                (p.w, p.h) = (rest.w, rest.h);
                            }
                            *rest = p;
                        }
                        say(json!({"move": {"x": p.x, "y": p.y, "width": p.w, "height": p.h}}));
                    }
                    _ => {}
                }
                (self.dirty, self.urgent) = (true, true);
            }
            None => {
                let Some(drag) = &mut self.drag else {
                    let over = self.paint.button(at.0, at.1);
                    self.hover(over);
                    if self.paint.point(Some(at)) {
                        (self.dirty, self.urgent) = (true, true);
                    }
                    return;
                };
                let by = ((on.0 - drag.from.0).round() as i32, (on.1 - drag.from.1).round() as i32);
                drag.moved |= by.0.abs().max(by.1.abs()) > SLIP;
                let changed = match drag.hold {
                    Hold::Button(_) => false,
                    Hold::Tool(_) => self.paint.pull(at),
                    // A press that only trembled changes nothing.
                    Hold::Split(..) if !drag.moved => false,
                    Hold::Split(left, wide) => {
                        let first = !std::mem::replace(&mut drag.split, true);
                        self.paint.split(at, (left, wide), first);
                        true
                    }
                    Hold::Move(_) if !drag.moved => false,
                    hold => {
                        let place = dragged(drag.place, hold, by, self.bounds);
                        std::mem::replace(&mut self.place, place) != place
                    }
                };
                if changed {
                    (self.dirty, self.urgent) = (true, true);
                }
            }
        }
    }
    /// The wheel turned over the window: up is -1.
    fn wheel(&mut self, at: (i32, i32), by: i32) {
        if !self.locked && !self.editing && self.paint.wheel(at, by) {
            (self.dirty, self.urgent) = (true, true);
            self.tell_look();
        }
    }
    /// The look was changed here: the core keeps it.
    fn tell_look(&mut self) {
        let looks = self.paint.looks();
        if looks != self.told {
            self.paint.edit.turn += 1;
            say(json!({"look": looks, "turn": self.paint.edit.turn}));
            self.told = looks;
        }
    }
    /// The pointer left.
    fn left(&mut self) {
        self.hover(None);
        if self.paint.point(None) {
            (self.dirty, self.urgent) = (true, true);
        }
    }
    fn hover(&mut self, over: Option<Button>) {
        if self.paint.hover(over) {
            (self.dirty, self.urgent) = (true, true);
        }
    }
}

/// `place` after a drag of `by`: moved, next to an edge of the screen when it is near, or pulled larger.
fn dragged(place: Place, hold: Hold, by: (i32, i32), (w, h): (i32, i32)) -> Place {
    let mut p = place;
    match hold {
        Hold::Pull(side, end) => {
            // The other side stays where it is.
            let pull = |at: &mut i32, long: &mut i32, side: i32, by: i32, least: i32, room: i32| {
                let (start, stop) = (*at, *at + *long);
                match side {
                    -1 => {
                        *at = (start + by).clamp((stop - MOST).max(0), (stop - least).max(0));
                        *long = stop - *at;
                    }
                    1 => *long = (*long + by).clamp(least, MOST.min(room - start).max(least)),
                    _ => {}
                }
            };
            pull(&mut p.x, &mut p.w, side, by.0, LEAST.0, w);
            pull(&mut p.y, &mut p.h, end, by.1, LEAST.1, h);
        }
        _ => {
            let edge = |at: i32, long: i32, room: i32| {
                let last = (room - long).max(0);
                let at = at.clamp(0, last);
                if at < NEAR {
                    0
                } else if at > last - NEAR {
                    last
                } else {
                    at
                }
            };
            p.x = edge(place.x + by.0, p.w, w);
            p.y = edge(place.y + by.1, p.h, h);
        }
    }
    p
}

/// Runs the window until the core closes the pipe.
pub fn run(assets: Assets) -> Result {
    last::hook();
    let done = open(assets);
    if let Err(error) = &done {
        last::failed(error.as_ref());
    }
    done
}
fn open(assets: Assets) -> Result {
    let mut chat = Chat::new(assets)?;
    let mut line = String::new();
    #[cfg(target_os = "linux")]
    let count = chat.input.read_line(&mut line)?;
    #[cfg(windows)]
    let count = std::io::stdin().lock().read_line(&mut line)?;
    if count == 0 {
        return Ok(());
    }
    chat.command(serde_json::from_str(&line)?);
    #[cfg(target_os = "linux")]
    {
        if std::env::var_os("WAYLAND_DISPLAY").is_some() && wayland::run(&mut chat)? {
            return Ok(());
        }
        if std::env::var_os("DISPLAY").is_none() {
            say(json!({"unavailable": "display"}));
            return Ok(());
        }
        x11::run(&mut chat)
    }
    #[cfg(windows)]
    {
        windows::run(chat)
    }
}

/// Sleeps until the display or the core says something, or something is due. True: the display did.
#[cfg(target_os = "linux")]
fn wait(chat: &mut Chat, fd: i32) -> Result<bool> {
    use std::io::Read;
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
    // Something is due at once: only look.
    let now = Instant::now();
    let due = chat.until.is_some_and(|at| at <= now);
    let mut timer = -1;
    if let Some(at) = chat.until.filter(|_| !due) {
        if chat.expiry.is_none() {
            // A wait of `poll` stops while the computer sleeps. This clock goes on: old lines are gone when it wakes.
            // SAFETY: the descriptor is new and owned only here.
            let raw = unsafe { libc::timerfd_create(libc::CLOCK_BOOTTIME, libc::TFD_CLOEXEC) };
            if raw < 0 {
                return Err(std::io::Error::last_os_error().into());
            }
            chat.expiry = Some(unsafe { OwnedFd::from_raw_fd(raw) });
        }
        timer = chat.expiry.as_ref().map_or(-1, |fd| fd.as_raw_fd());
        let left = at.saturating_duration_since(now) + Duration::from_micros(200);
        let spec = libc::itimerspec {
            it_interval: libc::timespec { tv_sec: 0, tv_nsec: 0 },
            it_value: libc::timespec {
                tv_sec: left.as_secs() as i64,
                tv_nsec: i64::from(left.subsec_nanos()),
            },
        };
        // SAFETY: the timer lives through the poll. Setting it takes back what it had to say.
        if unsafe { libc::timerfd_settime(timer, 0, &spec, std::ptr::null_mut()) } < 0 {
            return Err(std::io::Error::last_os_error().into());
        }
    }
    let mut fds = [fd, 0, timer].map(|fd| libc::pollfd {
        fd,
        events: libc::POLLIN,
        revents: 0,
    });
    let read = !chat.input.buffer().is_empty();
    let long = if read || due { 0 } else { -1 };
    let done = match &mut chat.web {
        Some(web) => web.poll(&mut fds, long),
        // SAFETY: three descriptors, alive through the call.
        None => unsafe { libc::poll(fds.as_mut_ptr(), 3, long) },
    };
    if done < 0 {
        let error = std::io::Error::last_os_error();
        if error.kind() != std::io::ErrorKind::Interrupted {
            return Err(error.into());
        }
        return Ok(false);
    }
    if fds[2].revents != 0 {
        (chat.dirty, chat.until) = (true, None);
    }
    if read || fds[1].revents != 0 {
        let mut line = String::new();
        if chat.input.by_ref().take(16 << 20).read_line(&mut line)? == 0 {
            // The core closed or is gone, and the window goes with it.
            std::process::exit(0)
        }
        chat.command(serde_json::from_str(&line)?);
        chat.open_page()?;
    }
    Ok(fds[0].revents != 0)
}

#[cfg(test)]
mod tests;

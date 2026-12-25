//! A small, disposable surface. The parent supplies already resolved Chat lines over stdin.
//! No connection to a service or to the main window is needed here.
mod paint;
#[cfg(feature = "test-support")]
pub mod proof;
#[cfg(target_os = "linux")]
mod wayland;
#[cfg(windows)]
mod windows;
#[cfg(target_os = "linux")]
mod x11;

use serde_json::{json, Value};
use std::io::BufRead;
use std::time::Instant;

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;
#[derive(Clone, Copy, PartialEq)]
struct Place {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}
impl Place {
    fn fit(&mut self, w: i32, h: i32) {
        self.w = self.w.clamp(160, 1600).min(w.max(1));
        self.h = self.h.clamp(80, 1600).min(h.max(1));
        self.x = self.x.clamp(0, (w - self.w).max(0));
        self.y = self.y.clamp(0, (h - self.h).max(0));
    }
}
struct Chat {
    #[cfg(target_os = "linux")]
    input: std::io::BufReader<std::fs::File>,
    place: Place,
    locked: bool,
    screen: String,
    capture: bool,
    paint: paint::Paint,
    dirty: bool,
    frames: u64,
    drag: Option<(Place, i32, i32)>,
    until: Option<Instant>,
}
impl Chat {
    fn new() -> Self {
        Self {
            #[cfg(target_os = "linux")]
            input: std::io::BufReader::new(
                std::os::fd::AsFd::as_fd(&std::io::stdin())
                    .try_clone_to_owned()
                    .unwrap()
                    .into(),
            ),
            place: Place {
                x: 32,
                y: 32,
                w: 400,
                h: 480,
            },
            locked: true,
            screen: String::new(),
            capture: false,
            paint: paint::Paint::new(),
            dirty: true,
            frames: 0,
            drag: None,
            until: None,
        }
    }
    fn command(&mut self, v: Value) {
        if let Some(o) = v.get("settings") {
            for (k, d) in [
                ("x", &mut self.place.x),
                ("y", &mut self.place.y),
                ("width", &mut self.place.w),
                ("height", &mut self.place.h),
            ] {
                if let Some(n) = o[k].as_i64() {
                    *d = n.clamp(0, 65535) as i32
                }
            }
            self.locked = o["locked"] != false;
            self.capture = o["excludeCapture"] == true;
            self.screen = o["screen"].as_str().unwrap_or_default().into();
        }
        if let Some(line) = v.get("line") {
            self.paint.add(line);
        }
        self.dirty = true;
    }
    fn frame(&mut self) -> &[u8] {
        self.dirty = false;
        self.frames += 1;
        #[cfg(feature = "test-support")]
        println!("{}", json!({"frame":self.frames}));
        self.paint.draw(self.place)
    }
    fn timeout(&self) -> i32 {
        self.until.map_or(-1, |t| {
            t.saturating_duration_since(Instant::now()).as_millis().min(300_000) as i32 + 1
        })
    }
    fn pointer(&mut self, x: i32, y: i32, button: Option<bool>) {
        if self.locked {
            self.drag = None;
            return;
        }
        if button == Some(true) {
            self.drag = Some((self.place, x, y));
        } else if button == Some(false) {
            if self.drag.take().is_some() {
                let p = self.place;
                println!("{}", json!({"move":{"x":p.x,"y":p.y,"width":p.w,"height":p.h}}));
            }
        } else if let Some((p, sx, sy)) = self.drag {
            let dx = x + self.place.x - p.x - sx;
            let dy = y + self.place.y - p.y - sy;
            let right = sx >= p.w - 10;
            let bottom = sy >= p.h - 10;
            if right || bottom {
                if right {
                    self.place.w = p.w + dx
                }
                if bottom {
                    self.place.h = p.h + dy
                }
            } else {
                self.place.x = p.x + dx;
                self.place.y = p.y + dy;
            }
            self.dirty = true;
        }
    }
}
pub fn run() -> Result {
    let mut chat = Chat::new();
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
        x11::run(&mut chat)
    }
    #[cfg(windows)]
    {
        windows::run(chat)
    }
}

#[cfg(target_os = "linux")]
fn wait(chat: &mut Chat, fd: i32) -> Result<bool> {
    use std::io::Read;
    let mut fds = [fd, 0].map(|fd| libc::pollfd {
        fd,
        events: libc::POLLIN,
        revents: 0,
    });
    let pending = !chat.input.buffer().is_empty();
    // SAFETY: two writable descriptors, live through the call.
    if unsafe { libc::poll(fds.as_mut_ptr(), 2, if pending { 0 } else { chat.timeout() }) } < 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    if pending || fds[1].revents != 0 {
        let mut line = String::new();
        if chat.input.by_ref().take(4 << 20).read_line(&mut line)? == 0 {
            std::process::exit(0)
        }
        chat.command(serde_json::from_str(&line)?);
    }
    Ok(fds[0].revents != 0)
}

//! OBS's own picture of a scene, as the Streamerz module shares it (docs/PROTOCOL.md of streamerz-obs).
//! Asking for a picture is one number written in shared memory. On Linux the picture is a texture both
//! programs hold: it never leaves the graphics card. Elsewhere, or where the card can't, it is copied
//! through that memory. Nothing is encoded, sent or decoded on the way: the page shows what OBS drew.
use super::*;
#[cfg(target_os = "linux")]
use crate::controls::moving::{blank, seen};
use crate::controls::moving::{let_go, present_again, Takes};
#[cfg(not(target_os = "linux"))]
use image::{Frame, RgbaImage};

const MAGIC: u32 = 0x5756_5A53;
const PIXELS: usize = 64;
const WANT: u64 = 16;
const SEQ: u64 = 24;
/// OBS draws a picture within two frames. This long without one means its view is gone.
const SILENT: Duration = Duration::from_secs(2);
/// How often a view nobody sees is looked at.
const HIDDEN: Duration = Duration::from_millis(250);
/// The same for the sound levels, which say each second that they are there.
const GONE: Duration = Duration::from_secs(4);

/// The memory, by the name the module gave it.
#[cfg(not(windows))]
struct Memory(std::fs::File);

#[cfg(not(windows))]
impl Memory {
    // Shared memory is a file there: read and written as one, it needs no mapping.
    fn open(name: &str) -> Option<Self> {
        let path = std::path::Path::new("/dev/shm").join(name.strip_prefix('/')?);
        let file = std::fs::File::options().read(true).write(true).open(&path).ok()?;
        // Both programs hold it now. Without its name it goes with them, even when OBS crashes.
        let _ = std::fs::remove_file(path);
        Some(Self(file))
    }
    fn read(&self, at: u64, to: &mut [u8]) -> bool {
        std::os::unix::fs::FileExt::read_exact_at(&self.0, to, at).is_ok()
    }
    fn write(&self, at: u64, value: u64) -> bool {
        std::os::unix::fs::FileExt::write_all_at(&self.0, &value.to_ne_bytes(), at).is_ok()
    }
}

#[cfg(windows)]
struct Memory(windows_sys::Win32::System::Memory::MEMORY_MAPPED_VIEW_ADDRESS, usize);

#[cfg(windows)]
impl Memory {
    fn open(name: &str) -> Option<Self> {
        use windows_sys::Win32::{
            Foundation::CloseHandle,
            System::Memory::{
                MapViewOfFile, OpenFileMappingW, VirtualQuery, FILE_MAP_ALL_ACCESS, MEMORY_BASIC_INFORMATION,
            },
        };
        let wide: Vec<u16> = name.encode_utf16().chain([0]).collect();
        // SAFETY: the name ends in zero, the handle is closed once mapped, and the size comes from Windows.
        unsafe {
            let handle = OpenFileMappingW(FILE_MAP_ALL_ACCESS, 0, wide.as_ptr());
            if handle.is_null() {
                return None;
            }
            let view = MapViewOfFile(handle, FILE_MAP_ALL_ACCESS, 0, 0, 0);
            CloseHandle(handle);
            if view.Value.is_null() {
                return None;
            }
            let mut info: MEMORY_BASIC_INFORMATION = std::mem::zeroed();
            VirtualQuery(view.Value, &mut info, size_of::<MEMORY_BASIC_INFORMATION>());
            Some(Self(view, info.RegionSize))
        }
    }
    fn read(&self, at: u64, to: &mut [u8]) -> bool {
        let at = at as usize;
        let inside = at.checked_add(to.len()).is_some_and(|end| end <= self.1);
        if inside {
            // SAFETY: the range was just checked to be inside the mapping, which lives as long as `self`.
            unsafe { std::ptr::copy_nonoverlapping(self.0.Value.cast::<u8>().add(at), to.as_mut_ptr(), to.len()) }
        }
        inside
    }
    fn write(&self, at: u64, value: u64) -> bool {
        let at = at as usize;
        let inside = at + 8 <= self.1;
        if inside {
            // SAFETY: inside the mapping, and the module reads this aligned field as an atomic.
            unsafe {
                (*self.0.Value.cast::<u8>().add(at).cast::<std::sync::atomic::AtomicU64>())
                    .store(value, std::sync::atomic::Ordering::Release);
            }
        }
        inside
    }
}

#[cfg(windows)]
impl Drop for Memory {
    fn drop(&mut self) {
        // SAFETY: mapped in `open`, unmapped once.
        unsafe { windows_sys::Win32::System::Memory::UnmapViewOfFile(self.0) };
    }
}

const LEVELS: u32 = 0x4C56_5A53;
const METER: usize = 32;
/// How often levels are read.
const TURN: Duration = Duration::from_millis(50);
/// An input that sent no sound for this long is silent.
const QUIET: Duration = Duration::from_millis(400);

struct Meter {
    input: String,
    seq: u32,
    at: Instant,
    shown: [u8; 4],
}

/// The mixer's sound levels, where OBS leaves them.
pub(super) struct Levels {
    memory: Memory,
    meters: Vec<Meter>,
    want: u64,
    beat: (u64, Instant),
    read: Instant,
}

/// Decibels as a meter shows them: 60 of them, in 255 steps.
fn meter_byte(db: f32) -> u8 {
    ((1. + db.clamp(-60., 0.) / 60.) * 255.).round() as u8
}

impl Levels {
    pub fn open(v: &Value) -> Option<Self> {
        let name = text(&v["name"]);
        let own = name
            .strip_prefix("/streamerz-levels-")
            .or_else(|| name.strip_prefix("Local\\streamerz-levels-"))?;
        if !own.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let memory = Memory::open(name)?;
        let mut head = [0; 8];
        let now = Instant::now();
        let meters: Vec<_> = list(&v["inputs"])
            .iter()
            .map(|id| Meter {
                input: text(id).to_owned(),
                seq: 0,
                at: now,
                shown: [0; 4],
            })
            .collect();
        let magic = memory.read(0, &mut head) && head[..4] == LEVELS.to_ne_bytes();
        (magic && head[4..] == (meters.len() as u32).to_ne_bytes()).then_some(Self {
            memory,
            meters,
            want: 0,
            beat: (0, now),
            read: now,
        })
    }

    /// The levels to show now, for the inputs whose changed. None when OBS let these go: they are opened again.
    fn next(&mut self) -> Option<Vec<(&str, [u8; 4])>> {
        if self.read.elapsed() < TURN * 9 / 10 {
            return Some(vec![]);
        }
        let now = Instant::now();
        self.read = now;
        self.want += 1;
        let mut beat = [0; 8];
        let mut all = vec![0; self.meters.len() * METER];
        if !self.memory.write(WANT, self.want)
            || !self.memory.read(SEQ, &mut beat)
            || !self.memory.read(PIXELS as u64, &mut all)
        {
            return None;
        }
        let beat = u64::from_ne_bytes(beat);
        if beat != self.beat.0 {
            self.beat = (beat, now);
        } else if now - self.beat.1 > GONE {
            return None;
        }
        let word = |at: usize| [all[at], all[at + 1], all[at + 2], all[at + 3]];
        let changed = self.meters.iter_mut().enumerate().filter_map(|(i, meter)| {
            let seq = u32::from_ne_bytes(word(i * METER));
            if seq != meter.seq {
                (meter.seq, meter.at) = (seq, now);
            }
            let sounds = now - meter.at < QUIET;
            let mut next = meter.shown;
            for (n, shown) in next.iter_mut().enumerate() {
                // Two magnitudes, then two peaks. Shown as pairs, falling slower than the sound does.
                let (side, peak) = (n / 2, n % 2);
                let db = f32::from_ne_bytes(word(i * METER + 4 + (peak * 2 + side) * 4));
                let level = if sounds && seq > 0 { meter_byte(db) } else { 0 };
                *shown = shown.saturating_sub([12, 5][peak]).max(level);
            }
            (next != meter.shown).then(|| {
                meter.shown = next;
                (meter.input.as_str(), next)
            })
        });
        Some(changed.collect())
    }
}

/// Where OBS leaves its textures: a socket of this user, there only while a view is being opened.
#[cfg(target_os = "linux")]
pub(super) struct Door {
    listener: std::os::unix::net::UnixListener,
    path: std::path::PathBuf,
}

#[cfg(target_os = "linux")]
impl Door {
    pub fn open() -> Option<Self> {
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let folder = std::path::PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR")?);
        let path = folder.join(format!("streamerz-view-{}-{n}.sock", std::process::id()));
        // One of a program that crashed, with the same number.
        let _ = std::fs::remove_file(&path);
        let listener = std::os::unix::net::UnixListener::bind(&path).ok()?;
        listener.set_nonblocking(true).ok()?;
        Some(Self { listener, path })
    }

    pub fn path(&self) -> Option<&str> {
        self.path.to_str()
    }

    /// The files OBS sent before it answered.
    fn take(&self, most: usize) -> Option<Vec<std::os::fd::OwnedFd>> {
        use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
        const ROOM: usize = 256;
        let (line, _) = self.listener.accept().ok()?;
        line.set_nonblocking(true).ok()?;
        let mut mark = [0u8; 1];
        let mut room = [0u64; ROOM / 8];
        let mut files = vec![];
        // SAFETY: every pointer is to a buffer above, with its size, and each file received is owned once.
        unsafe {
            let mut text = libc::iovec {
                iov_base: mark.as_mut_ptr().cast(),
                iov_len: 1,
            };
            let mut message: libc::msghdr = std::mem::zeroed();
            message.msg_iov = &mut text;
            message.msg_iovlen = 1;
            message.msg_control = room.as_mut_ptr().cast();
            message.msg_controllen = ROOM as _;
            if libc::recvmsg(line.as_raw_fd(), &mut message, libc::MSG_CMSG_CLOEXEC) != 1 {
                return None;
            }
            let mut head = libc::CMSG_FIRSTHDR(&message);
            while !head.is_null() {
                if (*head).cmsg_level == libc::SOL_SOCKET && (*head).cmsg_type == libc::SCM_RIGHTS {
                    let bytes = (*head).cmsg_len as usize - libc::CMSG_LEN(0) as usize;
                    let from = libc::CMSG_DATA(head).cast::<i32>();
                    for i in 0..bytes / size_of::<i32>() {
                        files.push(OwnedFd::from_raw_fd(from.add(i).read_unaligned()));
                    }
                }
                head = libc::CMSG_NXTHDR(&message, head);
            }
        }
        (files.len() == most).then_some(files)
    }
}

#[cfg(target_os = "linux")]
impl Drop for Door {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// The textures of a view, as one image that shows them in turn. Picture `seq` is in `seq % slots`.
struct Textures {
    image: Arc<RenderImage>,
    #[cfg_attr(not(target_os = "linux"), expect(dead_code, reason = "only Linux shares textures"))]
    slots: u64,
}

#[cfg(target_os = "linux")]
impl Textures {
    fn open(shared: &Value, (width, height): (u32, u32), door: Option<&Door>) -> Option<Self> {
        use gpui_wgpu::external::{offer, External};
        let slots = shared["slots"].as_u64().filter(|n| (2..=8).contains(n))? as usize;
        let number = |key: &str| shared[key].as_u64().and_then(|n| u32::try_from(n).ok());
        let (format, stride, offset) = (number("format")?, number("rowBytes")?, number("offset")?);
        let modifier = shared["modifier"].as_str()?.parse().ok()?;
        let files = door?.take(slots)?.into_iter().map(|file| External {
            file,
            width,
            height,
            format,
            modifier,
            stride,
            offset,
        });
        let image = blank(width, height);
        offer(image.id, files.collect());
        Some(Self {
            image,
            slots: slots as u64,
        })
    }

    /// The card refused one of them.
    fn refused(&self) -> bool {
        use gpui_wgpu::external::{shown, Shown};
        shown(self.image.id) == Some(Shown::No)
    }
}

/// A picture to show.
#[derive(Debug, PartialEq)]
pub(super) struct Next {
    pub image: Arc<RenderImage>,
    pub takes: Takes,
}

/// Why a view ended.
#[derive(Debug, PartialEq)]
pub(super) enum Lost {
    /// OBS closed, or changed its scenes: another view may be opened.
    Gone,
    /// This card can't show OBS's textures: a view through memory can.
    Textures,
}

/// One canvas's view.
pub(super) struct Feed {
    memory: Memory,
    textures: Option<Textures>,
    /// The image the copied pictures go in.
    #[cfg(target_os = "linux")]
    copied: Option<Arc<RenderImage>>,
    width: u32,
    height: u32,
    /// What it shows: the scene, at up to this size. Another needs a view of its own.
    pub scene: String,
    pub edge: u64,
    pub every: Duration,
    asked: u64,
    seen: u64,
    at: Instant,
    /// The last picture wasn't seen yet: the next is asked for when it was.
    owed: bool,
}

impl Feed {
    pub fn open(v: &Value, #[cfg(target_os = "linux")] door: Option<&Door>) -> Option<Self> {
        let shared = &v["shared"];
        let name = text(&shared["name"]);
        let own = name
            .strip_prefix("/streamerz-view-")
            .or_else(|| name.strip_prefix("Local\\streamerz-view-"))?;
        if !own.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let memory = Memory::open(name)?;
        let mut head = [0; 16];
        if !memory.read(0, &mut head) {
            return None;
        }
        let [magic, width, height, stride] =
            [0, 4, 8, 12].map(|i| u32::from_ne_bytes([head[i], head[i + 1], head[i + 2], head[i + 3]]));
        if magic != MAGIC || !(1..=4096).contains(&width) || !(1..=4096).contains(&height) || stride != width * 4 {
            return None;
        }
        #[cfg(target_os = "linux")]
        let textures = Textures::open(shared, (width, height), door);
        #[cfg(not(target_os = "linux"))]
        let textures = None;
        if shared["slots"].is_u64() && textures.is_none() {
            return None;
        }
        let mut feed = Self {
            memory,
            textures,
            #[cfg(target_os = "linux")]
            copied: None,
            width,
            height,
            scene: text(&v["sceneId"]).to_owned(),
            edge: shared["edge"].as_u64().unwrap_or_default(),
            every: Duration::from_millis(1000 / shared["fps"].as_u64().unwrap_or(30).clamp(1, 60)),
            asked: 0,
            seen: 0,
            at: Instant::now(),
            owed: false,
        };
        feed.ask();
        Some(feed)
    }

    fn ask(&mut self) {
        self.asked += 1;
        self.memory.write(WANT, self.asked);
        (self.at, self.owed) = (Instant::now(), false);
    }

    /// Asks for the next picture once the last one was seen. A window nobody sees asks for none.
    fn ask_when_free(&mut self) {
        #[cfg(target_os = "linux")]
        if let Some(image) = self.image() {
            let next = self.textures.as_ref().map_or(0, |t| (self.seen + 1) % t.slots);
            self.owed = !seen(image, next as usize);
            if self.owed {
                return;
            }
        }
        self.ask();
    }

    /// How long until it is looked at again. Nobody sees its pictures: not often.
    fn pace(&self) -> Duration {
        if self.owed && self.at.elapsed() > SILENT {
            HIDDEN
        } else {
            self.every
        }
    }

    fn seq(&self) -> Option<u64> {
        let mut seq = [0; 8];
        self.memory.read(SEQ, &mut seq).then(|| u64::from_ne_bytes(seq))
    }

    /// The view's own image, which shows picture after picture: it goes with the view, not with the next one.
    pub fn image(&self) -> Option<&Arc<RenderImage>> {
        #[cfg(target_os = "linux")]
        if self.copied.is_some() {
            return self.copied.as_ref();
        }
        self.textures.as_ref().map(|t| &t.image)
    }

    /// The newest picture, unless it is the one shown (`last`), and asks for the next.
    pub fn next(&mut self, last: Option<&RenderImage>) -> Result<Option<Next>, Lost> {
        let mut seq = self.seq().ok_or(Lost::Gone)?;
        if self.owed {
            self.ask_when_free();
            return Ok(None);
        }
        if seq == self.seen {
            return if self.at.elapsed() > SILENT {
                Err(Lost::Gone)
            } else {
                Ok(None)
            };
        }
        #[cfg(target_os = "linux")]
        if let Some(textures) = &self.textures {
            if textures.refused() {
                return Err(Lost::Textures);
            }
            let image = textures.image.clone();
            let takes = gpui_wgpu::external::turn(image.id, (seq % textures.slots) as usize).into();
            self.seen = seq;
            self.ask_when_free();
            return Ok(Some(Next { image, takes }));
        }
        #[cfg(target_os = "linux")]
        if self.copied.as_ref().is_some_and(|image| !seen(image, 0)) {
            // The last one wasn't seen yet: this one waits where it is.
            return Ok(None);
        }
        let size = self.width as usize * self.height as usize * 4;
        let mut pixels = vec![0; size];
        // Asked before copying: OBS writes the other half meanwhile, so no frame is lost. A copy that took
        // so long that OBS came back to this half is taken again.
        self.ask();
        for _ in 0..2 {
            if !self
                .memory
                .read((PIXELS + (seq % 2) as usize * size) as u64, &mut pixels)
            {
                return Err(Lost::Gone);
            }
            let now = self.seq().ok_or(Lost::Gone)?;
            if now <= seq + 1 {
                break;
            }
            seq = now;
        }
        self.seen = seq;
        #[cfg(target_os = "linux")]
        {
            use gpui_wgpu::external::{draw, offer_pixels, Drawn};
            let (width, height) = (self.width, self.height);
            let image = self.copied.get_or_insert_with(|| {
                let image = blank(width, height);
                offer_pixels(image.id, width, height);
                image
            });
            let drawn = draw(image.id, pixels);
            let known = last.is_some_and(|last| last.id == image.id);
            Ok((drawn != Drawn::Same || !known).then(|| Next {
                image: image.clone(),
                takes: drawn.into(),
            }))
        }
        #[cfg(not(target_os = "linux"))]
        {
            if last.and_then(|l| l.as_bytes(0)) == Some(&pixels[..]) {
                return Ok(None);
            }
            let image = RgbaImage::from_raw(self.width, self.height, pixels).ok_or(Lost::Gone)?;
            let image = Arc::new(RenderImage::new(vec![Frame::new(image)]));
            Ok(Some(Next {
                image,
                takes: Takes::Draw,
            }))
        }
    }
}

impl Sections {
    /// Starts showing a view the core opened. False when its memory can't be read here.
    pub(super) fn follow_feed(&mut self, cid: &str, v: &Value, cx: &mut Context<Self>) -> bool {
        #[cfg(target_os = "linux")]
        let feed = Feed::open(v, self.studio.doors.remove(cid).as_ref());
        #[cfg(not(target_os = "linux"))]
        let feed = Feed::open(v);
        let Some(feed) = feed else { return false };
        if let Some(before) = self.studio.feeds.insert(cid.to_owned(), feed) {
            self.end_feed(cid, &before, cx);
        }
        self.start_reading(cx);
        true
    }

    /// Reads the mixer's levels from here on. False when their memory can't be read here.
    pub(super) fn follow_levels(&mut self, v: &Value, cx: &mut Context<Self>) -> bool {
        self.studio.levels = Levels::open(v);
        if self.studio.levels.is_some() {
            self.start_reading(cx);
        }
        self.studio.levels.is_some()
    }

    /// One loop reads all there is, and ends with it.
    fn start_reading(&mut self, cx: &mut Context<Self>) {
        if !std::mem::replace(&mut self.studio.feeding, true) {
            cx.spawn(async move |this, cx| loop {
                let every = this.update(cx, |p, cx| p.take_feeds(cx)).ok().flatten();
                let Some(every) = every else { return };
                cx.background_executor().timer(every).await;
            })
            .detach();
        }
    }

    /// Frees a view's textures, but the one still on the stage: that goes when the next picture comes.
    fn end_feed(&self, cid: &str, feed: &Feed, cx: &mut Context<Self>) {
        let shown = self
            .studio
            .pictures
            .get(cid)
            .and_then(|p| p.read(cx).image.clone())
            .map(|i| i.id);
        let old = feed.image().into_iter().filter(|i| Some(i.id) != shown);
        let_go(old.cloned().collect(), cx);
    }

    /// Ends every view.
    pub(super) fn end_feeds(&mut self, cx: &mut Context<Self>) {
        for (cid, feed) in std::mem::take(&mut self.studio.feeds) {
            self.end_feed(&cid, &feed, cx);
        }
    }

    /// The next picture of every view on the stage. None when there is nothing left to show.
    fn take_feeds(&mut self, cx: &mut Context<Self>) -> Option<Duration> {
        let (mut lost, mut refused, mut present) = (false, false, false);
        let mut feeds = std::mem::take(&mut self.studio.feeds);
        feeds.retain(|cid, feed| {
            let shown = self.studio.pictures.get(cid).and_then(|p| p.read(cx).image.clone());
            match feed.next(shown.as_deref()) {
                Ok(Some(next)) if next.takes != Takes::Draw && shown.is_some_and(|s| s.id == next.image.id) => {
                    present |= next.takes == Takes::Present;
                }
                Ok(Some(next)) => self.show_picture(cid, next.image, feed.scene.clone(), feed.image(), cx),
                Ok(None) => {}
                Err(why) => {
                    self.end_feed(cid, feed, cx);
                    lost = true;
                    refused |= why == Lost::Textures;
                    return false;
                }
            }
            true
        });
        self.studio.feeds = feeds;
        self.studio.no_textures |= refused;
        if let Some(mut levels) = self.studio.levels.take() {
            match levels.next() {
                Some(next) => {
                    for (input, next) in next {
                        if let Some(fader) = self.studio.faders.get(input) {
                            fader.meter.update(cx, |v, _| v.0 = next);
                            self.studio.levels_moved = true;
                        }
                    }
                    self.studio.levels = Some(levels);
                }
                None => self.levels_lost(cx),
            }
        }
        if std::mem::take(&mut self.studio.levels_moved) {
            present |= self.show_levels(cx);
        }
        if present {
            present_again(cx);
        }
        if lost {
            // Drawn again: it asks for a new view.
            cx.notify();
        }
        let levels = self.studio.levels.as_ref().map(|_| TURN);
        let every = self.studio.feeds.values().map(Feed::pace).chain(levels).min();
        self.studio.feeding = every.is_some();
        every
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::{json, meter_byte, Feed, Levels, Lost, GONE, LEVELS, MAGIC, QUIET, SEQ, SILENT, TURN, WANT};
    use crate::controls::moving::Takes;
    use std::os::unix::fs::FileExt;

    #[test]
    fn a_shared_picture_is_read_once_and_a_silent_one_is_let_go() {
        let id = format!("streamerz-view-{:08x}", std::process::id());
        let path = format!("/dev/shm/{id}");
        let file = std::fs::File::create_new(&path).unwrap();
        file.set_len(64 + 2 * 2 * 2 * 4).unwrap();
        for (at, n) in [(0, MAGIC), (4, 2), (8, 2), (12, 8)] {
            file.write_all_at(&n.to_ne_bytes(), at).unwrap();
        }
        let answer = |name: &str| json!({"shared":{"name":name,"fps":20,"edge":64},"sceneId":"s1"});
        assert!(Feed::open(&answer("/../etc/passwd"), None).is_none());
        assert!(Feed::open(&answer("/streamerz-view-0"), None).is_none());
        let mut feed = Feed::open(&answer(&format!("/{id}")), None).unwrap();
        assert_eq!((feed.width, feed.every.as_millis(), feed.scene.as_str()), (2, 50, "s1"));
        assert_eq!(feed.next(None), Ok(None));
        let draw = |seq: u64, colour: u8| {
            file.write_all_at(&[colour; 16], 64 + seq % 2 * 16).unwrap();
            file.write_all_at(&seq.to_ne_bytes(), SEQ).unwrap();
        };
        draw(1, 7);
        let first = feed.next(None).unwrap().unwrap();
        assert_eq!(first.takes, Takes::Draw, "the window has to be drawn with it once");
        assert_eq!(feed.asked, 2, "the next picture was asked for");
        draw(2, 7);
        assert_eq!(
            feed.next(Some(&first.image)),
            Ok(None),
            "the same picture isn't drawn again"
        );
        draw(3, 9);
        let next = feed.next(Some(&first.image)).unwrap().unwrap();
        assert_eq!(
            next.image.id, first.image.id,
            "a new picture goes in the image on screen"
        );
        assert_eq!(feed.image().map(|i| i.id), Some(first.image.id));
        feed.at -= SILENT * 2;
        assert_eq!(feed.next(None), Err(Lost::Gone));
        assert!(
            !std::path::Path::new(&path).exists(),
            "an OBS that crashes leaves nothing behind"
        );
    }

    #[test]
    fn an_image_that_changes_is_presented_once_by_the_window_that_has_it() {
        use gpui_wgpu::external::*;
        let [ours, other] = [0, 1].map(|_| crate::controls::moving::blank(1, 1).id);
        offer_pixels(ours, 1, 1);
        offer(other, vec![]);
        assert_eq!(draw(ours, vec![1; 4]), Drawn::Waiting, "it isn't on screen yet");
        assert_eq!(turn(other, 1), Drawn::Waiting);
        painted(ours, Shown::Yes);
        painted(other, Shown::Yes);
        assert_eq!(
            frame(ours),
            Some(vec![1; 4]),
            "what came before the first frame isn't lost"
        );
        assert_eq!(draw(ours, vec![1; 4]), Drawn::Same);
        assert_eq!(
            draw(ours, vec![1; 8]),
            Drawn::Same,
            "pixels of another size are refused"
        );
        assert_eq!(draw(ours, vec![2; 4]), Drawn::Live);
        assert_eq!((turn(other, 2), turned()), (Drawn::Live, true));
        assert_eq!((frame(other), slot(other)), (None, 2));
        assert!(turned(), "another window's frame doesn't take this one's");
        assert_eq!((frame(ours), frame(ours)), (Some(vec![2; 4]), None));
        assert!(!turned());
        withdraw(ours);
        withdraw(other);
        assert_eq!(draw(ours, vec![3; 4]), Drawn::Waiting);
    }

    #[test]
    fn levels_are_read_from_memory_and_asked_for_again_when_obs_let_them_go() {
        let id = format!("streamerz-levels-{:08x}", std::process::id());
        let path = format!("/dev/shm/{id}");
        let file = std::fs::File::create_new(&path).unwrap();
        file.set_len(64 + 2 * 32).unwrap();
        file.write_all_at(&LEVELS.to_ne_bytes(), 0).unwrap();
        file.write_all_at(&2u32.to_ne_bytes(), 4).unwrap();
        let sound = |input: u64, seq: u32, db: [f32; 4]| {
            let at = 64 + input * 32;
            for (i, db) in db.iter().enumerate() {
                file.write_all_at(&db.to_ne_bytes(), at + 4 + i as u64 * 4).unwrap();
            }
            file.write_all_at(&seq.to_ne_bytes(), at).unwrap();
        };
        assert!(Levels::open(&json!({"name":"/../etc/passwd","inputs":[]})).is_none());
        let mut levels = Levels::open(&json!({"name": format!("/{id}"), "inputs":["mic","game"]})).unwrap();
        assert!(!std::path::Path::new(&path).exists());
        let mut read = || {
            levels.read -= TURN;
            levels
                .next()
                .map(|all| all.iter().map(|(i, v)| (i.to_string(), *v)).collect::<Vec<_>>())
        };
        let silent = f32::NEG_INFINITY;
        assert_eq!(read().unwrap(), [], "nothing was heard yet");
        // Both magnitudes come first, and are shown beside their peaks.
        sound(0, 1, [-30., -60., -6., silent]);
        let loud = meter_byte(-6.);
        assert_eq!(read().unwrap(), [("mic".to_owned(), [128, loud, 0, 0])]);
        assert_eq!(read().unwrap(), [], "the same sound goes on");
        sound(0, 2, [silent; 4]);
        assert_eq!(
            read().unwrap(),
            [("mic".to_owned(), [116, loud - 5, 0, 0])],
            "it falls slowly"
        );
        let mut want = [0; 8];
        file.read_exact_at(&mut want, WANT).unwrap();
        assert_eq!(u64::from_ne_bytes(want), 4, "OBS sees that they are read");
        // An input that stops sending is silent, and memory OBS let go is given up.
        sound(1, 1, [0.; 4]);
        assert_eq!(read().unwrap().len(), 2);
        levels.meters[1].at -= QUIET;
        levels.read -= TURN;
        assert!(levels.next().unwrap().contains(&("game", [243, 250, 243, 250])));
        levels.beat.1 -= GONE;
        levels.read -= TURN;
        assert!(levels.next().is_none());
        file.write_all_at(&1u64.to_ne_bytes(), SEQ).unwrap();
        levels.read -= TURN;
        assert!(levels.next().is_some());
    }
}

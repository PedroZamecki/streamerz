//! OBS's own picture of a scene, read from the memory the Streamerz module shares (docs/PROTOCOL.md of
//! streamerz-obs). Asking for a picture is one number written there, and nothing is encoded, sent or
//! decoded on the way: the page shows what OBS drew.
use super::*;
use image::{Frame, RgbaImage};

const MAGIC: u32 = 0x5756_5A53;
const PIXELS: usize = 64;
const WANT: u64 = 16;
const SEQ: u64 = 24;
/// OBS draws a picture within two frames. This long without one means its view is gone.
const SILENT: Duration = Duration::from_secs(2);

/// The memory, by the name the module gave it.
#[cfg(not(windows))]
struct Memory(std::fs::File);

#[cfg(not(windows))]
impl Memory {
    // Shared memory is a file there: read and written as one, it needs no mapping.
    fn open(name: &str) -> Option<Self> {
        let path = std::path::Path::new("/dev/shm").join(name.strip_prefix('/')?);
        std::fs::File::options()
            .read(true)
            .write(true)
            .open(path)
            .ok()
            .map(Self)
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

/// One canvas's view.
pub(super) struct Feed {
    memory: Memory,
    width: u32,
    height: u32,
    /// What it shows: the scene, at up to this size. Another needs a view of its own.
    pub scene: String,
    pub edge: u64,
    pub every: Duration,
    asked: u64,
    seen: u64,
    at: Instant,
}

impl Feed {
    pub fn open(v: &Value) -> Option<Self> {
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
        let mut feed = Self {
            memory,
            width,
            height,
            scene: text(&v["sceneId"]).to_owned(),
            edge: shared["edge"].as_u64().unwrap_or_default(),
            every: Duration::from_millis(1000 / shared["fps"].as_u64().unwrap_or(30).clamp(1, 60)),
            asked: 0,
            seen: 0,
            at: Instant::now(),
        };
        feed.ask();
        Some(feed)
    }

    fn ask(&mut self) {
        self.asked += 1;
        self.memory.write(WANT, self.asked);
    }

    fn seq(&self) -> Option<u64> {
        let mut seq = [0; 8];
        self.memory.read(SEQ, &mut seq).then(|| u64::from_ne_bytes(seq))
    }

    /// The newest picture, unless it is the one shown (`last`), and asks for the next. An error means the
    /// view is gone: OBS closed, or changed its scenes.
    pub fn next(&mut self, last: Option<&RenderImage>) -> Result<Option<Arc<RenderImage>>, ()> {
        let mut seq = self.seq().ok_or(())?;
        if seq == self.seen {
            return if self.at.elapsed() > SILENT { Err(()) } else { Ok(None) };
        }
        self.at = Instant::now();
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
                return Err(());
            }
            let now = self.seq().ok_or(())?;
            if now <= seq + 1 {
                break;
            }
            seq = now;
        }
        self.seen = seq;
        if last.and_then(|l| l.as_bytes(0)) == Some(&pixels[..]) {
            return Ok(None);
        }
        let image = RgbaImage::from_raw(self.width, self.height, pixels).ok_or(())?;
        Ok(Some(Arc::new(RenderImage::new(vec![Frame::new(image)]))))
    }
}

impl Sections {
    /// Starts showing a view the core opened. False when its memory can't be read here.
    pub(super) fn follow_feed(&mut self, cid: &str, v: &Value, cx: &mut Context<Self>) -> bool {
        let Some(feed) = Feed::open(v) else { return false };
        self.studio.feeds.insert(cid.to_owned(), feed);
        if !std::mem::replace(&mut self.studio.feeding, true) {
            cx.spawn(async move |this, cx| loop {
                let every = this.update(cx, |p, cx| p.take_feeds(cx)).ok().flatten();
                let Some(every) = every else { return };
                cx.background_executor().timer(every).await;
            })
            .detach();
        }
        true
    }

    /// The next picture of every view on the stage. None when there is nothing left to show.
    fn take_feeds(&mut self, cx: &mut Context<Self>) -> Option<Duration> {
        let mut lost = false;
        let mut feeds = std::mem::take(&mut self.studio.feeds);
        feeds.retain(|cid, feed| {
            let shown = self.studio.pictures.get(cid).and_then(|p| p.read(cx).image.clone());
            match feed.next(shown.as_deref()) {
                Ok(Some(image)) => self.show_picture(cid, image, feed.scene.clone(), cx),
                Ok(None) => {}
                Err(()) => {
                    lost = true;
                    return false;
                }
            }
            true
        });
        self.studio.feeds = feeds;
        if std::mem::take(&mut self.studio.levels_moved) {
            self.redraw_layer(true, cx);
        }
        if lost {
            // Drawn again: it asks for a new view.
            cx.notify();
        }
        let every = self.studio.feeds.values().map(|f| f.every).min();
        self.studio.feeding = every.is_some();
        every
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::{json, Feed, MAGIC, SEQ, SILENT};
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
        assert!(Feed::open(&answer("/../etc/passwd")).is_none());
        assert!(Feed::open(&answer("/streamerz-view-0")).is_none());
        let mut feed = Feed::open(&answer(&format!("/{id}"))).unwrap();
        assert_eq!((feed.width, feed.every.as_millis(), feed.scene.as_str()), (2, 50, "s1"));
        assert_eq!(feed.next(None), Ok(None));
        let draw = |seq: u64, colour: u8| {
            file.write_all_at(&[colour; 16], 64 + seq % 2 * 16).unwrap();
            file.write_all_at(&seq.to_ne_bytes(), SEQ).unwrap();
        };
        draw(1, 7);
        let first = feed.next(None).unwrap().unwrap();
        assert_eq!(first.as_bytes(0).unwrap(), [7; 16]);
        assert_eq!(feed.asked, 2, "the next picture was asked for");
        draw(2, 7);
        assert_eq!(feed.next(Some(&first)), Ok(None), "the same picture isn't drawn again");
        draw(3, 9);
        assert_eq!(feed.next(Some(&first)).unwrap().unwrap().as_bytes(0).unwrap(), [9; 16]);
        feed.at -= SILENT * 2;
        assert_eq!(feed.next(None), Err(()));
        std::fs::remove_file(path).unwrap();
    }
}

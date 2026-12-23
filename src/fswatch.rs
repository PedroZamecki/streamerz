//! What changes in a folder, from the OS itself (no polling): inotify on Linux, ReadDirectoryChangesW
//! on Windows. Used by the file watchers and file tails (`engine/watchers.rs`).
//!
//! A watch is a future: it runs until it is dropped (its task aborted), sending each change.

use std::path::{Path, PathBuf};
use tokio::sync::mpsc::UnboundedSender;

/// A change in a watched folder. `Modified` comes for each write; callers wait for it to settle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    Created(PathBuf),
    Modified(PathBuf),
    #[cfg(target_os = "linux")]
    WriteClosed(PathBuf),
    Deleted(PathBuf),
    Renamed(PathBuf, PathBuf),
    /// The folder was gone and is watched again: what happened meanwhile wasn't seen.
    Back,
}

/// Watches `dir` for as long as it is polled, also when it isn't there yet or goes away (a drive that was
/// unplugged, a network folder): looked for again, less and less often. `gone` hears why the first time.
pub async fn follow(dir: PathBuf, what: Follow, tx: UnboundedSender<Change>, mut gone: impl FnMut(&str)) {
    let mut tries = 0;
    loop {
        let started = tokio::time::Instant::now();
        let ended = match what {
            Follow::Folder { recursive } => watch(dir.clone(), recursive, tx.clone()).await,
            Follow::Tail => watch_tail(dir.clone(), tx.clone()).await,
        };
        if started.elapsed() > std::time::Duration::from_secs(5) {
            tries = 0;
        }
        if tries == 0 {
            gone(&ended.map_or_else(|error| error.to_string(), |()| "the folder went away".into()));
        }
        loop {
            tokio::time::sleep(crate::http::reconnect_delay(&mut tries, 30)).await;
            if dir.is_dir() {
                break;
            }
        }
        let _ = tx.send(Change::Back);
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Follow {
    Folder { recursive: bool },
    Tail,
}

/// Watches `dir` (and the folders in it, `recursive`), sending each change until dropped. An error:
/// the folder can't be watched (missing, no access).
pub async fn watch(dir: PathBuf, recursive: bool, tx: UnboundedSender<Change>) -> std::io::Result<()> {
    imp::watch(dir, recursive, tx).await
}

/// File tails additionally need the end of a replacement write; ordinary watchers stay unchanged.
pub async fn watch_tail(dir: PathBuf, tx: UnboundedSender<Change>) -> std::io::Result<()> {
    #[cfg(target_os = "linux")]
    return imp::watch_tail(dir, tx).await;
    #[cfg(not(target_os = "linux"))]
    watch(dir, false, tx).await
}

/// Whether `name` matches a Windows-style filter (`*.txt`, `log?.txt`; `*.*` and empty: anything),
/// without caring about case.
pub fn matches(filter: &str, name: &str) -> bool {
    let f = filter.trim();
    if f.is_empty() || f == "*" || f == "*.*" {
        return true;
    }
    let mut pattern = f.chars();
    let mut name = name.chars();
    let mut retry = None;
    loop {
        let rest = name.clone();
        match (pattern.next(), name.next()) {
            (Some('*'), _) => {
                retry = Some((pattern.clone(), rest.clone()));
                name = rest;
            }
            (Some(p), Some(n)) if p == '?' || n.eq_ignore_ascii_case(&p) => {}
            (None, None) => return true,
            _ => {
                let Some((after_star, remaining)) = &mut retry else {
                    return false;
                };
                if remaining.next().is_none() {
                    return false;
                }
                pattern = after_star.clone();
                name = remaining.clone();
            }
        }
    }
}

/// A file's name as text.
pub fn name_of(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Directory notifications may be packed at two-byte boundaries (including under Wine).
#[cfg(any(windows, test))]
fn notify_header(bytes: &[u8]) -> Option<(usize, u32, usize)> {
    let word = |at| Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?));
    let next = word(0)? as usize;
    let action = word(4)?;
    let length = word(8)? as usize;
    if !length.is_multiple_of(2) || length > bytes.len().checked_sub(12)? {
        return None;
    }
    if next != 0 && (next < 12 + length || !next.is_multiple_of(2) || next > bytes.len().checked_sub(12)?) {
        return None;
    }
    Some((next, action, length / 2))
}

#[cfg(target_os = "linux")]
mod imp {
    use super::Change;
    use std::collections::HashMap;
    use std::ffi::{CString, OsStr};
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
    use std::os::unix::ffi::OsStrExt;
    use std::path::{Path, PathBuf};
    use tokio::io::unix::AsyncFd;
    use tokio::sync::mpsc::UnboundedSender;

    const MASK: u32 = libc::IN_CREATE
        | libc::IN_MODIFY
        | libc::IN_DELETE
        | libc::IN_MOVED_FROM
        | libc::IN_MOVED_TO
        | libc::IN_DELETE_SELF
        | libc::IN_MOVE_SELF;

    struct Inotify {
        fd: AsyncFd<OwnedFd>,
        dirs: HashMap<i32, PathBuf>,
        mask: u32,
    }

    #[derive(Default)]
    struct Moves(HashMap<u32, Move>);

    struct Move {
        path: PathBuf,
        deadline: tokio::time::Instant,
        watched_dir: bool,
    }

    impl Moves {
        fn from(&mut self, cookie: u32, pending: Move) -> Option<Move> {
            self.0.insert(cookie, pending)
        }

        fn to(&mut self, cookie: u32) -> Option<Move> {
            self.0.remove(&cookie)
        }

        fn deadline(&self) -> Option<tokio::time::Instant> {
            self.0.values().map(|pending| pending.deadline).min()
        }

        fn expire(&mut self, now: tokio::time::Instant, ino: &mut Inotify, tx: &UnboundedSender<Change>) {
            self.0.retain(|_, pending| {
                if pending.deadline > now {
                    return true;
                }
                if pending.watched_dir {
                    ino.remove_tree(&pending.path);
                }
                let _ = tx.send(Change::Deleted(pending.path.clone()));
                false
            });
        }
    }

    impl Inotify {
        fn add(&mut self, dir: &Path, recursive: bool) -> std::io::Result<()> {
            let c = CString::new(dir.as_os_str().as_bytes())?;
            // SAFETY: a valid inotify fd and a NUL-terminated path.
            let wd = unsafe { libc::inotify_add_watch(self.fd.get_ref().as_raw_fd(), c.as_ptr(), self.mask) };
            if wd < 0 {
                return Err(std::io::Error::last_os_error());
            }
            self.dirs.insert(wd, dir.to_path_buf());
            if recursive {
                for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                    if e.file_type().is_ok_and(|t| t.is_dir()) {
                        let _ = self.add(&e.path(), true);
                    }
                }
            }
            Ok(())
        }

        fn remove_tree(&mut self, root: &Path) {
            let fd = self.fd.get_ref().as_raw_fd();
            self.dirs.retain(|wd, path| {
                if !path.starts_with(root) {
                    return true;
                }
                // SAFETY: the descriptor is open and the watch belongs to this inotify instance.
                unsafe { libc::inotify_rm_watch(fd, *wd) };
                false
            });
        }

        fn move_tree(&mut self, old: &Path, new: &Path) {
            for path in self.dirs.values_mut() {
                if let Ok(relative) = path.strip_prefix(old) {
                    *path = if relative.as_os_str().is_empty() {
                        new.to_path_buf()
                    } else {
                        new.join(relative)
                    };
                }
            }
        }
    }

    pub async fn watch(dir: PathBuf, recursive: bool, tx: UnboundedSender<Change>) -> std::io::Result<()> {
        watch_with_buffer(dir, recursive, tx, 16 * 1024).await
    }

    pub async fn watch_tail(dir: PathBuf, tx: UnboundedSender<Change>) -> std::io::Result<()> {
        watch_with_mask(dir, false, tx, 16 * 1024, MASK | libc::IN_CLOSE_WRITE).await
    }

    pub(super) async fn watch_with_buffer(
        dir: PathBuf,
        recursive: bool,
        tx: UnboundedSender<Change>,
        size: usize,
    ) -> std::io::Result<()> {
        watch_with_mask(dir, recursive, tx, size, MASK).await
    }

    async fn watch_with_mask(
        dir: PathBuf,
        recursive: bool,
        tx: UnboundedSender<Change>,
        size: usize,
        mask: u32,
    ) -> std::io::Result<()> {
        if !dir.is_dir() {
            return Err(std::io::Error::new(std::io::ErrorKind::NotFound, "no such folder"));
        }
        // SAFETY: inotify_init1 returns a new fd or -1.
        let raw = unsafe { libc::inotify_init1(libc::IN_NONBLOCK | libc::IN_CLOEXEC) };
        if raw < 0 {
            return Err(std::io::Error::last_os_error());
        }
        // SAFETY: raw is a fresh fd we own.
        let fd = unsafe { OwnedFd::from_raw_fd(raw) };
        let mut ino = Inotify {
            mask,
            // SAFETY: OwnedFd keeps this descriptor open and unchanged until AsyncFd drops it.
            fd: unsafe { AsyncFd::register(fd) }?,
            dirs: HashMap::new(),
        };
        ino.add(&dir, recursive)?;
        let mut buf = vec![0u8; size];
        let mut moved = Moves::default();
        loop {
            // IN_MOVED_FROM and IN_MOVED_TO may be returned by separate reads. Only a move out
            // needs a short timeout; idle watchers have no timer.
            let ready = if let Some(deadline) = moved.deadline() {
                tokio::time::timeout_at(deadline, ino.fd.readable()).await.ok()
            } else {
                Some(ino.fd.readable().await)
            };
            let Some(mut guard) = ready.transpose()? else {
                moved.expire(tokio::time::Instant::now(), &mut ino, &tx);
                continue;
            };
            // SAFETY: reading into our buffer from the inotify fd.
            let n = unsafe { libc::read(ino.fd.get_ref().as_raw_fd(), buf.as_mut_ptr().cast(), buf.len()) };
            if n < 0 {
                let e = std::io::Error::last_os_error();
                if e.kind() == std::io::ErrorKind::WouldBlock {
                    guard.clear_ready();
                    continue;
                }
                return Err(e);
            }
            let mut at = 0usize;
            let head = std::mem::size_of::<libc::inotify_event>();
            while at + head <= n as usize {
                // SAFETY: the kernel wrote whole events; read_unaligned copes with the byte buffer.
                let ev: libc::inotify_event = unsafe { std::ptr::read_unaligned(buf.as_ptr().add(at).cast()) };
                let name = &buf[at + head..at + head + ev.len as usize];
                let name = &name[..name.iter().position(|b| *b == 0).unwrap_or(name.len())];
                at += head + ev.len as usize;
                if ev.mask & libc::IN_IGNORED != 0 {
                    ino.dirs.remove(&ev.wd);
                    continue;
                }
                let Some(base) = ino.dirs.get(&ev.wd) else {
                    continue;
                };
                if ev.mask & (libc::IN_DELETE_SELF | libc::IN_MOVE_SELF) != 0 && *base == dir {
                    return Ok(());
                }
                if moved
                    .0
                    .values()
                    .any(|pending| pending.watched_dir && base.starts_with(&pending.path))
                {
                    continue;
                }
                let path = base.join(OsStr::from_bytes(name));
                let is_dir = ev.mask & libc::IN_ISDIR != 0;
                if ev.mask & libc::IN_MOVED_FROM != 0 {
                    let pending = Move {
                        path,
                        deadline: tokio::time::Instant::now() + std::time::Duration::from_millis(50),
                        watched_dir: is_dir && recursive,
                    };
                    if let Some(old) = moved.from(ev.cookie, pending) {
                        if old.watched_dir {
                            ino.remove_tree(&old.path);
                        }
                        let _ = tx.send(Change::Deleted(old.path));
                    }
                    continue;
                }
                if ev.mask & libc::IN_MOVED_TO != 0 {
                    let change = if let Some(old) = moved.to(ev.cookie) {
                        if old.watched_dir {
                            ino.move_tree(&old.path, &path);
                        }
                        Change::Renamed(old.path, path)
                    } else {
                        if is_dir && recursive {
                            let _ = ino.add(&path, true);
                        }
                        Change::Created(path)
                    };
                    let _ = tx.send(change);
                    continue;
                }
                let change = if ev.mask & libc::IN_CREATE != 0 {
                    if is_dir && recursive {
                        let _ = ino.add(&path, true);
                    }
                    Change::Created(path)
                } else if ev.mask & libc::IN_DELETE != 0 {
                    Change::Deleted(path)
                } else if ev.mask & libc::IN_CLOSE_WRITE != 0 {
                    Change::WriteClosed(path)
                } else if ev.mask & libc::IN_MODIFY != 0 {
                    Change::Modified(path)
                } else {
                    continue;
                };
                let _ = tx.send(change);
            }
        }
    }
    #[cfg(test)]
    mod tests {
        use super::*;
        #[test]
        fn interleaved_renames_keep_their_own_cookies() {
            let mut moves = Moves::default();
            let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(1);
            let pending = |path: &str| Move {
                path: path.into(),
                deadline,
                watched_dir: false,
            };
            assert!(moves.from(1, pending("a")).is_none());
            assert!(moves.from(2, pending("b")).is_none());
            assert_eq!(moves.to(2).unwrap().path, Path::new("b"));
            assert_eq!(moves.to(1).unwrap().path, Path::new("a"));
            assert!(moves.deadline().is_none());
        }
    }
}

#[cfg(windows)]
mod imp {
    use super::Change;
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use std::path::PathBuf;
    use std::sync::{Arc, Mutex};
    use tokio::sync::mpsc::UnboundedSender;
    use windows_sys::Win32::Foundation::{ERROR_IO_PENDING, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, ReadDirectoryChangesW, FILE_ACTION_ADDED, FILE_ACTION_MODIFIED, FILE_ACTION_REMOVED,
        FILE_ACTION_RENAMED_NEW_NAME, FILE_ACTION_RENAMED_OLD_NAME, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OVERLAPPED,
        FILE_LIST_DIRECTORY, FILE_NOTIFY_CHANGE_DIR_NAME, FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE,
        FILE_NOTIFY_CHANGE_SIZE, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };
    use windows_sys::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};

    struct Watch {
        handle: OwnedHandle,
        stopped: Mutex<bool>,
    }

    /// Serialize cancellation with submitting the next read.
    struct Stop(Arc<Watch>);

    impl Drop for Stop {
        fn drop(&mut self) {
            let mut stopped = self.0.stopped.lock().unwrap();
            *stopped = true;
            // SAFETY: both the watcher and worker own the handle until their work is done.
            unsafe { CancelIoEx(self.0.handle.as_raw_handle(), std::ptr::null()) };
        }
    }

    pub async fn watch(dir: PathBuf, recursive: bool, tx: UnboundedSender<Change>) -> std::io::Result<()> {
        let (_stop, read) = start(dir, recursive, tx)?;
        read.await.unwrap_or(Ok(()))
    }

    fn start(
        dir: PathBuf,
        recursive: bool,
        tx: UnboundedSender<Change>,
    ) -> std::io::Result<(Stop, tokio::task::JoinHandle<std::io::Result<()>>)> {
        let wide: Vec<u16> = dir.as_os_str().encode_wide().chain(Some(0)).collect();
        // SAFETY: a NUL-terminated path.
        let h = unsafe {
            CreateFileW(
                wide.as_ptr(),
                FILE_LIST_DIRECTORY,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                std::ptr::null(),
                OPEN_EXISTING,
                FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OVERLAPPED,
                std::ptr::null_mut(),
            )
        };
        if h == INVALID_HANDLE_VALUE {
            return Err(std::io::Error::last_os_error());
        }
        // SAFETY: ownership of a valid handle returned by CreateFileW.
        let handle = unsafe { OwnedHandle::from_raw_handle(h) };
        let watch = Arc::new(Watch {
            handle,
            stopped: Mutex::new(false),
        });
        let stop = Stop(watch.clone());
        let read = tokio::task::spawn_blocking(move || {
            let h = watch.handle.as_raw_handle();
            let mut buf = vec![0u32; 16 * 1024];
            let mut old: Option<PathBuf> = None;
            let filter = FILE_NOTIFY_CHANGE_FILE_NAME
                | FILE_NOTIFY_CHANGE_DIR_NAME
                | FILE_NOTIFY_CHANGE_LAST_WRITE
                | FILE_NOTIFY_CHANGE_SIZE;
            'read: loop {
                // There is only one outstanding operation, so the directory handle signals completion.
                let mut operation = OVERLAPPED::default();
                {
                    let stopped = watch.stopped.lock().unwrap();
                    if *stopped {
                        break Ok(());
                    }
                    // SAFETY: the handle is overlapped. The buffer and operation stay valid
                    // until GetOverlappedResult reports completion.
                    let ok = unsafe {
                        ReadDirectoryChangesW(
                            h,
                            buf.as_mut_ptr().cast(),
                            (buf.len() * 4) as u32,
                            recursive as i32,
                            filter,
                            std::ptr::null_mut(),
                            &raw mut operation,
                            None,
                        )
                    };
                    if ok == 0 {
                        let error = std::io::Error::last_os_error();
                        if error.raw_os_error() != Some(ERROR_IO_PENDING as i32) {
                            break Err(error);
                        }
                    }
                }
                let mut got = 0u32;
                // SAFETY: the operation and its buffer are live, even while cancellation completes.
                let ok = unsafe { GetOverlappedResult(h, &raw mut operation, &mut got, 1) };
                if ok == 0 {
                    let error = std::io::Error::last_os_error();
                    break if *watch.stopped.lock().unwrap() {
                        Ok(())
                    } else {
                        Err(error)
                    };
                }
                let bytes = buf.as_ptr().cast::<u8>();
                let mut at = 0usize;
                // 0 bytes: more changed than the buffer holds (they are lost).
                if got > 0 {
                    loop {
                        if got as usize > buf.len() * 4 || at >= got as usize {
                            break;
                        }
                        // SAFETY: the initialized buffer holds `got` bytes; `at` is in bounds.
                        let remaining = unsafe { std::slice::from_raw_parts(bytes.add(at), got as usize - at) };
                        let Some((next, action, len)) = super::notify_header(remaining) else {
                            break;
                        };
                        // SAFETY: header validation bounds the UTF-16 name and keeps offsets even.
                        // The u32 buffer is aligned; no reference to a misaligned u32 record is made.
                        let name = unsafe { std::slice::from_raw_parts(bytes.add(at + 12).cast::<u16>(), len) };
                        let path = dir.join(std::ffi::OsString::from_wide(name));
                        let change = match action {
                            FILE_ACTION_ADDED => Some(Change::Created(path)),
                            FILE_ACTION_REMOVED => Some(Change::Deleted(path)),
                            FILE_ACTION_MODIFIED => Some(Change::Modified(path)),
                            FILE_ACTION_RENAMED_OLD_NAME => {
                                old = Some(path);
                                None
                            }
                            FILE_ACTION_RENAMED_NEW_NAME => Some(
                                old.take()
                                    .map_or(Change::Created(path.clone()), |o| Change::Renamed(o, path)),
                            ),
                            _ => None,
                        };
                        if let Some(c) = change {
                            if tx.send(c).is_err() {
                                break 'read Ok(());
                            }
                        }
                        if next == 0 {
                            break;
                        }
                        at += next;
                    }
                }
            }
        });
        Ok((stop, read))
    }

    #[cfg(test)]
    #[test]
    fn dropping_a_watch_before_its_first_read_stops_the_worker() {
        use std::time::Duration;
        let dir = std::env::temp_dir().join(format!("streamerz-watch-{}", crate::engine::uuid()));
        std::fs::create_dir(&dir).unwrap();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .max_blocking_threads(1)
            .build()
            .unwrap();
        let (release_worker, wait) = std::sync::mpsc::channel();
        let blocker = runtime.spawn_blocking(move || wait.recv().unwrap());
        let result = runtime.block_on(async {
            let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
            let (stop, worker) = start(dir.clone(), false, tx).unwrap();
            drop(stop);
            release_worker.send(()).unwrap();
            blocker.await.unwrap();
            tokio::time::timeout(Duration::from_secs(3), worker).await
        });
        let cleanup = std::fs::remove_dir(&dir);
        runtime.shutdown_timeout(Duration::from_secs(1));
        result
            .expect("file watcher kept reading after cancellation")
            .unwrap()
            .unwrap();
        cleanup.unwrap();
    }
}

#[cfg(not(any(target_os = "linux", windows)))]
mod imp {
    pub async fn watch(
        _: std::path::PathBuf,
        _: bool,
        _: tokio::sync::mpsc::UnboundedSender<super::Change>,
    ) -> std::io::Result<()> {
        Err(std::io::Error::new(std::io::ErrorKind::Unsupported, "file watching"))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn packed_windows_notifications_do_not_require_u32_alignment() {
        let record = |next: u32, name: u16| {
            [
                next.to_le_bytes().as_slice(),
                &1u32.to_le_bytes(),
                &2u32.to_le_bytes(),
                &name.to_le_bytes(),
            ]
            .concat()
        };
        let data = [record(14, 65), record(0, 66)].concat();
        assert_eq!(super::notify_header(&data), Some((14, 1, 1)));
        assert_eq!(super::notify_header(&data[14..]), Some((0, 1, 1)));
        assert!(super::notify_header(&data[..13]).is_none());
        assert!(super::notify_header(&record(3, 65)).is_none());
        assert!(super::notify_header(&record(u32::MAX, 65)).is_none());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn rename_pairs_events_from_separate_reads() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            let d = std::env::temp_dir().join(format!("streamerz-watch-split-{}", crate::engine::uuid()));
            std::fs::create_dir(&d).unwrap();
            std::fs::write(d.join("a"), b"test").unwrap();
            let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
            // An inotify event for either single-character name occupies 32 bytes.
            let task = tokio::spawn(super::imp::watch_with_buffer(d.clone(), false, tx, 32));
            tokio::task::yield_now().await;
            std::fs::rename(d.join("a"), d.join("b")).unwrap();
            let change = tokio::time::timeout(std::time::Duration::from_secs(2), rx.recv())
                .await
                .unwrap();
            assert_eq!(change, Some(super::Change::Renamed(d.join("a"), d.join("b"))));
            let outside = d.with_extension("outside");
            std::fs::rename(d.join("b"), &outside).unwrap();
            let change = tokio::time::timeout(std::time::Duration::from_secs(2), rx.recv())
                .await
                .unwrap();
            assert_eq!(change, Some(super::Change::Deleted(d.join("b"))));
            task.abort();
            let _ = std::fs::remove_file(outside);
            let _ = std::fs::remove_dir_all(d);
        });
    }
    #[cfg(target_os = "linux")]
    #[test]
    fn recursive_watch_tracks_renamed_subfolders_and_forgets_moved_out_ones() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            let root = std::env::temp_dir().join(format!("streamerz-watch-move-{}", crate::engine::uuid()));
            let dir = root.join("inside");
            std::fs::create_dir_all(dir.join("old/sub")).unwrap();
            let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
            let task = tokio::spawn(watch(dir.clone(), true, tx));
            tokio::task::yield_now().await;
            async fn next(rx: &mut tokio::sync::mpsc::UnboundedReceiver<Change>) -> Change {
                tokio::time::timeout(std::time::Duration::from_secs(2), rx.recv())
                    .await
                    .unwrap()
                    .unwrap()
            }
            let old = dir.join("old");
            let renamed = dir.join("renamed");
            std::fs::rename(&old, &renamed).unwrap();
            assert_eq!(next(&mut rx).await, Change::Renamed(old, renamed.clone()));
            let file = renamed.join("sub/file");
            std::fs::write(&file, []).unwrap();
            assert_eq!(next(&mut rx).await, Change::Created(file));
            let outside = root.join("outside");
            std::fs::rename(&renamed, &outside).unwrap();
            assert_eq!(next(&mut rx).await, Change::Deleted(renamed));
            std::fs::write(outside.join("sub/ignored"), []).unwrap();
            let barrier = dir.join("barrier");
            std::fs::write(&barrier, []).unwrap();
            assert_eq!(next(&mut rx).await, Change::Created(barrier));
            task.abort();
            std::fs::remove_dir_all(root).unwrap();
        });
    }

    use super::*;

    #[test]
    fn filters_match_like_windows() {
        assert!(matches("*.*", "README"));
        assert!(matches("", "a.txt"));
        assert!(matches("*.TXT", "notes.txt"));
        assert!(matches("log?.txt", "log1.txt"));
        assert!(!matches("log?.txt", "log10.txt"));
        assert!(!matches("*.json", "a.txt"));
    }

    #[test]
    fn filters_handle_many_wildcards_and_unicode() {
        let pattern = format!("{}z", "*a".repeat(32));
        let name = "a".repeat(128);
        assert!(!matches(&pattern, &name));
        assert!(matches(&pattern, &format!("{name}z")));
        assert!(matches("*?*.TXT", "á.txt"));
        assert!(!matches("*?*.TXT", ".txt"));
    }

    /// Created, written, renamed and deleted, in a folder, one inside it and one made while watching.
    #[test]
    fn a_folder_reports_its_changes() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            let d = std::env::temp_dir().join(format!("streamerz-watch-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&d);
            std::fs::create_dir_all(d.join("sub")).unwrap();
            let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
            let w = tokio::spawn(watch(d.clone(), true, tx));
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            std::fs::write(d.join("a.txt"), "hi").unwrap();
            std::fs::rename(d.join("a.txt"), d.join("b.txt")).unwrap();
            std::fs::remove_file(d.join("b.txt")).unwrap();
            std::fs::write(d.join("sub").join("deep.txt"), "x").unwrap();
            // A folder made while watching is watched too.
            std::fs::create_dir(d.join("new")).unwrap();
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            std::fs::write(d.join("new").join("late.txt"), "x").unwrap();
            let mut got = Vec::new();
            while let Ok(Some(c)) = tokio::time::timeout(std::time::Duration::from_millis(300), rx.recv()).await {
                got.push(c);
            }
            w.abort();
            let want = [
                Change::Created(d.join("a.txt")),
                Change::Modified(d.join("a.txt")),
                Change::Renamed(d.join("a.txt"), d.join("b.txt")),
                Change::Deleted(d.join("b.txt")),
                Change::Created(d.join("sub").join("deep.txt")),
                Change::Created(d.join("new").join("late.txt")),
            ];
            for x in want {
                // Wine watches only the folders made while watching, not those already there.
                #[cfg(windows)]
                if crate::under_wine() && x == Change::Created(d.join("sub").join("deep.txt")) {
                    continue;
                }
                assert!(got.contains(&x), "{x:?} missing from {got:?}");
            }
            let _ = std::fs::remove_dir_all(&d);
        });
    }
}

#[cfg(test)]
mod follow_tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn a_folder_that_goes_away_is_watched_again_once_it_is_back() {
        let dir = std::env::temp_dir().join(format!("streamerz-follow-{}", crate::engine::uuid()));
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
            let told = std::cell::Cell::new(0);
            // Not there yet at start, as a drive that isn't plugged in.
            let what = Follow::Folder { recursive: false };
            let watch = follow(dir.clone(), what, tx, |_| told.set(told.get() + 1));
            let come_and_go = async {
                for _ in 0..2 {
                    tokio::time::sleep(Duration::from_millis(100)).await;
                    std::fs::create_dir_all(&dir).unwrap();
                    while rx.recv().await != Some(Change::Back) {}
                    // The watch starts right after it says so.
                    tokio::time::sleep(Duration::from_millis(100)).await;
                    std::fs::write(dir.join("new.txt"), "x").unwrap();
                    while rx.recv().await != Some(Change::Created(dir.join("new.txt"))) {}
                    std::fs::remove_dir_all(&dir).unwrap();
                }
            };
            tokio::select! {
                () = watch => unreachable!(),
                done = tokio::time::timeout(Duration::from_secs(30), come_and_go) => done.unwrap(),
            }
            assert_eq!(told.get(), 1, "said once, not at every try");
        });
    }
}

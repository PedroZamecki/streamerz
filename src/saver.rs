//! Writes the latest version of something to disk without making anyone wait, and doesn't give up when
//! the disk says no (full, read-only for a moment, a network folder that is gone): it tries again, a
//! little later each time, until it is written, something newer takes its place or the app quits.

use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

/// The first wait after a write that failed, and the longest.
const AGAIN: Duration = Duration::from_secs(5);
const LONGEST: Duration = Duration::from_secs(60);

struct State<T> {
    pending: Option<T>,
    /// A thread is writing, or waiting to try again.
    busy: bool,
    /// The app quits: one last try each, no more waiting.
    closing: bool,
}

pub struct Saver<T: Send + 'static> {
    state: Mutex<State<T>>,
    changed: Condvar,
    write: fn(&mut T) -> std::io::Result<()>,
    again: Duration,
}

impl<T: Send + 'static> Saver<T> {
    pub const fn new(write: fn(&mut T) -> std::io::Result<()>) -> Self {
        Saver {
            state: Mutex::new(State {
                pending: None,
                busy: false,
                closing: false,
            }),
            changed: Condvar::new(),
            write,
            again: AGAIN,
        }
    }

    fn lock(&self) -> MutexGuard<'_, State<T>> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Writes `value` soon. One not written yet is replaced, so a burst of changes is one write. The
    /// thread exists only while there is something to write.
    pub fn put(&'static self, value: T) {
        let mut state = self.lock();
        state.pending = Some(value);
        if std::mem::replace(&mut state.busy, true) {
            // It may be waiting to try an older one again.
            self.changed.notify_all();
            return;
        }
        drop(state);
        let thread = std::thread::Builder::new().name("save".into()).stack_size(512 * 1024);
        if thread.spawn(|| self.drain()).is_err() {
            self.drain();
        }
    }

    fn drain(&self) {
        let mut wait = self.again;
        loop {
            let mut state = self.lock();
            let Some(mut value) = state.pending.take() else {
                state.busy = false;
                self.changed.notify_all();
                return;
            };
            let last = state.closing;
            drop(state);
            if (self.write)(&mut value).is_ok() {
                wait = self.again;
                continue;
            }
            let mut state = self.lock();
            if state.pending.is_some() || last {
                continue;
            }
            if !state.closing {
                let quiet = |state: &mut State<T>| state.pending.is_none() && !state.closing;
                state = self
                    .changed
                    .wait_timeout_while(state, wait, quiet)
                    .unwrap_or_else(PoisonError::into_inner)
                    .0;
                wait = (wait * 2).min(LONGEST);
            }
            if state.pending.is_none() {
                state.pending = Some(value);
            }
        }
    }

    /// Waits until nothing is being written, `most` at the longest. What can't be written gets one last try.
    pub fn finish(&self, most: Duration) {
        // A crash may have come from the very thread that holds it.
        let mut state = match self.state.try_lock() {
            Ok(state) => state,
            Err(std::sync::TryLockError::Poisoned(poisoned)) => poisoned.into_inner(),
            Err(std::sync::TryLockError::WouldBlock) => {
                std::thread::sleep(Duration::from_millis(50));
                match self.state.try_lock() {
                    Ok(state) => state,
                    Err(_) => return,
                }
            }
        };
        state.closing = true;
        self.changed.notify_all();
        let (mut state, _) = self
            .changed
            .wait_timeout_while(state, most, |state| state.busy)
            .unwrap_or_else(PoisonError::into_inner);
        state.closing = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    #[test]
    fn a_write_that_fails_is_tried_until_it_works() {
        static TRIES: AtomicU32 = AtomicU32::new(0);
        static WRITTEN: AtomicU32 = AtomicU32::new(0);
        static SAVER: Saver<u32> = Saver {
            again: Duration::from_millis(5),
            ..Saver::new(|value| {
                // The disk is full three times.
                if TRIES.fetch_add(1, Ordering::SeqCst) < 3 {
                    return Err(std::io::ErrorKind::StorageFull.into());
                }
                WRITTEN.store(*value, Ordering::SeqCst);
                Ok(())
            })
        };
        SAVER.put(7);
        for _ in 0..400 {
            if WRITTEN.load(Ordering::SeqCst) == 7 {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(WRITTEN.load(Ordering::SeqCst), 7);
        assert_eq!(TRIES.load(Ordering::SeqCst), 4);
        SAVER.finish(Duration::from_secs(5));
    }

    #[test]
    fn quitting_tries_the_latest_once_more_and_never_hangs() {
        static LAST: AtomicU32 = AtomicU32::new(0);
        // It never works, and would wait a long time between tries.
        static SAVER: Saver<u32> = Saver::new(|value| {
            LAST.store(*value, Ordering::SeqCst);
            Err(std::io::ErrorKind::ReadOnlyFilesystem.into())
        });
        let started = std::time::Instant::now();
        SAVER.put(1);
        SAVER.put(2);
        SAVER.finish(Duration::from_secs(5));
        assert_eq!(LAST.load(Ordering::SeqCst), 2);
        assert!(started.elapsed() < Duration::from_secs(3));
        assert!(!SAVER.lock().busy);
    }
}

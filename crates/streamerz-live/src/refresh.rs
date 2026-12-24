//! Stops a platform's refreshes while no window has anything to draw. GPUI wakes them when it has work.
use parking_lot::{Condvar, Mutex};
use std::time::Duration;

/// Refreshes with nothing drawn before they stop (about 0.1 s at 60 Hz).
pub const IDLE: u32 = 6;

#[derive(Default)]
pub struct Refresh {
    /// Refreshes since something was drawn.
    idle: Mutex<u32>,
    woken: Condvar,
}

impl Refresh {
    /// A window has something to draw, or just drew.
    pub fn wake(&self) {
        if std::mem::take(&mut *self.idle.lock()) >= IDLE {
            self.woken.notify_all();
        }
    }

    /// Before each refresh. When the last few drew nothing it waits for work, `most` this long. False when none came.
    pub fn rest(&self, most: Duration) -> bool {
        let mut idle = self.idle.lock();
        if *idle < IDLE {
            *idle += 1;
            return true;
        }
        self.woken.wait_while_for(&mut idle, |idle| *idle >= IDLE, most);
        *idle < IDLE
    }
}

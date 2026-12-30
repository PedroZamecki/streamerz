//! Which shortcut a key event is, on Windows. A shortcut is asked of Windows first (`RegisterHotKey`: it keeps the
//! key from the program in front, and works over programs run as administrator), but Windows alone misses many:
//! - a combination another program asked for first goes only to that program. Its press is hidden from everyone
//!   else, and only the release is seen;
//! - F12 can't be asked for, and on some computers Windows keeps Print Screen to itself;
//! - the keypad's keys are others (Home for 7) with Num Lock off or Shift held, and its Enter is the main one;
//! - a game can turn shortcuts off while it is in front.
//!
//! So the keyboards' own events (raw input) are watched too, and each press counts once.
#![cfg_attr(not(windows), allow(dead_code))]

use super::{by_code, norm, ALT, CTRL, META, SHIFT};
use std::time::{Duration, Instant};

/// A held key repeats within this time: a later press is a new one, whose release before wasn't seen.
const REPEAT: Duration = Duration::from_millis(1500);
/// Letting go of a combination takes a moment, and the modifiers may go first.
const LETTING_GO: Duration = Duration::from_millis(500);
/// Windows' own word for a press that was already seen comes at once.
const SAME: Duration = Duration::from_millis(250);

const ENTER: u16 = 0x0d;
const KEYPAD_ENTER: i64 = 125;

/// A key event as a keyboard sent it.
#[derive(Clone, Copy, Debug)]
pub struct Event {
    pub vk: u16,
    /// The key's place on the keyboard.
    pub scan: u16,
    pub extended: bool,
    pub up: bool,
}

/// A key wherever Num Lock stands: its virtual key, and whether it is the keypad's Enter.
type Key = (u16, bool);

fn key(event: &Event) -> Key {
    // The keypad's places. The arrows and the keys above them have the same ones, but are extended.
    const PAD: [u16; 13] = [
        0x67, 0x68, 0x69, 0x6d, 0x64, 0x65, 0x66, 0x6b, 0x61, 0x62, 0x63, 0x60, 0x6e,
    ];
    match (event.vk, event.scan, event.extended) {
        (_, 0x47..=0x53, false) => (PAD[usize::from(event.scan - 0x47)], false),
        (ENTER, _, extended) => (ENTER, extended),
        // Ctrl+Pause is a key of its own.
        (0x03, ..) => (0x13, false),
        (vk, ..) => (vk, false),
    }
}

/// The modifier a key is.
fn modifier(vk: u16) -> i64 {
    match vk {
        0x10 | 0xa0 | 0xa1 => SHIFT,
        0x11 | 0xa2 | 0xa3 => CTRL,
        0x12 | 0xa4 | 0xa5 => ALT,
        0x5b | 0x5c => META,
        _ => 0,
    }
}

pub struct Presses {
    wanted: Vec<(Key, i64)>,
    /// Keys held whose press was seen, and when last.
    down: Vec<(Key, Instant)>,
    /// Keys whose press came from Windows: only their release is still to be seen.
    told: Vec<u16>,
    /// The last press seen on a keyboard.
    seen: Option<(usize, Instant)>,
    /// Shift as it is held: Windows lifts it for the keypad.
    shift: bool,
    /// The modifiers before they were let go of, and when the last one was.
    held: (i64, Option<Instant>),
}

impl Presses {
    pub fn new(combos: &[(i64, i64)]) -> Self {
        let key = |code| match (code, by_code(code)) {
            (KEYPAD_ENTER, _) => (ENTER, true),
            (_, known) => (known.map_or(0, |key| key.vk), false),
        };
        Self {
            wanted: combos.iter().map(|(code, mask)| (key(*code), norm(*mask))).collect(),
            down: Vec::new(),
            told: Vec::new(),
            seen: None,
            shift: false,
            held: (0, None),
        }
    }

    /// The virtual key to ask Windows for. None for one only the keyboard tells apart: the keypad's Enter would
    /// take the main one from every program.
    pub fn to_ask(&self, at: usize) -> Option<u16> {
        let ((vk, pad), mask) = self.wanted[at];
        let shared = vk == ENTER && (pad || self.wanted.contains(&((ENTER, true), mask)));
        (vk != 0 && !shared).then_some(vk)
    }

    fn find(&self, key: Key, mask: i64) -> Option<usize> {
        self.wanted.iter().position(|wanted| *wanted == (key, mask))
    }

    /// A key event, with the modifiers held as Windows says: the shortcut it is.
    pub fn event(&mut self, event: Event, mask: i64, now: Instant) -> Option<usize> {
        let bit = modifier(event.vk);
        if bit != 0 {
            // Those Windows makes up around the keypad's keys have no place of their own, or an extended one.
            let made_up = bit == SHIFT && (event.extended || !matches!(event.scan, 0 | 0x2a | 0x36));
            if made_up {
                return None;
            }
            if bit == SHIFT {
                self.shift = !event.up;
            }
            if event.up {
                let going = self.held.1.is_some_and(|at| now.duration_since(at) < LETTING_GO);
                let before = if going { self.held.0 } else { mask | bit };
                self.held = (before, Some(now));
            } else {
                self.held.1 = None;
            }
            return None;
        }
        let key = key(&event);
        let on_pad = (0x60..=0x6f).contains(&key.0);
        let mask = if on_pad && self.shift { mask | SHIFT } else { mask };
        let was = self.down.iter().position(|(held, _)| *held == key);
        if !event.up {
            self.told.retain(|vk| *vk != event.vk);
            if let Some(at) = was {
                let last = std::mem::replace(&mut self.down[at].1, now);
                if now.duration_since(last) < REPEAT {
                    return None;
                }
            } else {
                self.down.push((key, now));
            }
            let found = self.find(key, mask)?;
            self.seen = Some((found, now));
            return Some(found);
        }
        if let Some(at) = was {
            self.down.swap_remove(at);
            return None;
        }
        if let Some(at) = self.told.iter().position(|vk| *vk == event.vk) {
            self.told.swap_remove(at);
            return None;
        }
        // Only the release came: another program has the combination and got the press.
        let going = self.held.1.is_some_and(|at| now.duration_since(at) < LETTING_GO);
        self.find(key, if going { self.held.0 } else { mask })
    }

    /// Windows says shortcut `at` was pressed: whether that is news.
    pub fn told(&mut self, at: usize, now: Instant) -> bool {
        if self
            .seen
            .is_some_and(|(seen, when)| seen == at && now.duration_since(when) < SAME)
        {
            return false;
        }
        if let Some(((vk, _), _)) = self.wanted.get(at) {
            if !self.told.contains(vk) {
                self.told.push(*vk);
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Codes of a form's keys: F9, F12, Num 7, Home, Enter, Num Enter, Pause, Print Screen.
    const F9: i64 = 120;
    const F12: i64 = 123;
    const NUM7: i64 = 103;
    const HOME: i64 = 36;
    const MAIN_ENTER: i64 = 10;
    const PAUSE: i64 = 19;

    struct Board(Presses, i64, Instant);

    impl Board {
        fn new(combos: &[(i64, i64)]) -> Self {
            Self(Presses::new(combos), 0, Instant::now())
        }
        fn after(&mut self, ms: u64) {
            self.2 += Duration::from_millis(ms);
        }
        /// The events as a real Windows gave them: virtual key, place, flags (1 up, 2 extended).
        fn raw(&mut self, vk: u16, scan: u16, flags: u8) -> Option<usize> {
            let up = flags & 1 != 0;
            match (modifier(vk), up) {
                (0, _) => {}
                (bit, true) => self.1 &= !bit,
                (bit, false) => self.1 |= bit,
            }
            self.after(10);
            let extended = flags & 2 != 0;
            self.0.event(Event { vk, scan, extended, up }, self.1, self.2)
        }
        fn told(&mut self, at: usize) -> bool {
            self.after(1);
            self.0.told(at, self.2)
        }
    }

    #[test]
    fn one_another_program_took_is_caught_when_let_go() {
        let mut keys = Board::new(&[(F9, 0), (F9, CTRL | ALT)]);
        let press = |keys: &mut Board| {
            assert_eq!(keys.raw(0x11, 0x1d, 0), None);
            assert_eq!(keys.raw(0x12, 0x38, 0), None);
        };
        press(&mut keys);
        assert_eq!(keys.raw(0x78, 0x43, 1), Some(1));
        assert_eq!(keys.raw(0x12, 0x38, 1), None);
        assert_eq!(keys.raw(0x11, 0x1d, 1), None);
        // The modifiers let go of first: still that one, never F9 alone.
        keys.after(5000);
        press(&mut keys);
        assert_eq!(keys.raw(0x12, 0x38, 1), None);
        assert_eq!(keys.raw(0x11, 0x1d, 1), None);
        assert_eq!(keys.raw(0x78, 0x43, 1), Some(1));
        // F9 alone, which another took too, a while later.
        keys.after(5000);
        assert_eq!(keys.raw(0x78, 0x43, 1), Some(0));
    }

    #[test]
    fn a_press_windows_tells_counts_once() {
        let mut keys = Board::new(&[(F9, 0), (F12, 0)]);
        for _ in 0..3 {
            assert!(keys.told(0));
            assert_eq!(keys.raw(0x78, 0x43, 1), None);
            keys.after(400);
        }
        // In a program run as administrator the release isn't seen.
        assert!(keys.told(0));
        assert!(keys.told(0));
        // Two held at once.
        assert!(keys.told(1));
        assert_eq!(keys.raw(0x78, 0x43, 1), None);
        assert_eq!(keys.raw(0x7b, 0x58, 1), None);
        // Both ways at once, with a game in front or another program's hook.
        assert_eq!(keys.raw(0x78, 0x43, 0), Some(0));
        assert!(!keys.told(0));
        assert_eq!(keys.raw(0x78, 0x43, 1), None);
    }

    #[test]
    fn a_held_key_is_one_press() {
        let mut keys = Board::new(&[(F12, 0)]);
        assert_eq!(keys.raw(0x7b, 0x58, 0), Some(0));
        keys.after(500);
        for _ in 0..20 {
            assert_eq!(keys.raw(0x7b, 0x58, 0), None);
        }
        assert_eq!(keys.raw(0x7b, 0x58, 1), None);
        assert_eq!(keys.raw(0x7b, 0x58, 0), Some(0));
        // Its release went to a program that hides the keys: the next press still counts.
        keys.after(3000);
        assert_eq!(keys.raw(0x7b, 0x58, 0), Some(0));
        // Another modifier is another combination.
        assert_eq!(keys.raw(0x7b, 0x58, 1), None);
        assert_eq!(keys.raw(0x11, 0x1d, 0), None);
        assert_eq!(keys.raw(0x7b, 0x58, 0), None);
    }

    #[test]
    fn the_keypad_works_wherever_num_lock_stands() {
        let mut keys = Board::new(&[(NUM7, 0), (NUM7, SHIFT), (HOME, 0)]);
        // On, off, and the real Home.
        assert_eq!((keys.raw(0x67, 0x47, 0), keys.raw(0x67, 0x47, 1)), (Some(0), None));
        assert_eq!((keys.raw(0x24, 0x47, 0), keys.raw(0x24, 0x47, 1)), (Some(0), None));
        assert_eq!((keys.raw(0x24, 0x47, 2), keys.raw(0x24, 0x47, 3)), (Some(2), None));
        // With Shift, on: Windows lifts Shift around the key.
        assert_eq!(keys.raw(0x10, 0x2a, 0), None);
        keys.1 = 0;
        assert_eq!(keys.raw(0x10, 0x47, 1), None);
        assert_eq!(keys.raw(0x24, 0x47, 0), Some(1));
        assert_eq!(keys.raw(0x24, 0x47, 1), None);
        assert_eq!(keys.raw(0x10, 0x47, 0), None);
        assert_eq!(keys.raw(0x10, 0x2a, 1), None);
        // Windows told of Home for the keypad's 7: that press is spent.
        assert!(keys.told(2));
        assert_eq!(keys.raw(0x24, 0x47, 1), None);
    }

    #[test]
    fn the_two_enters_are_two_keys() {
        let mut keys = Board::new(&[(MAIN_ENTER, CTRL), (KEYPAD_ENTER, CTRL), (MAIN_ENTER, ALT), (F9, 0)]);
        assert_eq!(keys.raw(0x11, 0x1d, 0), None);
        assert_eq!((keys.raw(0x0d, 0x1c, 0), keys.raw(0x0d, 0x1c, 1)), (Some(0), None));
        assert_eq!((keys.raw(0x0d, 0x1c, 2), keys.raw(0x0d, 0x1c, 3)), (Some(1), None));
        // Windows can't tell them apart, so it isn't asked for either.
        let asked: Vec<_> = (0..4).map(|at| keys.0.to_ask(at)).collect();
        assert_eq!(asked, [None, None, Some(0x0d), Some(0x78)]);
    }

    #[test]
    fn ctrl_and_pause_is_still_pause() {
        let mut keys = Board::new(&[(PAUSE, CTRL)]);
        assert_eq!(keys.raw(0x11, 0x1d, 0), None);
        assert_eq!(keys.raw(0x03, 0x46, 2), Some(0));
    }
}

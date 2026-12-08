//! One TikTok live, read more than one way at once: Streamerz's own connection, the browser
//! extension's (in the user's browser, a different network path and TikTok's own signing), and, when
//! turned on, a hidden Chromium's (a real browser's connection, opened on a bare tiktok.com page, so
//! TikTok's live page never decides to hide the chat from it).
//!
//! Every connection to a room gets the same message with the same ID, so each message fires once,
//! from whichever way got it first, and the IDs say which way got what. A way that keeps missing
//! messages every other way got is broken, even when its socket looks alive: it is reconnected.

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::{mpsc, OwnedSemaphorePermit, Semaphore};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Feed {
    /// Streamerz's own WebSocket.
    Native = 0,
    /// The browser extension's TikTok frame, relaying its WebSocket.
    Extension = 1,
    /// A hidden Chromium Streamerz starts, relaying its WebSocket.
    Browser = 2,
}

pub const ALL: [Feed; 3] = [Feed::Native, Feed::Extension, Feed::Browser];

impl Feed {
    pub fn bit(self) -> u8 {
        1 << self as u8
    }
    pub fn id(self) -> &'static str {
        match self {
            Feed::Native => "native",
            Feed::Extension => "extension",
            Feed::Browser => "browser",
        }
    }
    /// How the log names it.
    pub fn name(self) -> &'static str {
        match self {
            Feed::Native => "the direct connection",
            Feed::Extension => "the browser extension",
            Feed::Browser => "the hidden browser",
        }
    }
}

/// What a way says to the live's reader.
pub enum Event {
    Up,
    Frame(Vec<u8>, OwnedSemaphorePermit, OwnedSemaphorePermit),
    Down(String),
}

const FRAMES_PER_FEED: usize = 20;
const BYTES_PER_FEED: usize = 5 << 20;

pub struct Update {
    pub feed: Feed,
    pub generation: u64,
    pub event: Event,
}

pub struct Queue {
    tx: mpsc::Sender<Update>,
    bytes: [Arc<Semaphore>; ALL.len()],
    frames: [Arc<Semaphore>; ALL.len()],
}

pub fn channel() -> (Queue, mpsc::Receiver<Update>) {
    let (tx, rx) = mpsc::channel((FRAMES_PER_FEED + 2) * ALL.len());
    let bytes = std::array::from_fn(|_| Arc::new(Semaphore::new(BYTES_PER_FEED)));
    let frames = std::array::from_fn(|_| Arc::new(Semaphore::new(FRAMES_PER_FEED)));
    (Queue { tx, bytes, frames }, rx)
}

impl Queue {
    pub fn way(&self, feed: Feed, generation: u64) -> Tx {
        Tx {
            tx: self.tx.clone(),
            bytes: self.bytes[feed as usize].clone(),
            frames: self.frames[feed as usize].clone(),
            feed,
            generation,
        }
    }
}

pub struct Tx {
    tx: mpsc::Sender<Update>,
    bytes: Arc<Semaphore>,
    frames: Arc<Semaphore>,
    feed: Feed,
    generation: u64,
}

impl Tx {
    fn update(&self, event: Event) -> Update {
        Update {
            feed: self.feed,
            generation: self.generation,
            event,
        }
    }

    pub async fn up(&self) -> Result<(), String> {
        self.tx.send(self.update(Event::Up)).await.map_err(|_| "closed".into())
    }

    pub async fn down(&self, why: String) {
        let _ = self.tx.send(self.update(Event::Down(why))).await;
    }

    /// End the way on overload so it reconnects. Backpressure here would queue the same frames
    /// upstream in the relay. The permit accounts for the bytes until the reader processes them.
    pub fn frame(&self, data: Vec<u8>) -> Result<(), String> {
        let permits = u32::try_from(data.capacity()).map_err(|_| "frame queue overloaded")?;
        let frame = self
            .frames
            .clone()
            .try_acquire_owned()
            .map_err(|_| "frame queue overloaded")?;
        let bytes = self
            .bytes
            .clone()
            .try_acquire_many_owned(permits)
            .map_err(|_| "frame queue overloaded")?;
        self.tx
            .try_send(self.update(Event::Frame(data, bytes, frame)))
            .map_err(|err| match err {
                mpsc::error::TrySendError::Full(_) => "frame queue overloaded".into(),
                mpsc::error::TrySendError::Closed(_) => "closed".into(),
            })
    }
}

/// How long a message has to reach every way before one that hasn't got it counts as missing it.
pub const GRACE: Duration = Duration::from_secs(15);
/// A way has to be up this long before a message to count against it (it joins mid-frame).
const SETTLE: Duration = Duration::from_secs(3);
/// IDs are kept this long, so a way joining later (its first frame repeats the last comments) doesn't
/// fire them again.
const KEEP: Duration = Duration::from_secs(300);
/// At most this many IDs are kept (a busy room sends a few hundred a minute).
const MAX_KEPT: usize = 8192;
/// Messages missed in a row (with none confirmed between them) before a way is reconnected. TikTok
/// may hide a few messages from a logged-in viewer (people they blocked): those never reach this.
pub const MISS_LIMIT: u32 = 5;

struct Seen {
    by: u8,
    at: Instant,
    judged: bool,
}

/// Which way got which message, and which way is falling behind the others.
#[derive(Default)]
pub struct Check {
    seen: HashMap<u64, Seen>,
    order: VecDeque<(Instant, u64)>,
    up: [Option<Instant>; 3],
    misses: [u32; 3],
}

impl Check {
    pub fn up(&mut self, feed: Feed, now: Instant) {
        self.up[feed as usize] = Some(now);
        self.misses[feed as usize] = 0;
    }

    pub fn down(&mut self, feed: Feed) {
        self.up[feed as usize] = None;
        self.misses[feed as usize] = 0;
    }

    pub fn is_up(&self, feed: Feed) -> bool {
        self.up[feed as usize].is_some()
    }

    pub fn any_up(&self) -> bool {
        self.up.iter().any(Option::is_some)
    }

    pub fn misses(&self, feed: Feed) -> u32 {
        self.misses[feed as usize]
    }

    /// `feed` got message `id`: true when no way had it yet (it is new, so it fires).
    pub fn saw(&mut self, feed: Feed, id: u64, now: Instant) -> bool {
        if id == 0 {
            return true;
        }
        match self.seen.get_mut(&id) {
            Some(seen) => {
                seen.by |= feed.bit();
                false
            }
            None => {
                if self.seen.len() >= MAX_KEPT {
                    self.forget_oldest();
                }
                self.seen.insert(
                    id,
                    Seen {
                        by: feed.bit(),
                        at: now,
                        judged: false,
                    },
                );
                self.order.push_back((now, id));
                true
            }
        }
    }

    /// Whether `id` was already seen (by any way).
    #[cfg(test)]
    fn knows(&self, id: u64) -> bool {
        self.seen.contains_key(&id)
    }

    fn forget_oldest(&mut self) {
        if let Some((_, id)) = self.order.pop_front() {
            self.seen.remove(&id);
        }
    }

    /// Judge the messages old enough: a way that was up when one arrived, and still is, misses it
    /// when every other such way got it. Gives the ways that missed `MISS_LIMIT` in a row (their
    /// count starts over).
    pub fn sweep(&mut self, now: Instant) -> Vec<Feed> {
        let up = self.up;
        let mut lagging = Vec::new();
        for (_, id) in &self.order {
            let Some(seen) = self.seen.get_mut(id) else { continue };
            if seen.judged || now.saturating_duration_since(seen.at) < GRACE {
                if !seen.judged {
                    break;
                }
                continue;
            }
            seen.judged = true;
            // The ways up well before this message came, and still up.
            let present: u8 = ALL
                .iter()
                .filter(|f| up[**f as usize].is_some_and(|since| since + SETTLE <= seen.at))
                .fold(0, |mask, f| mask | f.bit());
            for feed in ALL {
                if present & feed.bit() == 0 {
                    continue;
                }
                let others = present & !feed.bit();
                if others == 0 {
                    continue;
                }
                let misses = &mut self.misses[feed as usize];
                if seen.by & feed.bit() != 0 {
                    if seen.by & others != 0 {
                        *misses = 0;
                    }
                } else if seen.by & others == others {
                    *misses += 1;
                }
            }
        }
        for feed in ALL {
            if self.misses[feed as usize] >= MISS_LIMIT {
                self.misses[feed as usize] = 0;
                lagging.push(feed);
            }
        }
        while let Some(&(at, id)) = self.order.front() {
            if now.saturating_duration_since(at) < KEEP {
                break;
            }
            self.order.pop_front();
            self.seen.remove(&id);
        }
        lagging
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_flooded_feed_has_its_own_frame_and_byte_limits() {
        let (queue, mut rx) = channel();
        let native = queue.way(Feed::Native, 1);
        let browser = queue.way(Feed::Browser, 2);
        for _ in 0..FRAMES_PER_FEED {
            native.frame(vec![0]).unwrap();
        }
        assert!(native.frame(vec![0]).is_err());
        assert!(queue.way(Feed::Native, 3).frame(vec![0]).is_err());
        browser.frame(vec![0; BYTES_PER_FEED]).unwrap();
        assert!(browser.frame(vec![0]).is_err());
        drop(rx.try_recv().unwrap());
        native.frame(vec![0]).unwrap();
    }

    fn at(start: Instant, secs: u64) -> Instant {
        start + Duration::from_secs(secs)
    }

    #[test]
    fn a_message_fires_once_whichever_way_gets_it_first() {
        let start = Instant::now();
        let mut check = Check::default();
        check.up(Feed::Native, start);
        check.up(Feed::Extension, start);
        assert!(check.saw(Feed::Extension, 7, at(start, 5)));
        assert!(!check.saw(Feed::Native, 7, at(start, 6)));
        assert!(
            check.saw(Feed::Native, 0, at(start, 6)),
            "a message without an ID can't be matched"
        );
        assert!(check.knows(7));
    }

    #[test]
    fn the_way_that_keeps_missing_what_the_others_got_is_reconnected() {
        let start = Instant::now();
        let mut check = Check::default();
        for feed in ALL {
            check.up(feed, start);
        }
        for id in 1..=MISS_LIMIT as u64 {
            let now = at(start, 10 + id);
            check.saw(Feed::Native, id, now);
            check.saw(Feed::Browser, id, now);
        }
        assert!(check.sweep(at(start, 20)).is_empty(), "too soon: they may still come");
        assert_eq!(check.sweep(at(start, 60)), vec![Feed::Extension]);
        assert_eq!(
            check.misses(Feed::Extension),
            0,
            "its count starts over once reconnected"
        );
    }

    #[test]
    fn a_way_that_confirms_now_and_then_is_left_alone() {
        // A logged-in viewer doesn't get the comments of people they blocked: a few misses, then a
        // message both got.
        let start = Instant::now();
        let mut check = Check::default();
        check.up(Feed::Native, start);
        check.up(Feed::Extension, start);
        let mut id = 0;
        for _ in 0..3 {
            for _ in 0..MISS_LIMIT - 1 {
                id += 1;
                check.saw(Feed::Native, id, at(start, 10));
            }
            id += 1;
            check.saw(Feed::Native, id, at(start, 10));
            check.saw(Feed::Extension, id, at(start, 10));
        }
        assert!(check.sweep(at(start, 60)).is_empty());
    }

    #[test]
    fn only_what_came_after_a_way_was_up_counts_against_it() {
        let start = Instant::now();
        let mut check = Check::default();
        check.up(Feed::Native, start);
        for id in 1..=10 {
            check.saw(Feed::Native, id, at(start, 10));
        }
        // Up after those came: it couldn't have them.
        check.up(Feed::Extension, at(start, 9));
        assert!(check.sweep(at(start, 60)).is_empty());
        // Extra messages only one way got don't count against the other either way round.
        check.saw(Feed::Extension, 99, at(start, 70));
        for id in 100..110 {
            check.saw(Feed::Extension, id, at(start, 70));
            check.saw(Feed::Native, id, at(start, 70));
        }
        assert!(check.sweep(at(start, 100)).is_empty());
    }

    #[test]
    fn one_way_alone_is_never_judged() {
        let start = Instant::now();
        let mut check = Check::default();
        check.up(Feed::Native, start);
        check.up(Feed::Extension, start);
        check.down(Feed::Extension);
        for id in 1..=20 {
            check.saw(Feed::Native, id, at(start, 10));
        }
        assert!(check.sweep(at(start, 60)).is_empty());
    }

    #[test]
    fn old_ids_are_forgotten_but_never_too_many_kept() {
        let start = Instant::now();
        let mut check = Check::default();
        check.up(Feed::Native, start);
        check.saw(Feed::Native, 1, start);
        check.sweep(at(start, 400));
        assert!(!check.knows(1));
        for id in 0..(MAX_KEPT as u64 + 10) {
            check.saw(Feed::Native, id + 10, at(start, 400));
        }
        assert!(check.seen.len() <= MAX_KEPT);
    }
}

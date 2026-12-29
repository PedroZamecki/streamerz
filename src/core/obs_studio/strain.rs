//! Keeps the Stream page and the overlay editor's preview from costing the stream anything. While one
//! shows, OBS is asked now and then how many frames it was late for. When it falls behind, the pictures
//! slow down in steps and in the end stop, the page says so, and they come back once OBS has kept up for
//! a while.
use super::*;

/// How often OBS is asked, only while the page shows pictures.
const EVERY: Duration = Duration::from_secs(3);
/// The same, quick in the tests.
const TURN: Duration = if cfg!(test) { Duration::from_millis(20) } else { EVERY };
/// The part of its frames OBS may be late for before it counts as falling behind.
const LATE: f64 = 0.02;
/// How long OBS has to keep up before the pictures speed up a step. Doubles when that was too soon.
const CALM: Duration = Duration::from_secs(30);
const MOST_CALM: Duration = Duration::from_secs(600);
/// No pictures at all.
const PAUSED: u8 = 3;

/// Frames so far and how many came late: drawn, then sent out.
type Counts = [u64; 4];

fn counts(stats: &Value) -> Option<Counts> {
    let n = |key: &str| stats[key].as_u64();
    Some([
        n("renderTotalFrames")?,
        n("renderSkippedFrames")?,
        n("outputTotalFrames").unwrap_or(0),
        n("outputSkippedFrames").unwrap_or(0),
    ])
}

/// The part of the frames since `before` that came late. None when OBS started counting again.
fn late(before: &Counts, now: &Counts) -> Option<f64> {
    let part = |all: usize| -> Option<f64> {
        let (total, skipped) = (
            now[all].checked_sub(before[all]),
            now[all + 1].checked_sub(before[all + 1]),
        );
        let (total, skipped) = (total?, skipped?);
        // One late frame happens to every OBS.
        Some(if skipped < 2 {
            0.
        } else {
            skipped as f64 / total.max(skipped) as f64
        })
    };
    Some(part(0)?.max(part(2)?))
}

/// What OBS's own counts mean for the pictures. No clock and no OBS here, so it can be tested.
struct Judge {
    step: u8,
    last: Option<Counts>,
    /// The reading before was late too: one hitch, as a scene loads, says nothing.
    behind: bool,
    /// The pictures sped up last: falling behind now means that was too soon.
    tried: bool,
    /// When OBS last fell behind, or the pictures last changed speed.
    since: Instant,
    calm: Duration,
}

impl Judge {
    fn new(now: Instant) -> Self {
        Self {
            step: 0,
            last: None,
            behind: false,
            tried: false,
            since: now,
            calm: CALM,
        }
    }

    /// One reading. True when the step changed.
    fn read(&mut self, counts: Counts, now: Instant) -> bool {
        let Some(late) = self.last.replace(counts).and_then(|before| late(&before, &counts)) else {
            return false;
        };
        let was = self.step;
        if late > LATE {
            if std::mem::replace(&mut self.behind, true) {
                if std::mem::take(&mut self.tried) {
                    self.calm = (self.calm * 2).min(MOST_CALM);
                }
                self.step = (self.step + 1).min(PAUSED);
                self.behind = false;
            }
            self.since = now;
        } else {
            self.behind = false;
            if now.duration_since(self.since) >= self.calm {
                self.tried = self.step > 0;
                if self.tried {
                    self.step -= 1;
                } else {
                    self.calm = CALM;
                }
                self.since = now;
            }
        }
        self.step != was
    }
}

thread_local! {
    static WATCH: RefCell<Option<(String, u64, Judge)>> = const { RefCell::new(None) };
    static ENDED: Rc<tokio::sync::Notify> = Rc::default();
}

/// The step the pictures of `conn` are at: 0 is full speed.
pub(super) fn step(conn: Option<&str>) -> u8 {
    WATCH.with_borrow(|w| {
        w.as_ref()
            .filter(|w| Some(w.0.as_str()) == conn)
            .map_or(0, |w| w.2.step)
    })
}

/// What the page says at a step.
pub(super) fn notice(step: u8) -> Option<Value> {
    let key = match step {
        0 => return None,
        PAUSED => "studio.strain_paused",
        _ => "studio.strain_slow",
    };
    Some(json!({"text": tr(key), "go": "performance", "about": ""}))
}

/// Pictures a second at a step, of the `fps` picked. 0 is none.
pub(super) fn pace(fps: u8, step: u8) -> u8 {
    match step {
        0 => fps,
        1 => fps.div_ceil(3),
        2 => fps.min(1),
        _ => 0,
    }
}

/// The page shows no pictures now.
pub(super) fn end() {
    WATCH.with_borrow_mut(|w| *w = None);
    ENDED.with(|e| e.notify_waiters());
}

/// Watches the OBS whose pictures are being shown, until `end`, the page closes or OBS leaves.
pub(super) fn watch(conn: &str, port: Rc<dyn ObsPort>) {
    let made = generation(conn);
    if WATCH.with_borrow(|w| w.as_ref().is_some_and(|w| w.0 == conn && w.1 == made)) {
        return;
    }
    end();
    WATCH.with_borrow_mut(|w| *w = Some((conn.to_owned(), made, Judge::new(Instant::now()))));
    let (conn, ended) = (conn.to_owned(), ENDED.with(Rc::clone));
    tokio::task::spawn_local(async move {
        let gone = ended.notified();
        tokio::pin!(gone);
        gone.as_mut().enable();
        loop {
            // An answer that doesn't come is worth nothing: the next one is asked in its turn.
            let answer = tokio::time::timeout(EVERY, ask(port.as_ref(), &conn, "GetStats", json!({})));
            let stats = tokio::select! {
                () = &mut gone => return,
                stats = answer => stats.ok().and_then(Result::ok),
            };
            // The overlay preview is watched for too: nothing else tells when it ends.
            if !(active() || crate::overlay_preview::running()) || generation(&conn) != made {
                WATCH.with_borrow_mut(|w| {
                    w.take_if(|w| w.0 == conn && w.1 == made);
                });
                return;
            }
            let changed = stats.as_ref().and_then(counts).is_some_and(|counts| {
                WATCH.with_borrow_mut(|w| w.as_mut().is_some_and(|w| w.2.read(counts, Instant::now())))
            });
            if changed {
                let step = step(Some(&conn));
                crate::say(match step {
                    0 => "OBS keeps up again: its picture here is back to its speed".to_owned(),
                    PAUSED => "OBS is falling behind: its picture here is paused".to_owned(),
                    _ => "OBS is falling behind: its picture here is slower".to_owned(),
                });
                // The hidden browser is the most expensive way to draw a layer.
                if step > 0 {
                    render::clear();
                }
                crate::host::changed();
            }
            tokio::select! {
                () = &mut gone => return,
                () = tokio::time::sleep(TURN) => {}
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// OBS at 30 frames a second, late for `late` of every 90.
    struct Obs(Judge, Counts, Instant);

    impl Obs {
        fn new() -> Self {
            let now = Instant::now();
            let mut obs = Self(Judge::new(now), [0; 4], now);
            obs.run(1, 0);
            obs
        }
        fn run(&mut self, readings: u32, late: u64) -> u8 {
            for _ in 0..readings {
                self.1[0] += 90;
                self.1[1] += late;
                self.2 += EVERY;
                self.0.read(self.1, self.2);
            }
            self.0.step
        }
    }

    #[test]
    fn pictures_slow_down_while_obs_falls_behind_and_come_back_when_it_keeps_up() {
        let mut obs = Obs::new();
        assert_eq!(obs.run(20, 0), 0);
        // A scene that loads: one hitch.
        assert_eq!(obs.run(1, 40), 0);
        assert_eq!(obs.run(3, 0), 0);
        assert_eq!(obs.run(2, 9), 1);
        assert_eq!(obs.run(2, 9), 2);
        assert_eq!(obs.run(6, 9), PAUSED);
        // Quiet: one step at a time, never at once.
        assert_eq!(obs.run(9, 0), PAUSED);
        assert_eq!(obs.run(400, 0), 0);
    }

    #[test]
    fn coming_back_too_soon_waits_longer_each_time() {
        let mut obs = Obs::new();
        let mut waits = Vec::new();
        for _ in 0..6 {
            obs.run(2, 9);
            assert_eq!(obs.0.step, 1);
            let mut n = 0;
            while obs.run(1, 0) == 1 {
                n += 1;
            }
            waits.push(n);
        }
        assert!(waits.windows(2).all(|w| w[1] > w[0] || w[1] >= 199), "{waits:?}");
    }

    #[test]
    fn counts_that_start_again_are_not_a_hitch() {
        assert_eq!(late(&[900, 5, 0, 0], &[30, 0, 0, 0]), None);
        assert_eq!(late(&[0; 4], &[90, 1, 90, 1]), Some(0.));
        // Late on the way out alone counts too.
        assert_eq!(late(&[0; 4], &[90, 0, 90, 9]), Some(0.1));
        assert_eq!(
            [pace(30, 0), pace(30, 1), pace(5, 1), pace(30, 2), pace(30, PAUSED)],
            [30, 10, 2, 1, 0]
        );
    }

    #[test]
    fn a_struggling_obs_is_noticed_and_the_watch_ends_with_the_page() {
        // A window closed by another test would end this watch.
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            visible(true);
            let obs = Rc::new(crate::ports::fakes::FakeObs::default());
            let stats = |n: u64| json!({"renderTotalFrames":90*n,"renderSkippedFrames":20*n});
            watch("strain", obs.clone());
            watch("strain", obs.clone());
            for n in 1.. {
                if step(Some("strain")) > 0 {
                    break;
                }
                assert!(n < 200, "never noticed");
                obs.answer("GetStats", stats(n));
                tokio::time::sleep(TURN / 2).await;
            }
            assert_eq!(step(Some("other")), 0);
            end();
            assert_eq!(step(Some("strain")), 0);
            tokio::time::sleep(TURN).await;
            let asked = obs.requests("GetStats").len();
            tokio::time::sleep(TURN * 5).await;
            assert_eq!(obs.requests("GetStats").len(), asked);
            visible(false);
        });
    }
}

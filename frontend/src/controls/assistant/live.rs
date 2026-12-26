//! The line at the end of the chat while the agent works: what it does now, for how long, and whether it
//! still gives signs of life.
use super::*;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// How often the line moves. Slow enough to cost nothing, quick enough to look alive.
const BEAT: Duration = Duration::from_millis(400);

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_millis() as u64)
}

/// A length of time as a person reads it: "8 s", then "1:05".
pub(super) fn length(seconds: u64) -> String {
    if seconds < 60 {
        format!("{seconds} s")
    } else if seconds < 3600 {
        format!("{}:{:02}", seconds / 60, seconds % 60)
    } else {
        format!("{}:{:02}:{:02}", seconds / 3600, seconds / 60 % 60, seconds % 60)
    }
}

/// How the agent's silence reads.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Silence {
    None,
    /// Seconds without a sign of life.
    Quiet(u64),
    Stuck(u64),
}

/// A tool at work or a question to the streamer isn't silence: the agent waits for them.
fn silence(live: &Value, now: u64) -> Silence {
    if matches!(field(live, "phase"), "tool" | "asking" | "stopping") {
        return Silence::None;
    }
    let number = |key: &str| live[key].as_u64().unwrap_or(u64::MAX);
    let seconds = now.saturating_sub(number("heard")) / 1000;
    if seconds >= number("stuckAfter") {
        Silence::Stuck(seconds)
    } else if seconds >= number("quietAfter") {
        Silence::Quiet(seconds)
    } else {
        Silence::None
    }
}

/// The line at the end of the chat while the agent works: its own view so its beat doesn't redraw
/// the timeline, sidebar or message box, and its timer stops whenever nothing is shown.
#[derive(Default)]
pub(super) struct LiveLine {
    live: Value,
    visible: bool,
    beating: Option<Task<()>>,
    drawn: std::cell::Cell<u64>,
}

impl LiveLine {
    pub(super) fn visible(&self) -> bool {
        self.visible
    }

    #[cfg(all(test, feature = "test-support"))]
    pub(super) fn is_beating(&self) -> bool {
        self.beating.is_some()
    }

    /// Updates the status shown and starts or stops the beat timer. Only notifies when `notify` is
    /// true and the visible status changed; streaming word updates refresh `heard` silently.
    pub(super) fn sync(&mut self, busy: bool, live: &Value, notify: bool, window: &Window, cx: &mut Context<Self>) {
        let visible = busy && live.is_object() && live["phase"] != "asking";
        let changed = self.visible != visible || (visible && self.live != *live);
        self.visible = visible;
        if visible {
            if self.live != *live {
                self.live = live.clone();
            }
            if self.beating.is_none() {
                self.beating = Some(cx.spawn_in(window, async move |line, cx| loop {
                    cx.background_executor().timer(BEAT).await;
                    let on = line.update_in(cx, |line, window, cx| {
                        // Words arriving draw it too, and it reads the clock each time.
                        let fresh = now_ms().saturating_sub(line.drawn.get()) < BEAT.as_millis() as u64 / 2;
                        if !fresh && window.is_window_active() && window.is_visible() {
                            cx.notify();
                        }
                        line.visible
                    });
                    if !on.unwrap_or(false) {
                        break;
                    }
                }));
            }
        } else {
            self.live = Value::Null;
            self.beating = None;
        }
        if notify && changed {
            cx.notify();
        }
    }
}

impl Render for LiveLine {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.visible {
            return div().into_any_element();
        }
        let live = &self.live;
        let now = now_ms();
        self.drawn.set(now);
        let since = |key: &str| now.saturating_sub(live[key].as_u64().unwrap_or(now)) / 1000;
        let quiet = crate::theme::quiet(cx);
        let accent = crate::theme::health("busy", cx);
        let lit = (now / BEAT.as_millis() as u64 % 3) as usize;
        let dots = div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(px(3.))
            .w(px(22.))
            .children((0..3).map(|n| {
                div()
                    .size(px(5.))
                    .rounded_full()
                    .bg(if n == lit { accent } else { crate::theme::row_border(cx) })
            }));
        let doing = field(live, "text").to_owned();
        // The first seconds of a step say nothing yet, and the only step is as long as the turn.
        let (at_it, turn) = (since("phaseSince"), since("since"));
        let at_it = Some(at_it).filter(|s| *s >= 3 && turn - s.min(&turn) >= 3 && live["phase"] != "tool");
        let steps = match live["steps"].as_u64().unwrap_or(0) {
            0 => String::new(),
            1 => tr("ai.live.steps_one").to_owned(),
            n => trf("ai.live.steps", &[("count", &n.to_string())]),
        };
        let total = length(turn);
        let right = if steps.is_empty() {
            total
        } else {
            format!("{steps}, {total}")
        };
        let line = div()
            .flex()
            .items_center()
            .gap(px(SPACE_SM))
            .child(dots)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .gap(px(SPACE_XS))
                    .child(div().min_w_0().truncate().child(doing.clone()))
                    .children(at_it.map(|s| div().flex_shrink_0().text_color(quiet).child(length(s)))),
            )
            .child(div().flex_shrink_0().text_color(quiet).child(right));
        let news = match silence(live, now) {
            Silence::None => None,
            Silence::Quiet(s) => Some((trf("ai.live.quiet", &[("time", &length(s))]), quiet)),
            Silence::Stuck(s) => Some((
                trf("ai.live.stuck", &[("time", &length(s))]),
                crate::theme::health("attention", cx),
            )),
        };
        div()
            .id("ai-live")
            .test_support()
            .role(Role::Status)
            .aria_label(doing.clone())
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap(px(SPACE_XS))
            .px(px(SPACE_MD))
            .pb(px(SPACE_SM))
            .text_size(px(FONT_CAPTION))
            .line_height(px(LINE_CAPTION))
            .tooltip(tip::tip(doing, true))
            .child(line)
            .children(news.map(|(text, tone)| div().pl(px(22. + SPACE_SM)).text_color(tone).child(text)))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{json, length, silence, Silence};

    #[test]
    fn silence_counts_only_while_the_agent_itself_should_talk() {
        let mut live = json!({"phase":"thinking","heard":1_000,"quietAfter":20,"stuckAfter":90});
        assert_eq!(silence(&live, 20_000), Silence::None);
        assert_eq!(silence(&live, 26_000), Silence::Quiet(25));
        assert_eq!(silence(&live, 92_000), Silence::Stuck(91));
        for phase in ["tool", "asking", "stopping"] {
            live["phase"] = phase.into();
            assert_eq!(silence(&live, 900_000), Silence::None, "{phase}");
        }
    }

    #[test]
    fn times_read_in_seconds_then_like_a_clock() {
        assert_eq!(
            [length(0), length(59), length(65), length(3_725)],
            ["0 s", "59 s", "1:05", "1:02:05"]
        );
    }
}

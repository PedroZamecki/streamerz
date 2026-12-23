//! Reading what comes in a stream (a busy chat, the words of an answer): one read at a time, then a short rest, so
//! news is drawn in groups and not one frame for each.
use gpui_kit::Context;
use std::time::Duration;

/// An answer being written: ten groups of words a second look like writing.
pub(crate) const WORDS: Duration = Duration::from_millis(100);
/// A busy chat: five groups of lines a second are as easy to follow as one by one, and each moves the whole chat. The
/// first line after a quiet moment never waits.
pub(crate) const LINES: Duration = Duration::from_millis(200);

#[derive(Debug, Default, PartialEq)]
pub(crate) enum Reads {
    #[default]
    Idle,
    /// Waiting for the answer. `true`: there is more news since it was asked.
    Asked(bool),
    /// The answer is here, and the next read waits a moment.
    Resting(bool),
}

impl Reads {
    /// There is news. Whether to read now: otherwise it is read later.
    pub fn ask(&mut self) -> bool {
        match self {
            Self::Idle => {
                *self = Self::Asked(false);
                true
            }
            Self::Asked(more) | Self::Resting(more) => {
                *more = true;
                false
            }
        }
    }

    /// The answer came, or won't. `rested` runs after `rest`, and reads again when [`Self::rested`] says so.
    pub fn answered<T: 'static>(&mut self, rest: Duration, cx: &mut Context<T>, rested: impl FnOnce(&mut T) + 'static) {
        let Self::Asked(more) = *self else { return };
        *self = Self::Resting(more);
        cx.spawn(async move |view, cx| {
            cx.background_executor().timer(rest).await;
            let _ = view.update(cx, |view, _| rested(view));
        })
        .detach();
    }

    /// The rest is over. Whether there was news meanwhile.
    pub fn rested(&mut self) -> bool {
        matches!(std::mem::take(self), Self::Resting(true))
    }
}

#[cfg(test)]
mod tests {
    use super::Reads;

    #[test]
    fn news_that_comes_meanwhile_is_read_once_after_a_rest() {
        let mut reads = Reads::default();
        assert!(reads.ask());
        assert!(!reads.ask() && !reads.ask());
        assert_eq!(reads, Reads::Asked(true));
        reads = Reads::Resting(true);
        assert!(!reads.ask());
        assert!(reads.rested() && !reads.rested());
        reads = Reads::Resting(false);
        assert!(!reads.rested());
        assert!(reads.ask());
    }
}

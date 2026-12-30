//! The window's last words. When it ends by itself, the core has to know why, and what to leave out so that it doesn't
//! end the same way again: a line is sent once more to every new window. What was written is never said.
use crate::say;
use serde_json::{json, Value};
use std::cell::RefCell;

#[derive(Default)]
struct Last {
    /// The line being drawn: its platform and id.
    line: Value,
    /// The picture or letter being drawn for the first time.
    step: String,
    /// The ones that ended the window before.
    avoid: Vec<String>,
    /// It ended without a word before: each step is said ahead.
    careful: bool,
}
thread_local! {
    static LAST: RefCell<Last> = RefCell::default();
}

pub fn configure(v: &Value) {
    let Some(avoid) = v["avoid"].as_array() else { return };
    LAST.with_borrow_mut(|last| {
        last.avoid = avoid.iter().filter_map(Value::as_str).map(str::to_owned).collect();
        last.careful = v["careful"] == true;
    });
}
fn told(last: &Last) -> Value {
    json!({"line": last.line, "step": last.step})
}
/// `draw` draws this line.
pub fn line<T>(line: &Value, draw: impl FnOnce() -> T) -> T {
    let id = |line: &Value| json!({"platform": line["platform"], "msgId": line["msgId"]});
    LAST.with_borrow_mut(|last| last.line = id(line));
    let done = draw();
    LAST.with_borrow_mut(|last| last.line = Value::Null);
    done
}
/// `draw` does this for the first time, unless it ended the window before.
pub fn step<T>(step: impl FnOnce() -> String, draw: impl FnOnce() -> Option<T>) -> Option<T> {
    let step = step();
    let go = LAST.with_borrow_mut(|last| {
        if last.avoid.contains(&step) {
            return false;
        }
        last.step = step;
        if last.careful {
            say(json!({"doing": told(last)}));
        }
        true
    });
    if !go {
        return None;
    }
    #[cfg(feature = "test-support")]
    fail();
    let done = draw();
    LAST.with_borrow_mut(|last| {
        last.step.clear();
        if last.careful {
            say(json!({"doing": null}));
        }
    });
    done
}
/// Ends the window at a step that has `STREAMERZ_FAIL_AT` in it: `panic:` as Rust does, `abort:` without a word.
#[cfg(feature = "test-support")]
fn fail() {
    let Ok(at) = std::env::var("STREAMERZ_FAIL_AT") else {
        return;
    };
    let Some((how, at)) = at.split_once(':') else { return };
    if how != "show" && LAST.with_borrow(|last| last.step.contains(at)) {
        if how == "abort" {
            std::process::abort();
        }
        panic!("asked to fail");
    }
}
/// `show:3`: Windows refuses the first three pictures.
#[cfg(all(feature = "test-support", windows))]
pub fn refused() -> bool {
    use std::sync::atomic::{AtomicU32, Ordering};
    static SHOWN: AtomicU32 = AtomicU32::new(0);
    let at = std::env::var("STREAMERZ_FAIL_AT").unwrap_or_default();
    let times = at.strip_prefix("show:").and_then(|n| n.parse().ok()).unwrap_or(0);
    SHOWN.fetch_add(1, Ordering::Relaxed) < times
}
/// The window can't go on.
pub fn failed(why: &dyn std::error::Error) {
    say(json!({"died": {"why": why.to_string()}}));
}
/// A panic says where it was, and what was being drawn.
pub fn hook() {
    std::panic::set_hook(Box::new(|info| {
        let what = info.payload();
        let what = (what.downcast_ref::<&str>().copied())
            .or_else(|| what.downcast_ref::<String>().map(String::as_str))
            .unwrap_or("no message");
        let at = info.location().map(|at| at.to_string()).unwrap_or_default();
        // The message can have the text that was being drawn in it.
        let what = if what.contains(['"', '`']) {
            "a check failed"
        } else {
            what
        };
        let doing = LAST.with(|last| last.try_borrow().map(|last| told(&last)).unwrap_or_default());
        say(json!({"died": {"why": format!("{what} ({at})"), "doing": doing}}));
    }));
}

//! A turn that was cut short goes on by itself: after a lost connection, a busy provider, an agent that
//! went silent or a crash in a moment, after a usage limit when it ends. The chat is parked meanwhile
//! (`Parked`), so other chats work and the streamer can go on at once, with another model too, or let it
//! be. What only a person can fix (a login, a payment) is told and not tried again.
//!
//! Nobody knows whether a call under way when it was cut off took effect: the agent is told which ones,
//! and to look before doing anything twice.

use super::*;

/// Why a turn was cut off.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum Why {
    /// The account's usage limit.
    Limit,
    /// The connection or the provider: it passes.
    Connection,
    /// The agent gave no sign of life.
    Stuck,
    /// Streamerz itself ended meanwhile.
    Restart,
    /// The agent no longer has its conversation, or it grew too long: a new one reads the chat.
    Conversation,
    /// Only a person can fix it.
    Person,
    Unknown,
}

/// A chat that was cut off, and when it goes on by itself (the clock's milliseconds). With no time it
/// waits for the streamer.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Parked {
    pub at: Option<u64>,
    pub why: Why,
    /// What the agent said.
    pub said: String,
    /// It was asked for while the streamer was live: it goes on then too.
    #[serde(default)]
    pub live: bool,
}

/// The last request, with what went along.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Request {
    pub text: String,
    /// The page it was asked on, null when it wasn't sent.
    pub origin: Value,
    /// What a page prepared for it (the overlay generator).
    pub brief: Value,
    pub recipe: Option<String>,
    #[serde(default)]
    pub files: Vec<files::Attached>,
    /// The streamer's own things it names with `@`: kind, id and name.
    #[serde(default)]
    pub mentions: Value,
}

/// How often a request was cut off.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct Luck {
    /// In a row, with nothing said or done between.
    pub tries: u32,
    /// Times it went on by itself since the streamer last asked something.
    pub went_on: u32,
    /// Times Streamerz ended meanwhile.
    pub restarts: u32,
}

// What the agent said

/// Words of an agent that isn't signed in.
const SIGN_IN: &[&str] = &[
    "not logged in",
    "/login",
    "log in",
    "login",
    "session expired",
    "authenticat",
    "unauthorized",
    "sign in",
];

/// Whether signing in again is what helps.
pub(super) fn wants_sign_in(said: &str) -> bool {
    let said = said.to_lowercase();
    SIGN_IN.iter().any(|word| said.contains(word)) || said.contains("401")
}

/// What an agent's own words for a failure mean, and when it can go on (Unix seconds) if they say so.
pub(super) fn read_failure(said: &str, now: i64) -> (Why, Option<i64>) {
    let text = said.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|word| text.contains(word));
    let code = |codes: &[&str]| {
        text.split(|c: char| !c.is_ascii_alphanumeric())
            .any(|word| codes.contains(&word))
    };
    if has(&[
        "no conversation found",
        "conversation not found",
        "no rollout found",
        "thread not found",
        "session not found",
        "prompt is too long",
        "input is too long",
        "context window",
        "context length",
        "context_length",
        "maximum context",
    ]) {
        return (Why::Conversation, None);
    }
    let until = ends_at(&text, now);
    let limited = has(&["usage limit", "hit your", "limit reached", "quota"]);
    let asked_too_often =
        has(&["rate limit", "rate_limit", "too many requests", "resource_exhausted"]) || code(&["429"]);
    if until.is_some() && (limited || asked_too_often) {
        return (Why::Limit, until);
    }
    if has(&[
        "usage credits",
        "out of credits",
        "credit balance",
        "spend limit",
        "billing",
        "payment",
        "forbidden",
        "api key",
        "api_key",
        "permission denied",
        "no such file",
        "not have access",
        "does not exist",
        "not supported",
        "issue with the selected model",
    ]) || has(SIGN_IN)
        || code(&["401", "402", "403"])
    {
        return (Why::Person, None);
    }
    if limited {
        return (Why::Limit, None);
    }
    let passing = has(&[
        "connect",
        "network",
        "socket",
        "dns",
        "econn",
        "enotfound",
        "eai_again",
        "timed out",
        "timeout",
        "etimedout",
        "overloaded",
        "disconnected",
        "no response",
        "high demand",
        "at capacity",
        "temporarily",
        "unavailable",
        "internal server error",
        "internal error",
        "server_error",
        "api_error",
        "bad gateway",
        "broken pipe",
        "exceeded retry limit",
        "ended (",
        "error sending request",
        "fetch failed",
    ]) || code(&["500", "502", "503", "504", "520", "522", "524", "529"]);
    if passing || asked_too_often {
        return (Why::Connection, None);
    }
    (Why::Unknown, None)
}

/// When a limit ends, from "resets 4:40pm", "resets Nov 29, 8pm", "try again at Dec 25th, 2026 3:45 PM",
/// "try again in 2 hours 5 minutes", "retry in 34.2s" or "limit reached|1766500000". `text` is in lower
/// case; times are this computer's, as the agents write them.
fn ends_at(text: &str, now: i64) -> Option<i64> {
    let unix = text.split('|').skip(1).find_map(|part| {
        let digits: String = part.trim().chars().take_while(char::is_ascii_digit).collect();
        digits.parse::<i64>().ok().filter(|_| digits.len() == 10)
    });
    unix.or_else(|| {
        ["again in ", "retry in ", "resets in ", "retry after ", "reset after "]
            .iter()
            .find_map(|mark| length_of(text.split_once(mark)?.1))
            .map(|seconds| now + seconds)
    })
    .or_else(|| {
        ["again at ", "resets at ", "resets ", "reset at "]
            .iter()
            .find_map(|mark| clock(text.split_once(mark)?.1, now))
    })
}

/// "3 days 2 hours 5 minutes", "1h2m", "34.2s", "20 seconds": in seconds, rounded up.
fn length_of(text: &str) -> Option<i64> {
    let mut rest = text.trim_start();
    let mut total = 0.0;
    let mut found = false;
    loop {
        let digits = rest
            .find(|c: char| !c.is_ascii_digit() && c != '.')
            .unwrap_or(rest.len());
        let Ok(number) = rest[..digits].parse::<f64>() else {
            break;
        };
        let after = rest[digits..].trim_start();
        let letters = after.find(|c: char| !c.is_ascii_alphabetic()).unwrap_or(after.len());
        let seconds = match &after[..letters] {
            "ms" | "millisecond" | "milliseconds" => 0.001,
            unit if unit.starts_with('s') => 1.0,
            unit if unit.starts_with("mo") => break,
            unit if unit.starts_with('m') => 60.0,
            unit if unit.starts_with('h') => 3_600.0,
            unit if unit.starts_with('d') => 86_400.0,
            unit if unit.starts_with('w') => 604_800.0,
            _ => break,
        };
        total += number * seconds;
        found = true;
        rest = after[letters..].trim_start_matches([' ', ',']);
        rest = rest.strip_prefix("and ").unwrap_or(rest);
    }
    found.then_some(total.ceil() as i64)
}

/// "4:40pm (america/sao_paulo)", "5pm", "nov 29, 8pm", "dec 25th, 2026 3:45 pm": the next such moment.
fn clock(text: &str, now: i64) -> Option<i64> {
    const MONTHS: [&str; 12] = [
        "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
    ];
    let local = crate::fmt::local_time(now);
    let words: Vec<&str> = text
        .split([' ', ',', '('])
        .map(|word| word.trim_matches(['.', ')', ';']))
        .filter(|word| !word.is_empty() && *word != "at" && *word != "on")
        .take(6)
        .collect();
    let mut words = words.into_iter().peekable();
    let number = |word: &str| {
        let digits: String = word.chars().take_while(char::is_ascii_digit).collect();
        digits.parse::<i64>().ok()
    };
    let month = words
        .peek()
        .and_then(|word| MONTHS.iter().position(|month| word.starts_with(month)));
    let mut date = None;
    if let Some(month) = month {
        words.next();
        let day = number(words.next()?)?;
        let year = words.next_if(|word| word.len() == 4 && word.chars().all(|c| c.is_ascii_digit()));
        date = Some((year.and_then(number), month as i64 + 1, day));
    }
    let time = words.next()?;
    let half = ["am", "pm"].into_iter().find(|half| {
        time.ends_with(half) || (words.peek() == Some(half) && time.ends_with(|c: char| c.is_ascii_digit()))
    });
    let (hour, minute) = time.split_once(':').unwrap_or((time, "0"));
    let (mut hour, minute) = (number(hour)?, number(minute)?);
    match half {
        Some("pm") if hour < 12 => hour += 12,
        Some("am") if hour == 12 => hour = 0,
        // A bare number is no time.
        None if !time.contains(':') => return None,
        _ => {}
    }
    if hour > 23 || minute > 59 {
        return None;
    }
    let at = |year: i64, month: i64, day: i64| {
        crate::fmt::from_local(crate::fmt::days_from_civil(year, month, day) * 86_400 + hour * 3_600 + minute * 60)
    };
    let year = i64::from(local.year);
    match date {
        Some((Some(year), month, day)) => Some(at(year, month, day)),
        // Without a year it is the nearest one: December's limit can end in January.
        Some((None, month, day)) => Some(at(year, month, day))
            .filter(|at| *at > now - 180 * 86_400)
            .or_else(|| Some(at(year + 1, month, day))),
        None => {
            let (month, day) = (i64::from(local.month), i64::from(local.day));
            let today = at(year, month, day);
            // One just over is over, not a day away.
            Some(if today > now - 600 {
                today
            } else {
                at(year, month, day + 1)
            })
        }
    }
}

// What to do about it

/// Seconds before each try in a row, the last one for all that follow.
const AGAIN: [u64; 6] = [3, 10, 30, 60, 120, 300];
/// Tries in a row before a trouble that should pass waits for the streamer (about two hours).
const TRIES: u32 = 26;
/// A limit with no known end is looked at again after this many minutes.
const LOOK: [u64; 3] = [15, 30, 60];
/// A usage limit that ends later than this waits for the streamer: days later the request may be stale.
const PATIENT: i64 = 24 * 3_600;
/// Room after the end of a limit, for clocks that differ.
const ROOM: i64 = 45;
/// Times a request goes on by itself before it waits for the streamer.
const GOES: u32 = 24;
/// After a start, a chat cut off this recently goes on by itself, and a wait that ended this recently is over.
const FRESH: u64 = 15 * 60_000;
const OVERDUE: u64 = 60 * 60_000;

/// What follows a cut: tried again at a time, held for the streamer, or over (they have to fix it).
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Next {
    At(u64),
    Hold,
    Over,
}

/// Decides, `luck` already counting this cut.
pub(super) fn next(why: Why, until: Option<i64>, luck: Luck, now_ms: u64) -> Next {
    let seconds = |wait: u64| Next::At(now_ms + wait * 1_000);
    let now = (now_ms / 1_000) as i64;
    let nth = luck.tries.saturating_sub(1) as usize;
    match why {
        Why::Person => Next::Over,
        Why::Unknown if luck.tries > 2 => Next::Over,
        Why::Conversation if luck.tries > 2 => Next::Over,
        _ if luck.went_on >= GOES || luck.tries > TRIES => Next::Hold,
        Why::Conversation => seconds(0),
        Why::Unknown => seconds([10, 60][nth.min(1)]),
        Why::Limit => match until {
            Some(until) if until - now > PATIENT => Next::Hold,
            Some(until) => seconds((until - now).max(0) as u64 + ROOM as u64),
            None if luck.tries > 8 => Next::Hold,
            None => seconds(LOOK[nth.min(LOOK.len() - 1)] * 60),
        },
        Why::Connection | Why::Stuck | Why::Restart => seconds(AGAIN[nth.min(AGAIN.len() - 1)]),
    }
}

/// A turn of `chat` was cut off: parks it, or says that it is over. A usage limit or a cut the streamer
/// must fix is told right away, one that passes is quiet.
pub(super) fn cut(chat: &mut Session, why: Why, until: Option<i64>, said: &str, moved: bool) -> Next {
    chat.luck.tries = if moved { 1 } else { chat.luck.tries + 1 };
    if why == Why::Conversation {
        // Nothing to go back to: one that never had a conversation is simply too long.
        if chat.provider.take().is_none() {
            chat.luck.tries = u32::MAX / 2;
        }
    }
    let next = next(why, until, chat.luck, crate::fmt::now_ms());
    chat.parked = match next {
        Next::Over => None,
        Next::Hold => Some(None),
        Next::At(at) => Some(Some(at)),
    }
    .map(|at| Parked {
        at,
        why,
        said: said.to_owned(),
        live: crate::core::recover::on_air(),
    });
    next
}

/// A chat read back at a start: a turn that was running was cut off by the end of the last run.
pub(super) fn after_restart(chat: &mut Session, now: u64) {
    if let Some(seen) = chat.running.take() {
        close(chat, "stopped", "unknown");
        chat.cut = true;
        chat.page = None;
        chat.luck.restarts += 1;
        chat.luck.tries = 1;
        // The agent may be what ends Streamerz each time.
        let soon = chat.luck.restarts <= 2 && now.saturating_sub(seen) < FRESH;
        chat.parked = Some(Parked {
            at: soon.then_some(now + 5_000),
            why: Why::Restart,
            said: String::new(),
            live: true,
        });
    } else if let Some(parked) = &mut chat.parked {
        parked.at = parked.at.filter(|at| now.saturating_sub(*at) < OVERDUE);
    }
}

/// Ends what is still open in a chat: its answer as `answer`, its calls as `call`.
pub(super) fn close(chat: &mut Session, answer: &str, call: &str) {
    // A turn cut off before it said anything leaves no empty answer.
    chat.entries
        .retain(|entry| !(entry["kind"] == "assistant" && entry["state"] == "streaming" && entry["markdown"] == ""));
    for entry in &mut chat.entries {
        match (entry["kind"].as_str(), entry["state"].as_str()) {
            (Some("assistant"), Some("streaming")) => entry["state"] = answer.into(),
            (Some("tool"), Some("running" | "pending")) => {
                entry["state"] = call.into();
                entry["health"] = if call == "stopped" {
                    health("standby", tr("ai.tool.stopped"), "")
                } else {
                    health("attention", tr("ai.tool.unknown_state"), "")
                };
            }
            (Some("confirmation" | "question"), Some("pending")) => entry["state"] = "expired".into(),
            _ => {}
        }
    }
    chat.seq += 1;
}

/// The waiting chat for the window: what happened, when it goes on, null when it isn't waiting.
pub(super) fn shown(chat: &Session) -> Value {
    let Some(parked) = &chat.parked else {
        return Value::Null;
    };
    let now = crate::fmt::now_ms();
    let what = match parked.why {
        Why::Limit => tr("ai.wait.limit"),
        Why::Connection => tr("ai.wait.connection"),
        Why::Stuck => tr("ai.wait.stuck"),
        Why::Restart => tr("ai.wait.restart"),
        _ => tr("ai.wait.other"),
    };
    let when = match parked.at {
        None => tr("ai.wait.you").to_owned(),
        Some(_) if parked.why == Why::Limit && crate::core::recover::on_air() => tr("ai.wait.after_stream").to_owned(),
        Some(at) if at <= now + 90_000 => tr("ai.wait.moment").to_owned(),
        Some(at) => {
            let at = (at / 1_000) as i64;
            let days = |secs: i64| {
                let time = crate::fmt::local_time(secs);
                (time.year, time.month, time.day)
            };
            let time = if days(at) == days((now / 1_000) as i64) {
                crate::fmt::shown_clock(at)
            } else {
                crate::fmt::shown_when(at)
            };
            trf("ai.wait.at", &[("time", &time)])
        }
    };
    json!({"why": parked.why, "text": what, "when": when, "detail": parked.said, "at": parked.at})
}

// Going on

/// Sets the clock for the chat that goes on next. Nothing waits when no chat does.
pub(super) fn schedule(engine: &Rc<Engine>) {
    with_existing(|assistant| {
        if let Some(timer) = assistant.timer.take() {
            timer.abort();
        }
        // The end of a running turn comes here again.
        if assistant.turn.is_some() {
            return;
        }
        // What the streamer already asked for goes before what waits for a time.
        if let Some(chat) = queue::next(assistant) {
            let engine = engine.clone();
            tokio::task::spawn_local(async move { turn::next_queued(&engine, &chat) });
            return;
        }
        let due = assistant
            .sessions
            .iter()
            .filter_map(|chat| {
                let parked = chat.parked.as_ref()?;
                let waits = parked.why == Why::Limit && !parked.live;
                Some((parked.at?, chat.id.clone(), waits))
            })
            .min_by_key(|(at, ..)| *at);
        if let Some((at, chat, waits)) = due {
            let engine = engine.clone();
            let wait = tokio::task::spawn_local(async move {
                until(at).await;
                if waits {
                    // Hours later the streamer may have gone live: changes wait until they are done.
                    crate::core::recover::off_air().await;
                }
                // Another chat is at work: its end comes back here.
                let busy = with_existing(|assistant| {
                    assistant.timer = None;
                    assistant.turn.is_some()
                });
                if busy != Some(false) {
                    return;
                }
                if let Err(error) = turn::go_on(&engine, &chat, true) {
                    hold(&engine, &chat, &error);
                }
            });
            assistant.timer = Some(wait.abort_handle());
        }
    });
}

/// Waits for a moment of the clock. In short parts: a computer that slept meanwhile isn't hours late.
async fn until(at: u64) {
    loop {
        let left = at.saturating_sub(crate::fmt::now_ms());
        if left == 0 {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(left.min(60_000))).await;
    }
}

/// It couldn't even start (the agent was removed meanwhile): the streamer decides.
fn hold(engine: &Rc<Engine>, id: &str, error: &str) {
    with_existing(|assistant| {
        if let Some(parked) = assistant.session(id).and_then(|chat| chat.parked.as_mut()) {
            parked.at = None;
            parked.said = error.to_owned();
        }
        assistant.changed();
        store::save(assistant);
    });
    schedule(engine);
}

/// At start: a chat that was cut off goes on. Nothing is read or made when none was.
pub fn resume_at_start(engine: &Rc<Engine>) {
    if enabled(engine) && store::going() {
        with(engine, |_| ());
        schedule(engine);
    }
}

/// Lets a waiting chat be: it keeps what it has and does nothing by itself.
pub(super) fn let_be(assistant: &mut Assistant, id: &str) {
    let waited = assistant.session(id).is_some_and(|chat| {
        chat.held = !chat.queued.is_empty();
        chat.seq += 1;
        chat.parked.take().is_some()
    });
    if waited {
        work::close(assistant, id, "", "stopped", "");
    }
}

/// What the agent is told when it goes on with a request.
pub(super) fn prompt(chat: &Session, request: &Request) -> String {
    let mut text = String::from(
        "Your work on the request below was cut off before you finished. Go on from where it stopped, without \
         repeating what you already said.",
    );
    let open: Vec<&str> = chat
        .entries
        .iter()
        .rev()
        .take_while(|entry| entry["kind"] != "user")
        .filter(|entry| entry["kind"] == "tool" && entry["state"] == "unknown")
        .filter_map(|entry| entry["title"].as_str())
        .collect();
    if !open.is_empty() {
        text.push_str(" These calls were under way and may or may not have taken effect: ");
        text.push_str(&open.join("; "));
        text.push('.');
    }
    text.push_str(" Check what already exists before creating or running anything again.\n");
    text.push_str(&request.text);
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A local date and time as Unix seconds.
    fn at(year: i64, month: i64, day: i64, hour: i64, minute: i64) -> i64 {
        crate::fmt::from_local(crate::fmt::days_from_civil(year, month, day) * 86_400 + hour * 3_600 + minute * 60)
    }

    #[test]
    fn what_agents_say_is_understood() {
        let now = at(2026, 12, 23, 15, 0);
        let why = |said: &str| read_failure(said, now).0;
        for (said, expected) in [
            ("You've hit your 5-hour limit · resets 4:40pm (America/Sao_Paulo)", Why::Limit),
            ("You've hit your usage limit. Upgrade to Pro or try again at 3:45 PM.", Why::Limit),
            ("Claude AI usage limit reached|1798050000", Why::Limit),
            ("You exceeded your current quota, please check your plan and billing details. Please retry in 34.2s.", Why::Limit),
            ("You've hit your usage limit.", Why::Limit),
            ("Fable 5.2 requires usage credits. Switch to another model, or manage usage credits at https://claude.ai/settings/usage, to continue.", Why::Person),
            ("You've hit your monthly spend limit", Why::Person),
            ("Quota exceeded. Check your plan and billing details.", Why::Person),
            ("Not logged in · Please run /login", Why::Person),
            ("Failed to authenticate. API Error: 401", Why::Person),
            ("exceeded retry limit, last status: 401 Unauthorized", Why::Person),
            ("Authentication required", Why::Person),
            ("/usr/bin/agent: No such file or directory (os error 2)", Why::Person),
            ("Can't reach the API server — check your internet or DNS (ENOTFOUND)", Why::Connection),
            ("Connection dropped (ECONNRESET)", Why::Connection),
            ("API Error: 529 Overloaded", Why::Connection),
            ("stream disconnected before completion: error sending request", Why::Connection),
            ("exceeded retry limit, last status: 429 Too Many Requests", Why::Connection),
            ("Selected model is at capacity. Please try a different model.", Why::Connection),
            ("/usr/bin/claude ended (signal: 9 (SIGKILL))", Why::Connection),
            ("No conversation found with session ID: 1f", Why::Conversation),
            ("no rollout found for thread id 1f", Why::Conversation),
            ("Prompt is too long", Why::Conversation),
            ("Codex ran out of room in the model's context window. Start a new thread.", Why::Conversation),
            ("error_max_turns", Why::Unknown),
        ] {
            assert_eq!(why(said), expected, "{said}");
        }
    }

    #[test]
    fn the_end_of_a_limit_is_found_however_it_is_said() {
        let now = at(2026, 12, 23, 15, 0);
        let end = |said: &str| ends_at(&said.to_lowercase(), now);
        for (said, expected) in [
            ("resets 4:40pm (America/Sao_Paulo)", at(2026, 12, 23, 16, 40)),
            ("resets 5pm (America/Sao_Paulo)", at(2026, 12, 23, 17, 0)),
            // Already past today: tomorrow's.
            ("resets 2am (America/Sao_Paulo)", at(2026, 12, 24, 2, 0)),
            ("resets 12am", at(2026, 12, 24, 0, 0)),
            // A minute ago: over.
            ("resets 2:59pm", at(2026, 12, 23, 14, 59)),
            ("resets Jan 2, 8pm (America/Sao_Paulo)", at(2027, 1, 2, 20, 0)),
            ("Try again at 3:45 PM.", at(2026, 12, 23, 15, 45)),
            ("or try again at Dec 25th, 2026 3:45 PM.", at(2026, 12, 25, 15, 45)),
            ("try again at 21:30", at(2026, 12, 23, 21, 30)),
            (
                "try again in 3 days 2 hours 5 minutes.",
                now + 3 * 86_400 + 2 * 3_600 + 300,
            ),
            ("Please retry in 34.2s.", now + 35),
            ("Please try again in 1h2m3s", now + 3_723),
            ("usage limit reached|1798050000", 1_798_050_000),
        ] {
            assert_eq!(end(said), Some(expected), "{said}");
        }
        for said in [
            "try again later",
            "resets soon",
            "try again at 5",
            "resets",
            "try again in a while",
        ] {
            assert_eq!(end(said), None, "{said}");
        }
    }

    #[test]
    fn what_passes_is_tried_again_and_what_needs_a_person_is_not() {
        let now = 1_800_000_000_000;
        let secs = 1_800_000_000;
        let luck = |tries| Luck {
            tries,
            ..Luck::default()
        };
        let after = |next| match next {
            Next::At(at) => Some((at - now) / 1_000),
            _ => None,
        };
        let waits: Vec<_> = (1..=7)
            .map(|n| after(next(Why::Connection, None, luck(n), now)))
            .collect();
        assert_eq!(waits, [3, 10, 30, 60, 120, 300, 300].map(Some));
        assert_eq!(next(Why::Connection, None, luck(TRIES + 1), now), Next::Hold);
        assert_eq!(next(Why::Person, None, luck(1), now), Next::Over);
        assert_eq!(after(next(Why::Limit, Some(secs + 3_600), luck(1), now)), Some(3_645));
        assert_eq!(after(next(Why::Limit, Some(secs - 5), luck(1), now)), Some(45));
        assert_eq!(after(next(Why::Limit, None, luck(1), now)), Some(900));
        assert_eq!(after(next(Why::Limit, None, luck(4), now)), Some(3_600));
        // A weekly limit days away: the streamer decides whether it still matters.
        assert_eq!(next(Why::Limit, Some(secs + 3 * 86_400), luck(1), now), Next::Hold);
        assert_eq!(next(Why::Unknown, None, luck(3), now), Next::Over);
        // It moves on a little each time, but never without end.
        let tired = Luck {
            tries: 1,
            went_on: GOES,
            restarts: 0,
        };
        assert_eq!(next(Why::Connection, None, tired, now), Next::Hold);
    }
}

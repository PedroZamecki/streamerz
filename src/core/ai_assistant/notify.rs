//! What the assistant is doing in one word, for the button and the chat, and the short sounds that say
//! it finished, stopped or needs an answer.

use super::*;

/// How a turn ended, shown until the chat is looked at.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Outcome {
    Done,
    Failed(String),
}

/// The status of the assistant for the window's button: null while it is off.
pub fn status(engine: &Rc<Engine>) -> Value {
    if !enabled(engine) {
        return Value::Null;
    }
    with_existing(|assistant| of(assistant)).unwrap_or_else(|| said("idle", "", Value::Null))
}

fn said(state: &str, detail: &str, since: Value) -> Value {
    let text = match state {
        "working" => tr("ai.status.working"),
        "asking" => tr("ai.status.asking"),
        "done" => tr("ai.status.done"),
        "failed" => tr("ai.status.failed"),
        "waiting" => tr("ai.status.waiting"),
        _ => tr("ai.status.idle"),
    };
    json!({"state": state, "text": text, "detail": detail, "since": since})
}

pub(super) fn of(assistant: &Assistant) -> Value {
    let Some(turn) = &assistant.turn else {
        return match &assistant.outcome {
            Some(Outcome::Done) => said("done", "", Value::Null),
            Some(Outcome::Failed(why)) => said("failed", why, Value::Null),
            // It goes on by itself: nothing to look at, but it isn't over either.
            None if assistant.sessions.iter().any(Session::waits) => said("waiting", "", Value::Null),
            None => said("idle", "", Value::Null),
        };
    };
    let chat = assistant.sessions.iter().find(|chat| chat.id == turn.session);
    let entries = || chat.into_iter().flat_map(|chat| chat.entries.iter().rev());
    if let Some(pending) = turn.pending.first() {
        let what = entries()
            .find(|entry| entry["id"] == pending.entry.as_str())
            .and_then(|entry| entry["operation"].as_str());
        return said("asking", what.unwrap_or_default(), turn.since.into());
    }
    let doing = chat
        .and_then(|chat| running(chat, &turn.id))
        .and_then(|entry| entry["title"].as_str());
    said("working", doing.unwrap_or_default(), turn.since.into())
}

/// The call of a turn that runs right now.
pub(super) fn running<'a>(chat: &'a Session, turn: &str) -> Option<&'a Value> {
    chat.entries
        .iter()
        .rev()
        .take_while(|entry| entry["turnId"] == turn)
        .find(|entry| entry["kind"] == "tool" && entry["state"] == "running")
}

/// Seconds without a sign of life before an agent is let go and started again. Claude tells of every step.
pub(super) fn gone_after(agent: &str) -> u64 {
    if agent == "claude" {
        300
    } else {
        900
    }
}

/// Seconds without a sign of life before the chat says so, and before it says the agent may be stuck.
/// Codex tells nothing while it thinks, so it gets longer.
fn patience(agent: &str) -> (u64, u64) {
    if agent == "codex" {
        (60, 240)
    } else {
        (20, 90)
    }
}

/// What the running turn is doing right now, for the line at the end of the chat: null without one.
/// Times are the clock's, in milliseconds.
pub(super) fn live(assistant: &Assistant) -> Value {
    let Some(turn) = &assistant.turn else {
        return Value::Null;
    };
    let chat = assistant.sessions.iter().find(|chat| chat.id == turn.session);
    let agent = chat.map(|chat| chat.agent.as_str()).unwrap_or_default();
    let running = chat.and_then(|chat| running(chat, &turn.id));
    let (quiet, stuck) = patience(agent);
    let (phase, text) = if turn.stopping {
        ("stopping", tr("ai.live.stopping").to_owned())
    } else if !turn.pending.is_empty() {
        ("asking", tr("ai.status.asking").to_owned())
    } else if let Some(tool) = running {
        ("tool", tool["title"].as_str().unwrap_or_default().to_owned())
    } else {
        match &turn.phase {
            Phase::Starting => ("starting", tr("ai.live.starting").to_owned()),
            Phase::Waiting => ("waiting", tr("ai.live.waiting").to_owned()),
            Phase::Thinking => ("thinking", tr("ai.live.thinking").to_owned()),
            Phase::Writing => ("writing", tr("ai.live.writing").to_owned()),
            Phase::Preparing(tool, size) => {
                let tool = gate::what_it_does(tool, &Value::Null);
                let text = trf("ai.live.preparing", &[("tool", &tool)]);
                // A page or an overlay is written for a while: how much there is shows it moves.
                let size = (*size >= 1024).then(|| format!(" ({} KB)", size / 1024));
                ("preparing", format!("{text}{}", size.unwrap_or_default()))
            }
            Phase::Retrying(attempt, 0) => ("retrying", trf("ai.live.retrying", &[("n", &attempt.to_string())])),
            Phase::Retrying(attempt, of) => (
                "retrying",
                trf(
                    "ai.live.retrying_of",
                    &[("n", &attempt.to_string()), ("of", &of.to_string())],
                ),
            ),
        }
    };
    json!({"phase": phase, "text": text, "since": turn.since, "phaseSince": turn.phase_since, "heard": turn.heard,
        "steps": turn.calls.len(), "quietAfter": quiet, "stuckAfter": stuck})
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Sound {
    Done,
    Asks,
    Stopped,
}

thread_local! {
    /// The window is the one the streamer is using: it shows by itself what a notification would say.
    static IN_USE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The window says when it becomes the one in use, and when not.
pub(super) fn in_use(on: bool) {
    IN_USE.set(on);
}

/// Tells the streamer of a moment that concerns them: a sound, and a notification while they are elsewhere.
pub(super) fn tell(engine: &Rc<Engine>, sound: Sound) {
    let settings = engine.config().ai_assistant.clone();
    say(settings.sounds, sound);
    if cfg!(test) || !settings.notify || crate::host::attached() && IN_USE.get() {
        return;
    }
    let about = with_existing(|assistant| {
        let now = of(assistant);
        let chat = assistant.last.clone();
        let title = chat.and_then(|id| assistant.session(&id).map(|chat| chat.title.clone()));
        (
            now["text"].as_str().unwrap_or_default().to_owned(),
            title,
            now["detail"].as_str().unwrap_or_default().to_owned(),
        )
    });
    if let Some((state, title, detail)) = about {
        let title = title.unwrap_or_default();
        let text = if detail.is_empty() {
            title
        } else {
            format!("{title}\n{detail}")
        };
        crate::notify::clickable(&format!("Ask AI: {state}"), &text, crate::host::show);
    }
}

/// Plays one on the monitor output (the streamer hears it, the stream doesn't when that is another
/// device), unless the sounds are off.
fn say(on: bool, sound: Sound) {
    if !on {
        return;
    }
    #[cfg(test)]
    PLAYED.with_borrow_mut(|played| played.push(sound));
    #[cfg(not(test))]
    {
        let id = match sound {
            Sound::Done => "ai-done",
            Sound::Asks => "ai-asks",
            Sound::Stopped => "ai-stopped",
        };
        let started = crate::sound::pack::file(id).and_then(|file| crate::sound::play(&file, "Ask AI", "Monitor", 0.6));
        if let Err(error) = started {
            crate::say(format!("The assistant's sound didn't play: {error}"));
        }
    }
}

#[cfg(test)]
thread_local! {
    pub(super) static PLAYED: RefCell<Vec<Sound>> = const { RefCell::new(Vec::new()) };
}

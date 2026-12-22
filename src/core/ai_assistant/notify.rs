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
        _ => tr("ai.status.idle"),
    };
    json!({"state": state, "text": text, "detail": detail, "since": since})
}

pub(super) fn of(assistant: &Assistant) -> Value {
    let Some(turn) = &assistant.turn else {
        return match &assistant.outcome {
            Some(Outcome::Done) => said("done", "", Value::Null),
            Some(Outcome::Failed(why)) => said("failed", why, Value::Null),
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
    let doing = entries()
        .take_while(|entry| entry["turnId"] == turn.id.as_str())
        .find(|entry| entry["kind"] == "tool" && entry["state"] == "running")
        .and_then(|entry| entry["title"].as_str());
    said("working", doing.unwrap_or_default(), turn.since.into())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Sound {
    Done,
    Asks,
    Stopped,
}

/// Plays one on the monitor output (the streamer hears it, the stream doesn't when that is another
/// device), unless the sounds are off.
pub(super) fn play(engine: &Rc<Engine>, sound: Sound) {
    let sounds = engine.config().ai_assistant.sounds;
    say(sounds, sound);
}

pub(super) fn say(on: bool, sound: Sound) {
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

//! Questions the agent asks the streamer (`ask_streamer`): shown in the chat with their answers to pick,
//! and the turn waits. Only the window answers.

use super::*;

/// The tool's name: only the assistant is offered it.
pub const TOOL: &str = "ask_streamer";

/// Questions and answers in one go, and the longest text of each.
const QUESTIONS: usize = 4;
const OPTIONS: usize = 6;
const LONG: usize = 300;

fn short(value: &Value) -> String {
    value.as_str().unwrap_or_default().trim().chars().take(LONG).collect()
}

/// The questions as the chat shows them.
fn questions(args: &Value) -> Result<Vec<Value>, String> {
    let asked: Vec<Value> = args["questions"]
        .as_array()
        .into_iter()
        .flatten()
        .take(QUESTIONS)
        .filter(|one| !short(&one["question"]).is_empty())
        .map(|one| {
            let options: Vec<Value> = one["options"]
                .as_array()
                .into_iter()
                .flatten()
                .take(OPTIONS)
                .map(|option| match option {
                    Value::String(_) => json!({"label": short(option), "about": ""}),
                    option => json!({"label": short(&option["label"]), "about": short(&option["about"])}),
                })
                .filter(|option| option["label"] != "")
                .collect();
            json!({"question": short(&one["question"]), "options": options, "multiple": one["multiple"] == true})
        })
        .collect();
    if asked.is_empty() {
        return Err("questions: at least one, each with its question".into());
    }
    Ok(asked)
}

/// Puts the questions in the chat and waits for the answers.
pub(super) async fn ask(engine: &Rc<Engine>, session: &str, card: &str, args: &Value) -> Result<Value, String> {
    let asked = match questions(args) {
        Ok(asked) => asked,
        Err(error) => return Ok(json!({"allow": false, "reason": error})),
    };
    let (send, answer) = tokio::sync::oneshot::channel();
    let shown = with_existing(|assistant| {
        let turn_id = assistant.turn.as_ref()?.id.clone();
        let id = assistant.id("m");
        assistant.push(
            session,
            json!({"id": id, "turnId": turn_id, "at": crate::engine::globals::iso_now(), "kind": "question",
            "operation": asked[0]["question"], "questions": asked, "answers": [], "state": "pending"}),
        );
        if let Some(entry) = assistant.entry(session, card) {
            entry["state"] = "pending".into();
            entry["title"] = tr("ai.question.step").into();
            entry["health"] = health("attention", tr("ai.tool.waiting"), "");
        }
        assistant.turn.as_mut()?.pending.push(Pending {
            entry: id.clone(),
            grant: String::new(),
            how: How::Question(Some(send)),
        });
        store::save(assistant);
        assistant.changed();
        Some(id)
    })
    .flatten();
    if shown.is_none() {
        return Err(tr("ai.gate.stale").into());
    }
    notify::tell(engine, notify::Sound::Asks);
    // Closed without one: the turn was stopped.
    let answers = answer.await.map_err(|_| tr("ai.gate.stale"))?;
    let said: Vec<Value> = asked
        .iter()
        .zip(answers.as_array().into_iter().flatten())
        .map(|(one, answer)| json!({"question": one["question"], "answer": answer}))
        .collect();
    with_existing(|assistant| {
        if let Some(entry) = assistant.entry(session, card) {
            entry["state"] = "done".into();
            entry["health"] = health("up", tr("ai.tool.done"), "");
        }
        if let Some(turn) = assistant.turn.as_mut() {
            turn.heard = crate::fmt::now_ms();
        }
        assistant.changed();
    });
    Ok(json!({"allow": true, "answer": {"answers": said}}))
}

/// The streamer's answers: one per question, a text or a list of the picked ones.
pub(super) fn answer(assistant: &mut Assistant, id: &str, answers: &Value) -> Result<(), String> {
    let turn = assistant.turn.as_mut().ok_or(tr("ai.gate.stale"))?;
    let at = turn
        .pending
        .iter()
        .position(|pending| pending.entry == id)
        .ok_or(tr("ai.gate.stale"))?;
    let session = turn.session.clone();
    let count = assistant
        .entry(&session, id)
        .and_then(|entry| entry["questions"].as_array().map(Vec::len))
        .unwrap_or_default();
    let given = answers
        .as_array()
        .filter(|given| given.len() == count)
        .ok_or("answers: one per question")?;
    let empty = |answer: &Value| match answer {
        Value::String(text) => text.trim().is_empty(),
        Value::Array(list) => list.is_empty(),
        _ => true,
    };
    if given.iter().any(empty) {
        return Err(tr("ai.question.missing").into());
    }
    let turn = assistant.turn.as_mut().ok_or(tr("ai.gate.stale"))?;
    let How::Question(send) = &mut turn.pending[at].how else {
        return Err(tr("ai.gate.stale").into());
    };
    let sent = send.take().is_some_and(|send| send.send(answers.clone()).is_ok());
    turn.pending.remove(at);
    if let Some(entry) = assistant.entry(&session, id) {
        entry["answers"] = answers.clone();
        entry["state"] = if sent { "answered" } else { "expired" }.into();
    }
    store::save(assistant);
    Ok(())
}

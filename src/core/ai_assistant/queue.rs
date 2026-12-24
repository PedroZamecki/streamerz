//! Messages written while the assistant works: they wait in their chat, on disk, and go out one by one as
//! the work before them ends. Stop, or a problem only the streamer can fix, holds them until they say so.

use super::*;

/// Messages that wait in one chat.
const MOST: usize = 10;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Queued {
    pub id: String,
    pub request: Request,
    /// It was sent into the work under way: the agent is told so.
    #[serde(default)]
    pub steer: bool,
}

/// Puts a message in line.
pub(super) fn add(assistant: &mut Assistant, session: &str, request: Request) -> Result<Value, String> {
    let id = assistant.id("q");
    let chat = assistant.session(session).ok_or(tr("ai.chat.gone"))?;
    if chat.queued.len() >= MOST {
        return Err(tr("ai.queue.full").into());
    }
    if chat.entries.is_empty() && chat.queued.is_empty() {
        chat.title = turn::title_of(&request.text);
    }
    chat.updated = crate::engine::globals::iso_now();
    chat.queued.push(Queued {
        id: id.clone(),
        request,
        steer: false,
    });
    chat.seq += 1;
    store::save(assistant);
    assistant.changed();
    Ok(json!({"state": "queued", "sessionId": session, "queuedId": id}))
}

/// The chat whose next message goes out now: the one that just worked first, then the oldest.
pub(super) fn next(assistant: &Assistant) -> Option<String> {
    if assistant.turn.is_some() {
        return None;
    }
    let ready = |chat: &&Session| !chat.queued.is_empty() && !chat.held && chat.parked.is_none();
    let last = assistant.last.as_deref();
    assistant
        .sessions
        .iter()
        .find(|chat| Some(chat.id.as_str()) == last && ready(chat))
        .or_else(|| {
            assistant
                .sessions
                .iter()
                .filter(ready)
                .min_by_key(|chat| chat.updated.clone())
        })
        .map(|chat| chat.id.clone())
}

/// The chat's messages for the window.
pub(super) fn shown(assistant: &Assistant, chat: &Session) -> Value {
    if chat.queued.is_empty() {
        return Value::Null;
    }
    let other = assistant.turn.as_ref().filter(|turn| turn.session != chat.id);
    let other = other.and_then(|turn| assistant.sessions.iter().find(|known| known.id == turn.session));
    let items: Vec<Value> = chat
        .queued
        .iter()
        .map(|one| json!({"id": one.id, "text": one.request.text, "files": one.request.files, "steer": one.steer}))
        .collect();
    json!({"items": items, "held": chat.held, "after": other.map(|chat| chat.title.clone())})
}

/// Sends a waiting message now: into the work under way in its chat, or by starting it.
pub(super) fn send_now(engine: &Rc<Engine>, session: &str, id: &str) -> Result<Value, String> {
    let prompts = with(engine, |assistant| -> Result<Vec<u64>, String> {
        let running = assistant.turn.as_ref().map(|turn| turn.session.clone());
        let chat = assistant.session(session).ok_or(tr("ai.chat.gone"))?;
        let at = chat
            .queued
            .iter()
            .position(|one| one.id == id)
            .ok_or(tr("ai.queue.gone"))?;
        let mut one = chat.queued.remove(at);
        let here = running.as_deref() == Some(session);
        one.steer = here;
        chat.queued.insert(0, one);
        chat.held = false;
        let prompts = match (here, running) {
            (true, _) => {
                let prompts = stop_turn(assistant);
                if let Some(turn) = assistant.turn.as_mut() {
                    turn.redirect = true;
                }
                prompts
            }
            (false, Some(_)) => return Err(tr("ai.queue.other").into()),
            (false, None) => {
                if let Some(chat) = assistant.session(session) {
                    chat.parked = None;
                }
                assistant.last = Some(session.to_owned());
                Vec::new()
            }
        };
        store::save(assistant);
        assistant.changed();
        Ok(prompts)
    })
    .ok_or(tr("ai.off"))??;
    decline(prompts);
    recovery::schedule(engine);
    Ok(json!({"state": "done"}))
}

/// Takes a waiting message out, to change it or drop it.
pub(super) fn take(assistant: &mut Assistant, session: &str, id: &str) -> Result<Value, String> {
    let chat = assistant.session(session).ok_or(tr("ai.chat.gone"))?;
    let at = chat
        .queued
        .iter()
        .position(|one| one.id == id)
        .ok_or(tr("ai.queue.gone"))?;
    let one = chat.queued.remove(at);
    if chat.queued.is_empty() {
        chat.held = false;
    }
    chat.seq += 1;
    Ok(
        json!({"state": "done", "text": one.request.text, "files": one.request.files, "mentions": one.request.mentions,
        "recipe": one.request.recipe}),
    )
}

//! Finding, reading and taking back what is in the chats: the search, one step in full, a whole chat as
//! text, what was typed and not sent, and going back to an earlier message.

use super::*;

/// What was typed and not sent yet.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct Typed {
    pub text: String,
    pub files: Value,
    pub mentions: Value,
    pub recipe: String,
}

impl Typed {
    pub fn is_empty(&self) -> bool {
        self.text.trim().is_empty() && self.files.as_array().is_none_or(Vec::is_empty)
    }
}

/// Keeps what is in the message box, for the chat or for one not started yet.
pub(super) fn keep_draft(assistant: &mut Assistant, value: &Value) {
    let mut text = string(value, "text").to_owned();
    text.truncate(text.floor_char_boundary(MESSAGE));
    let (files, mentions) = (value["files"].clone(), value["mentions"].clone());
    let typed = Typed {
        text,
        files,
        mentions,
        recipe: string(value, "recipe").to_owned(),
    };
    let known = match assistant.session(string(value, "sessionId")) {
        Some(chat) => &mut chat.draft,
        None => &mut assistant.unsent,
    };
    if *known != typed {
        *known = typed;
        store::save(assistant);
    }
}

/// The words of an entry a search looks through.
fn words(entry: &Value) -> &str {
    match entry["kind"].as_str() {
        Some("user") => &entry["text"],
        Some("assistant") => &entry["markdown"],
        Some("tool") => &entry["title"],
        _ => &Value::Null,
    }
    .as_str()
    .unwrap_or_default()
}

/// The part of `text` around byte `at`, on one line.
fn around(text: &str, at: usize) -> String {
    let from = text.floor_char_boundary(at.saturating_sub(40));
    let to = text.ceil_char_boundary((at + 100).min(text.len()));
    let line = text[from..to].split_whitespace().collect::<Vec<_>>().join(" ");
    let (start, end) = (
        if from > 0 { "..." } else { "" },
        if to < text.len() { "..." } else { "" },
    );
    format!("{start}{line}{end}")
}

/// Chats with these words in their title or in what was said, newest first, each with where.
pub(super) fn find(assistant: &Assistant, query: &str) -> Value {
    let query = query.trim().to_lowercase();
    let found: Vec<Value> = assistant
        .sessions
        .iter()
        .rev()
        .filter_map(|chat| {
            let snippet = chat.entries.iter().rev().find_map(|entry| {
                let text = words(entry);
                // Lower case can be of another length: then the start is close enough.
                text.to_lowercase()
                    .find(&query)
                    .map(|at| around(text, at.min(text.len())))
            });
            let titled = chat.title.to_lowercase().contains(&query);
            (titled || snippet.is_some()).then(|| json!({"id": chat.id, "snippet": snippet.unwrap_or_default()}))
        })
        .collect();
    json!({"state": "done", "query": query, "chats": found})
}

/// One step in full: what it was called with, and what it answered.
pub(super) fn step(assistant: &mut Assistant, session: &str, id: &str) -> Result<Value, String> {
    let entry = assistant.entry(session, id).ok_or(tr("ai.chat.gone"))?;
    let result = entry["result"][0]["value"].as_str().unwrap_or_default();
    Ok(
        json!({"state": "done", "entryId": id, "tool": entry["name"], "args": entry["args"], "result": result,
        "truncated": entry["truncated"], "reason": entry["health"]["reason"]}),
    )
}

/// The whole chat as Markdown.
pub(super) fn text_of(chat: &Session, agent: &str) -> String {
    let mut out = format!("# {}\n", chat.title);
    for entry in &chat.entries {
        match entry["kind"].as_str() {
            Some("user") => out.push_str(&format!("\n**{}**\n\n{}\n", tr("ai.copy.you"), words(entry))),
            Some("assistant") if !words(entry).is_empty() => {
                out.push_str(&format!("\n**{agent}**\n\n{}\n", words(entry).trim()));
            }
            Some("tool") => out.push_str(&format!("\n- {}", words(entry))),
            Some("end") => {
                for change in entry["changes"].as_array().into_iter().flatten() {
                    let what = crate::i18n::lookup(&format!("ai.end.{}", change["what"].as_str().unwrap_or_default()));
                    out.push_str(&format!(
                        "\n- {}: {}",
                        what.unwrap_or_default(),
                        change["name"].as_str().unwrap_or_default()
                    ));
                }
                out.push('\n');
            }
            _ => {}
        }
    }
    out
}

/// Takes the chat back to before one of the streamer's messages. What was changed since stays, and the
/// agent, which starts anew from what is left, is told so.
pub(super) fn rewind(assistant: &mut Assistant, session: &str, entry: &str) -> Result<(), String> {
    if assistant.turn.as_ref().is_some_and(|turn| turn.session == session) {
        return Err(tr("ai.send.busy").into());
    }
    let chat = assistant.session(session).ok_or(tr("ai.chat.gone"))?;
    let at = chat
        .entries
        .iter()
        .position(|known| known["id"] == entry && known["kind"] == "user")
        .ok_or(tr("ai.chat.gone"))?;
    let gone: Vec<Value> = chat.entries.split_off(at).into();
    let mut left: Vec<&str> = gone
        .iter()
        .flat_map(|entry| entry["changes"].as_array().into_iter().flatten())
        .chain(&chat.work.changes)
        .filter(|change| change["state"] != "undone")
        .filter_map(|change| change["name"].as_str())
        .collect();
    left.dedup();
    if !left.is_empty() {
        chat.news.push(format!(
            "The streamer went back to this message and asks again. What you had already done stays done: {}.",
            left.join(", ")
        ));
    }
    chat.provider = None;
    chat.page = None;
    chat.parked = None;
    chat.request = None;
    chat.cut = false;
    chat.error = None;
    chat.work = Default::default();
    chat.seq += 1;
    Ok(())
}

/// What the message box can name with `@`: the streamer's own things, best match first.
pub(super) fn items(engine: &Rc<Engine>, query: &str) -> Value {
    const MOST: usize = 8;
    let config = engine.config();
    let mut all: Vec<(&str, String, String, String)> = Vec::new();
    for action in &config.actions.actions {
        all.push(("action", action.id.clone(), action.name.clone(), action.group.clone()));
    }
    let text =
        |item: &crate::model::Obj, key: &str| item.get(key).and_then(Value::as_str).unwrap_or_default().to_owned();
    for (kind, list) in [
        ("command", &config.commands),
        ("timer", &config.timers),
        ("queue", &config.actions.queues),
    ] {
        all.extend(
            list.iter()
                .map(|item| (kind, text(item, "id"), text(item, "name"), text(item, "group"))),
        );
    }
    for name in crate::groups::all(&config) {
        if crate::groups::has_overlay(&config, &name) {
            all.push(("overlay", name.clone(), name, String::new()));
        }
    }
    drop(config);
    for (kind, list) in [("scene", "obs.scenes"), ("source", "obs.sources")] {
        all.extend(
            crate::catalog::get(list)
                .into_iter()
                .map(|(_, name)| (kind, name.clone(), name, "OBS".to_owned())),
        );
    }
    let query = query.trim().to_lowercase();
    let mut ranked: Vec<_> = all
        .into_iter()
        .filter(|(_, _, name, _)| !name.is_empty())
        .filter_map(|one| Some((super::super::command_palette::closeness(&query, &one.2)?, one)))
        .collect();
    ranked.sort_by(|(a, x), (b, y)| a.cmp(b).then_with(|| x.2.to_lowercase().cmp(&y.2.to_lowercase())));
    let items: Vec<Value> = ranked
        .into_iter()
        .take(MOST)
        .map(|(_, (kind, id, name, detail))| {
            json!({"kind": kind, "id": id, "name": name, "detail": detail,
            "label": crate::i18n::lookup(&format!("ai.item.{kind}")).unwrap_or_default()})
        })
        .collect();
    json!({"state": "done", "query": query, "items": items})
}

/// The things a message names, for the agent.
pub(super) fn named(mentions: &Value) -> String {
    let lines: Vec<String> = mentions
        .as_array()
        .into_iter()
        .flatten()
        .take(20)
        .map(|item| {
            format!(
                "- @{} is the {} with id {}",
                string(item, "name"),
                string(item, "kind"),
                string(item, "id")
            )
        })
        .collect();
    if lines.is_empty() {
        String::new()
    } else {
        format!("The streamer names these of their own:\n{}\n\n", lines.join("\n"))
    }
}

//! What a turn's calls may do: let through, asked, or refused, by what the tool does and how far the
//! chat's permission goes.

use super::super::prompts::{self, Agreed};
use super::*;
use crate::core::mcp_tools::{self, Class};

/// A name of the tools' in plain words: `create_chat_command` is "Create chat command", `dryRun` is
/// "Dry run", and an operation says what it does first (`scene.create` is "Create scene").
fn plain(name: &str) -> String {
    let (thing, verb) = name.split_once('.').unwrap_or(("", name));
    let mut text = String::new();
    for letter in [verb, " ", thing].concat().trim_end().chars() {
        match letter {
            '_' | '.' | '-' => text.push(' '),
            upper if upper.is_ascii_uppercase() && text.ends_with(|c: char| c.is_ascii_lowercase()) => {
                text.push(' ');
                text.push(upper.to_ascii_lowercase());
            }
            other => text.push(other),
        }
    }
    let words: Vec<&str> = text
        .split(' ')
        .map(|word| match word {
            "obs" => "OBS",
            "id" => "ID",
            "url" => "URL",
            "json" => "JSON",
            word => word,
        })
        .collect();
    let text = words.join(" ");
    let mut letters = text.chars();
    let first = letters.next().map(|letter| letter.to_ascii_uppercase());
    first.into_iter().chain(letters).collect()
}

/// A value of a call as a person reads it: a list of plain values with commas, the rest as it is.
fn shown(value: &Value) -> Value {
    let words: Option<Vec<String>> = value.as_array().and_then(|list| {
        list.iter()
            .map(|item| match item {
                Value::String(text) => Some(text.clone()),
                Value::Number(_) | Value::Bool(_) => Some(item.to_string()),
                _ => None,
            })
            .collect()
    });
    match (words, value) {
        (Some(words), _) => words.join(", ").into(),
        (None, Value::Object(_) | Value::Array(_)) => serde_json::to_string_pretty(value).unwrap_or_default().into(),
        _ => value.clone(),
    }
}

/// A tool call as the streamer reads it in a question: the operation it runs (`stream_action`'s
/// `action`, `connection`'s too) and what it is about, so "Allow stream_action?" becomes
/// "Allow Create scene: BRB?".
pub(super) fn what_it_does(name: &str, args: &Value) -> String {
    let op = ["action", "op", "operation"]
        .iter()
        .find_map(|key| args[*key].as_str().filter(|text| !text.is_empty()));
    let mut about: Vec<&str> = Vec::new();
    for key in ["name", "overlay", "scene", "title", "kind"] {
        let found = args[key].as_str().or_else(|| args["value"][key].as_str());
        if let Some(found) = found.filter(|text| !text.is_empty() && !about.contains(text)) {
            about.push(found);
        }
    }
    let mut text = plain(op.unwrap_or(name));
    if !about.is_empty() {
        text.push_str(": ");
        text.extend(about[..about.len().min(2)].join(", ").chars().take(80));
    }
    text
}

/// The redacted arguments of a tool call as labelled fields, and a one-line summary.
fn args_of(args: &Value) -> (Vec<Value>, String) {
    let mut args = args.clone();
    let mut withheld = 0;
    ai_context::redact(&mut args, &mut withheld);
    let fields = args
        .as_object()
        .into_iter()
        .flatten()
        .map(|(key, value)| json!({"key": key, "label": plain(key), "value": shown(value), "dirty": false}))
        .collect();
    let mut summary = args.to_string();
    if summary == "{}" || summary == "null" {
        summary.clear();
    }
    if summary.len() > 120 {
        let mut end = 117;
        while !summary.is_char_boundary(end) {
            end -= 1;
        }
        summary.truncate(end);
        summary.push_str("...");
    }
    (fields, summary)
}

pub(super) fn tool_entry(assistant: &mut Assistant, turn: &str, call: &str, name: &str, args: &Value) -> Value {
    let (fields, summary) = args_of(args);
    json!({"id": assistant.id("m"), "turnId": turn, "at": crate::engine::globals::iso_now(), "kind": "tool",
        "callId": call, "name": name, "title": what_it_does(name, args), "argsSummary": summary, "resultSummary": "", "args": fields, "result": [],
        "state": "running", "health": health("busy", tr("ai.tool.running"), ""), "truncated": false})
}

/// What "Always allow" allows: the tool, and the operation it runs when it has several.
fn grant(name: &str, args: &Value) -> String {
    match ["action", "op"]
        .iter()
        .find_map(|key| args[*key].as_str().filter(|op| !op.is_empty()))
    {
        Some(op) => format!("{name} {op}"),
        None => name.to_owned(),
    }
}

/// A request the running turn's own MCP server makes for a call let through: who agreed to it, so what
/// it runs doesn't ask the same again.
pub fn approved(req: &Value) -> Option<Agreed> {
    let (token, call) = (req["assistantToken"].as_str()?, req["assistantCall"].as_str()?);
    with_existing(|assistant| {
        let turn = assistant
            .turn
            .as_ref()
            .filter(|turn| !token.is_empty() && turn.token == token && !turn.stopping)?;
        turn.open.iter().find(|(id, _)| id == call).map(|(_, agreed)| *agreed)
    })
    .flatten()
}

/// A call is let through.
fn open(call: &str, agreed: Agreed) {
    with_existing(|assistant| {
        if let Some(turn) = assistant.turn.as_mut() {
            turn.open.push((call.to_owned(), agreed));
        }
    });
}

/// A call the agent wants to make, by the broker: let through, asked, or refused. The turn's token says
/// it comes from the running turn's own MCP server.
pub async fn gate(engine: &Rc<Engine>, token: &str, name: &str, args: &Value) -> Result<Value, String> {
    let class = mcp_tools::classify(name, args);
    let asked_for = grant(name, args);
    let (mode, granted) = with(engine, |assistant| {
        let turn = assistant
            .turn
            .as_ref()
            .filter(|turn| !token.is_empty() && turn.token == token && !turn.stopping)?;
        let session = turn.session.clone();
        assistant
            .session(&session)
            .map(|chat| (chat.mode, chat.grants.contains(&asked_for)))
    })
    .flatten()
    .ok_or(tr("ai.gate.stale"))?;
    // The tool card for this call: the agent's own, when it told of it, else a new one.
    let card = with(engine, |assistant| {
        let turn = assistant.turn.as_ref()?;
        let (session, turn_id) = (turn.session.clone(), turn.id.clone());
        let linked: Vec<String> = turn.calls.iter().map(|(_, entry)| entry.clone()).collect();
        let found = assistant.session(&session).and_then(|chat| {
            chat.entries
                .iter()
                .rev()
                .find(|e| {
                    e["kind"] == "tool"
                        && e["name"] == name
                        && e["state"] == "running"
                        && linked.iter().any(|l| e["id"] == l.as_str())
                        && e["broker"].is_null()
                })
                .and_then(|e| e["id"].as_str().map(str::to_owned))
        });
        let id = match found {
            Some(id) => id,
            None => {
                let call = assistant.id("call");
                let entry = tool_entry(assistant, &turn_id, &call, name, args);
                let id = entry["id"].as_str().unwrap_or_default().to_owned();
                assistant.push(&session, entry);
                id
            }
        };
        let call = assistant.id("b");
        if let Some(entry) = assistant.entry(&session, &id) {
            entry["broker"] = call.clone().into();
        }
        assistant.changed();
        Some((session, id, call))
    })
    .flatten()
    .ok_or(tr("ai.gate.stale"))?;
    let (session, entry, call) = card;
    if name == ask::TOOL {
        return ask::ask(engine, &session, &entry, args).await;
    }
    // While it plans, nothing changes: whatever would is part of the plan instead.
    let class = match class {
        Class::Review | Class::Always if mode == Mode::Plan => Class::Refuse(PLANNING),
        class => class,
    };
    let allow = |reason: &str| json!({"allow": true, "callId": call, "reason": reason});
    let review = match class {
        Class::Allow => return Ok(allow("")),
        Class::Refuse(reason) => {
            with_existing(|assistant| {
                if let Some(e) = assistant.entry(&session, &entry) {
                    if reason == PLANNING {
                        e["state"] = "done".into();
                        e["health"] = health("standby", tr("ai.tool.planned"), "");
                        e["resultSummary"] = tr("ai.tool.planned").into();
                    } else {
                        e["state"] = "error".into();
                        e["health"] = health("down", tr("ai.tool.refused"), reason);
                        e["resultSummary"] = reason.into();
                    }
                }
                assistant.changed();
            });
            return Ok(json!({"allow": false, "reason": reason}));
        }
        Class::Review => mode == Mode::Confirm && !granted,
        Class::Always => mode != Mode::Full && !granted,
    };
    let reversible = class == Class::Review;
    if !review {
        note_edit(engine, &call, name, args);
        // "Never asks" covers what the call itself would ask; an operation allowed here covers only itself.
        open(
            &call,
            if mode == Mode::Full {
                Agreed::ToAll
            } else {
                Agreed::ToThis
            },
        );
        return Ok(allow("applied directly"));
    }
    // Asked: a card in the chat and the core's own question, answered only from the window.
    let (fields, summary) = args_of(args);
    let effect = mcp_tools::effect(name);
    let operation = trf("ai.confirm.operation", &[("tool", &what_it_does(name, args))]);
    let rows: Vec<Value> = fields
        .iter()
        .map(|field| json!({"icon": "braces", "label": field["label"], "detail": field["value"].as_str().map(str::to_owned).unwrap_or_else(|| field["value"].to_string())}))
        .collect();
    let mut effects = vec![crate::i18n::lookup(&format!("ai.effect.{}", effect.id()))
        .unwrap_or_default()
        .to_owned()];
    if !reversible {
        effects.push(tr("ai.tool.no_undo").to_owned());
    }
    // `inChat`: the window shows the card in the chat instead of a dialog.
    let report = prompts::Report {
        title: operation.clone(),
        text: format!("{}\n{}", tr("ai.confirm.about"), effects.join(" ")),
        groups: vec![json!({"title": tr("ai.confirm.arguments"), "rows": rows, "inChat": true})],
        yes: tr("ai.confirm.allow").to_owned(),
        blocked: false,
    };
    let (prompt, answer) = prompts::report_private(report);
    let card = with_existing(|assistant| {
        let turn = assistant.turn.as_ref()?;
        let turn_id = turn.id.clone();
        let id = assistant.id("m");
        assistant.push(
            &session,
            json!({"id": id, "turnId": turn_id, "at": crate::engine::globals::iso_now(),
            "kind": "confirmation", "callId": call, "promptId": prompt, "operation": what_it_does(name, args), "target": name,
            "fields": fields.iter().map(|field| json!({"label": field["label"], "value": field["value"]})).collect::<Vec<_>>(),
            "after": summary, "effects": effects, "reversible": reversible, "state": "pending"}),
        );
        if let Some(e) = assistant.entry(&session, &entry) {
            e["state"] = "pending".into();
            e["health"] = health("attention", tr("ai.tool.waiting"), "");
        }
        if let Some(turn) = assistant.turn.as_mut() {
            turn.pending.push(Pending {
                entry: id.clone(),
                grant: asked_for.clone(),
                how: How::Prompt(prompt),
            });
        }
        assistant.changed();
        Some(id)
    })
    .flatten();
    let Some(card) = card else {
        let _ = prompts::answer(prompt, json!(false));
        return Ok(json!({"allow": false, "reason": tr("ai.gate.stale")}));
    };
    notify::tell(engine, notify::Sound::Asks);
    let approved = answer.await.unwrap_or(false);
    let mut reason = None;
    // Still the same turn and the same token: an answer to a stopped turn does nothing.
    let current = with_existing(|assistant| {
        let current = assistant
            .turn
            .as_ref()
            .is_some_and(|turn| turn.token == token && !turn.stopping);
        if let Some(turn) = assistant.turn.as_mut() {
            turn.pending.retain(|pending| pending.prompt() != Some(prompt));
            reason = turn
                .reasons
                .iter()
                .find(|(id, _)| *id == prompt)
                .map(|(_, said)| said.clone());
        }
        let approved = approved && current;
        if let Some(e) = assistant.entry(&session, &card) {
            e["state"] = if approved { "approved" } else { "declined" }.into();
            e["reason"] = reason.clone().into();
        }
        if let Some(e) = assistant.entry(&session, &entry) {
            e["state"] = if approved { "running" } else { "error" }.into();
            e["health"] = if approved {
                health("busy", tr("ai.tool.running"), "")
            } else {
                health("standby", tr("ai.tool.declined"), "")
            };
        }
        assistant.changed();
        approved
    })
    .unwrap_or(false);
    if !current {
        let reason = match reason {
            Some(said) => format!("declined by the streamer, who said: {said}"),
            None => "declined by the streamer".to_owned(),
        };
        return Ok(json!({"allow": false, "reason": reason}));
    }
    note_edit(engine, &call, name, args);
    open(&call, Agreed::ToThis);
    Ok(allow(""))
}

/// Why a change is refused while the chat only plans.
const PLANNING: &str = "this chat is planning: nothing changes until the streamer has read the plan. Put this \
step in the plan and go on";

/// Remembers the setup before a call runs, to tell afterwards what it changed.
fn note_edit(engine: &Rc<Engine>, call: &str, name: &str, args: &Value) {
    let before = work::before(engine, args);
    with_existing(|assistant| {
        if let Some(turn) = assistant.turn.as_mut() {
            turn.edits.push(work::Edit {
                call: call.to_owned(),
                tool: name.to_owned(),
                before,
            });
        }
    });
}

/// The broker says how a call it let through ended.
pub fn done(engine: &Rc<Engine>, token: &str, call: &str, ok: bool, summary: &str) -> Result<Value, String> {
    with(engine, |assistant| {
        let turn = assistant
            .turn
            .as_mut()
            .filter(|turn| turn.token == token)
            .ok_or(tr("ai.gate.stale"))?;
        let session = turn.session.clone();
        turn.open.retain(|(id, _)| id != call);
        let edit = turn
            .edits
            .iter()
            .position(|edit| edit.call == call)
            .map(|at| turn.edits.remove(at));
        let entry = assistant.session(&session).and_then(|chat| {
            chat.entries.iter_mut().find(|e| e["broker"] == call).map(|e| {
                if e["state"] == "running" {
                    e["state"] = if ok { "done" } else { "error" }.into();
                    e["health"] = if ok {
                        health("up", tr("ai.tool.done"), "")
                    } else {
                        health("down", tr("ai.tool.failed"), "")
                    };
                }
                if e["resultSummary"] == "" {
                    e["resultSummary"] = results::readable(summary).1.into();
                }
                e["title"].as_str().unwrap_or_default().to_owned()
            })
        });
        if let Some(edit) = edit.filter(|_| ok) {
            let title = entry.unwrap_or_else(|| summary.to_owned());
            work::note(assistant, &engine.config(), &session, &edit, &title);
            // What it made is on disk before it goes on: a crash still knows how to take it back.
            store::save(assistant);
        }
        assistant.changed();
        Ok(json!({"recorded": true}))
    })
    .ok_or(tr("ai.off"))?
}

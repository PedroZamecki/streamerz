//! The models an agent can chat with, so the streamer can pick one. Read from what the agent keeps on
//! disk, or told by the agent itself when it is asked: nothing is started to draw a list.

use super::*;
use crate::core::ai_runtime::{Adapter, Agent};

/// Claude Code takes these names for the newest model of each family. Shown until it says which models
/// the account has.
const CLAUDE: &[(&str, &str)] = &[
    ("fable", "Fable"),
    ("opus", "Opus"),
    ("sonnet", "Sonnet"),
    ("haiku", "Haiku"),
];
const CLAUDE_EFFORTS: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];

/// The agent's models as the window lists them, and whether they are `known`, `loading` or `unknown`.
pub(super) fn of(agent: &Agent) -> (Vec<Value>, &'static str) {
    match &agent.adapter {
        Adapter::Claude => {
            if let Some(models) = ai_runtime::told_models(&agent.program).filter(|models| !models.is_empty()) {
                return (models, "known");
            }
            let models = CLAUDE
                .iter()
                .map(|(id, name)| {
                    json!({"id": id, "name": name, "about": "",
                        "efforts": CLAUDE_EFFORTS, "defaultEffort": ""})
                })
                .collect();
            (models, told(agent))
        }
        Adapter::Codex => match codex() {
            Some(models) => (models, "known"),
            None => (Vec::new(), "unknown"),
        },
        Adapter::Acp(_) => (
            ai_runtime::told_models(&agent.program)
                .map(|models| folded(models, SHOWN))
                .unwrap_or_default(),
            told(agent),
        ),
    }
}

/// Models listed at once for an agent with many (OpenCode has hundreds): the rest are one click or a
/// search away.
const SHOWN: usize = 8;

fn folded(mut models: Vec<Value>, shown: usize) -> Vec<Value> {
    for model in models.iter_mut().skip(shown) {
        model["more"] = (model["own"] != true).into();
    }
    models
}

/// Whether an agent that says its models itself has said them.
fn told(agent: &Agent) -> &'static str {
    if ai_runtime::told_models(&agent.program).is_some() {
        "known"
    } else if ASKING.with_borrow(|asking| asking.contains(&agent.program)) {
        "loading"
    } else {
        "unknown"
    }
}

/// An exact model id as a person reads it: the agent's own name for it, else `claude-opus-5-6` is
/// "Opus 5.6" and any other stays as it is.
pub(super) fn name_of(known: &[Value], id: &str) -> String {
    let named = known
        .iter()
        .find(|model| model["exact"] == id || model["id"] == id)
        .and_then(|model| model["name"].as_str());
    if let Some(name) = named {
        return name.to_owned();
    }
    let Some(rest) = id.strip_prefix("claude-") else {
        return id.to_owned();
    };
    let mut parts = rest.split('-');
    let family = parts.next().unwrap_or_default();
    // The version, without the date some ids end with or a mark like `[1m]`.
    let version: Vec<&str> = parts
        .map(|part| part.split('[').next().unwrap_or_default())
        .take_while(|part| (1..=2).contains(&part.len()) && part.chars().all(|c| c.is_ascii_digit()))
        .collect();
    let mut letters = family.chars();
    let first = letters.next().map(|letter| letter.to_ascii_uppercase());
    let family: String = first.into_iter().chain(letters).collect();
    if family.is_empty() || version.is_empty() {
        return id.to_owned();
    }
    format!("{family} {}", version.join("."))
}

thread_local! {
    /// Agents being asked for their models.
    static ASKING: RefCell<Vec<std::path::PathBuf>> = const { RefCell::new(Vec::new()) };
}

/// Codex keeps the list of its account's models beside its settings.
fn codex() -> Option<Vec<Value>> {
    let config = crate::agents::codex_config(&crate::agents::Places::here());
    let text = std::fs::read_to_string(config.with_file_name("models_cache.json")).ok()?;
    let own = std::fs::read_to_string(&config).ok().and_then(|text| codex_own(&text));
    codex_models(&serde_json::from_str(&text).ok()?, own.as_deref())
}

/// The model the user's Codex settings name, at the top of `config.toml`.
fn codex_own(config: &str) -> Option<String> {
    config
        .lines()
        .take_while(|line| !line.trim_start().starts_with('['))
        .find_map(|line| {
            let (key, value) = line.split_once('=')?;
            (key.trim() == "model").then(|| {
                value
                    .split('#')
                    .next()
                    .unwrap_or_default()
                    .trim()
                    .trim_matches(['"', '\''])
                    .to_owned()
            })
        })
}

pub(super) fn codex_models(cache: &Value, own: Option<&str>) -> Option<Vec<Value>> {
    let mut models: Vec<Value> = cache["models"]
        .as_array()?
        .iter()
        .filter(|model| model["visibility"] == "list")
        .filter_map(|model| {
            let id = model["slug"].as_str()?;
            let efforts: Vec<&str> = model["supported_reasoning_levels"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|level| level["effort"].as_str())
                .collect();
            Some(
                json!({"id": id, "name": model["display_name"].as_str().unwrap_or(id), "about": model["description"],
                "efforts": efforts, "defaultEffort": model["default_reasoning_level"].as_str().unwrap_or_default()}),
            )
        })
        .collect();
    // Without one in its settings Codex takes the first of its list.
    let at = match own {
        Some(own) => models.iter().position(|model| model["id"] == own),
        None => Some(0),
    };
    if let Some(model) = at.and_then(|at| models.get_mut(at)) {
        model["own"] = true.into();
    }
    let models = folded(models, SHOWN);
    (!models.is_empty()).then_some(models)
}

/// Asks an agent for its models, when its list is opened and nothing on disk has it.
pub(super) fn load(engine: &Rc<Engine>, id: &str) -> Result<Value, String> {
    let done = json!({"state": "done"});
    let agent = choices(engine)
        .into_iter()
        .find(|choice| choice.id == id)
        .and_then(|choice| choice.agent)
        .ok_or(tr("ai.agent.unavailable"))?;
    if of(&agent).1 != "unknown" || agent.adapter == Adapter::Codex {
        return Ok(done);
    }
    ASKING.with_borrow_mut(|asking| asking.push(agent.program.clone()));
    crate::host::assistant();
    tokio::task::spawn_local(async move {
        if let Err(error) = ai_runtime::ask_models(&agent).await {
            crate::say(format!("Reading the models of {}: {error}", agent.program.display()));
        }
        ASKING.with_borrow_mut(|asking| asking.retain(|program| *program != agent.program));
        crate::host::assistant();
    });
    Ok(done)
}

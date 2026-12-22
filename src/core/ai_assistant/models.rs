//! The models an agent can chat with, so the streamer can pick one. Read from what the agent keeps on
//! disk, or told by the agent itself when it is asked: nothing is started to draw a list.

use super::*;
use crate::core::ai_runtime::{Adapter, Agent};

/// Claude Code takes these names for the newest model of each family, so the list never goes stale.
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
        Adapter::Claude => (
            CLAUDE
                .iter()
                .map(|(id, name)| {
                    json!({"id": id, "name": name, "about": "",
                        "efforts": CLAUDE_EFFORTS, "defaultEffort": ""})
                })
                .collect(),
            "known",
        ),
        Adapter::Codex => match codex() {
            Some(models) => (models, "known"),
            None => (Vec::new(), "unknown"),
        },
        Adapter::Acp(_) => {
            if let Some(models) = ai_runtime::acp_models(&agent.program) {
                (models, "known")
            } else if ASKING.with_borrow(|asking| asking.contains(&agent.program)) {
                (Vec::new(), "loading")
            } else {
                (Vec::new(), "unknown")
            }
        }
    }
}

thread_local! {
    /// Agents being asked for their models.
    static ASKING: RefCell<Vec<std::path::PathBuf>> = const { RefCell::new(Vec::new()) };
}

/// Codex keeps the list of its account's models beside its settings.
fn codex() -> Option<Vec<Value>> {
    let config = crate::agents::codex_config(&crate::agents::Places::here());
    let text = std::fs::read_to_string(config.with_file_name("models_cache.json")).ok()?;
    codex_models(&serde_json::from_str(&text).ok()?)
}

pub(super) fn codex_models(cache: &Value) -> Option<Vec<Value>> {
    let models: Vec<Value> = cache["models"]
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
    if !matches!(agent.adapter, Adapter::Acp(_)) || of(&agent).1 != "unknown" {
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

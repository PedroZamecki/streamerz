//! Recipes: jobs an assistant does well because the steps are written down (which example to start
//! from, which tools, what to check). The streamer picks one and answers in plain words; the agent gets
//! the steps. Any MCP client reads the same ones with the `recipes` tool, and the streamer can add more.

use super::*;

/// A recipe the streamer wrote.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Custom {
    pub id: String,
    pub label: String,
    pub about: String,
    /// What goes in the message box.
    pub prompt: String,
    /// What the agent is told to do.
    pub steps: String,
}

struct Recipe {
    id: &'static str,
    category: &'static str,
    icon: &'static str,
    steps: &'static str,
}

macro_rules! recipes {
    ($($category:literal: $($id:literal $icon:literal),+;)+) => {
        &[$($(Recipe { id: $id, category: $category, icon: $icon,
            steps: include_str!(concat!("../../../assets/recipes/", $id, ".md")) }),+),+]
    };
}

/// Texts are `ai.recipe.<id>.label`, `.about` and `.prompt`; the steps are for the agent, in English.
const BUILT_IN: &[Recipe] = recipes! {
    "overlays": "look" "palette", "alerts" "bell", "chat-box" "message-square", "waiting" "timer",
        "goal" "target", "socials" "at-sign", "gifts" "gift";
    "stream": "ready" "circle-check", "vertical" "smartphone", "transitions" "replace",
        "lighter" "feather", "face-look" "scan-face";
    "chat": "command" "terminal", "thanks" "heart", "timers" "clock", "songs" "music",
        "chat-ai" "sparkles";
    "fix": "doctor" "wrench";
};

fn text(id: &str, part: &str) -> &'static str {
    crate::i18n::lookup(&format!("ai.recipe.{id}.{part}")).unwrap_or_default()
}

/// The streamer's own first, then the built-in ones.
pub(super) fn list(settings: &Settings) -> Vec<Value> {
    let own = settings.recipes.iter().map(|recipe| {
        json!({"id": recipe.id, "icon": "sparkles", "label": recipe.label, "about": recipe.about,
            "category": "own", "categoryLabel": tr("ai.recipe.category.own"), "prompt": recipe.prompt, "custom": true})
    });
    let built_in = BUILT_IN.iter().map(|recipe| {
        json!({"id": recipe.id, "icon": recipe.icon, "label": text(recipe.id, "label"), "about": text(recipe.id, "about"),
            "category": recipe.category,
            "categoryLabel": crate::i18n::lookup(&format!("ai.recipe.category.{}", recipe.category)).unwrap_or_default(),
            "prompt": text(recipe.id, "prompt"), "custom": false})
    });
    own.chain(built_in).collect()
}

/// One recipe with its steps.
pub(super) fn find(settings: &Settings, id: &str) -> Option<Custom> {
    let own = settings.recipes.iter().find(|recipe| recipe.id == id).cloned();
    own.or_else(|| {
        BUILT_IN.iter().find(|recipe| recipe.id == id).map(|recipe| Custom {
            id: id.to_owned(),
            label: text(id, "label").to_owned(),
            about: text(id, "about").to_owned(),
            prompt: text(id, "prompt").to_owned(),
            steps: recipe.steps.trim().to_owned(),
        })
    })
}

/// What any assistant reads through MCP: the list, or one with its steps.
pub fn for_agents(engine: &Rc<Engine>, id: &str) -> Result<Value, String> {
    let settings = &engine.config().ai_assistant;
    if !id.is_empty() {
        return read(engine, id);
    }
    let brief: Vec<Value> = list(settings)
        .into_iter()
        .map(|recipe| json!({"id": recipe["id"], "label": recipe["label"], "about": recipe["about"]}))
        .collect();
    Ok(json!({"recipes": brief}))
}

pub(super) fn read(engine: &Rc<Engine>, id: &str) -> Result<Value, String> {
    let recipe = find(&engine.config().ai_assistant, id).ok_or(tr("ai.recipe.gone"))?;
    serde_json::to_value(recipe).map_err(|error| error.to_string())
}

/// Saves one of the streamer's own: a new one, or changes to one they have.
pub(super) fn save(engine: &Rc<Engine>, value: &Value) -> Result<Value, String> {
    let line = |key: &str, most: usize| string(value, key).trim().chars().take(most).collect::<String>();
    let mut recipe = Custom {
        id: line("id", 40),
        label: line("label", 60),
        about: line("about", 160),
        prompt: line("prompt", 2_000),
        steps: line("steps", 12_000),
    };
    if recipe.label.is_empty() || recipe.prompt.is_empty() && recipe.steps.is_empty() {
        return Err(tr("ai.recipe.incomplete").into());
    }
    if recipe.prompt.is_empty() {
        recipe.prompt = recipe.label.clone();
    }
    let known = engine
        .config()
        .ai_assistant
        .recipes
        .iter()
        .any(|own| own.id == recipe.id);
    if !recipe.id.is_empty() && !known {
        return Err(tr("ai.recipe.gone").into());
    }
    if !known {
        if engine.config().ai_assistant.recipes.len() >= 50 {
            return Err(tr("ai.recipe.full").into());
        }
        recipe.id = format!("own-{}", &crate::engine::uuid()[..8]);
    }
    let id = recipe.id.clone();
    engine.change(|config| {
        let recipes = &mut config.ai_assistant.recipes;
        match recipes.iter_mut().find(|own| own.id == recipe.id) {
            Some(own) => *own = recipe,
            None => recipes.push(recipe),
        }
    });
    crate::host::assistant();
    Ok(json!({"state": "done", "id": id}))
}

pub(super) fn delete(engine: &Rc<Engine>, id: &str) -> Result<Value, String> {
    if !engine.config().ai_assistant.recipes.iter().any(|own| own.id == id) {
        return Err(tr("ai.recipe.gone").into());
    }
    engine.change(|config| config.ai_assistant.recipes.retain(|own| own.id != id));
    crate::host::assistant();
    Ok(json!({"state": "done"}))
}

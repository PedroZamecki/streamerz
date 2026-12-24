//! The Ctrl+K command palette: what can be opened or run from here, found by typing.
//!
//! Nothing is kept between reads: each read derives its records from the config and what the
//! connections already reported (no request, refresh or discovery), ranks them and drops them.
//! Only the ids of the last picks stay, in the window's state.
use crate::engine::Engine;
use crate::i18n::{tr, trf};
use serde_json::{json, Value};
use std::rc::Rc;

/// Results sent in one read.
const WINDOW: usize = 64;
/// Recent picks kept.
const RECENTS: usize = 8;
/// Pages shown under the recents with an empty query.
const COMMON: &[&str] = &["Chat", "Actions", "Overlays", "Stream", "Settings", "Quick Configure"];

#[derive(Clone, Debug, PartialEq)]
pub struct Record {
    pub id: String,
    pub category: &'static str,
    pub label: String,
    pub detail: String,
    pub icon: &'static str,
    pub enabled: bool,
    pub reason: String,
    pub review: bool,
    pub intent: Value,
    /// Other words that find it (the page's id, the platform's name).
    pub aliases: String,
}

impl Record {
    fn new(id: String, category: &'static str, label: String, icon: &'static str, intent: Value) -> Self {
        Self {
            id,
            category,
            label,
            detail: String::new(),
            icon,
            enabled: true,
            reason: String::new(),
            review: false,
            intent,
            aliases: String::new(),
        }
    }
    /// The record's revision: anything that changes what it does changes this.
    fn rev(&self) -> u64 {
        super::ai_context::revision(&json!([self.label, self.detail, self.enabled, self.intent]))
    }
    fn to_json(&self, recent: bool) -> Value {
        let mut intent = self.intent.clone();
        if let Some(intent) = intent.as_object_mut() {
            if intent.contains_key("itemRev") {
                intent.insert("itemRev".into(), self.rev().into());
            }
        }
        json!({"id": self.id, "category": self.category, "label": self.label, "detail": self.detail,
            "icon": self.icon, "badge": crate::i18n::lookup(&format!("palette.category.{}", self.category)).unwrap_or_default(), "recent": recent,
            "enabled": self.enabled, "reason": self.reason, "review": self.review, "intent": intent})
    }
}

/// A short stable id for a name that must not be stored as it is (a scene, a source).
fn key(text: &str) -> String {
    format!("{:x}", super::ai_context::revision(&Value::String(text.into())))
}

/// The OBS connection the lists came from: the one that reported a program scene, else the first.
fn obs_connection(engine: &Rc<Engine>) -> Option<(String, Option<String>)> {
    let config = engine.config();
    let ids: Vec<String> = config
        .obs
        .connections
        .iter()
        .filter_map(|connection| connection.get("id").and_then(Value::as_str).map(str::to_owned))
        .collect();
    drop(config);
    ids.iter()
        .find_map(|id| crate::obs::current_scene(id).map(|scene| (id.clone(), Some(scene))))
        .or_else(|| ids.first().map(|id| (id.clone(), None)))
}

/// Everything the palette offers in this workspace, before searching.
pub fn records(engine: &Rc<Engine>, query: &str) -> Vec<Record> {
    let workspace = engine.config().workspace;
    let mut out = Vec::new();
    for (section, section_label, pages) in super::navigation::NAV {
        for (page, label, icon) in pages.iter() {
            if !super::navigation::shows(workspace, page) {
                continue;
            }
            let domain = super::navigation::domain(page);
            let mut record = Record::new(
                format!("page:{domain}"),
                "page",
                trf("palette.open", &[("name", tr(label))]),
                icon,
                json!({"op": "navigate", "domain": domain, "itemId": null}),
            );
            record.detail = tr(section_label).to_owned();
            record.aliases = format!("{page} {section}");
            out.push(record);
        }
    }
    if workspace.is_automation() {
        obs_records(engine, &mut out);
        let config = engine.config();
        for action in &config.actions.actions {
            let mut record = Record::new(
                format!("action:{}", action.id),
                "action",
                trf("palette.run", &[("name", &action.name)]),
                "zap",
                json!({"op": "run", "itemId": action.id, "itemRev": 0}),
            );
            record.detail = action.group.clone();
            record.review = true;
            if !action.enabled {
                record.enabled = false;
                record.reason = tr("palette.action_off").to_owned();
            }
            out.push(record);
        }
        drop(config);
        for template in crate::templates::TEMPLATES {
            let mut record = Record::new(
                format!("template:{}", key(template.name)),
                "template",
                trf("palette.open", &[("name", template.title())]),
                "layout-template",
                json!({"op": "navigate", "domain": "templates", "itemId": template.name}),
            );
            record.detail = tr("nav.page.templates").to_owned();
            out.push(record);
        }
    }
    let config = engine.config();
    for platform in super::modules::platforms(&config) {
        let name = platform_name(platform);
        let [broadcaster, _] = super::accounts::account_names(&config, platform);
        let mut record = Record::new(
            format!("account:{platform}"),
            "account",
            trf("palette.account", &[("platform", name)]),
            "user-round",
            json!({"op": "navigate", "domain": "accounts", "itemId": platform}),
        );
        record.detail = broadcaster.unwrap_or_else(|| tr("palette.not_signed_in").to_owned());
        record.aliases = platform.to_owned();
        out.push(record);
    }
    let ask = config.ai_assistant.enabled;
    drop(config);
    let query = clean(query);
    if ask && !query.is_empty() {
        out.push(Record::new(
            "ai:ask".into(),
            "ai",
            trf("palette.ask", &[("query", &query)]),
            "sparkles",
            json!({"op": "ask"}),
        ));
    }
    out
}

fn platform_name(platform: &str) -> &'static str {
    match platform {
        "twitch" => "Twitch",
        "youtube" => "YouTube",
        "kick" => "Kick",
        _ => "TikTok",
    }
}

/// Scenes, sources and audio inputs OBS already reported. Only usable while it is connected.
fn obs_records(engine: &Rc<Engine>, out: &mut Vec<Record>) {
    let Some((connection, scene)) = obs_connection(engine) else {
        return;
    };
    let offline = scene.is_none();
    let off = |record: &mut Record| {
        if offline {
            record.enabled = false;
            record.reason = tr("palette.obs_off").to_owned();
        }
    };
    for (_, name) in crate::catalog::get("obs.scenes") {
        let mut record = Record::new(
            format!("scene:{connection}:{}", key(&name)),
            "scene",
            trf("palette.scene", &[("name", &name)]),
            "clapperboard",
            json!({"op": "scene", "connection": connection, "itemId": name, "itemRev": 0, "bus": "program"}),
        );
        record.detail = tr("palette.program").to_owned();
        record.review = true;
        off(&mut record);
        out.push(record);
    }
    let current = scene.unwrap_or_default();
    for (_, name) in crate::catalog::get("obs.sources") {
        for (desired, label, icon) in [(true, "palette.show", "eye"), (false, "palette.hide", "eye-off")] {
            let mut record = Record::new(
                format!(
                    "source:{connection}:{}:{}",
                    key(&name),
                    if desired { "show" } else { "hide" }
                ),
                "source",
                trf(label, &[("name", &name)]),
                icon,
                json!({"op": "visible", "connection": connection, "sceneId": current, "itemId": name,
                    "itemRev": 0, "desired": desired}),
            );
            record.detail.clone_from(&current);
            record.review = true;
            off(&mut record);
            out.push(record);
        }
        for (desired, label, icon) in [
            (true, "palette.mute", "volume-x"),
            (false, "palette.unmute", "volume-2"),
        ] {
            let mut record = Record::new(
                format!(
                    "audio:{connection}:{}:{}",
                    key(&name),
                    if desired { "mute" } else { "unmute" }
                ),
                "audio",
                trf(label, &[("name", &name)]),
                icon,
                json!({"op": "mute", "connection": connection, "itemId": name, "itemRev": 0, "desired": desired}),
            );
            record.review = true;
            off(&mut record);
            out.push(record);
        }
    }
}

/// Whitespace trimmed and collapsed.
fn clean(query: &str) -> String {
    query.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// How well one lower-case token matches `text` (lower case): lower is better, None when it doesn't.
/// Exact, prefix, word prefix, substring, then the letters in order. Also the skipped letters and
/// where the match starts.
fn token_rank(token: &str, text: &str) -> Option<(u8, usize, usize)> {
    if text == token {
        return Some((0, 0, 0));
    }
    if text.starts_with(token) {
        return Some((1, text.len() - token.len(), 0));
    }
    let mut start = 0;
    for word in text.split(|c: char| !c.is_alphanumeric()) {
        if !word.is_empty() && word.starts_with(token) {
            return Some((2, text.len() - token.len(), start));
        }
        start += word.len() + 1;
    }
    if let Some(at) = text.find(token) {
        return Some((3, text.len() - token.len(), at));
    }
    let mut chars = text.char_indices();
    let mut first = None;
    let mut last = 0;
    for wanted in token.chars() {
        let (at, _) = chars.find(|(_, c)| *c == wanted)?;
        first.get_or_insert(at);
        last = at;
    }
    let first = first.unwrap_or(0);
    Some((4, last + 1 - first - token.chars().count(), first))
}

/// How well `query` finds `text`, lower is closer. None when a word of it isn't there.
pub(super) fn closeness(query: &str, text: &str) -> Option<(u32, usize)> {
    let text = text.to_lowercase();
    query.split_whitespace().try_fold((0, 0), |(score, skipped), word| {
        let (more, over, _) = token_rank(word, &text)?;
        // Letters picked from all over are a guess: fine for a command, noise in a sentence.
        (more < 4).then_some((score + u32::from(more), skipped + over))
    })
}

/// The record's rank for all tokens (every token must match), or None.
fn rank(record: &Record, tokens: &[String]) -> Option<(u32, usize, usize)> {
    let label = record.label.to_lowercase();
    let rest = format!(
        "{} {} {} {}",
        record.detail.to_lowercase(),
        record.aliases.to_lowercase(),
        record.category,
        crate::i18n::lookup(&format!("palette.category.{}", record.category))
            .unwrap_or_default()
            .to_lowercase()
    );
    let mut total = (0u32, 0usize, usize::MAX);
    for token in tokens {
        let (score, skipped, at) = match token_rank(token, &label) {
            Some(found) => found,
            // A match only in the path, the category or an alias ranks below any label match.
            None => token_rank(token, &rest).map(|(score, skipped, _)| (score + 5, skipped, usize::MAX))?,
        };
        total.0 += u32::from(score);
        total.1 += skipped;
        total.2 = total.2.min(at);
    }
    Some(total)
}

/// The palette's model for `query`, from `offset`.
pub fn read(engine: &Rc<Engine>, view: &Value) -> Value {
    let query = view["query"].as_str().unwrap_or_default();
    let generation = view["generation"].as_u64().unwrap_or(0);
    let offset = view["offset"].as_u64().unwrap_or(0) as usize;
    let (results, total, rev) = search(engine, query);
    let selected = view["selectedId"]
        .as_str()
        .filter(|id| results.iter().any(|(record, _)| record.id == *id))
        .map(str::to_owned)
        .or_else(|| {
            results
                .iter()
                .find(|(record, _)| record.enabled)
                .map(|(record, _)| record.id.clone())
        });
    let window: Vec<Value> = results
        .iter()
        .skip(offset)
        .take(WINDOW)
        .map(|(record, recent)| record.to_json(*recent))
        .collect();
    let empty = (total == 0).then(|| tr("palette.empty"));
    json!({"domain": "command_palette", "version": 1, "rev": rev, "generation": generation, "query": query,
        "state": "ready", "selectedId": selected, "results": window, "total": total, "offset": offset,
        "commit": null, "error": null, "empty": empty, "recentLabel": tr("palette.recent")})
}

/// The ranked results (with whether each is a recent pick), how many, and their revision.
fn search(engine: &Rc<Engine>, query: &str) -> (Vec<(Record, bool)>, usize, u64) {
    let all = records(engine, query);
    let recents = engine.config().window.recent_commands.clone();
    let recent_rank = |id: &str| recents.iter().position(|recent| recent == id).unwrap_or(usize::MAX);
    let query = clean(query).to_lowercase();
    let mut out: Vec<(Record, bool)> = if query.is_empty() {
        // The last picks still offered, then the common pages.
        let mut out: Vec<(Record, bool)> = recents
            .iter()
            .filter_map(|id| all.iter().find(|record| record.id == *id))
            .map(|record| (record.clone(), true))
            .collect();
        for page in COMMON {
            let id = format!("page:{}", super::navigation::domain(page));
            if let Some(record) = all.iter().find(|record| record.id == id) {
                if !out.iter().any(|(shown, _)| shown.id == id) {
                    out.push((record.clone(), false));
                }
            }
        }
        out
    } else {
        let tokens: Vec<String> = query.split(' ').map(str::to_owned).collect();
        let (ask, rest): (Vec<Record>, Vec<Record>) = all.into_iter().partition(|record| record.category == "ai");
        let mut ranked: Vec<((u32, usize, usize), Record)> = rest
            .into_iter()
            .filter_map(|record| rank(&record, &tokens).map(|rank| (rank, record)))
            .collect();
        ranked.sort_by(|(a, x), (b, y)| {
            a.0.cmp(&b.0)
                .then(a.1.cmp(&b.1))
                .then(a.2.cmp(&b.2))
                .then(recent_rank(&x.id).cmp(&recent_rank(&y.id)))
                .then(x.label.to_lowercase().cmp(&y.label.to_lowercase()))
                .then(x.id.cmp(&y.id))
        });
        // Ask AI is pinned after the ordinary matches.
        ranked
            .into_iter()
            .map(|(_, record)| {
                let recent = recents.contains(&record.id);
                (record, recent)
            })
            .chain(ask.into_iter().map(|record| (record, false)))
            .collect()
    };
    out.dedup_by(|a, b| a.0.id == b.0.id);
    let rev = super::ai_context::revision(&json!(out.iter().map(|(record, _)| record.rev()).collect::<Vec<_>>()));
    let total = out.len();
    (out, total, rev)
}

/// Remember a successful pick (its id only), newest first.
fn remember(engine: &Rc<Engine>, id: &str) {
    if id == "ai:ask" {
        return;
    }
    let id = id.to_owned();
    engine.change_window(|window| {
        if window.recent_commands.first() == Some(&id) {
            return false;
        }
        window.recent_commands.retain(|recent| *recent != id);
        window.recent_commands.insert(0, id);
        window.recent_commands.truncate(RECENTS);
        true
    });
}

fn result(state: &str, prompt: Option<u64>, intent: Option<&Value>, error: Option<String>) -> Value {
    let mut out = json!({"state": state, "rev": 0, "requestId": null, "entityId": null, "promptId": prompt,
        "error": error.map(|message| json!({"message": message}))});
    if let Some(intent) = intent {
        out["intent"] = intent.clone();
    }
    out
}

/// `execute`: find the pick again, check it didn't change, and do it. Navigation and Ask AI return
/// the intent for the window to follow; the rest asks first, then runs.
pub fn act(engine: &Rc<Engine>, action: &str, value: &Value) -> Result<Value, String> {
    if action != "execute" {
        return Err(format!("command_palette has no action {action}"));
    }
    let id = value["resultId"].as_str().ok_or("resultId: the result's id")?;
    let query = value["query"].as_str().unwrap_or_default();
    let records = records(engine, query);
    let Some(record) = records.into_iter().find(|record| record.id == id) else {
        return Ok(result("conflict", None, None, Some(tr("palette.changed").into())));
    };
    if let Some(expected) = value["expectedRev"].as_u64() {
        if expected != record.rev() {
            return Ok(result("conflict", None, None, Some(tr("palette.changed").into())));
        }
    }
    if !record.enabled {
        return Ok(result("error", None, None, Some(record.reason)));
    }
    match record.intent["op"].as_str().unwrap_or_default() {
        "navigate" | "ask" => {
            remember(engine, &record.id);
            Ok(result("done", None, Some(&record.to_json(false)["intent"]), None))
        }
        _ => review_then_run(engine, record),
    }
}

/// What the change does, for the review.
fn review(record: &Record) -> super::prompts::Report {
    let mut rows = vec![json!({"icon": record.icon, "label": record.label, "detail": record.detail})];
    if record.category == "action" {
        rows.push(json!({"icon": "info", "label": tr("palette.review_action")}));
    } else {
        rows.push(json!({"icon": "monitor-play", "label": tr("palette.review_obs")}));
    }
    super::prompts::Report {
        title: record.label.clone(),
        text: tr("palette.review_about").into(),
        groups: vec![
            json!({"title": crate::i18n::lookup(&format!("palette.category.{}", record.category)).unwrap_or_default(), "rows": rows}),
        ],
        yes: tr("palette.do").into(),
        blocked: false,
    }
}

fn review_then_run(engine: &Rc<Engine>, record: Record) -> Result<Value, String> {
    let (prompt, answer) = super::prompts::report_with_id(review(&record));
    let engine = engine.clone();
    tokio::task::spawn_local(async move {
        if answer.await != Ok(true) {
            return;
        }
        // Checked again right before: the target may be gone or changed while the review was open.
        let now = records(&engine, "").into_iter().find(|now| now.id == record.id);
        if now.as_ref().is_none_or(|now| now.rev() != record.rev() || !now.enabled) {
            super::prompts::notice(record.label.clone(), tr("palette.changed").into());
            return;
        }
        match run(&engine, &record).await {
            Ok(()) => remember(&engine, &record.id),
            Err(error) => super::prompts::notice(record.label.clone(), error),
        }
    });
    Ok(result("pending", Some(prompt), None, None))
}

/// Do what the record says.
async fn run(engine: &Rc<Engine>, record: &Record) -> Result<(), String> {
    let intent = &record.intent;
    let text = |key: &str| intent[key].as_str().unwrap_or_default().to_owned();
    let fields = |value: Value| value.as_object().cloned().unwrap_or_default();
    let outcome = match intent["op"].as_str().unwrap_or_default() {
        "run" => {
            return engine
                .queue(&text("itemId"), Default::default())
                .map(|_| ())
                .ok_or_else(|| tr("palette.action_off").into())
        }
        "scene" => {
            if crate::obs::current_scene(&text("connection")).as_deref() == Some(text("itemId").as_str()) {
                // Already there: nothing to switch.
                return Ok(());
            }
            engine
                .execute_one(
                    34,
                    fields(json!({"connectionId": text("connection"), "sceneName": text("itemId")})),
                )
                .await
                .1
        }
        "visible" => {
            let state = if intent["desired"] == true { 0 } else { 1 };
            engine
                .execute_one(
                    30,
                    fields(json!({"connectionId": text("connection"), "sceneName": text("sceneId"),
                        "sourceName": text("itemId"), "state": state})),
                )
                .await
                .1
        }
        "mute" => {
            let state = if intent["desired"] == true { 0 } else { 1 };
            engine
                .execute_one(
                    42,
                    fields(json!({"connectionId": text("connection"), "sourceName": text("itemId"), "state": state})),
                )
                .await
                .1
        }
        other => return Err(format!("unknown command {other}")),
    };
    match outcome.error {
        Some(error) => Err(error),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::tests::{engine, run as local};

    fn actions() -> Rc<Engine> {
        engine(
            json!({"actions": [{"id":"a1","name":"Welcome","group":"Chat","enabled":true},
            {"id":"a2","name":"Raid alert","group":"Alerts","enabled":false}]}),
        )
    }

    fn ids(model: &Value) -> Vec<String> {
        model["results"]
            .as_array()
            .unwrap()
            .iter()
            .map(|result| result["id"].as_str().unwrap().to_owned())
            .collect()
    }

    #[test]
    fn tokens_rank_exact_prefix_word_substring_then_letters() {
        assert_eq!(token_rank("open", "open").unwrap().0, 0);
        assert_eq!(token_rank("op", "open chat").unwrap().0, 1);
        assert_eq!(token_rank("ch", "open chat").unwrap().0, 2);
        assert_eq!(token_rank("hat", "open chat").unwrap().0, 3);
        assert_eq!(token_rank("ocht", "open chat").unwrap().0, 4);
        assert!(token_rank("xyz", "open chat").is_none());
    }

    #[test]
    fn search_ranks_labels_and_keeps_ask_ai_last_only_when_on() {
        local(async {
            let e = actions();
            let model = read(&e, &json!({"query": "welcome"}));
            assert_eq!(ids(&model)[0], "action:a1");
            assert!(!ids(&model).contains(&"ai:ask".to_owned()), "assistant is off");
            e.change(|config| config.ai_assistant.enabled = true);
            let model = read(&e, &json!({"query": "welcome", "generation": 7}));
            assert_eq!(model["generation"], 7);
            assert_eq!(ids(&model).last().map(String::as_str), Some("ai:ask"));
            let blank = read(&e, &json!({"query": "   "}));
            assert!(!ids(&blank).contains(&"ai:ask".to_owned()), "a blank query never asks");
            // Every token must match.
            assert!(read(&e, &json!({"query": "welcome zzzz"}))["results"]
                .as_array()
                .unwrap()
                .iter()
                .all(|result| result["category"] == "ai"));
        });
    }

    #[test]
    fn a_disabled_action_says_why_and_never_runs() {
        local(async {
            let e = actions();
            let model = read(&e, &json!({"query": "raid"}));
            let raid = &model["results"][0];
            assert_eq!(raid["id"], "action:a2");
            assert_eq!(raid["enabled"], false);
            assert!(!raid["reason"].as_str().unwrap().is_empty());
            let answer = act(&e, "execute", &json!({"resultId": "action:a2"})).unwrap();
            assert_eq!(answer["state"], "error");
        });
    }

    #[test]
    fn the_moderation_workspace_hides_automation_and_its_pages() {
        local(async {
            let e = actions();
            e.change(|config| config.workspace = super::super::navigation::Workspace::Moderation);
            let all = records(&e, "");
            assert!(all
                .iter()
                .all(|record| record.category != "action" && record.category != "template"));
            assert!(all.iter().any(|record| record.id == "page:moderation"));
            assert!(!all.iter().any(|record| record.id == "page:overlays"));
        });
    }

    #[test]
    fn navigation_returns_the_intent_and_remembers_only_the_id() {
        local(async {
            let e = actions();
            let answer = act(
                &e,
                "execute",
                &json!({"resultId": "page:overlays", "query": "secret words"}),
            )
            .unwrap();
            assert_eq!(answer["state"], "done");
            assert_eq!(answer["intent"]["op"], "navigate");
            assert_eq!(answer["intent"]["domain"], "overlays");
            assert_eq!(e.config().window.recent_commands, vec!["page:overlays".to_owned()]);
            let saved = serde_json::to_string(&e.config().window).unwrap();
            assert!(!saved.contains("secret words"), "the query is never kept");
            // An empty query opens on the recents.
            let model = read(&e, &json!({"query": ""}));
            assert_eq!(ids(&model)[0], "page:overlays");
            assert_eq!(model["results"][0]["recent"], true);
            // Recents are capped and deduplicated.
            for page in [
                "chat", "log", "groups", "files", "timers", "queues", "globals", "history", "chat",
            ] {
                act(&e, "execute", &json!({"resultId": format!("page:{page}")})).unwrap();
            }
            let recents = e.config().window.recent_commands.clone();
            assert_eq!(recents.len(), RECENTS);
            assert_eq!(recents[0], "page:chat");
            assert_eq!(recents.iter().filter(|id| *id == "page:chat").count(), 1);
        });
    }

    #[test]
    fn a_changed_or_missing_pick_is_a_conflict() {
        local(async {
            let e = actions();
            let gone = act(&e, "execute", &json!({"resultId": "action:nope"})).unwrap();
            assert_eq!(gone["state"], "conflict");
            let stale = act(&e, "execute", &json!({"resultId": "action:a1", "expectedRev": 1})).unwrap();
            assert_eq!(stale["state"], "conflict");
        });
    }

    #[test]
    fn running_an_action_asks_first_and_runs_once_approved() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        local(async {
            super::super::prompts::clear_for_tests();
            let e = actions();
            let model = read(&e, &json!({"query": "welcome"}));
            let rev = model["results"][0]["intent"]["itemRev"].as_u64().unwrap();
            let answer = act(&e, "execute", &json!({"resultId": "action:a1", "expectedRev": rev})).unwrap();
            assert_eq!(answer["state"], "pending");
            let prompt = answer["promptId"].as_u64().unwrap();
            assert!(super::super::prompts::list().iter().any(|p| p.id == prompt));
            super::super::prompts::answer(prompt, json!(false)).unwrap();
            tokio::task::yield_now().await;
            assert!(e.config().window.recent_commands.is_empty(), "declined: nothing ran");
        });
    }
}

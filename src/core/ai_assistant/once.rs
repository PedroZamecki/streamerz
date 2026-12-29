//! One question to an agent, with no tools and no chat: what an action asks (Score Chat With AI). Only
//! agents that can be kept from every tool are asked, since the question holds what strangers wrote.
//! A refusal that passes is told to the caller, who asks again when it runs next; one that doesn't
//! (a usage limit, a missing login) also holds the next ones back, so nothing is asked in a loop.

use super::*;
use crate::core::ai_runtime::Adapter;
use crate::core::ai_service;
use std::collections::HashMap;
use std::time::Duration;

/// The longest answer read.
const ANSWER: usize = 256 * 1024;
/// How long an agent that needs a person is left alone: this, then twice as long each time, up to `REST_MOST`.
const REST: u64 = 5 * 60_000;
const REST_MOST: u64 = 60 * 60_000;

#[derive(Clone, Debug, Default)]
pub struct Question {
    /// An agent's id or name. Empty: Ask AI's, else the first that can answer.
    pub agent: String,
    /// Empty: the agent's quick one.
    pub model: String,
    pub system: String,
    pub prompt: String,
    pub limit: Duration,
    /// Asked by a person right now: an agent that is being left alone is asked anyway.
    pub now: bool,
}

/// An agent being left alone.
#[derive(Clone)]
struct Rest {
    until: u64,
    times: u32,
    said: String,
}

/// Agents running at once, and questions that may wait for one: a chat full of commands must not start
/// a hundred of them.
const RUNNING: usize = 2;
const WAITING: usize = 6;

thread_local! {
    static TURNS: (Rc<tokio::sync::Semaphore>, std::cell::Cell<usize>) =
        (Rc::new(tokio::sync::Semaphore::new(RUNNING)), Default::default());
    static RESTING: RefCell<HashMap<String, Rest>> = RefCell::default();
}

/// Whether it can be started with no tool at all. The other protocol leaves that to the agent.
fn answers(choice: &Choice) -> bool {
    let adapter = choice.agent.as_ref().map(|agent| &agent.adapter);
    matches!(adapter, Some(Adapter::Claude | Adapter::Codex))
}

/// Fills the list an editor asks for (`ai.agents` or `ai.models`), when it is one of these.
pub fn list(config: &crate::Config, key: &str) {
    match key {
        "ai.agents" => crate::catalog::set("ai.agents", agents(config)),
        "ai.models" => crate::catalog::set("ai.models", models(config)),
        _ => {}
    }
}

/// The services set up and the agents on this computer that can answer, as id and name.
pub fn agents(config: &crate::Config) -> Vec<(String, String)> {
    let services = ai_service::agents(config).into_iter();
    let installed = choices_in(config).into_iter().filter(answers);
    services
        .chain(installed.map(|choice| (choice.id, choice.name)))
        .collect()
}

/// Their models, as id and name.
fn models(config: &crate::Config) -> Vec<(String, String)> {
    let installed = choices_in(config);
    let installed = installed
        .iter()
        .filter(|choice| answers(choice))
        .filter_map(|choice| Some((&choice.name, choice.agent.as_ref()?)))
        .flat_map(|(name, agent)| {
            let known = models::of(agent).0;
            known.into_iter().filter_map(move |model| {
                let id = model["id"].as_str()?.to_owned();
                let title = model["name"].as_str().unwrap_or(&id).to_owned();
                Some((id, format!("{name}: {title}")))
            })
        });
    ai_service::models(config).into_iter().chain(installed).collect()
}

/// The agent asked, by what was typed.
fn pick(engine: &Rc<Engine>, wanted: &str) -> Result<Choice, String> {
    let list = choices(engine);
    let wanted = wanted.trim();
    if wanted.is_empty() {
        let own = engine.config().ai_assistant.default_agent.clone();
        let mut able: Vec<Choice> = list.into_iter().filter(answers).collect();
        if able.is_empty() {
            return Err(tr("ai.once.none").to_owned());
        }
        let at = able.iter().position(|choice| choice.id == own).unwrap_or(0);
        return Ok(able.swap_remove(at));
    }
    let named = |choice: &&Choice| choice.id.eq_ignore_ascii_case(wanted) || choice.name.eq_ignore_ascii_case(wanted);
    match list.iter().find(named) {
        Some(choice) if answers(choice) => Ok(choice.clone()),
        Some(choice) if choice.agent.is_some() => Err(trf("ai.once.tools", &[("agent", &choice.name)])),
        _ => Err(trf("ai.once.missing", &[("agent", wanted)])),
    }
}

/// The quick model of an agent, and its lowest effort: what is asked here is easy, and often.
fn quick(agent: &ai_runtime::Agent) -> (String, String) {
    if agent.adapter == Adapter::Claude {
        return ("haiku".into(), String::new());
    }
    let known = models::of(agent).0;
    let model = quick_of(&known);
    let id = model.map(|model| string(model, "id").to_owned()).unwrap_or_default();
    (id, "low".into())
}

/// The list says what each model is for: the one for easier tasks, else a fast one.
pub(super) fn quick_of(known: &[Value]) -> Option<&Value> {
    let about = |words: &[&str]| {
        known.iter().find(|model| {
            let about = string(model, "about").to_lowercase();
            words.iter().any(|word| about.contains(word))
        })
    };
    about(&["easier task", "simpler task"]).or_else(|| about(&["fast"]))
}

fn resting(id: &str, now: u64) -> Option<String> {
    RESTING.with_borrow(|all| {
        all.get(id)
            .filter(|rest| rest.until > now)
            .map(|rest| rest.said.clone())
    })
}

/// What the agent's words mean for whoever asked, and whether it is left alone for a while.
fn trouble(id: &str, name: &str, said: &str, limit: Option<Option<u64>>) -> String {
    let now = crate::fmt::now_ms();
    let (why, until) = match limit {
        Some(until) => (recovery::Why::Limit, until),
        None => {
            let (why, until) = recovery::read_failure(said, (now / 1000) as i64);
            (why, until.map(|at| at.max(0) as u64))
        }
    };
    let short: String = said.trim().chars().take(300).collect();
    let message = match why {
        recovery::Why::Limit => trf("ai.once.limit", &[("agent", name)]),
        recovery::Why::Person if recovery::wants_sign_in(said) => trf("ai.once.sign_in", &[("agent", name)]),
        recovery::Why::Connection => trf("ai.once.connection", &[("agent", name)]),
        _ => trf("ai.once.failed", &[("agent", name), ("said", &short)]),
    };
    if matches!(why, recovery::Why::Limit | recovery::Why::Person) {
        rest(id, until.map(|at| at * 1000), &message);
    }
    message
}

/// Leaves it alone until then (ms), or for a while that grows.
fn rest(id: &str, until: Option<u64>, said: &str) {
    let now = crate::fmt::now_ms();
    RESTING.with_borrow_mut(|all| {
        let times = all.get(id).map_or(0, |rest| rest.times);
        let wait = REST.saturating_mul(1 << times.min(8)).min(REST_MOST);
        let rest = Rest {
            until: until.unwrap_or(now + wait).max(now),
            times: times + 1,
            said: said.to_owned(),
        };
        all.insert(id.to_owned(), rest);
    });
}

/// It answers again, or was set up anew.
pub fn rested(id: &str) {
    RESTING.with_borrow_mut(|all| all.remove(id));
}

/// Why it is being left alone, if it is.
pub fn resting_now(id: &str) -> Option<String> {
    resting(id, crate::fmt::now_ms())
}

/// What one turn said.
#[derive(Default)]
struct Heard {
    text: String,
    failed: Option<String>,
    limit: Option<Option<u64>>,
}

/// A place in the line, given back however the wait ends.
struct Place;

impl Place {
    fn take() -> Option<Place> {
        TURNS.with(|(_, waiting)| (waiting.get() < RUNNING + WAITING).then(|| waiting.set(waiting.get() + 1)))?;
        Some(Place)
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        TURNS.with(|(_, waiting)| waiting.set(waiting.get().saturating_sub(1)));
    }
}

/// The service meant, if one is. With no agent named and none here, the first there is.
fn service(config: &crate::Config, wanted: &str) -> Result<Option<(String, ai_service::Service)>, String> {
    if let Some(found) = ai_service::named(config, wanted) {
        return Ok(Some(found));
    }
    // One that is off or gone: never another in its place.
    if wanted.trim().starts_with(ai_service::PREFIX) {
        return Err(tr("ai.service.gone").into());
    }
    if !wanted.trim().is_empty() || config.ai_services.is_empty() || choices_in(config).iter().any(answers) {
        return Ok(None);
    }
    let first = config.ai_services.iter().find(|(_, service)| service.enabled);
    Ok(first.map(|(id, service)| (id.clone(), service.clone())))
}

async fn ask_service(id: &str, service: &ai_service::Service, question: Question) -> Result<String, String> {
    let resting_id = format!("{}{id}", ai_service::PREFIX);
    if let Some(said) = resting(&resting_id, crate::fmt::now_ms()).filter(|_| !question.now) {
        return Err(said);
    }
    let _place = Place::take().ok_or_else(|| tr("ai.once.busy").to_owned())?;
    let turns = TURNS.with(|(turns, _)| turns.clone());
    let _turn = turns.acquire().await.map_err(|e| e.to_string())?;
    let answer = ai_service::ask(
        id,
        service,
        &question.model,
        &question.system,
        &question.prompt,
        question.limit,
    );
    match answer.await {
        Ok(text) => {
            rested(&resting_id);
            Ok(text)
        }
        Err(trouble) => {
            if let Some(until) = trouble.rest {
                rest(&resting_id, until, &trouble.said);
            }
            Err(trouble.said)
        }
    }
}

/// Asks and waits for the whole answer, or says in plain words what went wrong.
pub async fn ask(engine: &Rc<Engine>, question: Question) -> Result<String, String> {
    if let Some(answer) = crate::scenario::fakes::agent(&question.prompt, &question.model) {
        return answer;
    }
    #[cfg(test)]
    let pretend = FACTORY.with_borrow(Clone::clone).and_then(|make| make(&question.agent));
    #[cfg(not(test))]
    let pretend: Option<(String, Rc<dyn Backend>)> = None;
    if pretend.is_none() {
        let service = service(&engine.config(), &question.agent)?;
        if let Some((id, service)) = service {
            return ask_service(&id, &service, question).await;
        }
    }
    let (id, name, backend, model, effort) = {
        match pretend {
            Some((name, backend)) => (question.agent.clone(), name, backend, String::new(), String::new()),
            None => {
                let choice = pick(engine, &question.agent)?;
                let agent = choice.agent.ok_or_else(|| tr("ai.once.none").to_owned())?;
                let (model, effort) = quick(&agent);
                (choice.id, choice.name, Rc::new(agent) as Rc<dyn Backend>, model, effort)
            }
        }
    };
    if !question.now {
        if let Some(said) = resting(&id, crate::fmt::now_ms()) {
            return Err(said);
        }
    }
    let _place = Place::take().ok_or_else(|| tr("ai.once.busy").to_owned())?;
    let turns = TURNS.with(|(turns, _)| turns.clone());
    let _turn = turns.acquire().await.map_err(|e| e.to_string())?;
    let model = match question.model.trim() {
        "" => model,
        picked => picked.to_owned(),
    };
    let workspace = ai_runtime::Workspace::new()?;
    let turn = ai_runtime::Turn {
        system: question.system,
        prompt: question.prompt,
        cwd: workspace.0.clone(),
        mcp: None,
        resume: None,
        model,
        effort,
        images: Vec::new(),
    };
    let heard = Rc::new(RefCell::new(Heard::default()));
    let stop = Rc::new(tokio::sync::Notify::new());
    let sink: ai_runtime::Sink = {
        let (heard, stop) = (heard.clone(), stop.clone());
        Rc::new(move |event| {
            let mut heard = heard.borrow_mut();
            match event {
                Event::Text(text) if heard.text.len() + text.len() <= ANSWER => heard.text.push_str(&text),
                Event::Text(_) => stop.notify_one(),
                Event::Failed(said) => heard.failed = Some(said),
                Event::Limit { until, waiting } => {
                    heard.limit = Some(until);
                    if waiting {
                        stop.notify_one();
                    }
                }
                _ => {}
            }
        })
    };
    // Dropped at the limit, and with it the agent.
    let ran = tokio::time::timeout(question.limit, backend.run(turn, sink, stop)).await;
    drop(workspace);
    let heard = heard.take();
    let said = match (ran, heard.failed) {
        (Err(_), _) => {
            let seconds = question.limit.as_secs().to_string();
            return Err(trf("ai.once.slow", &[("agent", &name), ("seconds", &seconds)]));
        }
        (Ok(Err(said)), _) | (Ok(Ok(())), Some(said)) => said,
        (Ok(Ok(())), None) if heard.limit.is_some() && heard.text.trim().is_empty() => String::new(),
        (Ok(Ok(())), None) => {
            RESTING.with_borrow_mut(|all| all.remove(&id));
            return Ok(heard.text);
        }
    };
    Err(trouble(&id, &name, &said, heard.limit))
}

#[cfg(test)]
pub fn forget() {
    RESTING.take();
}

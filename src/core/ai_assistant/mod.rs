//! Ask AI: a chat beside any page with an agent already installed on this computer. Off by default;
//! while off nothing of it exists (no state, no child, no task). On, it keeps up to `CHATS` chats in
//! memory and on disk, sends the page the user is on (inspected and redacted by `ai_context`) with a
//! message, and runs one turn at a time through `ai_runtime`. The agent's only tools are Streamerz's
//! own MCP server, scoped to the turn by a secret token: every call it makes passes `gate` first,
//! which lets reads through, asks the user before changes (as far as the chat's permission says), and
//! refuses the rest. `turn` sends and follows a turn, `queue` holds the messages that wait for it, `gate`
//! decides on its calls, `ask` puts its questions in the chat, `work` keeps what it changed and takes it
//! back, `files` holds what is attached, `chats` finds and reads what was said, `models` knows what each
//! agent can run, `results` makes what a tool answered readable, `recipes` holds ready-made jobs, `starters`
//! the suggestions of each page and `notify` the status, its sounds and its notifications. `once` is apart:
//! one question from an action, with no chat and no tools.

mod ask;
mod chats;
mod files;
mod gate;
mod models;
mod notify;
pub mod once;
mod queue;
mod recipes;
mod recovery;
mod results;
mod starters;
mod store;
mod turn;
mod work;

pub use ask::TOOL as ASK_TOOL;
pub use files::attachment;
pub use gate::{approved, done, gate};
pub use notify::status;
use notify::Outcome;
pub use recipes::{for_agents as recipes_for_agents, Custom as CustomRecipe};
pub use recovery::resume_at_start;
use recovery::{Parked, Request};
use starters::starters;
pub use store::wait_for_saves;
use turn::send;

use super::ai_context::{self, Packet, Refused};
use super::ai_runtime::{self, Backend, Event, Sign};
use crate::engine::Engine;
use crate::i18n::{tr, trf};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

/// Chats kept in memory.
pub const CHATS: usize = 30;
/// Entries kept per chat.
pub const RECORDS: usize = 128;
/// Text kept over all chats.
pub const BUDGET: usize = 2 * 1024 * 1024;
/// Entries a read returns.
const PAGE: usize = 32;
/// Earlier messages replayed to an agent that keeps no conversation of its own.
const HISTORY: usize = 32 * 1024;
/// The longest message.
const MESSAGE: usize = 16 * 1024;

/// What is saved: whether the assistant is on, and its choices.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub enabled: bool,
    /// The agent a new chat starts with (its id), empty for the first one that can chat.
    pub default_agent: String,
    /// The model and effort a new chat starts with, empty for the agent's own choice.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub default_model: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub default_effort: String,
    pub approval_mode: Mode,
    pub include_context: bool,
    /// Models kept at the top of the list, as `agent/model`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub favorites: Vec<String>,
    /// A short sound when it finishes, stops or needs an answer.
    pub sounds: bool,
    /// A notification of the system for the same, while the window isn't the one in use.
    pub notify: bool,
    /// The chat's size over a page (width, height), 0 for automatic.
    pub panel: (u32, u32),
    /// Recipes the streamer wrote.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub recipes: Vec<CustomRecipe>,
    /// Agents that speak the Agent Client Protocol, set up by hand.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub custom_agents: Vec<CustomAgent>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            enabled: false,
            default_agent: String::new(),
            default_model: String::new(),
            default_effort: String::new(),
            approval_mode: Mode::Confirm,
            include_context: true,
            favorites: Vec::new(),
            sounds: true,
            notify: true,
            panel: (0, 0),
            recipes: Vec::new(),
            custom_agents: Vec::new(),
        }
    }
}

impl Settings {
    pub fn is_default(&self) -> bool {
        *self == Settings::default()
    }
}

/// How far a chat goes without asking.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Mode {
    /// Asks before every change.
    #[default]
    Confirm,
    /// Streamerz's own changes run, those to actions with an undo. Deleting and acting outside it are asked.
    #[serde(alias = "applyDirect")]
    Direct,
    /// Never asks.
    Full,
    /// Changes nothing: it looks, asks and answers with a plan.
    Plan,
}

impl Mode {
    fn id(self) -> &'static str {
        match self {
            Mode::Confirm => "confirm",
            Mode::Direct => "direct",
            Mode::Full => "full",
            Mode::Plan => "plan",
        }
    }
    fn of(id: &str) -> Option<Mode> {
        Self::ALL.into_iter().find(|mode| mode.id() == id)
    }
    pub const ALL: [Mode; 4] = [Mode::Confirm, Mode::Direct, Mode::Full, Mode::Plan];
}

/// An ACP agent set up by hand: its program and arguments (no shell).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct CustomAgent {
    pub id: String,
    pub name: String,
    pub command: String,
    pub args: Vec<String>,
}

pub fn enabled(engine: &Rc<Engine>) -> bool {
    engine.config().ai_assistant.enabled
}

// Agents

/// An agent the assistant can chat with, or one it can only name.
#[derive(Clone)]
pub struct Choice {
    pub id: String,
    pub name: String,
    /// `cli`, `acp`, `terminal` or `config`.
    pub transport: &'static str,
    pub agent: Option<ai_runtime::Agent>,
}

/// The agents on this computer as the assistant sees them. Reads files only: nothing is started.
pub fn choices(engine: &Rc<Engine>) -> Vec<Choice> {
    choices_in(&engine.config())
}

fn choices_in(config: &crate::Config) -> Vec<Choice> {
    let server = crate::agents::Server::this(mcp_url(config));
    let places = crate::agents::Places::here();
    let mut list: Vec<Choice> = crate::agents::found(&places, &server)
        .into_iter()
        .map(|found| {
            let adapter = ai_runtime::adapter_for(found.kind.id).filter(|_| found.cli.is_some());
            let transport = match (&adapter, &found.cli) {
                (Some(adapter), _) => adapter.transport(),
                (None, Some(_)) => "terminal",
                (None, None) => "config",
            };
            Choice {
                id: found.kind.id.to_owned(),
                name: found.kind.name.to_owned(),
                transport,
                agent: adapter
                    .zip(found.cli)
                    .map(|(adapter, program)| ai_runtime::Agent { program, adapter }),
            }
        })
        .collect();
    for custom in &config.ai_assistant.custom_agents {
        let program = std::path::PathBuf::from(&custom.command);
        let found =
            program.is_absolute() && crate::sandbox::host_has(&program) || places.find(&custom.command).is_some();
        let program = if program.is_absolute() {
            Some(program)
        } else {
            places.find(&custom.command)
        };
        list.push(Choice {
            id: format!("custom:{}", custom.id),
            name: custom.name.clone(),
            transport: "acp",
            agent: program.filter(|_| found).map(|program| ai_runtime::Agent {
                program,
                adapter: ai_runtime::Adapter::Acp(custom.args.clone()),
            }),
        });
    }
    list
}

type Factory = Rc<dyn Fn(&str) -> Option<(String, Rc<dyn Backend>)>>;

thread_local! {
    /// Tests put a pretend agent here.
    static FACTORY: RefCell<Option<Factory>> = const { RefCell::new(None) };
    static STATE: RefCell<Option<Assistant>> = const { RefCell::new(None) };
}

/// A pretend agent as `use_backend` takes it.
#[cfg(test)]
pub fn ai_backend(name: &str, backend: impl Backend + 'static) -> (String, Rc<dyn Backend>) {
    (name.to_owned(), Rc::new(backend))
}

#[cfg(test)]
pub fn use_backend(factory: Option<Factory>) {
    FACTORY.set(factory);
}

/// The agent to chat with by id: its name and how it runs.
fn backend(engine: &Rc<Engine>, id: &str) -> Option<(String, Rc<dyn Backend>)> {
    if let Some(factory) = FACTORY.with_borrow(Clone::clone) {
        return factory(id);
    }
    choices(engine)
        .into_iter()
        .find(|choice| choice.id == id)
        .and_then(|choice| {
            choice
                .agent
                .map(|agent| (choice.name, Rc::new(agent) as Rc<dyn Backend>))
        })
}

fn mcp_url(config: &crate::Config) -> String {
    let websocket = &config.websockets;
    super::read::mcp_url(&websocket.address, websocket.port.into(), &websocket.endpoint)
}

// State

/// A context summary: its text and size, or why the page can't be sent.
type Summary = Result<(String, usize, bool), Refused>;

/// A chat, as it is kept on disk too (`store`).
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Session {
    id: String,
    title: String,
    agent: String,
    updated: String,
    entries: VecDeque<Value>,
    /// Earlier entries were let go for room.
    dropped: bool,
    /// The agent's own handle of this conversation.
    provider: Option<String>,
    mode: Mode,
    /// The agent's model and effort, empty for its own choice.
    model: String,
    effort: String,
    /// What the streamer always allows in this chat (`gate::grant`).
    grants: Vec<String>,
    /// The page the agent already has in its own conversation: the same one isn't sent twice.
    page: Option<u64>,
    /// The exact model that answered last, as the agent said it.
    answered: String,
    seq: u64,
    /// The last request with all that went along, to go on with it.
    #[serde(default)]
    request: Option<Request>,
    /// The last turn didn't end by itself: there is something to go on with.
    #[serde(default)]
    cut: bool,
    /// Cut off, and what happens next (`recovery`).
    #[serde(default)]
    parked: Option<Parked>,
    #[serde(default)]
    luck: recovery::Luck,
    /// When a turn of it was last known to run, for the next start: null while none does.
    #[serde(default)]
    running: Option<u64>,
    /// Messages that wait for the work before them, and whether they wait for the streamer too.
    #[serde(default)]
    queued: Vec<queue::Queued>,
    #[serde(default)]
    held: bool,
    /// What the request under way did so far.
    #[serde(default)]
    work: work::Work,
    /// What the agent doesn't know yet: something it did was undone, or the chat was taken back.
    #[serde(default)]
    news: Vec<String>,
    /// What was typed and not sent.
    #[serde(default)]
    draft: chats::Typed,
    /// Why the last request ended with a problem.
    #[serde(default)]
    error: Option<String>,
    /// The permission a plan goes back to when it is carried out.
    #[serde(default)]
    before_plan: Mode,
    /// How much of the conversation fits what the agent can keep: used, of how much.
    #[serde(default)]
    room: Option<(u64, u64)>,
}

impl Session {
    /// It goes on by itself at a known time.
    fn waits(&self) -> bool {
        self.parked.as_ref().is_some_and(|parked| parked.at.is_some())
    }
    fn bytes(&self) -> usize {
        self.entries.iter().map(|entry| entry.to_string().len()).sum()
    }
}

/// Something the turn waits for the streamer to answer.
struct Pending {
    entry: String,
    /// What "Always allow" would allow in this chat.
    grant: String,
    how: How,
}

enum How {
    /// A change to allow: the core's own question.
    Prompt(u64),
    /// Questions of the agent's (`ask`), and who waits for the answers.
    Question(Option<tokio::sync::oneshot::Sender<Value>>),
}

impl Pending {
    fn prompt(&self) -> Option<u64> {
        match self.how {
            How::Prompt(id) => Some(id),
            How::Question(_) => None,
        }
    }
}

struct Turn {
    id: String,
    session: String,
    token: String,
    stop: Rc<tokio::sync::Notify>,
    task: Option<tokio::task::AbortHandle>,
    /// The entry the agent's text goes into.
    answer: String,
    stopping: bool,
    /// Stopped for a message the streamer sent into it, which goes out next.
    redirect: bool,
    /// Why the streamer said no, by question.
    reasons: Vec<(u64, String)>,
    /// The agent's call ids and broker call ids, by tool card.
    calls: Vec<(String, String)>,
    pending: Vec<Pending>,
    /// The setup before each edit the broker let through.
    edits: Vec<work::Edit>,
    /// Calls let through and not finished yet, with who agreed (see `prompts::Agreed`).
    open: Vec<(String, super::prompts::Agreed)>,
    /// The agent said it can't go on, and what it knows of the usage limit.
    failed: Option<String>,
    limit: Option<Option<u64>>,
    /// Let go by Streamerz itself, and why.
    cut: Option<recovery::Why>,
    /// When it was asked to end: an agent that doesn't is left behind.
    leaving: Option<u64>,
    /// It said or did something: whatever cuts it off now is a new trouble.
    moved: bool,
    since: u64,
    /// What it does now and since when, when it last gave a sign of life, and when the window heard of one.
    phase: Phase,
    phase_since: u64,
    heard: u64,
    told: u64,
    /// Text since the budget was last counted.
    unchecked: usize,
}

/// What an agent does while it has nothing new to show.
#[derive(Clone, Debug, PartialEq)]
enum Phase {
    Starting,
    Waiting,
    Thinking,
    Writing,
    /// The tool whose arguments it writes, and their size.
    Preparing(String, usize),
    Retrying(u64, u64),
}

struct Assistant {
    rev: u64,
    next: u64,
    sessions: Vec<Session>,
    active: Option<String>,
    turn: Option<Turn>,
    /// The chat that worked last.
    last: Option<String>,
    /// What was typed for a chat that doesn't exist yet.
    unsent: chats::Typed,
    /// Inspected packets: what was shown is what is sent.
    pins: Vec<(String, Packet)>,
    /// Test agent results: (agent, passed, detail).
    tests: Vec<(String, bool, String)>,
    /// A message another page prepared (the overlay generator): text and extra context.
    draft: Option<(u64, String, Value)>,
    /// The context strip's last summary, by origin.
    summary: Option<(String, Summary)>,
    /// How the last turn ended, until it was looked at.
    outcome: Option<Outcome>,
    /// The agents found, and when: finding them reads their config files, too much for every word.
    agents: Option<(std::time::Instant, Vec<Choice>)>,
    /// The window is told of new text soon (see `turn::streamed`).
    telling: bool,
    /// Waits to go on with a chat that was cut off.
    timer: Option<tokio::task::AbortHandle>,
    /// When the chats were last written to disk.
    saved_at: u64,
}

impl Assistant {
    fn new() -> Self {
        Assistant {
            rev: 1,
            next: 1,
            sessions: Vec::new(),
            active: None,
            turn: None,
            last: None,
            unsent: Default::default(),
            pins: Vec::new(),
            tests: Vec::new(),
            draft: None,
            summary: None,
            outcome: None,
            agents: None,
            telling: false,
            timer: None,
            saved_at: 0,
        }
    }
    fn id(&mut self, prefix: &str) -> String {
        self.next += 1;
        format!("{prefix}{}", self.next)
    }
    /// The chat on screen.
    fn active(&self) -> Option<&Session> {
        let id = self.active.as_deref()?;
        self.sessions.iter().find(|session| session.id == id)
    }
    fn session(&mut self, id: &str) -> Option<&mut Session> {
        self.sessions.iter_mut().find(|session| session.id == id)
    }
    fn entry(&mut self, session: &str, id: &str) -> Option<&mut Value> {
        self.session(session)?
            .entries
            .iter_mut()
            .find(|entry| entry["id"] == id)
    }
    /// Adds an entry to a chat, letting the oldest finished ones go past the limits.
    fn push(&mut self, session: &str, entry: Value) {
        let protected: Vec<String> = self
            .turn
            .iter()
            .flat_map(|turn| {
                turn.pending
                    .iter()
                    .map(|p| p.entry.clone())
                    .chain([turn.answer.clone()])
            })
            .collect();
        if let Some(chat) = self.session(session) {
            chat.seq += 1;
            chat.updated = crate::engine::globals::iso_now();
            chat.entries.push_back(entry);
            while chat.entries.len() > RECORDS {
                let Some(at) = chat
                    .entries
                    .iter()
                    .position(|e| !protected.iter().any(|p| e["id"] == p.as_str()))
                else {
                    break;
                };
                chat.entries.remove(at);
                chat.dropped = true;
            }
        }
        self.trim();
    }
    /// Keeps all chats under `BUDGET`, oldest finished entries first.
    fn trim(&mut self) {
        let mut total: usize = self.sessions.iter().map(Session::bytes).sum();
        let busy = self.turn.as_ref().map(|turn| turn.session.clone());
        let mut order: Vec<usize> = (0..self.sessions.len()).collect();
        order.sort_by(|a, b| self.sessions[*a].updated.cmp(&self.sessions[*b].updated));
        for index in order {
            while total > BUDGET {
                let session = &mut self.sessions[index];
                if busy.as_deref() == Some(session.id.as_str()) && session.entries.len() <= 2 {
                    break;
                }
                let Some(entry) = session.entries.pop_front() else {
                    break;
                };
                total -= entry.to_string().len();
                session.dropped = true;
            }
        }
    }
    fn changed(&mut self) {
        self.rev += 1;
        crate::host::assistant();
    }
}

/// Runs `f` on the assistant, made when first needed. None while it is off.
fn with<T>(engine: &Rc<Engine>, f: impl FnOnce(&mut Assistant) -> T) -> Option<T> {
    if !enabled(engine) {
        return None;
    }
    STATE.with_borrow_mut(|state| Some(f(state.get_or_insert_with(store::load))))
}

/// Runs `f` on the assistant if it exists (an event of a turn that outlived nothing).
fn with_existing<T>(f: impl FnOnce(&mut Assistant) -> T) -> Option<T> {
    STATE.with_borrow_mut(|state| state.as_mut().map(f))
}

/// Whether anything of the assistant is held in memory (the tests check it is nothing while off).
pub fn allocated() -> bool {
    STATE.with_borrow(Option::is_some)
}

/// Ends the turn: the agent is told to stop, the child goes, open questions are answered No.
fn stop_turn(assistant: &mut Assistant) -> Vec<u64> {
    let Some(turn) = assistant.turn.as_mut() else {
        return Vec::new();
    };
    turn.stopping = true;
    turn.leaving.get_or_insert_with(crate::fmt::now_ms);
    turn.stop.notify_one();
    asked(std::mem::take(&mut turn.pending))
}

/// The core's own questions among these. The agent's close as they are let go.
fn asked(pending: Vec<Pending>) -> Vec<u64> {
    pending.iter().filter_map(Pending::prompt).collect()
}

fn decline(prompts: Vec<u64>) {
    for prompt in prompts {
        let _ = super::prompts::answer(prompt, json!(false));
    }
}

/// Turns the assistant off: the turn stops, its child goes, its questions close, and everything of it
/// is let go. The chats stay on disk, and nothing goes on by itself.
fn shut_down() {
    let taken = STATE.with_borrow_mut(Option::take);
    if let Some(mut assistant) = taken {
        if let Some(timer) = assistant.timer.take() {
            timer.abort();
        }
        for chat in &mut assistant.sessions {
            chat.running = None;
            if let Some(parked) = &mut chat.parked {
                parked.at = None;
            }
        }
        store::save(&mut assistant);
        let prompts = stop_turn(&mut assistant);
        if let Some(task) = assistant.turn.as_ref().and_then(|turn| turn.task.clone()) {
            task.abort();
        }
        decline(prompts);
    }
    crate::host::assistant();
}

// The model

fn health(state: &str, text: &str, reason: &str) -> Value {
    json!({"state": state, "text": text, "reason": reason})
}

/// How long the agents found are good for.
const AGENTS_FOR: std::time::Duration = std::time::Duration::from_secs(20);

fn agent_choices(engine: &Rc<Engine>, assistant: &mut Assistant) -> Vec<Value> {
    if assistant
        .agents
        .as_ref()
        .is_none_or(|(at, _)| at.elapsed() > AGENTS_FOR)
    {
        assistant.agents = Some((std::time::Instant::now(), choices(engine)));
    }
    let known = assistant
        .agents
        .as_ref()
        .map(|(_, list)| list.as_slice())
        .unwrap_or_default();
    known
        .iter()
        .map(|choice| {
            let tested = assistant.tests.iter().find(|(id, _, _)| *id == choice.id);
            let eligible = choice.agent.is_some();
            let (state, text, reason) = match (eligible, tested) {
                (false, _) if choice.transport == "terminal" => {
                    ("off", tr("ai.agent.terminal"), tr("ai.agent.terminal_about"))
                }
                (false, _) => ("off", tr("ai.agent.setup_only"), tr("ai.agent.setup_only_about")),
                (true, Some((_, true, _))) => ("up", tr("ai.agent.ready"), ""),
                (true, Some((_, false, detail))) => ("down", tr("ai.agent.failed"), detail.as_str()),
                (true, None) => ("standby", tr("ai.agent.untested"), tr("ai.agent.untested_about")),
            };
            let (models, models_state) = choice.agent.as_ref().map_or_else(Default::default, models::of);
            json!({"id": choice.id, "name": choice.name, "transport": choice.transport, "eligible": eligible,
                "brand": super::pages::agent_logo(&choice.id), "models": models, "modelsState": models_state,
                "health": health(state, text, reason)})
        })
        .collect()
}

/// An agent's name, or its id when it is gone.
fn choices_of(known: &[Choice], id: &str) -> String {
    known
        .iter()
        .find(|choice| choice.id == id)
        .map_or_else(|| id.to_owned(), |choice| choice.name.clone())
}

/// The agent a chat goes to: the one asked for, else the default, else the first that can chat.
fn pick_agent(engine: &Rc<Engine>, agents: &[Value], wanted: &str) -> Option<String> {
    let default = engine.config().ai_assistant.default_agent.clone();
    [wanted, default.as_str()]
        .iter()
        .filter(|id| !id.is_empty())
        .find(|id| {
            agents
                .iter()
                .any(|agent| agent["id"] == **id && agent["eligible"] == true)
                || FACTORY.with_borrow(Option::is_some) && backend(engine, id).is_some()
        })
        .map(|id| (*id).to_owned())
        .or_else(|| {
            agents
                .iter()
                .find(|agent| agent["eligible"] == true)
                .and_then(|agent| agent["id"].as_str().map(str::to_owned))
        })
}

fn state_name(assistant: &Assistant, has_agent: bool) -> &'static str {
    match &assistant.turn {
        Some(turn) if turn.stopping => "stopping",
        Some(turn) if !turn.pending.is_empty() => "review",
        Some(_) => "streaming",
        None if !has_agent => "no_agent",
        None if assistant.active().is_some_and(|chat| chat.parked.is_some()) => "waiting",
        None if assistant.active().is_some_and(|chat| chat.error.is_some()) => "error",
        None => "ready",
    }
}

/// The context strip: what goes with the next message from the page `origin`.
/// `collected` is computed outside `STATE`'s `RefCell` borrow so collecting context from pages like
/// `mcp` (`agents` tab) can safely read `ai_assistant::tests()` without re-entering `STATE`.
fn context(assistant: &mut Assistant, origin: &Value, include: bool, collected: Option<(String, Summary)>) -> Value {
    if !include {
        return json!({"state": "off", "summary": tr("ai.context.off"), "packet": null});
    }
    let domain = origin["domain"].as_str().unwrap_or_default();
    if domain.is_empty() {
        return json!({"state": "off", "summary": tr("ai.context.none"), "packet": null});
    }
    if let Some((key, made)) = collected {
        assistant.summary = Some((key, made));
    }
    let pinned = assistant.pins.iter().find(|(_, packet)| packet.domain == domain);
    match &assistant.summary.as_ref().map(|(_, made)| made) {
        Some(Ok((summary, bytes, trimmed))) => {
            json!({"state": if pinned.is_some() { "pinned" } else { "live" }, "summary": summary, "trimmed": trimmed,
            "source": "page", "packet": null, "packetId": pinned.map(|(id, _)| id.clone()), "bytes": bytes, "limitBytes": ai_context::LIMIT})
        }
        Some(Err(Refused(reason))) => json!({"state": "failed", "summary": reason, "packet": null,
            "limitBytes": ai_context::LIMIT, "neededBytes": null}),
        None => {
            json!({"state": "loading", "summary": tr("ai.context.pending"), "packet": null, "limitBytes": ai_context::LIMIT, "neededBytes": null})
        }
    }
}

/// The assistant's model: off, or the chat, its agents and what can be done (`view`: `sessionId`,
/// `origin: {domain, view, generation}`).
pub fn read(engine: &Rc<Engine>, view: &Value) -> Value {
    let settings = engine.config().ai_assistant.clone();
    let origin = &view["origin"];
    let domain = origin["domain"].as_str().unwrap_or_default();
    let need_summary = if settings.enabled && settings.include_context && !domain.is_empty() {
        let key = format!("{domain}:{}", origin["view"]);
        let stale = with(engine, |assistant| {
            assistant.summary.as_ref().is_none_or(|(known, _)| *known != key)
        })
        .unwrap_or(false);
        stale.then(|| {
            let made = ai_context::collect(
                engine,
                domain,
                &origin["view"],
                origin["generation"].as_u64().unwrap_or(0),
            )
            .map(|packet| (packet.summary, packet.json.len(), packet.trimmed));
            (key, made)
        })
    } else {
        None
    };
    let model = with(engine, |assistant| {
        if let Some(id) = view["sessionId"]
            .as_str()
            .filter(|id| assistant.sessions.iter().any(|s| s.id == *id))
        {
            assistant.active = Some(id.to_owned());
        }
        let agents = agent_choices(engine, assistant);
        let context = context(assistant, origin, settings.include_context, need_summary);
        let active = assistant.active.clone();
        let session = active
            .as_deref()
            .and_then(|id| assistant.sessions.iter().find(|s| s.id == id));
        let agent = session
            .map(|s| s.agent.clone())
            .or_else(|| pick_agent(engine, &agents, view["agentId"].as_str().unwrap_or_default()));
        let mode = session.map(|s| s.mode).unwrap_or(settings.approval_mode);
        // The saved model is the default agent's: another agent starts with its own.
        let (model, effort) = match session {
            Some(s) => (s.model.clone(), s.effort.clone()),
            None if agent.as_deref() == Some(settings.default_agent.as_str()) => {
                (settings.default_model.clone(), settings.default_effort.clone())
            }
            None => Default::default(),
        };
        let (timeline, older, seq) = match session {
            Some(session) => {
                let pending: Vec<&str> = assistant
                    .turn
                    .iter()
                    .flat_map(|turn| turn.pending.iter().map(|p| p.entry.as_str()))
                    .collect();
                let skip = session.entries.len().saturating_sub(PAGE);
                let mut shown: Vec<Value> = session
                    .entries
                    .iter()
                    .take(skip)
                    .filter(|entry| {
                        // What was asked and answered always shows: a long build pushes only its steps out.
                        matches!(entry["kind"].as_str(), Some("user" | "assistant"))
                            || pending.iter().any(|id| entry["id"] == *id)
                    })
                    .cloned()
                    .collect();
                shown.extend(session.entries.iter().skip(skip).cloned());
                // A tool's full arguments and answer stay here (`step`): the window shows their summaries.
                for entry in &mut shown {
                    if entry["kind"] == "end" {
                        work::strip(engine, entry);
                    }
                    if let Some(entry) = entry.as_object_mut().filter(|entry| entry["kind"] == "tool") {
                        entry.remove("args");
                        entry.remove("result");
                    }
                }
                (shown, skip > 0 || session.dropped, session.seq)
            }
            None => (Vec::new(), false, 0),
        };
        let sessions: Vec<Value> = assistant
            .sessions
            .iter()
            .rev()
            .map(|session| {
                let turn = assistant.turn.as_ref().filter(|turn| turn.session == session.id);
                let state = match turn {
                    Some(turn) if !turn.pending.is_empty() => "asking",
                    Some(_) => "working",
                    None if session.waits() => "waiting",
                    None if session.parked.is_some() => "held",
                    None if !session.queued.is_empty() => "queued",
                    None if session.error.is_some() => "failed",
                    None if !session.draft.is_empty() => "draft",
                    None => "",
                };
                json!({"id": session.id, "title": session.title, "agentId": session.agent, "updatedAt": session.updated,
                    "running": turn.is_some(), "waiting": session.waits(), "state": state,
                    "stateText": crate::i18n::lookup(&format!("ai.chat_state.{state}")).unwrap_or_default(),
                    "shownAt": crate::fmt::shown_iso(&session.updated, true)})
            })
            .collect();
        let state = state_name(assistant, agent.is_some());
        let mut activity = notify::of(assistant);
        activity["live"] = notify::live(assistant);
        // The exact model: what the agent said it runs, else what the list says of the one picked.
        let known = agents
            .iter()
            .find(|choice| Some(choice["id"].as_str().unwrap_or_default()) == agent.as_deref())
            .and_then(|choice| choice["models"].as_array())
            .map(Vec::as_slice)
            .unwrap_or_default();
        let answered = session.map(|s| s.answered.as_str()).unwrap_or_default();
        let model_name = if !answered.is_empty() {
            models::name_of(known, answered)
        } else {
            known
                .iter()
                .find(|choice| {
                    if model.is_empty() {
                        choice["own"] == true
                    } else {
                        choice["id"] == model.as_str()
                    }
                })
                .and_then(|choice| choice["name"].as_str())
                .unwrap_or(&model)
                .to_owned()
        };
        let domain = view["origin"]["domain"].as_str().unwrap_or_default();
        // Only the last word of a chat offers to carry out its plan.
        let plan = session
            .and_then(|s| s.entries.back())
            .is_some_and(|entry| entry["plan"] == true);
        let typed = session.map_or(&assistant.unsent, |s| &s.draft);
        // Another chat's work holds this one's messages back: the window says which.
        let working = assistant.turn.as_ref().map(|turn| turn.session.clone());
        json!({"domain": "ai_assistant", "version": 1, "rev": assistant.rev, "enabled": true, "state": state, "activity": activity,
            "agentId": agent, "model": model, "modelName": model_name, "effort": effort, "favorites": settings.favorites, "agents": agents, "sessionId": active, "sessions": sessions,
            "turnId": assistant.turn.as_ref().map(|turn| turn.id.clone()), "seq": seq, "mode": mode.id(),
            "includeContext": settings.include_context, "context": context,
            "starters": starters(domain), "recipes": recipes::list(&settings), "timeline": timeline, "older": older,
            "waiting": assistant.active().map_or(Value::Null, recovery::shown),
            "queue": session.map_or(Value::Null, |s| queue::shown(assistant, s)), "workingId": working, "plan": plan,
            "typed": typed,
            "room": session.and_then(|s| s.room).map(|(used, of)| json!({"used": used, "of": of})),
            "draft": assistant.draft.as_ref().map(|(id, text, extra)| json!({"id": id, "text": text, "brief": !extra.is_null()})),
            "panel": {"w": settings.panel.0, "h": settings.panel.1},
            "limits": {"chats": CHATS, "records": RECORDS, "bytes": BUDGET},
            "actions": [], "error": session.and_then(|s| s.error.as_ref()).map(|detail| json!({"code": "assistant", "title": tr("ai.error.title"), "detail": detail, "retry": ""}))})
    });
    model.unwrap_or_else(|| json!({"domain": "ai_assistant", "version": 1, "rev": 0, "enabled": false}))
}

// Actions

fn string<'a>(value: &'a Value, key: &str) -> &'a str {
    value[key].as_str().unwrap_or_default()
}

fn new_session(assistant: &mut Assistant, agent: &str, settings: &Settings) -> String {
    let id = assistant.id("chat");
    while assistant.sessions.len() >= CHATS {
        let busy = assistant.turn.as_ref().map(|turn| turn.session.clone());
        let Some(oldest) = assistant
            .sessions
            .iter()
            .enumerate()
            .filter(|(_, session)| busy.as_deref() != Some(session.id.as_str()))
            // One with something left to do goes last.
            .min_by_key(|(_, session)| (session.waits() || !session.queued.is_empty(), session.updated.clone()))
            .map(|(index, _)| index)
        else {
            break;
        };
        assistant.sessions.remove(oldest);
    }
    assistant.sessions.push(Session {
        id: id.clone(),
        title: tr("ai.chat.untitled").to_owned(),
        agent: agent.to_owned(),
        updated: crate::engine::globals::iso_now(),
        entries: VecDeque::new(),
        dropped: false,
        provider: None,
        mode: settings.approval_mode,
        model: if agent == settings.default_agent {
            settings.default_model.clone()
        } else {
            String::new()
        },
        effort: if agent == settings.default_agent {
            settings.default_effort.clone()
        } else {
            String::new()
        },
        grants: Vec::new(),
        page: None,
        answered: String::new(),
        seq: 0,
        request: None,
        cut: false,
        parked: None,
        luck: Default::default(),
        running: None,
        queued: Vec::new(),
        held: false,
        work: Default::default(),
        news: Vec::new(),
        draft: Default::default(),
        error: None,
        before_plan: Mode::Confirm,
        room: None,
    });
    assistant.active = Some(id.clone());
    id
}

/// Another page hands the assistant a prepared request (the overlay generator's "Customize with AI"):
/// the text goes into the composer, editable, and `extra` goes with the next message as its draft
/// context when page context is on. Nothing is sent. While the assistant is off, the user is asked to
/// turn it on first.
pub fn open_with_context(engine: &Rc<Engine>, prompt: &str, extra: Value) -> Result<Value, String> {
    if !enabled(engine) {
        return Ok(offer(engine, Some((prompt.to_owned(), extra))));
    }
    let mut extra = extra;
    let mut withheld = 0;
    ai_context::redact(&mut extra, &mut withheld);
    with(engine, |assistant| {
        let id = assistant.next + 1;
        assistant.next = id;
        assistant.draft = Some((id, prompt.to_owned(), extra));
        assistant.changed();
        json!({"state": "done", "draftId": id, "intent": {"op": "ask"}})
    })
    .ok_or(tr("ai.off").into())
}

type Prepared = Option<(String, Value)>;
thread_local! {
    /// The question whether to turn the assistant on is on screen, with what to ask after a yes.
    static OFFERED: RefCell<Option<Prepared>> = const { RefCell::new(None) };
}

/// Asks, on the page the user is on, whether to turn the assistant on. After a yes its chat opens there
/// with `then` ready to send. Only the window can say yes.
fn offer(engine: &Rc<Engine>, then: Prepared) -> Value {
    let asking = json!({"state": "asking"});
    // Pressed again while the question waits: the newest request is the one that opens.
    if OFFERED.replace(Some(then)).is_some() {
        return asking;
    }
    let agents: Vec<Value> = choices(engine)
        .iter()
        .filter(|choice| choice.agent.is_some())
        .map(|choice| json!({"label": choice.name, "health": "up"}))
        .collect();
    let none = agents.is_empty();
    let (_, answer) = super::prompts::report_private(super::prompts::Report {
        title: tr("ai.offer.title").into(),
        text: tr(if none {
            "mcp.assistant.no_agents"
        } else {
            "ai.offer.text"
        })
        .into(),
        groups: if none {
            vec![]
        } else {
            vec![json!({"title": tr("ai.offer.agents"), "rows": agents})]
        },
        yes: tr("ai.offer.yes").into(),
        blocked: false,
    });
    let engine = engine.clone();
    tokio::task::spawn_local(async move {
        let yes = answer.await.unwrap_or(false);
        let then = OFFERED.take().flatten();
        if !yes {
            return;
        }
        let _ = set_enabled(&engine, true);
        if let Some((prompt, extra)) = then {
            let _ = open_with_context(&engine, &prompt, extra);
        }
        crate::host::ask();
    });
    asking
}

/// Turns the assistant on or off. Off stops what runs and lets go of every chat.
pub fn set_enabled(engine: &Rc<Engine>, on: bool) -> Result<Value, String> {
    if !on {
        shut_down();
    }
    engine.change(|config| config.ai_assistant.enabled = on);
    crate::host::assistant();
    Ok(json!({"state": "done", "enabled": on}))
}

/// One of the assistant's operations (`value` holds its arguments).
/// `window`: it comes from Streamerz's own window. Only there can a change be allowed, a file of this
/// computer be read, or asking be turned off: whoever else reaches the API may be the one asking.
pub fn act(engine: &Rc<Engine>, action: &str, value: &Value, window: bool) -> Result<Value, String> {
    let loosens = match action {
        "allow" | "answer" | "do_plan" => true,
        "set_mode" => value["mode"] == "full",
        // By its place, anyone could have any file of this computer read into the chat.
        "attach" => value["path"].is_string(),
        _ => false,
    };
    if loosens && !window {
        return Err(tr("ai.gate.window").into());
    }
    match action {
        "set_enabled" => return set_enabled(engine, value["enabled"].as_bool().ok_or("enabled: true or false")?),
        // Its shortcut, pressed while it is off.
        "offer" if enabled(engine) => return Ok(json!({"state": "done", "intent": {"op": "ask"}})),
        "offer" => return Ok(offer(engine, None)),
        "context" => {
            let include = value["include"].as_bool().ok_or("include: true or false")?;
            engine.change(|config| config.ai_assistant.include_context = include);
            with(engine, |assistant| {
                assistant.pins.clear();
                assistant.changed();
            });
            return Ok(json!({"state": "done"}));
        }
        "set_default" => {
            let id = string(value, "agentId").to_owned();
            engine.change(|config| {
                config.ai_assistant.default_agent = id;
                config.ai_assistant.default_model.clear();
                config.ai_assistant.default_effort.clear();
            });
            crate::host::assistant();
            return Ok(json!({"state": "done"}));
        }
        "panel" => {
            let size = |key: &str| value[key].as_f64().map_or(0, |n| n.clamp(0., 8192.) as u32);
            let panel = (size("w"), size("h"));
            if engine.config().ai_assistant.panel != panel {
                engine.change(|config| config.ai_assistant.panel = panel);
            }
            return Ok(json!({"state": "done"}));
        }
        "favorite" => {
            let key = format!("{}/{}", string(value, "agentId"), string(value, "model"));
            let on = value["on"].as_bool().ok_or("on: true or false")?;
            engine.change(|config| {
                let favorites = &mut config.ai_assistant.favorites;
                favorites.retain(|known| *known != key);
                if on {
                    favorites.push(key);
                }
            });
            crate::host::assistant();
            return Ok(json!({"state": "done"}));
        }
        "recipe_read" => return recipes::read(engine, string(value, "id")),
        "recipe_save" => return recipes::save(engine, value),
        "recipe_delete" => return recipes::delete(engine, string(value, "id")),
        "load_models" => return models::load(engine, string(value, "agentId")),
        "send" => return send(engine, value),
        "send_now" => return queue::send_now(engine, string(value, "sessionId"), string(value, "queuedId")),
        "undo" => {
            return work::undo(
                engine,
                string(value, "sessionId"),
                string(value, "entryId"),
                string(value, "changeId"),
            )
        }
        "find_items" => return Ok(chats::items(engine, string(value, "query"))),
        "attach" => {
            if !enabled(engine) {
                return Err(tr("ai.off").into());
            }
            return files::attach(value).map(|file| json!({"state": "done", "file": file}));
        }
        "attach_view" => return files::attach_view(value).map(|_| json!({"state": "done"})),
        "in_use" => {
            notify::in_use(value["on"] == true);
            return Ok(json!({"state": "done"}));
        }
        // Carries out the plan the chat ends with, asking as it did before.
        "do_plan" => {
            let id = string(value, "sessionId").to_owned();
            with(engine, |assistant| {
                let chat = assistant.session(&id).filter(|chat| chat.mode == Mode::Plan)?;
                chat.mode = chat.before_plan;
                Some(())
            })
            .flatten()
            .ok_or(tr("ai.chat.gone"))?;
            let mut go = value.clone();
            go["text"] = tr("ai.plan.go").into();
            return send(engine, &go);
        }
        // Goes on with a request that was cut off. One that ended is sent again, as it was typed.
        "retry" => {
            let session_id = string(value, "sessionId").to_owned();
            let (cut, last) = with(engine, |assistant| {
                let chat = assistant.session(&session_id)?;
                let last = chat
                    .entries
                    .iter()
                    .rev()
                    .find(|entry| entry["kind"] == "user")
                    .and_then(|entry| Some((entry["text"].as_str()?.to_owned(), entry["recipeId"].clone())));
                Some((chat.cut && chat.request.is_some(), last))
            })
            .flatten()
            .ok_or(tr("ai.retry.none"))?;
            if cut {
                return turn::go_on(engine, &session_id, false);
            }
            let (text, recipe) = last.ok_or(tr("ai.retry.none"))?;
            let mut again = value.clone();
            again["text"] = text.into();
            again["recipe"] = recipe;
            return send(engine, &again);
        }
        _ => {}
    }
    if !enabled(engine) {
        return Err(tr("ai.off").into());
    }
    if action == "inspect" {
        let origin = &value["origin"];
        let domain = string(origin, "domain");
        let packet = ai_context::collect(
            engine,
            domain,
            &origin["view"],
            origin["generation"].as_u64().unwrap_or(0),
        )
        .map_err(|Refused(reason)| reason)?;
        return with(engine, |assistant| {
            let id = assistant.id("packet");
            let answer = json!({"packetId": id, "json": packet.json, "bytes": packet.bytes(), "withheld": packet.withheld,
                "summary": packet.summary, "limitBytes": ai_context::LIMIT, "domain": packet.domain});
            assistant.pins.retain(|(_, pin)| pin.domain == packet.domain);
            assistant.pins.truncate(1);
            assistant.pins.push((id, packet));
            assistant.changed();
            answer
        })
        .ok_or_else(|| tr("ai.off").into());
    }
    let mut prompts = Vec::new();
    let mut allowed = None;
    let mut resume = None;
    let known_agents = if action == "copy_chat" {
        choices(engine)
    } else {
        Vec::new()
    };
    let result = with(engine, |assistant| -> Result<Value, String> {
        let done = json!({"state": "done"});
        let result = match action {
            "new_chat" => {
                let agents = agent_choices(engine, assistant);
                let agent = pick_agent(engine, &agents, string(value, "agentId")).ok_or(tr("ai.empty.agent"))?;
                let settings = engine.config().ai_assistant.clone();
                json!({"state": "done", "sessionId": new_session(assistant, &agent, &settings)})
            }
            "pick" => {
                let agents = agent_choices(engine, assistant);
                let wanted = string(value, "agentId");
                let agent = pick_agent(engine, &agents, wanted)
                    .filter(|id| id == wanted)
                    .ok_or(tr("ai.agent.unavailable"))?;
                let (model, effort) = (string(value, "model").to_owned(), string(value, "effort").to_owned());
                let id = Some(string(value, "sessionId"))
                    .filter(|id| !id.is_empty())
                    .map(str::to_owned)
                    .or_else(|| assistant.active.clone());
                let picked = id.as_deref();
                if picked.is_some() && assistant.turn.as_ref().map(|turn| turn.session.as_str()) == picked {
                    return Err(tr("ai.send.busy").into());
                }
                if let Some(chat) = picked.and_then(|id| assistant.session(id)) {
                    if chat.agent != agent || chat.model != model {
                        chat.answered.clear();
                        chat.room = None;
                    }
                    // Another agent can't resume the conversation: it reads it instead.
                    if chat.agent != agent {
                        chat.provider = None;
                        chat.page = None;
                    }
                    let other = chat.agent != agent || chat.model != model;
                    chat.agent = agent.clone();
                    chat.model = model.clone();
                    chat.effort = effort.clone();
                    // The one it waits for has reached its limit: another can go on now.
                    if other
                        && chat
                            .parked
                            .as_ref()
                            .is_some_and(|parked| parked.why == recovery::Why::Limit)
                    {
                        resume = id;
                    }
                }
                engine.change(|config| {
                    config.ai_assistant.default_agent = agent;
                    config.ai_assistant.default_model = model;
                    config.ai_assistant.default_effort = effort;
                });
                done
            }
            "seen" => {
                if assistant.outcome.take().is_none() {
                    return Ok(done);
                }
                done
            }
            "select_chat" => {
                let id = string(value, "sessionId");
                assistant.session(id).ok_or(tr("ai.chat.gone"))?;
                assistant.active = Some(id.to_owned());
                done
            }
            "rename_chat" => {
                let title = string(value, "title").trim().chars().take(80).collect::<String>();
                if title.is_empty() {
                    return Err(tr("ai.chat.title_empty").into());
                }
                assistant
                    .session(string(value, "sessionId"))
                    .ok_or(tr("ai.chat.gone"))?
                    .title = title;
                done
            }
            "delete_chat" => {
                let id = string(value, "sessionId");
                if assistant.turn.as_ref().is_some_and(|turn| turn.session == id) {
                    return Err(tr("ai.send.busy").into());
                }
                let before = assistant.sessions.len();
                assistant.sessions.retain(|session| session.id != id);
                if assistant.sessions.len() == before {
                    return Err(tr("ai.chat.gone").into());
                }
                if assistant.active.as_deref() == Some(id) {
                    assistant.active = assistant.sessions.last().map(|session| session.id.clone());
                }
                files::sweep(assistant);
                done
            }
            "set_mode" => {
                let mode = Mode::of(string(value, "mode")).ok_or("mode: confirm, direct, full or plan")?;
                // A pending question stays asked: changing the mode approves nothing.
                match assistant.active.clone() {
                    Some(id) => {
                        let chat = assistant.session(&id).ok_or(tr("ai.chat.gone"))?;
                        if mode == Mode::Plan && chat.mode != Mode::Plan {
                            chat.before_plan = chat.mode;
                        }
                        chat.mode = mode;
                    }
                    None => engine.change(|config| config.ai_assistant.approval_mode = mode),
                }
                done
            }
            "stop" => {
                prompts = stop_turn(assistant);
                // With nothing running, it stops the wait of a chat that was cut off.
                let id = Some(string(value, "sessionId"))
                    .filter(|id| !id.is_empty())
                    .map(str::to_owned)
                    .or_else(|| assistant.active.clone());
                if let Some(id) = id.filter(|_| assistant.turn.is_none()) {
                    recovery::let_be(assistant, &id);
                }
                done
            }
            "take_queued" | "drop_queued" => {
                queue::take(assistant, string(value, "sessionId"), string(value, "queuedId"))?
            }
            "draft" => {
                // Typing isn't news for the window that typed it.
                chats::keep_draft(assistant, value);
                return Ok(done);
            }
            "find_chats" => return Ok(chats::find(assistant, string(value, "query"))),
            "step" => return chats::step(assistant, string(value, "sessionId"), string(value, "entryId")),
            "copy_chat" => {
                let chat = assistant
                    .session(string(value, "sessionId"))
                    .ok_or(tr("ai.chat.gone"))?;
                let names = choices_of(&known_agents, &chat.agent);
                return Ok(json!({"state": "done", "text": chats::text_of(chat, &names)}));
            }
            "answer" => {
                ask::answer(assistant, string(value, "entryId"), &value["answers"])?;
                done
            }
            "allow" | "decline" => {
                let prompt = value["promptId"].as_u64().ok_or("promptId: an integer")?;
                let turn = assistant.turn.as_ref();
                let (session, grant) = turn
                    .and_then(|turn| {
                        let pending = turn.pending.iter().find(|pending| pending.prompt() == Some(prompt))?;
                        Some((turn.session.clone(), pending.grant.clone()))
                    })
                    .ok_or(tr("ai.gate.stale"))?;
                if action == "decline" {
                    // What to do instead, in the streamer's words.
                    let reason: String = string(value, "reason").trim().chars().take(2_000).collect();
                    if let Some(turn) = assistant.turn.as_mut().filter(|_| !reason.is_empty()) {
                        turn.reasons.push((prompt, reason));
                    }
                    prompts.push(prompt);
                } else {
                    allowed = Some(prompt);
                    if value["always"] == true {
                        if let Some(chat) = assistant.session(&session) {
                            chat.grants.push(grant);
                        }
                    }
                }
                done
            }
            "unpin" => {
                assistant.pins.clear();
                done
            }
            "take_draft" => {
                assistant.draft = assistant.draft.take().map(|(_, _, extra)| (0, String::new(), extra));
                done
            }
            "find_agents" => {
                assistant.agents = None;
                done
            }
            _ => return Err(format!("ai_assistant has no action {action}")),
        };
        if matches!(
            action,
            "new_chat"
                | "pick"
                | "select_chat"
                | "rename_chat"
                | "delete_chat"
                | "set_mode"
                | "stop"
                | "take_queued"
                | "drop_queued"
        ) {
            store::save(assistant);
        }
        assistant.changed();
        Ok(result)
    })
    .ok_or(tr("ai.off"))?;
    if matches!(action, "delete_chat" | "stop") {
        recovery::schedule(engine);
    }
    if let Some(id) = resume {
        turn::go_on(engine, &id, false)?;
    }
    decline(prompts);
    if let Some(prompt) = allowed {
        super::prompts::answer(prompt, json!(true))?;
    }
    result
}

/// What Test agent found this run, by agent id: whether it answered, and what it said.
pub fn tests() -> Vec<(String, bool, String)> {
    STATE.with(|cell| {
        cell.try_borrow()
            .ok()
            .and_then(|state| state.as_ref().map(|assistant| assistant.tests.clone()))
            .unwrap_or_default()
    })
}

/// Test agent: a capability check only, no message to a provider. Its result shows in the lists.
pub fn test_agent(engine: &Rc<Engine>, id: &str) -> Result<Value, String> {
    let choice = choices(engine)
        .into_iter()
        .find(|choice| choice.id == id)
        .ok_or("that agent is gone")?;
    let agent = choice.agent.ok_or(tr("ai.agent.setup_only_about"))?;
    let id = id.to_owned();
    let enabled = enabled(engine);
    tokio::task::spawn_local(async move {
        let result = ai_runtime::check(&agent).await;
        crate::say(match &result {
            Ok(version) => format!("Checked {id}: {version}. Sending has not been tested."),
            Err(error) => format!("Checking {id} failed: {error}"),
        });
        if enabled {
            with_existing(|assistant| {
                assistant.tests.retain(|(known, _, _)| *known != id);
                let (passed, detail) = match result {
                    Ok(version) => (true, format!("{version}. {}", tr("ai.agent.checked"))),
                    Err(error) => (false, error),
                };
                assistant.tests.push((id, passed, detail));
                assistant.changed();
            });
        }
    });
    Ok(json!({"state": "accepted", "message": tr("ai.agent.checking")}))
}

#[cfg(test)]
mod tests;

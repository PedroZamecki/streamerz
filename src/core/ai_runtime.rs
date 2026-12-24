//! How the assistant talks to an agent installed on this computer: one turn at a time, as a child
//! process started from an argument list (no shell), its prompt on stdin and structured events on
//! stdout. Claude Code (`stream-json`), Codex (`exec --json`) and any agent that speaks the Agent Client
//! Protocol over stdio (OpenCode, Gemini CLI, one set up by hand). The only tools it gets are
//! Streamerz's own MCP server, scoped to the turn; the child is ended on Stop, on disable and when
//! the turn is dropped.

use futures_util::future::LocalBoxFuture;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncWrite, AsyncWriteExt};
use tokio::sync::Notify;

/// What an agent says during a turn.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// Text to add to its answer.
    Text(String),
    /// It calls a tool (its own name for it, and the arguments).
    Tool { call: String, name: String, args: Value },
    /// A tool it called finished.
    ToolDone { call: String, ok: bool, result: String },
    /// Its own handle for this conversation, to resume it next turn.
    Provider(String),
    /// It stopped with an error.
    Failed(String),
    /// The account's usage limit was reached, and when it ends (Unix seconds) if it said. `waiting`: the
    /// agent sits there until then, and is let go instead.
    Limit { until: Option<u64>, waiting: bool },
    /// How much of the conversation it keeps in mind, in tokens, and how much it can when it said.
    Room { used: u64, of: Option<u64> },
    /// The exact model that answers, as its maker names it.
    Model(String),
    /// What it does between its words and calls: it is there and working.
    Sign(Sign),
}

/// Signs of life while an agent has nothing to show yet.
#[derive(Clone, Debug, PartialEq)]
pub enum Sign {
    /// Its provider has the request.
    Waiting,
    Thinking,
    /// It writes a tool's arguments: the tool, and the size so far.
    Preparing(String, usize),
    /// The provider didn't answer and is asked again: which attempt, of how many.
    Retrying(u64, u64),
}

/// Streamerz's MCP server as the agent starts it for one turn.
#[derive(Clone, Debug, PartialEq)]
pub struct Scope {
    pub command: String,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
}

/// One turn for an agent.
pub struct Turn {
    /// What the assistant is for: an agent with a place for it gets it there, else before the first message.
    pub system: String,
    pub prompt: String,
    /// An empty folder of its own: the agent starts there and finds nothing of the user's.
    pub cwd: PathBuf,
    /// Streamerz's tools, or none: then it only reads and answers, and leaves no conversation behind.
    pub mcp: Option<Scope>,
    /// The agent's own handle of the conversation, when it gave one.
    pub resume: Option<String>,
    /// The model and effort picked, empty for the agent's own choice.
    pub model: String,
    pub effort: String,
    /// Pictures that go with the message.
    pub images: Vec<PathBuf>,
}

impl Turn {
    /// The message with what the assistant is for, for an agent that only takes messages. One that goes
    /// on with its own conversation has it already.
    fn message(&self) -> String {
        match self.resume {
            Some(_) => self.prompt.clone(),
            None => format!("{}\n\n{}", self.system, self.prompt),
        }
    }
}

/// A picture as agents take it in: its type and its bytes as base64. None when it can't be read.
fn picture(path: &Path) -> Option<(&'static str, String)> {
    use base64::Engine as _;
    let bytes = std::fs::read(path).ok()?;
    // What it is, not what it is called: a provider refuses a PNG that says it is a JPEG.
    let mime = match bytes.as_slice() {
        [0x89, b'P', b'N', b'G', ..] => "image/png",
        [0xff, 0xd8, 0xff, ..] => "image/jpeg",
        [b'G', b'I', b'F', b'8', ..] => "image/gif",
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => "image/webp",
        _ => return None,
    };
    Some((mime, base64::engine::general_purpose::STANDARD.encode(bytes)))
}

/// A message with its pictures, as Claude Code reads it from `stream-json`.
fn claude_message(turn: &Turn) -> String {
    let mut content: Vec<Value> = turn
        .images
        .iter()
        .filter_map(|path| picture(path))
        .map(|(mime, data)| json!({"type": "image", "source": {"type": "base64", "media_type": mime, "data": data}}))
        .collect();
    content.push(json!({"type": "text", "text": turn.prompt}));
    let mut line = json!({"type": "user", "message": {"role": "user", "content": content}}).to_string();
    line.push('\n');
    line
}

pub type Sink = Rc<dyn Fn(Event)>;

/// An agent's transport. Tests drive a fake one; the app starts the real ones.
pub trait Backend {
    /// Runs one turn to its end. `stop` asks it to end early: it cancels and the child goes.
    fn run(&self, turn: Turn, sink: Sink, stop: Rc<Notify>) -> LocalBoxFuture<'static, Result<(), String>>;
}

/// How an agent is driven.
#[derive(Clone, Debug, PartialEq)]
pub enum Adapter {
    /// Claude Code: `claude -p --output-format stream-json`.
    Claude,
    /// Codex: `codex exec --json`.
    Codex,
    /// Agent Client Protocol over stdio, started with these arguments.
    Acp(Vec<String>),
}

impl Adapter {
    pub fn transport(&self) -> &'static str {
        match self {
            Adapter::Claude | Adapter::Codex => "cli",
            Adapter::Acp(_) => "acp",
        }
    }
}

/// The adapter for a known agent: only agents whose structured protocol Streamerz speaks.
pub fn adapter_for(id: &str) -> Option<Adapter> {
    Some(match id {
        "claude" => Adapter::Claude,
        "codex" => Adapter::Codex,
        "opencode" => Adapter::Acp(vec!["acp".into()]),
        "gemini" => Adapter::Acp(vec!["--experimental-acp".into()]),
        _ => return None,
    })
}

/// An agent ready to be started.
#[derive(Clone, Debug)]
pub struct Agent {
    pub program: PathBuf,
    pub adapter: Adapter,
}

/// A TOML basic string.
fn toml_text(text: &str) -> String {
    serde_json::to_string(text).unwrap_or_default()
}

/// The arguments for one turn, and the MCP config file Claude reads.
pub fn arguments(adapter: &Adapter, turn: &Turn) -> (Vec<String>, Option<Value>) {
    match adapter {
        Adapter::Claude => {
            let config = turn.mcp.as_ref().map(|mcp| {
                let env: serde_json::Map<String, Value> = mcp
                    .env
                    .iter()
                    .map(|(key, value)| (key.clone(), Value::String(value.clone())))
                    .collect();
                json!({"mcpServers": {"streamerz": {"type": "stdio", "command": mcp.command,
                    "args": mcp.args, "env": env}}})
            });
            let mut args: Vec<String> = [
                "-p",
                "--output-format",
                "stream-json",
                "--verbose",
                "--strict-mcp-config",
                // None of its own tools, skills or hooks, and a prompt about this job alone: five times fewer
                // tokens than Claude Code's own start, so it answers sooner. ToolSearch loads Streamerz's
                // tools as they are needed. The user's settings stay (their account may be set up there).
                "--disable-slash-commands",
                "--settings",
                r#"{"disableAllHooks":true}"#,
                "--include-partial-messages",
            ]
            .map(str::to_owned)
            .to_vec();
            let tools: &[&str] = match config {
                Some(_) => &[
                    "--mcp-config",
                    "mcp.json",
                    "--allowedTools",
                    "mcp__streamerz",
                    "--tools",
                    "ToolSearch",
                ],
                None => &["--tools", "", "--no-session-persistence"],
            };
            args.extend(tools.iter().map(|&arg| arg.to_owned()));
            args.extend(["--system-prompt".into(), turn.system.clone()]);
            for (flag, value) in [("--model", &turn.model), ("--effort", &turn.effort)] {
                if !value.is_empty() {
                    args.extend([flag.to_owned(), value.clone()]);
                }
            }
            if let Some(resume) = &turn.resume {
                args.push("--resume".into());
                args.push(resume.clone());
            }
            // Pictures only go in as structured messages.
            if !turn.images.is_empty() {
                args.extend(["--input-format".into(), "stream-json".into()]);
            }
            (args, config)
        }
        Adapter::Codex => {
            // A resumed turn keeps the conversation; `resume` takes no `--sandbox`, so the config key.
            let mut args: Vec<String> = vec!["exec".into()];
            if turn.resume.is_some() {
                args.push("resume".into());
            }
            args.extend([
                "--json".into(),
                "--skip-git-repo-check".into(),
                "-c".into(),
                "sandbox_mode=\"read-only\"".into(),
                "-c".into(),
                "approval_policy=\"never\"".into(),
            ]);
            match &turn.mcp {
                Some(mcp) => {
                    let list = |items: Vec<String>| items.join(", ");
                    let env = list(mcp.env.iter().map(|(k, v)| format!("{k} = {}", toml_text(v))).collect());
                    let given = list(mcp.args.iter().map(|arg| toml_text(arg)).collect());
                    for setting in [
                        // Codex asks before an MCP call and `never` turns that into a refusal: Streamerz's
                        // own gate already lets reads through and asks the user before changes.
                        "default_tools_approval_mode=\"approve\"".to_owned(),
                        // A call can wait for the streamer to allow it: Codex's own minute is too short.
                        "tool_timeout_sec=43200".to_owned(),
                        format!("command={}", toml_text(&mcp.command)),
                        format!("args=[{given}]"),
                        format!("env={{ {env} }}"),
                    ] {
                        args.extend(["-c".into(), format!("mcp_servers.streamerz.{setting}")]);
                    }
                }
                None => args.push("--ephemeral".into()),
            }
            for (key, value) in [("model", &turn.model), ("model_reasoning_effort", &turn.effort)] {
                if !value.is_empty() {
                    args.extend(["-c".into(), format!("{key}={}", toml_text(value))]);
                }
            }
            for image in &turn.images {
                args.push(format!("--image={}", image.display()));
            }
            if let Some(resume) = &turn.resume {
                args.push(resume.clone());
            }
            args.push("-".into());
            (args, None)
        }
        Adapter::Acp(args) => (args.clone(), None),
    }
}

/// Codex features that would give the agent more than Streamerz's tools (the user's apps, plugins,
/// hooks, a shell, images, other agents, a browser, memories), or that start or share MCP servers
/// in ways a resumed turn can miss them.
const CODEX_OFF: &[&str] = &[
    "apps",
    "plugins",
    "remote_plugin",
    "hooks",
    "shell_tool",
    "shell_snapshot",
    "image_generation",
    "multi_agent",
    "multi_agent_v2",
    "goals",
    "browser_use",
    "browser_use_external",
    "in_app_browser",
    "computer_use",
    "memories",
    "skill_mcp_dependency_install",
    "mcp_lazy_stdio_startup",
    "mcp_connection_sharing",
];

/// What keeps a Codex turn to Streamerz's tools while the user's own config (model, account) stays:
/// the features above that this Codex has (`features list`: a name it doesn't know stops it), no web
/// search, and every other MCP server of the user's `config.toml` turned off.
pub fn codex_lockdown(features: &str, servers: &[String]) -> Vec<String> {
    let known: Vec<&str> = features
        .lines()
        .filter_map(|line| line.split_whitespace().next())
        .collect();
    let mut args = vec!["-c".to_owned(), "web_search=\"disabled\"".to_owned()];
    for feature in CODEX_OFF.iter().filter(|feature| known.contains(feature)) {
        args.push("-c".into());
        args.push(format!("features.{feature}=false"));
    }
    // `-c` takes bare keys only; a name that needs quotes can't be named there.
    let bare = |name: &str| !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    for server in servers.iter().filter(|server| *server != "streamerz" && bare(server)) {
        args.push("-c".into());
        args.push(format!("mcp_servers.{server}.enabled=false"));
    }
    args
}

/// The lockdown for this Codex program: its feature list is read once per run.
async fn codex_args(program: &Path) -> Vec<String> {
    thread_local! {
        static FEATURES: std::cell::RefCell<std::collections::HashMap<PathBuf, String>> = Default::default();
    }
    let cached = FEATURES.with(|known| known.borrow().get(program).cloned());
    let features = match cached {
        Some(features) => features,
        None => {
            let mut child = command(program, &["features".into(), "list".into()], &std::env::temp_dir());
            let listed = tokio::time::timeout(
                std::time::Duration::from_secs(15),
                child.stdin(std::process::Stdio::null()).output(),
            )
            .await
            .ok()
            .and_then(Result::ok)
            .filter(|out| out.status.success())
            .map(|out| String::from_utf8_lossy(&out.stdout).into_owned())
            .unwrap_or_default();
            FEATURES.with(|known| known.borrow_mut().insert(program.to_owned(), listed.clone()));
            listed
        }
    };
    let config = crate::agents::codex_config(&crate::agents::Places::here());
    let servers = std::fs::read_to_string(config)
        .map(|text| crate::agents::codex_servers(&text))
        .unwrap_or_default();
    codex_lockdown(&features, &servers)
}

/// The text of a tool result as agents give it: a string, or a list of text parts.
fn result_text(content: &Value) -> String {
    match content {
        Value::String(text) => text.clone(),
        Value::Array(parts) => parts
            .iter()
            .filter_map(|part| {
                part["text"]
                    .as_str()
                    .map(str::to_owned)
                    .or_else(|| part.as_str().map(str::to_owned))
            })
            .collect::<Vec<_>>()
            .join("\n"),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

/// The tool's name without the MCP server's prefix (`mcp__streamerz__list_actions`).
pub fn tool_name(name: &str) -> String {
    name.strip_prefix("mcp__streamerz__")
        .or_else(|| name.strip_prefix("streamerz__"))
        .or_else(|| name.strip_prefix("streamerz/"))
        .or_else(|| name.strip_prefix("streamerz."))
        .unwrap_or(name)
        .to_owned()
}

/// What a parser remembers between lines.
#[derive(Default)]
pub struct Parse {
    texts: usize,
    /// Claude sends its text word by word, then the whole message: the whole one is skipped.
    streamed: bool,
    /// The tool whose arguments are being written, and their size.
    preparing: Option<(String, usize)>,
    /// What went wrong, until the turn's end says whether the agent got past it.
    trouble: Option<String>,
    /// Tokens of the conversation so far.
    used: u64,
}

/// The time a usage limit ends, wherever an agent puts it.
fn resets_at(value: &Value) -> Option<u64> {
    match value {
        Value::Object(fields) => ["resetsAt", "resets_at"]
            .iter()
            .find_map(|key| fields.get(*key)?.as_u64())
            .or_else(|| fields.values().find_map(resets_at)),
        _ => None,
    }
}

impl Parse {
    fn text(&mut self, text: &str, out: &mut Vec<Event>) {
        if text.is_empty() {
            return;
        }
        let gap = if self.texts > 0 { "\n\n" } else { "" };
        self.texts += 1;
        out.push(Event::Text(format!("{gap}{text}")));
    }
}

/// One line of Claude Code's `stream-json`.
pub fn parse_claude(line: &str, state: &mut Parse) -> Vec<Event> {
    let mut out = Vec::new();
    let Ok(value) = serde_json::from_str::<Value>(line) else {
        return out;
    };
    match value["type"].as_str() {
        Some("system") => {
            if let Some(id) = value["session_id"].as_str() {
                out.push(Event::Provider(id.to_owned()));
            }
            match value["subtype"].as_str() {
                Some("init") => {
                    if let Some(model) = value["model"].as_str() {
                        out.push(Event::Model(model.to_owned()));
                    }
                    out.push(Event::Sign(Sign::Waiting));
                }
                Some("status") if value["status"] == "requesting" => out.push(Event::Sign(Sign::Waiting)),
                Some("thinking_tokens") => out.push(Event::Sign(Sign::Thinking)),
                // It would wait for the limit to end with everything loaded: Streamerz waits instead.
                Some("api_retry") if resets_at(&value).is_some() => out.push(Event::Limit {
                    until: resets_at(&value),
                    waiting: true,
                }),
                Some("api_retry") => out.push(Event::Sign(Sign::Retrying(
                    value["attempt"].as_u64().unwrap_or(1),
                    value["max_retries"].as_u64().unwrap_or(0),
                ))),
                _ => {}
            }
        }
        Some("stream_event") if value["parent_tool_use_id"].is_null() => {
            let event = &value["event"];
            match (event["type"].as_str(), event["delta"]["type"].as_str()) {
                // A new block of text after another starts its own paragraph.
                (Some("content_block_start"), _) if event["content_block"]["type"] == "text" => {
                    if state.texts > 0 {
                        out.push(Event::Text("\n\n".into()));
                    }
                    state.texts += 1;
                    state.streamed = true;
                }
                (Some("content_block_start"), _) if event["content_block"]["type"] == "thinking" => {
                    out.push(Event::Sign(Sign::Thinking));
                }
                (Some("content_block_start"), _) if event["content_block"]["type"] == "tool_use" => {
                    let name = event["content_block"]["name"].as_str().unwrap_or_default();
                    // It looks its tools up by itself: that is only more thinking.
                    state.preparing = (name != "ToolSearch").then(|| (tool_name(name), 0));
                    out.push(Event::Sign(match &state.preparing {
                        Some((name, _)) => Sign::Preparing(name.clone(), 0),
                        None => Sign::Thinking,
                    }));
                }
                (Some("content_block_delta"), Some("input_json_delta")) => {
                    if let Some((name, size)) = &mut state.preparing {
                        *size += event["delta"]["partial_json"].as_str().map_or(0, str::len);
                        out.push(Event::Sign(Sign::Preparing(name.clone(), *size)));
                    }
                }
                (Some("content_block_delta"), Some("thinking_delta")) => out.push(Event::Sign(Sign::Thinking)),
                (Some("content_block_delta"), Some("text_delta")) => {
                    if let Some(text) = event["delta"]["text"].as_str().filter(|text| !text.is_empty()) {
                        out.push(Event::Text(text.to_owned()));
                    }
                }
                _ => {}
            }
        }
        Some("rate_limit_event") if value["rate_limit_info"]["status"] == "rejected" => out.push(Event::Limit {
            until: resets_at(&value),
            waiting: false,
        }),
        // Its own words for a failure, not an answer: the result says it again.
        Some("assistant") if value["error"].is_string() => {}
        Some("assistant") => {
            let usage = &value["message"]["usage"];
            let used: u64 = [
                "input_tokens",
                "cache_creation_input_tokens",
                "cache_read_input_tokens",
                "output_tokens",
            ]
            .iter()
            .filter_map(|key| usage[*key].as_u64())
            .sum();
            if used > 0 && value["parent_tool_use_id"].is_null() {
                state.used = used;
                out.push(Event::Room { used, of: None });
            }
            for part in value["message"]["content"].as_array().into_iter().flatten() {
                match part["type"].as_str() {
                    Some("text") if state.streamed => {}
                    Some("text") => state.text(part["text"].as_str().unwrap_or_default(), &mut out),
                    // It looks its tools up by itself: nothing to show.
                    Some("tool_use") if part["name"] == "ToolSearch" => {}
                    Some("tool_use") => out.push(Event::Tool {
                        call: part["id"].as_str().unwrap_or_default().to_owned(),
                        name: tool_name(part["name"].as_str().unwrap_or_default()),
                        args: part["input"].clone(),
                    }),
                    _ => {}
                }
            }
        }
        Some("user") => {
            for part in value["message"]["content"].as_array().into_iter().flatten() {
                if part["type"] == "tool_result" {
                    out.push(Event::ToolDone {
                        call: part["tool_use_id"].as_str().unwrap_or_default().to_owned(),
                        ok: part["is_error"] != true,
                        result: result_text(&part["content"]),
                    });
                }
            }
        }
        Some("result") => {
            if let Some(id) = value["session_id"].as_str() {
                out.push(Event::Provider(id.to_owned()));
            }
            let of = value["modelUsage"].as_object().and_then(|models| {
                models
                    .values()
                    .filter_map(|model| model["contextWindow"].as_u64())
                    .max()
            });
            if let Some(of) = of.filter(|_| state.used > 0) {
                out.push(Event::Room {
                    used: state.used,
                    of: Some(of),
                });
            }
            if value["is_error"] == true || value["subtype"].as_str().is_some_and(|s| s.starts_with("error")) {
                let reason = value["result"]
                    .as_str()
                    .or(value["subtype"].as_str())
                    .unwrap_or("error")
                    .to_owned();
                out.push(Event::Failed(reason));
            }
        }
        _ => {}
    }
    out
}

/// "Reconnecting... 2/5" is Codex at work on a lost connection, not an error: the attempt, and of how many.
fn reconnecting(said: &str) -> Option<(u64, u64)> {
    let rest = said.strip_prefix("Reconnecting...")?.trim_start();
    let (attempt, of) = rest.split_whitespace().next().unwrap_or_default().split_once('/')?;
    Some((attempt.parse().ok()?, of.parse().ok()?))
}

/// One line of `codex exec --json` (the item events, and the older `msg` ones).
pub fn parse_codex(line: &str, state: &mut Parse) -> Vec<Event> {
    let mut out = Vec::new();
    let Ok(value) = serde_json::from_str::<Value>(line) else {
        return out;
    };
    let item = &value["item"];
    match (value["type"].as_str(), item["type"].as_str()) {
        (Some("thread.started"), _) => {
            if let Some(id) = value["thread_id"].as_str() {
                out.push(Event::Provider(id.to_owned()));
            }
        }
        (Some("item.completed"), Some("agent_message")) => {
            state.text(item["text"].as_str().unwrap_or_default(), &mut out)
        }
        (Some("turn.started"), _) => out.push(Event::Sign(Sign::Waiting)),
        (Some("item.started" | "item.updated" | "item.completed"), Some("reasoning")) => {
            out.push(Event::Sign(Sign::Thinking))
        }
        (Some("item.started"), Some("mcp_tool_call")) => out.push(Event::Tool {
            call: item["id"].as_str().unwrap_or_default().to_owned(),
            name: tool_name(item["tool"].as_str().unwrap_or_default()),
            args: item["arguments"].clone(),
        }),
        (Some("item.completed"), Some("mcp_tool_call")) => out.push(Event::ToolDone {
            call: item["id"].as_str().unwrap_or_default().to_owned(),
            ok: item["status"] != "failed" && item["error"].is_null(),
            result: if item["error"].is_null() {
                result_text(&item["result"]["content"])
            } else {
                result_text(&item["error"]["message"])
            },
        }),
        (Some("turn.failed"), _) => {
            state.trouble = None;
            out.push(Event::Failed(
                value["error"]["message"].as_str().unwrap_or("error").to_owned(),
            ));
        }
        (Some("turn.completed"), _) => state.trouble = None,
        (Some("error"), _) => {
            let said = value["message"].as_str().unwrap_or("error");
            match reconnecting(said) {
                Some((attempt, of)) => out.push(Event::Sign(Sign::Retrying(attempt, of))),
                None => state.trouble = Some(said.to_owned()),
            }
        }
        _ => {
            if value["msg"]["type"] == "agent_message" {
                state.text(value["msg"]["message"].as_str().unwrap_or_default(), &mut out);
            }
        }
    }
    out
}

/// A process started from `program` and `args`, on the host in Flatpak, its window hidden on Windows,
/// ended with Streamerz and when dropped.
fn command(program: &Path, args: &[String], cwd: &Path) -> tokio::process::Command {
    let mut command = std::process::Command::new(program);
    command.args(args).current_dir(cwd);
    let command = crate::sandbox::on_host_tied(command);
    let mut command = tokio::process::Command::from(command);
    command
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true);
    #[cfg(windows)]
    command.creation_flags(0x0800_0000);
    command
}

/// The last bytes of what the child said on stderr, for an error message.
async fn tail(stderr: Option<tokio::process::ChildStderr>) -> String {
    let Some(mut stderr) = stderr else {
        return String::new();
    };
    let mut bytes = Vec::new();
    let _ = tokio::io::AsyncReadExt::read_to_end(&mut stderr, &mut bytes).await;
    let text = String::from_utf8_lossy(&bytes);
    let text = text.trim();
    let start = text.len().saturating_sub(600);
    let mut start = start;
    while !text.is_char_boundary(start) {
        start += 1;
    }
    text[start..].to_owned()
}

impl Backend for Agent {
    fn run(&self, turn: Turn, sink: Sink, stop: Rc<Notify>) -> LocalBoxFuture<'static, Result<(), String>> {
        let agent = self.clone();
        Box::pin(async move {
            let (mut args, config) = arguments(&agent.adapter, &turn);
            if agent.adapter == Adapter::Codex {
                let at = if turn.resume.is_some() { 2 } else { 1 };
                args.splice(at..at, codex_args(&agent.program).await);
            }
            if let Some(config) = config {
                std::fs::write(turn.cwd.join("mcp.json"), config.to_string()).map_err(|e| e.to_string())?;
            }
            let mut child = command(&agent.program, &args, &turn.cwd)
                .spawn()
                .map_err(|error| format!("{}: {error}", agent.program.display()))?;
            let stdout = child.stdout.take().ok_or("no output from the agent")?;
            let stdin = child.stdin.take().ok_or("no input to the agent")?;
            let stderr = child.stderr.take();
            let errors = tokio::task::spawn_local(tail(stderr));
            let result = match &agent.adapter {
                Adapter::Acp(_) => {
                    let program = agent.program.clone();
                    let known = move |session: &Value| remember_models(&program, session);
                    acp(tokio::io::BufReader::new(stdout), stdin, &turn, &sink, &stop, &known).await
                }
                adapter => {
                    let parse = if *adapter == Adapter::Claude {
                        parse_claude
                    } else {
                        parse_codex
                    };
                    let prompt = match adapter {
                        Adapter::Claude if turn.images.is_empty() => turn.prompt.clone(),
                        Adapter::Claude => claude_message(&turn),
                        _ => turn.message(),
                    };
                    lines(stdout, stdin, &prompt, parse, &sink, &stop).await
                }
            };
            match result {
                Ok(true) => {
                    let _ = child.start_kill();
                    let _ = child.wait().await;
                    Ok(())
                }
                Ok(false) => {
                    let status = child.wait().await.map_err(|e| e.to_string())?;
                    let said = errors.await.unwrap_or_default();
                    if status.success() {
                        Ok(())
                    } else if said.is_empty() {
                        Err(format!("{} ended ({status})", agent.program.display()))
                    } else {
                        Err(said)
                    }
                }
                Err(error) => {
                    let _ = child.start_kill();
                    let _ = child.wait().await;
                    Err(error)
                }
            }
        })
    }
}

/// A CLI turn: the prompt goes in and the input closes, then every line out is parsed until the end
/// or Stop. True when stopped.
async fn lines(
    stdout: tokio::process::ChildStdout,
    mut stdin: tokio::process::ChildStdin,
    prompt: &str,
    parse: fn(&str, &mut Parse) -> Vec<Event>,
    sink: &Sink,
    stop: &Notify,
) -> Result<bool, String> {
    stdin.write_all(prompt.as_bytes()).await.map_err(|e| e.to_string())?;
    drop(stdin);
    let mut reader = tokio::io::BufReader::new(stdout).lines();
    let mut state = Parse::default();
    loop {
        tokio::select! {
            line = reader.next_line() => match line {
                Ok(Some(line)) => parse(&line, &mut state).into_iter().for_each(|event| sink(event)),
                Ok(None) => {
                    if let Some(trouble) = state.trouble.take() {
                        sink(Event::Failed(trouble));
                    }
                    return Ok(false);
                }
                Err(error) => return Err(error.to_string()),
            },
            _ = stop.notified() => return Ok(true),
        }
    }
}

/// One JSON-RPC message on its own line.
async fn send<W: AsyncWrite + Unpin>(writer: &mut W, message: Value) -> Result<(), String> {
    let mut line = message.to_string();
    line.push('\n');
    writer.write_all(line.as_bytes()).await.map_err(|e| e.to_string())?;
    writer.flush().await.map_err(|e| e.to_string())
}

/// The answer to an agent's own request: a permission for one of Streamerz's tools is given (the
/// broker asks the user itself), anything else (files, terminals, other tools) is refused.
fn answer_request(message: &Value) -> Value {
    let id = message["id"].clone();
    if message["method"] == "session/request_permission" {
        let call = &message["params"]["toolCall"];
        let ours = [&call["title"], &call["rawInput"]["server"], &call["toolCallId"]]
            .iter()
            .any(|value| {
                value
                    .as_str()
                    .is_some_and(|text| text.to_ascii_lowercase().contains("streamerz"))
            });
        let wanted = if ours { "allow_once" } else { "reject_once" };
        let option = message["params"]["options"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|option| option["kind"] == wanted)
            .and_then(|option| option["optionId"].as_str());
        return match option {
            Some(option) => {
                json!({"jsonrpc": "2.0", "id": id, "result": {"outcome": {"outcome": "selected", "optionId": option}}})
            }
            None => json!({"jsonrpc": "2.0", "id": id, "result": {"outcome": {"outcome": "cancelled"}}}),
        };
    }
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32601, "message": "not offered by Streamerz"}})
}

/// What a `session/update` says, as events.
fn acp_update(update: &Value) -> Vec<Event> {
    match update["sessionUpdate"].as_str() {
        Some("agent_message_chunk") => update["content"]["text"]
            .as_str()
            .map(|text| vec![Event::Text(text.to_owned())])
            .unwrap_or_default(),
        Some("agent_thought_chunk") => vec![Event::Sign(Sign::Thinking)],
        Some("tool_call") => vec![Event::Tool {
            call: update["toolCallId"].as_str().unwrap_or_default().to_owned(),
            name: tool_name(update["title"].as_str().unwrap_or_default()),
            args: update["rawInput"].clone(),
        }],
        Some("tool_call_update") if matches!(update["status"].as_str(), Some("completed" | "failed")) => {
            vec![Event::ToolDone {
                call: update["toolCallId"].as_str().unwrap_or_default().to_owned(),
                ok: update["status"] == "completed",
                result: result_text(&update["rawOutput"]),
            }]
        }
        _ => Vec::new(),
    }
}

/// Reads until the answer to request `id`, handling the agent's notifications and requests meanwhile.
async fn acp_answer<R: AsyncBufRead + Unpin, W: AsyncWrite + Unpin>(
    reader: &mut tokio::io::Lines<R>,
    writer: &mut W,
    id: u64,
    sink: &Sink,
) -> Result<Value, String> {
    loop {
        let line = reader
            .next_line()
            .await
            .map_err(|e| e.to_string())?
            .ok_or("the agent closed the connection")?;
        let Ok(message) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        if message["id"] == id && message.get("method").is_none() {
            if let Some(error) = message.get("error") {
                // What went wrong is often only in the data ("Internal error" beside it).
                let said = error["message"].as_str().unwrap_or("error");
                return Err(match result_text(&error["data"]) {
                    more if more.is_empty() || more.contains(said) && more.len() < said.len() + 3 => said.to_owned(),
                    more => format!("{said}: {}", more.chars().take(600).collect::<String>()),
                });
            }
            return Ok(message["result"].clone());
        }
        if message.get("method").is_some() && message.get("id").is_some() {
            send(writer, answer_request(&message)).await?;
        } else if message["method"] == "session/update" {
            acp_update(&message["params"]["update"])
                .into_iter()
                .for_each(|event| sink(event));
        }
    }
}

thread_local! {
    /// The models each agent offers, as it said when it was asked or a session started.
    static MODELS: std::cell::RefCell<std::collections::HashMap<PathBuf, Vec<Value>>> = Default::default();
}

pub fn told_models(program: &Path) -> Option<Vec<Value>> {
    MODELS.with_borrow(|known| known.get(program).cloned())
}

/// The options a session offers for a category (`model`, `thought_level`).
fn acp_option<'a>(session: &'a Value, category: &str) -> Option<&'a Value> {
    session["configOptions"]
        .as_array()?
        .iter()
        .find(|option| option["category"] == category || option["id"] == category)
}

/// The models a new session says it can run: as a config option, or the older `models` list.
pub fn models_in(session: &Value) -> Vec<Value> {
    let efforts: Vec<&str> = acp_option(session, "thought_level")
        .and_then(|option| option["options"].as_array())
        .into_iter()
        .flatten()
        .filter_map(|choice| choice["value"].as_str().filter(|value| *value != "default"))
        .collect();
    let own =
        acp_option(session, "model").map_or(&session["models"]["currentModelId"], |option| &option["currentValue"]);
    let model = |id: &Value, name: &Value, about: &Value| {
        let own = id == own;
        let id = id.as_str()?;
        Some(
            json!({"id": id, "name": name.as_str().unwrap_or(id), "about": about.as_str().unwrap_or_default(),
            "efforts": efforts, "defaultEffort": "", "own": own}),
        )
    };
    let choices = acp_option(session, "model").and_then(|option| option["options"].as_array());
    match choices {
        Some(choices) => choices
            .iter()
            .filter_map(|choice| model(&choice["value"], &choice["name"], &choice["description"]))
            .collect(),
        None => session["models"]["availableModels"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|choice| model(&choice["modelId"], &choice["name"], &choice["description"]))
            .collect(),
    }
}

fn remember_models(program: &Path, session: &Value) {
    keep_models(program, models_in(session));
}

fn keep_models(program: &Path, models: Vec<Value>) {
    MODELS.with_borrow_mut(|known| known.insert(program.to_owned(), models));
}

/// The models Claude Code says this account has, from its answer to `initialize`. Its own choice comes
/// first there as `default`: here it is a mark on the model it stands for.
pub fn claude_models(answer: &Value) -> Vec<Value> {
    let list = answer["models"].as_array().map(Vec::as_slice).unwrap_or_default();
    let exact = |model: &Value| {
        model["resolvedModel"]
            .as_str()
            .or(model["value"].as_str())
            .unwrap_or_default()
            .to_owned()
    };
    let own = list.iter().find(|model| model["value"] == "default").map(exact);
    let mut marked = false;
    list.iter()
        .filter(|model| model["value"] != "default")
        .filter_map(|model| {
            let id = model["value"].as_str()?;
            let is_own = !marked && own.as_ref().is_some_and(|own| *own == exact(model));
            marked |= is_own;
            let more = model["overflow"] == true && !is_own;
            Some(json!({"id": id, "name": model["displayName"].as_str().unwrap_or(id), "exact": exact(model),
                "about": model["description"].as_str().unwrap_or_default(), "own": is_own, "more": more,
                "efforts": model["supportedEffortLevels"].as_array().cloned().unwrap_or_default(), "defaultEffort": ""}))
        })
        .collect()
}

/// Starts Claude Code only to hear which models the account has: no message goes to the provider.
async fn ask_claude(program: &Path) -> Result<Vec<Value>, String> {
    let workspace = Workspace::new()?;
    let args = [
        "-p",
        "--input-format",
        "stream-json",
        "--output-format",
        "stream-json",
        "--verbose",
        "--strict-mcp-config",
        "--disable-slash-commands",
        "--settings",
        r#"{"disableAllHooks":true}"#,
    ]
    .map(str::to_owned);
    let mut child = command(program, &args, &workspace.0)
        .spawn()
        .map_err(|error| error.to_string())?;
    let stdout = child.stdout.take().ok_or("no output")?;
    let mut stdin = child.stdin.take().ok_or("no input")?;
    let asked = async {
        let hello =
            json!({"type": "control_request", "request_id": "1", "request": {"subtype": "initialize", "hooks": null}});
        send(&mut stdin, hello).await?;
        let mut reader = tokio::io::BufReader::new(stdout).lines();
        while let Some(line) = reader.next_line().await.map_err(|e| e.to_string())? {
            let Ok(message) = serde_json::from_str::<Value>(&line) else {
                continue;
            };
            if message["type"] == "control_response" {
                return Ok(claude_models(&message["response"]["response"]));
            }
        }
        Err("it closed without an answer".to_owned())
    };
    let models = tokio::time::timeout(std::time::Duration::from_secs(30), asked).await;
    let _ = child.start_kill();
    let _ = child.wait().await;
    models.map_err(|_| "the agent did not answer".to_owned())?
}

/// Starts an agent only to hear which models it has: no message goes to a provider.
pub async fn ask_models(agent: &Agent) -> Result<(), String> {
    let args = match &agent.adapter {
        Adapter::Acp(args) => args,
        Adapter::Claude => {
            let models = ask_claude(&agent.program).await;
            keep_models(&agent.program, models.as_ref().cloned().unwrap_or_default());
            return models.map(|_| ());
        }
        Adapter::Codex => return Ok(()),
    };
    let workspace = Workspace::new()?;
    let mut child = command(&agent.program, args, &workspace.0)
        .spawn()
        .map_err(|error| error.to_string())?;
    let stdout = child.stdout.take().ok_or("no output")?;
    let mut stdin = child.stdin.take().ok_or("no input")?;
    let mut reader = tokio::io::BufReader::new(stdout).lines();
    let asked = async {
        acp_hello(&mut reader, &mut stdin).await?;
        acp_session(&mut reader, &mut stdin, &workspace.0, json!([])).await
    };
    let session = tokio::time::timeout(std::time::Duration::from_secs(45), asked).await;
    let _ = child.start_kill();
    let _ = child.wait().await;
    // One that can't say is remembered too: it keeps its own choice, and isn't started again to ask.
    let session = session
        .map_err(|_| "the agent did not answer".to_owned())
        .and_then(|session| session);
    remember_models(&agent.program, session.as_ref().unwrap_or(&Value::Null));
    session.map(|_| ())
}

/// A new ACP session in `cwd` with these MCP servers.
async fn acp_session<R: AsyncBufRead + Unpin, W: AsyncWrite + Unpin>(
    reader: &mut tokio::io::Lines<R>,
    writer: &mut W,
    cwd: &Path,
    servers: Value,
) -> Result<Value, String> {
    send(
        writer,
        json!({"jsonrpc": "2.0", "id": 2, "method": "session/new", "params": {"cwd": cwd, "mcpServers": servers}}),
    )
    .await?;
    let quiet: Sink = Rc::new(|_| {});
    acp_answer(reader, writer, 2, &quiet).await
}

/// Gives a session the model and effort picked. One it doesn't have leaves the agent's own choice.
async fn acp_choose<R: AsyncBufRead + Unpin, W: AsyncWrite + Unpin>(
    reader: &mut tokio::io::Lines<R>,
    writer: &mut W,
    session: &Value,
    turn: &Turn,
) -> Result<(), String> {
    let quiet: Sink = Rc::new(|_| {});
    let id = &session["sessionId"];
    let mut offered = session.clone();
    for (number, category, wanted) in [(10, "model", &turn.model), (11, "thought_level", &turn.effort)] {
        if wanted.is_empty() {
            continue;
        }
        let option = acp_option(&offered, category).cloned();
        let request = match option {
            Some(option) => {
                let has = option["options"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .any(|choice| choice["value"] == wanted.as_str());
                if !has || option["currentValue"] == wanted.as_str() {
                    continue;
                }
                json!({"jsonrpc": "2.0", "id": number, "method": "session/set_config_option",
                    "params": {"sessionId": id, "configId": option["id"], "value": wanted}})
            }
            None if category == "model" && offered["models"].is_object() => {
                json!({"jsonrpc": "2.0", "id": number, "method": "session/set_model",
                    "params": {"sessionId": id, "modelId": wanted}})
            }
            None => continue,
        };
        send(writer, request).await?;
        let answer = acp_answer(reader, writer, number, &quiet).await?;
        if answer["configOptions"].is_array() {
            offered["configOptions"] = answer["configOptions"].clone();
        }
    }
    Ok(())
}

/// `initialize`: the agent says which protocol and what it can do.
pub async fn acp_hello<R: AsyncBufRead + Unpin, W: AsyncWrite + Unpin>(
    reader: &mut tokio::io::Lines<R>,
    writer: &mut W,
) -> Result<Value, String> {
    send(
        writer,
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": 1,
            "clientCapabilities": {"fs": {"readTextFile": false, "writeTextFile": false}, "terminal": false},
            "clientInfo": {"name": "Streamerz", "version": crate::brand::VERSION}}}),
    )
    .await?;
    let quiet: Sink = Rc::new(|_| {});
    acp_answer(reader, writer, 1, &quiet).await
}

/// One ACP turn: initialize, a new session with Streamerz's MCP server, the prompt, the updates until
/// the agent says it stopped. Stop sends `session/cancel` and waits a little for the agent to end the
/// turn. True when stopped.
pub async fn acp<R: AsyncBufRead + Unpin, W: AsyncWrite + Unpin>(
    reader: R,
    mut writer: W,
    turn: &Turn,
    sink: &Sink,
    stop: &Notify,
    known: &dyn Fn(&Value),
) -> Result<bool, String> {
    let mut reader = reader.lines();
    let hello = acp_hello(&mut reader, &mut writer).await?;
    let servers: Vec<Value> = turn
        .mcp
        .iter()
        .map(|mcp| {
            let env: Vec<Value> = mcp
                .env
                .iter()
                .map(|(name, value)| json!({"name": name, "value": value}))
                .collect();
            json!({"name": "streamerz", "command": mcp.command, "args": mcp.args, "env": env})
        })
        .collect();
    let servers = Value::Array(servers);
    let session = acp_session(&mut reader, &mut writer, &turn.cwd, servers).await?;
    known(&session);
    acp_choose(&mut reader, &mut writer, &session, turn).await?;
    let session = session["sessionId"]
        .as_str()
        .ok_or("the agent gave no session")?
        .to_owned();
    let mut prompt = vec![json!({"type": "text", "text": turn.message()})];
    if hello["agentCapabilities"]["promptCapabilities"]["image"] == true {
        prompt.extend(
            turn.images
                .iter()
                .filter_map(|path| picture(path))
                .map(|(mime, data)| json!({"type": "image", "mimeType": mime, "data": data})),
        );
    } else if !turn.images.is_empty() {
        prompt.push(
            json!({"type": "text", "text": "You can't be shown the attached pictures here. If they matter, say so."}),
        );
    }
    send(
        &mut writer,
        json!({"jsonrpc": "2.0", "id": 3, "method": "session/prompt",
            "params": {"sessionId": session, "prompt": prompt}}),
    )
    .await?;
    tokio::select! {
        answer = acp_answer(&mut reader, &mut writer, 3, sink) => {
            let answer = answer?;
            if answer["stopReason"] == "refusal" {
                return Err("the agent refused".into());
            }
            Ok(false)
        }
        _ = stop.notified() => {
            send(&mut writer, json!({"jsonrpc": "2.0", "method": "session/cancel", "params": {"sessionId": session}})).await?;
            let _ = tokio::time::timeout(std::time::Duration::from_secs(5), acp_answer(&mut reader, &mut writer, 3, sink)).await;
            Ok(true)
        }
    }
}

/// Test agent: no inference, no change. A CLI says its version; an ACP agent answers `initialize`.
pub async fn check(agent: &Agent) -> Result<String, String> {
    let cwd = std::env::temp_dir();
    let within = std::time::Duration::from_secs(15);
    match &agent.adapter {
        Adapter::Acp(args) => {
            let mut child = command(&agent.program, args, &cwd).spawn().map_err(|e| e.to_string())?;
            let stdout = child.stdout.take().ok_or("no output")?;
            let mut stdin = child.stdin.take().ok_or("no input")?;
            let mut reader = tokio::io::BufReader::new(stdout).lines();
            let hello = tokio::time::timeout(within, acp_hello(&mut reader, &mut stdin))
                .await
                .map_err(|_| "the agent did not answer".to_owned())?;
            let _ = child.start_kill();
            let _ = child.wait().await;
            let hello = hello?;
            Ok(format!(
                "ACP {}{}",
                hello["protocolVersion"],
                hello["agentInfo"]["version"]
                    .as_str()
                    .map(|v| format!(", {v}"))
                    .unwrap_or_default()
            ))
        }
        _ => {
            let mut child = command(&agent.program, &["--version".to_owned()], &cwd)
                .spawn()
                .map_err(|e| e.to_string())?;
            drop(child.stdin.take());
            let mut stdout = child.stdout.take().ok_or("no output")?;
            let mut text = String::new();
            let read =
                tokio::time::timeout(within, tokio::io::AsyncReadExt::read_to_string(&mut stdout, &mut text)).await;
            let _ = child.start_kill();
            let _ = child.wait().await;
            read.map_err(|_| "the agent did not answer".to_owned())?
                .map_err(|e| e.to_string())?;
            let version = text.lines().next().unwrap_or_default().trim().to_owned();
            if version.is_empty() {
                Err("the agent said nothing".into())
            } else {
                Ok(version)
            }
        }
    }
}

/// A folder of its own for one turn, removed with what is in it when dropped.
pub struct Workspace(pub PathBuf);

impl Workspace {
    pub fn new() -> Result<Workspace, String> {
        let dir = std::env::temp_dir().join(format!("streamerz-assistant-{:016x}", crate::math::secure_u64()));
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        Ok(Workspace(dir))
    }
}

impl Drop for Workspace {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::cell::RefCell;

    fn scope() -> Scope {
        Scope {
            command: "/opt/Streamerz".into(),
            args: vec!["--mcp".into()],
            env: vec![("STREAMERZ_ASSISTANT".into(), "t0k".into())],
        }
    }

    fn turn() -> Turn {
        Turn {
            system: "Be brief.".into(),
            prompt: "hello".into(),
            cwd: PathBuf::from("/tmp/x"),
            mcp: Some(scope()),
            resume: None,
            model: String::new(),
            effort: String::new(),
            images: Vec::new(),
        }
    }

    #[test]
    fn a_question_from_an_action_gets_no_tools_and_leaves_nothing_behind() {
        let question = Turn { mcp: None, ..turn() };
        let (args, config) = arguments(&Adapter::Claude, &question);
        assert!(config.is_none() && !args.iter().any(|arg| arg.contains("mcp__") || arg == "--mcp-config"));
        assert!(args
            .windows(3)
            .any(|a| a == ["--tools", "", "--no-session-persistence"]));
        assert!(args.contains(&"--strict-mcp-config".to_owned()));
        let (args, _) = arguments(&Adapter::Codex, &question);
        assert!(args.contains(&"--ephemeral".to_owned()) && args.contains(&"sandbox_mode=\"read-only\"".to_owned()));
        assert!(!args.iter().any(|arg| arg.contains("mcp_servers")));
    }

    #[test]
    fn pictures_go_to_each_agent_its_own_way() {
        let file = std::env::temp_dir().join(format!("streamerz-picture-{}.jpg", std::process::id()));
        // What it is counts, not what it is called.
        std::fs::write(&file, b"\x89PNG\r\n").unwrap();
        let with = Turn {
            images: vec![file.clone(), "/no/such.png".into()],
            ..turn()
        };
        let (args, _) = arguments(&Adapter::Claude, &with);
        assert!(args.windows(2).any(|pair| pair == ["--input-format", "stream-json"]));
        let line: Value = serde_json::from_str(&claude_message(&with)).unwrap();
        let content = &line["message"]["content"];
        assert_eq!(content[0]["source"]["media_type"], "image/png");
        assert_eq!(
            (content.as_array().unwrap().len(), content[1]["text"].as_str()),
            (2, Some("hello"))
        );
        let (args, _) = arguments(&Adapter::Codex, &with);
        assert!(args.contains(&format!("--image={}", file.display())) && args.last().unwrap() == "-");
        let (args, _) = arguments(&Adapter::Claude, &turn());
        assert!(!args.contains(&"--input-format".to_owned()));
        let _ = std::fs::remove_file(file);
    }

    #[test]
    fn claude_says_how_full_the_conversation_is() {
        let mut state = Parse::default();
        let said = r#"{"type":"assistant","parent_tool_use_id":null,"message":{"content":[],"usage":{"input_tokens":10,"cache_read_input_tokens":90000,"output_tokens":5}}}"#;
        assert_eq!(parse_claude(said, &mut state), [Event::Room { used: 90015, of: None }]);
        let end = r#"{"type":"result","subtype":"success","modelUsage":{"claude-x":{"contextWindow":200000}}}"#;
        assert_eq!(
            parse_claude(end, &mut state),
            [Event::Room {
                used: 90015,
                of: Some(200_000)
            }]
        );
    }

    #[test]
    fn only_known_structured_agents_get_an_adapter() {
        assert_eq!(adapter_for("claude"), Some(Adapter::Claude));
        assert_eq!(adapter_for("codex"), Some(Adapter::Codex));
        assert!(matches!(adapter_for("opencode"), Some(Adapter::Acp(_))));
        assert!(matches!(adapter_for("gemini"), Some(Adapter::Acp(_))));
        for id in ["cursor", "antigravity", "vscode", "zed", "copilot", "windsurf"] {
            assert_eq!(adapter_for(id), None, "{id}");
        }
    }

    #[test]
    fn claude_gets_only_the_scoped_server_and_no_shell_or_file_tools() {
        let (args, config) = arguments(&Adapter::Claude, &turn());
        assert!(args.contains(&"--strict-mcp-config".to_owned()));
        // The only tool of its own is the one that loads Streamerz's.
        assert!(args.windows(2).any(|w| w == ["--tools", "ToolSearch"]));
        assert!(args.windows(2).any(|w| w == ["--allowedTools", "mcp__streamerz"]));
        let config = config.unwrap();
        assert_eq!(config["mcpServers"]["streamerz"]["command"], "/opt/Streamerz");
        assert_eq!(config["mcpServers"]["streamerz"]["env"]["STREAMERZ_ASSISTANT"], "t0k");
        assert_eq!(config["mcpServers"].as_object().unwrap().len(), 1);
        let mut resumed = turn();
        resumed.resume = Some("abc".into());
        let (args, _) = arguments(&Adapter::Claude, &resumed);
        assert!(args.windows(2).any(|w| w == ["--resume", "abc"]));
    }

    #[test]
    fn codex_runs_read_only_with_the_scoped_server() {
        let (args, config) = arguments(&Adapter::Codex, &turn());
        assert!(config.is_none());
        assert!(args.windows(2).any(|w| w == ["-c", "sandbox_mode=\"read-only\""]));
        assert!(args
            .iter()
            .any(|a| a == "mcp_servers.streamerz.command=\"/opt/Streamerz\""));
        assert!(args.iter().any(|a| a.contains("STREAMERZ_ASSISTANT = \"t0k\"")));
        assert_eq!(args.last().unwrap(), "-");
        assert_eq!(args[1], "--json");
    }

    #[test]
    fn codex_is_kept_to_streamerz_tools_with_only_the_switches_it_knows() {
        let features =
            "apps                stable  true\nhooks  stable true\nshell_tool stable true\nfast_mode stable true\n";
        let servers = ["serena".to_owned(), "streamerz".to_owned(), "ai-memory".to_owned()];
        let args = codex_lockdown(features, &servers);
        for wanted in [
            "features.apps=false",
            "features.hooks=false",
            "features.shell_tool=false",
            "web_search=\"disabled\"",
            "mcp_servers.serena.enabled=false",
            "mcp_servers.ai-memory.enabled=false",
        ] {
            assert!(args.iter().any(|a| a == wanted), "{wanted}");
        }
        // Unknown to this Codex, or Streamerz's own server: left alone.
        assert!(!args
            .iter()
            .any(|a| a.contains("browser_use") || a.contains("fast_mode")));
        assert!(!args.iter().any(|a| a.contains("mcp_servers.streamerz")));
        assert!(args.chunks(2).all(|pair| pair[0] == "-c"));
    }

    #[test]
    fn codex_lets_streamerz_gate_its_tools_and_resumes_the_chat() {
        let (args, _) = arguments(&Adapter::Codex, &turn());
        assert!(args
            .iter()
            .any(|a| a == "mcp_servers.streamerz.default_tools_approval_mode=\"approve\""));
        assert!(args.iter().any(|a| a == "mcp_servers.streamerz.tool_timeout_sec=43200"));
        let mut resumed = turn();
        resumed.resume = Some("01a2-thread".into());
        let (args, _) = arguments(&Adapter::Codex, &resumed);
        assert_eq!(&args[..2], ["exec", "resume"]);
        assert_eq!(&args[args.len() - 2..], ["01a2-thread", "-"]);
        assert!(!args.iter().any(|a| a == "--sandbox"));
    }

    #[test]
    fn claude_stream_json_becomes_text_and_tool_events() {
        let mut state = Parse::default();
        let mut events = Vec::new();
        for line in [
            r#"{"type":"system","subtype":"init","session_id":"s1"}"#,
            r#"{"type":"assistant","message":{"content":[{"type":"text","text":"Looking."},{"type":"tool_use","id":"t1","name":"mcp__streamerz__list_actions","input":{}}]}}"#,
            r#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t1","content":[{"type":"text","text":"3 actions"}]}]}}"#,
            r#"{"type":"assistant","message":{"content":[{"type":"text","text":"You have 3."}]}}"#,
            r#"not json"#,
            r#"{"type":"result","subtype":"success","session_id":"s1","result":"You have 3."}"#,
        ] {
            events.extend(parse_claude(line, &mut state));
        }
        assert_eq!(
            events,
            vec![
                Event::Provider("s1".into()),
                Event::Sign(Sign::Waiting),
                Event::Text("Looking.".into()),
                Event::Tool {
                    call: "t1".into(),
                    name: "list_actions".into(),
                    args: json!({})
                },
                Event::ToolDone {
                    call: "t1".into(),
                    ok: true,
                    result: "3 actions".into()
                },
                Event::Text("\n\nYou have 3.".into()),
                Event::Provider("s1".into()),
            ]
        );
        let failed = parse_claude(
            r#"{"type":"result","subtype":"error_max_turns","is_error":true}"#,
            &mut state,
        );
        assert_eq!(failed, vec![Event::Failed("error_max_turns".into())]);
    }

    #[test]
    fn an_agent_with_nothing_to_show_still_gives_signs_of_life() {
        let mut state = Parse::default();
        let mut signs = Vec::new();
        for line in [
            r#"{"type":"system","subtype":"init","session_id":"s","model":"claude-opus-5-6"}"#,
            r#"{"type":"system","subtype":"api_retry","attempt":2,"max_retries":10}"#,
            r#"{"type":"stream_event","event":{"type":"content_block_start","content_block":{"type":"thinking"}}}"#,
            r#"{"type":"stream_event","event":{"type":"content_block_start","content_block":{"type":"tool_use","name":"ToolSearch"}}}"#,
            r#"{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"input_json_delta","partial_json":"{}"}}}"#,
            r#"{"type":"stream_event","event":{"type":"content_block_start","content_block":{"type":"tool_use","name":"mcp__streamerz__overlay_save"}}}"#,
            r#"{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"input_json_delta","partial_json":"12345"}}}"#,
            r#"{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"input_json_delta","partial_json":"678"}}}"#,
        ] {
            signs.extend(
                parse_claude(line, &mut state)
                    .into_iter()
                    .filter(|event| !matches!(event, Event::Provider(_))),
            );
        }
        let writing = |size| Event::Sign(Sign::Preparing("overlay_save".into(), size));
        assert_eq!(
            signs,
            [
                Event::Model("claude-opus-5-6".into()),
                Event::Sign(Sign::Waiting),
                Event::Sign(Sign::Retrying(2, 10)),
                Event::Sign(Sign::Thinking),
                Event::Sign(Sign::Thinking),
                writing(0),
                writing(5),
                writing(8)
            ]
        );
        let codex = parse_codex(r#"{"type":"item.completed","item":{"type":"reasoning"}}"#, &mut state);
        let acp = acp_update(&json!({"sessionUpdate": "agent_thought_chunk"}));
        assert_eq!(
            (codex, acp),
            (vec![Event::Sign(Sign::Thinking)], vec![Event::Sign(Sign::Thinking)])
        );
    }

    #[test]
    fn a_usage_limit_is_told_from_an_answer_and_says_when_it_ends() {
        let mut state = Parse::default();
        let limit = |until, waiting| Event::Limit { until, waiting };
        let mut claude = |line: &str| parse_claude(line, &mut state);
        assert_eq!(
            claude(r#"{"type":"rate_limit_event","rate_limit_info":{"status":"rejected","resetsAt":1790000000}}"#),
            [limit(Some(1_790_000_000), false)]
        );
        assert_eq!(
            claude(
                r#"{"type":"rate_limit_event","rate_limit_info":{"status":"allowed_warning","resetsAt":1790000000}}"#
            ),
            []
        );
        // It would sit there until then.
        assert_eq!(
            claude(r#"{"type":"system","subtype":"api_retry","attempt":1,"error":{"resets_at":1790000000}}"#),
            [limit(Some(1_790_000_000), true)]
        );
        // The notice of a failure isn't something the assistant said.
        assert_eq!(
            claude(
                r#"{"type":"assistant","error":"rate_limit","message":{"content":[{"type":"text","text":"You've hit your limit"}]}}"#
            ),
            []
        );
    }

    #[test]
    fn codex_getting_past_a_lost_connection_is_no_failure() {
        let mut state = Parse::default();
        assert_eq!(
            parse_codex(
                r#"{"type":"error","message":"Reconnecting... 2/5 (stream closed)"}"#,
                &mut state
            ),
            [Event::Sign(Sign::Retrying(2, 5))]
        );
        // An error is only one once nothing better follows it.
        assert_eq!(
            parse_codex(r#"{"type":"error","message":"stream lost"}"#, &mut state),
            []
        );
        assert_eq!(state.trouble.as_deref(), Some("stream lost"));
        parse_codex(r#"{"type":"turn.completed"}"#, &mut state);
        assert_eq!(state.trouble, None);
        parse_codex(r#"{"type":"error","message":"stream lost"}"#, &mut state);
        assert_eq!(
            parse_codex(r#"{"type":"turn.failed","error":{"message":"offline"}}"#, &mut state),
            [Event::Failed("offline".into())]
        );
        assert_eq!(state.trouble, None, "said once");
    }

    #[test]
    fn claude_says_its_exact_models_and_which_one_it_uses_itself() {
        let models = claude_models(&json!({"models": [
            {"value": "default", "resolvedModel": "claude-opus-5-6", "displayName": "Default"},
            {"value": "opus", "resolvedModel": "claude-opus-5-6", "displayName": "Opus 5.6", "description": "Best",
                "supportedEffortLevels": ["low", "high"]},
            {"value": "claude-opus-5-5", "resolvedModel": "claude-opus-5-5", "displayName": "Opus 5.5", "overflow": true},
        ]}));
        assert_eq!(models.len(), 2, "the default is a mark, not a model");
        assert_eq!(
            (&models[0]["name"], &models[0]["own"]),
            (&json!("Opus 5.6"), &json!(true))
        );
        assert_eq!((&models[1]["own"], &models[1]["more"]), (&json!(false), &json!(true)));
        assert_eq!(models[0]["efforts"], json!(["low", "high"]));
        assert!(claude_models(&Value::Null).is_empty());
    }

    #[test]
    fn codex_items_become_text_and_tool_events() {
        let mut state = Parse::default();
        let mut events = Vec::new();
        for line in [
            r#"{"type":"thread.started","thread_id":"th"}"#,
            r#"{"type":"item.started","item":{"id":"i1","type":"mcp_tool_call","server":"streamerz","tool":"doctor","arguments":{"scope":"obs"}}}"#,
            r#"{"type":"item.completed","item":{"id":"i1","type":"mcp_tool_call","status":"completed","result":{"content":[{"type":"text","text":"ok"}]}}}"#,
            r#"{"type":"item.completed","item":{"id":"i2","type":"agent_message","text":"All good."}}"#,
            r#"{"type":"turn.failed","error":{"message":"quota"}}"#,
        ] {
            events.extend(parse_codex(line, &mut state));
        }
        assert_eq!(events[0], Event::Provider("th".into()));
        assert_eq!(
            events[1],
            Event::Tool {
                call: "i1".into(),
                name: "doctor".into(),
                args: json!({"scope": "obs"})
            }
        );
        assert_eq!(
            events[2],
            Event::ToolDone {
                call: "i1".into(),
                ok: true,
                result: "ok".into()
            }
        );
        assert_eq!(events[3], Event::Text("All good.".into()));
        assert_eq!(events[4], Event::Failed("quota".into()));
    }

    /// A pretend ACP agent on the other end of two pipes: it answers initialize and session/new,
    /// streams two chunks and a tool call, asks permission for a shell and for Streamerz, then ends
    /// the turn (or waits for session/cancel when `hold`).
    pub async fn fake_acp(
        reader: impl AsyncBufRead + Unpin,
        mut writer: impl AsyncWrite + Unpin,
        hold: bool,
        seen: Rc<RefCell<Vec<Value>>>,
    ) {
        let mut lines = reader.lines();
        while let Ok(Some(line)) = lines.next_line().await {
            let message: Value = serde_json::from_str(&line).unwrap();
            seen.borrow_mut().push(message.clone());
            let id = message["id"].clone();
            match message["method"].as_str() {
                Some("initialize") => send(
                    &mut writer,
                    json!({"jsonrpc": "2.0", "id": id, "result": {"protocolVersion": 1, "agentCapabilities": {}}}),
                )
                .await
                .unwrap(),
                Some("session/new") => send(
                    &mut writer,
                    json!({"jsonrpc": "2.0", "id": id, "result": {"sessionId": "S"}}),
                )
                .await
                .unwrap(),
                Some("session/prompt") => {
                    for chunk in ["Hel", "lo"] {
                        send(&mut writer, json!({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": "S",
                            "update": {"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": chunk}}}})).await.unwrap();
                    }
                    send(&mut writer, json!({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": "S",
                        "update": {"sessionUpdate": "tool_call", "toolCallId": "c1", "title": "streamerz/list_actions", "status": "pending", "rawInput": {}}}})).await.unwrap();
                    for (n, title) in [(90, "Run shell"), (91, "streamerz/list_actions")] {
                        send(&mut writer, json!({"jsonrpc": "2.0", "id": n, "method": "session/request_permission", "params": {"sessionId": "S",
                            "toolCall": {"toolCallId": "c1", "title": title},
                            "options": [{"optionId": "yes", "kind": "allow_once"}, {"optionId": "no", "kind": "reject_once"}]}})).await.unwrap();
                    }
                    // The answers come back before the turn ends, as a real agent waits for them.
                    for _ in 0..2 {
                        if let Ok(Some(line)) = lines.next_line().await {
                            seen.borrow_mut().push(serde_json::from_str(&line).unwrap());
                        }
                    }
                    send(&mut writer, json!({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": "S",
                        "update": {"sessionUpdate": "tool_call_update", "toolCallId": "c1", "status": "completed", "rawOutput": "2 actions"}}})).await.unwrap();
                    if !hold {
                        send(
                            &mut writer,
                            json!({"jsonrpc": "2.0", "id": id, "result": {"stopReason": "end_turn"}}),
                        )
                        .await
                        .unwrap();
                    } else {
                        seen.borrow_mut().push(json!({"held": id}));
                    }
                }
                Some("session/cancel") => {
                    let held = seen.borrow().iter().find_map(|m| m.get("held").cloned()).unwrap();
                    send(
                        &mut writer,
                        json!({"jsonrpc": "2.0", "id": held, "result": {"stopReason": "cancelled"}}),
                    )
                    .await
                    .unwrap();
                }
                _ => {}
            }
        }
    }

    fn collecting() -> (Sink, Rc<RefCell<Vec<Event>>>) {
        let events = Rc::new(RefCell::new(Vec::new()));
        let into = events.clone();
        (Rc::new(move |event| into.borrow_mut().push(event)), events)
    }

    #[test]
    fn an_acp_turn_streams_text_and_tools_and_refuses_what_is_not_streamerz() {
        crate::engine::tests::run(async {
            let (client, agent) = tokio::io::duplex(64 * 1024);
            let (agent_read, agent_write) = tokio::io::split(agent);
            let (client_read, client_write) = tokio::io::split(client);
            let seen = Rc::new(RefCell::new(Vec::new()));
            tokio::task::spawn_local(fake_acp(
                tokio::io::BufReader::new(agent_read),
                agent_write,
                false,
                seen.clone(),
            ));
            let (sink, events) = collecting();
            let stopped = acp(
                tokio::io::BufReader::new(client_read),
                client_write,
                &turn(),
                &sink,
                &Notify::new(),
                &|_| {},
            )
            .await
            .unwrap();
            assert!(!stopped);
            let events = events.borrow();
            let text: String = events
                .iter()
                .filter_map(|e| if let Event::Text(t) = e { Some(t.as_str()) } else { None })
                .collect();
            assert_eq!(text, "Hello");
            assert!(events.contains(&Event::Tool {
                call: "c1".into(),
                name: "list_actions".into(),
                args: json!({})
            }));
            assert!(events.contains(&Event::ToolDone {
                call: "c1".into(),
                ok: true,
                result: "2 actions".into()
            }));
            let seen = seen.borrow();
            let new = seen.iter().find(|m| m["method"] == "session/new").unwrap();
            assert_eq!(new["params"]["mcpServers"][0]["name"], "streamerz");
            assert_eq!(new["params"]["mcpServers"][0]["env"][0]["value"], "t0k");
            let init = seen.iter().find(|m| m["method"] == "initialize").unwrap();
            assert_eq!(init["params"]["clientCapabilities"]["terminal"], false);
            let answer = |n: u64| {
                seen.iter().find(|m| m["id"] == n && m.get("method").is_none()).unwrap()["result"]["outcome"]
                    ["optionId"]
                    .clone()
            };
            assert_eq!(answer(90), "no", "a shell is refused");
            assert_eq!(answer(91), "yes", "Streamerz's tools go to the broker");
        });
    }

    #[test]
    fn stop_cancels_an_acp_turn() {
        crate::engine::tests::run(async {
            let (client, agent) = tokio::io::duplex(64 * 1024);
            let (agent_read, agent_write) = tokio::io::split(agent);
            let (client_read, client_write) = tokio::io::split(client);
            let seen = Rc::new(RefCell::new(Vec::new()));
            tokio::task::spawn_local(fake_acp(
                tokio::io::BufReader::new(agent_read),
                agent_write,
                true,
                seen.clone(),
            ));
            let (sink, _) = collecting();
            let stop = Rc::new(Notify::new());
            let stopping = stop.clone();
            tokio::task::spawn_local(async move {
                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                stopping.notify_one();
            });
            let stopped = acp(
                tokio::io::BufReader::new(client_read),
                client_write,
                &turn(),
                &sink,
                &stop,
                &|_| {},
            )
            .await
            .unwrap();
            assert!(stopped);
            assert!(seen.borrow().iter().any(|m| m["method"] == "session/cancel"));
        });
    }

    #[test]
    fn a_picked_model_and_effort_reach_the_agent_and_nothing_else_does() {
        let has = |args: &[String], pair: [&str; 2]| args.windows(2).any(|w| w == pair);
        let (plain, _) = arguments(&Adapter::Claude, &turn());
        assert!(!plain.iter().any(|a| a == "--model" || a == "--effort"));
        assert!(has(&plain, ["--system-prompt", "Be brief."]));
        let mut picked = turn();
        picked.model = "opus".into();
        picked.effort = "high".into();
        let (args, _) = arguments(&Adapter::Claude, &picked);
        assert!(has(&args, ["--model", "opus"]) && has(&args, ["--effort", "high"]));
        let (args, _) = arguments(&Adapter::Codex, &picked);
        assert!(has(&args, ["-c", "model=\"opus\""]) && has(&args, ["-c", "model_reasoning_effort=\"high\""]));
        // Told once what it is for: an agent that goes on with its chat knows.
        assert_eq!(picked.message(), "Be brief.\n\nhello");
        picked.resume = Some("x".into());
        assert_eq!(picked.message(), "hello");
    }

    #[test]
    fn claude_text_shows_as_it_is_written_and_only_once() {
        let mut state = Parse::default();
        let mut text = String::new();
        for line in [
            r#"{"type":"stream_event","event":{"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}}"#,
            r#"{"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Look"}}}"#,
            r#"{"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"ing."}}}"#,
            r#"{"type":"assistant","message":{"content":[{"type":"text","text":"Looking."}]}}"#,
            r#"{"type":"stream_event","event":{"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}}"#,
            r#"{"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Done."}}}"#,
            r#"{"type":"assistant","message":{"content":[{"type":"text","text":"Done."}]}}"#,
        ] {
            for event in parse_claude(line, &mut state) {
                if let Event::Text(more) = event {
                    text.push_str(&more);
                }
            }
        }
        assert_eq!(text, "Looking.\n\nDone.");
    }

    #[test]
    fn an_acp_agent_tells_its_models_the_new_way_or_the_old() {
        let new = json!({"sessionId": "s", "configOptions": [
            {"id": "m", "category": "model", "options": [{"value": "a/b", "name": "B", "description": "Quick"}]},
            {"id": "e", "category": "thought_level", "options": [{"value": "default"}, {"value": "high"}]}]});
        let models = models_in(&new);
        assert_eq!(models[0]["id"], "a/b");
        assert_eq!(models[0]["efforts"], json!(["high"]));
        let old = json!({"models": {"availableModels": [{"modelId": "x", "name": "X"}]}});
        assert_eq!(models_in(&old)[0]["id"], "x");
        assert!(models_in(&json!({})).is_empty());
    }
}

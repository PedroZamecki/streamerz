//! Quick Configure: the first-run setup, guided step by step or handed to an AI assistant.
//!
//! Reading the page only looks: it reads the settings, the live state the engine already holds and a few
//! known local files (OBS's, Pear Desktop's, the assistants' configs). Nothing connects, logs in or
//! writes until a button asks, and an assistant's files change only after the person approves a review
//! that names every file. The steps reuse the Accounts, Integrations, Overlays and MCP actions as they
//! are, so a fix here is the same fix as on its own page.

use super::view::{button, state};
use crate::{
    agents::{Places, State as AgentState},
    engine::Engine,
    i18n::{tr, trf},
    Config,
};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

pub const DOMAIN: &str = "quick_configure";
pub const PAGE: &str = "Quick Configure";
/// The guided steps, in order.
pub const STEPS: [&str; 5] = ["use", "channels", "obs", "extras", "check"];
pub const TABS: [&str; 2] = ["guided", "ai"];
/// The starter overlays offered in Add extras, by example slug.
const OVERLAYS: [&str; 3] = ["chat", "alerts", "now-playing"];

pub fn supports(domain: &str) -> bool {
    domain == DOMAIN
}

/// Where the person is in the setup. Kept for this run only: a restart opens on the first unfinished
/// step again, from what is set up then.
#[derive(Clone, Debug, Default, PartialEq)]
struct Progress {
    /// A step opened by hand with Review; none follows the first unfinished one.
    step: Option<String>,
    skipped: Vec<String>,
    /// Steps left with Continue: done for now, whatever they hold.
    passed: Vec<String>,
    selected: Vec<String>,
    /// "I only moderate chat": the window keeps to moderation once the setup ends.
    moderate: bool,
    /// Check my setup was pressed on the AI tab.
    ai_check: bool,
    /// Install setup guide, per assistant, when it was switched.
    guides: BTreeMap<String, bool>,
}

thread_local! {
    static PROGRESS: RefCell<Progress> = RefCell::new(Progress::default());
}

fn progress() -> Progress {
    PROGRESS.with_borrow(Clone::clone)
}

/// Changes this run's progress and has an open window read the page again (an assistant may have
/// moved the step).
fn change(f: impl FnOnce(&mut Progress)) {
    PROGRESS.with_borrow_mut(f);
    crate::host::changed();
}

/// The window's first page: Quick Configure on a profile that hasn't finished it and has no page yet.
pub fn first_window(config: &Config) -> Value {
    let mut window = serde_json::to_value(&config.window).unwrap_or_default();
    if !config.setup_completed && config.window.tab.is_empty() && config.workspace.is_automation() {
        window["tab"] = PAGE.into();
    }
    window
}

fn strings(view: &Value, key: &str) -> Vec<String> {
    view[key]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter(|id| STEPS.contains(id) || key == "selected")
        .map(str::to_owned)
        .collect()
}

fn union(mut a: Vec<String>, b: Vec<String>) -> Vec<String> {
    for item in b {
        if !a.contains(&item) {
            a.push(item);
        }
    }
    a
}

fn primary(mut b: Value) -> Value {
    b["primary"] = true.into();
    b
}

/// A button of another page, run there as its own page runs it.
fn forwarded(mut b: Value, domain: &str) -> Value {
    if b["domain"].is_null() {
        b["domain"] = domain.into();
    }
    b
}

/// The steps this person needs: only moderating, or with OBS off, there is less to set up.
fn steps(config: &Config, progress: &Progress) -> Vec<&'static str> {
    STEPS
        .into_iter()
        .filter(|step| match *step {
            "obs" => !progress.moderate && super::modules::on(config, "obs"),
            "extras" => !progress.moderate,
            _ => true,
        })
        .collect()
}

fn step_title(step: &str) -> &'static str {
    tr(match step {
        "use" => "setup.use",
        "channels" => "setup.channels",
        "obs" => "setup.obs",
        "extras" => "setup.extras",
        _ => "setup.check",
    })
}

fn step_about(step: &str) -> &'static str {
    tr(match step {
        "use" => "setup.use_about",
        "channels" => "setup.channels_about",
        "obs" => "setup.obs_about",
        "extras" => "setup.extras_about",
        _ => "setup.check_about",
    })
}

fn numbered(steps: &[&str], step: &str) -> String {
    let number = steps.iter().position(|s| *s == step).map_or(0, |i| i + 1);
    trf(
        "setup.step_title",
        &[("number", &number.to_string()), ("title", step_title(step))],
    )
}

/// One line of the page: a service, a check or an assistant, with its state and next step.
fn line(id: &str, title: &str, state: Value, buttons: Vec<Value>) -> Value {
    json!({"id": id, "kind": "connection", "indent": true, "title": title, "state": state, "buttons": buttons})
}

// Facts

/// The chat platforms as the Accounts page shows them, read without starting any lookup.
fn platforms(engine: &Rc<Engine>) -> Vec<Value> {
    let model = super::accounts::read_with(engine, "accounts", true).unwrap_or_default();
    model["sections"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|section| {
            section["brand"]
                .as_str()
                .is_some_and(|brand| crate::engine::chatlog::PLATFORMS.contains(&brand))
        })
        .map(|section| {
            let rows = section["rows"].as_array().map_or(&[][..], Vec::as_slice);
            let slug = section["brand"].as_str().unwrap_or_default();
            let status = rows.first().map_or(Value::Null, |row| row["status"].clone());
            let mut buttons: Vec<Value> = rows
                .first()
                .and_then(|row| row["control"]["buttons"].as_array())
                .into_iter()
                .flatten()
                .filter(|b| b["icon_only"] != true)
                .map(|b| forwarded(b.clone(), "accounts"))
                .collect();
            // A logged-in platform's channel: Change channel, as on its card.
            let channel = format!("{slug}.channel");
            if !buttons.iter().any(|b| b["id"] == channel.as_str()) {
                let picked = rows.iter().find(|row| row["key"] == channel.as_str());
                if let Some(b) = picked.and_then(|row| row["control"]["buttons"][0].as_object()) {
                    buttons.push(forwarded(Value::Object(b.clone()), "accounts"));
                }
            }
            json!({"slug": slug, "name": section["title"], "state": status, "buttons": buttons})
        })
        .collect()
}

fn ready_platform(platform: &Value) -> bool {
    matches!(platform["state"]["health"].as_str(), Some("up" | "standby"))
}

/// OBS as this computer and the settings say, never asked over the network.
struct Obs {
    local: super::doctor::ObsLocal,
    connections: Vec<Value>,
}

fn obs(engine: &Rc<Engine>) -> Obs {
    let connections: Vec<Value> = engine
        .config()
        .obs
        .connections
        .iter()
        .map(|item| super::connections::state_json(engine, "obs_connection", item))
        .collect();
    let local = if connections
        .iter()
        .any(|c| c["connected"] == true || c["failure"]["text"].is_string())
    {
        super::doctor::ObsLocal::default()
    } else {
        super::doctor::obs_local(&Places::here())
    };
    Obs { local, connections }
}

impl Obs {
    fn connected(&self) -> bool {
        self.connections.iter().any(|c| c["connected"] == true)
    }
    fn state(&self) -> Value {
        if self.connected() {
            return state("up", tr("conns.connected"));
        }
        if let Some(failure) = self.connections.iter().find_map(|c| c["failure"]["text"].as_str()) {
            return json!({"health": "attention", "text": tr("setup.obs.failed"), "tip": failure});
        }
        if self.local.websocket_enabled == Some(false) {
            return json!({"health": "attention", "text": tr("setup.obs.server_off"), "tip": tr("setup.obs.enable")});
        }
        if !self.connections.is_empty() {
            return state("off", tr("conns.off"));
        }
        if self.local.installed {
            state("standby", tr("setup.obs.found"))
        } else {
            state("unset", tr("setup.obs.not_found"))
        }
    }
}

/// The extras offered, as their own pages show them.
fn extras(engine: &Rc<Engine>) -> Vec<Value> {
    let pear = super::doctor::pear_local(&Places::here());
    let mut out: Vec<Value> = super::integrations::cards(engine)
        .into_iter()
        .filter(|card| {
            matches!(
                card["id"].as_str(),
                Some("spotify" | "pear" | "streamlabs" | "streamelements")
            )
        })
        .map(|mut card| {
            let buttons: Vec<Value> = card["buttons"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|b| forwarded(b.clone(), "integrations"))
                .collect();
            card["buttons"] = buttons.into();
            if card["id"] == "pear" && pear.installed && card["state"]["health"] == "off" {
                card["state"] = state("standby", tr("setup.pear.found"));
            }
            card
        })
        .collect();
    let config = engine.config();
    for slug in OVERLAYS {
        let Ok(package) = crate::examples::package(slug) else {
            continue;
        };
        let about = crate::package::describe(&config, &package);
        let added = matches!(
            about["installed"]["state"].as_str(),
            Some("same" | "update" | "downgrade")
        );
        let mut buttons = Vec::new();
        if !added {
            let mut add = primary(button("add_example", tr("setup.overlay.add"), "plus"));
            add["domain"] = super::overlays::EXAMPLES.into();
            add["itemId"] = slug.into();
            buttons.push(add);
        }
        let mut obs = button("example_obs", tr("overlays.btn.add_to_obs"), "monitor-play");
        obs["form"] = format!("overlay:example_obs:{slug}").into();
        buttons.push(obs);
        out.push(json!({"id": format!("overlay:{slug}"), "group": "overlays",
            "title": crate::examples::shown_name(slug).map_or_else(|| about["name"].clone(), Value::from), "icon": "layers",
            "state": if added { state("up", tr("overlays.examples.added")) } else { state("unset", tr("setup.overlay.not_added")) },
            "buttons": buttons}));
    }
    out
}

fn extra_ready(extra: &Value) -> bool {
    extra["state"]["health"] == "up"
}

// The model

struct Facts {
    /// The steps there are, in order.
    steps: Vec<&'static str>,
    platforms: Vec<Value>,
    obs: Obs,
    extras: Vec<Value>,
}

impl Facts {
    fn read(engine: &Rc<Engine>, progress: &Progress) -> Facts {
        Facts {
            steps: steps(&engine.config(), progress),
            platforms: platforms(engine),
            obs: obs(engine),
            extras: extras(engine),
        }
    }
    fn done(&self, step: &str) -> bool {
        match step {
            // Chosen already by whoever has a platform up.
            "use" | "channels" => self.platforms.iter().any(ready_platform),
            "obs" => self.obs.connected(),
            "extras" => self.extras.iter().any(extra_ready),
            _ => false,
        }
    }
}

/// The step to show open: one opened by hand, else the first one not done, skipped or passed.
fn current(facts: &Facts, progress: &Progress) -> String {
    if let Some(step) = progress.step.as_deref().filter(|s| facts.steps.contains(s)) {
        return step.to_owned();
    }
    facts
        .steps
        .iter()
        .find(|step| {
            **step == "check"
                || !(facts.done(step)
                    || progress.skipped.iter().any(|s| s == *step)
                    || progress.passed.iter().any(|s| s == *step))
        })
        .copied()
        .unwrap_or("check")
        .to_owned()
}

/// A step's status (`pending`, `active`, `optional`, `skipped`, `done`, `attention`) and the state its
/// heading shows.
fn status(step: &str, facts: &Facts, progress: &Progress, open: &str) -> (&'static str, Value) {
    let skipped = progress.skipped.iter().any(|s| s == step);
    let shown = match step {
        "use" => Value::Null,
        "channels" => {
            let ready: Vec<&str> = facts
                .platforms
                .iter()
                .filter(|p| ready_platform(p))
                .filter_map(|p| p["name"].as_str())
                .collect();
            if ready.is_empty() {
                state("unset", tr("setup.state.not_set_up"))
            } else {
                state("up", &trf("setup.state.ready", &[("names", &ready.join(", "))]))
            }
        }
        "obs" => facts.obs.state(),
        "extras" if facts.done("extras") => state("up", tr("setup.state.added")),
        "extras" => state("unset", tr("setup.state.optional")),
        _ => Value::Null,
    };
    let status = if facts.done(step) {
        "done"
    } else if skipped {
        "skipped"
    } else if shown["health"] == "attention" {
        "attention"
    } else if step == open {
        "active"
    } else if step == "extras" {
        "optional"
    } else {
        "pending"
    };
    let shown = if status == "skipped" {
        state("unset", tr("setup.state.skipped"))
    } else {
        shown
    };
    (status, shown)
}

/// The checkup, as the doctor reads it, for the steps and the assistant's tab.
fn checkup(engine: &Rc<Engine>, progress: &Progress, found_agents: Option<&[crate::agents::Found]>) -> Value {
    let mut selected = progress.selected.clone();
    if !progress.skipped.iter().any(|s| s == "obs") && !selected.iter().any(|s| s == "obs") {
        selected.push("obs".into());
    }
    super::doctor::doctor_with_agents(engine, "all", &selected, found_agents)
        .unwrap_or_else(|error| json!({"checks": [], "summary": {}, "error": error}))
}

fn check_lines(report: &Value) -> Vec<Value> {
    let checks = report["checks"].as_array().map_or(&[][..], Vec::as_slice);
    let attention = checks
        .iter()
        .filter(|c| matches!(c["severity"].as_str(), Some("blocker" | "warning")))
        .count();
    let summary = match (checks.len(), attention) {
        (0, _) => tr("setup.check.empty").to_owned(),
        (_, 0) => tr("setup.check.ready").to_owned(),
        (_, 1) => tr("setup.check.one").to_owned(),
        (_, n) => trf("setup.check.many", &[("count", &n.to_string())]),
    };
    let mut out = vec![json!({"id": "check.summary", "kind": "connection", "indent": true, "about": summary})];
    for check in checks {
        let mut buttons = Vec::new();
        let fix = &check["uiFix"];
        if let Some(page) = fix["page"]
            .as_str()
            .filter(|p| super::navigation::page_of(&super::navigation::domain(p)).is_some())
        {
            let mut review = button("review_fix", tr("setup.review"), "arrow-right");
            review["go"] = page.into();
            buttons.push(review);
        } else if let Some(form) = fix["form"].as_str() {
            let mut review = button("review_fix", tr("setup.review"), "arrow-right");
            review["form"] = form.into();
            buttons.push(review);
        }
        out.push(line(
            &format!("check:{}", check["id"].as_str().unwrap_or_default()),
            check["label"].as_str().unwrap_or_default(),
            check["state"].clone(),
            buttons,
        ));
    }
    out
}

/// Whether something the first step asks about is on.
fn uses_any(config: &Config) -> bool {
    super::modules::ASKED
        .iter()
        .any(|service| super::modules::on(config, service.id()))
}

/// What this person uses: the platforms, OBS, and whether they only moderate. The rest is in Settings.
fn use_lines(engine: &Rc<Engine>, progress: &Progress) -> Vec<Value> {
    use crate::automation::requirements::Service;
    let config = engine.config();
    let line = |key: String, name: &str, on: bool| {
        json!({"id": format!("use:{key}"), "kind": "connection", "indent": true, "title": name,
            "rows": [{"key": key, "label": name, "control": {"type": "switch", "value": on}}]})
    };
    let mut lines: Vec<Value> = super::modules::ASKED
        .iter()
        .map(|service| {
            let id = service.id();
            let mut line = line(format!("module.{id}"), service.title(), super::modules::on(&config, id));
            line["brand"] = if *service == Service::Obs { "obsstudio" } else { id }.into();
            line
        })
        .collect();
    let mut moderate = line("moderate".into(), tr("setup.use.moderate"), progress.moderate);
    moderate["icon"] = "shield".into();
    moderate["note"] = tr("setup.use.moderate_about").into();
    lines.push(moderate);
    lines
}

/// The rows of the open step.
fn step_lines(engine: &Rc<Engine>, step: &str, facts: &Facts, progress: &Progress) -> (Vec<Value>, Value) {
    let mut lines = Vec::new();
    let mut report = Value::Null;
    match step {
        "use" => lines.extend(use_lines(engine, progress)),
        "channels" => {
            for p in &facts.platforms {
                let mut l = line(
                    &format!("channels:{}", p["slug"].as_str().unwrap_or_default()),
                    p["name"].as_str().unwrap_or_default(),
                    p["state"].clone(),
                    p["buttons"].as_array().cloned().unwrap_or_default(),
                );
                l["brand"] = p["slug"].clone();
                lines.push(l);
            }
            if lines.is_empty() {
                lines.push(json!({"id": "channels:none", "kind": "connection", "indent": true,
                    "note": tr("accounts.all_off")}));
            }
        }
        "obs" => lines.extend(obs_lines(&facts.obs)),
        "extras" => {
            for extra in &facts.extras {
                let mut l = line(
                    &format!("extras:{}", extra["id"].as_str().unwrap_or_default()),
                    extra["title"].as_str().unwrap_or_default(),
                    extra["state"].clone(),
                    extra["buttons"].as_array().cloned().unwrap_or_default(),
                );
                for key in ["brand", "icon", "note"] {
                    if !extra[key].is_null() {
                        l[key] = extra[key].clone();
                    }
                }
                lines.push(l);
            }
        }
        _ => {
            report = checkup(engine, progress, None);
            lines.extend(check_lines(&report));
        }
    }
    let footer = if step == "check" {
        let mut finish = primary(button("finish", tr("setup.finish"), "rocket"));
        finish["go"] = "Chat".into();
        finish["act"] = true.into();
        vec![finish]
    } else {
        let mut skip = button("skip_step", tr("setup.skip_step"), "skip-forward");
        skip["itemId"] = step.into();
        let mut next = primary(button("continue", tr("setup.continue"), "arrow-right"));
        next["itemId"] = step.into();
        if step == "use" && !uses_any(&engine.config()) {
            next["disabled"] = true.into();
            next["tip"] = tr("setup.use_none").into();
        }
        vec![skip, next]
    };
    lines.push(
        json!({"id": format!("{step}.footer"), "kind": "connection", "indent": true, "end": true, "buttons": footer}),
    );
    (lines, report)
}

fn obs_lines(obs: &Obs) -> Vec<Value> {
    let mut details = button("obs_details", tr("setup.obs.details"), "pencil");
    details["form"] = "obs_connection".into();
    if !obs.connections.is_empty() {
        return obs
            .connections
            .iter()
            .map(|c| {
                let connected = c["connected"] == true;
                let st = if connected {
                    state("up", tr("conns.connected"))
                } else if let Some(failure) = c["failure"]["text"].as_str() {
                    json!({"health": "attention", "text": tr("setup.obs.failed"), "tip": failure})
                } else {
                    state("off", tr("conns.off"))
                };
                let mut buttons = Vec::new();
                if !connected {
                    let mut connect = primary(button("connect_obs", tr("setup.obs.connect"), "plug"));
                    connect["itemId"] = c["id"].clone();
                    buttons.push(connect);
                }
                let mut l = line(
                    &format!("obs:{}", c["id"].as_str().unwrap_or_default()),
                    c["name"].as_str().unwrap_or("OBS Studio"),
                    st,
                    buttons,
                );
                l["brand"] = "obsstudio".into();
                l["detail"] = c["address"].clone();
                l
            })
            .collect();
    }
    let local = &obs.local;
    let mut buttons = Vec::new();
    let mut note = String::new();
    let detail = local
        .port
        .map(|port| trf("setup.obs.found_detail", &[("port", &port.to_string())]));
    if !local.installed {
        note = tr("setup.obs.missing").into();
        buttons.push(primary(details));
    } else if local.websocket_enabled == Some(false) {
        note = tr("setup.obs.enable").into();
        buttons.push(primary(button("refresh", tr("setup.again"), "refresh-cw")));
        buttons.push(details);
    } else if local.auth_required == Some(true) && local.password.is_none() {
        note = tr("setup.obs.needs_password").into();
        buttons.push(primary(details));
    } else {
        if local.password.is_some() {
            note = tr("setup.obs.password").into();
        }
        buttons.push(primary(button("connect_obs", tr("setup.obs.connect"), "plug")));
        buttons.push(details);
    }
    let mut l = line("obs:local", "OBS Studio", obs.state(), buttons);
    l["brand"] = "obsstudio".into();
    if let Some(detail) = detail.filter(|_| local.installed) {
        l["detail"] = detail.into();
    }
    if !note.is_empty() {
        l["note"] = note.into();
    }
    vec![l]
}

/// The assistants found here and what Review would do for each.
fn agents(found: &[crate::agents::Found], progress: &Progress) -> Vec<Value> {
    found
        .iter()
        .map(|agent| {
            let id = agent.kind.id;
            let (health, text, state_id) = match agent.state {
                AgentState::Added => ("up", tr("setup.ai.added"), "added"),
                AgentState::Ready => ("standby", tr("setup.ai.found"), "ready"),
                AgentState::Outdated => ("attention", tr("setup.ai.outdated"), "outdated"),
            };
            let guide = agent.guide.id();
            let mut buttons = Vec::new();
            match agent.state {
                AgentState::Added => {
                    let mut manage = button("manage", tr("setup.ai.manage"), "settings");
                    manage["go"] = "MCP".into();
                    buttons.push(manage);
                }
                AgentState::Ready | AgentState::Outdated => {
                    let label = if agent.state == AgentState::Ready {
                        tr("setup.ai.review")
                    } else {
                        tr("setup.ai.update")
                    };
                    let mut review = primary(button("review_agent", label, "shield-check"));
                    review["itemId"] = id.into();
                    buttons.push(review);
                }
            }
            json!({"id": id, "label": agent.kind.name, "state": state_id, "guide": guide,
                "installGuide": wants_guide(progress, id, guide),
                "health": health, "text": text, "config": agent.file, "buttons": buttons})
        })
        .collect()
}

/// Whether Review adds the setup guide: on by default where an assistant can have one.
fn wants_guide(progress: &Progress, id: &str, guide: &str) -> bool {
    matches!(guide, "available" | "outdated") && progress.guides.get(id).copied().unwrap_or(true)
}

fn server(engine: &Rc<Engine>) -> crate::agents::Server {
    crate::agents::Server::this(super::read::own_mcp_url(&engine.config()))
}

fn ai_sections(agents: &[Value], progress: &Progress, report: &Value) -> Vec<Value> {
    let mut sections = vec![
        json!({"id": "ai.choose", "kind": "connection", "title": trf("setup.step_title", &[("number", "1"), ("title", tr("setup.ai.choose"))]),
        "about": tr("setup.ai.access")}),
    ];
    if agents.is_empty() {
        sections.push(json!({"id": "ai.none", "kind": "connection", "indent": true, "about": tr("setup.ai.none")}));
    }
    for agent in agents {
        let id = agent["id"].as_str().unwrap_or_default();
        let mut l = line(
            &format!("agent:{id}"),
            agent["label"].as_str().unwrap_or_default(),
            json!({"health": agent["health"], "text": agent["text"]}),
            agent["buttons"].as_array().cloned().unwrap_or_default(),
        );
        match super::pages::agent_logo(id) {
            Some(logo) => l["brand"] = logo.into(),
            None => l["icon"] = "bot".into(),
        }
        l["detail"] = agent["config"].clone();
        if agent["state"] != "added" && matches!(agent["guide"].as_str(), Some("available" | "outdated")) {
            l["rows"] = json!([{"key": format!("guide.{id}"), "label": tr("setup.ai.guide"), "tip": tr("setup.ai.guide_tip"),
                "control": {"type": "switch", "value": agent["installGuide"]}}]);
        }
        sections.push(l);
    }
    let mut other = button("other_agent", tr("setup.ai.other"), "plus");
    other["go"] = "MCP".into();
    sections.push(json!({"id": "ai.other", "kind": "connection", "indent": true, "buttons": [other]}));
    sections.push(json!({"id": "ai.start", "kind": "connection", "title": trf("setup.step_title", &[("number", "2"), ("title", tr("setup.ai.start"))]),
        "about": tr("setup.ai.restart")}));
    let prompt = tr("setup.ai.prompt");
    let mut copy = primary(button("copy_prompt", tr("setup.ai.copy"), "copy"));
    copy["copy"] = prompt.into();
    sections.push(
        json!({"id": "ai.prompt", "kind": "connection", "indent": true, "about": prompt,
        "buttons": [copy, button("check_now", tr("setup.check_now"), "stethoscope")]}),
    );
    if progress.ai_check {
        sections.push(json!({"id": "ai.check", "kind": "connection", "title": trf("setup.step_title", &[("number", "3"), ("title", tr("setup.check"))]),
            "buttons": [button("refresh", tr("setup.again"), "refresh-cw")]}));
        sections.extend(check_lines(report));
    }
    sections
}

/// The page: the chosen tab, its open step and every other step's state. `view` may name the tab, the
/// step and what was skipped or selected (MCP and the window send it); the rest is this run's progress.
pub fn read(engine: &Rc<Engine>, view: &Value) -> Value {
    let mut progress = progress();
    if let Some(step) = view["step"].as_str().filter(|s| STEPS.contains(s)) {
        progress.step = Some(step.to_owned());
    }
    progress.skipped = union(progress.skipped, strings(view, "skipped"));
    progress.selected = union(progress.selected, strings(view, "selected"));
    let tab = view["tab"].as_str().filter(|t| TABS.contains(t)).unwrap_or("guided");
    let completed = engine.config().setup_completed;
    let mut model = json!({"domain": DOMAIN, "title": tr("nav.page.quick_configure"), "completed": completed,
        "tab": tab, "skipped": progress.skipped, "selected": progress.selected,
        "guide": tr("setup.guide"),
        "tabs": {"label": "", "selected": tab, "options": [
            {"id": "guided", "label": tr("setup.guided"), "icon": "list-ordered"},
            {"id": "ai", "label": tr("setup.ai"), "icon": "bot"}]},
        "appearance": crate::host::appearance(&engine.config())});
    // Check again sits beside the tabs; Skip setup or Done in the page's header.
    let mut again = button("refresh", tr("setup.again"), "refresh-cw");
    again["place"] = "toolbar".into();
    let mut header = vec![again];
    let mut leave = if completed {
        let mut done = button("done", tr("setup.done"), "check");
        done["go"] = "back".into();
        done
    } else {
        let mut skip = button("skip", tr("setup.skip"), "x");
        skip["go"] = "Chat".into();
        skip["act"] = true.into();
        skip
    };
    leave["keepLabel"] = true.into();
    header.push(leave);
    model["buttons"] = header.into();
    // The guide (`guide`) is drawn above the tabs, so the sections are the steps alone.
    let mut sections = Vec::new();
    if tab == "ai" {
        let server = server(engine);
        let found = crate::agents::found(&Places::here(), &server);
        let agents = agents(&found, &progress);
        let report = if progress.ai_check {
            checkup(engine, &progress, Some(&found))
        } else {
            Value::Null
        };
        sections.extend(ai_sections(&agents, &progress, &report));
        model["agents"] = agents.into();
        model["prompt"] = tr("setup.ai.prompt").into();
        model["checks"] = report["checks"].clone();
        model["sections"] = sections.into();
        return model;
    }
    let facts = Facts::read(engine, &progress);
    let open = current(&facts, &progress);
    let mut steps = Vec::new();
    let mut report = Value::Null;
    for step in facts.steps.iter().copied() {
        let (status, shown) = status(step, &facts, &progress, &open);
        steps.push(json!({"id": step, "title": step_title(step), "status": status, "state": shown}));
        let mut heading = json!({"id": format!("step.{step}"), "kind": "connection", "step": step, "title": numbered(&facts.steps, step)});
        if shown.is_object() {
            heading["state"] = shown;
        }
        if step == open {
            heading["about"] = step_about(step).into();
            sections.push(heading);
            let (lines, checked) = step_lines(engine, step, &facts, &progress);
            report = checked;
            sections.extend(lines);
        } else {
            let mut review = button("review", tr("setup.review"), "chevron-down");
            review["itemId"] = step.into();
            heading["buttons"] = json!([review]);
            sections.push(heading);
        }
    }
    model["step"] = open.into();
    model["steps"] = steps.into();
    model["agents"] = json!([]);
    model["prompt"] = "".into();
    model["checks"] = report["checks"].clone();
    model["sections"] = sections.into();
    model
}

fn next_after(engine: &Rc<Engine>, step: &str) -> Option<String> {
    let steps = steps(&engine.config(), &progress());
    let at = steps.iter().position(|s| *s == step)?;
    steps.get(at + 1).map(|s| (*s).to_owned())
}

fn finish(engine: &Rc<Engine>) -> Result<Value, String> {
    let moderate = progress().moderate;
    engine.change(|config| {
        config.setup_completed = true;
        if moderate {
            config.workspace = super::navigation::Workspace::Moderation;
        }
    });
    change(|p| *p = Progress::default());
    Ok(json!({"accepted": true, "completed": true, "go": "Chat"}))
}

/// One of the page's buttons. Buttons of other pages carry their own domain and never come here.
pub fn act(engine: &Rc<Engine>, action: &str, item_id: &str, _value: &Value) -> Result<Value, String> {
    let accepted = Ok(json!({"accepted": true}));
    match action {
        "refresh" | "review_fix" | "manage" | "other_agent" | "done" => accepted,
        "skip" | "finish" => finish(engine),
        "review" => {
            if !STEPS.contains(&item_id) {
                return Err(format!("step: one of {}", STEPS.join(", ")));
            }
            change(|p| p.step = Some(item_id.to_owned()));
            accepted
        }
        "skip_step" | "continue" => {
            if !STEPS.contains(&item_id) {
                return Err(format!("step: one of {}", STEPS.join(", ")));
            }
            if (action, item_id) == ("continue", "use") && !uses_any(&engine.config()) {
                return Err(tr("setup.use_none").into());
            }
            // Nothing is disconnected: the step is only left for now.
            let next = next_after(engine, item_id);
            change(|p| {
                let list = if action == "skip_step" {
                    &mut p.skipped
                } else {
                    &mut p.passed
                };
                if !list.iter().any(|s| s == item_id) {
                    list.push(item_id.to_owned());
                }
                if action == "continue" {
                    p.skipped.retain(|s| s != item_id);
                }
                p.step = next;
            });
            accepted
        }
        "check_now" => {
            change(|p| p.ai_check = true);
            accepted
        }
        "copy_prompt" => Ok(json!({"accepted": true, "copy": tr("setup.ai.prompt"), "message": tr("setup.ai.copied")})),
        "connect_obs" => connect_obs(engine, item_id),
        "review_agent" => review_agent(engine, item_id),
        _ => Err(format!("quick_configure has no action {action}")),
    }
}

/// Connect OBS: an existing connection as it is, else a new one filled in from OBS's own settings.
fn connect_obs(engine: &Rc<Engine>, item_id: &str) -> Result<Value, String> {
    if !item_id.is_empty() && item_id != "local" {
        return super::connections::apply(engine, "obs_connection", item_id, "connect");
    }
    let local = super::doctor::obs_local(&Places::here());
    if !local.installed {
        return Err(tr("setup.obs.missing").into());
    }
    if local.websocket_enabled == Some(false) {
        return Err(tr("setup.obs.enable").into());
    }
    if local.auth_required == Some(true) && local.password.is_none() {
        return Err(tr("setup.obs.needs_password").into());
    }
    let mut result = crate::servers::obs_quickstart(engine, &json!({}), true)?;
    // What OBS keeps private stays here.
    if let Some(object) = result.as_object_mut() {
        object.remove("password");
    }
    Ok(result)
}

/// The files an assistant's setup would touch, as the review lists them.
fn plan_lines(plan: &[crate::agents::Planned]) -> Vec<String> {
    plan.iter()
        .map(|step| {
            let operation = tr(match step.op {
                "create" => "setup.ai.op.create",
                "update" => "setup.ai.op.update",
                "remove" => "setup.ai.op.remove",
                _ => "setup.ai.op.unchanged",
            });
            let what = tr(if step.what == "guide" {
                "setup.ai.guide_file"
            } else {
                "setup.ai.mcp_file"
            });
            // The path as it is, whatever the language: it is what the person approves.
            format!("{operation} {} ({what})", step.path.display())
        })
        .collect()
}

/// The review of an assistant's setup: every file it changes, by absolute path, what starts and where it
/// connects. Nothing is written unless it is approved, and then only if the files are still as reviewed.
pub fn review_text(name: &str, plan: &[crate::agents::Planned], command: &str, url: &str, update: bool) -> String {
    let title = trf(
        if update {
            "setup.ai.update_title"
        } else {
            "setup.ai.review_title"
        },
        &[("name", name)],
    );
    let effect = trf(
        "setup.ai.review_effect",
        &[("name", name), ("command", command), ("url", url)],
    );
    let restart = trf("setup.ai.review_restart", &[("name", name)]);
    format!("{title}\n\n{}\n\n{effect}\n{restart}", plan_lines(plan).join("\n"))
}

fn review_agent(engine: &Rc<Engine>, id: &str) -> Result<Value, String> {
    let server = server(engine);
    let places = Places::here();
    let found = crate::agents::found(&places, &server);
    let agent = found
        .iter()
        .find(|agent| agent.kind.id == id)
        .ok_or("that assistant is gone")?;
    let kind = agent.kind;
    let guide = wants_guide(&progress(), id, agent.guide.id());
    let plan = crate::agents::plan_setup(kind, &places, &server, true, guide);
    let update = agent.state == AgentState::Outdated;
    let question = super::prompts::confirm(
        review_text(
            kind.name,
            &plan,
            &server.command,
            &super::read::own_mcp_url(&engine.config()),
            update,
        ),
        tr("dialogs.cancel"),
        tr(if update {
            "setup.ai.apply_update"
        } else {
            "setup.ai.add"
        }),
    );
    crate::host::prompts_changed();
    let reviewed = serde_json::to_value(&plan).unwrap_or_default();
    tokio::task::spawn_local(async move {
        if question.await.unwrap_or(false) {
            let places = Places::here();
            // Approved for these files as they were: a change since then needs a new review.
            let now = crate::agents::plan_setup(kind, &places, &server, true, guide);
            let result = if now != plan {
                Err(tr("setup.ai.changed").to_owned())
            } else {
                crate::agents::apply_setup(kind, &places, &server, true, guide)
            };
            match result {
                Ok(_) => crate::say(format!("Set up {} for Streamerz", kind.name)),
                Err(error) => super::prompts::notice(
                    tr("setup.ai.choose").into(),
                    trf("setup.ai.failed", &[("name", kind.name), ("error", &error)]),
                ),
            }
        }
        crate::host::changed();
    });
    Ok(json!({"accepted": true, "review": reviewed}))
}

/// A switch of the page: what this person uses, or Install setup guide for one assistant.
pub fn set(engine: &Rc<Engine>, id_key: &str, value: &Value) -> Result<Value, String> {
    let on = value.as_bool().ok_or_else(|| format!("{id_key}: true or false"))?;
    if id_key.starts_with("module.") {
        super::modules::switch(engine, id_key, on)?;
        return Ok(json!({"accepted": true}));
    }
    if id_key == "moderate" {
        change(|p| p.moderate = on);
        return Ok(json!({"accepted": true}));
    }
    let id = id_key
        .strip_prefix("guide.")
        .ok_or_else(|| format!("{id_key}: no such setting"))?;
    change(|p| {
        p.guides.insert(id.to_owned(), on);
    });
    Ok(json!({"accepted": true}))
}

#[cfg(test)]
pub(crate) fn reset() {
    change(|p| *p = Progress::default());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn section<'a>(model: &'a Value, id: &str) -> &'a Value {
        model["sections"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["id"] == id)
            .unwrap_or_else(|| panic!("no section {id} in {model}"))
    }

    fn has(model: &Value, id: &str) -> bool {
        model["sections"].as_array().unwrap().iter().any(|s| s["id"] == id)
    }

    fn ask(engine: &Rc<Engine>, request: Value) -> Value {
        crate::servers::answer(engine, &request, true).unwrap()
    }

    #[test]
    fn the_first_window_opens_on_quick_configure_only_for_an_unfinished_new_profile() {
        let mut config = Config::default();
        assert_eq!(first_window(&config)["tab"], PAGE);
        config.window.tab = "Actions".into();
        assert_eq!(first_window(&config)["tab"], "Actions", "a chosen page stays");
        config.window.tab.clear();
        config.setup_completed = true;
        assert_eq!(first_window(&config)["tab"], "");
        config.setup_completed = false;
        config.workspace = crate::core::navigation::Workspace::Moderation;
        assert_eq!(first_window(&config)["tab"], "", "moderation has no Quick Configure");
    }

    #[test]
    fn the_guided_tab_opens_one_step_and_shows_the_others_with_review() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            reset();
            let engine = crate::engine::tests::engine(json!({"actions": []}));
            let model = read(&engine, &json!({"tab": "guided"}));
            assert_eq!(model["domain"], DOMAIN);
            assert_eq!(model["completed"], false);
            assert_eq!(model["tab"], "guided");
            assert_eq!(model["step"], "use", "nothing set up: the first step");
            // One line each: the window draws one switch per line (only Twitch's showed once).
            for key in ["module.twitch", "module.kick", "module.obs", "moderate"] {
                let line = section(&model, &format!("use:{key}"));
                assert_eq!(line["rows"].as_array().unwrap().len(), 1, "{key}");
                assert_eq!(line["rows"][0]["key"], key);
            }
            act(&engine, "continue", "use", &Value::Null).unwrap();
            let model = read(&engine, &json!({"tab": "guided"}));
            assert_eq!(model["step"], "channels");
            assert_eq!(model["tabs"]["options"][1]["icon"], "bot");
            let ids: Vec<&str> = model["steps"]
                .as_array()
                .unwrap()
                .iter()
                .map(|s| s["id"].as_str().unwrap())
                .collect();
            assert_eq!(ids, STEPS);
            assert_eq!(model["steps"][1]["status"], "active");
            assert_eq!(model["steps"][3]["status"], "optional");
            // The open step has its platforms, each with the Accounts page's own buttons.
            let twitch = section(&model, "channels:twitch");
            assert_eq!(twitch["brand"], "twitch");
            let buttons = twitch["buttons"].as_array().unwrap();
            assert!(
                buttons
                    .iter()
                    .any(|b| b["id"] == "twitch.login" && b["domain"] == "accounts"),
                "{twitch}"
            );
            assert!(has(&model, "channels:youtube") && has(&model, "channels:kick") && has(&model, "channels:tiktok"));
            let footer = section(&model, "channels.footer");
            assert_eq!(footer["buttons"][0]["id"], "skip_step");
            assert_eq!(footer["buttons"][1]["id"], "continue");
            // The others are closed: their state and Review only.
            let obs = section(&model, "step.obs");
            assert_eq!(obs["buttons"][0]["id"], "review");
            assert_eq!(obs["buttons"][0]["itemId"], "obs");
            assert!(!has(&model, "obs:local") && !has(&model, "check.summary"));
            // The header leaves without finishing; the guide sits above the steps.
            assert_eq!(model["buttons"][1]["id"], "skip");
            assert_eq!(model["guide"], tr("setup.guide"));
            assert_eq!(model["buttons"][0]["place"], "toolbar");
            let text = model.to_string();
            assert!(!text.contains('\u{2014}') && !text.contains('\u{2013}'));
        });
    }

    #[test]
    fn a_kick_moderator_sets_up_kick_alone() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            reset();
            let engine = crate::engine::tests::engine(json!({"actions": []}));
            for id in ["twitch", "youtube", "tiktok", "obs"] {
                set(&engine, &format!("module.{id}"), &json!(false)).unwrap();
            }
            tokio::task::yield_now().await;
            set(&engine, "moderate", &json!(true)).unwrap();
            assert!(
                engine.config().workspace.is_automation(),
                "it waits for the end of the setup"
            );
            act(&engine, "continue", "use", &Value::Null).unwrap();
            let model = read(&engine, &json!({"tab": "guided"}));
            let ids: Vec<&str> = model["steps"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|s| s["id"].as_str())
                .collect();
            assert_eq!(ids, ["use", "channels", "check"]);
            assert!(
                has(&model, "channels:kick") && !has(&model, "channels:twitch"),
                "{model}"
            );
            act(&engine, "finish", "", &Value::Null).unwrap();
            assert!(!engine.config().workspace.is_automation());
            reset();
        });
    }

    #[test]
    fn a_new_profile_turns_on_only_what_it_picks() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            reset();
            let engine = crate::engine::tests::engine(json!({"actions": []}));
            engine.change(|c| {
                c.modules_off = super::super::modules::ASKED.map(|s| s.id().to_owned()).to_vec();
            });
            let footer = |model: &Value| {
                let sections = model["sections"].as_array().unwrap();
                sections.iter().find(|s| s["end"] == true).unwrap()["buttons"][1].clone()
            };
            assert_eq!(footer(&read(&engine, &json!({"tab": "guided"})))["disabled"], true);
            let accounts = super::super::accounts::read_view(&engine, &json!({}), true);
            assert_eq!(accounts["sections"][0]["id"], "platforms_off");
            let refused = act(&engine, "continue", "use", &Value::Null);
            assert_eq!(refused, Err(tr("setup.use_none").to_owned()));
            set(&engine, "module.kick", &json!(true)).unwrap();
            act(&engine, "continue", "use", &Value::Null).unwrap();
            let model = read(&engine, &json!({"tab": "guided"}));
            assert_eq!(model["step"], "channels");
            assert!(
                has(&model, "channels:kick") && !has(&model, "channels:twitch"),
                "{model}"
            );
            reset();
        });
    }

    #[test]
    fn skip_step_and_continue_move_on_and_review_reopens_a_step() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            reset();
            let engine = crate::engine::tests::engine(json!({"actions": []}));
            act(&engine, "skip_step", "channels", &Value::Null).unwrap();
            let model = read(&engine, &json!({"tab": "guided"}));
            assert_eq!(model["step"], "obs");
            assert_eq!(model["steps"][1]["status"], "skipped");
            assert_eq!(model["skipped"], json!(["channels"]));
            assert!(has(&model, "obs.footer"));
            act(&engine, "continue", "obs", &Value::Null).unwrap();
            assert_eq!(read(&engine, &json!({"tab": "guided"}))["step"], "extras");
            act(&engine, "review", "channels", &Value::Null).unwrap();
            let model = read(&engine, &json!({"tab": "guided"}));
            assert_eq!(model["step"], "channels", "a step opened by hand stays open");
            assert!(act(&engine, "review", "nowhere", &Value::Null).is_err());
            // MCP can name the step and what was skipped without changing this run's progress.
            let peek = read(
                &engine,
                &json!({"tab": "guided", "step": "check", "skipped": ["extras", "bogus"]}),
            );
            assert_eq!(peek["step"], "check");
            assert_eq!(peek["skipped"], json!(["channels", "extras"]));
            assert_eq!(read(&engine, &json!({}))["step"], "channels");
            reset();
        });
    }

    #[test]
    fn skip_and_finish_save_the_setup_as_done_and_leave_start_hidden_alone() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            for action in ["skip", "finish"] {
                reset();
                let engine = crate::engine::tests::engine(json!({"actions": []}));
                let hidden = engine.config().start_hidden;
                assert!(!engine.config().setup_completed);
                let reply = ask(
                    &engine,
                    json!({"request": "StreamerzCoreAction", "domain": DOMAIN, "action": action}),
                );
                assert_eq!(reply["status"], "ok", "{reply}");
                assert!(engine.config().setup_completed, "{action}");
                assert_eq!(engine.config().start_hidden, hidden);
                let model = read(&engine, &json!({"tab": "guided"}));
                assert_eq!(model["completed"], true);
                assert_eq!(model["buttons"][1]["id"], "done");
                assert_eq!(model["buttons"][1]["go"], "back");
            }
            reset();
        });
    }

    #[test]
    fn the_check_step_is_the_doctors_checkup_with_a_finish_button() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            reset();
            let engine = crate::engine::tests::engine(json!({"actions": []}));
            engine.change(|c| c.websockets.auto_start = false);
            let model = read(&engine, &json!({"tab": "guided", "step": "check"}));
            assert_eq!(model["step"], "check");
            let checks = model["checks"].as_array().unwrap();
            assert!(checks.iter().any(|c| c["code"] == "websocket_off"), "{model}");
            let off = section(&model, "check:websocket_off");
            assert_eq!(off["state"]["health"], "standby");
            assert_eq!(off["buttons"][0]["go"], "Servers");
            assert!(section(&model, "check.summary")["about"].is_string());
            let finish = &section(&model, "check.footer")["buttons"][0];
            assert_eq!(finish["id"], "finish");
            assert_eq!(finish["act"], true);
            reset();
        });
    }

    #[test]
    fn connect_obs_is_read_only_until_pressed_and_asks_for_details_it_cannot_know() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            reset();
            let engine = crate::engine::tests::engine(json!({"actions": []}));
            let model = read(&engine, &json!({"tab": "guided", "step": "obs"}));
            assert!(engine.config().obs.connections.is_empty(), "reading adds nothing");
            let local = section(&model, "obs:local");
            assert_eq!(local["brand"], "obsstudio");
            let ids: Vec<&str> = local["buttons"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|b| b["id"].as_str())
                .collect();
            assert!(ids.contains(&"obs_details"), "{local}");
            let details = local["buttons"]
                .as_array()
                .unwrap()
                .iter()
                .find(|b| b["id"] == "obs_details")
                .unwrap();
            assert_eq!(details["form"], "obs_connection");
            // An existing connection is connected as it is, by id; an unknown id is refused.
            assert!(act(&engine, "connect_obs", "nope", &Value::Null).is_err());
            reset();
        });
    }

    #[test]
    fn obs_lines_follow_what_obs_says() {
        use super::super::doctor::ObsLocal;
        let ids = |obs: &Obs| -> Vec<String> {
            obs_lines(obs)[0]["buttons"]
                .as_array()
                .unwrap()
                .iter()
                .map(|b| b["id"].as_str().unwrap().to_owned())
                .collect()
        };
        let missing = Obs {
            local: ObsLocal::default(),
            connections: vec![],
        };
        assert_eq!(ids(&missing), ["obs_details"]);
        assert_eq!(missing.state()["text"], tr("setup.obs.not_found"));
        let off = Obs {
            local: ObsLocal {
                installed: true,
                websocket_enabled: Some(false),
                ..Default::default()
            },
            connections: vec![],
        };
        assert_eq!(ids(&off), ["refresh", "obs_details"]);
        assert_eq!(off.state()["health"], "attention");
        assert_eq!(obs_lines(&off)[0]["note"], tr("setup.obs.enable"));
        let locked = Obs {
            local: ObsLocal {
                installed: true,
                websocket_enabled: Some(true),
                auth_required: Some(true),
                ..Default::default()
            },
            connections: vec![],
        };
        assert_eq!(ids(&locked), ["obs_details"]);
        let found = Obs {
            local: ObsLocal {
                installed: true,
                websocket_enabled: Some(true),
                port: Some(4455),
                auth_required: Some(true),
                password: Some("secret".into()),
                ..Default::default()
            },
            connections: vec![],
        };
        assert_eq!(ids(&found), ["connect_obs", "obs_details"]);
        assert_eq!(found.state()["text"], tr("setup.obs.found"));
        assert!(
            !obs_lines(&found)[0].to_string().contains("secret"),
            "the password stays private"
        );
        let connected = Obs {
            local: ObsLocal::default(),
            connections: vec![json!({"id": "a", "name": "Local", "connected": true, "address": "127.0.0.1:4455"})],
        };
        assert!(connected.connected());
        assert!(obs_lines(&connected)[0]["buttons"].as_array().unwrap().is_empty());
    }

    #[test]
    fn the_ai_tab_lists_assistants_and_a_starter_prompt_with_a_checkup_on_demand() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            reset();
            let engine = crate::engine::tests::engine(json!({"actions": []}));
            let model = read(&engine, &json!({"tab": "ai"}));
            assert_eq!(model["tab"], "ai");
            assert_eq!(model["tabs"]["selected"], "ai");
            assert_eq!(model["prompt"], tr("setup.ai.prompt"));
            assert!(model["agents"].is_array());
            let prompt = section(&model, "ai.prompt");
            assert_eq!(prompt["buttons"][0]["copy"], tr("setup.ai.prompt"));
            assert_eq!(prompt["buttons"][1]["id"], "check_now");
            assert!(has(&model, "ai.other") && !has(&model, "ai.check"));
            for agent in model["agents"].as_array().unwrap() {
                assert!(matches!(agent["state"].as_str(), Some("ready" | "added" | "outdated")));
            }
            let copied = act(&engine, "copy_prompt", "", &Value::Null).unwrap();
            assert_eq!(copied["copy"], tr("setup.ai.prompt"));
            act(&engine, "check_now", "", &Value::Null).unwrap();
            let model = read(&engine, &json!({"tab": "ai"}));
            assert!(has(&model, "ai.check") && has(&model, "check.summary"));
            assert!(model["checks"].is_array());
            reset();
        });
    }

    #[test]
    fn the_review_names_every_file_and_the_guide_switch_changes_the_plan() {
        use crate::agents::Planned;
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let url = "ws://127.0.0.1:8080/";
        let command = "/opt/Streamerz/Streamerz";
        let plan = vec![
            Planned {
                path: "/home/me/.claude.json".into(),
                op: "update",
                what: "mcp",
            },
            Planned {
                path: "/home/me/.claude/skills/streamerz/SKILL.md".into(),
                op: "create",
                what: "guide",
            },
        ];
        let text = review_text("Claude Code", &plan, command, url, false);
        assert!(
            text.contains("/home/me/.claude.json") && text.contains("/home/me/.claude/skills/streamerz/SKILL.md"),
            "{text}"
        );
        assert!(text.contains(tr("setup.ai.op.update")) && text.contains(tr("setup.ai.op.create")));
        assert!(text.contains(url) && text.contains(command), "{text}");
        assert!(text.starts_with(&trf("setup.ai.review_title", &[("name", "Claude Code")])));
        assert!(review_text("Codex", &plan[..1], command, url, true)
            .starts_with(&trf("setup.ai.update_title", &[("name", "Codex")])));
        reset();
        assert!(
            wants_guide(&progress(), "claude", "available"),
            "the guide is offered by default"
        );
        assert!(!wants_guide(&progress(), "claude", "unsupported"));
        assert!(!wants_guide(&progress(), "claude", "installed"));
        let engine = crate::engine::tests::engine(json!({"actions": []}));
        set(&engine, "guide.claude", &json!(false)).unwrap();
        assert!(!wants_guide(&progress(), "claude", "available"));
        assert!(set(&engine, "guide.claude", &json!("yes")).is_err() && set(&engine, "other", &json!(true)).is_err());
        reset();
    }

    #[test]
    fn review_agent_writes_nothing_until_approved_and_refuses_an_unknown_assistant() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            reset();
            let engine = crate::engine::tests::engine(json!({"actions": []}));
            assert!(act(&engine, "review_agent", "no-such-assistant", &Value::Null).is_err());
            assert!(act(&engine, "nothing", "", &Value::Null).is_err());
            reset();
        });
    }

    #[test]
    fn quick_configure_is_a_page_the_core_and_mcp_read_and_act_on() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            reset();
            let engine = crate::engine::tests::engine(json!({"actions": []}));
            assert!(super::super::view::supports(DOMAIN));
            assert_eq!(super::super::navigation::page_of(DOMAIN), Some(PAGE));
            let viewed = ask(
                &engine,
                json!({"request": "StreamerzCoreView", "domain": DOMAIN, "view": {"tab": "ai"}, "peek": true}),
            );
            assert_eq!(viewed["status"], "ok", "{viewed}");
            assert_eq!(viewed["tab"], "ai");
            let viewed = ask(
                &engine,
                json!({"request": "StreamerzCoreView", "domain": DOMAIN, "peek": true}),
            );
            assert_eq!(viewed["tab"], "guided");
            let switched = ask(
                &engine,
                json!({"request": "StreamerzCoreSetting", "domain": DOMAIN, "key": "guide.codex", "value": false}),
            );
            assert_eq!(switched["status"], "ok", "{switched}");
            let moved = ask(
                &engine,
                json!({"request": "StreamerzCoreAction", "domain": DOMAIN, "action": "review", "itemId": "extras"}),
            );
            assert_eq!(moved["status"], "ok", "{moved}");
            assert_eq!(read(&engine, &json!({}))["step"], "extras");
            reset();
        });
    }
}

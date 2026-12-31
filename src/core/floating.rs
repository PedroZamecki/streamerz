//! The floating view is another consumer of the bounded Chat feed. It owns no accounts.
//! The only long-lived state when hidden is the user's saved choices.
pub mod options;
pub mod page;
mod trial;
mod web;
mod windows;
use crate::{
    engine::{
        events::{self, EventQueue},
        Engine,
    },
    i18n::{tr, trf},
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{process::Stdio, rc::Rc, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    sync::{mpsc, oneshot, watch},
    time::timeout,
};
use windows::{apply, entries, selected, CHAT};
pub use windows::{bind, choices, control, request, windows};

/// Where a window is while the form of one is open.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Beside {
    #[default]
    No,
    /// The form is about it: a preview beside the form.
    Form,
    /// The form is about another one: out of the way, on the other side.
    Other,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct Settings {
    pub id: String,
    #[serde(skip)]
    beside: Beside,
    name: String,
    content: String,
    url: String,
    overlay: String,
    css: String,
    script: String,
    zoom: u32,
    muted: bool,
    transparent: bool,
    only_messages: bool,
    channel_chat: bool,
    reload_seconds: u32,
    kinds: String,
    words: String,
    roles: String,
    users: String,
    template: String,
    font: String,
    foreground: String,
    background: String,
    spacing: u32,
    fade: bool,
    rules: std::collections::BTreeMap<String, Rule>,
    pub enabled: bool,
    pub locked: bool,
    screen: String,
    x: u32,
    y: u32,
    width: u32,
    height: u32,
    opacity: u32,
    text_size: u32,
    seconds: u32,
    look: String,
    /// What was changed of the look: `streamerz_common::design`.
    design: Value,
    timestamps: bool,
    badges: bool,
    avatars: bool,
    /// The cards of the links in a message.
    links: bool,
    events: bool,
    newest_first: bool,
    twitch: bool,
    youtube: bool,
    kick: bool,
    tiktok: bool,
    hide_commands: bool,
    hide_bots: bool,
    hidden: String,
    exclude_capture: bool,
    pub key_code: i64,
    pub modifier_mask: i64,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
struct Rule {
    template: String,
    seconds: Option<u32>,
    color: String,
    look: Option<String>,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            url: String::new(),
            overlay: String::new(),
            css: String::new(),
            script: String::new(),
            zoom: 100,
            muted: true,
            transparent: true,
            only_messages: true,
            channel_chat: false,
            reload_seconds: 0,
            id: CHAT.into(),
            beside: Beside::No,
            name: String::new(),
            content: "chat".into(),
            kinds: String::new(),
            words: String::new(),
            roles: String::new(),
            users: String::new(),
            template: String::new(),
            font: String::new(),
            foreground: String::new(),
            background: String::new(),
            spacing: 0,
            fade: true,
            rules: Default::default(),
            enabled: false,
            locked: false,
            screen: String::new(),
            x: 32,
            y: 32,
            width: 400,
            height: 480,
            opacity: 78,
            text_size: 16,
            seconds: 30,
            look: "default".into(),
            design: json!({}),
            timestamps: false,
            badges: true,
            avatars: false,
            links: true,
            events: true,
            newest_first: false,
            twitch: true,
            youtube: true,
            kick: true,
            tiktok: true,
            hide_commands: false,
            hide_bots: false,
            hidden: String::new(),
            exclude_capture: false,
            // Ctrl+Shift+F9. Taken only while the chat is on.
            key_code: 120,
            modifier_mask: crate::hotkeys::CTRL | crate::hotkeys::SHIFT,
        }
    }
}
fn problem(key: &str, message: &str) -> String {
    let label = page::called(key);
    format!("{}: {message}", if label.is_empty() { key } else { label })
}
fn range(min: u32, max: u32) -> String {
    trf("windows.range", &[("min", &min.to_string()), ("max", &max.to_string())])
}

impl Settings {
    fn patch(&self, patch: &Value) -> Result<Self, String> {
        let fields = patch.as_object().ok_or(tr("windows.object"))?;
        let mut merged = json!(self);
        for (k, v) in fields {
            if merged.get(k).is_none() {
                return Err(trf("windows.unknown", &[("key", k)]));
            }
            merged[k] = v.clone();
        }
        let mut next: Self = serde_json::from_value(merged).map_err(|err| {
            // Deserialize individual changes only on failure to identify the bad field.
            for (key, v) in fields {
                if let Err(reason) = serde_json::from_value::<Self>(json!({(key):v})) {
                    return problem(key, &trf("windows.format", &[("reason", &reason.to_string())]));
                }
            }
            trf("windows.format", &[("reason", &err.to_string())])
        })?;
        next.name = next.name.trim().to_owned();
        if !cfg!(windows) && next.exclude_capture && fields.contains_key("excludeCapture") {
            return Err(tr("floating.linux").into());
        }
        next.validate(self)?;
        Ok(next)
    }
    /// What decides which lines come and with which pictures: once it changes, the ones on the screen come again.
    fn feed(&self) -> impl PartialEq + '_ {
        (
            [self.twitch, self.youtube, self.kick, self.tiktok, self.events],
            [
                self.hide_commands,
                self.hide_bots,
                self.badges,
                self.avatars,
                self.links,
            ],
            self.hidden.as_str(),
            (
                &self.content,
                &self.kinds,
                &self.users,
                &self.words,
                &self.roles,
                &self.template,
                &self.rules,
            ),
        )
    }
    fn accepts(&self, line: &Value) -> bool {
        self.refuses(line).is_none()
    }
    /// The setting that keeps a line out, if one does.
    fn refuses(&self, line: &Value) -> Option<&'static str> {
        let (platform, shown) = match line["platform"].as_str() {
            Some("twitch") => ("twitch", self.twitch),
            Some("youtube") => ("youtube", self.youtube),
            Some("kick") => ("kick", self.kick),
            Some("tiktok") => ("tiktok", self.tiktok),
            _ => ("platform", false),
        };
        let name = line["user"].as_str().unwrap_or_default().trim_start_matches('@');
        let is = |s: &str| name.eq_ignore_ascii_case(s.trim().trim_start_matches('@'));
        let command = || {
            line["text"]
                .as_str()
                .is_some_and(|s| s.trim_start().starts_with(['!', '/']))
        };
        let robot = || {
            line["isBot"] == true
                || [
                    "nightbot",
                    "streamelements",
                    "streamlabs",
                    "moobot",
                    "fossabot",
                    "botrix",
                    "sery_bot",
                ]
                .into_iter()
                .any(is)
        };
        if !shown {
            Some(platform)
        } else if let Some(filter) = self.filtered(line) {
            Some(filter)
        } else if line["deleted"] == true {
            Some("deleted")
        } else if !self.events && (line["event"].is_string() || line["kind"].is_string()) {
            Some("events")
        } else if self.hide_commands && command() {
            Some("hideCommands")
        } else if self.hide_bots && robot() {
            Some("hideBots")
        } else if self.hidden.split(',').filter(|s| !s.trim().is_empty()).any(is) {
            Some("hidden")
        } else {
            None
        }
    }
}

enum Ask {
    /// A picture of it (`shot`), or the fonts it can write with (`fonts`).
    Tell(&'static str, oneshot::Sender<Value>),
    /// Opens the tools that change how it looks.
    Look,
    /// Shows lines nobody wrote.
    Try(Vec<Value>),
}
pub struct Live {
    listener: u64,
    _task: crate::emote_events::Abort,
    settings: watch::Sender<Settings>,
    ask: mpsc::Sender<Ask>,
    info: Value,
    /// What to install for sound and video in pages, where they have none.
    no_media: Option<&'static str>,
}
pub fn settings(e: &Engine) -> Settings {
    e.config()
        .window
        .floating_windows
        .iter()
        .find(|s| s.id == CHAT)
        .cloned()
        .unwrap_or_default()
}
pub fn update(e: &Rc<Engine>, patch: &Value) -> Result<Value, String> {
    apply(e, &settings(e), patch, true)
}
pub fn action(e: &Rc<Engine>, code: u64, value: &str) -> Result<(), String> {
    let patch = match code {
        99882 | 99883 => json!({"enabled":code==99882}),
        99884 => json!({"locked":match value{
            "lock"|""=>true,"unlock"=>false,"toggle"=>!settings(e).locked,_=>return Err(tr("windows.lock_choice").into())
        }}),
        99885 => json!({"look":value}),
        _ => return Err(tr("windows.operation").into()),
    };
    // A change made by an action must never run that action again.
    apply(e, &settings(e), &patch, false).map(|_| ())
}
pub fn toggle(e: &Rc<Engine>, lock: bool) {
    let s = settings(e);
    let patch = if lock {
        json!({"locked":!s.locked})
    } else {
        json!({"enabled":!s.enabled})
    };
    if let Err(err) = update(e, &patch) {
        crate::warn(err)
    }
}
const ERROR: &str = "chat.floating";

/// Why there is no window although it is on.
#[derive(Clone, Copy, PartialEq)]
enum Trouble {
    /// It is started again by itself.
    Closed,
    /// Windows doesn't keep it out of captures.
    Denied,
    /// Nothing here can put it above the others.
    Display,
    Engine,
    /// It is tried again by itself.
    Page,
    Heavy,
    Overlay,
}
impl Trouble {
    fn tell(self, key: &str, name: &str) {
        let (about, then) = match self {
            Self::Closed => (tr("floating.retry"), tr("floating.retry_do")),
            Self::Denied => (tr("floating.denied"), tr("floating.denied_do")),
            Self::Engine => (tr("floating.no_engine"), tr("floating.install")),
            Self::Page => (tr("floating.page_failed"), tr("floating.reload_help")),
            Self::Heavy => (tr("floating.page_heavy"), tr("floating.page_heavy_do")),
            Self::Overlay => (tr("floating.no_overlay"), tr("floating.overlay_help")),
            Self::Display => (tr("floating.display"), tr("floating.display_do")),
        };
        let error = crate::error::StreamerzError::new("floating_chat", name, about, then);
        crate::error::record_active(key, error);
    }
}
pub fn sync(e: &Rc<Engine>) {
    // Only the running application owns a desktop. Scenarios exercise settings and actions in memory.
    if !e.floating_allowed.get() {
        return;
    }
    let config = e.config();
    let windows = &config.window.floating_windows;
    let mut live = e.floating.borrow_mut();
    live.retain(|id, running| {
        if windows
            .iter()
            .any(|s| s.enabled && s.id == *id && s.content == running.settings.borrow().content)
        {
            return true;
        }
        e.unlisten(running.listener);
        crate::error::clear_active(&error_key(id));
        false
    });
    for s in windows.iter().filter(|s| s.enabled) {
        if let Some(running) = live.get(&s.id) {
            running.settings.send_if_modified(|had| {
                if had.beside != Beside::No {
                    return false;
                }
                if had == s {
                    return false;
                }
                had.clone_from(s);
                true
            });
        } else {
            live.insert(s.id.clone(), start(e, s.clone()));
        }
    }
    drop(live);
    drop(config);
    e.hotkeys_sync();
}

/// The private renderer owns the preview. Never write a temporary position, URL,
/// script, sound change or an incomplete form to the saved window. While the form is open the other
/// windows being arranged leave it alone too; a locked one is in use over a game and stays.
pub fn preview(e: &Engine, req: &Value) {
    let Some(id) = req["window"].as_str() else { return };
    let open = req["appearance"].as_object();
    for (other, w) in e.floating.borrow().iter() {
        let Ok(saved) = selected(e, other) else { continue };
        let next = match open {
            _ if other != id && w.settings.borrow().beside == Beside::Form => continue,
            Some(patch) if other == id => Settings {
                beside: Beside::Form,
                ..previewed(saved, patch)
            },
            Some(_) if other != id && !saved.locked => Settings {
                beside: Beside::Other,
                ..saved
            },
            _ => saved,
        };
        w.settings.send_if_modified(|had| {
            if *had == next {
                return false;
            }
            *had = next;
            true
        });
    }
}

/// What the form says about its look, on top of what is saved.
fn previewed(saved: Settings, patch: &serde_json::Map<String, Value>) -> Settings {
    let mut values = json!({});
    for key in [
        "zoom",
        "opacity",
        "transparent",
        "onlyMessages",
        "textSize",
        "spacing",
        "foreground",
        "background",
        "template",
        "font",
        "look",
        "design",
        "width",
        "height",
        "timestamps",
        "avatars",
        "badges",
        "newestFirst",
    ] {
        if let Some(v) = patch.get(key) {
            values[key] = v.clone();
        }
    }
    saved.patch(&values).unwrap_or(saved)
}

pub fn end_previews(e: &Engine) {
    for (id, w) in e.floating.borrow().iter() {
        if w.settings.borrow().beside != Beside::No {
            if let Ok(s) = selected(e, id) {
                w.settings.send_replace(s);
            }
        }
    }
}

fn error_key(id: &str) -> String {
    if id == CHAT {
        ERROR.into()
    } else {
        format!("{ERROR}.{id}")
    }
}

fn start(e: &Rc<Engine>, options: Settings) -> Live {
    let listener = crate::servers::next_websocket_id();
    let id = options.id.clone();
    let key = error_key(&id);
    let (settings, mut changes) = watch::channel(options);
    let (ask, mut asks) = mpsc::channel(8);
    let engine = e.clone();
    let task = tokio::task::spawn_local(async move {
        let mut retries = 0;
        let mut recent = Recent::default();
        let mut care = Care::default();
        // From here on it hears everything, whether its window is there or not.
        let mut queue = listen(&engine, listener, &changes.borrow());
        if changes.borrow().content == "chat" {
            for (age, line) in engine.chat_since(u64::from(changes.borrow().seconds) * 1000) {
                recent.add(crate::fmt::now_ms().saturating_sub(age), line);
            }
        }
        loop {
            let start = std::time::Instant::now();
            let result = session(&engine, &mut changes, &mut asks, &queue, &mut recent, &mut care).await;
            if let Some(live) = engine.floating.borrow_mut().get_mut(&id) {
                live.info = if result.is_ok() {
                    json!({"stopped":true})
                } else {
                    Value::Null
                };
                crate::host::changed();
            }
            if changes.has_changed().is_err() {
                // It was turned off, from here or by its own X. This task is about to end: nothing went wrong.
                return;
            }
            let reason = match result {
                Err(reason) => reason,
                Ok(trouble) => {
                    trouble.tell(&key, changes.borrow().title());
                    engine.unlisten(listener);
                    // Starting the same window again cannot fix a missing protocol or denied policy.
                    while changes.changed().await.is_ok() {
                        if trouble != Trouble::Denied || !changes.borrow().exclude_capture {
                            break;
                        }
                    }
                    queue = listen(&engine, listener, &changes.borrow());
                    continue;
                }
            };
            if start.elapsed() > Duration::from_secs(60) {
                retries = 0;
            }
            // Once, it is just opened again. Only when it keeps closing is there something to tell.
            let ran = start.elapsed().as_secs();
            crate::warn(format!(
                "Floating chat stopped after {ran} s and is opened again: {reason}"
            ));
            if retries == 1 {
                Trouble::Closed.tell(&key, changes.borrow().title());
            }
            let wait = crate::http::reconnect_delay(&mut retries, 60);
            away(&engine, listener, &mut changes, &mut queue, &mut recent, wait).await;
        }
    });
    Live {
        listener,
        _task: crate::emote_events::Abort(task),
        settings,
        ask,
        info: Value::Null,
        no_media: None,
    }
}

impl Live {
    /// It is this computer that has no sound, whichever window and however often it opens: the log has it once, and
    /// the row of each such window.
    #[cfg(target_os = "linux")]
    fn tell_media(&self, s: &Settings) {
        static TOLD: std::sync::Once = std::sync::Once::new();
        if let Some(package) = self.no_media.filter(|_| web::plays(s)) {
            TOLD.call_once(|| crate::warn(trf("windows.no_media", &[("package", package)])));
        }
    }
}

impl Settings {
    /// For the log: what opened and where, never what it is called or shows.
    fn opened(&self, said: &Value) -> String {
        let how = if self.locked { "locked" } else { "unlocked" };
        let screens = said["screens"].as_array().map_or(0, Vec::len);
        let hidden = if self.exclude_capture { ", out of captures" } else { "" };
        format!(
            "Floating chat open ({}): {}, {how}, {}x{} at {},{}, look {}, text {}{hidden}, screens: {screens}",
            said["backend"].as_str().unwrap_or_default(),
            self.content,
            self.width,
            self.height,
            self.x,
            self.y,
            self.look,
            self.text_size,
        )
    }
}

fn listen(e: &Engine, listener: u64, s: &Settings) -> Rc<EventQueue> {
    let queue = Rc::new(EventQueue::default());
    let wanted = match s.content.as_str() {
        "events" => json!({"Chat":["Alert","Removed"]}),
        "text" => {
            json!({"Misc":["GlobalVariableCreated","GlobalVariableUpdated","GlobalVariableDeleted"]})
        }
        "chat" => json!({"Chat":["Line","Alert","Removed"]}),
        _ => return queue,
    };
    let mut subs = events::Subs::new();
    events::update(&mut subs, &wanted, true);
    e.listen_external(listener, &subs, &queue);
    queue
}
/// The window is gone for `wait`, or until a setting changes. What is said meanwhile is kept for the next one.
async fn away(
    e: &Engine,
    listener: u64,
    changes: &mut watch::Receiver<Settings>,
    queue: &mut Rc<EventQueue>,
    recent: &mut Recent,
    wait: Duration,
) {
    let wait = tokio::time::sleep(wait);
    tokio::pin!(wait);
    loop {
        tokio::select! {
            biased;
            _=queue.overloaded()=>*queue=listen(e, listener, &changes.borrow()),
            _=&mut wait=>return,
            _=changes.changed()=>return,
            event=queue.front()=>{
                recent.hear(&event);
                queue.sent();
            }
        }
    }
}

/// What ended the window before, so that it doesn't again: every line still worth its seconds is sent once more to the
/// new one, and one that can't be drawn would end each of them.
#[derive(Default)]
struct Care {
    /// Pictures and letters that are left out, as the window calls them.
    avoid: Vec<String>,
    /// It ended without a word: from now on it says what it does ahead of doing it.
    careful: bool,
    /// The last thing it said it was doing, or that ended it.
    doing: Value,
    why: Option<String>,
}
impl Care {
    /// Whether it was about this.
    fn hear(&mut self, v: &mut Value) -> bool {
        if let Some(doing) = v.get_mut("doing") {
            self.doing = doing.take();
        } else if v["died"].is_object() {
            self.why = Some(v["died"]["why"].as_str().unwrap_or_default().to_owned());
            self.doing = v["died"]["doing"].take();
        } else if let Some(note) = v["note"].as_str() {
            crate::warn(format!("Floating chat: {}", crate::error::redact(note)));
        } else {
            return false;
        }
        true
    }
    /// The window ended. Why, in words for the log, and what is done about it.
    fn ended(&mut self, status: Option<std::process::ExitStatus>, recent: &mut Recent) -> String {
        let doing = std::mem::take(&mut self.doing);
        let silent = self.why.is_none();
        let mut said = match (self.why.take(), status) {
            (Some(why), _) => crate::error::redact(&why),
            (None, Some(status)) => format!("it ended without a word ({})", ending(status)),
            (None, None) => "it closed its pipe and didn't end".into(),
        };
        let step = doing["step"].as_str().filter(|step| !step.is_empty());
        if let Some(step) = step.filter(|_| self.avoid.len() < 64) {
            said += &format!(". It was drawing {step}, which is left out from now on");
            self.avoid.push(step.into());
        } else if doing["line"]["msgId"].as_str().is_some_and(|id| !id.is_empty()) {
            said += ". It was drawing a message, which isn't shown again";
            recent.remove(&doing["line"]);
        } else if doing["line"].is_object() || silent && self.careful {
            said += ". The messages it had aren't shown again";
            recent.0.clear();
        }
        self.careful |= silent;
        said
    }
}
/// How a program ended. Windows only has numbers for it.
fn ending(status: std::process::ExitStatus) -> String {
    #[cfg(windows)]
    if let Some(code) = status
        .code()
        .map(|code| code as u32)
        .filter(|code| *code >= 0x8000_0000)
    {
        let known = match code {
            0xC000_0005 => ", it touched memory that isn't its own",
            0xC000_0017 => ", no memory left",
            0xC000_001D => ", this processor doesn't have what it needs",
            0xC000_00FD => ", its stack was full",
            0xC000_0135 | 0xC000_0142 => ", a part of Windows it needs didn't load",
            0xC000_0374 => ", its memory was damaged",
            0xC000_0409 => ", it gave up",
            _ => "",
        };
        return format!("code 0x{code:08X}{known}");
    }
    status.to_string()
}

/// The last lines, hidden ones too: a window that starts again, or now shows more, gets those still worth their
/// seconds. Kept only while it is on, as the chat itself may keep no history.
#[derive(Default)]
struct Recent(std::collections::VecDeque<(u64, Value)>);
impl Recent {
    const MOST: usize = 40;
    fn add(&mut self, at: u64, line: Value) {
        if self.0.len() == Self::MOST {
            self.0.pop_front();
        }
        self.0.push_back((at, line));
    }
    /// Keeps a line, or forgets what was removed. Says whether it was a removal, and of what or which line.
    fn hear(&mut self, event: &str) -> Option<(bool, Value)> {
        let mut event: Value = serde_json::from_str(event).ok()?;
        let line = event["data"].take();
        let removed = event["event"]["type"] == "Removed";
        if removed {
            self.remove(&line);
        } else {
            self.add(crate::fmt::now_ms(), line.clone());
        }
        Some((removed, line))
    }
    /// A message, all of a person's or all of a platform's, as the removal says.
    fn remove(&mut self, gone: &Value) {
        self.0.retain(|(_, line)| !is_gone(line, gone));
    }
}
pub(super) fn is_gone(line: &Value, gone: &Value) -> bool {
    let ids = ["msgId", "userId"].map(|key| (key, gone[key].as_str().unwrap_or_default()));
    let all = ids.iter().all(|(_, id)| id.is_empty());
    line["platform"] == gone["platform"] && (all || ids.iter().any(|(key, id)| !id.is_empty() && line[*key] == *id))
}

type Failure = Box<dyn std::error::Error>;
async fn write(pipe: &mut tokio::process::ChildStdin, msg: Value) -> Result<(), Failure> {
    let mut bytes = serde_json::to_vec(&msg)?;
    bytes.push(b'\n');
    timeout(Duration::from_secs(4), pipe.write_all(&bytes)).await??;
    Ok(())
}
/// A picture arrived. Told with `notify_one`, which waits for a window that is busy writing a line.
pub static IMAGES: tokio::sync::Notify = tokio::sync::Notify::const_new();
/// What a link leads to was found, or won't be. Told like [`IMAGES`].
pub static LINKS: tokio::sync::Notify = tokio::sync::Notify::const_new();
/// The desktop has other colours. Told like [`IMAGES`].
pub static LOOK: tokio::sync::Notify = tokio::sync::Notify::const_new();

/// Whether the bot account said it.
pub(super) fn bot(e: &Engine, line: &Value) -> bool {
    let c = e.config();
    let name = line["user"].as_str().unwrap_or_default().trim_start_matches('@');
    let is = |s: &str| !s.is_empty() && name.eq_ignore_ascii_case(s.trim_start_matches('@'));
    match line["platform"].as_str() {
        Some("twitch") => c
            .twitch
            .bot
            .as_ref()
            .is_some_and(|b| is(&b.login) || is(&b.display_name)),
        Some("youtube") => c.youtube.bot.as_ref().is_some_and(|b| is(&b.name)),
        Some("kick") => c.kick.bot.as_ref().is_some_and(|b| is(&b.username)),
        _ => false,
    }
}

/// What stands for the picture of a shared chat's channel in a line's `files`: its address may be known
/// only after the line was sent.
const CHANNEL: &str = "channel:";
/// Has the channel a shared chat's line comes from looked up, for its picture.
fn shared_from(e: &Rc<Engine>, line: &mut Value) {
    if crate::memory_saver() || !line["sourceChannel"].is_object() {
        return;
    }
    let platform = line["platform"].as_str().unwrap_or_default().to_owned();
    let Ok(source) = serde_json::from_value(line["sourceChannel"].clone()) else {
        return;
    };
    super::accounts::source_card(e, &platform, &source, true);
    let who = super::accounts::source_who(&platform, &source);
    line["sourceChannel"]["avatar"] = format!("{CHANNEL}{platform}:{who}").into();
}
/// The address behind a picture of a line, once it is known.
fn address(url: &str) -> Option<std::borrow::Cow<'_, str>> {
    match url.strip_prefix(CHANNEL) {
        Some(channel) => {
            let (platform, who) = channel.split_once(':')?;
            super::accounts::channel_picture_url(platform, who).map(Into::into)
        }
        None => Some(url.into()),
    }
}

// File names never come from the message. Only the shared picture cache resolves URLs.
fn pictures(line: &mut Value, opts: &Settings, missing: &mut std::collections::HashSet<String>) {
    if crate::memory_saver() {
        return;
    }
    let mut files = serde_json::Map::new();
    let mut add = |url: &Value| {
        let Some(url) = url.as_str().filter(|u| !u.is_empty() && u.len() <= 4096) else {
            return;
        };
        if files.len() >= 32 || files.contains_key(url) {
            return;
        }
        // Nothing yet: the window keeps its place. False: it won't come, and its name is written instead.
        let at = address(url);
        let file = match at.as_deref().and_then(super::images::lookup) {
            Some(path) => json!(path),
            None if at.as_deref().is_some_and(super::images::gone) => false.into(),
            None => {
                if missing.len() < 128 {
                    missing.insert(url.into());
                }
                Value::Null
            }
        };
        files.insert(url.into(), file);
    };
    if opts.avatars {
        add(&line["avatar"])
    }
    add(&line["sourceChannel"]["avatar"]);
    if opts.badges {
        for badge in line["badges"].as_array().into_iter().flatten() {
            add(&badge["url"])
        }
    }
    for part in line["parts"].as_array().into_iter().flatten() {
        add(&part["u"]);
        for over in part["over"].as_array().into_iter().flatten() {
            add(&over["u"])
        }
    }
    for picture in ["picture", "gif", "costIcon"] {
        add(&line[picture])
    }
    for link in line["links"].as_array().into_iter().flatten() {
        add(&link["thumb"])
    }
    if !files.is_empty() {
        line["files"] = Value::Object(files)
    }
}
/// How the app itself looks, and who "me" is: a line that says that name stands out, like on the Chat page.
fn style(e: &Engine) -> Value {
    let config = e.config();
    json!({
        "appearance": crate::host::appearance(&config),
        "still": config.window.chat_still_emotes || crate::memory_saver(),
        "me": super::chat::my_names(&config),
    })
}
/// `turn`: the last change made in the window that these settings have.
fn config(s: &Settings, style: &Value, page: &Value, turn: u64) -> Value {
    let mut all = style.clone();
    all["settings"] = json!(s);
    all["turn"] = turn.into();
    match s.beside {
        Beside::No => {}
        Beside::Form => all["editing"] = true.into(),
        Beside::Other => all["editing"] = "aside".into(),
    }
    if let Some(settings) = all["settings"].as_object_mut() {
        for key in ["css", "script", "url", "overlay"] {
            settings.remove(key);
        }
    }
    all["title"] = s.title().into();
    all["lockLabel"] = tr("floating.lock").into();
    if s.web() {
        all["page"] = page.clone();
        all["hint"] = tr("windows.hint_page").into();
    }
    // Shown while it is unlocked and nobody wrote yet: how it will look, and what to do.
    if !s.locked && !s.web() {
        all["words"] = options::words();
        all["samples"] = samples(s);
    }
    all
}
/// A line of each kind, so there is one of every part to press.
fn samples(s: &Settings) -> Value {
    if s.content == "text" {
        return json!([{"text": tr("floating.hint_look"), "plain": true}, {"text": tr("floating.hint_lock"), "plain": true}]);
    }
    let time = crate::fmt::shown_clock(crate::fmt::now_ms() as i64 / 1000);
    let said = |platform: &str, color: &str, badge: &str, text: &str| {
        json!({"platform": platform, "user": "Streamerz", "color": color, "time": time, "text": text,
            "badges": [{"art": badge}]})
    };
    let mut all = vec![
        said("twitch", "#a970ff", "kick-moderator", tr("floating.hint_look")),
        said("youtube", "#ff5c5c", "youtube-member", tr("floating.hint_move")),
        json!({"platform": "tiktok", "user": "Streamerz", "color": "#25f4ee", "time": time, "event": tr("floating.hint_event"),
            "icon": "heart", "accent": "#25f4ee", "badges": [{"art": "tiktok-friend"}]}),
        said("kick", "#53fc18", "kick-vip", tr("floating.hint_lock")),
    ];
    all[3]["reply"] = json!({"user": "Streamerz", "text": tr("floating.hint_move")});
    if s.content == "events" {
        all.truncate(3);
        all[1] = json!({"platform": "twitch", "user": "Streamerz", "color": "#a970ff", "time": time,
            "event": tr("windows.hint_alerts"), "icon": "bell", "accent": "#a970ff"});
    }
    all.into()
}
/// A link that is still looked up in a line the window shows.
struct Found {
    platform: Value,
    msg: Value,
    text: String,
    seq: u64,
}
impl Found {
    /// The line's cards, and whether something of them is still to come.
    fn cards(&self, e: &Rc<Engine>) -> (Vec<Value>, bool) {
        let cards = super::links::cards(e, &self.text, self.seq, true);
        let wait = cards.iter().any(|card| card["state"] == "pending");
        (cards, wait)
    }
}
/// Gives a line the cards of its links, and keeps those that will be known later.
fn links(e: &Rc<Engine>, s: &Settings, line: &mut Value, later: &mut Vec<Found>) {
    let Some(text) = line["text"].as_str().filter(|text| s.links && text.contains("://")) else {
        return;
    };
    let found = Found {
        platform: line["platform"].clone(),
        msg: line["msgId"].clone(),
        text: text.to_owned(),
        seq: e.chat_last_seq(),
    };
    let (cards, wait) = found.cards(e);
    if cards.is_empty() {
        return;
    }
    line["links"] = cards.into();
    if wait && found.msg.is_string() {
        if later.len() >= 32 {
            later.remove(0);
        }
        later.push(found);
    }
}
/// A line as the window gets it, or nothing when it is hidden there.
fn ready(
    e: &Rc<Engine>,
    s: &Settings,
    mut line: Value,
    missing: &mut std::collections::HashSet<String>,
    later: &mut Vec<Found>,
) -> Option<Value> {
    let always = line["trial"] == "always";
    if s.content == "text" || !always && (!s.accepts(&line) || (s.hide_bots && bot(e, &line))) {
        return None;
    }
    links(e, s, &mut line, later);
    s.format(&mut line);
    shared_from(e, &mut line);
    pictures(&mut line, s, missing);
    if let Some(line) = line.as_object_mut() {
        line.remove("args");
    }
    Some(line)
}
async fn session(
    e: &Rc<Engine>,
    changes: &mut watch::Receiver<Settings>,
    asks: &mut mpsc::Receiver<Ask>,
    queue: &EventQueue,
    recent: &mut Recent,
    care: &mut Care,
) -> Result<Trouble, Failure> {
    let opts = changes.borrow_and_update().clone();
    let page = match web::page(e, &opts) {
        Ok(page) => page,
        Err(trouble) => return Ok(trouble),
    };
    let mut command = tokio::process::Command::new(std::env::current_exe()?);
    #[cfg(windows)]
    command.creation_flags(0x08000000);
    #[cfg(target_os = "linux")]
    if opts.web() {
        web::alone(&mut command);
    }
    command
        .arg("--floating-chat")
        .kill_on_drop(true)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped());
    // Elsewhere what it and its libraries write there is in the log already (crash.rs).
    #[cfg(windows)]
    command.stderr(Stdio::piped());
    let mut child = command.spawn()?;
    #[cfg(windows)]
    if let Some(words) = child.stderr.take() {
        tokio::task::spawn_local(async move {
            let mut lines = BufReader::new(words).split(b'\n');
            for _ in 0..50 {
                let Ok(Some(line)) = lines.next_segment().await else {
                    break;
                };
                let line = String::from_utf8_lossy(&line);
                if !line.trim().is_empty() {
                    crate::warn(format!("Floating chat: {}", line.trim()));
                }
            }
        });
    }
    let pipe = child.stdin.take().unwrap();
    let mut output = BufReader::new(child.stdout.take().unwrap()).lines();
    (care.doing, care.why) = (Value::Null, None);
    let talked = talk(e, changes, asks, queue, recent, care, (opts, page), pipe, &mut output).await;
    if !talked
        .as_ref()
        .is_err_and(|error| error.is::<Closed>() || error.is::<std::io::Error>())
    {
        return talked;
    }
    // It is gone, or was while something was written to it: its last words are still in the pipe.
    let status = timeout(Duration::from_secs(2), async {
        while let Ok(Some(line)) = output.next_line().await {
            care.hear(&mut serde_json::from_str(&line).unwrap_or_default());
        }
        child.wait().await.ok()
    });
    let status = status.await.ok().flatten();
    Err(care.ended(status, recent).into())
}
/// The window closed its pipe.
#[derive(Debug)]
struct Closed;
impl std::fmt::Display for Closed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("the window closed")
    }
}
impl std::error::Error for Closed {}

#[allow(clippy::too_many_arguments)]
async fn talk(
    e: &Rc<Engine>,
    changes: &mut watch::Receiver<Settings>,
    asks: &mut mpsc::Receiver<Ask>,
    queue: &EventQueue,
    recent: &mut Recent,
    care: &mut Care,
    (mut opts, mut page): (Settings, Value),
    mut pipe: tokio::process::ChildStdin,
    output: &mut tokio::io::Lines<BufReader<tokio::process::ChildStdout>>,
) -> Result<Trouble, Failure> {
    let mut look = style(e);
    let mut turn = 0;
    let mut first = config(&opts, &look, &page, turn);
    (first["avoid"], first["careful"]) = (json!(care.avoid), care.careful.into());
    write(&mut pipe, first).await?;
    let mut opened = false;
    let mut later = Vec::<Found>::new();
    let mut missing = std::collections::HashSet::<String>::new();
    let mut other = e.subscribe_config();
    // What was said before it started, or while it was gone, is still worth its seconds.
    let mut again = true;
    let mut pending: Option<(&'static str, oneshot::Sender<Value>)> = None;
    // Which made-up line is next, and when, while they keep coming.
    let mut round = 0;
    let mut flow: Option<tokio::time::Instant> = None;
    let mut deadline = Some(tokio::time::Instant::now() + Duration::from_secs(8));
    loop {
        if std::mem::take(&mut again) {
            write(&mut pipe, json!({"clear":true})).await?;
            if opts.content == "text" {
                write(&mut pipe, opts.text(e)).await?;
            }
            let now = crate::fmt::now_ms();
            for (at, line) in &recent.0 {
                let age = now.saturating_sub(*at);
                if age >= u64::from(opts.duration(line)) * 1000 {
                    continue;
                }
                if let Some(line) = ready(e, &opts, line.clone(), &mut missing, &mut later) {
                    write(&mut pipe, json!({"line":line,"age":age})).await?;
                }
            }
        }
        tokio::select! {
            _=async {if let Some(end)=deadline{tokio::time::sleep_until(end).await}},if deadline.is_some()=>return Err("Floating chat did not answer".into()),
            _=queue.overloaded()=>return Err("Floating chat fell behind".into()),
            line=output.next_line()=>{
                let line=line?.ok_or(Closed)?;
                let mut v:Value=serde_json::from_str(&line)?;
                if care.hear(&mut v){continue}
                #[cfg(target_os="linux")]
                if v["media"]==false{
                    if let Some(w)=e.floating.borrow_mut().get_mut(&opts.id){
                        w.no_media=Some(web::player());
                        w.tell_media(&opts);
                    }
                    crate::host::changed();
                    continue
                }
                if let Some(why) = v["unavailable"].as_str() {
                    return Ok(match why {"capture"=>Trouble::Denied,"engine"=>Trouble::Engine,_=>Trouble::Display});
                }
                // The window tries a page again by itself. One that eats the memory would only do it again.
                match v["page"].as_str() {
                    Some(how @ ("ready"|"failed"))=>{
                        if how=="ready" {
                            crate::error::clear_active(&error_key(&opts.id));
                        } else {
                            Trouble::Page.tell(&error_key(&opts.id),opts.title());
                        }
                        if let Some(live)=e.floating.borrow_mut().get_mut(&opts.id){
                            if live.info.is_object() {live.info["page"]=how.into()}
                        }
                        crate::host::changed();
                        continue
                    }
                    Some(_)=>return Ok(Trouble::Heavy),
                    None=>()
                }
                if v["backend"].is_string(){
                    if pending.is_none(){deadline=None}
                    if !std::mem::replace(&mut opened,true){crate::log(crate::Level::Info,opts.opened(&v))}
                    if let Some(live)=e.floating.borrow_mut().get_mut(&opts.id){live.info=v}
                    crate::error::clear_active(&error_key(&opts.id));
                    crate::host::changed();
                }else if v["look"].is_object(){
                    // Changed in the window. Settings that come back for it say which change they are of.
                    turn=v["turn"].as_u64().unwrap_or_default();
                    let mut patch=v["look"].take();
                    if let Some(patch)=patch.as_object_mut(){patch.retain(|key,_|options::LOOK_KEYS.contains(&key.as_str()));}
                    if let Err(why)=apply(e,&selected(e,&opts.id)?,&patch,true){
                        crate::warn(why);
                        write(&mut pipe,config(&opts,&look,&page,turn)).await?;
                    }
                }else if v["move"].is_object(){apply(e,&selected(e,&opts.id)?,&v["move"],true)?;}
                else if v["lock"]==true{apply(e,&selected(e,&opts.id)?,&json!({"locked":true}),true)?;}
                else if v["hide"]==true{apply(e,&selected(e,&opts.id)?,&json!({"enabled":false}),true)?;}
                else if v["test"]==true {
                    let line=trial::next(e,&opts,&mut round);
                    show(e,&mut pipe,&opts,recent,line,&mut missing,&mut later).await?;
                }else if let Some(on)=v["flow"].as_bool(){flow=on.then(tokio::time::Instant::now);}
                else if let Some((what,_))=&pending{
                    if let Some(told)=v.get(what){
                        if let Some((_,tx))=pending.take(){let _=tx.send(told.clone());deadline=None;}
                    }
                }
            }
            change=changes.changed()=>{
                change?;
                let next=changes.borrow_and_update().clone();
                #[cfg(target_os="linux")]
                if let Some(w)=e.floating.borrow().get(&next.id){w.tell_media(&next);}
                again=next.feed()!=opts.feed();
                if next.locked&&!opts.locked{
                    // In use from here on: only what people wrote stays.
                    let had=recent.0.len();
                    recent.0.retain(|(_,line)|line["trial"].is_null());
                    again|=had!=recent.0.len();
                }
                page=match web::page(e,&next){Ok(page)=>page,Err(why)=>return Ok(why)};
                opts=next;
                write(&mut pipe,config(&opts,&look,&page,turn)).await?;
            }
            // The app's own look, accounts or moving emotes.
            _=async{tokio::select!{_=other.changed()=>(),_=LOOK.notified()=>()}}=>{
                let now=style(e);
                let to=match web::page(e,&opts){Ok(page)=>page,Err(why)=>return Ok(why)};
                if now!=look || to!=page{
                    (look,page)=(now,to);
                    write(&mut pipe,config(&opts,&look,&page,turn)).await?;
                }
            }
            _=async {if let Some(at)=flow{tokio::time::sleep_until(at).await}},if flow.is_some()=>{
                flow=Some(tokio::time::Instant::now()+trial::PACE);
                let line=trial::next(e,&opts,&mut round);
                show(e,&mut pipe,&opts,recent,line,&mut missing,&mut later).await?;
            }
            Some(ask)=asks.recv(),if pending.is_none()&&deadline.is_none()=>match ask{
                Ask::Tell(what,tx)=>{
                    pending=Some((what,tx));
                    deadline=Some(tokio::time::Instant::now()+Duration::from_secs(4));
                    write(&mut pipe,json!({(what):true})).await?;
                }
                Ask::Try(lines)=>show(e,&mut pipe,&opts,recent,lines,&mut missing,&mut later).await?,
                Ask::Look=>write(&mut pipe,json!({"style":true})).await?,
            },
            _=LINKS.notified(),if !later.is_empty()=>{
                for found in std::mem::take(&mut later){
                    let (cards,wait)=found.cards(e);
                    if wait{
                        later.push(found);
                        continue;
                    }
                    let mut line=json!({"platform":found.platform,"msgId":found.msg,"links":cards});
                    pictures(&mut line,&opts,&mut missing);
                    write(&mut pipe,json!({"links":line})).await?;
                }
            }
            _=IMAGES.notified(),if !missing.is_empty()=>{
                let mut files=serde_json::Map::new();
                missing.retain(|url|{
                    let Some(at)=address(url) else {return true};
                    if let Some(path)=super::images::lookup_on_disk(&at){
                        files.insert(url.clone(),json!(path));
                        false
                    }else if super::images::gone(&at){
                        files.insert(url.clone(),false.into());
                        false
                    }else{true}
                });
                if !files.is_empty(){write(&mut pipe,json!({"files":files})).await?;}
            }
            event=queue.front()=>{
                if opts.content=="text" {
                    queue.sent();
                    again=true;
                    continue;
                }
                let heard=recent.hear(&event);
                queue.sent();
                let Some((removed,line))=heard else {continue};
                if removed{
                    write(&mut pipe,json!({"remove":line})).await?;
                    continue;
                }
                if let Some(line)=ready(e,&opts,line,&mut missing,&mut later){
                    write(&mut pipe,json!({"line":line})).await?;
                }
            }
        }
    }
}

/// Lines nobody wrote, shown as if they had just been.
async fn show(
    e: &Rc<Engine>,
    pipe: &mut tokio::process::ChildStdin,
    opts: &Settings,
    recent: &mut Recent,
    lines: impl IntoIterator<Item = Value>,
    missing: &mut std::collections::HashSet<String>,
    later: &mut Vec<Found>,
) -> Result<(), Failure> {
    for line in lines {
        recent.add(crate::fmt::now_ms(), line.clone());
        if let Some(line) = ready(e, opts, line, missing, later) {
            write(pipe, json!({"line": line})).await?;
        }
    }
    Ok(())
}

/// What only the window itself can tell: a picture of it (`shot`), or the fonts it can write with (`fonts`).
pub async fn told(e: &Rc<Engine>, req: &Value) -> Result<Value, String> {
    let what = if req["op"] == "fonts" { "fonts" } else { "shot" };
    let (tx, rx) = oneshot::channel();
    e.floating
        .borrow()
        .get(&selected(e, req["window"].as_str().unwrap_or(CHAT))?.id)
        .ok_or(tr("trial.off"))?
        .ask
        .try_send(Ask::Tell(what, tx))
        .map_err(|_| tr("trial.busy"))?;
    let told = timeout(Duration::from_secs(5), rx)
        .await
        .map_err(|_| "Floating chat timed out")?
        .map_err(|_| "Floating chat closed")?;
    if what == "fonts" {
        return Ok(json!({"fonts": told}));
    }
    if !told.is_string() {
        return Err("Could not capture floating chat".into());
    }
    Ok(json!({"inlineImage":{"mimeType":"image/png","data":told}}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::tests::{engine, run};

    #[test]
    fn floating_chat_starts_off_without_a_listener_or_worker() {
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        run(async {
            let e = engine(json!({"actions":[]}));
            e.floating_allowed.set(true);
            sync(&e);
            assert!(e.floating.borrow().is_empty());
            assert!(e.config().window.floating_windows.is_empty());
            for event in ["Line", "Alert", "Removed"] {
                assert!(!e.listening("Chat", event))
            }
            assert!(told(&e, &Value::Null).await.is_err());
            assert!(update(&e, &json!({"enabled":true,"seconds":301})).is_err());
            assert!(e.floating.borrow().is_empty());
            assert!(e.config().window.floating_windows.is_empty());
        });
    }

    #[test]
    fn the_windows_being_arranged_leave_an_open_form_alone() {
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        run(async {
            let e = engine(json!({"actions":[]}));
            for (id, locked) in [("one", false), ("two", false), ("game", true)] {
                let window = Settings {
                    id: id.into(),
                    name: id.into(),
                    enabled: true,
                    locked,
                    ..Default::default()
                };
                e.change(|c| c.window.floating_windows.push(window));
            }
            for id in ["one", "two", "game"] {
                let (settings, _) = watch::channel(selected(&e, id).unwrap());
                let live = Live {
                    listener: 0,
                    _task: crate::emote_events::Abort(tokio::task::spawn_local(async {})),
                    settings,
                    ask: mpsc::channel(1).0,
                    info: Value::Null,
                    no_media: None,
                };
                e.floating.borrow_mut().insert(id.into(), live);
            }
            let ask = |req: Value| {
                preview(&e, &req);
                ["one", "two", "game"].map(|id| e.floating.borrow()[id].settings.borrow().beside)
            };
            use Beside::*;
            assert_eq!(
                ask(json!({"window":"one","appearance":{"zoom":150}})),
                [Form, Other, No]
            );
            assert_eq!(e.floating.borrow()["one"].settings.borrow().zoom, 150);
            assert_eq!(ask(json!({"window":"one"})), [No, No, No]);
            assert_eq!(e.floating.borrow()["one"].settings.borrow().zoom, 100);
            // A new one has no window yet.
            assert_eq!(ask(json!({"window":"","appearance":{}})), [Other, Other, No]);
            // Its window was closed with the form open.
            end_previews(&e);
            assert_eq!(ask(json!({"window":""})), [No, No, No]);
        });
    }

    #[test]
    fn floating_chat_filters_all_feeds_before_asking_for_pictures() {
        let s = Settings::default()
            .patch(&json!({"hideBots":true,"hidden":"Sam, @alex","hideCommands":true,"events":false}))
            .unwrap();
        for p in crate::engine::PLATFORMS {
            let line = json!({"platform":p,"user":"Jane","text":"hello"});
            assert!(s.accepts(&line));
            assert!(!s.patch(&json!({(p):false})).unwrap().accepts(&line));
            for (k, v) in [
                ("user", "nightbot"),
                ("user", "@sam"),
                ("user", "Alex"),
                ("text", " !song"),
                ("event", "Raid"),
                ("kind", "subscription"),
            ] {
                let mut hidden = line.clone();
                hidden[k] = v.into();
                assert!(!s.accepts(&hidden));
            }
        }
    }

    #[test]
    fn floating_chat_asks_for_every_picture_of_a_line() {
        // Another test may turn Memory Saver on, and then none is asked for.
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let s = Settings::default().patch(&json!({"avatars":true})).unwrap();
        let at = |name: &str| format!("https://pictures.test/{name}");
        let mut line = json!({"avatar":at("a"),"badges":[{"url":at("b")},{"url":""}],"picture":at("p"),"gif":at("g"),
            "costIcon":at("c"),"links":[{"thumb":at("t")}],
            "parts":[{"t":"hi"},{"e":"One","u":at("u"),"over":[{"e":"Two","u":at("o")}]}]});
        let mut missing = Default::default();
        run(async { pictures(&mut line, &s, &mut missing) });
        let mut names: Vec<_> = missing.iter().filter_map(|url| url.rsplit('/').next()).collect();
        names.sort();
        assert_eq!(names, ["a", "b", "c", "g", "o", "p", "t", "u"]);
    }

    #[test]
    fn floating_chat_finds_a_shared_chats_channel_after_its_line() {
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        run(async {
            let mut missing = Default::default();
            let mut line =
                json!({"platform":"twitch","sourceChannel":{"id":"777","name":"777","avatar":"channel:twitch:id:777"}});
            pictures(&mut line, &Settings::default(), &mut missing);
            assert_eq!(line["files"], json!({"channel:twitch:id:777": null}));
            assert!(missing.contains("channel:twitch:id:777"));
            assert_eq!(address("channel:twitch:id:777"), None);

            let file = std::env::temp_dir().join("streamerz-test-floating-shared.png");
            std::fs::write(&file, b"png").unwrap();
            let url = "https://example.test/floating-shared.png";
            crate::core::images::cache_for_test(url, file.clone());
            crate::core::accounts::keep_channel_for_test("twitch", "id:777", url, "Partner");
            assert_eq!(address("channel:twitch:id:777").as_deref(), Some(url));
            pictures(&mut line, &Settings::default(), &mut missing);
            assert_eq!(line["files"], json!({"channel:twitch:id:777": file}));
        });
    }

    #[test]
    fn floating_chat_leaves_out_what_ended_it() {
        let line = |id: &str| json!({"platform":"kick","msgId":id});
        let lines = || {
            let mut recent = Recent::default();
            for id in ["1", "2"] {
                recent.add(0, line(id));
            }
            recent
        };
        // A picture or a letter: only that one, the messages stay.
        let (mut care, mut recent) = (Care::default(), lines());
        assert!(
            care.hear(&mut json!({"died":{"why":"bad (x.rs:1)","doing":{"line":line("2"),"step":"picture a.webp"}}}))
        );
        let said = care.ended(None, &mut recent);
        assert!(
            said.contains("bad (x.rs:1)") && said.contains("picture a.webp"),
            "{said}"
        );
        assert_eq!(
            (care.avoid.as_slice(), recent.0.len(), care.careful),
            (&["picture a.webp".to_owned()][..], 2, false)
        );
        // Something else in a message: only that message.
        care.hear(&mut json!({"died":{"why":"bad","doing":{"line":line("2"),"step":""}}}));
        care.ended(None, &mut recent);
        assert_eq!(
            recent
                .0
                .iter()
                .map(|(_, line)| line["msgId"].clone())
                .collect::<Vec<_>>(),
            ["1"]
        );
        // Without a word: it says more the next time, and only then are the messages given up.
        let (mut care, mut recent) = (Care::default(), lines());
        care.ended(None, &mut recent);
        assert_eq!((care.careful, recent.0.len()), (true, 2));
        care.hear(&mut json!({"doing":{"line":line("1"),"step":"letter 7 of Font"}}));
        care.ended(None, &mut recent);
        assert_eq!((care.avoid.len(), recent.0.len()), (1, 2));
        care.hear(&mut json!({"doing":null}));
        care.ended(None, &mut recent);
        assert!(recent.0.is_empty());
        assert!(care.hear(&mut json!({"note":"Windows takes its picture again"})));
        assert!(!care.hear(&mut json!({"backend":"x11"})));
    }

    #[test]
    fn floating_chat_says_what_to_do_and_forgets_it_once_off() {
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        for trouble in [Trouble::Closed, Trouble::Denied, Trouble::Display] {
            trouble.tell(ERROR, tr("floating.title"));
            let told = crate::error::active_list();
            let told = told
                .iter()
                .find(|active| active.key == ERROR)
                .expect("nothing was told");
            assert!(!told.error.unexpected && !told.error.recommendation.is_empty());
        }
        assert!(crate::error::clear_active(ERROR));
    }

    #[test]
    fn floating_chat_keeps_few_lines_and_none_that_was_removed() {
        let mut recent = Recent::default();
        for n in 0..50 {
            let platform = ["twitch", "kick"][n % 2];
            recent.add(
                n as u64,
                json!({"platform":platform,"msgId":n.to_string(),"userId":(n % 5).to_string()}),
            );
        }
        assert_eq!((recent.0.len(), recent.0[0].0), (40, 10));
        recent.remove(&json!({"platform":"twitch","msgId":"12","userId":""}));
        recent.remove(&json!({"platform":"twitch","msgId":"13","userId":""}));
        assert_eq!(recent.0.len(), 39);
        recent.remove(&json!({"platform":"kick","msgId":"","userId":"3"}));
        assert_eq!(recent.0.len(), 35);
        recent.remove(&json!({"platform":"twitch","msgId":"","userId":""}));
        assert!(recent.0.iter().all(|(_, line)| line["platform"] == "kick") && !recent.0.is_empty());
    }

    #[test]
    fn floating_chat_keeps_what_is_said_while_its_window_is_gone() {
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        run(async {
            let e = engine(json!({"actions":[]}));
            let (_change, mut changes) = watch::channel(Settings::default());
            let (mut queue, mut recent) = (listen(&e, 123, &Settings::default()), Recent::default());
            let say = |id: &str| e.emit("Chat", "Line", || json!({"platform":"twitch","msgId":id}));
            say("before");
            {
                let gone = away(
                    &e,
                    123,
                    &mut changes,
                    &mut queue,
                    &mut recent,
                    Duration::from_millis(80),
                );
                let talk = async {
                    tokio::time::sleep(Duration::from_millis(20)).await;
                    say("meanwhile");
                    say("regretted");
                    e.emit("Chat", "Removed", || json!({"platform":"twitch","msgId":"regretted"}));
                };
                tokio::join!(gone, talk);
            }
            let had: Vec<_> = recent.0.iter().map(|(_, line)| line["msgId"].clone()).collect();
            assert_eq!(had, ["before", "meanwhile"]);
            // A flood while nobody reads: it listens again, and the next line comes.
            for n in 0..5000 {
                say(&n.to_string());
            }
            away(
                &e,
                123,
                &mut changes,
                &mut queue,
                &mut recent,
                Duration::from_millis(20),
            )
            .await;
            say("after");
            away(
                &e,
                123,
                &mut changes,
                &mut queue,
                &mut recent,
                Duration::from_millis(20),
            )
            .await;
            assert_eq!(recent.0.back().unwrap().1["msgId"], "after");
        });
    }

    #[test]
    fn floating_chat_sends_lines_again_only_when_others_would_come() {
        let s = Settings::default();
        for (patch, again) in [
            (json!({"kick":false}), true),
            (json!({"hidden":"sam"}), true),
            (json!({"badges":false}), true),
            (json!({"x":300,"locked":true,"look":"bubble","opacity":20}), false),
        ] {
            assert_eq!(s.patch(&patch).unwrap().feed() != s.feed(), again, "{patch}");
        }
        assert_eq!(
            config(&s, &json!({}), &Value::Null, 0)["samples"]
                .as_array()
                .unwrap()
                .len(),
            4
        );
        let locked = s.patch(&json!({"locked":true})).unwrap();
        assert!(config(&locked, &json!({}), &Value::Null, 0)["samples"].is_null());
    }

    #[test]
    fn floating_chat_tools_actions_and_hotkey_share_atomic_settings() {
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        run(async {
            let e = engine(json!({"actions":[]}));
            let args = json!({"op":"set","settings":{"enabled":true,"locked":false,"keyCode":76,"modifierMask":3,"textSize":22}});
            crate::mcp::validate_arguments("floating_chat", &args).unwrap();
            assert!(crate::mcp::validate_arguments("floating_chat", &json!({"op":"bad"})).is_err());
            let result = request(&e, &args).unwrap();
            assert_eq!(result["settings"]["keyCode"], 76);
            assert!(e.floating.borrow().is_empty(), "an offline scenario created a window");
            e.fire_hotkey(76, 3);
            assert!(settings(&e).locked);
            for patch in [
                json!({"look":"other"}),
                json!({"opacity":101,"locked":false}),
                json!({"seconds":0}),
                json!({"keyCode":-1}),
                json!({"foo":true}),
                json!({"width":30}),
            ] {
                assert!(update(&e, &patch).is_err(), "{patch}");
                assert!(settings(&e).locked);
            }
            let saved = serde_json::to_vec(&e.config().window).unwrap();
            let w: crate::WindowState = serde_json::from_slice(&saved).unwrap();
            assert_eq!(w.floating_windows.first(), Some(&settings(&e)));
            action(&e, 99884, "unlock").unwrap();
            action(&e, 99885, "bubble").unwrap();
            action(&e, 99883, "").unwrap();
            let s = settings(&e);
            assert!(!s.locked && !s.enabled);
            assert_eq!(s.look, "bubble");
            assert_eq!(s.text_size, 22);
            assert!(request(&e, &json!({"op":"unknown"})).is_err());
        });
    }

    #[test]
    fn floating_chat_sections_validate_the_same_values() {
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        run(async {
            let e = engine(json!({"actions":[]}));
            assert_eq!(options::sections(&e).len(), 1);
            options::set(&e, "enabled", &json!(true)).unwrap();
            assert_eq!(options::sections(&e).len(), 4);
            for (k, v) in [
                ("look", json!(1)),
                ("seconds", json!("300")),
                ("screen", json!(0)),
                ("keyCode", json!(1)),
            ] {
                options::set(&e, k, &v).unwrap();
            }
            assert_eq!(settings(&e).look, "compact");
            options::set(&e, "keyCode", &json!({"keyCode":-4095,"modifierMask":10})).unwrap();
            assert_eq!((settings(&e).key_code, settings(&e).modifier_mask), (-4095, 10));
            assert!(options::set(&e, "keyCode", &json!({"keyCode":65,"modifierMask":16})).is_err());
            assert_eq!((settings(&e).key_code, settings(&e).modifier_mask), (-4095, 10));
            assert!(options::set(&e, "keyCode", &json!(99999)).is_err());
            assert!(options::set(&e, "screen", &json!(99999)).is_err());
            assert!(options::set(&e, "seconds", &json!("0")).is_err());
        });
    }
}

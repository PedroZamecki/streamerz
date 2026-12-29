//! Waiting for something to happen, for an assistant: one question, answered when there is something to read. It
//! filters here, so what nobody asked for costs the assistant nothing, and it never has to ask again and again.
//!
//! An "ear" keeps what is said between two questions, so nothing is lost while the assistant thinks. It is there only
//! while someone comes back for it: with nobody waiting nothing listens.
use crate::engine::events::{self, EventQueue, Subs};
use crate::engine::Engine;
use serde_json::{json, Value};
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;
use std::time::Duration;
use tokio::sync::Notify;
use tokio::time::Instant;

/// The longest wait. Clients give a tool a minute, most of them.
pub const LONGEST: u64 = 55;
const GATHER: u64 = 30;
/// The most answered at once, and kept by one ear.
const MOST: usize = 200;
const KEPT: usize = 500;
/// Different things listened to at once, and how long an ear nobody asks stays.
const EARS: usize = 4;
const IDLE: Duration = Duration::from_secs(if cfg!(test) { 1 } else { 600 });
/// The most one other event may weigh, and a text in it when it is cut.
const EVENT: usize = 4096;
const TEXT: usize = 500;

const KEYS: [&str; 16] = [
    "events",
    "platforms",
    "words",
    "questions",
    "mentions",
    "roles",
    "users",
    "skipUsers",
    "skipCommands",
    "skipOwn",
    "seconds",
    "gather",
    "least",
    "most",
    "cursor",
    "details",
];
const ROLES: [&str; 5] = ["viewer", "subscriber", "vip", "moderator", "broadcaster"];

struct Heard {
    n: u64,
    at: u64,
    kind: String,
    data: Value,
}

#[derive(Default)]
struct Kept {
    items: VecDeque<Heard>,
    /// The newest one's number, and that of the newest one that isn't here anymore for want of room.
    last: u64,
    gone: u64,
}

struct Ear {
    /// What it listens to.
    subs: Subs,
    /// Which ear a cursor is of: another one's numbers mean nothing here.
    serial: u64,
    kept: RefCell<Kept>,
    news: Notify,
    used: Cell<Instant>,
    asking: Cell<usize>,
}

struct Listening {
    ear: Rc<Ear>,
    _task: crate::emote_events::Abort,
}

thread_local! {
    static ALL: RefCell<Vec<Listening>> = const { RefCell::new(Vec::new()) };
    static SERIAL: Cell<u64> = const { Cell::new(0) };
}

/// Its place in the hub, given back however the task ends.
struct Place(Rc<Engine>, u64);
impl Drop for Place {
    fn drop(&mut self) {
        self.0.unlisten(self.1);
    }
}

impl Ear {
    fn hear(&self, event: &str) {
        let Ok(mut event) = serde_json::from_str::<Value>(event) else {
            return;
        };
        let kind = format!(
            "{}.{}",
            event["event"]["source"].as_str().unwrap_or_default(),
            event["event"]["type"].as_str().unwrap_or_default()
        );
        let mut data = event["data"].take();
        let mut kept = self.kept.borrow_mut();
        if kind == "Chat.Removed" {
            // What a moderator took away is not for an assistant to read either.
            kept.items.retain(|item| !super::floating::is_gone(&item.data, &data));
            return;
        }
        if !kind.starts_with("Chat.") {
            shorten(&mut data);
        }
        if kept.items.len() == KEPT {
            kept.gone = kept.items.pop_front().map_or(0, |item| item.n);
        }
        kept.last += 1;
        let n = kept.last;
        kept.items.push_back(Heard {
            n,
            at: crate::fmt::now_ms(),
            kind,
            data,
        });
        drop(kept);
        self.news.notify_waiters();
    }

    /// Numbers go on, so that whoever comes back is told that something is missing.
    fn lost(&self) {
        let mut kept = self.kept.borrow_mut();
        kept.items.clear();
        kept.last += 1;
        kept.gone = kept.last;
    }
}

/// An event too big to be read for a few words of it: only its simple values, and not all of a long text.
fn shorten(data: &mut Value) {
    if data.to_string().len() <= EVENT {
        return;
    }
    if let Some(data) = data.as_object_mut() {
        data.retain(|_, value| !value.is_object() && !value.is_array());
        for value in data.values_mut() {
            if let Value::String(text) = value {
                if text.len() > TEXT {
                    *text = text.chars().take(TEXT).collect();
                }
            }
        }
    }
    let size = data.to_string().len();
    if size > EVENT * 4 || !data.is_object() {
        *data = json!({});
    }
    data["cut"] = true.into();
}

/// The one that listens to this, or a new one.
fn ear(e: &Rc<Engine>, subs: Subs) -> Result<Rc<Ear>, String> {
    ALL.with_borrow_mut(|all| {
        if let Some(there) = all.iter().find(|one| one.ear.subs == subs) {
            return Ok(there.ear.clone());
        }
        if all.len() >= EARS {
            let oldest = all
                .iter()
                .enumerate()
                .filter(|(_, one)| one.ear.asking.get() == 0)
                .min_by_key(|(_, one)| one.ear.used.get());
            match oldest.map(|(at, _)| at) {
                Some(at) => drop(all.remove(at)),
                None => return Err("too many waits for different events at once".into()),
            }
        }
        let serial = crate::fmt::now_ms().max(SERIAL.get() + 1);
        SERIAL.set(serial);
        let ear = Rc::new(Ear {
            subs,
            serial,
            kept: RefCell::default(),
            news: Notify::new(),
            used: Cell::new(Instant::now()),
            asking: Cell::new(0),
        });
        let place = Place(e.clone(), crate::servers::next_websocket_id());
        // Heard from this moment on, not from when its task first runs.
        let queue = open(&place, &ear);
        let task = tokio::task::spawn_local(listen(place, ear.clone(), queue));
        all.push(Listening {
            ear: ear.clone(),
            _task: crate::emote_events::Abort(task),
        });
        Ok(ear)
    })
}

fn open(place: &Place, ear: &Ear) -> Rc<EventQueue> {
    let queue = Rc::new(EventQueue::default());
    place.0.listen_external(place.1, &ear.subs, &queue);
    queue
}

async fn listen(place: Place, ear: Rc<Ear>, mut queue: Rc<EventQueue>) {
    loop {
        tokio::select! {
            biased;
            _ = queue.overloaded() => {
                ear.lost();
                queue = open(&place, &ear);
            }
            event = queue.front() => {
                ear.hear(&event);
                queue.sent();
            }
            _ = tokio::time::sleep_until(ear.used.get() + IDLE) => {
                if ear.asking.get() > 0 {
                    ear.used.set(Instant::now());
                } else if ear.used.get().elapsed() >= IDLE {
                    break;
                }
            }
        }
    }
    drop(place);
    // Its own entry last: that ends this task.
    ALL.with_borrow_mut(|all| all.retain(|one| !Rc::ptr_eq(&one.ear, &ear)));
}

/// What an answer is for.
struct Wanted {
    platforms: Vec<String>,
    words: Vec<String>,
    questions: bool,
    mentions: bool,
    roles: Vec<String>,
    users: Vec<String>,
    skip: Vec<String>,
    commands: bool,
    own: bool,
    me: Vec<String>,
}

fn names(req: &Value, key: &str) -> Result<Vec<String>, String> {
    let bad = || format!("{key}: a list of texts");
    let list = match &req[key] {
        Value::Null => return Ok(Vec::new()),
        Value::Array(list) if list.len() <= 100 => list,
        _ => return Err(bad()),
    };
    list.iter()
        .map(|text| {
            let text = text.as_str().ok_or_else(bad)?.trim();
            Ok(text.trim_start_matches('@').to_lowercase())
        })
        .filter(|text| text.as_ref().map_or(true, |text| !text.is_empty()))
        .collect()
}

fn only(list: &[String], known: &[&str], key: &str) -> Result<(), String> {
    match list.iter().find(|name| !known.contains(&name.as_str())) {
        Some(name) => Err(format!("{key}: no {name}, only {}", known.join(", "))),
        None => Ok(()),
    }
}

/// Whether a text has this word, or these words, as a whole. Both in small letters.
pub(crate) fn says(text: &str, word: &str) -> bool {
    let inside = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
    text.match_indices(word).any(|(at, _)| {
        let before = inside(word.chars().next()) && inside(text[..at].chars().next_back());
        let after = inside(word.chars().next_back()) && inside(text[at + word.len()..].chars().next());
        !before && !after
    })
}

fn role(line: &Value) -> &'static str {
    let is = |role: &&str| line[*role] == true;
    ROLES.iter().rev().copied().find(|role| is(role)).unwrap_or(ROLES[0])
}

impl Wanted {
    fn read(e: &Rc<Engine>, req: &Value) -> Result<Self, String> {
        let on = |key: &str, other: bool| match &req[key] {
            Value::Null => Ok(other),
            Value::Bool(on) => Ok(*on),
            _ => Err(format!("{key}: true or false")),
        };
        let wanted = Wanted {
            platforms: names(req, "platforms")?,
            words: names(req, "words")?,
            questions: on("questions", false)?,
            mentions: on("mentions", false)?,
            roles: names(req, "roles")?,
            users: names(req, "users")?,
            skip: names(req, "skipUsers")?,
            commands: !on("skipCommands", true)?,
            own: !on("skipOwn", true)?,
            me: super::chat::my_names(&e.config())
                .iter()
                .map(|name| name.trim_start_matches('@').to_lowercase())
                .filter(|name| !name.is_empty())
                .collect(),
        };
        only(&wanted.platforms, &crate::engine::PLATFORMS, "platforms")?;
        only(&wanted.roles, &ROLES, "roles")?;
        Ok(wanted)
    }

    /// Only what is said in chat is filtered: another event was asked for by its name.
    fn takes(&self, e: &Engine, item: &Heard) -> bool {
        let line = &item.data;
        let of = |key: &str| line[key].as_str().unwrap_or_default();
        if !item.kind.starts_with("Chat.") {
            return true;
        }
        let user = of("user").trim_start_matches('@').to_lowercase();
        if !(self.platforms.is_empty() || self.platforms.iter().any(|name| name == of("platform")))
            || !(self.users.is_empty() || self.users.contains(&user))
            || self.skip.contains(&user)
        {
            return false;
        }
        if item.kind == "Chat.Alert" {
            return true;
        }
        let text = of("text").to_lowercase();
        if (!self.commands && text.starts_with(['!', '/']))
            || (!self.own && (line["own"] == true || super::floating::bot(e, line)))
            || !(self.roles.is_empty() || self.roles.iter().any(|name| name == role(line)))
        {
            return false;
        }
        if self.words.is_empty() && !self.questions && !self.mentions {
            return true;
        }
        let to = line["reply"]["user"]
            .as_str()
            .unwrap_or_default()
            .trim_start_matches('@')
            .to_lowercase();
        self.words.iter().any(|word| says(&text, word))
            || (self.questions && text.contains(['?', '\u{ff1f}', '\u{61f}']))
            || (self.mentions && (self.me.contains(&to) || self.me.iter().any(|name| says(&text, name))))
    }
}

/// What an assistant needs of it to answer or to act, and not how it is drawn.
fn told(item: &Heard, details: bool) -> Value {
    let line = &item.data;
    let ago = crate::fmt::now_ms().saturating_sub(item.at) / 1000;
    let mut out = json!({"event": item.kind, "ago": ago});
    if !item.kind.starts_with("Chat.") {
        out["data"] = line.clone();
        return out;
    }
    for (key, from) in [
        ("platform", "platform"),
        ("user", "user"),
        ("userId", "userId"),
        ("msgId", "msgId"),
        ("text", "text"),
        ("alert", "event"),
        ("kind", "kind"),
        ("cost", "cost"),
        ("tag", "tag"),
        ("own", "own"),
    ] {
        if !line[from].is_null() && line[from] != "" {
            out[key] = line[from].clone();
        }
    }
    if item.kind == "Chat.Line" {
        out["role"] = role(line).into();
    }
    if line["reply"].is_object() {
        out["replyTo"] = json!({"user": line["reply"]["user"], "text": line["reply"]["text"]});
    }
    if details && line["args"].is_object() {
        out["args"] = line["args"].clone();
    }
    out
}

fn whole(req: &Value, key: &str, least: u64, most: u64, other: u64) -> Result<u64, String> {
    match &req[key] {
        Value::Null => Ok(other),
        value => value
            .as_u64()
            .filter(|n| (least..=most).contains(n))
            .ok_or_else(|| format!("{key}: a whole number from {least} to {most}")),
    }
}

/// The events asked for, by the names Subscribe knows.
fn subs(req: &Value) -> Result<Subs, String> {
    let chat = json!({"Chat": ["Line", "Alert"]});
    let asked = if req["events"].is_null() { &chat } else { &req["events"] };
    let known: Value = serde_json::from_str(crate::servers::EVENTS).unwrap_or_default();
    let map = asked
        .as_object()
        .filter(|map| !map.is_empty())
        .ok_or("events: {\"Source\":[\"Type\"]}, such as {\"Chat\":[\"Line\",\"Alert\"]}")?;
    for (source, kinds) in map {
        let types: Vec<&str> = if source == "Chat" {
            vec!["Line", "Alert"]
        } else {
            let types = known[source].as_array().ok_or_else(|| {
                let all: Vec<&str> = known
                    .as_object()
                    .into_iter()
                    .flatten()
                    .map(|(name, _)| name.as_str())
                    .collect();
                format!("events: no source {source}, only Chat, {}", all.join(", "))
            })?;
            types.iter().filter_map(Value::as_str).collect()
        };
        let kinds = kinds
            .as_array()
            .filter(|kinds| !kinds.is_empty())
            .ok_or_else(|| format!("events: a list of types for {source}"))?;
        // It would wait for good, and nobody would know why.
        if let Some(kind) = kinds
            .iter()
            .find(|kind| !kind.as_str().is_some_and(|kind| kind == "*" || types.contains(&kind)))
        {
            return Err(format!("events: {source} has no {kind}, only {}", types.join(", ")));
        }
    }
    let mut subs = Subs::new();
    events::update(&mut subs, asked, true);
    if let Some(chat) = subs.get_mut("Chat") {
        if chat.remove("*") {
            chat.extend(["Line".to_owned(), "Alert".to_owned()]);
        }
        chat.insert("Removed".into());
    }
    Ok(subs)
}

/// One more that waits on it, for as long as it does.
struct Asking<'a>(&'a Ear);
impl<'a> Asking<'a> {
    fn on(ear: &'a Ear) -> Self {
        ear.asking.set(ear.asking.get() + 1);
        Asking(ear)
    }
}
impl Drop for Asking<'_> {
    fn drop(&mut self) {
        self.0.asking.set(self.0.asking.get() - 1);
        self.0.used.set(Instant::now());
    }
}

/// `StreamerzWait`: answers when something asked for happened, or when the time is up. The next question brings the
/// `cursor` of this answer, and gets what came in between too.
pub async fn request(e: &Rc<Engine>, req: &Value) -> Result<Value, String> {
    let known = |key: &&String| KEYS.contains(&key.as_str()) || matches!(key.as_str(), "request" | "id");
    if let Some(key) = req
        .as_object()
        .into_iter()
        .flat_map(|req| req.keys())
        .find(|key| !known(key))
    {
        return Err(format!("no argument {key}, only {}", KEYS.join(", ")));
    }
    let wanted = Wanted::read(e, req)?;
    let seconds = whole(req, "seconds", 0, LONGEST, 50)?;
    let gather = Duration::from_secs(whole(req, "gather", 0, GATHER, 0)?);
    let most = whole(req, "most", 1, MOST as u64, 50)? as usize;
    let least = (whole(req, "least", 1, MOST as u64, 1)? as usize).min(most);
    let details = req["details"] == true;
    let ear = ear(e, subs(req)?)?;
    let _asking = Asking::on(&ear);
    let end = Instant::now() + Duration::from_secs(seconds);

    // Where it left off. An ear that ended meanwhile, or another one: from now on, and it is told.
    let (mut from, mut restarted) = (ear.kept.borrow().last, false);
    if let Some(cursor) = req["cursor"].as_str().filter(|cursor| !cursor.is_empty()) {
        let parts = cursor
            .split_once(':')
            .and_then(|(serial, n)| Some((serial.parse().ok()?, n.parse::<u64>().ok()?)));
        let (serial, n): (u64, u64) = parts.ok_or("cursor: the one of the last answer")?;
        restarted = serial != ear.serial || n > from;
        if !restarted {
            from = n;
        }
    }
    let mut ready: Option<Instant> = None;
    loop {
        let news = ear.news.notified();
        tokio::pin!(news);
        news.as_mut().enable();
        let now = Instant::now();
        let found = {
            let kept = ear.kept.borrow();
            kept.items
                .iter()
                .filter(|item| item.n > from && wanted.takes(e, item))
                .take(most)
                .count()
        };
        if found >= least && ready.is_none() {
            ready = Some((now + gather).min(end));
        }
        // More of them fill the answer before their time.
        let until = ready.unwrap_or(end);
        if now >= until || found >= most {
            break;
        }
        tokio::select! {
            _ = news => {}
            _ = tokio::time::sleep_until(until) => {}
        }
    }

    let kept = ear.kept.borrow();
    let mut items = Vec::new();
    let mut seen = 0;
    let mut to = kept.last.max(from);
    let mut more = false;
    for item in kept.items.iter().filter(|item| item.n > from) {
        let takes = wanted.takes(e, item);
        if takes && items.len() == most {
            // The rest is for the next question.
            more = true;
            to = item.n - 1;
            break;
        }
        seen += 1;
        if takes {
            items.push(told(item, details));
        }
    }
    let mut out = json!({
        "cursor": format!("{}:{to}", ear.serial),
        "timedOut": items.len() < least,
        "others": seen - items.len(),
        "items": items,
    });
    let missed = kept.gone.saturating_sub(from);
    for (key, value) in [
        ("missed", (missed > 0).then(|| missed.into())),
        ("more", more.then_some(json!(true))),
        ("restarted", restarted.then_some(json!(true))),
    ] {
        if let Some(value) = value {
            out[key] = value;
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::tests::{engine, run};

    fn say(e: &Rc<Engine>, id: &str, user: &str, text: &str, more: Value) {
        e.emit("Chat", "Line", || {
            let mut line = json!({"platform": "twitch", "msgId": id, "userId": user, "user": user, "text": text});
            for (key, value) in more.as_object().into_iter().flatten() {
                line[key] = value.clone();
            }
            line
        });
    }
    fn texts(told: &Value) -> Vec<&str> {
        let items = told["items"].as_array().unwrap();
        items
            .iter()
            .map(|item| item["text"].as_str().unwrap_or_default())
            .collect()
    }
    /// Lets the ear hear what was emitted.
    async fn heard() {
        for _ in 0..20 {
            tokio::task::yield_now().await;
        }
    }
    async fn ask(e: &Rc<Engine>, req: Value) -> Value {
        request(e, &req).await.unwrap()
    }

    #[test]
    fn an_assistant_sleeps_until_someone_says_what_it_waits_for() {
        run(async {
            let e = engine(json!({"actions": []}));
            assert!(!e.listening("Chat", "Line"));
            let waits = {
                let e = e.clone();
                tokio::task::spawn_local(async move {
                    ask(&e, json!({"words": ["botty"], "questions": true, "seconds": 20})).await
                })
            };
            heard().await;
            say(&e, "1", "ana", "hello there", json!({}));
            say(&e, "2", "bo", "!points", json!({}));
            say(&e, "3", "me", "botty says hi", json!({"own": true}));
            say(&e, "4", "cy", "robotty is a word of its own", json!({}));
            heard().await;
            assert!(!waits.is_finished());
            say(
                &e,
                "5",
                "di",
                "Botty, which game",
                json!({"moderator": true, "reply": {"user": "ana", "text": "hello there"}}),
            );
            let told = waits.await.unwrap();
            assert_eq!(texts(&told), ["Botty, which game"]);
            let one = &told["items"][0];
            assert_eq!(
                (&one["role"], &one["msgId"], &one["replyTo"]["user"]),
                (&json!("moderator"), &json!("5"), &json!("ana"))
            );
            assert_eq!((&told["others"], &told["timedOut"]), (&json!(4), &json!(false)));
            // What was said while it was answering is there when it comes back, and only once.
            say(&e, "6", "ed", "when does it end?", json!({}));
            heard().await;
            let next = ask(
                &e,
                json!({"words": ["botty"], "questions": true, "cursor": told["cursor"]}),
            )
            .await;
            assert_eq!(texts(&next), ["when does it end?"]);
            let last = ask(&e, json!({"cursor": next["cursor"], "seconds": 0})).await;
            assert_eq!((texts(&last).len(), &last["timedOut"]), (0, &json!(true)));
        });
    }

    #[test]
    fn a_busy_chat_is_one_answer_with_nothing_twice_and_nothing_a_moderator_took_away() {
        run(async {
            let e = engine(json!({"actions": []}));
            let cursor = ask(&e, json!({"seconds": 0})).await["cursor"].clone();
            for n in 0..7 {
                say(&e, &n.to_string(), "ana", &format!("line {n}"), json!({}));
            }
            e.emit("Chat", "Removed", || json!({"platform": "twitch", "msgId": "2"}));
            heard().await;
            let first = ask(&e, json!({"cursor": cursor, "most": 4, "gather": 20})).await;
            assert_eq!(texts(&first), ["line 0", "line 1", "line 3", "line 4"]);
            assert_eq!(first["more"], true);
            let start = Instant::now();
            let rest = ask(&e, json!({"cursor": first["cursor"], "gather": 1})).await;
            assert_eq!((texts(&rest), &rest["more"]), (vec!["line 5", "line 6"], &Value::Null));
            assert!(start.elapsed() >= Duration::from_secs(1));
            // More than is kept: it says how many are gone.
            for n in 0..KEPT + 5 {
                say(&e, "x", "ana", &format!("{n}"), json!({}));
            }
            heard().await;
            let told = ask(&e, json!({"cursor": rest["cursor"], "most": 1})).await;
            assert_eq!((texts(&told), &told["missed"]), (vec!["5"], &json!(5)));
        });
    }

    #[test]
    fn an_ear_ends_with_nobody_left_and_a_flood_or_an_old_cursor_is_told() {
        run(async {
            let e = engine(json!({"actions": []}));
            let first = ask(&e, json!({"seconds": 0})).await;
            assert!(e.listening("Chat", "Line"));
            // More at once than its queue takes, before it could read any.
            for _ in 0..events::MAX_PENDING_EVENTS + 1 {
                say(&e, "1", "ana", "spam", json!({}));
            }
            heard().await;
            say(&e, "2", "bo", "still here", json!({}));
            let told = ask(&e, json!({"cursor": first["cursor"], "seconds": 5})).await;
            assert_eq!(texts(&told), ["still here"]);
            assert!(told["missed"].as_u64() > Some(0));
            tokio::time::sleep(IDLE + Duration::from_millis(200)).await;
            assert!(!e.listening("Chat", "Line"));
            let again = ask(&e, json!({"cursor": told["cursor"], "seconds": 0})).await;
            assert_eq!(again["restarted"], true);
        });
    }

    #[test]
    fn other_events_are_waited_for_by_name_and_a_wrong_one_is_refused() {
        run(async {
            let e = engine(json!({"actions": []}));
            let asked = json!({"events": {"Obs": ["SceneChanged"]}, "seconds": 0});
            let cursor = ask(&e, asked).await["cursor"].clone();
            e.emit(
                "Obs",
                "SceneChanged",
                || json!({"scene": {"sceneName": "Game"}, "long": "x".repeat(9000)}),
            );
            heard().await;
            let told = ask(&e, json!({"events": {"Obs": ["SceneChanged"]}, "cursor": cursor})).await;
            let one = &told["items"][0];
            assert_eq!(
                (&one["event"], &one["data"]["cut"]),
                (&json!("Obs.SceneChanged"), &json!(true))
            );
            assert_eq!(one["data"]["long"].as_str().map(str::len), Some(TEXT));
            for bad in [
                json!({"events": {"Chat": ["Lines"]}}),
                json!({"events": {"Nobody": ["*"]}}),
                json!({"events": {}}),
                json!({"platforms": ["myspace"]}),
                json!({"roles": ["king"]}),
                json!({"seconds": 500}),
                json!({"cursor": "abc"}),
                json!({"word": ["a"]}),
            ] {
                assert!(request(&e, &bad).await.is_err(), "{bad}");
            }
            // Different things at once have an end too, and one that rests makes room.
            for kind in ["Follow", "Cheer", "Sub", "ReSub", "Raid"] {
                ask(&e, json!({"events": {"Twitch": [kind]}, "seconds": 0})).await;
            }
            assert_eq!(ALL.with_borrow(Vec::len), EARS);
        });
    }
}

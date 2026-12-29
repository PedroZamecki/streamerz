//! The Chat page: every platform's chat as one virtualised list, a send box and the user card.
//!
//! The core decides what each line is made of; this only draws it. The list holds at most `MOST`
//! lines (the core keeps no more), follows the newest one until the reader scrolls up, and asks the
//! core for just the lines newer than the last one it has. Pictures are files the core downloaded:
//! the page asks for the ones it shows and draws them when they land.
use super::emotes::{EmotePicker, Picked};
use super::flow::{Flow, Look};
use super::images::{art, Art, Pictures, MAX_PENDING};
use super::layer::{OnHover, OnTop};
use super::reads::Reads;
use super::sections::Sections;
use crate::send;
use crate::theme::{
    CONTROL_HEIGHT, FONT_BODY, FONT_CAPTION, FONT_MICRO, HEADER_ROW_HEIGHT, LINE_BODY, LINE_CAPTION, LINE_MICRO,
    SPACE_LG, SPACE_MD, SPACE_SM, SPACE_XS,
};
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    checkbox::Checkbox,
    input::{InlineToken, InlineTokenContext, Input, InputContent, InputEvent, InputState},
    menu::{ContextMenuExt, DropdownMenu, PopupMenu, PopupMenuItem},
    message_scroller::{MessageScroller, MessageScrollerState},
    popover::Popover,
    select::{Select, SelectEvent, SelectState},
    tooltip::Tooltip,
    ActiveTheme, Disableable, Icon, IndexPath, Sizable, WindowExt,
};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

/// The type roles of docs/UI.md as builder calls, so no size or line height is written by hand here.
trait Type: Styled + Sized {
    /// Body: 13 on an 18 line.
    fn body(self) -> Self {
        self.text_size(px(FONT_BODY)).line_height(px(LINE_BODY))
    }
    /// Caption: 12 on a 16 line (times, hints, notes, chips).
    fn caption(self) -> Self {
        self.text_size(px(FONT_CAPTION)).line_height(px(LINE_CAPTION))
    }
}
impl<T: Styled> Type for T {}

/// Visit every picture URL referenced by a chat line.
fn for_each_line_url(line: &Value, mut visit: impl FnMut(&str)) {
    for part in line["parts"].as_array().into_iter().flatten() {
        if let Some(url) = part["u"].as_str() {
            visit(url);
        }
        for over in part["over"].as_array().into_iter().flatten() {
            if let Some(url) = over["u"].as_str() {
                visit(url);
            }
        }
    }
    for badge in line["badges"].as_array().into_iter().flatten() {
        if let Some(url) = badge["url"].as_str().filter(|url| !url.is_empty()) {
            visit(url);
        }
    }
    for link in line["links"].as_array().into_iter().flatten() {
        if let Some(url) = link["thumb"].as_str().filter(|url| !url.is_empty()) {
            visit(url);
        }
    }
    for key in ["picture", "gif", "costIcon"] {
        if let Some(url) = line[key].as_str().filter(|url| !url.is_empty()) {
            visit(url);
        }
    }
}

/// Format a poll or prediction choice's count and whether it is currently leading.
fn poll_choice_stat(choice: &Value, is_prediction: bool) -> (bool, String) {
    let votes = choice["count"]
        .as_u64()
        .or_else(|| choice["votes"].as_u64())
        .unwrap_or(0);
    let share = choice["share"].as_f64().unwrap_or(0.0);
    let is_best = choice["best"] == true && votes > 0;
    let stat = if is_prediction {
        votes.to_string()
    } else {
        format!("{}% ({votes})", (share * 100.0).clamp(0.0, 100.0).round() as u64)
    };
    (is_best, stat)
}

/// The names of our accounts, from the page's model.
fn value_me(model: &Value) -> Vec<String> {
    model["chat"]["me"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|name| name.as_str().map(str::to_owned))
        .collect()
}

/// The completion choices for a command, mention or emote.
struct Suggest {
    draft: Draft,
    /// Typing a mention after `@`.
    mention: bool,
    emote_end: Option<usize>,
    header: String,
    /// Where the word being typed starts, in characters.
    start: usize,
    rows: Vec<Value>,
    at: usize,
}

struct EmoteCycle {
    choices: Suggest,
    applied: Draft,
}

/// A suggestion is only valid for the exact text and caret position the core saw.
#[derive(PartialEq, Eq)]
struct Draft {
    pane: usize,
    text: String,
    cursor: usize,
}

impl Draft {
    fn matches(&self, input: &InputState) -> bool {
        input.cursor_position().character as usize == self.cursor && input.value().as_ref() == self.text.as_str()
    }
}

// Requests can outlive the Chat page. A new page must not reuse a previous page's id.
static NEXT_REQUEST: AtomicU64 = AtomicU64::new(1);

/// The line whose name the pointer rests on (0: none).
static HOVERED: AtomicU64 = AtomicU64::new(0);

/// The most lines the page holds.
const MOST: usize = 1000;
/// Pictures asked for in one request.
const BATCH: usize = 64;
/// Pictures remembered before stale entries are evicted.
const REMEMBERED: usize = 3000;

/// The page asks to go to another one (Accounts, when no chat is connected).
pub struct Go(pub String);
impl EventEmitter<Go> for ChatView {}

/// The platforms a pane can show, in the order of the Show box.
const PLATFORMS: [&str; 4] = ["twitch", "youtube", "kick", "tiktok"];

/// One chat column: the lines of one platform (or all of them), its own scroll and its own send box.
struct Pane {
    /// The platform it shows; `None`: every chat together.
    platform: Option<&'static str>,
    scroller: Entity<MessageScrollerState>,
    /// The numbers of the lines it shows, and where they are in the page's list.
    seqs: Vec<u64>,
    at: Vec<usize>,
    input: Entity<InputState>,
    /// The mouse is over it while it follows the newest line: it holds still, and lines newer than this
    /// one (the newest when the mouse came, kept even if those shown are trimmed) wait below.
    paused: Option<u64>,
    /// Lines that came while it was paused.
    held: usize,
    /// The mouse is over it. An empty pane has nothing to read yet, so the first lines show and it
    /// holds still from then on.
    hovered: bool,
}

/// How often the count of the lines that wait under the mouse is drawn.
const COUNT: std::time::Duration = std::time::Duration::from_secs(1);

/// The platforms the page has.
fn present(chat: &Value) -> impl Iterator<Item = &Value> {
    chat["platforms"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|platform| platform["present"] == true)
}

/// The panes on screen, left to right, with their platform (none: all the chats together).
fn columns(chat: &Value) -> Vec<(usize, Option<&Value>)> {
    let shown: Vec<_> = present(chat)
        .filter(|platform| chat["view"] == "side" || platform["id"] == chat["view"])
        .map(|platform| {
            let at = PLATFORMS.iter().position(|id| platform["id"] == *id);
            (at.map_or(0, |at| at + 1), Some(platform))
        })
        .collect();
    if shown.is_empty() {
        vec![(0, None)]
    } else {
        shown
    }
}

/// The core leaves out the parts of the page (and its texts) the window has already: they move from `old` to
/// `new`. Whether something of the page came with this answer.
fn keep_unsent(old: &mut Value, new: &mut Value) -> bool {
    let (Some(old), Some(new)) = (old["chat"].as_object_mut(), new["chat"].as_object_mut()) else {
        return true;
    };
    let (page, texts) = (new.contains_key("platforms"), new.contains_key("texts"));
    if !page {
        for (key, value) in std::mem::take(old) {
            if !new.contains_key(&key) {
                new.insert(key, value);
            }
        }
    } else if !texts {
        if let Some(texts) = old.remove("texts") {
            new.insert("texts".into(), texts);
        }
    }
    page || texts
}

/// Whether two reads of the page differ only in how far they read.
fn same_page(before: &Value, now: &Value) -> bool {
    let (Some(before), Some(now)) = (before["chat"].as_object(), now["chat"].as_object()) else {
        return false;
    };
    let far = |key: &str| {
        matches!(
            key,
            "seq" | "gen" | "reset" | "lines" | "gone" | "trimmed" | "look" | "page"
        )
    };
    now.iter()
        // The texts come once: `words` tells when they change.
        .filter(|(key, _)| *key != "texts" || !now.contains_key("words"))
        .all(|(key, value)| far(key) || before.get(key) == Some(value))
}

/// Draft held across a `"send"` round trip so a validation error restores what the user typed.
struct PendingSend {
    pane: Option<usize>,
    text: String,
    reply: Option<(u64, String, String)>,
}

pub struct ChatView {
    lines: Vec<Value>,
    /// The "all together" column first, then one for each platform.
    panes: Vec<Pane>,
    /// The pane the emote picker or a reply is for.
    asking: Option<usize>,
    generation: u64,
    seq: u64,
    /// How many lines the core had trimmed off for its limits at the last read: it says which went since.
    trimmed: u64,
    model: Value,
    /// The chat's words, shared by every line drawn (and TikTok's own: Mute, Block and its mutes).
    line_texts: std::rc::Rc<Value>,
    tiktok_texts: std::rc::Rc<Value>,
    /// The line whose hover buttons were pressed last (see [`OnHover`]).
    bar_pressed: std::rc::Rc<std::cell::Cell<Option<usize>>>,
    /// The box of "Message all".
    all_input: Entity<InputState>,
    reply: Option<(u64, String, String)>,
    images: Pictures,
    reads: Reads,
    /// Bumped whenever a reset/full read supersedes an older in-flight incremental `chat:read`.
    read_token: u64,
    notice: Option<String>,
    pending_sends: HashMap<u64, PendingSend>,
    /// A header or account picture is on its way: the page is read again when pictures land.
    wants_pictures: bool,
    /// The names of our own accounts (lower case): a tag of one is a mention of us.
    me: Vec<String>,
    /// The list open above a send box: what the core suggested for what is typed.
    suggest: Option<Suggest>,
    suggest_request: Option<(u64, Draft, bool)>,
    emote_cycle: Option<EmoteCycle>,
    /// When each line that came while the page was open appeared, for its fade in (lines are dropped
    /// from here once they are fully in).
    born: HashMap<u64, std::time::Instant>,
    fading: bool,
    /// A page whose only news is how many lines wait is drawn again within [`COUNT`].
    counting: bool,
    /// The Show box's choices (ids) and the box.
    view_ids: Vec<String>,
    view_select: Option<Entity<SelectState<Vec<String>>>>,
    view_select_sub: Option<Subscription>,
    options: Option<Entity<Sections>>,
    card: Option<Entity<CardView>>,
    picker: Option<Entity<EmotePicker>>,
    picker_sub: Option<Subscription>,
    all_targets: HashSet<String>,
    all_bot: bool,
    all_fallback: bool,
    _subscriptions: Vec<Subscription>,
}

impl ChatView {
    pub fn new(model: Value, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let hint = model["chat"]["texts"]["sendPlaceholder"]
            .as_str()
            .unwrap_or_default()
            .to_owned();
        let mut subscriptions = Vec::new();
        let mut panes = Vec::new();
        for platform in std::iter::once(None).chain(PLATFORMS.iter().copied().map(Some)) {
            let input = cx.new(|cx| InputState::new(window, cx).placeholder(hint.clone()));
            let at = panes.len();
            subscriptions.push(
                cx.subscribe_in(
                    &input,
                    window,
                    move |view, _, event: &InputEvent, window, cx| match event {
                        InputEvent::PressEnter { .. } => view.submit(at, window, cx),
                        InputEvent::Change => view.ask_suggest(at, cx),
                        _ => {}
                    },
                ),
            );
            panes.push(Pane {
                platform,
                scroller: cx.new(|cx| MessageScrollerState::new(0, cx)),
                seqs: Vec::new(),
                at: Vec::new(),
                input,
                paused: None,
                held: 0,
                hovered: false,
            });
        }
        let all_input = cx.new(|cx| InputState::new(window, cx).placeholder(hint));
        subscriptions.push(
            cx.subscribe_in(&all_input, window, |view, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    view.submit_all(window, cx);
                }
            }),
        );
        let owner = cx.entity().downgrade();
        // Input and window key bindings run before element key handlers.
        subscriptions.push(cx.intercept_keystrokes(move |event, window, cx| {
            if !matches!(event.input_preference, InputPreference::KeyBindings)
                || !matches!(event.keystroke.key.as_str(), "tab" | "escape" | "up" | "down" | "enter")
            {
                return;
            }
            let Some(view) = owner.upgrade() else { return };
            let pane = view
                .read(cx)
                .panes
                .iter()
                .position(|pane| pane.input.read(cx).focus_handle(cx).is_focused(window));
            if let Some(pane) = pane {
                view.update(cx, |view, cx| view.suggest_key(pane, &event.keystroke, window, cx));
            }
        }));
        let mut view = Self {
            lines: Vec::new(),
            panes,
            asking: None,
            generation: 0,
            seq: 0,
            trimmed: 0,
            model: Value::Null,
            line_texts: std::rc::Rc::default(),
            tiktok_texts: std::rc::Rc::default(),
            bar_pressed: Default::default(),
            all_input,
            reply: None,
            images: Pictures::new("chat:images", BATCH, REMEMBERED, MAX_PENDING),
            reads: Default::default(),
            read_token: 0,
            notice: None,
            pending_sends: HashMap::new(),
            wants_pictures: false,
            me: Vec::new(),
            suggest: None,
            suggest_request: None,
            emote_cycle: None,
            born: HashMap::new(),
            fading: false,
            counting: false,
            view_ids: Vec::new(),
            view_select: None,
            view_select_sub: None,
            options: None,
            card: None,
            picker: None,
            picker_sub: None,
            all_targets: PLATFORMS.iter().map(|p| (*p).to_string()).collect(),
            all_bot: false,
            all_fallback: true,
            _subscriptions: subscriptions,
        };
        view.update_model(model, window, cx);
        view
    }

    /// Ask the core for what is new. One request at a time; a change meanwhile asks again after.
    pub fn refresh(&mut self) {
        if !self.reads.ask() {
            return;
        }
        send(
            json!({"request": "StreamerzCoreView", "domain": "chat", "gen": self.generation, "seq": self.seq,
            "have": self.lines.len(), "look": self.model["chat"]["look"], "trimmed": self.trimmed,
            "page": self.model["chat"]["page"], "words": self.model["chat"]["words"],
            "id": format!("chat:read:{}", self.read_token)}),
        );
    }

    /// Pictures arrived: the ones the page waits for are asked for again.
    pub fn images_arrived(&mut self, cx: &mut Context<Self>) {
        self.images.arrived();
        if self.wants_pictures {
            self.refresh();
        }
        if let Some(picker) = self.picker.clone() {
            picker.update(cx, |picker, cx| picker.images_arrived(cx));
        }
    }

    /// Open the emote picker for the chosen platform; a pick goes into the send box.
    fn open_picker(&mut self, pane: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(target) = self.panes.get(pane) else {
            return;
        };
        if self.picker.is_some() {
            return;
        }
        self.asking = Some(pane);
        let hint = self.texts()["emoteSearch"].as_str().unwrap_or_default().to_owned();
        let platform = target.platform.unwrap_or("all").to_owned();
        let picker = cx.new(|cx| EmotePicker::new(&platform, hint, window, cx));
        self.picker_sub = Some(cx.subscribe_in(&picker, window, |view, _, event: &Picked, window, cx| {
            let Picked(name, url, keep) = event;
            let pane = view.asking.unwrap_or(0);
            let Some(shown) = view.panes.get(pane) else {
                return;
            };
            let input = shown.input.clone();
            input.update(cx, |input, cx| put_emote(input, name, url, window, cx));
            if let Some(picker_ref) = view.picker.as_ref() {
                if let Some(file) = picker_ref.read(cx).image_file(url) {
                    view.images.insert_file(url.clone(), file.clone());
                }
            }
            view.images.want(url);
            view.images.ask();
            view.ask_suggest(pane, cx);
            if !keep {
                view.close_picker(window, cx);
                input.update(cx, |input, cx| input.focus(window, cx));
            }
        }));
        self.picker = Some(picker.clone());
        picker.update(cx, |picker, cx| picker.focus(window, cx));
        cx.notify();
    }

    fn close_picker(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.picker = None;
        self.picker_sub = None;
        self.asking = None;
        cx.notify();
    }

    /// Note the pictures of a line the page has not got yet.
    fn want(&mut self, line: &Value) {
        for_each_line_url(line, |url| self.images.want(url));
    }

    pub fn update_model(&mut self, mut value: Value, window: &mut Window, cx: &mut Context<Self>) {
        let mut fresh = match value
            .get_mut("chat")
            .and_then(|chat| chat.get_mut("lines"))
            .map(Value::take)
        {
            Some(Value::Array(lines)) => lines,
            _ => Vec::new(),
        };
        let rows = self.rows();
        let paged = keep_unsent(&mut self.model, &mut value);
        let same = !paged || same_page(&self.model, &value);
        self.model = value;
        let chat = &self.model["chat"];
        let replaced = chat["reset"] == true;
        let gone: HashSet<u64> = chat["gone"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_u64)
            .collect();
        let (trimmed_total, generation) = (chat["trimmed"].as_u64().unwrap_or(0), chat["gen"].as_u64().unwrap_or(0));
        let next_seq = chat["seq"].as_u64().unwrap_or(0);
        if replaced {
            self.read_token = self.read_token.wrapping_add(1);
            self.lines.clear();
            self.born.clear();
        } else {
            let last = self.seq;
            fresh.retain(|line| line["seq"].as_u64().is_none_or(|seq| seq == 0 || seq > last));
        }
        let fresh_empty = fresh.is_empty();
        let fade = chat["fadeIn"].as_u64().unwrap_or(0);
        super::picture::set_still(chat["stillEmotes"] == true);
        let mut unpaused = false;
        if chat["hoverPause"] == false {
            for pane in &mut self.panes {
                if pane.paused.take().is_some() || pane.held > 0 {
                    pane.held = 0;
                    unpaused = true;
                }
            }
        }
        let now = std::time::Instant::now();
        for line in &fresh {
            self.want(line);
            // A line that comes while the page is open fades in; the ones of a fresh read are just there.
            if fade > 0 && !replaced && !cx.reduce_motion() {
                if let Some(seq) = line["seq"].as_u64() {
                    self.born.insert(seq, now);
                }
            }
        }
        // The lines the core trimmed off for its limits since the last read go here too.
        let before = self.lines.len();
        if !gone.is_empty() {
            self.lines
                .retain(|line| !line["seq"].as_u64().is_some_and(|seq| gone.contains(&seq)));
        }
        let trimmed = self.lines.len() != before;
        self.lines.extend(fresh);
        if !self.born.is_empty() && !self.fading {
            self.fade_on(fade, cx);
        }
        let over = self.lines.len().saturating_sub(MOST);
        if over > 0 {
            self.lines.drain(..over);
        }
        if replaced || over > 0 || trimmed || unpaused {
            self.sync_panes(replaced, cx);
        } else if !fresh_empty {
            self.append_panes(before, cx);
        }
        self.trimmed = trimmed_total;
        self.generation = generation;
        self.seq = if replaced { next_seq } else { self.seq.max(next_seq) };
        // Under the mouse, a busy chat holds its new lines: only their count changes.
        let still = !replaced && !trimmed && !unpaused && same && rows == self.rows();
        if !same {
            if *self.line_texts != self.model["chat"]["texts"] {
                let texts = self.model["chat"]["texts"].clone();
                self.tiktok_texts = std::rc::Rc::new(tiktok_texts(&texts));
                self.line_texts = std::rc::Rc::new(texts);
            }
            self.me = value_me(&self.model);
            self.wants_pictures = self.platforms_wait();
            self.sync_view(window, cx);
        }
        if let Some(reply) = &self.reply {
            if !self.lines.iter().any(|line| line["seq"] == reply.0) {
                self.reply = None;
            }
        }
        self.images.ask();
        self.finish_read(cx);
        if still {
            self.count_later(cx);
        } else {
            cx.notify();
        }
    }

    /// The lines on screen: how many each pane shows, and its newest.
    fn rows(&self) -> Vec<(usize, Option<u64>)> {
        columns(&self.model["chat"])
            .into_iter()
            .filter_map(|(pane, _)| self.panes.get(pane))
            .map(|pane| (pane.seqs.len(), pane.seqs.last().copied()))
            .collect()
    }

    /// Draws the count of the lines that wait, at most once in [`COUNT`].
    fn count_later(&mut self, cx: &mut Context<Self>) {
        if self.counting || self.panes.iter().all(|pane| pane.held == 0) {
            return;
        }
        self.counting = true;
        cx.spawn(async move |view, cx| {
            cx.background_executor().timer(COUNT).await;
            let _ = view.update(cx, |view, cx| {
                view.counting = false;
                cx.notify();
            });
        })
        .detach();
    }

    fn finish_read(&mut self, cx: &mut Context<Self>) {
        self.reads.answered(super::reads::LINES, cx, |view| {
            if view.reads.rested() {
                view.refresh();
            }
        });
    }

    /// Redraw about 30 times a second while lines are fading in, and not at all when none is.
    fn fade_on(&mut self, fade: u64, cx: &mut Context<Self>) {
        self.fading = true;
        cx.spawn(async move |this, cx| loop {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(33))
                .await;
            let more = this
                .update(cx, |view, cx| {
                    let span = std::time::Duration::from_millis(fade);
                    view.born.retain(|_, born| born.elapsed() < span);
                    cx.notify();
                    let more = !view.born.is_empty();
                    view.fading = more;
                    more
                })
                .unwrap_or(false);
            if !more {
                break;
            }
        })
        .detach();
    }

    /// How much of a line shows, 0 to 1: coming in over `fade` ms from when it came.
    fn shown(&self, seq: u64) -> f32 {
        let fade = self.model["chat"]["fadeIn"].as_f64().unwrap_or(0.).max(1.);
        self.born
            .get(&seq)
            .map_or(1., |born| (born.elapsed().as_secs_f64() * 1000. / fade).min(1.) as f32)
    }

    /// Whether a platform's header or account picture is still on its way (the core has the name only).
    fn platforms_wait(&self) -> bool {
        self.model["chat"]["platforms"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|platform| platform["present"] == true)
            .any(|platform| {
                let empty = |value: &Value| value.as_str().is_some_and(str::is_empty);
                (platform["room"]["name"].as_str().is_some_and(|name| !name.is_empty())
                    && empty(&platform["room"]["picture"]))
                    || (platform["sender"]["name"].is_string() && empty(&platform["sender"]["picture"]))
            })
    }

    /// Fill each pane with the lines it shows, keeping its scroll: lines that came are appended, the
    /// ones that left the front are dropped, a line removed or added in between changes that place
    /// only, and lines changed in place (a deletion struck through, a tag) are measured again. Only a
    /// pane with nothing in common with before starts over at the newest line.
    fn sync_panes(&mut self, replaced: bool, cx: &mut Context<Self>) {
        let lines = &self.lines;
        let hover_pause = self.model["chat"]["hoverPause"] != false;
        for pane in &mut self.panes {
            let (mut at, mut seqs): (Vec<usize>, Vec<u64>) = lines
                .iter()
                .enumerate()
                .filter(|(_, line)| pane.platform.is_none_or(|platform| line["platform"] == platform))
                .map(|(at, line)| (at, line["seq"].as_u64().unwrap_or(0)))
                .unzip();
            // Paused: the lines newer than the ones shown wait (lines are in the order they came).
            pane.held = 0;
            if let Some(last) = pane.paused {
                let shown = seqs.partition_point(|seq| *seq <= last);
                pane.held = seqs.len() - shown;
                seqs.truncate(shown);
                at.truncate(shown);
            }
            if hover_pause && pane.hovered && pane.paused.is_none() && pane.seqs.is_empty() {
                pane.paused = seqs.last().copied();
            }
            let old = std::mem::replace(&mut pane.seqs, seqs);
            pane.at = at;
            let seqs = &pane.seqs;
            if old == *seqs {
                if replaced {
                    pane.scroller.update(cx, |scroller, cx| scroller.remeasure(cx));
                }
                continue;
            }
            let dropped = old
                .iter()
                .take_while(|seq| seqs.first().is_none_or(|first| *seq < first))
                .count();
            let rest = &old[dropped..];
            // Every line shown went (a clear, or more new lines than are kept): start over at the newest.
            if rest.is_empty() && !old.is_empty() {
                pane.scroller.update(cx, |scroller, cx| scroller.reset(seqs.len(), cx));
                continue;
            }
            if seqs.len() >= rest.len() && seqs[..rest.len()] == *rest {
                if dropped > 0 {
                    pane.scroller
                        .update(cx, |scroller, cx| scroller.splice(0..dropped, 0, cx));
                }
                let added = seqs.len() - rest.len();
                if added > 0 {
                    pane.scroller.update(cx, |scroller, cx| scroller.append(added, cx));
                }
            } else if let Some((range, count)) = change(rest, seqs) {
                pane.scroller.update(cx, |scroller, cx| {
                    if dropped > 0 {
                        scroller.splice(0..dropped, 0, cx);
                    }
                    scroller.splice(range, count, cx);
                });
            } else {
                pane.scroller.update(cx, |scroller, cx| scroller.reset(seqs.len(), cx));
                continue;
            }
            if replaced {
                pane.scroller.update(cx, |scroller, cx| scroller.remeasure(cx));
            }
        }
    }

    /// An append leaves every existing index and scroll measurement valid.
    fn append_panes(&mut self, start: usize, cx: &mut Context<Self>) {
        let hover_pause = self.model["chat"]["hoverPause"] != false;
        for pane in &mut self.panes {
            let before = pane.seqs.len();
            for (at, line) in self.lines.iter().enumerate().skip(start) {
                if pane.platform.is_some_and(|platform| line["platform"] != platform) {
                    continue;
                }
                let seq = line["seq"].as_u64().unwrap_or(0);
                if pane.paused.is_some_and(|last| seq > last) {
                    pane.held += 1;
                } else {
                    pane.at.push(at);
                    pane.seqs.push(seq);
                }
            }
            let added = pane.seqs.len() - before;
            if hover_pause && pane.hovered && pane.paused.is_none() && before == 0 {
                pane.paused = pane.seqs.last().copied();
            }
            if added > 0 {
                pane.scroller.update(cx, |scroller, cx| scroller.append(added, cx));
            }
        }
    }

    /// The mouse came over a pane or left it: one following the newest line holds still while it's
    /// there, so a line can be read and clicked in a busy chat, and catches up when it leaves.
    fn hover_pane(&mut self, pane: usize, hovered: bool, cx: &mut Context<Self>) {
        let Some(shown) = self.panes.get_mut(pane) else { return };
        shown.hovered = hovered;
        if hovered {
            // Off in the chat options: it goes on under the mouse too. An empty pane waits for its first
            // lines (`append_panes`), or it would hold them out of sight.
            let newest = shown.seqs.last().copied();
            shown.paused = newest
                .filter(|_| self.model["chat"]["hoverPause"] != false && shown.scroller.read(cx).is_following_tail());
            return;
        }
        if shown.paused.take().is_some() {
            let held = std::mem::take(&mut shown.held);
            if held > 0 {
                self.sync_panes(false, cx);
            }
            cx.notify();
        }
    }

    fn submit(&mut self, pane: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.pending_sends.values().any(|pending| pending.pane == Some(pane)) {
            return;
        }
        let Some(shown) = self.panes.get(pane) else { return };
        let text = shown.input.read(cx).value().trim().to_owned();
        if text.is_empty() {
            return;
        }
        let platform = shown.platform.unwrap_or("all");
        let input = shown.input.clone();
        let request = json!({"request": "StreamerzChat", "op": "send", "platform": platform, "text": text});
        self.send_message(Some(pane), text, request);
        input.update(cx, |input, cx| input.set_value("", window, cx));
        self.close_suggest(pane);
        cx.notify();
    }

    fn send_message(&mut self, pane: Option<usize>, text: String, mut request: Value) {
        let id = NEXT_REQUEST.fetch_add(1, Ordering::Relaxed);
        request["id"] = format!("chat:send:{id}").into();
        if let Some((seq, _, _)) = &self.reply {
            request["replySeq"] = (*seq).into();
        }
        self.pending_sends.insert(
            id,
            PendingSend {
                pane,
                text,
                reply: self.reply.take(),
            },
        );
        send(request);
    }

    /// Ask the core for the composer preview and matching commands, mentions or emotes.
    fn ask_suggest(&mut self, pane: usize, cx: &mut Context<Self>) {
        self.request_suggest(pane, false, cx);
    }

    fn draft(&self, pane: usize, cx: &App) -> Draft {
        let input = self.panes[pane].input.read(cx);
        Draft {
            pane,
            text: input.text().to_string(),
            cursor: input.cursor_position().character as usize,
        }
    }

    fn request_suggest(&mut self, pane: usize, tab: bool, cx: &mut Context<Self>) {
        let platform = self.panes[pane].platform.unwrap_or("all");
        let draft = self.draft(pane, cx);
        if self.emote_cycle.as_ref().is_some_and(|cycle| cycle.applied != draft) {
            self.emote_cycle = None;
        }
        if draft.text.is_empty() {
            if self.close_suggest(pane) {
                cx.notify();
            }
            return;
        }
        if self
            .suggest_request
            .as_ref()
            .is_some_and(|(_, pending, requested_tab)| pending == &draft && (*requested_tab || !tab))
            || self.suggest.as_ref().is_some_and(|open| open.draft == draft)
        {
            return;
        }
        if self.suggest.take().is_some() {
            cx.notify();
        }
        let id = NEXT_REQUEST.fetch_add(1, Ordering::Relaxed);
        send(
            json!({"request": "StreamerzChat", "op": "suggest", "platform": platform, "text": draft.text,
            "cursor": draft.cursor, "tab": tab, "id": format!("chat:suggest:{id}")}),
        );
        self.suggest_request = Some((id, draft, tab));
    }

    fn close_suggest(&mut self, pane: usize) -> bool {
        let cycle = self.emote_cycle.take_if(|cycle| cycle.applied.pane == pane).is_some();
        let pending = self
            .suggest_request
            .as_ref()
            .is_some_and(|(_, draft, _)| draft.pane == pane);
        if pending {
            self.suggest_request = None;
        }
        let open = self.suggest.as_ref().is_some_and(|open| open.draft.pane == pane);
        if open {
            self.suggest = None;
        }
        pending || open || cycle
    }

    /// Draw the emotes the core found in what is typed as pictures inside the box: each one is an inline
    /// token over its word, so the text (and what is sent) stays the same.
    fn inline_emotes(&mut self, pane: usize, parts: &[Value], window: &mut Window, cx: &mut Context<Self>) {
        let Some(shown) = self.panes.get(pane) else {
            return;
        };
        let input = shown.input.clone();
        let state = input.read(cx);
        let text = state.value().to_string();
        let selection = state.selected_range();
        let old: Vec<(Range<usize>, String)> = state
            .tokens()
            .iter()
            .map(|span| (span.range(), span.token().id().to_string()))
            .collect();
        let caret = selection.is_empty().then_some(selection.start);
        let Some(spans) = emote_spans(&text, parts, &old, caret) else {
            return;
        };
        if spans == old {
            return;
        }
        let mut content = InputContent::new(text.clone());
        for (range, id) in spans {
            let Some(slice) = text.get(range.clone()) else {
                return;
            };
            let token = InlineToken::new(id, slice.to_owned());
            match content.with_token(range, token) {
                Ok(next) => content = next,
                Err(_) => return,
            }
        }
        input.update(cx, |input, cx| {
            if input.marked_text_range(window, cx).is_some() {
                return;
            }
            input.set_value(content, window, cx);
            input.set_selected_range(selection, cx);
        });
    }

    /// Put the picked row in the box: a name replaces the word being typed, a command is the whole text.
    fn complete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = self.suggest.take() else { return };
        if open.draft.matches(self.panes[open.draft.pane].input.read(cx)) {
            self.insert_suggestion(&open, window, cx);
        }
        cx.notify();
    }

    fn insert_suggestion(&mut self, open: &Suggest, window: &mut Window, cx: &mut Context<Self>) {
        let Some(row) = open.rows.get(open.at) else { return };
        let Some(shown) = self.panes.get(open.draft.pane) else {
            return;
        };
        let fill = row["fill"].as_str().unwrap_or_default().to_owned();
        let more = row["more"] == true;
        let input = shown.input.clone();
        let cursor = open.draft.cursor;
        let chars: Vec<char> = open.draft.text.chars().collect();
        let cursor = cursor.min(chars.len());
        let (new, at) = if open.mention || open.emote_end.is_some() {
            let before: String = chars[..open.start.min(cursor)].iter().collect();
            let end = open.emote_end.unwrap_or(cursor).clamp(cursor, chars.len());
            let after: String = chars[end..].iter().collect();
            let inserted = before.chars().count() + fill.chars().count() + 1;
            if open.emote_end.is_some() && after.starts_with(char::is_whitespace) {
                (format!("{before}{fill}{after}"), inserted)
            } else {
                (format!("{before}{fill} {after}"), inserted)
            }
        } else {
            let done = if more { format!("{fill} ") } else { fill };
            let length = done.chars().count();
            (done, length)
        };
        input.update(cx, |input, cx| {
            input.set_value(new, window, cx);
            input.set_cursor_position(
                gpui_kit::component::input::Position {
                    line: 0,
                    character: at as u32,
                },
                window,
                cx,
            );
        });
        self.ask_suggest(open.draft.pane, cx);
        cx.notify();
    }

    fn cycle_emote(&mut self, choices: Suggest, window: &mut Window, cx: &mut Context<Self>) {
        let pane = choices.draft.pane;
        self.insert_suggestion(&choices, window, cx);
        self.emote_cycle = Some(EmoteCycle {
            choices,
            applied: self.draft(pane, cx),
        });
    }

    /// Keys while the list is up: the arrows pick, Tab finishes, Escape closes, and Enter finishes a
    /// command that is not typed in full (a finished one is sent).
    fn suggest_key(&mut self, pane: usize, stroke: &Keystroke, window: &mut Window, cx: &mut Context<Self>) {
        let key = stroke.key.as_str();
        if key == "escape" {
            if self.close_suggest(pane) {
                cx.stop_propagation();
                cx.notify();
            }
            return;
        }
        if key == "tab"
            && (stroke.modifiers.shift || stroke.modifiers.control || stroke.modifiers.alt || stroke.modifiers.platform)
        {
            return;
        }
        if key == "tab"
            && !self
                .suggest
                .as_ref()
                .is_some_and(|open| open.draft.pane == pane && open.draft.matches(self.panes[pane].input.read(cx)))
        {
            if let Some(mut cycle) = self
                .emote_cycle
                .take_if(|cycle| cycle.applied.pane == pane && cycle.applied.matches(self.panes[pane].input.read(cx)))
            {
                cycle.choices.at = (cycle.choices.at + 1) % cycle.choices.rows.len();
                self.cycle_emote(cycle.choices, window, cx);
            } else {
                let draft = self.draft(pane, cx);
                let end = draft
                    .text
                    .char_indices()
                    .nth(draft.cursor)
                    .map_or(draft.text.len(), |(at, _)| at);
                let word = draft.text[..end].rsplit(char::is_whitespace).next().unwrap_or_default();
                if word.chars().count() < 2
                    || !word.chars().any(char::is_alphabetic)
                    || !word.chars().all(|ch| ch.is_alphanumeric() || ch == '_')
                {
                    return;
                }
                self.request_suggest(pane, true, cx);
            }
            cx.stop_propagation();
            return;
        }
        let Some(open) = self.suggest.as_mut().filter(|open| open.draft.pane == pane) else {
            return;
        };
        if !open.draft.matches(self.panes[pane].input.read(cx)) {
            self.suggest = None;
            cx.notify();
            return;
        }
        let count = open.rows.len().max(1);
        match key {
            "down" => open.at = (open.at + 1) % count,
            "up" => open.at = (open.at + count - 1) % count,
            "tab" => self.complete(window, cx),
            "enter" => {
                let sendable = open
                    .rows
                    .get(open.at)
                    .is_some_and(|row| row["fill"] == open.draft.text.as_str() && row["more"] != true);
                if sendable {
                    self.suggest = None;
                    return;
                }
                self.complete(window, cx);
            }
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    /// "Message all" (or a reply when all the chats show together): one box that sends to every chat.
    fn submit_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.pending_sends.values().any(|pending| pending.pane.is_none()) {
            return;
        }
        let text = self.all_input.read(cx).value().trim().to_owned();
        if text.is_empty() {
            return;
        }
        let targets: Vec<&str> = self.selected_message_targets().collect();
        if targets.is_empty() {
            return;
        }
        let request = json!({
            "request": "StreamerzChat",
            "op": "send",
            "platform": "all",
            "text": text,
            "targets": targets,
            "use_bot": self.all_bot,
            "fallback": self.all_fallback,
        });
        self.send_message(None, text, request);
        self.all_input.update(cx, |input, cx| input.set_value("", window, cx));
        window.close_dialog(cx);
        cx.notify();
    }

    fn message_platforms(&self) -> impl Iterator<Item = &Value> {
        let chat = &self.model["chat"];
        chat["platforms"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(move |platform| chat["historyDisabled"] != true && platform["send"] == true)
    }

    fn selected_message_targets(&self) -> impl Iterator<Item = &str> {
        self.message_platforms()
            .filter_map(|platform| platform["id"].as_str())
            .filter(|id| self.all_targets.contains(*id))
    }

    /// The Message all box in a dialog, for a reply or for every chat at once.
    fn message_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let title = self.texts()["messageAll"].as_str().unwrap_or_default().to_owned();
        let send_label = self.texts()["send"].as_str().unwrap_or_default().to_owned();
        let reply = self.reply.clone();
        let input = self.all_input.clone();
        let owner = cx.entity().downgrade();
        input.update(cx, |input, cx| input.focus(window, cx));
        window.open_dialog(cx, move |dialog, window, cx| {
            let owner = owner.clone();
            let theme = cx.theme().clone();
            let (texts, platforms, all_targets, all_bot, all_fallback, can_send) = owner
                .upgrade()
                .map(|o| {
                    let v = o.read(cx);
                    (
                        v.texts().clone(),
                        v.model["chat"]["platforms"].as_array().cloned().unwrap_or_default(),
                        v.all_targets.clone(),
                        v.all_bot,
                        v.all_fallback,
                        v.selected_message_targets().next().is_some(),
                    )
                })
                .unwrap_or_default();
            let plat_checks = platforms.iter().map(|p| {
                let id = p["id"].as_str().unwrap_or_default().to_owned();
                let name = p["name"].as_str().unwrap_or_default().to_owned();
                let sends = p["send"] == true;
                let tip = p["tip"].as_str().unwrap_or_default().to_owned();
                let checked = all_targets.contains(&id);
                let owner = owner.clone();
                let target_id = id.clone();
                let mut wrap = div()
                    .id(SharedString::from(format!("msg-all-wrap-{id}")))
                    .flex()
                    .items_center()
                    .gap(px(SPACE_XS));
                if !tip.is_empty() {
                    let tip = tip.clone();
                    wrap = wrap.tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx));
                }
                wrap.child(
                    Checkbox::new(SharedString::from(format!("msg-all-plat-{id}")))
                        .small()
                        .label(name)
                        .checked(checked)
                        .disabled(!sends)
                        .on_click(move |checked, _, cx| {
                            let target_id = target_id.clone();
                            let is_checked = *checked;
                            let _ = owner.update(cx, |view, cx| {
                                if is_checked {
                                    view.all_targets.insert(target_id);
                                } else {
                                    view.all_targets.remove(&target_id);
                                }
                                cx.notify();
                            });
                        }),
                )
            });
            let owner_role = owner.clone();
            let owner_fb = owner.clone();
            let send_owner = owner.clone();
            let buttons = div()
                .flex()
                .gap(px(SPACE_SM))
                .child(
                    Button::new("message-all-cancel")
                        .label(crate::i18n::tr("dialogs.cancel").to_owned())
                        .on_click(|_, window, cx| crate::controls::dialog::dismiss(window, cx)),
                )
                .child(
                    Button::new("message-all-send")
                        .primary()
                        .disabled(!can_send)
                        .icon(Icon::empty().path("icons/send.svg"))
                        .label(send_label.clone())
                        .on_click(move |_, window, cx| {
                            let _ = send_owner.update(cx, |view, cx| view.submit_all(window, cx));
                        }),
                );
            let footer = crate::controls::dialog::footer(None, buttons, cx);
            crate::controls::dialog::shell(dialog, title.clone(), 520., window, cx)
                .footer(footer)
                .child(crate::controls::dialog::body(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(SPACE_MD))
                        .when_some(reply.clone(), |column, (_, who, said)| {
                            column.child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(SPACE_XS))
                                    .caption()
                                    .text_color(theme.muted_foreground)
                                    .child({
                                        let rep = format!("@{who}: {said}");
                                        let rep_tip = rep.clone();
                                        div().id("reply-preview").min_w_0().truncate().child(rep).when(
                                            !rep_tip.is_empty(),
                                            |el| {
                                                el.tooltip(move |window, cx| {
                                                    Tooltip::new(rep_tip.clone()).build(window, cx)
                                                })
                                            },
                                        )
                                    }),
                            )
                        })
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap(px(SPACE_MD))
                                .children(plat_checks),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(SPACE_SM))
                                .child(
                                    Checkbox::new("msg-all-bot")
                                        .small()
                                        .label(texts["sendAs"].as_str().unwrap_or("Bot").to_owned())
                                        .checked(all_bot)
                                        .on_click(move |checked, _, cx| {
                                            let is_checked = *checked;
                                            let _ = owner_role.update(cx, |view, cx| {
                                                view.all_bot = is_checked;
                                                cx.notify();
                                            });
                                        }),
                                )
                                .child(
                                    Checkbox::new("msg-all-fallback")
                                        .small()
                                        .label(texts["fallback"].as_str().unwrap_or("Fallback").to_owned())
                                        .checked(all_fallback)
                                        .on_click(move |checked, _, cx| {
                                            let is_checked = *checked;
                                            let _ = owner_fb.update(cx, |view, cx| {
                                                view.all_fallback = is_checked;
                                                cx.notify();
                                            });
                                        }),
                                ),
                        )
                        .child(Input::new(&input).small()),
                ))
        });
    }

    /// An answer to one of this page's requests (ids `chat:...`).
    pub fn apply(&mut self, operation: &str, value: Value, window: &mut Window, cx: &mut Context<Self>) {
        let failed = value["status"] == "error";
        let err = crate::error::StreamerzError::from_response(&value);
        match operation {
            "read" => {
                if failed {
                    if let Some(err) = &err {
                        super::notice::raise(err, window, cx);
                    }
                    self.finish_read(cx);
                    cx.notify();
                } else {
                    self.update_model(value, window, cx);
                }
            }
            _ if operation.starts_with("read:") => {
                let Ok(token) = operation["read:".len()..].parse::<u64>() else {
                    return;
                };
                if token != self.read_token {
                    return;
                }
                if failed {
                    if let Some(err) = &err {
                        super::notice::raise(err, window, cx);
                    }
                    self.finish_read(cx);
                    cx.notify();
                } else {
                    self.update_model(value, window, cx);
                }
            }
            "images" => {
                let open_card = self.card.as_ref().map(|open| open.read(cx).card.clone());
                let lines = &self.lines;
                let suggestions = self.suggest.as_ref();
                self.images.apply(&value, || {
                    let mut keep = HashSet::new();
                    for line in lines {
                        for_each_line_url(line, |url| {
                            keep.insert(url.to_owned());
                        });
                    }
                    if let Some(card) = &open_card {
                        keep.extend(Self::card_urls(card));
                    }
                    if let Some(open) = suggestions {
                        keep.extend(
                            open.rows
                                .iter()
                                .filter_map(|row| row["url"].as_str().map(str::to_owned)),
                        );
                    }
                    keep
                });
                // What the core is still fetching comes with the images topic.
                if let Some(open) = self.card.clone() {
                    let images = self.card_images(&open.read(cx).card);
                    open.update(cx, |open, cx| {
                        open.images = images;
                        cx.notify();
                    });
                }
                cx.notify();
            }
            "card" => {
                if failed {
                    if let Some(err) = &err {
                        super::notice::raise(err, window, cx);
                    }
                } else {
                    self.show_card(value["card"].clone(), window, cx);
                }
                cx.notify();
            }
            "options" | "floating" => {
                if !failed {
                    let sections = cx.new(|cx| Sections::new(value, "chat:opt".into(), window, cx));
                    self.options = Some(sections.clone());
                    let owner = cx.entity().downgrade();
                    let title = if operation == "floating" {
                        crate::i18n::tr("floating.title").to_owned()
                    } else {
                        self.texts()["options"].as_str().unwrap_or_default().to_owned()
                    };
                    window.open_dialog(cx, move |dialog, window, cx| {
                        let owner = owner.clone();
                        let close = crate::controls::dialog::close_footer(cx);
                        crate::controls::dialog::shell(dialog, title.clone(), 560., window, cx)
                            .child(crate::controls::dialog::body(
                                div()
                                    .id("chat-options")
                                    .max_h(px(crate::controls::dialog::fit_height(180., 160., 560., window)))
                                    .overflow_y_scroll()
                                    .pr(px(SPACE_SM))
                                    .child(sections.clone()),
                            ))
                            .footer(close)
                            .on_cancel(move |_, _, cx| {
                                let _ = owner.update(cx, |view, _| view.options = None);
                                true
                            })
                    });
                }
            }
            "optread" => {
                if let Some(options) = self.options.clone().filter(|_| !failed) {
                    options.update(cx, |options, cx| options.update_model(value, window, cx));
                }
            }
            _ if operation.starts_with("opt:") => {
                if let Some(options) = self.options.clone() {
                    if options.update(cx, |options, cx| {
                        options.apply(&operation["opt:".len()..], value, window, cx)
                    }) {
                        send(
                            json!({"request": "StreamerzCoreView", "domain": options.read(cx).domain(), "id": "chat:optread"}),
                        );
                    }
                }
                self.refresh();
            }
            "emotes" => {
                if let Some(picker) = self.picker.clone() {
                    picker.update(cx, |picker, cx| picker.apply(value, cx));
                }
            }
            "emoteimages" => {
                if let Some(picker) = self.picker.clone() {
                    picker.update(cx, |picker, cx| picker.images(&value, cx));
                }
            }
            _ if operation.starts_with("suggest:") => {
                let Ok(id) = operation["suggest:".len()..].parse::<u64>() else {
                    return;
                };
                let Some((_, draft, tab)) = self.suggest_request.take_if(|(pending, _, _)| *pending == id) else {
                    return;
                };
                let input = self.panes[draft.pane].input.read(cx);
                if failed || !draft.matches(input) || (tab && !input.focus_handle(cx).is_focused(window)) {
                    return;
                }
                if tab && value["suggest"]["rows"].as_array().is_none_or(Vec::is_empty) {
                    window.focus_next(cx);
                    return;
                }
                let found = &value["suggest"];
                let rows = found["rows"].as_array().cloned().unwrap_or_default();
                if !tab {
                    // Draw emotes already typed in the box and thumbnails for the open popup.
                    let parts = value["preview"].as_array().map_or(&[][..], Vec::as_slice);
                    self.images.want_all(parts.iter().filter_map(|part| part["u"].as_str()));
                    self.images.want_all(rows.iter().filter_map(|row| row["url"].as_str()));
                    self.images.ask();
                    self.inline_emotes(draft.pane, parts, window, cx);
                }
                let open = (!rows.is_empty()).then(|| Suggest {
                    draft,
                    mention: found["mention"] == true,
                    emote_end: found["end"].as_u64().map(|end| end as usize),
                    header: found["header"].as_str().unwrap_or_default().to_owned(),
                    start: found["start"].as_u64().unwrap_or(0) as usize,
                    at: 0,
                    rows,
                });
                if tab {
                    if let Some(open) = open {
                        self.cycle_emote(open, window, cx);
                    }
                } else {
                    self.suggest = open;
                }
                cx.notify();
            }
            "card-act" => {
                // A group changed: draw the card again with what the core has now.
                if let Some(open) = self.card.clone() {
                    let seq = open.read(cx).card["seq"].clone();
                    send(
                        json!({"request": "StreamerzChat", "op": "card", "seq": seq, "lookup": true, "id": "chat:card"}),
                    );
                }
            }
            "history" => {
                if let Some(err) = err.as_ref().filter(|_| failed) {
                    super::notice::raise(err, window, cx);
                }
                self.refresh();
                cx.notify();
            }
            _ if operation.starts_with("send:") => {
                let Some(pending) = operation["send:".len()..]
                    .parse::<u64>()
                    .ok()
                    .and_then(|id| self.pending_sends.remove(&id))
                else {
                    return;
                };
                if failed {
                    if let Some(err) = &err {
                        super::notice::raise(err, window, cx);
                    }
                    self.notice = None;
                    let input = pending.pane.map_or(&self.all_input, |index| &self.panes[index].input);
                    if input.read(cx).value().is_empty() {
                        input.update(cx, |input, cx| input.set_value(pending.text, window, cx));
                    }
                    if self.reply.is_none() {
                        self.reply = pending.reply;
                    }
                } else {
                    self.notice = value["notice"]
                        .as_str()
                        .filter(|text| !text.is_empty())
                        .map(str::to_owned);
                }
                cx.notify();
            }
            "clear" => {
                if let Some(err) = err.as_ref().filter(|_| failed) {
                    super::notice::raise(err, window, cx);
                }
                if !failed {
                    self.notice = None;
                }
                cx.notify();
            }
            "act" | "mode" | "quick" | "show" | "view" | "held" | "browser_setup" | "favorite" | "sender"
            | "card-open" | "prefetch" | "reconnect" => {
                if let Some(err) = err.as_ref().filter(|_| failed) {
                    super::notice::raise(err, window, cx);
                }
                cx.notify();
            }
            _ => {}
        }
    }

    pub(super) fn card_urls(card: &Value) -> Vec<String> {
        let mut urls: Vec<String> = [card["picture"].as_str(), card["banner"].as_str()]
            .into_iter()
            .flatten()
            .chain(
                card["badges"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|badge| badge["url"].as_str()),
            )
            .map(str::to_owned)
            .collect();
        for line in card["messages"].as_array().into_iter().flatten() {
            for_each_line_url(line, |url| urls.push(url.to_owned()));
        }
        urls.retain(|url| !url.is_empty());
        urls
    }

    /// The pictures of a card that the page already has.
    fn card_images(&self, card: &Value) -> HashMap<String, PathBuf> {
        Self::card_urls(card)
            .into_iter()
            .filter_map(|url| self.images.files().get(&url).map(|file| (url.clone(), file.clone())))
            .collect()
    }

    /// Ask for the pictures a card needs and the page does not have.
    fn want_card(&mut self, card: &Value) {
        let urls = Self::card_urls(card);
        self.images.want_all(urls.iter().map(String::as_str));
        self.images.ask();
    }

    /// Open the card, or fill the open one with what came after. A card still waiting for the platform asks
    /// again in a moment.
    fn show_card(&mut self, card: Value, window: &mut Window, cx: &mut Context<Self>) {
        self.want_card(&card);
        let images = self.card_images(&card);
        if let Some(open) = self.card.clone() {
            if open.read(cx).card["id"] == card["id"] {
                let again = card["pending"] == true;
                open.update(cx, |open, cx| {
                    open.card = card;
                    open.images = images;
                    cx.notify();
                });
                if again {
                    self.ask_card_later(cx);
                }
                return;
            } else {
                let again = card["pending"] == true;
                let seq = card["seq"].clone();
                open.update(cx, |open, cx| {
                    open.card = card;
                    open.images = images;
                    open.details = false;
                    cx.notify();
                });
                if again {
                    self.ask_card_later(cx);
                }
                send(json!({"request": "StreamerzChat", "op": "card", "seq": seq, "lookup": true, "id": "chat:card"}));
                return;
            }
        }
        if card["loading"] != true {
            return;
        }
        let seq = card["seq"].clone();
        let owner = cx.entity().downgrade();
        let body = cx.new(|_| CardView {
            owner: owner.clone(),
            card,
            images,
            details: false,
        });
        self.card = Some(body.clone());
        window.open_dialog(cx, move |dialog, window, _| {
            let owner_close = owner.clone();
            let owner_cancel = owner.clone();
            dialog
                .centered()
                .overflow_hidden()
                .close_button(false)
                .pt(px(0.))
                .pb(px(0.))
                .pl(px(0.))
                .pr(px(0.))
                .width(px(crate::controls::dialog::fit_width(520., window)))
                .child(body.clone())
                .on_cancel(move |_, _, cx| {
                    let _ = owner_cancel.update(cx, |view, _| view.card = None);
                    true
                })
                .on_close(move |_, _, cx| {
                    let _ = owner_close.update(cx, |view, _| view.card = None);
                })
        });
        send(json!({"request": "StreamerzChat", "op": "card", "seq": seq, "lookup": true, "id": "chat:card"}));
    }

    /// The platform has not finished: ask what it has said since, in a moment.
    fn ask_card_later(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(std::time::Duration::from_millis(350)).await;
            let _ = this.update(cx, |view, cx| {
                if let Some(open) = view.card.clone() {
                    let seq = open.read(cx).card["seq"].clone();
                    send(json!({"request": "StreamerzChat", "op": "card", "seq": seq, "lookup": true, "id": "chat:card"}));
                }
            });
        })
        .detach();
    }

    fn texts(&self) -> &Value {
        &self.model["chat"]["texts"]
    }
}

/// The open user card: the page updates it when the platform's facts arrive.
struct CardView {
    owner: WeakEntity<ChatView>,
    card: Value,
    images: HashMap<String, PathBuf>,
    /// The box shows what actions get for them, not what they said.
    details: bool,
}
type CardClose = Option<Rc<dyn Fn(&mut Window, &mut App)>>;

impl Render for CardView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity();
        let toggle = move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
            this.update(cx, |view, cx| {
                view.details = !view.details;
                cx.notify();
            });
        };
        let owner = self.owner.clone();
        let on_close = Rc::new(move |window: &mut Window, cx: &mut App| {
            window.close_dialog(cx);
            let _ = owner.update(cx, |view, _| view.card = None);
        });
        card_body(
            "chat",
            &self.card,
            &self.images,
            self.details,
            toggle,
            Some(on_close),
            cx,
        )
    }
}

/// A picture of the core's cache at `height`, as wide as its own proportions make it (a wide emote stays
/// wide, a tall one tall), or an empty box of the same height while it is on its way.
/// Where the emotes of what is typed go: `parts` is the core's split of `text` (its words and emotes, in
/// order), `old` the pictures the box shows now (range, picture URL) and `caret` where the caret is.
/// A word still being typed at the caret waits until it ends, a picture the box has keeps its own, and
/// one the core does not know (picked from the list) stays while it is a word of its own. `None` when
/// the parts are not of this text.
fn emote_spans(
    text: &str,
    parts: &[Value],
    old: &[(Range<usize>, String)],
    caret: Option<usize>,
) -> Option<Vec<(Range<usize>, String)>> {
    let mut spans: Vec<(Range<usize>, String)> = Vec::new();
    let mut at = 0usize;
    for part in parts {
        if let Some(plain) = part["t"].as_str() {
            let end = at.checked_add(plain.len())?;
            if text.get(at..end) != Some(plain) {
                return None;
            }
            at = end;
            continue;
        }
        let name = part["e"].as_str()?;
        let end = at.checked_add(name.len())?;
        let range = at..end;
        at = end;
        if text.get(range.clone()) != Some(name) {
            return None;
        }
        let Some(url) = part["u"].as_str().filter(|url| !url.is_empty()) else {
            continue;
        };
        match old.iter().find(|(had, _)| *had == range) {
            Some((_, id)) => spans.push((range, id.clone())),
            None if caret == Some(range.end) => {}
            None => spans.push((range, url.to_owned())),
        }
    }
    if !parts.is_empty() && at != text.len() {
        return None;
    }
    for (range, id) in old {
        if range.start >= range.end || text.get(range.clone()).is_none() {
            continue;
        }
        let Some(before) = text.get(..range.start) else {
            continue;
        };
        let Some(after) = text.get(range.end..) else {
            continue;
        };
        let alone =
            before.chars().next_back().is_none_or(|c| c == ' ') && after.chars().next().is_none_or(|c| c == ' ');
        let taken = spans
            .iter()
            .any(|(span, _)| span.start < range.end && range.start < span.end);
        if alone && !taken {
            spans.push((range.clone(), id.clone()));
        }
    }
    spans.sort_by_key(|(range, _)| range.start);
    Some(spans)
}

/// Put a picked emote at the caret as one picture in the text, with a space on each side.
fn put_emote(input: &mut InputState, name: &str, url: &str, window: &mut Window, cx: &mut Context<InputState>) {
    let start = input.selected_range().start;
    if input
        .value()
        .get(..start)
        .and_then(|before| before.chars().next_back())
        .is_some_and(|c| c != ' ')
    {
        input.replace(" ", window, cx);
    }
    let token = InlineToken::new(url.to_owned(), name.to_owned());
    if url.is_empty() || input.replace_with_token(token, window, cx).is_err() {
        input.replace(name.to_owned(), window, cx);
    }
    let caret = input.cursor();
    if input.value().get(caret..).is_some_and(|after| after.starts_with(' ')) {
        input.set_selected_range(caret + 1..caret + 1, cx);
    } else {
        input.insert(" ", window, cx);
    }
}

/// An emote in the send box: its picture as tall as the line (its name until the picture is here).
fn emote_token(token: &InlineTokenContext, owner: &WeakEntity<ChatView>, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let file = owner
        .upgrade()
        .and_then(|view| view.read(cx).images.get(token.token().id().as_ref()).cloned());
    let height = token.line_height();
    div()
        .flex()
        .items_center()
        .h(height)
        .max_w(token.available_width())
        .rounded(theme.radius)
        .when(token.is_selected(), |shown| shown.bg(theme.selection))
        .when(token.is_disabled(), |shown| shown.opacity(0.5))
        .child(match file {
            Some(file) => super::picture::picture(file, height).into_any_element(),
            None => div().child(token.token().label().clone()).into_any_element(),
        })
        .into_any_element()
}

/// A picture `height` tall and `ratio` times as wide, its place while it is on its way, or nothing when it won't
/// come.
fn picture(art: Art, height: f32, ratio: f32, cx: &App) -> Option<AnyElement> {
    match art {
        Art::File(file) => Some(
            super::picture::picture(file.clone(), px(height))
                .ratio(ratio)
                .into_any_element(),
        ),
        Art::Waiting => Some(super::picture::placeholder(px(height * ratio), px(height), cx).into_any_element()),
        Art::Gone => None,
    }
}

fn color(hex: &str, fallback: Hsla) -> Hsla {
    u32::from_str_radix(hex.trim_start_matches('#'), 16)
        .ok()
        .filter(|_| hex.trim_start_matches('#').len() == 6)
        .map_or(fallback, |value| rgb(value).into())
}

fn brand_color(platform: &str) -> Hsla {
    match platform {
        "twitch" => rgb(0x9146ff).into(),
        "youtube" => rgb(0xff0033).into(),
        "kick" => rgb(0x53fc18).into(),
        "tiktok" => rgb(0x25f4ee).into(),
        _ => rgb(0x888888).into(),
    }
}

fn quick_menu(mut menu: PopupMenu, actions: &Value, target: &Value) -> PopupMenu {
    for action in actions.as_array().into_iter().flatten() {
        let (Some(id), Some(name)) = (action["id"].as_str(), action["name"].as_str()) else {
            continue;
        };
        let mut request = target.clone();
        request["request"] = "StreamerzChat".into();
        request["op"] = "quick".into();
        request["actionId"] = id.into();
        request["id"] = "chat:quick".into();
        menu = menu.item(PopupMenuItem::new(name.to_owned()).on_click(move |_, _, _| send(request.clone())));
    }
    menu
}

fn quick_button(id: impl Into<ElementId>, actions: Value, target: Value) -> impl IntoElement {
    let label = crate::i18n::tr("chat.quick_actions");
    Button::new(id)
        .small()
        .h(px(CONTROL_HEIGHT))
        .icon(Icon::empty().path("icons/zap.svg"))
        .tooltip(label)
        .accessibility_label(label)
        .dropdown_menu(move |menu, _, _| quick_menu(menu, &actions, &target))
}

fn has_quick_actions(actions: &Value) -> bool {
    actions.as_array().is_some_and(|actions| !actions.is_empty())
}

/// The user card as the platforms draw theirs: the banner with their picture, name and account age, their
/// badges and groups, what the platform says, what they said, and what we may do to them.
pub(super) fn card_body(
    route: &str,
    card: &Value,
    images: &HashMap<String, PathBuf>,
    details: bool,
    toggle: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    on_close: CardClose,
    cx: &mut App,
) -> impl IntoElement {
    let theme = cx.theme().clone();
    let muted = theme.muted_foreground;
    let seq = card["seq"].as_u64().unwrap_or(0);
    let id = card["id"].as_str().unwrap_or_default().to_owned();
    let label = |key: &str| card["labels"][key].as_str().unwrap_or_default().to_owned();
    let on_banner: Hsla = rgb(0xe4e4e7).into();
    // The banner: their picture behind a dim layer, with the face, the name and when the account began.
    let file = |key: &str| match art(images, card[key].as_str()) {
        Art::File(file) => Some(file),
        _ => None,
    };
    let face = file("picture");
    let behind = file("banner");
    // Its room is kept while it is on its way.
    let pictured = !matches!(art(images, card["banner"].as_str()), Art::Gone);
    // With no banner of their own the band is only as tall as the face needs (no empty stripe).
    let mut banner = div()
        .relative()
        .h(px(if pictured { 130. } else { 96. }))
        .w_full()
        .flex_shrink_0()
        .overflow_hidden()
        .rounded_t(theme.radius_lg)
        .bg(theme.muted);
    if let Some(file) = behind {
        banner = banner.child(
            img(file.clone())
                .id("card-banner")
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .object_fit(ObjectFit::Cover),
        );
    }
    banner = banner
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .bg(rgb(0x000000).opacity(0.45)),
        )
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .flex()
                .items_center()
                .gap(px(SPACE_MD))
                .px(px(SPACE_LG))
                .child(match face {
                    Some(file) => {
                        let fallback = move || {
                            div()
                                .size(px(66.))
                                .flex_shrink_0()
                                .rounded_full()
                                .flex()
                                .items_center()
                                .justify_center()
                                .bg(rgb(0x000000).opacity(0.35))
                                .child(
                                    Icon::empty()
                                        .path("icons/circle-user-round.svg")
                                        .size(px(40.))
                                        .text_color(on_banner),
                                )
                                .into_any_element()
                        };
                        img(file.clone())
                            .id("card-picture")
                            .size(px(66.))
                            .rounded_full()
                            .flex_shrink_0()
                            .object_fit(ObjectFit::Cover)
                            .with_fallback(fallback)
                            .into_any_element()
                    }
                    None => div()
                        .size(px(66.))
                        .flex_shrink_0()
                        .rounded_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(rgb(0x000000).opacity(0.35))
                        .child(
                            Icon::empty()
                                .path("icons/circle-user-round.svg")
                                .size(px(40.))
                                .text_color(on_banner),
                        )
                        .into_any_element(),
                })
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(SPACE_XS))
                        .min_w_0()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(SPACE_SM))
                                .child(
                                    img(format!("brands/{}.svg", card["platform"].as_str().unwrap_or("twitch")))
                                        .id("card-platform")
                                        .size(px(22.))
                                        .flex_shrink_0(),
                                )
                                .child(
                                    div()
                                        .font_weight(FontWeight::BOLD)
                                        .text_size(px(22.))
                                        .text_color(rgb(0xffffff))
                                        .truncate()
                                        .child(card["user"].as_str().unwrap_or_default().to_owned()),
                                ),
                        )
                        .when_some(
                            card["handle"].as_str().filter(|text| !text.is_empty()),
                            |column, handle| {
                                column.child(div().text_color(on_banner).truncate().child(handle.to_owned()))
                            },
                        )
                        .when_some(
                            card["createdText"].as_str().filter(|text| !text.is_empty()),
                            |column, text| {
                                column.child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(SPACE_XS))
                                        .text_color(on_banner)
                                        .child(Icon::empty().path("icons/calendar.svg").size(px(14.)))
                                        .child(text.to_owned()),
                                )
                            },
                        ),
                ),
        )
        .child(
            div()
                .absolute()
                .top(px(SPACE_SM))
                .right(px(SPACE_SM))
                .flex()
                .gap(px(SPACE_XS))
                .child(
                    Button::new("card-profile")
                        .small()
                        .ghost()
                        .icon(Icon::empty().path("icons/external-link.svg"))
                        .tooltip(label("profile"))
                        .accessibility_label(label("profile"))
                        .on_click({
                            let (id, route) = (id.clone(), route.to_owned());
                            move |_, _, _| {
                                send(json!({"request": "StreamerzCoreAction", "domain": "community",
                                    "action": "open_profile", "itemId": id, "id": &format!("{route}:card-open")}))
                            }
                        }),
                )
                .child(
                    Button::new("card-close")
                        .small()
                        .ghost()
                        .icon(Icon::empty().path("icons/x.svg"))
                        .tooltip(label("close"))
                        .accessibility_label(label("close"))
                        .on_click({
                            let on_close = on_close.clone();
                            move |_, window, cx| {
                                if let Some(close) = &on_close {
                                    close(window, cx);
                                } else {
                                    window.close_dialog(cx);
                                }
                            }
                        }),
                ),
        );
    // Their badges, and the groups they are in.
    let mut badges = div()
        .flex()
        .items_center()
        .gap(px(SPACE_XS))
        .min_h(px(HEADER_ROW_HEIGHT));
    for (badge_at, badge) in card["badges"].as_array().into_iter().flatten().enumerate() {
        let label = badge["label"].as_str().unwrap_or_default().to_owned();
        badges = badges.child(
            div()
                .id(("card-badge", badge_at))
                .flex_shrink_0()
                .child(badge_icon(badge, images, 22., cx))
                .tooltip(move |window, cx| Tooltip::new(label.clone()).build(window, cx)),
        );
    }
    let groups = card["groups"].as_array().cloned().unwrap_or_default();
    let named: Vec<String> = groups
        .iter()
        .filter(|group| group["member"] == true)
        .filter_map(|group| group["name"].as_str().map(str::to_owned))
        .collect();
    let in_groups = if named.is_empty() {
        card["noGroups"].as_str().unwrap_or_default().to_owned()
    } else {
        named.join(", ")
    };
    let (groups_label, groups_tip) = (
        card["groupsLabel"].as_str().unwrap_or_default().to_owned(),
        card["groupsTip"].as_str().unwrap_or_default().to_owned(),
    );
    let groups_menu = groups.clone();
    let group_row = div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(SPACE_SM))
        .child(div().min_w_0().truncate().text_color(muted).child(in_groups))
        .when(!groups.is_empty(), |row| {
            row.child(
                Button::new("card-groups")
                    .small()
                    .icon(Icon::empty().path("icons/users.svg"))
                    .label(groups_label.clone())
                    .tooltip(groups_tip.clone())
                    .dropdown_menu({
                        let (id, route) = (id.clone(), route.to_owned());
                        move |mut menu, _, _| {
                            for group in &groups_menu {
                                let route = route.clone();
                                let item = format!("{id}|{}", group["id"].as_str().unwrap_or_default());
                                menu = menu.item(
                                    PopupMenuItem::new(group["name"].as_str().unwrap_or_default().to_owned())
                                        .checked(group["member"] == true)
                                        .on_click(move |_, _, _| {
                                            send(json!({"request": "StreamerzCoreAction", "domain": "community",
                                                "action": "card_group", "itemId": item, "id": format!("{route}:card-act")}))
                                        }),
                                );
                            }
                            menu
                        }
                    }),
            )
        });
    // What the platform says, as a framed table.
    let mut facts = div()
        .flex()
        .flex_col()
        .rounded(theme.radius)
        .border_1()
        .border_color(theme.border)
        .bg(theme.table)
        .px(px(SPACE_MD))
        .py(px(SPACE_XS));
    let list = card["facts"].as_array().cloned().unwrap_or_default();
    for fact in &list {
        facts = facts.child(
            div()
                .flex()
                .gap(px(SPACE_SM))
                .h(px(CONTROL_HEIGHT))
                .items_center()
                .child(
                    div()
                        .w(px(200.))
                        .flex_shrink_0()
                        .child(fact["label"].as_str().unwrap_or_default().to_owned()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .child(fact["value"].as_str().unwrap_or_default().to_owned()),
                ),
        );
    }
    // What they said, drawn as the chat draws lines.
    let messages = card["messages"].as_array().cloned().unwrap_or_default();
    let mut said = div()
        .id("card-messages")
        .h(px(190.))
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap(px(SPACE_XS))
        .p(px(SPACE_SM))
        .rounded(theme.radius)
        .border_1()
        .border_color(theme.border)
        .bg(theme.table);
    if messages.is_empty() {
        said = said.child(
            div()
                .text_color(muted)
                .child(card["noMessages"].as_str().unwrap_or_default().to_owned()),
        );
    }
    for (at, message) in messages.iter().enumerate() {
        said = said.child(
            div()
                .flex()
                .flex_shrink_0()
                .child(line_content(message, images, 900_000 + at, &[], cx)),
        );
    }
    // What actions get for them: a click copies the value.
    let copied = card["copied"].as_str().unwrap_or_default().to_owned();
    let mut table = div()
        .id("card-details-table")
        .h(px(190.))
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .px(px(SPACE_SM))
        .rounded(theme.radius)
        .border_1()
        .border_color(theme.border)
        .bg(theme.table);
    for (at, row) in card["details"].as_array().into_iter().flatten().enumerate() {
        let value = row["value"].as_str().unwrap_or_default().to_owned();
        let copied = copied.clone();
        table = table.child(
            div()
                .id(("card-detail", at))
                .flex()
                .gap(px(SPACE_SM))
                .min_h(px(CONTROL_HEIGHT))
                .items_center()
                .cursor_pointer()
                .child(
                    div()
                        .w(px(170.))
                        .flex_shrink_0()
                        .text_color(muted)
                        .child(row["key"].as_str().unwrap_or_default().to_owned()),
                )
                .child(div().flex_1().min_w_0().truncate().child(value.clone()))
                .on_click(move |_, window, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(value.clone()));
                    window.push_notification(copied.clone(), cx);
                }),
        );
    }
    let mut actions = div().flex().flex_wrap().gap(px(SPACE_SM));
    for act in card["acts"].as_array().into_iter().flatten().filter_map(Value::as_str) {
        let (icon, secs) = match act {
            "delete" => ("trash-2", 0),
            "timeout" => (
                act_icon(act, card["platform"].as_str().unwrap_or_default()),
                card["timeoutSecs"].as_u64().unwrap_or(600),
            ),
            "ban" => ("ban", 0),
            "unban" => ("rotate-ccw", 0),
            "unmute" => ("volume-2", 0),
            "warn" => ("triangle-alert", 0),
            "mod" => ("shield", 0),
            "unmod" => ("shield-off", 0),
            _ => continue,
        };
        let name = act.to_owned();
        actions = actions.child(
            Button::new(SharedString::from(format!("card-{act}")))
                .small()
                .icon(Icon::empty().path(format!("icons/{icon}.svg")))
                .label(label(act))
                .on_click({
                    let who = id.split_once('|').map(|(platform, user)| (platform.to_owned(), user.to_owned()));
                    let on_close = on_close.clone();
                    move |_, window, cx| {
                        // A chat line is the one to act on; a person without one is asked by who they are.
                        let mut request = json!({"request": "StreamerzChat", "op": "act", "act": name, "secs": secs, "id": "chat:act"});
                        match (&who, seq) {
                            (Some((platform, user)), 0) => {
                                request["platform"] = platform.clone().into();
                                request["userId"] = user.clone().into();
                            }
                            _ => request["seq"] = seq.into(),
                        }
                        send(request);
                        if let Some(close) = &on_close {
                            close(window, cx);
                        } else {
                            window.close_dialog(cx);
                        }
                    }
                }),
        );
    }
    let quick_actions = has_quick_actions(&card["quickActions"]);
    if quick_actions {
        let target = json!({"scope":"user", "platform":card["platform"], "userId":card["userId"]});
        actions = actions.child(quick_button("card-quick-actions", card["quickActions"].clone(), target));
    }
    let has_actions = quick_actions || card["acts"].as_array().is_some_and(|acts| !acts.is_empty());
    div()
        .flex()
        .flex_col()
        .w_full()
        .overflow_hidden()
        .rounded(theme.radius_lg)
        .child(banner)
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(SPACE_MD))
                .p(px(SPACE_LG))
                .child(badges)
                .child(group_row)
                .child(facts)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div().font_weight(FontWeight::BOLD).child(
                                card[if details { "detailsLabel" } else { "recent" }]
                                    .as_str()
                                    .unwrap_or_default()
                                    .to_owned(),
                            ),
                        )
                        .child(
                            Button::new("card-details")
                                .small()
                                .label(
                                    card[if details { "recentShort" } else { "detailsLabel" }]
                                        .as_str()
                                        .unwrap_or_default()
                                        .to_owned(),
                                )
                                .on_click(toggle),
                        ),
                )
                .child(if details {
                    table.into_any_element()
                } else {
                    said.into_any_element()
                })
                .when(has_actions, |body| body.child(actions)),
        )
}

/// A badge at `size`: its picture, its words in the platform's own colours, or both. A picture on its way keeps
/// its place; the ones that have none have a drawing or an icon.
fn badge_icon(badge: &Value, images: &HashMap<String, PathBuf>, size: f32, cx: &App) -> AnyElement {
    let has = |key: &str| badge[key].as_str().filter(|value| !value.is_empty());
    let (text, back, edge) = (has("text"), has("back"), has("edge"));
    let label = text.is_some() || back.is_some();
    // Beside words the picture leaves a rim of the colour around it.
    let side = if label { size - 2. } else { size };
    let picture: Option<AnyElement> = match art(images, has("url")) {
        Art::File(file) => Some(
            super::picture::picture(file.clone(), px(side))
                .square()
                .into_any_element(),
        ),
        Art::Waiting => Some(super::picture::placeholder(px(side), px(side), cx).into_any_element()),
        Art::Gone if text.is_some() => None,
        Art::Gone => Some(match has("art") {
            Some(art) => img(format!("badges/{art}.svg"))
                .size(px(side))
                .flex_shrink_0()
                .into_any_element(),
            None => Icon::empty()
                .path(format!("icons/{}.svg", has("icon").unwrap_or("award")))
                .size(px(side))
                .flex_shrink_0()
                .into_any_element(),
        }),
    };
    if !label {
        return picture.unwrap_or_else(|| div().into_any_element());
    }
    let theme = cx.theme();
    div()
        .h(px(size))
        .flex()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .gap(px(2.))
        .rounded(px(size / 2.))
        .bg(back.map_or(theme.muted, |hex| color(hex, theme.muted)))
        .when_some(edge, |pill, hex| pill.border_1().border_color(color(hex, theme.border)))
        .when(picture.is_some() && text.is_some(), |pill| {
            pill.pl(px(1.)).pr(px(size * 0.35))
        })
        .when(picture.is_none(), |pill| pill.px(px(size * 0.4)))
        .when(picture.is_some() && text.is_none(), |pill| pill.w(px(size)))
        .children(picture)
        .when_some(text, |pill, text| {
            pill.child(
                div()
                    .max_w(px(size * 6.))
                    .truncate()
                    .text_size(px((size * 0.66).round()))
                    .line_height(px(size - 2.))
                    .font_weight(FontWeight::BOLD)
                    // The platform's colours are made for white words, on any theme.
                    .text_color(gpui_kit::white())
                    .child(text.to_owned()),
            )
        })
        .into_any_element()
}

/// The one open picture preview. The tooltip owns it, so a closed preview cannot request more files.
struct ActivePictureTip {
    id: u64,
    tip: WeakEntity<PictureTip>,
}
impl Global for ActivePictureTip {}

pub(crate) fn picture_tip_reply(id: &str, value: &Value, cx: &mut App) -> bool {
    let Some((kind, id)) = id.split_once(':') else {
        return false;
    };
    if !matches!(kind, "picture-tip" | "picture-tip-image") {
        return false;
    }
    if let Some(active) = cx
        .try_global::<ActivePictureTip>()
        .filter(|active| id.parse() == Ok(active.id))
    {
        let tip = active.tip.clone();
        let _ = tip.update(cx, |tip, cx| {
            if kind == "picture-tip" {
                tip.caption = value["caption"].as_str().unwrap_or_default().to_owned();
                if let Some(url) = value["large"].as_str() {
                    if let Some(images) = &mut tip.images {
                        images.want(url);
                        images.ask();
                    }
                    tip.large = Some(url.to_owned());
                }
            } else if let Some(images) = &mut tip.images {
                images.apply(value, HashSet::new);
            }
            cx.notify();
        });
    }
    true
}

pub(crate) fn picture_tip_images_arrived(cx: &mut App) {
    if let Some(active) = cx.try_global::<ActivePictureTip>() {
        let tip = active.tip.clone();
        let _ = tip.update(cx, |tip, _| {
            if let Some(images) = &mut tip.images {
                images.arrived();
            }
        });
    }
}

struct PictureTip {
    file: Option<PathBuf>,
    /// A badge drawn by the app (a file of `assets/badges`), when it has no picture file.
    art: Option<String>,
    name: String,
    height: f32,
    caption: String,
    large: Option<String>,
    images: Option<Pictures>,
}
impl PictureTip {
    fn new(file: Option<PathBuf>, art: Option<String>, name: String, height: f32) -> Self {
        Self {
            file,
            art,
            name,
            height,
            caption: String::new(),
            large: None,
            images: None,
        }
    }

    fn emote(file: PathBuf, name: String, platform: &str, url: &str, cx: &mut App) -> AnyView {
        let id = NEXT_REQUEST.fetch_add(1, Ordering::Relaxed);
        let mut tip = Self::new(Some(file), None, name, 112.);
        tip.images = Some(Pictures::new(format!("picture-tip-image:{id}"), 1, 1, 1));
        send(
            json!({"request": "StreamerzChat", "op": "emote_preview", "platform": platform,
            "name": tip.name, "url": url, "id": format!("picture-tip:{id}")}),
        );
        let tip = cx.new(|_| tip);
        cx.set_global(ActivePictureTip {
            id,
            tip: tip.downgrade(),
        });
        tip.into()
    }
}

impl Render for PictureTip {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let large = self
            .large
            .as_deref()
            .and_then(|url| self.images.as_ref()?.get(url))
            .filter(|path| super::picture::ready((*path).clone(), window, cx))
            .cloned();
        let theme = cx.theme();
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(SPACE_XS))
            .p(px(SPACE_SM))
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.border)
            .bg(theme.popover)
            .text_color(theme.foreground)
            .when_some(large.clone(), |tip, path| {
                tip.child(
                    div()
                        .id("preview-picture")
                        .child(super::picture::picture(path, px(self.height)).max_width(px(224.))),
                )
            })
            .when(large.is_none(), |tip| {
                tip.when_some(self.file.clone(), |tip, file| {
                    tip.child(super::picture::picture(file, px(self.height)).max_width(px(224.)))
                })
            })
            .when_some(self.art.clone(), |tip, art| {
                tip.child(img(format!("badges/{art}.svg")).size(px(self.height)))
            })
            .child(div().caption().child(self.name.clone()))
            .when(!self.caption.is_empty(), |tip| {
                tip.child(
                    div()
                        .caption()
                        .text_color(theme.muted_foreground)
                        .child(self.caption.clone()),
                )
            })
    }
}

/// What one line says: its badges, the name (a click opens the person's card), the event and the words
/// with their pictures. A chat list and a person's card draw lines the same way; `at` keeps ids apart.
fn line_content(line: &Value, images: &HashMap<String, PathBuf>, at: usize, me: &[String], cx: &App) -> AnyElement {
    let theme = cx.theme();
    let muted = theme.muted_foreground;
    let seq = line["seq"].as_u64().unwrap_or(0);
    let deleted = line["deleted"] == true;
    let accent = line["accent"].as_str().and_then(|hex| crate::theme::text_from(hex, cx));
    let name_color =
        crate::theme::text_from(line["color"].as_str().unwrap_or_default(), cx).unwrap_or(theme.foreground);
    let text_color = if deleted { muted } else { theme.foreground };
    let mut body = Flow::new(SPACE_XS);
    let mut content = div().id(("line-content", at)).body().flex_1().min_w_0();
    if let Some(orig) = line["original"].as_str().filter(|_| deleted) {
        let orig = format!("Deleted: {orig}");
        content = content.tooltip(move |window, cx| Tooltip::new(orig.clone()).build(window, cx));
    }
    if let Some(source) = line["sourceChannel"].as_object() {
        let ch_name = source
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        if !ch_name.is_empty() {
            let avatar = source
                .get("avatar")
                .and_then(Value::as_str)
                .filter(|path| !path.is_empty())
                .map(PathBuf::from);
            let tip = source.get("tip").and_then(Value::as_str).unwrap_or_default().to_owned();
            body = body.child(
                div().h(px(LINE_BODY)).flex().items_center().flex_shrink_0().child(
                    super::list::pill_with_avatar(("shared-ch", at), avatar, Some("users"), Some(ch_name), cx)
                        .when(!tip.is_empty(), |tag| {
                            tag.tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
                        }),
                ),
            );
        }
    }
    let badges: Vec<&Value> = line["badges"].as_array().into_iter().flatten().collect();
    let badge = |index: usize, badge: &Value| {
        let file = badge["url"].as_str().and_then(|url| match art(images, Some(url)) {
            Art::File(file) => Some(file.clone()),
            _ => None,
        });
        let drawn = badge["art"].as_str().filter(|_| file.is_none()).map(str::to_owned);
        let label = badge["label"]
            .as_str()
            .filter(|label| !label.is_empty())
            .unwrap_or_else(|| badge["key"].as_str().unwrap_or_default())
            .to_owned();
        div()
            .id(("badge-tip", at.wrapping_mul(32).wrapping_add(index)))
            .h(px(LINE_BODY))
            .flex()
            .items_center()
            .flex_shrink_0()
            .child(badge_icon(badge, images, 16., cx))
            .tooltip(move |_, cx| {
                cx.new(|_| PictureTip::new(file.clone(), drawn.clone(), label.clone(), 48.))
                    .into()
            })
    };
    // Some platforms put a few of them after the name.
    let after = badges.iter().any(|badge| badge["after"] == true);
    for (index, shown) in badges.iter().enumerate().filter(|(_, badge)| badge["after"] != true) {
        body = body.child(badge(index, shown));
    }
    let name = line["user"].as_str().unwrap_or_default().to_owned();
    let clickable = line["userId"].as_str().is_some_and(|id| !id.is_empty());
    let user = div()
        .id(("name", at))
        .font_weight(FontWeight::BOLD)
        .text_color(name_color)
        .when(clickable, |name| name.cursor_pointer())
        .child(if after { name.clone() } else { format!("{name}:") })
        .aria_label(name)
        .test_support()
        .when(clickable, |name| {
            name.on_click(move |_, _, _| {
                send(json!({"request": "StreamerzChat", "op": "card", "seq": seq, "id": "chat:card"}));
            })
            // Resting on a name asks the platform about them, so the card opens with the answer.
            .on_hover(move |hovered, _, cx| {
                if !*hovered {
                    let _ = HOVERED.compare_exchange(seq, 0, Ordering::Relaxed, Ordering::Relaxed);
                    return;
                }
                HOVERED.store(seq, Ordering::Relaxed);
                let timer = cx.background_executor().clone();
                cx.spawn(async move |_| {
                    timer.timer(std::time::Duration::from_millis(300)).await;
                    if HOVERED.load(Ordering::Relaxed) == seq {
                        send(json!({"request": "StreamerzChat", "op": "card", "seq": seq, "prefetch": true, "id": "chat:prefetch"}));
                    }
                })
                .detach();
            })
        });
    body = body.child(user);
    for (index, shown) in badges.iter().enumerate().filter(|(_, badge)| badge["after"] == true) {
        body = body.child(badge(index, shown));
    }
    let tint = accent.unwrap_or(theme.primary);
    if let Some(icon) = line["icon"].as_str().filter(|icon| !icon.is_empty()) {
        body = body.child(
            div().h(px(LINE_BODY)).flex().items_center().flex_shrink_0().child(
                Icon::empty()
                    .path(format!("icons/{icon}.svg"))
                    .size(px(14.))
                    .text_color(tint),
            ),
        );
    }
    if let Some(event) = line["event"].as_str() {
        body = body.child(div().text_color(tint).child(event.to_owned()));
    }
    // What it cost (bits, points), with its picture or its icon.
    if let Some(cost) = line["cost"].as_u64() {
        let mut price = div()
            .h(px(LINE_BODY))
            .flex()
            .items_center()
            .gap(px(SPACE_XS))
            .text_color(tint)
            .font_weight(FontWeight::BOLD);
        match line["costIcon"].as_str().filter(|icon| !icon.is_empty()) {
            Some(url) if url.starts_with("http") => {
                price = price.children(picture(art(images, Some(url)), 16., 1., cx));
            }
            Some(icon) => {
                price = price.child(Icon::empty().path(format!("icons/{icon}.svg")).size(px(14.)));
            }
            None => {}
        }
        body = body.child(price.child(cost.to_string()));
    }
    // The picture an event brings (a reward's emote, a giant one drawn big).
    let height = if line["huge"] == true { 72. } else { 28. };
    body.extend(picture(art(images, line["picture"].as_str()), height, 1., cx));
    let action = line["action"] == true;
    let look = Look {
        color: if action { name_color } else { text_color },
        italic: action,
        struck: deleted,
    };
    let mut emotes = 0;
    let mut words = 0;
    for part in line["parts"].as_array().into_iter().flatten() {
        if let Some(text) = part["t"].as_str() {
            for word in text.split(' ').filter(|word| !word.is_empty()) {
                words += 1;
                let name = word.trim_end_matches(|c: char| !c.is_alphanumeric() && c != '_');
                let is_mention = !deleted && name.len() > 1 && name.starts_with('@');
                let ours = is_mention && me.iter().any(|mine| *mine == name[1..].to_lowercase());
                if !is_mention {
                    body = body.word(word.to_owned(), look);
                    continue;
                }
                let (chip, rest) = word.split_at(name.len());
                let target_user = name[1..].to_owned();
                let line_plat = line["platform"].as_str().unwrap_or("twitch").to_owned();
                body = body.child(
                    div()
                        .id(("word", at.wrapping_mul(1024).wrapping_add(words)))
                        .cursor_pointer()
                        .on_click(move |_, _, _| {
                            send(json!({
                                "request": "StreamerzChat",
                                "op": "card",
                                "platform": line_plat,
                                "user": target_user,
                                "id": "chat:card"
                            }));
                        })
                        .text_color(look.color)
                        .when(action, |word| word.italic())
                        .when(ours, |word| {
                            word.px(px(SPACE_XS))
                                .rounded(theme.radius)
                                .bg(theme.muted)
                                .border_1()
                                .border_color(theme.border)
                        })
                        .child(chip.to_owned()),
                );
                if !rest.is_empty() {
                    body = body.word(
                        rest.to_owned(),
                        Look {
                            color: text_color,
                            italic: false,
                            struck: false,
                        },
                    );
                }
            }
        } else if let Some(emote) = part["e"].as_str() {
            let size = if part["big"] == true { 72. } else { 24. };
            let url = part["u"].as_str().unwrap_or_default();
            let ratio = part["w"].as_f64().unwrap_or(1.) as f32;
            let file = art(images, Some(url));
            let mods = super::picture::Mods::from_json(&part["mods"]);
            let overlays: Vec<PathBuf> = part["over"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|over| match art(images, over["u"].as_str()) {
                    Art::File(file) => Some(file.clone()),
                    _ => None,
                })
                .collect();
            let bits = part["bits"].as_u64();
            let cheer_color = part["color"]
                .as_str()
                .and_then(|hex| crate::theme::text_from(hex, cx))
                .unwrap_or(tint);
            emotes += 1;
            body = body.child(match file {
                Art::Waiting => {
                    let wide = if mods.is_wide() { 2. } else { 1. };
                    let name = emote.to_owned();
                    let place = div()
                        .id(("emote-tip", at.wrapping_mul(128).wrapping_add(emotes)))
                        .aria_label(name.clone())
                        .flex()
                        .items_start()
                        .gap(px(SPACE_XS))
                        .flex_shrink_0()
                        .child(super::picture::placeholder(px(size * ratio * wide), px(size), cx))
                        .tooltip(move |window, cx| Tooltip::new(name.clone()).build(window, cx));
                    match bits {
                        Some(bits) => place
                            .child(
                                div()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(cheer_color)
                                    .child(bits.to_string()),
                            )
                            .into_any_element(),
                        None => place.into_any_element(),
                    }
                }
                Art::File(file) => {
                    let tip_file = file.clone();
                    let tip_name = emote.to_owned();
                    let tip_platform = line["platform"].as_str().unwrap_or_default().to_owned();
                    let tip_url = url.to_owned();
                    let emote_uid = at.wrapping_mul(128).wrapping_add(emotes);
                    let fallback_name = emote.to_owned();
                    let base = super::picture::picture(file.clone(), px(size))
                        .ratio(ratio)
                        .mods(mods)
                        .fallback(move || div().text_color(muted).child(fallback_name.clone()).into_any_element());
                    let visual: AnyElement = if overlays.is_empty() {
                        base.into_any_element()
                    } else {
                        let over_mods = mods.without_wide();
                        let mut stack = div()
                            .relative()
                            .min_w(px(size))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(base);
                        for over_file in overlays {
                            stack = stack.child(
                                div()
                                    .absolute()
                                    .inset_0()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(super::picture::picture(over_file, px(size)).mods(over_mods)),
                            );
                        }
                        stack.into_any_element()
                    };
                    let mut wrap = div()
                        .id(("emote-tip", emote_uid))
                        .aria_label(emote.to_owned())
                        .flex()
                        .items_start()
                        .gap(px(SPACE_XS))
                        .flex_shrink_0()
                        .child(visual)
                        .tooltip(move |_, cx| {
                            PictureTip::emote(tip_file.clone(), tip_name.clone(), &tip_platform, &tip_url, cx)
                        })
                        .test_support();
                    if let Some(bits) = bits {
                        wrap = wrap.child(
                            div()
                                .font_weight(FontWeight::BOLD)
                                .text_color(cheer_color)
                                .child(bits.to_string()),
                        );
                    }
                    wrap.into_any_element()
                }
                Art::Gone => match bits {
                    Some(_) => div()
                        .font_weight(FontWeight::BOLD)
                        .text_color(cheer_color)
                        .child(emote.to_owned())
                        .into_any_element(),
                    None => div().text_color(muted).child(emote.to_owned()).into_any_element(),
                },
            });
        }
    }
    // Its shape is known only once it is here: as wide as most until then, and as tall as it will be.
    match art(images, line["gif"].as_str()) {
        Art::File(file) => body = body.child(super::picture::picture(file.clone(), px(96.)).max_width(px(240.))),
        waiting => body.extend(picture(waiting, 96., 1.25, cx)),
    }
    content
        .child(body)
        .children(super::link_card::cards(line, images, at, cx))
        .into_any_element()
}

impl ChatView {
    /// One line of the list.
    fn row(&self, pane: usize, row: usize, this: &Entity<Self>, cx: &App) -> AnyElement {
        let Some(shown) = self.panes.get(pane) else {
            return div().into_any_element();
        };
        let Some(line) = shown.at.get(row).and_then(|at| self.lines.get(*at)) else {
            return div().into_any_element();
        };
        // Element ids are unique across panes.
        let at = pane * 100_000 + row;
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        if let Some(rule) = line["rule"].as_str() {
            return div()
                .flex()
                .items_center()
                .gap(px(SPACE_SM))
                .px(px(SPACE_SM))
                .py(px(SPACE_XS))
                .caption()
                .text_color(muted)
                .child(div().flex_1().h(px(1.)).bg(theme.border))
                .child(rule.to_owned())
                .child(div().flex_1().h(px(1.)).bg(theme.border))
                .into_any_element();
        }
        let seq = line["seq"].as_u64().unwrap_or(0);
        if line["note"] == true {
            return div()
                .flex()
                .gap(px(SPACE_SM))
                .px(px(SPACE_SM))
                .py(px(SPACE_XS))
                .body()
                .text_color(muted)
                .when_some(line["time"].as_str(), |row, time| {
                    // A caption centred on the body line beside it.
                    row.child(
                        div()
                            .flex_shrink_0()
                            .caption()
                            .line_height(px(LINE_BODY))
                            .child(time.to_owned()),
                    )
                })
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(line["text"].as_str().unwrap_or_default().to_owned()),
                )
                .into_any_element();
        }
        let accent = line["accent"].as_str().map(|hex| color(hex, theme.border));
        let line_id = if seq > 0 { seq as usize } else { at };
        let body = line_content(line, self.images.files(), line_id, &self.me, cx);
        // A column of one chat has its logo in the header; the chats together tell them apart by it.
        // The logo sits centred on the first body line alongside the timestamp and name.
        let logo = self.panes[pane].platform.is_none().then(|| {
            div()
                .id(("logo", at))
                .h(px(LINE_BODY))
                .flex()
                .items_center()
                .flex_shrink_0()
                .child(
                    img(format!("brands/{}.svg", line["platform"].as_str().unwrap_or("twitch")))
                        .size_4()
                        .flex_shrink_0(),
                )
                .test_support()
        });
        let main_row = div()
            .flex()
            .items_start()
            .gap(px(SPACE_SM))
            .when_some(line["time"].as_str(), |row, time| {
                // A caption centred on the first body line.
                row.child(
                    div()
                        .id(("time", line_id))
                        .flex_shrink_0()
                        .caption()
                        .line_height(px(LINE_BODY))
                        .text_color(muted)
                        .child(time.to_owned())
                        .test_support(),
                )
            })
            .children(logo)
            .child(body);
        let mut column = div().flex().flex_col().w_full().min_w_0().gap(px(SPACE_XS));
        if let Some(tag) = line["raidTag"].as_str().or_else(|| line["tag"].as_str()) {
            let raid_tip = line["raidChannel"]
                .as_str()
                .map(|channel| crate::i18n::trf("chat.raid_channel", &[("channel", channel)]))
                .or_else(|| {
                    line["raidSource"]
                        .as_str()
                        .map(|id| crate::i18n::trf("chat.raid_source", &[("id", id)]))
                });
            column = column.child(
                div()
                    .id(("line-highlight", at))
                    .caption()
                    .text_color(
                        line["accent"]
                            .as_str()
                            .and_then(|hex| crate::theme::text_from(hex, cx))
                            .unwrap_or(muted),
                    )
                    .child(tag.to_owned())
                    .when_some(raid_tip, |el, tip| {
                        el.tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
                    }),
            );
        }
        if let Some(reply) = line["reply"].as_object() {
            column = column.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(SPACE_XS))
                    .caption()
                    .text_color(muted)
                    .child(Icon::empty().path("icons/corner-up-left.svg").size_3().flex_shrink_0())
                    .child(div().truncate().child(format!(
                        "{}: {}",
                        reply["user"].as_str().unwrap_or_default(),
                        reply["text"].as_str().unwrap_or_default()
                    ))),
            );
        }
        column = column.child(main_row);
        let view = this.downgrade();
        let shown = self.shown(seq);
        // The actions of this message, on the line while the pointer is over it (the right click has them too).
        // One pressed is kept: its menu may be open with the pointer elsewhere.
        let group = SharedString::from(format!("line-{at}"));
        let has_bar = line["acts"].as_array().is_some_and(|acts| !acts.is_empty()) || self.quick(line).is_some();
        let bar = has_bar.then(|| {
            let (view, group) = (this.clone(), group.clone());
            OnHover::new(self.bar_pressed.get() == Some(at), move |_, cx| {
                view.read(cx).bar(pane, row, group, &view, cx)
            })
        });
        let hover = theme.muted.opacity(0.35);
        // Ours, waiting for the platform's copy: dimmed until it comes.
        let pending = line["pending"] == true;
        div()
            .id(("line", at))
            .opacity(if pending { shown * 0.5 } else { shown })
            .relative()
            .group(group)
            .hover(move |style| style.bg(hover))
            .flex()
            .flex_col()
            .px(px(SPACE_SM))
            .py(px(SPACE_XS))
            .body()
            .when_some(accent, |row, accent| row.border_l_2().border_color(accent))
            .child(column)
            .children(bar)
            .context_menu(move |mut menu, window, cx| {
                let Some(chat) = view.upgrade() else {
                    return menu;
                };
                let chat = chat.read(cx);
                let Some(line) = chat.lines.iter().rfind(|line| line["seq"].as_u64().unwrap_or(0) == seq) else {
                    return menu;
                };
                let (acts, texts, text) = (acts_of(line), chat.texts_for(line).clone(), said(line));
                let quick = chat.quick(line).map(|(actions, target)| (actions.clone(), target));
                let own = |key: &str| line[key].as_str().unwrap_or_default().to_owned();
                let (user_id, who, platform) = (own("userId"), own("user"), own("platform"));
                let label = |key: &str| texts[key].as_str().unwrap_or_default().to_owned();
                let item = |text: String, icon: &str| PopupMenuItem::new(text).icon(Icon::empty().path(format!("icons/{icon}.svg")));
                if !user_id.is_empty() {
                    let view = view.clone();
                    menu = menu.item(item(label("userInfo"), "user").on_click(move |_, _, cx| {
                        let _ = view.update(cx, |_, _| {
                            send(json!({"request": "StreamerzChat", "op": "card", "seq": seq, "id": "chat:card"}));
                        });
                    }));
                }
                if let Some((quick, target)) = quick {
                    menu = menu.submenu_with_icon(Some(Icon::empty().path("icons/zap.svg")), crate::i18n::tr("chat.quick_actions"),
                        window, cx, move |submenu, _, _| quick_menu(submenu, &quick, &target));
                }
                for act in &acts {
                    match act.as_str() {
                        "reply" => {
                            let (view, who, text) = (view.clone(), who.clone(), text.clone());
                            menu = menu.item(item(label("reply"), "corner-up-left").on_click(move |_, window, cx| {
                                let (who, text) = (who.clone(), text.clone());
                                let _ = view.update(cx, |this, cx| this.start_reply(seq, who, text, window, cx));
                            }));
                        }
                        "copy" => {
                            let text = text.clone();
                            menu = menu.item(item(label("copy"), "copy").on_click(move |_, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
                            }));
                        }
                        "pin" | "timeout" => {
                            let (act, durations) = (act.clone(), texts[if act == "pin" { "pins" } else { "timeouts" }].clone());
                            let icon = Icon::empty().path(format!("icons/{}.svg", act_icon(&act, &platform)));
                            menu = menu.submenu_with_icon(Some(icon), label(&act), window, cx, move |mut submenu, _, _| {
                                for choice in durations.as_array().into_iter().flatten() {
                                    let (secs, name) = (choice[0].as_u64().unwrap_or(0), choice[1].as_str().unwrap_or_default().to_owned());
                                    let act = act.clone();
                                    submenu = submenu.item(PopupMenuItem::new(name).on_click(move |_, _, _| {
                                        send(json!({"request": "StreamerzChat", "op": "act", "seq": seq, "act": act, "secs": secs, "id": "chat:act"}));
                                    }));
                                }
                                submenu
                            });
                        }
                        other => {
                            let act = other.to_owned();
                            menu = menu.item(item(label(other), act_icon(other, &platform)).on_click(move |_, _, _| {
                                send(json!({"request": "StreamerzChat", "op": "act", "seq": seq, "act": act, "id": "chat:act"}));
                            }));
                        }
                    }
                }
                menu
            })
            .into_any_element()
    }

    /// The buttons of a line, over its right end while the pointer is on it.
    fn bar(&self, pane: usize, row: usize, group: SharedString, this: &Entity<Self>, cx: &App) -> AnyElement {
        let line = (self.panes.get(pane))
            .and_then(|pane| pane.at.get(row))
            .and_then(|at| self.lines.get(*at));
        let Some(line) = line else {
            return div().into_any_element();
        };
        let at = pane * 100_000 + row;
        let theme = cx.theme();
        let (acts, texts, text) = (acts_of(line), self.texts_for(line), said(line));
        let seq = line["seq"].as_u64().unwrap_or(0);
        let who = line["user"].as_str().unwrap_or_default().to_owned();
        let view = this.downgrade();
        let pressed = self.bar_pressed.clone();
        let mut bar = div()
            .absolute()
            .top(px(-SPACE_XS))
            .right(px(SPACE_SM))
            .flex()
            .items_center()
            .gap(px(SPACE_XS))
            .p(px(SPACE_XS))
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.border)
            .bg(theme.popover)
            .invisible()
            .group_hover(group, |style| style.visible())
            .capture_any_mouse_down(move |_, _, _| pressed.set(Some(at)))
            // Over the sender's name: Reply replies, it never also opens their card.
            .keeps_presses();
        for (index, act) in acts.iter().enumerate() {
            let tip = texts[act.as_str()].as_str().unwrap_or_default().to_owned();
            let icon = act_icon(act, line["platform"].as_str().unwrap_or_default());
            let button = Button::new(("line-act", at * 8 + index))
                .xsmall()
                .ghost()
                .icon(Icon::empty().path(format!("icons/{icon}.svg")))
                .tooltip(tip.clone())
                .accessibility_label(tip);
            let (view, who, text, act) = (view.clone(), who.clone(), text.clone(), act.clone());
            bar = bar.child(match act.as_str() {
                "reply" => button
                    .on_click(move |_, window, cx| {
                        let (who, text) = (who.clone(), text.clone());
                        let _ = view.update(cx, |this, cx| this.start_reply(seq, who, text, window, cx));
                    })
                    .into_any_element(),
                "copy" => button
                    .on_click(move |_, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(text.clone())))
                    .into_any_element(),
                "pin" | "timeout" => {
                    let durations = texts[if act == "pin" { "pins" } else { "timeouts" }].clone();
                    button
                        .dropdown_menu(move |mut menu, _, _| {
                            for choice in durations.as_array().into_iter().flatten() {
                                let (secs, name) =
                                    (choice[0].as_u64().unwrap_or(0), choice[1].as_str().unwrap_or_default().to_owned());
                                let act = act.clone();
                                menu = menu.item(PopupMenuItem::new(name).on_click(move |_, _, _| {
                                    send(json!({"request": "StreamerzChat", "op": "act", "seq": seq, "act": act, "secs": secs, "id": "chat:act"}));
                                }));
                            }
                            menu
                        })
                        .into_any_element()
                }
                _ => button
                    .on_click(move |_, _, _| {
                        send(json!({"request": "StreamerzChat", "op": "act", "seq": seq, "act": act, "id": "chat:act"}));
                    })
                    .into_any_element(),
            });
        }
        if let Some((quick, target)) = self.quick(line) {
            bar = bar.child(quick_button(("line-quick-actions", at), quick.clone(), target));
        }
        bar.into_any_element()
    }

    /// The chat's words for a line's platform.
    fn texts_for(&self, line: &Value) -> &Value {
        if line["platform"] == "tiktok" {
            &self.tiktok_texts
        } else {
            &self.line_texts
        }
    }

    /// The user's own actions a line offers, and what they are run on.
    fn quick(&self, line: &Value) -> Option<(&Value, Value)> {
        let scope = if line["event"].as_str().is_none_or(str::is_empty) {
            "message"
        } else {
            "event"
        };
        let quick = &self.model["chat"]["quickActions"][scope];
        (line["note"] != true && line["deleted"] != true && has_quick_actions(quick))
            .then(|| (quick, json!({"scope": scope, "seq": line["seq"].as_u64().unwrap_or(0)})))
    }
}

/// What may be done to a line.
fn acts_of(line: &Value) -> Vec<String> {
    let acts = line["acts"].as_array().into_iter().flatten();
    acts.filter_map(|act| act.as_str().map(str::to_owned)).collect()
}

/// A line's message as text, its pictures by name.
fn said(line: &Value) -> String {
    let parts = line["parts"].as_array().into_iter().flatten();
    parts
        .map(|part| {
            part["t"]
                .as_str()
                .or_else(|| part["raw"].as_str())
                .or_else(|| part["e"].as_str())
                .unwrap_or_default()
        })
        .collect()
}

/// The icon of a line's action, the same on its hover bar, its menu and the user card: on TikTok a
/// timeout is a mute.
fn act_icon(act: &str, platform: &str) -> &'static str {
    match act {
        "reply" => "corner-up-left",
        "copy" => "copy",
        "pin" => "pin",
        "unpin" => "pin-off",
        "delete" => "trash-2",
        "timeout" if platform == "tiktok" => "volume-x",
        "timeout" => "clock",
        _ => "ban",
    }
}

/// The chat's words for a TikTok line: a timeout is one of TikTok's mutes, a ban a block.
fn tiktok_texts(texts: &Value) -> Value {
    let mut tiktok = texts.clone();
    for (key, from) in [("timeout", "mute"), ("ban", "block"), ("timeouts", "timeoutsTiktok")] {
        if !texts[from].is_null() {
            tiktok[key] = texts[from].clone();
        }
    }
    tiktok
}

impl ChatView {
    /// Who the box sends as on the chosen platform: a round account button, and the broadcaster and the
    /// bot to pick from (the core decides who can send; TikTok has one browser account, nothing to pick).
    fn sender_button(&self, platform: &Value, texts: &Value, cx: &mut Context<Self>) -> impl IntoElement {
        let id = platform["id"].as_str().unwrap_or_default().to_owned();
        let tip = platform["sender"]["tip"].as_str().unwrap_or_default().to_owned();
        let choices = platform["senders"].as_array().cloned().unwrap_or_default();
        let text = |key: &str| texts[key].as_str().unwrap_or_default().to_owned();
        let (title, manage, nobody) = (text("senderTitle"), text("manageAccounts"), text("notLoggedIn"));
        let view = cx.entity();
        let signed_in = platform["sender"]["name"].is_string();
        let face = platform["sender"]["picture"]
            .as_str()
            .filter(|file| !file.is_empty())
            .map(PathBuf::from);
        Button::new(SharedString::from(format!("chat-sender-{id}")))
            .small()
            .ghost()
            .when_some(face.clone(), |button, file| {
                button.child(
                    img(file)
                        .size(px(22.))
                        .rounded_full()
                        .object_fit(ObjectFit::Cover)
                        .with_fallback(|| Icon::empty().path("icons/circle-user-round.svg").into_any_element()),
                )
            })
            .when(face.is_none(), |button| {
                button.icon(Icon::empty().path("icons/circle-user-round.svg"))
            })
            .when(!signed_in, |button| button.opacity(0.5))
            .tooltip(tip.clone())
            .accessibility_label(tip)
            .dropdown_menu(move |mut menu, _, _| {
                menu = menu.item(PopupMenuItem::label(title.clone()));
                for choice in &choices {
                    let role = choice["role"].as_str().unwrap_or_default().to_owned();
                    let name = choice["name"].as_str().map(str::to_owned);
                    let label = format!(
                        "{}: {}",
                        choice["label"].as_str().unwrap_or_default(),
                        name.clone().unwrap_or_else(|| nobody.clone())
                    );
                    let platform = id.clone();
                    menu = menu.item(
                        PopupMenuItem::new(label)
                            .checked(choice["current"] == true)
                            .disabled(name.is_none())
                            .on_click({
                                let view = view.clone();
                                move |_, _, cx| {
                                    view.update(cx, |view, cx| {
                                        view.suggest = None;
                                        view.suggest_request = None;
                                        view.emote_cycle = None;
                                        cx.notify();
                                    });
                                    send(json!({"request": "StreamerzChat", "op": "sender", "platform": platform,
                                        "broadcaster": role == "broadcaster", "id": "chat:sender"}));
                                }
                            }),
                    );
                }
                let view = view.clone();
                menu.item(PopupMenuItem::separator()).item(
                    PopupMenuItem::new(manage.clone())
                        .icon(Icon::empty().path("icons/user.svg"))
                        .on_click(move |_, _, cx| {
                            view.update(cx, |_, cx| cx.emit(Go("Accounts".into())));
                        }),
                )
            })
    }
}

impl ChatView {
    /// Reply to a line: the chats together answer in the Message all box, a column in its own box.
    fn start_reply(&mut self, seq: u64, who: String, said: String, window: &mut Window, cx: &mut Context<Self>) {
        let platform = self
            .lines
            .iter()
            .find(|line| line["seq"] == seq)
            .and_then(|line| line["platform"].as_str())
            .map(str::to_owned);
        self.reply = Some((seq, who, said));
        let view = self.model["chat"]["view"].as_str().unwrap_or("all").to_owned();
        let pane = platform.and_then(|platform| {
            self.panes
                .iter()
                .position(|pane| pane.platform == Some(platform.as_str()))
        });
        match (view.as_str(), pane) {
            ("all", _) | (_, None) => self.message_all(window, cx),
            (_, Some(pane)) => {
                let input = self.panes[pane].input.clone();
                input.update(cx, |input, cx| input.focus(window, cx));
            }
        }
        cx.notify();
    }

    /// The Show box: all together, side by side, or one of the chats that are there.
    fn sync_view(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let chat = &self.model["chat"];
        let mut ids = vec!["all".to_owned(), "side".to_owned()];
        let mut names = vec![
            chat["texts"]["all"].as_str().unwrap_or("All").to_owned(),
            chat["texts"]["side"].as_str().unwrap_or("Side by side").to_owned(),
        ];
        for platform in chat["platforms"].as_array().into_iter().flatten() {
            if platform["present"] == true {
                ids.push(platform["id"].as_str().unwrap_or_default().to_owned());
                names.push(platform["name"].as_str().unwrap_or_default().to_owned());
            }
        }
        let at = ids
            .iter()
            .position(|id| id == chat["view"].as_str().unwrap_or("all"))
            .unwrap_or(0);
        if let (true, Some(select)) = (ids == self.view_ids, &self.view_select) {
            if select.read(cx).selected_index(cx).map(|index| index.row) != Some(at) {
                select.update(cx, |select, cx| {
                    select.set_selected_index(Some(IndexPath::new(at)), window, cx)
                });
            }
            return;
        }
        let select = cx.new(|cx| SelectState::new(names, Some(IndexPath::new(at)), window, cx));
        self.view_select_sub = Some(
            cx.subscribe(&select, |view, select, event: &SelectEvent<Vec<String>>, cx| {
                let SelectEvent::Confirm(Some(_)) = event else { return };
                let chosen = select
                    .read(cx)
                    .selected_index(cx)
                    .and_then(|index| view.view_ids.get(index.row));
                if let Some(chosen) = chosen {
                    send(json!({"request": "StreamerzChat", "op": "view", "view": chosen, "id": "chat:view"}));
                }
            }),
        );
        self.view_select = Some(select);
        self.view_ids = ids;
    }

    /// A column's header: the chat's logo, the channel's picture and its name.
    fn head(&self, platform: &Value, cx: &App) -> Div {
        let id = platform["id"].as_str().unwrap_or("twitch");
        let name = platform["name"].as_str().unwrap_or_default();
        let room = platform["room"]["name"].as_str().unwrap_or_default();
        let shown = if room.is_empty() {
            name.to_owned()
        } else {
            format!("{name}: {room}")
        };
        let face = platform["room"]["picture"]
            .as_str()
            .filter(|file| !file.is_empty())
            .map(PathBuf::from);
        div()
            .flex()
            .items_center()
            .gap(px(SPACE_SM))
            .h(px(HEADER_ROW_HEIGHT))
            .flex_shrink_0()
            .child(
                img(format!("brands/{id}.svg"))
                    .id(SharedString::from(format!("head-logo-{id}")))
                    .size_4()
                    .flex_shrink_0(),
            )
            .child(match face {
                Some(file) => {
                    let muted = cx.theme().muted_foreground;
                    img(file)
                        .id(SharedString::from(format!("head-face-{id}")))
                        .size(px(HEADER_ROW_HEIGHT))
                        .rounded_full()
                        .flex_shrink_0()
                        .object_fit(ObjectFit::Cover)
                        .with_fallback(move || {
                            Icon::empty()
                                .path("icons/circle-user-round.svg")
                                .size_4()
                                .text_color(muted)
                                .into_any_element()
                        })
                        .into_any_element()
                }
                None => Icon::empty()
                    .path("icons/circle-user-round.svg")
                    .size_4()
                    .text_color(cx.theme().muted_foreground)
                    .into_any_element(),
            })
            .child(div().font_weight(FontWeight::BOLD).min_w_0().truncate().child(shown))
            .when_some(
                platform["viewers"].as_str().filter(|_| platform["connected"] == true),
                |head, viewers| {
                    head.child(
                        div()
                            .ml_auto()
                            .flex_shrink_0()
                            .caption()
                            .text_color(cx.theme().muted_foreground)
                            .child(viewers.to_owned()),
                    )
                },
            )
    }

    /// Active polls, pinned messages, and AutoMod held messages scoped to one column (`Some(platform)`)
    /// or across all visible platforms (`None` in the combined view), along with the top inset in pixels
    /// needed so the very first message stays readable below the floating overlay.
    fn column_banners(&self, pane: usize, filter: Option<&str>, cx: &App) -> (Vec<AnyElement>, f32) {
        let chat = &self.model["chat"];
        let texts = &chat["texts"];
        let text = |key: &str| texts[key].as_str().unwrap_or_default().to_owned();
        let theme = cx.theme().clone();
        let mut out = Vec::new();
        let mut clearance = 0.0_f32;
        for (poll_idx, poll) in chat["polls"].as_array().into_iter().flatten().enumerate() {
            let platform = poll["platform"].as_str().unwrap_or("twitch");
            if filter.is_some_and(|want| want != platform) {
                continue;
            }
            let is_prediction = poll["prediction"] == true;
            let kind = if is_prediction {
                text("prediction")
            } else {
                text("poll")
            };
            let title = poll["title"].as_str().unwrap_or_default().to_owned();
            let when = poll["when"].as_str().unwrap_or_default().to_owned();
            let icon_path = if is_prediction {
                "icons/trending-up.svg"
            } else {
                "icons/vote.svg"
            };
            let mut choices_col = div().flex().flex_col().gap(px(SPACE_XS));
            let choices_len = poll["choices"].as_array().map_or(0, Vec::len);
            for choice in poll["choices"].as_array().into_iter().flatten() {
                let label = choice["label"].as_str().unwrap_or_default().to_owned();
                let (is_best, stat) = poll_choice_stat(choice, is_prediction);
                choices_col = choices_col.child(
                    div()
                        .relative()
                        .h(px(HEADER_ROW_HEIGHT))
                        .rounded(theme.radius)
                        .bg(theme.muted.opacity(0.5))
                        .overflow_hidden()
                        .child(
                            div()
                                .relative()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(SPACE_SM))
                                .px(px(SPACE_SM))
                                .size_full()
                                .caption()
                                .child(
                                    div()
                                        .min_w_0()
                                        .truncate()
                                        .when(is_best, |t| t.font_weight(FontWeight::BOLD))
                                        .child(label),
                                )
                                .child(
                                    div()
                                        .flex_shrink_0()
                                        .when(is_best, |t| t.font_weight(FontWeight::BOLD))
                                        .child(stat),
                                ),
                        ),
                );
            }
            clearance += 62. + (choices_len as f32) * (HEADER_ROW_HEIGHT + SPACE_XS);
            out.push(
                div()
                    .id(SharedString::from(format!("poll-card-{pane}-{poll_idx}")))
                    .test_support()
                    .flex()
                    .flex_shrink_0()
                    .gap(px(SPACE_SM))
                    .px(px(SPACE_MD))
                    .py(px(SPACE_SM))
                    .border_b_1()
                    .border_color(theme.border)
                    .bg(theme.background)
                    .child(
                        div()
                            .w(px(SPACE_XS))
                            .rounded(px(2.))
                            .bg(brand_color(platform))
                            .flex_shrink_0(),
                    )
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .gap(px(SPACE_SM))
                            .min_w_0()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(SPACE_SM))
                                    .caption()
                                    .text_color(theme.muted_foreground)
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(SPACE_XS))
                                            .min_w_0()
                                            .flex_1()
                                            .child(Icon::empty().path(icon_path).size_3p5().flex_shrink_0())
                                            .child(
                                                div().min_w_0().truncate().font_weight(FontWeight::BOLD).child(kind),
                                            ),
                                    )
                                    .when(!when.is_empty(), |header| {
                                        header.child(div().flex_shrink_0().child(when))
                                    }),
                            )
                            .child(div().min_w_0().font_weight(FontWeight::BOLD).body().child(title))
                            .child(choices_col),
                    )
                    .into_any_element(),
            );
        }
        for (pin_idx, pin) in chat["pins"].as_array().into_iter().flatten().enumerate() {
            let platform = pin["platform"].as_str().unwrap_or("twitch");
            if filter.is_some_and(|want| want != platform) {
                continue;
            }
            let user = pin["user"].as_str().unwrap_or_default().to_owned();
            let text_val = pin["text"].as_str().unwrap_or_default().to_owned();
            let text_tip = text_val.clone();
            let by = pin["by"].as_str().unwrap_or_default().to_owned();
            let when = pin["when"].as_str().unwrap_or_default().to_owned();
            let can_unpin = pin["canUnpin"] == true;
            let msg_id = pin["msgId"].as_str().unwrap_or_default().to_owned();
            let plat_id = platform.to_owned();
            clearance += 56.;
            out.push(
                div()
                    .id(SharedString::from(format!("pin-card-{pane}-{pin_idx}")))
                    .test_support()
                    .flex()
                    .flex_shrink_0()
                    .gap(px(SPACE_SM))
                    .px(px(SPACE_MD))
                    .py(px(SPACE_SM))
                    .border_b_1()
                    .border_color(theme.border)
                    .bg(theme.background)
                    .child(
                        div()
                            .w(px(SPACE_XS))
                            .rounded(px(2.))
                            .bg(brand_color(platform))
                            .flex_shrink_0(),
                    )
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .gap(px(SPACE_XS))
                            .min_w_0()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(SPACE_SM))
                                    .caption()
                                    .text_color(theme.muted_foreground)
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(SPACE_XS))
                                            .min_w_0()
                                            .flex_1()
                                            .child(Icon::empty().path("icons/pin.svg").size_3().flex_shrink_0())
                                            .child(div().min_w_0().truncate().child(by)),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(SPACE_SM))
                                            .flex_shrink_0()
                                            .when(!when.is_empty(), |header| header.child(div().child(when)))
                                            .when(can_unpin && !msg_id.is_empty(), |header| {
                                                header.child(
                                                    Button::new(SharedString::from(format!("unpin-{pane}-{pin_idx}")))
                                                        .xsmall()
                                                        .ghost()
                                                        .icon(Icon::empty().path("icons/pin-off.svg"))
                                                        .tooltip(text("unpin"))
                                                        .accessibility_label(text("unpin"))
                                                        .on_click(move |_, _, _| {
                                                            send(json!({
                                                                "request": "StreamerzChat",
                                                                "op": "act",
                                                                "platform": plat_id,
                                                                "msgId": msg_id,
                                                                "act": "unpin",
                                                                "id": "chat:act"
                                                            }));
                                                        }),
                                                )
                                            }),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .gap(px(SPACE_XS))
                                    .caption()
                                    .child(
                                        div()
                                            .flex_shrink_0()
                                            .font_weight(FontWeight::BOLD)
                                            .child(format!("{user}:")),
                                    )
                                    .child(
                                        div()
                                            .id(SharedString::from(format!("pin-text-{pane}-{pin_idx}")))
                                            .flex_1()
                                            .min_w_0()
                                            .truncate()
                                            .child(text_val)
                                            .when(!text_tip.is_empty(), |el| {
                                                el.tooltip(move |window, cx| {
                                                    Tooltip::new(text_tip.clone()).build(window, cx)
                                                })
                                            }),
                                    ),
                            ),
                    )
                    .into_any_element(),
            );
        }
        for (held_idx, held) in chat["held"].as_array().into_iter().flatten().enumerate() {
            let platform = held["platform"].as_str().unwrap_or("twitch");
            if filter.is_some_and(|want| want != platform) {
                continue;
            }
            let get = |k: &str| held[k].as_str().unwrap_or_default().to_owned();
            let (id, user, said, title) = (get("msgId"), get("user"), get("text"), get("title"));
            let said_tip = said.clone();
            let decide = |allow: bool, label: String, icon: &str, id: String| {
                let platform = platform.to_owned();
                Button::new(SharedString::from(format!(
                        "held-{}-{pane}-{held_idx}",
                        if allow { "allow" } else { "deny" }
                    )))
                    .xsmall()
                    .icon(Icon::empty().path(format!("icons/{icon}.svg")))
                    .label(label)
                    .disabled(if allow { held["canApprove"] == false } else { held["cannotBan"] == true })
                    .when(allow && held["canApprove"] == false, |button| {
                        button.tooltip(crate::i18n::tr("chat.browser_cannot_approve"))
                    })
                    .on_click(move |_, _, _| {
                        send(json!({"request": "StreamerzChat", "op": "held", "platform": platform, "msgId": id, "allow": allow, "id": "chat:held"}));
                    })
            };
            clearance += 60.;
            out.push(
                div()
                    .id(SharedString::from(format!("held-card-{pane}-{held_idx}")))
                    .test_support()
                    .flex()
                    .flex_shrink_0()
                    .gap(px(SPACE_SM))
                    .px(px(SPACE_MD))
                    .py(px(SPACE_SM))
                    .border_b_1()
                    .border_color(theme.border)
                    .bg(theme.background)
                    .child(
                        div()
                            .w(px(SPACE_XS))
                            .rounded(px(2.))
                            .bg(brand_color(platform))
                            .flex_shrink_0(),
                    )
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .gap(px(SPACE_XS))
                            .min_w_0()
                            .child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(SPACE_SM))
                                    .caption()
                                    .text_color(theme.muted_foreground)
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(SPACE_XS))
                                            .min_w_0()
                                            .child(Icon::empty().path("icons/shield.svg").size_3().flex_shrink_0())
                                            .child(div().min_w_0().truncate().child(title)),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .gap(px(SPACE_XS))
                                            .flex_shrink_0()
                                            .child(decide(true, get("allow"), "check", id.clone()))
                                            .child(decide(false, get("deny"), "x", id.clone())),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .gap(px(SPACE_XS))
                                    .caption()
                                    .child(
                                        div()
                                            .flex_shrink_0()
                                            .font_weight(FontWeight::BOLD)
                                            .child(format!("{user}:")),
                                    )
                                    .child(
                                        div()
                                            .id(SharedString::from(format!("held-text-{pane}-{held_idx}")))
                                            .flex_1()
                                            .min_w_0()
                                            .truncate()
                                            .child(said)
                                            .when(!said_tip.is_empty(), |el| {
                                                el.tooltip(move |window, cx| {
                                                    Tooltip::new(said_tip.clone()).build(window, cx)
                                                })
                                            }),
                                    ),
                            ),
                    )
                    .into_any_element(),
            );
        }
        if !out.is_empty() {
            clearance += SPACE_SM;
        }
        (out, clearance)
    }

    /// Build a duration submenu (`Off` + presets) for a Twitch chat mode (`slow`, `follower`, `delay`).
    fn mode_duration_menu(
        mut menu: gpui_kit::component::menu::PopupMenu,
        platform: String,
        mode: &'static str,
        current: Option<u64>,
        off_label: String,
        presets: &Value,
    ) -> gpui_kit::component::menu::PopupMenu {
        let p_off = platform.clone();
        menu = menu.item(
            PopupMenuItem::new(off_label)
                .checked(current.is_none())
                .on_click(move |_, _, _| {
                    send(json!({
                        "request": "StreamerzChat",
                        "op": "mode",
                        "platform": p_off,
                        "mode": mode,
                        "enabled": false,
                        "id": "chat:mode",
                    }));
                }),
        );
        for choice in presets.as_array().into_iter().flatten() {
            let Some(val) = choice[0].as_u64() else {
                continue;
            };
            let label = choice[1].as_str().unwrap_or_default().to_owned();
            let p_val = platform.clone();
            menu = menu.item(
                PopupMenuItem::new(label)
                    .checked(current == Some(val))
                    .on_click(move |_, _, _| {
                        send(json!({
                            "request": "StreamerzChat",
                            "op": "mode",
                            "platform": p_val,
                            "mode": mode,
                            "enabled": true,
                            "value": val,
                            "id": "chat:mode",
                        }));
                    }),
            );
        }
        menu
    }

    /// Active chat restrictions strip above a composer (or at the bottom of the combined view),
    /// using shared pills when display-only and compact buttons + a mode menu when moderating.
    fn mode_strip(
        scope: &str,
        platform: &Value,
        texts: &Value,
        show_platform_name: bool,
        cx: &App,
    ) -> Option<AnyElement> {
        let items = platform["modeItems"].as_array().map(Vec::as_slice).unwrap_or(&[]);
        let can_moderate = platform["canModerateModes"] == true;
        if items.is_empty() && !can_moderate {
            return None;
        }
        let theme = cx.theme();
        let plat_id = platform["id"].as_str().unwrap_or("twitch").to_owned();
        let plat_name = platform["name"].as_str().unwrap_or_default().to_owned();
        let mut strip = div()
            .id(SharedString::from(format!("chat-mode-{scope}-{plat_id}")))
            .test_support()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(SPACE_XS))
            .px(px(SPACE_SM))
            .flex_shrink_0();
        if show_platform_name {
            strip = strip.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(SPACE_XS))
                    .flex_shrink_0()
                    .caption()
                    .text_color(theme.muted_foreground)
                    .child(
                        img(format!("brands/{plat_id}.svg"))
                            .id(SharedString::from(format!("chat-mode-brand-{scope}-{plat_id}")))
                            .size(px(14.))
                            .flex_shrink_0(),
                    )
                    .child(format!("{plat_name}:")),
            );
        }
        let off_label = texts["modesOff"].as_str().unwrap_or("Off").to_owned();
        for (idx, item) in items.iter().enumerate() {
            let mode_id = item["id"].as_str().unwrap_or_default();
            let icon = item["icon"].as_str().filter(|s| !s.is_empty()).unwrap_or("info");
            let label = item["label"].as_str().unwrap_or_default().to_owned();
            let el_id = SharedString::from(format!("chat-mode-item-{scope}-{plat_id}-{mode_id}-{idx}"));
            if !can_moderate {
                let tip = label.clone();
                strip = strip.child(
                    super::list::pill(el_id, Some(icon), Some(label), cx)
                        .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx)),
                );
                continue;
            }
            let button = Button::new(el_id)
                .xsmall()
                .ghost()
                .icon(Icon::empty().path(format!("icons/{icon}.svg")))
                .label(label.clone());
            let duration_cfg = match mode_id {
                "slow" => Some(("slow", texts["slowPresets"].clone())),
                "follower" => Some(("follower", texts["followerPresets"].clone())),
                "delay" => Some(("delay", texts["delayPresets"].clone())),
                _ => None,
            };
            if let Some((mode_key, presets)) = duration_cfg {
                let current = item["value"].as_u64();
                let p = plat_id.clone();
                let off = off_label.clone();
                strip = strip.child(button.tooltip(label).dropdown_menu(move |menu, _, _| {
                    Self::mode_duration_menu(menu, p.clone(), mode_key, current, off.clone(), &presets)
                }));
            } else {
                let tip = item["disableTip"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .unwrap_or(&label)
                    .to_owned();
                let p = plat_id.clone();
                let m = mode_id.to_owned();
                strip = strip.child(button.tooltip(tip).on_click(move |_, _, _| {
                    send(json!({
                        "request": "StreamerzChat",
                        "op": "mode",
                        "platform": p,
                        "mode": m,
                        "enabled": false,
                        "id": "chat:mode",
                    }));
                }));
            }
        }
        if can_moderate {
            let manage = texts["modesManage"].as_str().unwrap_or("Chat modes").to_owned();
            let state = platform["modeState"].clone();
            let texts_menu = texts.clone();
            let p_menu = plat_id.clone();
            let mut manage_btn = Button::new(SharedString::from(format!("chat-mode-manage-{scope}-{plat_id}")))
                .xsmall()
                .ghost()
                .icon(Icon::empty().path("icons/sliders-horizontal.svg"))
                .tooltip(manage.clone())
                .accessibility_label(manage.clone());
            if items.is_empty() {
                manage_btn = manage_btn.label(manage);
            }
            strip = strip.child(manage_btn.dropdown_menu(move |mut menu, window, cx| {
                let t = |key: &str| texts_menu[key].as_str().unwrap_or_default().to_owned();
                for (mode_key, label_key, icon) in [
                    ("shield", "modeShield", "shield"),
                    ("emote", "modeEmote", "smile"),
                    ("subscriber", "modeSubscriber", "star"),
                    ("unique", "modeUnique", "filter"),
                ] {
                    let active = state[mode_key] == true;
                    let p = p_menu.clone();
                    menu = menu.item(
                        PopupMenuItem::new(t(label_key))
                            .icon(Icon::empty().path(format!("icons/{icon}.svg")))
                            .checked(active)
                            .on_click(move |_, _, _| {
                                send(json!({
                                    "request": "StreamerzChat",
                                    "op": "mode",
                                    "platform": p,
                                    "mode": mode_key,
                                    "enabled": !active,
                                    "id": "chat:mode",
                                }));
                            }),
                    );
                }
                menu = menu.item(PopupMenuItem::separator());
                for (mode_key, label_key, presets_key) in [
                    ("follower", "modeFollower", "followerPresets"),
                    ("slow", "modeSlow", "slowPresets"),
                    ("delay", "modeDelay", "delayPresets"),
                ] {
                    let current = state[mode_key].as_u64();
                    let presets = texts_menu[presets_key].clone();
                    let off = t("modesOff");
                    let p = p_menu.clone();
                    menu = menu.submenu(t(label_key), window, cx, move |sub, _, _| {
                        Self::mode_duration_menu(sub, p.clone(), mode_key, current, off.clone(), &presets)
                    });
                }
                menu
            }));
        }
        Some(strip.into_any_element())
    }

    /// One column: its header, its banners, its lines, its active restrictions, and its send box.
    /// `platform` is `None` for the chats together, which have neither a header nor a send box
    /// (Message all answers there).
    fn column(&self, pane: usize, platform: Option<&Value>, cx: &mut Context<Self>) -> Div {
        let chat = &self.model["chat"];
        let texts = &chat["texts"];
        let text = |key: &str| texts[key].as_str().unwrap_or_default().to_owned();
        let theme = cx.theme().clone();
        let this = cx.entity();
        let framed = |content: Div| {
            content
                .rounded(theme.radius)
                .border_1()
                .border_color(theme.border)
                .bg(theme.table)
        };
        let mut column = div()
            .relative()
            .flex()
            .flex_col()
            .gap(px(SPACE_SM))
            .flex_1()
            .min_w_0()
            .min_h_0();
        if let Some(platform) = platform {
            column = column.child(self.head(platform, cx));
        }
        let (banners, banner_clearance) = self.column_banners(pane, platform.and_then(|p| p["id"].as_str()), cx);
        let overlay = (!banners.is_empty()).then(|| {
            div()
                .id(SharedString::from(format!("chat-banners-{pane}")))
                .test_support()
                .absolute()
                .top_0()
                .left_0()
                .right_0()
                .flex()
                .flex_col()
                .shadow_sm()
                .occlude()
                .children(banners)
                .into_any_element()
        });
        let empty = match platform {
            None => chat["connected"] == false && self.lines.is_empty(),
            Some(platform) => platform["connected"] == false && self.panes[pane].seqs.is_empty(),
        };
        let list = if chat["history"] == false || empty {
            let mut state = framed(div())
                .id(SharedString::from(format!("chat-list-{pane}")))
                .test_support()
                .relative()
                .overflow_hidden()
                .flex_1()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(SPACE_SM))
                .px(px(SPACE_LG))
                .text_color(theme.muted_foreground);
            if empty {
                // Accounts, and in the automation workspace Quick Configure beside it.
                let setup = text("quickConfigure");
                state = state.child(
                    super::notice::empty("message-square", &text("empty"), &text("emptyHelp"), cx).child(
                        div()
                            .flex()
                            .flex_wrap()
                            .justify_center()
                            .gap(px(SPACE_SM))
                            .child(
                                Button::new(SharedString::from(format!("chat-accounts-{pane}")))
                                    .small()
                                    .h(px(CONTROL_HEIGHT))
                                    .primary()
                                    .icon(Icon::empty().path("icons/user.svg"))
                                    .label(text("accounts"))
                                    .on_click(cx.listener(|_, _, _, cx| cx.emit(Go("Accounts".into())))),
                            )
                            .when(!setup.is_empty(), |line| {
                                line.child(
                                    Button::new(SharedString::from(format!("chat-setup-{pane}")))
                                        .small()
                                        .h(px(CONTROL_HEIGHT))
                                        .icon(Icon::empty().path("icons/sliders-horizontal.svg"))
                                        .label(setup)
                                        .on_click(cx.listener(|_, _, _, cx| cx.emit(Go("Quick Configure".into())))),
                                )
                            }),
                    ),
                );
            } else if chat["history"] == false {
                let about = if chat["canEnableHistory"] == true {
                    text("historyOffAbout")
                } else {
                    text("historyUnavailable")
                };
                state = state.child(
                    super::notice::empty("eye-off", &text("historyOff"), &about, cx)
                        .when(chat["canEnableHistory"] == true, |block| {
                            block.child(history_button(&text("enableHistory"), &about))
                        }),
                );
            }
            state
                .when_some(overlay, |el, overlay| el.child(overlay))
                .into_any_element()
        } else {
            let rows = this.clone();
            let scroller = self.panes[pane].scroller.clone();
            let mut scroller_el = MessageScroller::new(
                SharedString::from(format!("chat-lines-{pane}")),
                scroller,
                move |at, _, cx| rows.read(cx).row(pane, at, &rows, cx),
            )
            .with_row_style(StyleRefinement::default().pb_0().px_0())
            .with_jump_button_label(text("live"));
            if banner_clearance > 0. {
                scroller_el = scroller_el.with_list_style(StyleRefinement::default().pt(px(banner_clearance)));
            }
            let held = self.panes[pane].held;
            let paused = (self.panes[pane].paused.is_some() && held > 0).then(|| {
                div()
                    .absolute()
                    .bottom(px(SPACE_SM))
                    .left_0()
                    .right_0()
                    .flex()
                    .justify_center()
                    .child(
                        div()
                            .id(SharedString::from(format!("chat-paused-{pane}")))
                            .flex()
                            .items_center()
                            .gap(px(SPACE_XS))
                            .px(px(SPACE_MD))
                            .py(px(SPACE_XS))
                            .rounded_full()
                            .occlude()
                            .bg(cx.theme().secondary)
                            .border_1()
                            .border_color(cx.theme().border)
                            .text_size(px(FONT_CAPTION))
                            .line_height(px(LINE_CAPTION))
                            .child(Icon::empty().path("icons/pause.svg").size_3())
                            .child(text("paused").replace("{count}", &held.to_string())),
                    )
            });
            framed(div())
                .id(SharedString::from(format!("chat-list-{pane}")))
                .test_support()
                .relative()
                .overflow_hidden()
                .flex_1()
                .min_h_0()
                .on_hover(cx.listener(move |view, hovered: &bool, _, cx| view.hover_pane(pane, *hovered, cx)))
                .child(scroller_el)
                .when_some(paused, |el, paused| el.child(paused))
                .when_some(overlay, |el, overlay| el.child(overlay))
                .into_any_element()
        };
        column = column.child(list);
        let Some(platform) = platform else {
            // Combined view has no inline send box: show active restrictions (and moderator controls) at the bottom.
            let platforms = chat["platforms"].as_array().map(Vec::as_slice).unwrap_or(&[]);
            let present_count = platforms.iter().filter(|p| p["present"] == true).count();
            for p in platforms
                .iter()
                .filter(|p| p["connected"] == true && p["shown"] == true)
            {
                if let Some(strip) = Self::mode_strip("all", p, texts, present_count > 1, cx) {
                    column = column.child(strip);
                }
            }
            return column;
        };
        let id = platform["id"].as_str().unwrap_or_default().to_owned();
        // A chat that is down has no send box: it says so and offers to reconnect or hide it.
        if platform["connected"] == false {
            let (again, away) = (id.clone(), id.clone());
            return column.child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(SPACE_XS))
                    .h(px(CONTROL_HEIGHT))
                    .flex_shrink_0()
                    .child(div().caption().text_color(theme.muted_foreground).child(text("disconnected")))
                    .child(
                        Button::new(SharedString::from(format!("chat-reconnect-{pane}")))
                            .small()
                            .ghost()
                            .icon(Icon::empty().path("icons/refresh-cw.svg"))
                            .tooltip(text("reconnect"))
                            .accessibility_label(text("reconnect"))
                            .on_click(move |_, _, _| {
                                send(json!({"request": "StreamerzChat", "op": "reconnect", "platform": again, "id": "chat:reconnect"}))
                            }),
                    )
                    .child(
                        Button::new(SharedString::from(format!("chat-hide-{pane}")))
                            .small()
                            .ghost()
                            .icon(Icon::empty().path("icons/eye-off.svg"))
                            .tooltip(text("hideChat"))
                            .accessibility_label(text("hideChat"))
                            .on_click(move |_, _, _| {
                                send(json!({"request": "StreamerzChat", "op": "show", "platform": away, "shown": false, "id": "chat:show"}))
                            }),
                    ),
            );
        }
        // Active chat restrictions (and moderator controls) sit directly above this chat's send box.
        let scope = format!("pane-{pane}");
        if let Some(strip) = Self::mode_strip(&scope, platform, texts, false, cx) {
            column = column.child(strip);
        }
        // The send box: who sends, what, the emotes and Send.
        if let Some((seq, who, said)) = self.reply.clone().filter(|(seq, _, _)| {
            self.lines
                .iter()
                .any(|line| line["seq"] == *seq && line["platform"] == id.as_str())
        }) {
            let _ = seq;
            column = column.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(SPACE_SM))
                    .px(px(SPACE_SM))
                    .caption()
                    .text_color(theme.muted_foreground)
                    .child({
                        let rep = format!("@{who}: {said}");
                        let rep_tip = rep.clone();
                        div()
                            .id(SharedString::from(format!("pane-reply-{pane}")))
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(rep)
                            .when(!rep_tip.is_empty(), |el| {
                                el.tooltip(move |window, cx| Tooltip::new(rep_tip.clone()).build(window, cx))
                            })
                    })
                    .child(
                        Button::new(SharedString::from(format!("reply-cancel-{pane}")))
                            .xsmall()
                            .ghost()
                            .icon(Icon::empty().path("icons/x.svg"))
                            .tooltip(text("dontReply"))
                            .accessibility_label(text("dontReply"))
                            .on_click(cx.listener(|view, _, _, cx| {
                                view.reply = None;
                                cx.notify();
                            })),
                    ),
            );
        }
        let can_send = platform["send"] == true && chat["history"] != false;
        let input = self.panes[pane].input.clone();
        let typed = input.read(cx).value().to_string();
        let char_count = typed.chars().count();
        let limit = match id.as_str() {
            "twitch"
                if !typed.trim_start().starts_with('/')
                    || typed.trim_start().to_ascii_lowercase().starts_with("/me ") =>
            {
                Some((500usize, 400usize))
            }
            "tiktok" => Some((150usize, 120usize)),
            _ => None,
        };
        let mut composer = div()
            .flex()
            .items_center()
            .gap(px(SPACE_SM))
            .flex_shrink_0()
            .child(self.sender_button(platform, texts, cx))
            .child(
                div().flex_1().min_w_0().child(
                    Input::new(&input)
                        .small()
                        .disabled(!can_send)
                        .aria_label(text("sendPlaceholder"))
                        .token({
                            let owner = cx.entity().downgrade();
                            move |token, _, cx| emote_token(token, &owner, cx)
                        }),
                ),
            );
        if let Some((max_chars, _)) = limit.filter(|&(_, warn_at)| char_count >= warn_at) {
            composer = composer.child(
                div()
                    .id(SharedString::from(format!("chat-count-{pane}")))
                    .flex_shrink_0()
                    .caption()
                    .text_color(if char_count > max_chars {
                        theme.danger
                    } else {
                        theme.muted_foreground
                    })
                    .child(format!("{char_count}/{max_chars}")),
            );
        }
        let composer = composer
            .child({
                let is_picker_open = self.picker.is_some() && self.asking == Some(pane);
                let owner = cx.entity().downgrade();
                let owner_change = owner.clone();
                Popover::new(SharedString::from(format!("chat-emotes-popover-{pane}")))
                    .anchor(Anchor::BottomRight)
                    .open(is_picker_open)
                    .on_open_change(move |open, window, cx| {
                        let _ = owner_change.update(cx, |view, cx| {
                            if *open {
                                if can_send {
                                    view.open_picker(pane, window, cx);
                                }
                            } else {
                                view.close_picker(window, cx);
                            }
                        });
                    })
                    .trigger(
                        Button::new(SharedString::from(format!("chat-emotes-{pane}")))
                            .small()
                            .ghost()
                            .icon(Icon::empty().path("icons/smile.svg"))
                            .disabled(!can_send)
                            .tooltip(text("emoteTip"))
                            .accessibility_label(text("emoteTip")),
                    )
                    .content(move |_, _, cx| {
                        if let Some(chat) = owner.upgrade() {
                            if let Some(picker) = chat.read(cx).picker.clone() {
                                return div().child(picker).into_any_element();
                            }
                        }
                        div().into_any_element()
                    })
            })
            .child(
                Button::new(SharedString::from(format!("chat-send-{pane}")))
                    .small()
                    .ghost()
                    .child(
                        Icon::empty()
                            .path("icons/send-horizontal.svg")
                            .size(px(18.))
                            .text_color(if can_send {
                                theme.primary
                            } else {
                                theme.muted_foreground
                            }),
                    )
                    .disabled(!can_send)
                    .tooltip(text("send"))
                    .accessibility_label(text("send"))
                    .on_click(cx.listener(move |view, _, window, cx| view.submit(pane, window, cx))),
            );
        // The commands or names that fit what is typed, over the list above the box.
        if let Some(open) = self.suggest.as_ref().filter(|open| open.draft.pane == pane) {
            let mut popup = div()
                .absolute()
                .left_0()
                .bottom(px(CONTROL_HEIGHT + SPACE_SM))
                .w(px(420.))
                .max_w_full()
                .flex()
                .flex_col()
                .p(px(SPACE_SM))
                .rounded(theme.radius_lg)
                .border_1()
                .border_color(theme.border)
                .bg(theme.popover)
                .occlude()
                .child(
                    div()
                        .px(px(SPACE_SM))
                        .text_size(px(FONT_MICRO))
                        .line_height(px(LINE_MICRO))
                        .font_weight(FontWeight::BOLD)
                        .text_color(theme.muted_foreground)
                        .child(open.header.clone()),
                );
            for (index, row) in open.rows.iter().enumerate() {
                popup = popup.child(
                    div()
                        .id(("suggest", pane * 16 + index))
                        .flex()
                        .flex_col()
                        .px(px(SPACE_SM))
                        .py(px(SPACE_XS))
                        .rounded(theme.radius)
                        .cursor_pointer()
                        .when(index == open.at, |row| row.bg(theme.muted))
                        .hover(|row| row.bg(theme.muted))
                        .child(
                            div()
                                .flex()
                                .gap(px(SPACE_SM))
                                .items_center()
                                .when_some(row["url"].as_str(), |item, url| {
                                    item.children(picture(art(self.images.files(), Some(url)), 20., 1., cx))
                                })
                                .child(
                                    div()
                                        .font_weight(FontWeight::BOLD)
                                        .child(row["title"].as_str().unwrap_or_default().to_owned()),
                                )
                                .child(
                                    div()
                                        .text_color(theme.muted_foreground)
                                        .child(row["args"].as_str().unwrap_or_default().to_owned()),
                                ),
                        )
                        .when_some(
                            row["about"].as_str().filter(|about| !about.is_empty()),
                            |item, about| {
                                item.child(
                                    div()
                                        .caption()
                                        .text_color(theme.muted_foreground)
                                        .child(about.to_owned()),
                                )
                            },
                        )
                        .on_click(cx.listener(move |view, _, window, cx| {
                            if let Some(open) = view.suggest.as_mut().filter(|open| open.draft.pane == pane) {
                                open.at = index;
                                view.complete(window, cx);
                            }
                        })),
                );
            }
            column = column.child(popup);
        }
        column.child(composer)
    }
}

fn history_button(label: &str, help: &str) -> Button {
    Button::new("chat-history")
        .small()
        .h(px(CONTROL_HEIGHT))
        .label(label.to_owned())
        .tooltip(help.to_owned())
        .on_click(|_, _, _| {
            send(json!({"request": "StreamerzCoreSetting", "domain": "chat_options", "key": "keep_history", "value": true, "id": "chat:history"}));
        })
}

impl Render for ChatView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let narrow = f32::from(window.viewport_size().width) < 760.;
        let chat = &self.model["chat"];
        let texts = &chat["texts"];
        let text = |key: &str| texts[key].as_str().unwrap_or_default().to_owned();
        let theme = cx.theme().clone();
        let history_off = chat["historyDisabled"] == true;
        // The top bar: what the chat shows, then the page's actions.
        let mut shows = div()
            .flex()
            .items_center()
            .gap(px(SPACE_SM))
            .min_w_0()
            .when(narrow, |shows| shows.w_full())
            .child(div().child(text("show")));
        if let Some(select) = &self.view_select {
            shows = shows.child(
                div()
                    .when(narrow, |select| select.flex_1())
                    .when(!narrow, |select| select.w(px(136.)))
                    .child(Select::new(select).small()),
            );
        }
        if let Some(total) = chat["totalViewers"].as_str() {
            let breakdown: String = chat["viewersBreakdown"]
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .filter_map(|item| {
                            let plat = item.get(0)?.as_str()?;
                            let count = item.get(1)?.as_str()?;
                            Some(format!("{plat}: {count}"))
                        })
                        .collect::<Vec<_>>()
                        .join(", ")
                })
                .unwrap_or_default();
            let viewers_tip = if breakdown.is_empty() {
                format!("{}: {total}", text("viewers"))
            } else {
                format!("{}: {total} ({breakdown})", text("viewers"))
            };
            shows = shows.child(
                div()
                    .id("chat-total-viewers")
                    .flex()
                    .items_center()
                    .gap(px(SPACE_XS))
                    .px(px(SPACE_SM))
                    .py(px(SPACE_XS))
                    .rounded(theme.radius)
                    .caption()
                    .text_color(theme.muted_foreground)
                    .tooltip(move |window, cx| Tooltip::new(viewers_tip.clone()).build(window, cx))
                    .child(Icon::empty().path("icons/users.svg").size_3().flex_shrink_0())
                    .child(div().child(total.to_owned())),
            );
        }
        let action = |id: &'static str, label: String, icon: &'static str| {
            Button::new(id)
                .small()
                .h(px(CONTROL_HEIGHT))
                .min_w(px(if id == "message-all" { 135. } else { 84. }))
                .icon(Icon::empty().path(format!("icons/{icon}.svg")))
                .label(label.clone())
                .accessibility_label(label.clone())
                .tooltip(label)
        };
        let bar = div()
            .flex()
            .items_center()
            .gap(px(SPACE_SM))
            .flex_wrap()
            .flex_shrink_0()
            .when(present(chat).next().is_some(), |bar| bar.child(shows))
            .when(has_quick_actions(&chat["quickActions"]["global"]), |bar| {
                bar.child(quick_button("chat-quick-actions", chat["quickActions"]["global"].clone(), json!({"scope":"global"})))
            })
            .when(!narrow, |bar| {
                bar.child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_right()
                        .text_color(theme.muted_foreground)
                        .caption()
                        .when(chat["connected"] == true, |hint| hint.child(text("hint"))),
                )
            })
            .when(chat["connected"] == true, |bar| bar.child(
                action("message-all", text("messageAll"), "megaphone")
                    .disabled(self.message_platforms().next().is_none())
                    .on_click(cx.listener(|view, _, window, cx| {
                        view.reply = None;
                        view.message_all(window, cx);
                    })),
            ))
            .when(history_off && chat["connected"] == false && chat["canEnableHistory"] == true, |bar| {
                bar.child(history_button(&text("enableHistory"), &text("historyOffAbout")))
            })
            .child(Button::new("chat-floating").small().ghost().icon(Icon::empty().path("icons/app-window.svg"))
                .accessibility_label(crate::i18n::tr("floating.title").to_owned())
                .tooltip(crate::i18n::tr("floating.title").to_owned())
                .on_click(|_,_,_|send(json!({"request":"StreamerzCoreView","domain":"floating_chat","id":"chat:floating"}))))
            .child(
                Button::new("chat-options")
                    .small()
                    .h(px(CONTROL_HEIGHT))
                    .min_w(px(84.))
                    .accessibility_label(text("options"))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(SPACE_XS))
                            .child(text("options"))
                            .child(Icon::empty().path("icons/chevron-down.svg").size_3()),
                    )
                    .on_click(|_, _, _| {
                        send(json!({"request": "StreamerzCoreView", "domain": "chat_options", "id": "chat:options"}));
                    }),
            )
            .child({
                let enabled = chat["browserModerationEnabled"] == true;
                let title = if enabled { crate::i18n::tr("chat.browser_disable").to_owned() } else { text("browserModeration") };
                let mut tip = title.clone();
                let feeds = ["twitch", "youtube"].map(|platform| chat["browserFeeds"][platform].as_bool());
                if enabled {
                    for (platform, state) in ["Twitch", "YouTube"].into_iter().zip(feeds) {
                        let key = match state {
                            Some(true) => "chat.browser_feed_ready",
                            Some(false) => "chat.browser_feed_waiting",
                            None => "chat.browser_feed_off",
                        };
                        tip.push('\n');
                        tip.push_str(&crate::i18n::trf(key, &[("platform", platform)]));
                    }
                }
                let health = if feeds.contains(&Some(true)) { "up" } else if enabled { "busy" } else { "off" };
                let (_, color) = super::health::appearance(health, cx);
                Button::new("browser-moderation")
                    .small()
                    .h(px(CONTROL_HEIGHT))
                    .icon(Icon::empty().path("icons/shield.svg").text_color(color))
                    .accessibility_label(title.clone())
                    .tooltip(tip)
                    .on_click(move |_, _, _| {
                        send(json!({"request": "StreamerzChat", "op": "browser_setup", "shown": !enabled, "id": "chat:browser_setup"}));
                    })
            })
            .when(!self.lines.is_empty(), |bar| bar.child(action("chat-clear", text("clear"), "eraser").on_click(|_, _, _| {
                send(json!({"request": "StreamerzChat", "op": "clear", "id": "chat:clear"}));
            })));
        let mut page = div().size_full().flex().flex_col().gap(px(SPACE_SM)).body().child(bar);
        if let Some(notice) = &self.notice {
            page = page.child(super::notice::warn("chat-notice", notice, cx));
        }
        if history_off && chat["connected"] == true {
            page = page.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(SPACE_SM))
                    .px(px(SPACE_MD))
                    .py(px(SPACE_SM))
                    .rounded(theme.radius)
                    .bg(theme.muted.opacity(0.4))
                    .border_1()
                    .border_color(theme.border)
                    .caption()
                    .text_color(theme.muted_foreground)
                    .child(Icon::empty().path("icons/eye-off.svg").size_3p5().flex_shrink_0())
                    .child(div().child(text("off"))),
            );
        }
        let mut body = div().flex().gap(px(SPACE_SM)).flex_1().min_h_0();
        for (pane, platform) in columns(chat) {
            body = body.child(self.column(pane, platform, cx));
        }
        page.child(body)
    }
}

/// The one change that turns the rows `old` into `new`: the old rows replaced and how many come
/// instead. None when they have no row in common at either end (the pane starts over).
fn change(old: &[u64], new: &[u64]) -> Option<(std::ops::Range<usize>, usize)> {
    let start = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    let end = old[start..]
        .iter()
        .rev()
        .zip(new[start..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    (start + end > 0).then(|| (start..old.len() - end, new.len() - start - end))
}

#[cfg(test)]
mod tests {
    use super::{change, emote_spans, for_each_line_url, poll_choice_stat, tiktok_texts};
    use serde_json::json;

    // A TikTok line said Timeout and Ban with week-long choices TikTok doesn't have.
    #[test]
    fn a_tiktok_line_speaks_of_mutes_and_blocks() {
        let texts = json!({"timeout": "Timeout", "ban": "Ban...", "mute": "Mute", "block": "Block...",
            "timeouts": [[600, "10 minutes"]], "timeoutsTiktok": [[5, "5 seconds"], [0, "Until the live ends"]]});
        let tiktok = tiktok_texts(&texts);
        assert_eq!(tiktok["timeout"], "Mute");
        assert_eq!(tiktok["ban"], "Block...");
        assert_eq!(tiktok["timeouts"][1][0], 0);
        assert_eq!(texts["timeout"], "Timeout", "the other platforms keep theirs");
    }

    // A message deleted or pinned while the reader was scrolled up started the whole chat over and
    // took them to the newest line.
    #[test]
    fn a_line_removed_or_added_in_between_changes_only_its_place() {
        assert_eq!(change(&[1, 2, 3, 4], &[1, 2, 4]), Some((2..3, 0)));
        assert_eq!(change(&[1, 2, 4], &[1, 2, 3, 4]), Some((2..2, 1)));
        assert_eq!(change(&[1, 2, 3], &[1, 9, 3]), Some((1..2, 1)));
        assert_eq!(change(&[1, 2], &[3, 4]), None);
        assert_eq!(change(&[], &[1]), None);
    }

    /// The live pages follow docs/UI.md: type and gaps come from the theme tokens, never from a size or
    /// a half step written in place.
    #[test]
    fn the_live_pages_use_theme_tokens_for_type_and_spacing() {
        let banned = [
            ".text_xs(",
            ".text_sm(",
            ".text_lg(",
            "text_size(px(1",
            "line_height(px(1",
            "px(12.5)",
            "px(13.5)",
            "px(11.5)",
            ".gap_1(",
            ".gap_2(",
            ".gap_3(",
            "_0p5(",
            "_1p5(",
            ".h(px(26.))",
            ".min_h(px(26.))",
        ];
        for (name, source) in [
            ("chat.rs", include_str!("chat.rs")),
            ("log.rs", include_str!("log.rs")),
            ("tree.rs", include_str!("tree.rs")),
            ("actions.rs", include_str!("actions.rs")),
        ] {
            let code = source.split("#[cfg(test)]").next().unwrap_or_default();
            for word in banned {
                // A token name such as FONT_BODY has no digits: only a written size matches.
                assert!(
                    !code.contains(word),
                    "{name} writes `{word}` by hand: use the theme tokens"
                );
            }
        }
    }

    fn url(name: &str) -> String {
        format!("https://e/{name}")
    }

    #[test]
    fn a_finished_emote_word_becomes_a_picture_and_the_one_being_typed_waits() {
        let text = "hi Kappa LUL";
        let parts = [
            json!({"t": "hi "}),
            json!({"e": "Kappa", "u": url("Kappa")}),
            json!({"t": " "}),
            json!({"e": "LUL", "u": url("LUL")}),
        ];
        let spans = emote_spans(text, &parts, &[], Some(text.len())).unwrap();
        assert_eq!(spans, vec![(3..8, url("Kappa"))]);
        // With the caret elsewhere both are pictures.
        let spans = emote_spans(text, &parts, &[], Some(0)).unwrap();
        assert_eq!(spans, vec![(3..8, url("Kappa")), (9..12, url("LUL"))]);
    }

    #[test]
    fn a_picture_keeps_its_own_url_and_one_the_core_does_not_know_stays_while_alone() {
        let text = "mine Kappa ";
        let old = vec![
            (0..4, "https://picked/mine".to_owned()),
            (5..10, "https://picked/kappa".to_owned()),
        ];
        let parts = [
            json!({"t": "mine "}),
            json!({"e": "Kappa", "u": url("Kappa")}),
            json!({"t": " "}),
        ];
        let spans = emote_spans(text, &parts, &old, Some(text.len())).unwrap();
        assert_eq!(spans, old);
    }

    #[test]
    fn a_picture_whose_word_grew_goes_back_to_text() {
        // "Kappa" was a picture and an "s" was typed right after it.
        let text = "Kappas";
        let old = vec![(0..5, url("Kappa"))];
        assert_eq!(emote_spans(text, &[], &old, Some(6)).unwrap(), vec![]);
        // Grown into another emote: that one, once it is not being typed.
        let parts = [json!({"e": "Kappas", "u": url("Kappas")})];
        assert_eq!(emote_spans(text, &parts, &old, Some(6)).unwrap(), vec![]);
        assert_eq!(
            emote_spans(text, &parts, &old, None).unwrap(),
            vec![(0..6, url("Kappas"))]
        );
    }

    #[test]
    fn parts_of_other_text_are_ignored() {
        let parts = [json!({"t": "hello "}), json!({"e": "Kappa", "u": url("Kappa")})];
        assert_eq!(emote_spans("hello Kapp", &parts, &[], None), None);
        assert_eq!(emote_spans("hello Kappa more", &parts, &[], None), None);
    }

    #[test]
    fn emotes_next_to_brackets_and_emoji_are_pictures_too() {
        let text = "RainTime[PETPET] 😀 ";
        let parts = [
            json!({"e": "RainTime", "u": url("RainTime")}),
            json!({"t": "["}),
            json!({"e": "PETPET", "u": url("PETPET")}),
            json!({"t": "] "}),
            json!({"e": "😀", "u": url("smile")}),
            json!({"t": " "}),
        ];
        let spans = emote_spans(text, &parts, &[], Some(text.len())).unwrap();
        assert_eq!(
            spans,
            vec![(0..8, url("RainTime")), (9..15, url("PETPET")), (17..21, url("smile"))]
        );
    }

    #[test]
    fn emote_spans_rejects_mismatched_plain_text_and_ignores_invalid_old_utf8_ranges() {
        let parts = [json!({"t": "aaaa "}), json!({"e": "Kappa", "u": url("Kappa")})];
        assert_eq!(emote_spans("bbbb Kappa", &parts, &[], None), None);

        // Multi-byte UTF-8 text: invalid, reversed, empty, or mid-character old ranges never panic.
        let text = "héllo 😀";
        let old = vec![
            (0..1, url("mid-char")),
            (1..3, url("mid-char-2")),
            (std::ops::Range { start: 5, end: 3 }, url("reversed")),
            (2..2, url("empty")),
            (0..99, url("oob")),
            (7..10, url("mid-emoji")),
        ];
        assert_eq!(emote_spans(text, &[], &old, None), Some(vec![]));
    }

    #[test]
    fn poll_choice_stat_reads_core_count_field_and_marks_best() {
        let choice = json!({"label": "Yes", "count": 12, "share": 0.75, "best": true});
        assert_eq!(poll_choice_stat(&choice, false), (true, "75% (12)".to_owned()));
        assert_eq!(poll_choice_stat(&choice, true), (true, "12".to_owned()));

        let zero = json!({"label": "No", "count": 0, "share": 0.0, "best": true});
        assert_eq!(poll_choice_stat(&zero, false), (false, "0% (0)".to_owned()));

        let legacy = json!({"label": "Legacy", "votes": 4, "share": 0.25, "best": false});
        assert_eq!(poll_choice_stat(&legacy, false), (false, "25% (4)".to_owned()));
    }

    #[test]
    fn preview_artwork_is_requested_for_chat_and_the_user_card() {
        let line = json!({"links":[{"thumb":""},{"thumb":"https://i.ytimg.com/cover.jpg"}]});
        let mut urls = Vec::new();
        for_each_line_url(&line, |url| urls.push(url.to_owned()));
        assert_eq!(urls, ["https://i.ytimg.com/cover.jpg"]);
        assert_eq!(super::ChatView::card_urls(&json!({"messages":[line]})), urls);
    }

    #[test]
    fn line_url_collection_extracts_parts_badges_and_media() {
        let line = json!({
            "parts": [
                {"t": "hi "},
                {"e": "Kappa", "u": "https://e/kappa.png", "over": [{"e": "PETPET", "u": "https://e/pet.webp"}]}
            ],
            "badges": [{"url": "https://b/mod.png"}, {"url": ""}],
            "picture": "https://p/pic.png",
            "gif": "",
            "costIcon": "coins"
        });
        let mut urls = Vec::new();
        for_each_line_url(&line, |url| urls.push(url.to_owned()));
        assert_eq!(
            urls,
            vec![
                "https://e/kappa.png",
                "https://e/pet.webp",
                "https://b/mod.png",
                "https://p/pic.png",
                "coins"
            ]
        );
    }

    #[cfg(feature = "test-support")]
    mod ui {
        use super::super::{ChatView, MOST};
        use crate::controls::reads::Reads;
        use gpui_kit::component::WindowExt;
        use gpui_kit::test::TestWindowExt;
        use gpui_kit::{
            div, px, size, AppContext, Bounds, Entity, IntoElement, Keystroke, ParentElement, Render, Styled,
            TestAppContext, Window, WindowBounds, WindowHandle, WindowOptions,
        };
        use serde_json::json;

        struct ChatHost(Entity<ChatView>);
        impl Render for ChatHost {
            fn render(&mut self, _: &mut Window, _: &mut gpui_kit::Context<Self>) -> impl IntoElement {
                div().size_full().child(self.0.clone())
            }
        }

        fn base_chat(lines: Vec<serde_json::Value>, reset: bool, seq: u64) -> serde_json::Value {
            json!({
                "chat": {
                    "gen": 1,
                    "reset": reset,
                    "seq": seq,
                    "lines": lines,
                    "platforms": [
                        {"id": "twitch", "name": "Twitch", "present": true, "connected": true, "send": true, "room": {"name": "streamer", "picture": ""}, "sender": {"name": "me", "picture": ""}}
                    ],
                    "connected": true,
                    "history": true,
                    "view": "all",
                    "texts": {"sendPlaceholder": "Send"}
                }
            })
        }

        // The core leaves out what the window has: it stays, and what comes takes its place.
        #[gpui_kit::test]
        fn what_the_core_leaves_out_stays_as_it_was(cx: &mut TestAppContext) {
            let (window, chat) = new_chat(cx);
            let line = |seq: u64| json!({"seq": seq, "platform": "twitch", "user": "alice", "parts": [{"t": "hi"}]});
            let mut whole = base_chat(vec![line(1)], true, 1);
            whole["chat"]["page"] = 7.into();
            whole["chat"]["words"] = 8.into();
            whole["chat"]["hoverPause"] = false.into();
            cx.update_window(window.into(), |_, window, cx| {
                chat.update(cx, |view, cx| {
                    view.update_model(whole.clone(), window, cx);
                    let news = json!({"domain": "chat", "chat": {"gen": 1, "reset": false, "seq": 2, "lines": [line(2)],
                        "gone": [], "page": 7, "words": 8}});
                    view.update_model(news, window, cx);
                    assert_eq!(view.panes[0].seqs, [1, 2]);
                    for key in ["platforms", "texts", "view", "hoverPause"] {
                        assert_eq!(view.model["chat"][key], whole["chat"][key], "{key}");
                    }
                    let mut page = whole.clone();
                    page["chat"].as_object_mut().unwrap().remove("texts");
                    page["chat"]["reset"] = false.into();
                    page["chat"]["view"] = "side".into();
                    page["chat"]["page"] = 9.into();
                    view.update_model(page, window, cx);
                    assert_eq!(view.model["chat"]["view"], "side");
                    assert_eq!(view.model["chat"]["texts"], whole["chat"]["texts"]);
                    crate::SENT.with_borrow_mut(Vec::clear);
                    view.reads = Default::default();
                    view.refresh();
                    let asked = crate::SENT.with_borrow(|sent| sent[0].clone());
                    assert_eq!((&asked["page"], &asked["words"]), (&json!(9), &json!(8)));
                });
            })
            .unwrap();
        }

        // Every line on screen built its buttons on every draw, seen or not.
        #[gpui_kit::test]
        fn a_lines_buttons_are_built_under_the_mouse_and_kept_once_pressed(cx: &mut TestAppContext) {
            let (window, chat) = new_chat(cx);
            let line = |seq: u64| json!({"seq": seq, "platform": "twitch", "user": "alice", "time": "12:00", "acts": ["copy", "timeout"], "parts": [{"t": "hi"}]});
            cx.update_window(window.into(), |_, window, cx| {
                chat.update(cx, |view, cx| {
                    let mut model = base_chat(vec![line(1), line(2)], true, 2);
                    model["chat"]["hoverPause"] = false.into();
                    model["chat"]["texts"]["timeouts"] = json!([[60, "1 minute"]]);
                    view.update_model(model, window, cx);
                });
                window.render_frame(cx);
                let button = |row: usize, index: usize| ("line-act", row * 8 + index);
                assert!(window.try_find(button(0, 0)).is_none());
                window.hover(("time", 1usize), cx);
                window.render_frame(cx);
                assert!(window.try_find(button(0, 0)).is_some() && window.try_find(button(1, 0)).is_none());
                // Its menu stays open with the mouse on another line.
                window.click(button(0, 1), cx);
                window.render_frame(cx);
                window.hover(("time", 2usize), cx);
                window.render_frame(cx);
                assert!(window.try_find(button(0, 1)).is_some() && window.try_find(button(1, 1)).is_some());
            })
            .unwrap();
        }

        fn new_chat(cx: &mut TestAppContext) -> (WindowHandle<gpui_kit::base::Root>, Entity<ChatView>) {
            cx.update(|cx| {
                gpui_kit::init(cx);
                crate::theme::apply(true, cx);
            });
            let slot: std::rc::Rc<std::cell::RefCell<Option<Entity<ChatView>>>> =
                std::rc::Rc::new(std::cell::RefCell::new(None));
            let s = slot.clone();
            let window = cx.update(|cx| {
                let bounds = Bounds {
                    origin: gpui_kit::Point::default(),
                    size: size(px(800.), px(600.)),
                };
                let (window, _) = gpui_kit::open_window(
                    WindowOptions {
                        window_bounds: Some(WindowBounds::Windowed(bounds)),
                        ..Default::default()
                    },
                    cx,
                    move |window, cx| {
                        let initial = base_chat(Vec::new(), true, 0);
                        let chat = cx.new(|cx| ChatView::new(initial, window, cx));
                        *s.borrow_mut() = Some(chat.clone());
                        cx.new(|_| ChatHost(chat))
                    },
                )
                .expect("open test window");
                window.downcast::<gpui_kit::base::Root>().expect("root window")
            });
            let chat = slot.borrow().clone().expect("chat created");
            (window, chat)
        }

        // A busy chat moved under the mouse: a line couldn't be read or clicked before the next pushed it.
        #[gpui_kit::test]
        fn a_pane_holds_still_under_the_mouse_and_catches_up_when_it_leaves(cx: &mut TestAppContext) {
            let (window, chat) = new_chat(cx);
            let line = |seq: u64| json!({"seq": seq, "platform": "twitch", "user": "alice", "parts": [{"t": format!("msg {seq}")}]});
            cx.update_window(window.into(), |_, window, cx| {
                chat.update(cx, |view, cx| {
                    view.update_model(base_chat((1..=3).map(line).collect(), true, 3), window, cx);
                    view.hover_pane(0, true, cx);
                    assert!(view.panes[0].paused.is_some(), "it followed the newest line");
                    view.update_model(base_chat((4..=5).map(line).collect(), false, 5), window, cx);
                    assert_eq!(view.panes[0].seqs, [1, 2, 3]);
                    assert_eq!(view.panes[0].held, 2);
                    // The other panes go on.
                    assert!(view.panes[1..]
                        .iter()
                        .all(|pane| pane.platform != Some("twitch") || pane.seqs.len() == 5));
                    view.hover_pane(0, false, cx);
                    assert!(view.panes[0].paused.is_none());
                    assert_eq!(view.panes[0].seqs, [1, 2, 3, 4, 5]);
                    assert_eq!(view.panes[0].held, 0);
                });
            })
            .unwrap();
        }

        // Every group of lines a busy chat held under the mouse drew the whole window for "57 new".
        #[gpui_kit::test]
        fn lines_held_under_the_mouse_are_counted_once_a_second(cx: &mut TestAppContext) {
            let (window, chat) = new_chat(cx);
            let line = |seq: u64| json!({"seq": seq, "platform": "twitch", "user": "alice", "parts": [{"t": format!("msg {seq}")}]});
            let told = std::rc::Rc::new(std::cell::Cell::new(0));
            let count = told.clone();
            let _watch = cx.update(|cx| cx.observe(&chat, move |_, _| count.set(count.get() + 1)));
            let news = |model: serde_json::Value, cx: &mut TestAppContext| {
                told.set(0);
                cx.update_window(window.into(), |_, window, cx| {
                    chat.update(cx, |view, cx| view.update_model(model, window, cx));
                })
                .unwrap();
                cx.run_until_parked();
                told.get()
            };
            assert!(news(base_chat((1..=3).map(line).collect(), true, 3), cx) > 0);
            chat.update(cx, |view, cx| {
                view.hover_pane(0, true, cx);
            });
            for seq in 4..=20 {
                assert_eq!(news(base_chat(vec![line(seq)], false, seq), cx), 0);
            }
            cx.executor().advance_clock(super::super::COUNT);
            cx.run_until_parked();
            assert_eq!(told.get(), 1);
            assert_eq!(chat.read_with(cx, |view, _| view.panes[0].held), 17);
            // Something else on the page changed: it is drawn at once.
            let mut model = base_chat(vec![line(21)], false, 21);
            model["chat"]["stillEmotes"] = true.into();
            assert_eq!(news(model, cx), 1);
        }

        // A pane hovered while empty held every line out of sight ("2 new" over nothing): its first lines
        // show and the ones after wait.
        #[gpui_kit::test]
        fn a_pane_hovered_empty_shows_its_first_lines_and_holds_the_rest(cx: &mut TestAppContext) {
            let (window, chat) = new_chat(cx);
            let line = |seq: u64| json!({"seq": seq, "platform": "twitch", "user": "alice", "parts": [{"t": format!("msg {seq}")}]});
            cx.update_window(window.into(), |_, window, cx| {
                chat.update(cx, |view, cx| {
                    view.update_model(base_chat(vec![], true, 0), window, cx);
                    view.hover_pane(0, true, cx);
                    assert_eq!(view.panes[0].paused, None);
                    view.update_model(base_chat((1..=2).map(line).collect(), false, 2), window, cx);
                    assert_eq!(view.panes[0].seqs, [1, 2]);
                    assert_eq!(view.panes[0].paused, Some(2));
                    view.update_model(base_chat((3..=4).map(line).collect(), false, 4), window, cx);
                    assert_eq!(view.panes[0].seqs, [1, 2]);
                    assert_eq!(view.panes[0].held, 2);
                    view.hover_pane(0, false, cx);
                    assert_eq!(view.panes[0].seqs, [1, 2, 3, 4]);
                });
            })
            .unwrap();
        }

        // Holding still under the mouse can be turned off in the chat options.
        #[gpui_kit::test]
        fn a_pane_goes_on_under_the_mouse_when_the_option_is_off(cx: &mut TestAppContext) {
            let (window, chat) = new_chat(cx);
            let line = |seq: u64| json!({"seq": seq, "platform": "twitch", "user": "alice", "parts": [{"t": format!("msg {seq}")}]});
            cx.update_window(window.into(), |_, window, cx| {
                chat.update(cx, |view, cx| {
                    let mut model = base_chat((1..=3).map(line).collect(), true, 3);
                    model["chat"]["hoverPause"] = false.into();
                    view.update_model(model, window, cx);
                    view.hover_pane(0, true, cx);
                    assert!(view.panes[0].paused.is_none());
                    let mut model = base_chat((4..=5).map(line).collect(), false, 5);
                    model["chat"]["hoverPause"] = false.into();
                    view.update_model(model, window, cx);
                    assert_eq!(view.panes[0].seqs, [1, 2, 3, 4, 5]);
                });
            })
            .unwrap();
        }

        #[gpui_kit::test]
        fn turning_off_hover_pause_flushes_held_lines_without_new_messages(cx: &mut TestAppContext) {
            let (window, chat) = new_chat(cx);
            let line = |seq: u64| json!({"seq": seq, "platform": "twitch", "user": "alice", "parts": [{"t": format!("msg {seq}")}]});
            cx.update_window(window.into(), |_, window, cx| {
                chat.update(cx, |view, cx| {
                    view.update_model(base_chat((1..=2).map(line).collect(), true, 2), window, cx);
                    view.hover_pane(0, true, cx);
                    view.update_model(base_chat((3..=4).map(line).collect(), false, 4), window, cx);
                    assert_eq!(view.panes[0].seqs, [1, 2]);
                    assert_eq!(view.panes[0].held, 2);
                    // Disabling hoverPause with no fresh messages must immediately release held lines.
                    let mut off = base_chat(vec![], false, 4);
                    off["chat"]["hoverPause"] = false.into();
                    view.update_model(off, window, cx);
                    assert!(view.panes[0].paused.is_none());
                    assert_eq!(view.panes[0].held, 0);
                    assert_eq!(view.panes[0].seqs, [1, 2, 3, 4]);
                });
            })
            .unwrap();
        }

        #[gpui_kit::test]
        fn stale_incremental_read_after_reset_never_duplicates_chat_lines(cx: &mut TestAppContext) {
            let (window, chat) = new_chat(cx);
            let line = |seq: u64| json!({"seq": seq, "platform": "twitch", "user": "alice", "parts": [{"t": format!("msg {seq}")}]});
            cx.update_window(window.into(), |_, window, cx| {
                chat.update(cx, |view, cx| {
                    let old_token = view.read_token;
                    // Full page read arrives with lines 1..=3.
                    view.update_model(base_chat((1..=3).map(line).collect(), true, 3), window, cx);
                    assert_eq!(view.panes[0].seqs, [1, 2, 3]);
                    assert_ne!(view.read_token, old_token);

                    // A stale incremental reply tagged with the older token is ignored.
                    view.apply(
                        &format!("read:{old_token}"),
                        base_chat((1..=3).map(line).collect(), false, 3),
                        window,
                        cx,
                    );
                    assert_eq!(view.panes[0].seqs, [1, 2, 3]);

                    // Even an untagged incremental reply with overlapping seqs deduplicates cleanly.
                    view.apply("read", base_chat((2..=4).map(line).collect(), false, 4), window, cx);
                    assert_eq!(view.panes[0].seqs, [1, 2, 3, 4]);
                });
            })
            .unwrap();
        }

        // Scrolled up when the chat was cleared: the pane stayed at the top of the new lines.
        #[gpui_kit::test]
        fn a_pane_whose_lines_all_went_starts_over_at_the_newest(cx: &mut TestAppContext) {
            let (window, chat) = new_chat(cx);
            let line = |seq: u64| json!({"seq": seq, "platform": "twitch", "user": "alice", "parts": [{"t": format!("msg {seq}")}]});
            cx.update_window(window.into(), |_, window, cx| {
                chat.update(cx, |view, cx| {
                    view.update_model(base_chat((1..=3).map(line).collect(), true, 3), window, cx);
                    view.panes[0]
                        .scroller
                        .update(cx, |scroller, cx| scroller.scroll_to_item(0, cx));
                    assert!(!view.panes[0].scroller.read(cx).is_following_tail());
                    view.update_model(base_chat((10..=12).map(line).collect(), true, 12), window, cx);
                    assert_eq!(view.panes[0].seqs, [10, 11, 12]);
                    assert!(view.panes[0].scroller.read(cx).is_following_tail());
                });
            })
            .unwrap();
        }

        #[gpui_kit::test]
        fn chat_caps_history_syncs_panes_and_reports_view_and_held_errors(cx: &mut TestAppContext) {
            let (window, chat) = new_chat(cx);
            cx.update_window(window.into(), |_, window, cx| {
                // Feed MOST + 50 lines and verify history stays capped at MOST.
                let batch: Vec<_> = (1..=(MOST as u64 + 50))
                    .map(|seq| {
                        json!({
                            "seq": seq,
                            "platform": "twitch",
                            "user": "alice",
                            "parts": [{"t": format!("msg {seq}")}],
                            "costIcon": "coins"
                        })
                    })
                    .collect();
                chat.update(cx, |view, cx| {
                    view.update_model(base_chat(batch, false, MOST as u64 + 50), window, cx);
                });
                let view = chat.read(cx);
                assert_eq!(view.lines.len(), MOST);
                assert_eq!(view.lines[0]["seq"], 51);
                assert_eq!(view.panes[0].seqs.len(), MOST);
                assert_eq!(view.panes[1].seqs.len(), MOST);
                assert!(view.model["chat"]["lines"].is_null());

                // Non-HTTP costIcon ("coins") must not be queued for image downloads.
                chat.update(cx, |view, _| {
                    assert_eq!(view.images.next_batch(), None);
                });

                chat.update(cx, |view, cx| {
                    let line = json!({"seq": MOST as u64 + 51, "platform": "twitch"});
                    view.update_model(base_chat(vec![line], false, MOST as u64 + 51), window, cx);
                    assert_eq!(view.lines.len(), MOST);
                    assert_eq!(view.lines[0]["seq"], 52);
                    assert_eq!(view.panes[1].seqs.last(), Some(&(MOST as u64 + 51)));

                    let replacement = json!({"seq": 1, "platform": "twitch"});
                    view.update_model(base_chat(vec![replacement.clone()], true, 1), window, cx);
                    assert_eq!(view.lines, vec![replacement]);
                    assert_eq!(view.panes[0].seqs, vec![1]);
                    assert_eq!(view.panes[1].seqs, vec![1]);
                    assert!(view.model["chat"]["lines"].is_null());
                });

                // Errors from "view" and "held" are surfaced instead of swallowed.
                chat.update(cx, |view, cx| {
                    view.apply("view", json!({"status": "error", "error": "unknown view"}), window, cx);
                });
                assert_eq!(window.notifications(cx).len(), 1);
                chat.update(cx, |view, cx| {
                    view.apply("view", json!({"status": "ok"}), window, cx);
                });
                assert_eq!(window.notifications(cx).len(), 1, "a success raises nothing");
                chat.update(cx, |view, cx| {
                    view.apply(
                        "held",
                        json!({"status": "error", "error": "not held anymore"}),
                        window,
                        cx,
                    );
                });
                assert_eq!(window.notifications(cx).len(), 2);
            })
            .unwrap();
        }

        #[gpui_kit::test]
        fn chat_reissues_a_read_queued_while_the_previous_one_failed(cx: &mut TestAppContext) {
            let (window, chat) = new_chat(cx);
            cx.update_window(window.into(), |_, window, cx| {
                chat.update(cx, |view, cx| {
                    view.refresh();
                    view.refresh();
                    assert_eq!(view.reads, Reads::Asked(true));
                    view.apply("read", json!({"status": "error", "error": "Read failed."}), window, cx);
                    assert_eq!(window.notifications(cx).len(), 1);
                });
            })
            .unwrap();
            // The next one waits a moment, so a busy chat draws the page ten times a second at most.
            chat.read_with(cx, |view, _| assert_eq!(view.reads, Reads::Resting(true)));
            let pass = |then: Reads, cx: &mut TestAppContext| {
                cx.executor().advance_clock(crate::controls::reads::LINES);
                cx.run_until_parked();
                chat.read_with(cx, |view, _| assert_eq!(view.reads, then))
            };
            pass(Reads::Asked(false), cx);
            cx.update_window(window.into(), |_, window, cx| {
                chat.update(cx, |view, cx| {
                    view.apply("read", base_chat(Vec::new(), false, 0), window, cx);
                    assert_eq!(window.notifications(cx).len(), 1);
                });
            })
            .unwrap();
            pass(Reads::Idle, cx);
        }

        #[gpui_kit::test]
        fn message_all_requires_an_available_target_and_keeps_the_unsent_draft(cx: &mut TestAppContext) {
            let (window, chat) = new_chat(cx);
            cx.update_window(window.into(), |_, window, cx| {
                let mut model = base_chat(Vec::new(), false, 0);
                model["chat"]["platforms"][0]["send"] = false.into();
                chat.update(cx, |view, cx| view.update_model(model.clone(), window, cx));
                window.render_frame(cx);
                assert_eq!(window.find("message-all").disabled(), Some(true));

                model["chat"]["platforms"][0]["send"] = true.into();
                chat.update(cx, |view, cx| view.update_model(model, window, cx));
                window.render_frame(cx);
                assert_ne!(window.find("message-all").disabled(), Some(true));
                window.click("message-all", cx);
            })
            .unwrap();
            cx.run_until_parked();
            cx.update_window(window.into(), |_, window, cx| {
                window.render_frame(cx);
                assert_ne!(window.find("message-all-send").disabled(), Some(true));
                let bot = window.find("msg-all-bot").checked();
                window.click("msg-all-bot", cx);
                window.render_frame(cx);
                assert_ne!(window.find("msg-all-bot").checked(), bot);
                window.click("msg-all-plat-twitch", cx);
            })
            .unwrap();
            cx.run_until_parked();
            cx.update_window(window.into(), |_, window, cx| {
                window.render_frame(cx);
                assert_eq!(window.find("message-all-send").disabled(), Some(true));
                chat.update(cx, |view, cx| {
                    let input = view.all_input.clone();
                    input.update(cx, |input, cx| input.set_value("Keep this draft", window, cx));
                    view.submit_all(window, cx);
                    assert_eq!(input.read(cx).value(), "Keep this draft");
                    assert!(view.pending_sends.is_empty());
                });
                assert!(window.has_active_dialog(cx));
            })
            .unwrap();
        }

        #[gpui_kit::test]
        fn overlapping_chat_sends_keep_their_own_drafts(cx: &mut TestAppContext) {
            let (window, chat) = new_chat(cx);
            cx.update_window(window.into(), |_, window, cx| {
                chat.update(cx, |view, cx| {
                    let twitch = view.panes[1].input.clone();
                    let youtube = view.panes[2].input.clone();
                    let long = "a".repeat(501);
                    twitch.update(cx, |input, cx| input.set_value(long.clone(), window, cx));
                    view.submit(1, window, cx);
                    let twitch_id = *view.pending_sends.keys().next().unwrap();
                    youtube.update(cx, |input, cx| input.set_value("Second pane", window, cx));
                    view.submit(2, window, cx);
                    let youtube_id = *view.pending_sends.keys().find(|id| **id != twitch_id).unwrap();
                    youtube.update(cx, |input, cx| input.set_value("New draft", window, cx));
                    view.submit(2, window, cx);
                    assert_eq!(view.pending_sends.len(), 2);
                    assert_eq!(youtube.read(cx).value(), "New draft");

                    // The second request can finish first. It must leave the first draft recoverable.
                    let notice = "Sent as a regular message.";
                    view.apply(
                        &format!("send:{youtube_id}"),
                        json!({"status": "ok", "sent": ["youtube"], "notice": notice}),
                        window,
                        cx,
                    );
                    assert_eq!(view.notice.as_deref(), Some(notice));
                    assert_eq!(twitch.read(cx).value(), "");
                    view.apply(
                        &format!("send:{twitch_id}"),
                        json!({
                            "status": "error", "error": "Twitch messages can have up to 500 characters."
                        }),
                        window,
                        cx,
                    );
                    assert!(!window.notifications(cx).is_empty());
                    assert!(view.notice.is_none());
                    assert_eq!(twitch.read(cx).value(), long);
                    assert_eq!(youtube.read(cx).value(), "New draft");
                    assert!(view.pending_sends.is_empty());
                });
            })
            .unwrap();
        }

        #[gpui_kit::test]
        fn tab_completes_a_bare_emote_and_cycles_the_same_word(cx: &mut TestAppContext) {
            let (window, chat) = new_chat(cx);
            cx.update_window(window.into(), |_, window, cx| {
                chat.update(cx, |view, cx| {
                    let mut model = base_chat(Vec::new(), true, 0);
                    model["chat"]["view"] = "twitch".into();
                    view.update_model(model, window, cx);
                });
                window.render_frame(cx);
                let input = chat.read(cx).panes[1].input.clone();
                input.update(cx, |input, cx| {
                    input.set_value("hi Katxyz friend", window, cx);
                    input.set_cursor_position(gpui_kit::component::input::Position::new(0, 6), window, cx);
                });
            })
            .unwrap();
            cx.simulate_keystrokes(window.into(), "tab");
            cx.update_window(window.into(), |_, window, cx| {
                chat.update(cx, |view, cx| {
                    let (id, _, tab) = view.suggest_request.as_ref().unwrap();
                    assert!(tab);
                    view.apply(
                        &format!("suggest:{id}"),
                        json!({"status": "ok", "suggest": {
                            "start": 3, "end": 9, "rows": [{"fill": "KatOne"}, {"fill": "KatTwo"}]
                        }}),
                        window,
                        cx,
                    );
                    assert_eq!(view.panes[1].input.read(cx).value(), "hi KatOne friend");
                    assert!(view.suggest.is_none());
                });
            })
            .unwrap();
            cx.simulate_keystrokes(window.into(), "tab");
            cx.update_window(window.into(), |_, _, cx| {
                assert_eq!(chat.read(cx).panes[1].input.read(cx).value(), "hi KatTwo friend");
            })
            .unwrap();
        }

        #[gpui_kit::test]
        fn chat_suggestions_ignore_superseded_dismissed_and_moved_drafts(cx: &mut TestAppContext) {
            let (window, chat) = new_chat(cx);
            cx.update_window(window.into(), |_, window, cx| {
                chat.update(cx, |view, cx| {
                    let input = view.panes[1].input.clone();
                    let response = |fill| {
                        json!({"status": "ok", "suggest": {
                            "rows": [{"fill": fill, "title": fill}]
                        }})
                    };
                    input.update(cx, |input, cx| input.set_value("/ban", window, cx));
                    view.ask_suggest(1, cx);
                    let old = view.suggest_request.as_ref().unwrap().0;
                    input.update(cx, |input, cx| input.set_value("/timeout", window, cx));
                    view.ask_suggest(1, cx);
                    let current = view.suggest_request.as_ref().unwrap().0;
                    view.apply(&format!("suggest:{old}"), response("/ban"), window, cx);
                    assert!(view.suggest.is_none());
                    view.apply(&format!("suggest:{current}"), response("/timeout "), window, cx);
                    view.apply(&format!("suggest:{old}"), response("/ban"), window, cx);
                    assert_eq!(view.suggest.as_ref().unwrap().rows[0]["fill"], "/timeout ");

                    // A completion must not edit the draft after the caret moves.
                    input.update(cx, |input, cx| input.set_selected_range(0..0, cx));
                    view.complete(window, cx);
                    assert!(view.suggest.is_none());
                    assert_eq!(input.read(cx).value(), "/timeout");

                    view.ask_suggest(1, cx);
                    let dismissed = view.suggest_request.as_ref().unwrap().0;
                    view.suggest_key(1, &Keystroke::parse("escape").unwrap(), window, cx);
                    view.apply(&format!("suggest:{dismissed}"), response("/timeout"), window, cx);
                    assert!(view.suggest.is_none());
                    assert!(view.suggest_request.is_none());
                });
            })
            .unwrap();
        }

        #[gpui_kit::test]
        fn pins_polls_and_modes_stay_inside_their_own_columns_and_above_composer(cx: &mut TestAppContext) {
            let (window, chat) = new_chat(cx);
            let side_model = |view_mode: &str| {
                json!({
                    "chat": {
                        "gen": 1,
                        "reset": true,
                        "seq": 2,
                        "lines": [
                            {"seq": 1, "platform": "twitch", "user": "alice", "text": "hi", "parts": [{"t": "hi"}]},
                            {"seq": 2, "platform": "kick", "user": "bob", "text": "yo", "parts": [{"t": "yo"}]}
                        ],
                        "platforms": [
                            {
                                "id": "twitch", "name": "Twitch", "present": true, "connected": true, "shown": true, "send": true,
                                "modes": "Slow mode (5s)", "modeIcon": "timer",
                                "modeItems": [{"id": "slow", "label": "Slow mode (5s)", "icon": "timer"}],
                                "room": {"name": "alanzoka", "picture": ""},
                                "sender": {"name": "me", "picture": ""}
                            },
                            {
                                "id": "kick", "name": "Kick", "present": true, "connected": true, "shown": true, "send": true,
                                "modes": "Slow mode (3s)", "modeIcon": "timer",
                                "modeItems": [{"id": "slow", "label": "Slow mode (3s)", "icon": "timer"}],
                                "room": {"name": "YoDa", "picture": ""},
                                "sender": {"name": "me", "picture": ""}
                            }
                        ],
                        "pins": [
                            {
                                "platform": "kick", "msgId": "k1", "user": "Psibocotom",
                                "text": "Vila do Yodismo", "by": "Pinned by Psibocotom",
                                "when": "3:00 left", "canUnpin": false
                            }
                        ],
                        "held": [
                            {
                                "msgId": "h1", "user": "troll", "text": "held msg",
                                "title": "AutoMod held", "allow": "Allow", "deny": "Deny"
                            }
                        ],
                        "modes": ["Twitch: Slow mode (5s)", "Kick: Slow mode (3s)"],
                        "connected": true,
                        "history": true,
                        "view": view_mode,
                        "texts": {"sendPlaceholder": "Send", "show": "Show", "all": "All", "side": "Side by side"}
                    }
                })
            };

            cx.update_window(window.into(), |_, window, cx| {
                // 1. Side-by-side: Twitch is pane 1, Kick is pane 3.
                chat.update(cx, |view, cx| view.update_model(side_model("side"), window, cx));
                window.render_frame(cx);

                assert!(
                    window.try_find("pin-card-3-0").is_some(),
                    "Kick pin should render in Kick pane"
                );
                assert!(
                    window.try_find("pin-card-1-0").is_none(),
                    "Kick pin must not render in Twitch pane"
                );
                assert!(
                    window.try_find("held-card-1-0").is_some(),
                    "AutoMod held should render in Twitch pane"
                );
                assert!(
                    window.try_find("held-card-3-0").is_none(),
                    "AutoMod held must not render in Kick pane"
                );
                assert!(
                    window.try_find("chat-mode-pane-1-twitch").is_some(),
                    "Twitch mode should render in Twitch pane"
                );
                assert!(
                    window.try_find("chat-mode-pane-3-kick").is_some(),
                    "Kick mode should render in Kick pane"
                );

                let tw_list = window.find("chat-list-1").bounds();
                let kk_list = window.find("chat-list-3").bounds();
                let tw_held = window.find("held-card-1-0").bounds();
                let kk_pin = window.find("pin-card-3-0").bounds();
                let tw_mode = window.find("chat-mode-pane-1-twitch").bounds();
                let kk_mode = window.find("chat-mode-pane-3-kick").bounds();
                let tw_send = window.find("chat-send-1").bounds();
                let kk_send = window.find("chat-send-3").bounds();

                // Both framed chat boxes align at the exact same top edge; banners float on top inside each box.
                assert_eq!(tw_list.origin.y, kk_list.origin.y, "chat boxes must align at the top");
                assert!(
                    kk_pin.origin.x >= kk_list.origin.x && kk_pin.right() <= kk_list.right(),
                    "Kick pin must float inside Kick's chat box horizontally"
                );
                assert!(
                    kk_pin.origin.y >= kk_list.origin.y && kk_pin.origin.y <= kk_list.origin.y + px(16.),
                    "Kick pin must sit overlaid at the top of Kick's chat box"
                );
                assert!(
                    tw_held.origin.x >= tw_list.origin.x
                        && tw_held.right() <= tw_list.right()
                        && tw_held.origin.y >= tw_list.origin.y
                        && tw_held.origin.y <= tw_list.origin.y + px(16.),
                    "AutoMod held banner must float at the top of Twitch's chat box"
                );

                // Each mode indicator sits at the bottom of its own column, below the list and above the composer.
                assert!(
                    tw_mode.origin.y >= tw_list.bottom() - px(1.),
                    "Twitch mode must sit below Twitch list"
                );
                assert!(
                    tw_mode.bottom() <= tw_send.origin.y + px(4.),
                    "Twitch mode must sit above Twitch composer"
                );
                assert!(
                    tw_mode.right() <= kk_list.origin.x + px(1.),
                    "Twitch mode must stay in Twitch column"
                );

                assert!(
                    kk_mode.origin.y >= kk_list.bottom() - px(1.),
                    "Kick mode must sit below Kick list"
                );
                assert!(
                    kk_mode.bottom() <= kk_send.origin.y + px(4.),
                    "Kick mode must sit above Kick composer"
                );
                assert!(
                    kk_mode.origin.x >= tw_list.right(),
                    "Kick mode must stay in Kick column"
                );

                // 2. Single-platform Twitch view hides Kick's pin and Kick's mode.
                chat.update(cx, |view, cx| view.update_model(side_model("twitch"), window, cx));
                window.render_frame(cx);
                assert!(window.try_find("pin-card-3-0").is_none());
                assert!(window.try_find("pin-card-1-0").is_none());
                assert!(window.try_find("held-card-1-0").is_some());
                assert!(window.try_find("chat-mode-pane-1-twitch").is_some());
                assert!(window.try_find("chat-mode-pane-3-kick").is_none());

                // 3. Combined view shows banners in pane 0 and platform-named modes at the bottom.
                chat.update(cx, |view, cx| view.update_model(side_model("all"), window, cx));
                window.render_frame(cx);
                assert!(window.try_find("pin-card-0-0").is_some());
                assert!(window.try_find("chat-mode-all-twitch").is_some());
                assert!(window.try_find("chat-mode-all-kick").is_some());
                let all_list = window.find("chat-list-0").bounds();
                let all_mode = window.find("chat-mode-all-twitch").bounds();
                assert!(all_mode.origin.y >= all_list.bottom() - px(1.));
            })
            .unwrap();
        }

        #[gpui_kit::test]
        fn modified_overlaid_and_cheermote_parts_render_with_expected_layout(cx: &mut TestAppContext) {
            let dir = std::env::temp_dir().join(format!("streamerz-emote-mod-ui-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            let png = dir.join("sq.png");
            let img_buf = image::RgbaImage::from_pixel(28, 28, image::Rgba([0x40, 0xc0, 0x80, 0xff]));
            img_buf.save(&png).unwrap();
            let png_str = png.to_string_lossy().into_owned();
            let (window, chat) = new_chat(cx);
            let model = base_chat(
                vec![
                    json!({
                        "seq": 1,
                        "platform": "twitch",
                        "time": "17:16",
                        "user": "Ana",
                        "color": "#a855f7",
                        "parts": [
                            {"e": "Plain", "u": "https://e/plain"},
                            {"t": " "},
                            {"e": "Wide", "u": "https://e/wide", "mods": ["wide"]},
                            {"t": " "},
                            {"e": "Flipped", "u": "https://e/flip", "mods": ["flipX"], "over": [{"e": "Hat", "u": "https://e/hat"}]},
                            {"t": " "},
                            {"e": "Cheer100", "u": "https://e/cheer", "bits": 100, "color": "#9c3ee8"}
                        ]
                    }),
                    json!({
                        "seq": 2,
                        "platform": "twitch",
                        "time": "17:16",
                        "user": "Dani",
                        "color": "#22c55e",
                        "emoteOnly": true,
                        "parts": [{"e": "Plain", "u": "https://e/plain"}]
                    }),
                    json!({
                        "seq": 3,
                        "platform": "twitch",
                        "time": "17:16",
                        "user": "Eva",
                        "color": "#3b82f6",
                        "reply": {"user": "Ana", "text": "hello"},
                        "parts": [{"t": "replied"}]
                    }),
                    json!({
                        "seq": 4,
                        "platform": "twitch",
                        "time": "17:16",
                        "user": "Alex",
                        "emoteOnly": true,
                        "parts": [
                            {"e": "Plain", "u": "https://e/plain"},
                            {"e": "Plain", "u": "https://e/plain", "big": true}
                        ]
                    }),
                ],
                true,
                4,
            );
            let files = json!({"files": {
                "https://e/plain": png_str,
                "https://e/wide": png_str,
                "https://e/flip": png_str,
                "https://e/hat": png_str,
                "https://e/cheer": png_str,
            }});
            cx.update_window(window.into(), |_, window, cx| {
                chat.update(cx, |view, cx| {
                    view.update_model(model, window, cx);
                    view.apply("images", files, window, cx);
                });
                window.render_frame(cx);
                let plain_w = window.find(("emote-tip", 129usize)).bounds().size.width;
                let wide_w = window.find(("emote-tip", 130usize)).bounds().size.width;
                let flip_w = window.find(("emote-tip", 131usize)).bounds().size.width;
                let cheer_w = window.find(("emote-tip", 132usize)).bounds().size.width;
                assert!(
                    wide_w >= plain_w * 1.8,
                    "wide emote ({wide_w:?}) should be ~2x normal ({plain_w:?})"
                );
                assert!(flip_w >= plain_w * 0.9, "overlaid flipped emote should render");
                assert!(
                    cheer_w > plain_w,
                    "cheermote ({cheer_w:?}) should include bits label beside picture ({plain_w:?})"
                );
                let bounds = |id| window.find(("emote-tip", id)).bounds().size;
                assert_eq!(bounds(129_usize), bounds(257_usize));
                assert_eq!(bounds(129_usize), bounds(513_usize));
                assert_eq!(bounds(514_usize).height, bounds(513_usize).height * 3.0);
                // Names and timestamps remain aligned beside emotes and replies of every size.
                for (seq, at) in [(1usize, 0usize), (2, 1), (3, 2), (4, 3)] {
                    let time_b = window.find(("time", seq)).bounds();
                    let name_b = window.find(("name", seq)).bounds();
                    let logo_b = window.find(("logo", at)).bounds();
                    assert!(
                        (f32::from(name_b.origin.y) - f32::from(time_b.origin.y)).abs() <= 0.5,
                        "seq {seq}: name y ({:?}) must match timestamp y ({:?})",
                        name_b.origin.y,
                        time_b.origin.y
                    );
                    assert!(
                        (f32::from(logo_b.center().y) - f32::from(name_b.center().y)).abs() <= 1.0,
                        "seq {seq}: logo center ({:?}) must match name center ({:?})",
                        logo_b.center().y,
                        name_b.center().y
                    );
                }
            })
            .unwrap();
            let _ = std::fs::remove_dir_all(&dir);
        }
    }
}

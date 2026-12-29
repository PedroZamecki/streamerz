//! Changing how the messages look, in the window itself: a press on a name, a message or the space around them picks
//! it, and the tools under the bar change what is picked, everywhere at once. Nothing here is kept while it is locked.
use crate::pictures::Pictures;
use crate::pixels::{ink, Area, Canvas, Ink};
use crate::row::{self, Style};
use crate::text::{Font, Text};
use serde_json::{json, Value};
use streamerz_common::color::{mix, parse_hex, to_hex, Rgb, Tones};
use streamerz_common::design::{along, tidy, Arrange, Design, Frame, Part, EVEN, LOOKS, MARKS, PERSON};

/// The settings that are the look. The core saves these when the window says them.
pub const KEYS: [&str; 12] = [
    "look",
    "design",
    "textSize",
    "font",
    "foreground",
    "background",
    "opacity",
    "spacing",
    "timestamps",
    "badges",
    "avatars",
    "links",
];
const STEPS: usize = 60;
/// Of a tool, in points.
const HIGH: f32 = 28.;
/// What is said in parts of a hundred.
const PERCENT: [&str; 2] = ["opacity", "design.nameWidth"];
/// The room the tools need to be used, in points. A smaller window is lent it while they are open.
pub const LEAST: (i32, i32) = (400, 440);
const PARTS: [Part; 11] = [
    Part::Name,
    Part::Message,
    Part::Event,
    Part::Reply,
    Part::Time,
    Part::Platform,
    Part::Avatar,
    Part::Badges,
    Part::Emotes,
    Part::Title,
    Part::Row,
];
const SWATCHES: [u32; 24] = [
    0xffffff, 0xd4d4d8, 0x71717a, 0x18181b, 0x000000, 0xef4444, 0xf97316, 0xf59e0b, 0xeab308, 0x84cc16, 0x22c55e,
    0x10b981, 0x14b8a6, 0x06b6d4, 0x0ea5e9, 0x3b82f6, 0x6366f1, 0x8b5cf6, 0xa855f7, 0xd946ef, 0xec4899, 0xf43f5e,
    0x000080, 0xc0c0c0,
];

#[derive(Clone, PartialEq, Debug)]
enum Act {
    Undo,
    Redo,
    Reset,
    /// Opens a list or the colours under the tool.
    Open(Pop),
    Toggle(&'static str),
    Set(String, Value),
    Step(String, i32),
    /// Pulled sideways it counts.
    Scrub(String),
    /// Earlier or later among what comes before the message.
    Move(i32),
    Part(Option<Part>),
    Look(&'static str),
    /// The square of shades, the strip of hues, and the list's bar.
    Shade,
    Hue,
    Scroll,
    /// A message nobody wrote, and one after another.
    Test,
    Flow,
}
#[derive(Clone, PartialEq, Debug)]
enum Pop {
    Parts,
    Looks,
    Fonts(String),
    Colors(String),
    List(String, Vec<(&'static str, Value)>),
}
enum Face {
    Icon(&'static str),
    /// A word with an arrow, `wide` at most.
    Drop(String),
    Text(String),
    /// One of a list.
    Item(String),
    /// A colour, and what it is of. None: picked by itself.
    Swatch(&'static str, Option<Rgb>),
    /// What it says, and the longest it can: counting moves nothing.
    Count(String, String),
    /// Drawn in that font.
    InFont(String, String),
    Picture(Canvas),
    Color(Rgb),
    /// Drawn with the rest of its box.
    Bare,
}
struct Tool {
    area: Area,
    act: Act,
    face: Face,
    tip: &'static str,
    on: bool,
    off: bool,
    /// Beside its icon, when there is room for it.
    word: String,
}
struct Opened {
    pop: Pop,
    /// Of the tool it hangs from.
    from: Area,
    area: Area,
    tools: Vec<Tool>,
    /// How far the list is scrolled, how long it is and how much of it is seen.
    scroll: i32,
    long: i32,
    seen: i32,
    /// Hue, how strong, how bright.
    hsv: (f32, f32, f32),
    /// The list is this many side by side.
    across: i32,
}
/// What the pointer holds: the tool, where it was taken, and what it was then.
struct Held {
    act: Act,
    from: (i32, i32),
    was: f32,
    area: Area,
}

#[derive(Default)]
pub struct Editor {
    pub open: bool,
    /// None: all of it.
    part: Option<Part>,
    /// Its settings that are the look, as they are now.
    pub now: Value,
    undo: Vec<Value>,
    redo: Vec<Value>,
    words: Value,
    tools: Vec<Tool>,
    opened: Option<Opened>,
    over: Option<(bool, usize)>,
    held: Option<Held>,
    fonts: Vec<String>,
    /// Of the tools, in the window's pixels.
    pub tall: i32,
    /// How many changes were told to the core: an answer to an older one isn't news.
    pub turn: u64,
    /// Asked of the core: another message to try the look with.
    pub test: bool,
    /// They keep coming.
    pub flow: bool,
    /// A window of one text has no messages to try.
    lone: bool,
}

/// The first groups are there whatever is picked: what is picked, the look, back and forth, and trying it.
const HEAD: usize = 4;
/// Where the groups of tools go. Every line is as wide as there is room: none ends before the others.
struct Plan {
    lines: Vec<Line>,
    tall: i32,
}
struct Line {
    x: i32,
    y: i32,
    wide: i32,
    groups: usize,
}
impl Plan {
    /// For groups this wide, the first `head` of them always there.
    fn of(wide: &[i32], head: usize, room: i32, space: i32) -> Self {
        let (head, rest) = wide.split_at(head.min(wide.len()));
        let long = |all: &[i32]| all.iter().sum::<i32>() + space * (all.len() as i32 - 1).max(0);
        let put = |x: i32, y: i32, wide: i32, lines: Vec<usize>| {
            let line = move |(n, groups): (usize, usize)| Line {
                x,
                y: y + n as i32,
                wide,
                groups,
            };
            lines.into_iter().enumerate().map(line)
        };
        let above = Self::broken(head, room, space);
        let under = Self::broken(rest, room, space);
        let tall = above.len() + under.len();
        // Beside the others when that is shorter.
        for lines in 1..=2 {
            let least = if lines == 1 {
                long(head)
            } else {
                long(&head[..2]).max(long(&head[2..]))
            };
            let left = room - least - space * 2;
            if left < least.max(1) {
                continue;
            }
            let first = Self::broken(head, least, space);
            let mut beside = Self::broken(rest, left, space);
            if beside.len() < lines && rest.len() > 1 {
                // In two, as even as can be.
                let uneven = |at: &usize| (long(&rest[..*at]) - long(&rest[*at..])).abs();
                let at = (1..rest.len()).min_by_key(uneven).unwrap_or(1);
                beside = vec![at, rest.len() - at];
            }
            let fits = rest.iter().all(|wide| *wide <= left);
            // As many lines on both sides: none has nothing under it.
            if fits && beside.len() == lines && first.len() == lines && lines <= tall {
                let tall = lines as i32;
                let mut all: Vec<Line> = put(0, 0, least, first).collect();
                all.extend(put(least + space * 2, 0, left, beside));
                return Self { lines: all, tall };
            }
        }
        let start = above.len() as i32;
        let mut all: Vec<Line> = put(0, 0, room, above).collect();
        all.extend(put(0, start, room, under));
        Self {
            lines: all,
            tall: tall as i32,
        }
    }
    /// Whether it takes no more room than `other`, and everything is where it was: above, or beside.
    fn fits(&self, other: &Self) -> bool {
        let aside = |plan: &Self| plan.lines.iter().any(|line| line.x > 0);
        self.tall <= other.tall && aside(self) == aside(other)
    }
    /// How many go on each line: as few lines as can be, and those as full as one another.
    fn broken(wide: &[i32], room: i32, space: i32) -> Vec<usize> {
        // For the groups from each one on: how bad the best way is, and how many its first line has.
        let mut best = vec![(0u64, 0usize); wide.len() + 1];
        for from in (0..wide.len()).rev() {
            let mut long = -space;
            best[from] = (u64::MAX, 1);
            for (n, group) in wide[from..].iter().enumerate() {
                long += group + space;
                if long > room && n > 0 {
                    break;
                }
                let empty = (room - long).unsigned_abs() as u64;
                let bad = best[from + n + 1].0 + (1 << 40) + empty * empty;
                if bad < best[from].0 {
                    best[from] = (bad, n + 1);
                }
            }
        }
        let (mut at, mut lines) = (0, Vec::new());
        while at < wide.len() {
            lines.push(best[at].1);
            at += best[at].1;
        }
        lines
    }
}

/// What drawing needs from the window.
pub struct Kit<'a> {
    pub text: &'a mut Text,
    pub pictures: &'a mut Pictures,
    pub style: &'a Style,
    pub samples: Vec<Value>,
}

fn hsv(c: Rgb) -> (f32, f32, f32) {
    let (most, least) = (c[0].max(c[1]).max(c[2]), c[0].min(c[1]).min(c[2]));
    let far = most - least;
    let hue = if far == 0. {
        0.
    } else if most == c[0] {
        ((c[1] - c[2]) / far).rem_euclid(6.)
    } else if most == c[1] {
        (c[2] - c[0]) / far + 2.
    } else {
        (c[0] - c[1]) / far + 4.
    };
    (hue / 6., if most == 0. { 0. } else { far / most }, most)
}
fn rgb((h, s, v): (f32, f32, f32)) -> Rgb {
    let of = |n: f32| {
        let k = (n + h * 6.).rem_euclid(6.);
        v - v * s * k.min(4. - k).clamp(0., 1.)
    };
    [of(5.), of(3.), of(1.)]
}
/// The least and the most of a number, and how much a press on its signs is.
fn range(key: &str) -> (i32, i32, i32) {
    match key {
        "textSize" => (10, 40, 1),
        "opacity" => (0, 100, 5),
        "design.nameWidth" => (10, 80, 1),
        "design.row.border" => (0, 12, 1),
        "design.row.round" => (0, 48, 2),
        "design.row.padX" | "design.row.padY" | "design.row.gap" => (0, 64, 1),
        _ if key.ends_with(".outline") => (0, 6, 1),
        "design.platform.size" | "design.avatar.size" | "design.badges.size" | "design.emotes.size" => (8, 160, 2),
        _ => (6, 96, 1),
    }
}
/// The steps to a setting: `design.name.size`.
fn put(all: &mut Value, key: &str, value: Value) {
    let mut at = all;
    for step in key.split('.') {
        if !at.is_object() {
            *at = json!({});
        }
        at = &mut at[step];
    }
    *at = value;
}
fn get<'a>(all: &'a Value, key: &str) -> &'a Value {
    let mut steps = key.split('.');
    steps.try_fold(all, |at, step| at.get(step)).unwrap_or(&Value::Null)
}

impl Editor {
    pub fn configure(&mut self, words: Option<&Value>, settings: &Value) {
        if let Some(words) = words {
            self.words.clone_from(words);
        }
        self.lone = settings["content"] == "text";
        self.now = KEYS
            .iter()
            .filter_map(|key| Some(((*key).to_owned(), settings.get(key)?.clone())))
            .collect::<serde_json::Map<_, _>>()
            .into();
    }
    /// A setting this window isn't done telling the core about stays as it is here.
    pub fn keep(&self, settings: &mut Value) {
        for (key, value) in self.now.as_object().into_iter().flatten() {
            settings[key] = value.clone();
        }
    }
    pub fn word(&self, key: &str) -> String {
        self.words[key].as_str().unwrap_or(key).to_owned()
    }
    pub fn show(&mut self, part: Option<Part>) {
        self.open = true;
        self.part = part;
        self.opened = None;
        self.over = None;
    }
    pub fn hide(&mut self) {
        *self = Self {
            now: self.now.take(),
            words: self.words.take(),
            turn: self.turn,
            lone: self.lone,
            ..Default::default()
        };
    }
    pub fn picked(&self) -> Option<Part> {
        self.part.filter(|_| self.open)
    }

    /// A setting as it is drawn now, whether the user, the look or the window said it.
    fn value(&self, key: &str, style: &Style) -> Value {
        match key.strip_prefix("design.") {
            Some(key) => get(&json!(style.design), key).clone(),
            None => get(&self.now, key).clone(),
        }
    }
    fn number(&self, key: &str, style: &Style) -> i32 {
        let said = self.value(key, style).as_i64().unwrap_or_default() as i32;
        let text = self.now["textSize"].as_i64().unwrap_or(16) as f32;
        let usual = |n: f32| (text * n / 13.).round() as i32;
        match key {
            "design.row.gap" => said + self.now["spacing"].as_i64().unwrap_or_default() as i32,
            _ if said != 0 || !key.ends_with(".size") => said,
            "design.time.size" | "design.reply.size" => usual(12.),
            "design.badges.size" | "design.platform.size" => usual(16.),
            "design.avatar.size" if style.design.avatar.aside => usual(30.),
            "design.avatar.size" => usual(18.),
            "design.emotes.size" => usual(24.),
            _ => text as i32,
        }
    }
    fn set(&mut self, key: &str, value: Value) {
        if key == "textSize" {
            // Everything grows, what has a size of its own too.
            let by = value.as_i64().unwrap_or(16) - self.now["textSize"].as_i64().unwrap_or(16);
            for part in ["name", "message", "event", "reply", "time"] {
                let size = &mut self.now["design"][part]["size"];
                if let Some(had) = size.as_i64().filter(|had| *had > 0) {
                    *size = (had + by).clamp(6, 96).into();
                }
            }
        }
        // What is said of all of it is of every part, as one's own words over it would be.
        match key {
            "design.row.gap" => self.now["spacing"] = 0.into(),
            "foreground" => self.now["design"]["message"]["color"] = Value::Null,
            "font" => {
                for part in ["name", "message", "event", "reply", "time"] {
                    self.now["design"][part]["font"] = Value::Null;
                }
            }
            _ => {}
        }
        // Looking for what isn't there leaves nothings behind.
        tidy(&mut self.now["design"]);
        put(&mut self.now, key, value);
    }
    fn step(&mut self, key: &str, by: i32, style: &Style) {
        let (least, most, step) = range(key);
        let next = (self.number(key, style) + by * step).clamp(least, most);
        self.set(key, next.into());
    }
    fn remember(&mut self) {
        if self.undo.len() >= STEPS {
            self.undo.remove(0);
        }
        self.undo.push(self.now.clone());
        self.redo.clear();
    }

    // ---- what the pointer does

    fn at(&self, x: i32, y: i32) -> Option<(bool, usize)> {
        if let Some(opened) = self.opened.as_ref().filter(|opened| opened.area.has(x, y)) {
            let view = Area::new(opened.area.x, opened.area.y, opened.area.w, opened.seen + 8);
            return Some((
                true,
                opened
                    .tools
                    .iter()
                    .rposition(|tool| tool.area.has(x, y) && (opened.long == 0 || view.has(x, y)))
                    .unwrap_or(usize::MAX),
            ));
        }
        let found = self.tools.iter().position(|tool| tool.area.has(x, y));
        found.map(|at| (false, at))
    }
    fn tool(&self, at: (bool, usize)) -> Option<&Tool> {
        if at.0 {
            self.opened.as_ref()?.tools.get(at.1)
        } else {
            self.tools.get(at.1)
        }
    }
    /// Whether the point is the tools' or of what hangs from them.
    pub fn has(&self, x: i32, y: i32) -> bool {
        self.open && (self.at(x, y).is_some() || self.tools.first().is_some_and(|tool| y < tool.area.y + self.tall))
    }
    /// Whether what is there is pulled sideways.
    pub fn slides(&self, x: i32, y: i32) -> bool {
        self.at(x, y)
            .and_then(|at| self.tool(at))
            .is_some_and(|tool| matches!(tool.act, Act::Scrub(_)))
    }
    pub fn hover(&mut self, at: Option<(i32, i32)>) -> bool {
        let over = at.and_then(|(x, y)| self.at(x, y)).filter(|_| self.open);
        std::mem::replace(&mut self.over, over) != over
    }
    /// Closes what hangs from a tool. False: nothing did.
    pub fn close(&mut self) -> bool {
        self.fonts = Vec::new();
        self.opened.take().is_some()
    }
    /// The button went down on the tools. True: something changed.
    pub fn press(&mut self, x: i32, y: i32, style: &Style) -> bool {
        let Some(at) = self.at(x, y) else {
            return self.close();
        };
        let Some(tool) = self.tool(at).filter(|tool| !tool.off) else {
            return !at.0 && self.close();
        };
        let (act, area) = (tool.act.clone(), tool.area);
        let same = matches!(&act, Act::Open(pop) if self.opened.as_ref().is_some_and(|opened| opened.pop == *pop));
        if !at.0 {
            self.close();
        }
        let mut was = 0.;
        match &act {
            Act::Undo => {
                if let Some(before) = self.undo.pop() {
                    self.redo.push(std::mem::replace(&mut self.now, before));
                }
            }
            Act::Redo => {
                if let Some(after) = self.redo.pop() {
                    self.undo.push(std::mem::replace(&mut self.now, after));
                }
            }
            Act::Reset => {
                self.remember();
                let look = self.now["look"].as_str().unwrap_or(LOOKS[0]).to_owned();
                self.wear(&look);
            }
            Act::Look(look) => {
                self.remember();
                self.wear(look);
            }
            Act::Open(pop) if !same => self.unfold(pop.clone(), area, style),
            Act::Toggle(key) => {
                self.remember();
                let on = self.value(key, style) == true;
                self.set(key, (!on).into());
            }
            Act::Set(key, value) => {
                self.remember();
                self.set(key, value.clone());
                if let Some(opened) = &mut self.opened {
                    if let Some(color) = value.as_str().and_then(parse_hex) {
                        opened.hsv = hsv(color);
                    }
                }
            }
            Act::Step(key, by) => {
                self.remember();
                self.step(key, *by, style);
            }
            Act::Scrub(key) => {
                self.remember();
                was = self.number(key, style) as f32;
            }
            Act::Move(by) => {
                self.remember();
                self.shift(*by, style);
            }
            Act::Part(part) => {
                self.part = *part;
                self.close();
            }
            Act::Shade | Act::Hue => self.remember(),
            Act::Test => self.test = true,
            Act::Flow => self.flow = !self.flow,
            Act::Scroll => was = self.opened.as_ref().map_or(0., |opened| opened.scroll as f32),
            Act::Open(_) => {}
        }
        self.held = Some(Held {
            act,
            from: (x, y),
            was,
            area,
        });
        self.pull(x, y);
        true
    }
    fn wear(&mut self, look: &str) {
        for (key, value) in along(look).as_object().into_iter().flatten() {
            self.now[key] = value.clone();
        }
    }
    fn shift(&mut self, by: i32, style: &Style) {
        let mut order = style.design.order.clone();
        let at = order.iter().position(|part| Some(*part) == self.part);
        let Some(at) = at else { return };
        // Past the next one that is seen: moving over what isn't there looks like nothing happened.
        let mut to = at as i32 + by;
        while (0..order.len() as i32).contains(&to) && !self.seen(order[to as usize], style) {
            to += by;
        }
        if (0..order.len() as i32).contains(&to) {
            let part = order.remove(at);
            order.insert(to as usize, part);
            self.set("design.order", json!(order));
        }
    }
    fn seen(&self, part: Part, style: &Style) -> bool {
        let d = &style.design;
        match part {
            Part::Time => style.time && !d.time.hide,
            Part::Platform => !d.platform.hide,
            Part::Avatar => style.avatars && !d.avatar.hide,
            Part::Badges => style.badges && !d.badges.hide,
            Part::Name => !d.name.hide,
            Part::Reply => !d.reply.hide,
            _ => true,
        }
    }
    /// The pointer moved with the button down. True: something changed.
    pub fn pull(&mut self, x: i32, y: i32) -> bool {
        let Some(held) = &self.held else { return false };
        let area = held.area;
        let along = |at: i32, from: i32, long: i32| ((at - from) as f32 / long.max(1) as f32).clamp(0., 1.);
        match held.act.clone() {
            Act::Scrub(key) => {
                let (least, most, step) = range(&key);
                // A long way for a few numbers, a short one for many.
                let slow = if most - least > 60 { 3. } else { 8. };
                let steps = ((x - held.from.0) as f32 / slow).round() as i32;
                let next = (held.was as i32 + steps * step).clamp(least, most);
                self.set(&key, next.into());
            }
            Act::Shade | Act::Hue => {
                let hue = held.act == Act::Hue;
                let Some(opened) = &mut self.opened else { return false };
                if hue {
                    opened.hsv.0 = along(x, area.x, area.w).min(0.999);
                    // A grey has no hue to change.
                    if opened.hsv.1 < 0.05 {
                        opened.hsv.1 = 0.8;
                    }
                    if opened.hsv.2 < 0.1 {
                        opened.hsv.2 = 0.9;
                    }
                } else {
                    opened.hsv.1 = along(x, area.x, area.w);
                    opened.hsv.2 = 1. - along(y, area.y, area.h);
                }
                let color = to_hex(rgb(opened.hsv));
                if let Pop::Colors(key) = &opened.pop {
                    let key = key.clone();
                    self.set(&key, color.into());
                }
            }
            Act::Scroll => {
                let (from, was) = (held.from.1, held.was);
                let Some(opened) = &mut self.opened else { return false };
                let by = (y - from) as f32 * opened.long as f32 / opened.seen.max(1) as f32;
                opened.scroll = (was + by) as i32;
            }
            _ => return false,
        }
        true
    }
    /// The button was let go. What to tell the core, when anything changed.
    pub fn release(&mut self) {
        self.held = None;
    }
    /// The wheel turned: a list goes on, a number counts. True: something changed.
    pub fn wheel(&mut self, x: i32, y: i32, by: i32, style: &Style) -> bool {
        let Some(at) = self.at(x, y).filter(|_| self.open) else {
            return false;
        };
        if at.0 {
            if let Some(opened) = self.opened.as_mut().filter(|opened| opened.long > 0) {
                opened.scroll += by * 56;
                return true;
            }
            return false;
        }
        // Any of a number's three.
        let near = [at.1, at.1 + 1, at.1.wrapping_sub(1)];
        let key = near.into_iter().find_map(|at| match &self.tools.get(at)?.act {
            Act::Scrub(key) => Some(key.clone()),
            _ => None,
        });
        let own = self
            .tool(at)
            .is_some_and(|tool| matches!(tool.act, Act::Scrub(_) | Act::Step(..)));
        let Some(key) = key.filter(|_| own) else { return false };
        self.remember();
        self.step(&key, -by, style);
        true
    }
    /// The name's column is pulled wider or narrower.
    pub fn split(&mut self, percent: i32, first: bool) {
        if first {
            self.remember();
        }
        self.set("design.nameWidth", percent.clamp(10, 80).into());
    }

    fn unfold(&mut self, pop: Pop, from: Area, style: &Style) {
        let color = match &pop {
            Pop::Colors(key) => self.color(key, style),
            _ => None,
        };
        self.opened = Some(Opened {
            pop,
            from,
            area: Area::new(0, 0, 0, 0),
            tools: Vec::new(),
            scroll: i32::MIN,
            long: 0,
            seen: 0,
            hsv: hsv(color.unwrap_or([0.2, 0.5, 1.])),
            across: 1,
        });
    }
    fn color(&self, key: &str, style: &Style) -> Option<Rgb> {
        let value = self.value(key, style);
        let text = value.as_str()?;
        if text == PERSON {
            Some(style.tones.primary)
        } else {
            parse_hex(text).filter(|_| !text.is_empty())
        }
    }

    /// The middle of the first tool that says this under the pointer.
    #[cfg(test)]
    pub fn find(&self, tip: &str) -> Option<(i32, i32)> {
        let area = self.tools.iter().find(|tool| tool.tip == tip)?.area;
        Some((area.x + area.w / 2, area.y + area.h / 2))
    }

    /// Where each tool is, and what it does.
    #[cfg(test)]
    pub fn places(&self) -> Vec<(Area, String)> {
        let place = |tool: &Tool| (tool.area, format!("{:?}", tool.act));
        self.tools.iter().map(place).collect()
    }

    /// The middle of every tool, and of everything that hangs from the open one.
    #[cfg(test)]
    pub fn all(&self) -> Vec<(i32, i32)> {
        let hung = self.opened.iter().flat_map(|opened| &opened.tools);
        let middle = |tool: &Tool| (tool.area.x + tool.area.w / 2, tool.area.y + tool.area.h / 2);
        self.tools.iter().chain(hung).map(middle).collect()
    }

    // ---- what there is to press

    /// The tools for what is picked, in groups that stay together on a line.
    fn groups(&self, style: &Style) -> Vec<Vec<Tool>> {
        let d = &style.design;
        let none = Area::new(0, 0, 0, 0);
        let tool = |act: Act, face: Face, tip: &'static str| Tool {
            area: none,
            act,
            face,
            tip,
            on: false,
            off: false,
            word: String::new(),
        };
        let toggle = |key: &'static str, icon: &'static str, tip: &'static str| Tool {
            on: self.value(key, style) == true,
            ..tool(Act::Toggle(key), Face::Icon(icon), tip)
        };
        let shown = |key: &'static str, on: bool| Tool {
            on: false,
            ..tool(
                Act::Toggle(key),
                Face::Icon(if on { "eye" } else { "eye-off" }),
                if on { "hide" } else { "show" },
            )
        };
        let count = |key: &str, tip: &'static str| {
            let now = self.number(key, style);
            let (least, most, _) = range(key);
            let says = |n: i32| {
                let sign = if PERCENT.contains(&key) { "%" } else { "" };
                format!("{} {n}{sign}", self.word(tip))
            };
            vec![
                Tool {
                    off: now <= least,
                    ..tool(Act::Step(key.into(), -1), Face::Icon("minus"), tip)
                },
                tool(Act::Scrub(key.into()), Face::Count(says(now), says(most)), "pull"),
                Tool {
                    off: now >= most,
                    ..tool(Act::Step(key.into(), 1), Face::Icon("plus"), tip)
                },
            ]
        };
        let color = |key: &str, icon: &'static str, tip: &'static str| {
            let face = Face::Swatch(icon, self.color(key, style));
            tool(Act::Open(Pop::Colors(key.into())), face, tip)
        };
        let list = |key: &str, all: Vec<(&'static str, Value)>, tip: &'static str| {
            let now = self.value(key, style);
            let name = all
                .iter()
                .find(|(_, value)| *value == now)
                .map_or(tip, |(name, _)| name);
            tool(Act::Open(Pop::List(key.into(), all)), Face::Drop(self.word(name)), tip)
        };
        let aligns = |key: &str, all: &[&'static str]| -> Vec<Tool> {
            let now = self.value(key, style);
            all.iter()
                .map(|side| {
                    let (icon, tip) = match *side {
                        "left" => ("text-align-start", "left"),
                        "center" => ("text-align-center", "centered"),
                        _ => ("text-align-end", "right"),
                    };
                    Tool {
                        on: now == *side,
                        ..tool(Act::Set(key.into(), (*side).into()), Face::Icon(icon), tip)
                    }
                })
                .collect()
        };
        let font = |key: &str| {
            let name = self.value(key, style);
            let name = match name.as_str().unwrap_or_default() {
                "" => self.word("font"),
                EVEN => self.word("mono"),
                name => name.to_owned(),
            };
            tool(Act::Open(Pop::Fonts(key.into())), Face::Drop(name), "font")
        };
        let stacked = d.arrange == Arrange::Stacked || d.row.frame != Frame::None;
        let columns = !stacked && d.arrange == Arrange::Columns;
        let places = || {
            let at = d.order.iter().position(|part| Some(*part) == self.part).unwrap_or(0);
            let seen = |part: &&Part| self.seen(**part, style);
            vec![
                Tool {
                    off: d.order[..at].iter().find(seen).is_none(),
                    ..tool(Act::Move(-1), Face::Icon("arrow-left"), "earlier")
                },
                Tool {
                    off: d.order[at + 1..].iter().find(seen).is_none(),
                    ..tool(Act::Move(1), Face::Icon("arrow-right"), "later")
                },
            ]
        };

        let part = self.part.map_or("all", Part::key);
        let look = self.now["look"].as_str().unwrap_or(LOOKS[0]);
        let mut groups = vec![
            vec![tool(Act::Open(Pop::Parts), Face::Drop(self.word(part)), "part")],
            vec![tool(
                Act::Open(Pop::Looks),
                Face::Drop(self.word(&format!("look.{look}"))),
                "look",
            )],
            vec![
                Tool {
                    off: self.undo.is_empty(),
                    ..tool(Act::Undo, Face::Icon("undo-2"), "undo")
                },
                Tool {
                    off: self.redo.is_empty(),
                    ..tool(Act::Redo, Face::Icon("redo-2"), "redo")
                },
                tool(Act::Reset, Face::Icon("rotate-ccw"), "reset"),
            ],
            // The last of those that are always there.
            vec![
                tool(Act::Test, Face::Icon("message-square-plus"), "test"),
                Tool {
                    on: self.flow,
                    ..tool(Act::Flow, Face::Icon(if self.flow { "pause" } else { "play" }), "flow")
                },
            ],
        ];
        if self.lone {
            groups.truncate(HEAD - 1);
        }
        // What it is of may not be there, and its place stays: what is pressed never moves away.
        let dim = |off: bool, tool: Tool| Tool {
            off,
            on: tool.on && !off,
            ..tool
        };
        let arrange = || {
            list(
                "design.arrange",
                vec![
                    ("inline", json!("line")),
                    ("columns", json!("columns")),
                    ("stacked", json!("stacked")),
                ],
                "arrange",
            )
        };
        // A part's own names for what every kind of words has.
        macro_rules! keys {
            ($part:literal) => {
                (
                    concat!("design.", $part, ".bold"),
                    concat!("design.", $part, ".italic"),
                    concat!("design.", $part, ".underline"),
                    concat!("design.", $part, ".caps"),
                )
            };
        }
        let words = |groups: &mut Vec<Vec<Tool>>,
                     part: &str,
                     keys: (&'static str, &'static str, &'static str, &'static str)| {
            let key = |what: &str| format!("design.{part}.{what}");
            groups.push(vec![font(&key("font"))]);
            groups.push(count(&key("size"), "size"));
            groups.push(vec![
                toggle(keys.0, "bold", "bold"),
                toggle(keys.1, "italic", "italic"),
                toggle(keys.2, "underline", "underline"),
                toggle(keys.3, "case-upper", "caps"),
            ]);
            groups.push(vec![
                color(&key("color"), "type", "color"),
                color(&key("back"), "highlighter", "back"),
            ]);
        };
        let outline = |groups: &mut Vec<Vec<Tool>>, part: &str| {
            let key = format!("design.{part}.outline");
            let mut group = count(&key, "outline");
            let color = color(&format!("design.{part}.outlineColor"), "pencil", "outline_color");
            group.push(dim(self.number(&key, style) == 0, color));
            groups.push(group);
        };
        match self.part {
            None => {
                let mut group = vec![arrange()];
                if columns {
                    group.extend(count("design.nameWidth", "name_width"));
                }
                groups.push(group);
                groups.push(vec![font("font")]);
                groups.push(count("textSize", "size"));
                groups.push(vec![
                    color("foreground", "type", "color"),
                    color("background", "paint-bucket", "fill"),
                ]);
                groups.push(count("opacity", "opacity"));
                groups.push(count("design.row.gap", "gap"));
                groups.push(vec![
                    toggle("timestamps", "clock", "time"),
                    toggle("badges", "award", "badges"),
                    toggle("avatars", "user-round", "avatar"),
                    toggle("links", "link", "links"),
                    Tool {
                        on: !d.platform.hide,
                        ..tool(Act::Toggle("design.platform.hide"), Face::Icon("radio"), "platform")
                    },
                ]);
            }
            Some(Part::Name) => {
                words(&mut groups, "name", keys!("name"));
                if stacked || columns {
                    let mut group = aligns("design.name.align", &["left", "center", "right"]);
                    if columns {
                        group.extend(count("design.nameWidth", "name_width"));
                    }
                    groups.push(group);
                }
                let marks = MARKS.map(|mark| (if mark.is_empty() { "none" } else { mark }, json!(mark)));
                groups.push(vec![list("design.name.after", marks.into(), "after")]);
                outline(&mut groups, "name");
                groups.push(vec![arrange()]);
                let mut group = places();
                group.push(shown("design.name.hide", !d.name.hide));
                groups.push(group);
            }
            Some(Part::Message) => {
                words(&mut groups, "message", keys!("message"));
                groups.push(aligns("design.message.align", &["left", "center", "right"]));
                outline(&mut groups, "message");
            }
            Some(Part::Event) => {
                words(&mut groups, "event", keys!("event"));
                outline(&mut groups, "event");
            }
            Some(Part::Reply) => {
                words(&mut groups, "reply", keys!("reply"));
                groups.push(vec![shown("design.reply.hide", !d.reply.hide)]);
            }
            Some(Part::Time) => {
                words(&mut groups, "time", keys!("time"));
                groups.push(aligns("design.time.align", &["left", "right"]));
                let mut group = places();
                group.push(shown("timestamps", style.time));
                groups.push(group);
            }
            Some(part @ (Part::Platform | Part::Avatar | Part::Badges)) => {
                groups.push(count(&format!("design.{}.size", part.key()), "size"));
                if part == Part::Avatar {
                    let mut group = vec![toggle("design.avatar.square", "square", "square")];
                    if stacked {
                        group.push(toggle("design.avatar.aside", "panel-left", "aside"));
                    }
                    groups.push(group);
                }
                let mut group = places();
                group.push(match part {
                    Part::Platform => shown("design.platform.hide", !d.platform.hide),
                    Part::Avatar => shown("avatars", style.avatars),
                    _ => shown("badges", style.badges),
                });
                groups.push(group);
            }
            Some(Part::Emotes) => groups.push(count("design.emotes.size", "size")),
            Some(Part::Title) => {
                groups.push(vec![color("design.title.back", "paint-bucket", "fill"), arrange()]);
                groups.push(aligns("design.name.align", &["left", "center", "right"]));
            }
            Some(Part::Row) => {
                groups.push(vec![color("background", "paint-bucket", "fill")]);
                groups.push(count("opacity", "opacity"));
                let frames = vec![
                    ("no_frame", json!("none")),
                    ("retro_frame", json!("retro")),
                    ("desk_frame", json!("desk")),
                ];
                groups.push(vec![list("design.row.frame", frames, "frame"), arrange()]);
                let mut border = count("design.row.border", "border");
                let color = color("design.row.borderColor", "pencil", "border_color");
                border.push(dim(d.row.border == 0, color));
                groups.push(border);
                groups.push(count("design.row.round", "corners"));
                groups.push(count("design.row.padX", "pad_x"));
                groups.push(count("design.row.padY", "pad_y"));
                groups.push(count("design.row.gap", "gap"));
                let mut fit = vec![toggle("design.row.fit", "fold-horizontal", "fit")];
                let sides = aligns("design.row.align", &["left", "center", "right"]);
                fit.extend(sides.into_iter().map(|side| dim(!d.row.fit, side)));
                groups.push(fit);
            }
        }
        groups
    }

    /// Draws the tools under the bar, which is `top` tall, and what hangs from one.
    pub fn draw(&mut self, canvas: &mut Canvas, top: i32, kit: &mut Kit) {
        let u = |n: f32| (n * kit.style.scale).round() as i32;
        let tones = kit.style.tones;
        let font = Font {
            size: u(12.) as f32,
            line: u(16.) as f32,
            bold: false,
            italic: false,
            family: 0,
        };
        let (high, icon, space, side) = (u(HIGH), u(14.), u(6.), u(8.));
        let mut groups = self.groups(kit.style);
        for tool in groups.iter_mut().flatten() {
            tool.area.w = match &tool.face {
                Face::Icon(_) => high,
                Face::Swatch(..) => u(34.),
                Face::Drop(name) => (kit.text.word(name, font).w as i32 + u(32.)).min(u(150.)),
                Face::Count(_, longest) => kit.text.word(longest, font).w as i32 + u(8.),
                _ => 0,
            };
        }
        // The same words beside their icons, where that takes no line more.
        let mut worded = Vec::new();
        for group in &groups {
            let more = group.iter().map(|tool| {
                let said = match (&tool.face, &tool.act) {
                    (_, Act::Undo | Act::Redo | Act::Reset | Act::Step(..) | Act::Flow) => None,
                    (Face::Icon(_) | Face::Swatch(..), _) => Some(self.word(tool.tip)),
                    _ => None,
                };
                said.map_or((String::new(), 0), |said| {
                    let wide = kit.text.word(&said, font).w as i32 + u(5. + 12.) + icon - tool.area.w;
                    (said, wide.max(0))
                })
            });
            worded.push(more.collect::<Vec<_>>());
        }
        let room = canvas.w - side * 2;
        let mut wide: Vec<i32> = (groups.iter())
            .map(|group| group.iter().map(|tool| tool.area.w).sum())
            .collect();
        let head = if self.lone { HEAD - 1 } else { HEAD };
        let plan = Plan::of(&wide, head, room, space);
        // What is always there first: it is the same whatever is picked.
        for (n, words) in worded.into_iter().enumerate() {
            let more: i32 = words.iter().map(|(_, more)| more).sum();
            wide[n] += more;
            if more > 0 && Plan::of(&wide, head, room, space).fits(&plan) {
                for (tool, (word, more)) in groups[n].iter_mut().zip(words) {
                    tool.area.w += more;
                    tool.word = word;
                }
            } else {
                wide[n] -= more;
            }
        }
        let plan = Plan::of(&wide, head, room, space);
        let mut placed: Vec<Tool> = Vec::new();
        let mut groups = groups.into_iter();
        for line in &plan.lines {
            let mut group: Vec<Vec<Tool>> = groups.by_ref().take(line.groups).collect();
            let gaps = space * (line.groups as i32 - 1);
            let taken: i32 = group.iter().flatten().map(|tool| tool.area.w).sum();
            let spare = (line.wide - gaps - taken) as f32;
            // What is read takes the room there is. Signs grow little.
            let grows = |tool: &Tool| match tool.act {
                _ if spare < 0. => tool.area.w as f32,
                Act::Step(..) | Act::Undo | Act::Redo | Act::Reset | Act::Flow => tool.area.w as f32 / 4.,
                _ => tool.area.w as f32,
            };
            let all: f32 = group.iter().flatten().map(grows).sum();
            let (mut at, y) = ((side + line.x) as f32, top + side + line.y * (high + space));
            for group in &mut group {
                for tool in group {
                    let wide = tool.area.w as f32 + spare * grows(tool) / all.max(1.);
                    let x = at.round() as i32;
                    at += wide;
                    tool.area = Area::new(x, y, at.round() as i32 - x, high);
                }
                at += space as f32;
            }
            placed.extend(group.into_iter().flatten());
        }
        self.tall = side * 2 + plan.tall * (high + space) - space;
        self.tools = placed;
        let back = Area::new(0, top, canvas.w, self.tall);
        canvas.fill(back, 0., ink(tones.sidebar), 255, None);
        canvas.fill(
            Area::new(0, top + self.tall - 1, canvas.w, 1),
            0.,
            ink(tones.border),
            255,
            None,
        );

        let over = self.over;
        let mut at = 0;
        while at < self.tools.len() {
            // Tools that touch are one box.
            let first = self.tools[at].area;
            let mut end = at + 1;
            while (self.tools.get(end))
                .is_some_and(|t| t.area.y == first.y && t.area.x == right(self.tools[end - 1].area))
            {
                end += 1;
            }
            let whole = Area::new(first.x, first.y, right(self.tools[end - 1].area) - first.x, high);
            canvas.fill(whole, u(6.) as f32, ink(tones.button), 255, None);
            for (n, tool) in self.tools[at..end].iter().enumerate() {
                let lit = over == Some((false, at + n));
                Self::face(canvas, tool, lit, kit, font, icon);
                // Between two that say something of their own.
                let next = self.tools[..end].get(at + n + 1);
                if next.is_some_and(|next| !matches!((&tool.act, &next.act), (Act::Step(..), _) | (_, Act::Step(_, 1))))
                {
                    let line = Area::new(right(tool.area), tool.area.y + u(7.), u(1.).max(1), high - u(14.));
                    canvas.fill(line, 0., ink(tones.border), 255, None);
                }
            }
            canvas.fill(whole, u(6.) as f32, ink(tones.border), 255, Some(u(1.).max(1) as f32));
            at = end;
        }
        if self.opened.is_some() {
            self.hang(canvas, kit, font);
        } else if let Some(tool) = over.and_then(|at| self.tool(at)).filter(|tool| tool.word.is_empty()) {
            let said = self.word(tool.tip);
            Self::tip(canvas, &said, tool.area, &tones, kit, font);
        }
    }
    fn tip(canvas: &mut Canvas, said: &str, by: Area, tones: &Tones, kit: &mut Kit, font: Font) {
        let u = |n: f32| (n * kit.style.scale).round() as i32;
        let word = kit.text.cut(said, font, canvas.w as f32 - u(24.) as f32);
        let wide = word.w as i32 + u(12.);
        let x = (by.x + (by.w - wide) / 2).clamp(u(4.), (canvas.w - wide - u(4.)).max(u(4.)));
        let area = Area::new(x, by.y + by.h + u(4.), wide, u(22.));
        canvas.fill(area, u(5.) as f32, ink(tones.foreground), 255, None);
        let y = area.y + (area.h - font.line as i32) / 2;
        let letters = ink(tones.background);
        kit.text.draw(canvas, &word, (x + u(6.)) as f32, y as f32, letters);
    }
    fn face(canvas: &mut Canvas, tool: &Tool, lit: bool, kit: &mut Kit, font: Font, icon: i32) {
        let u = |n: f32| (n * kit.style.scale).round() as i32;
        let tones = &kit.style.tones;
        let area = tool.area;
        let level = if tool.off { 90 } else { 255 };
        if tool.on || (lit && !tool.off) {
            let back = if tool.on { tones.primary } else { tones.nav_selected };
            let inner = Area::new(area.x + 1, area.y + 1, area.w - 2, area.h - 2);
            canvas.fill(inner, u(5.) as f32, ink(back), 255, None);
        }
        let letters = ink(if tool.on {
            tones.primary_foreground
        } else {
            tones.foreground
        });
        let mut sign = |canvas: &mut Canvas, name: &str, x: i32, size: i32, color: Ink| {
            if let Some(picture) = kit.pictures.icon(&format!("icons/{name}.svg"), size, color) {
                let frame = &picture.frames[0].0;
                canvas.over(frame, frame.area(), x, area.y + (area.h - size) / 2, level);
            }
        };
        let y = (area.y + (area.h - font.line as i32) / 2) as f32;
        match &tool.face {
            Face::Icon(name) if tool.word.is_empty() => sign(canvas, name, area.x + (area.w - icon) / 2, icon, letters),
            Face::Icon(name) | Face::Swatch(name, _) if !tool.word.is_empty() => {
                let word = kit.text.cut(&tool.word, font, (area.w - icon - u(5. + 8.)) as f32);
                let x = area.x + (area.w - icon - u(5.) - word.w as i32) / 2;
                sign(canvas, name, x, icon, letters);
                if let Face::Swatch(_, color) = &tool.face {
                    let strip = Area::new(x - u(1.), area.y + area.h - u(6.), icon + u(2.), u(3.));
                    match color {
                        Some(color) => canvas.fill(strip, 0., ink(*color), level, None),
                        None => canvas.fill(strip, 0., ink(tones.muted_foreground), level, Some(1.)),
                    }
                }
                let letters = if tool.off { ink(tones.muted_foreground) } else { letters };
                kit.text.draw(canvas, &word, (x + icon + u(5.)) as f32, y, letters);
            }
            Face::Icon(_) => {}
            Face::Drop(name) => {
                let arrow = u(12.);
                sign(
                    canvas,
                    "chevron-down",
                    right(area) - arrow - u(6.),
                    arrow,
                    ink(tones.icon),
                );
                let word = kit.text.cut(name, font, (area.w - u(28.)) as f32);
                kit.text.draw(canvas, &word, (area.x + u(8.)) as f32, y, letters);
            }
            Face::Count(name, _) | Face::Text(name) => {
                let word = kit.text.cut(name, font, area.w as f32);
                kit.text
                    .draw(canvas, &word, area.x as f32 + (area.w as f32 - word.w) / 2., y, letters);
            }
            Face::Item(name) => {
                let word = kit.text.cut(name, font, (area.w - u(16.)) as f32);
                kit.text.draw(canvas, &word, (area.x + u(8.)) as f32, y, letters);
            }
            Face::Swatch(name, color) => {
                sign(canvas, name, area.x + (area.w - icon) / 2, icon, letters);
                let strip = Area::new(area.x + u(7.), area.y + area.h - u(6.), area.w - u(14.), u(3.));
                match color {
                    Some(color) => canvas.fill(strip, 0., ink(*color), level, None),
                    None => canvas.fill(strip, 0., ink(tones.muted_foreground), level, Some(1.)),
                }
            }
            Face::InFont(name, family) => {
                let family = kit.text.family(family);
                let font = Font {
                    size: font.size * 1.15,
                    family,
                    ..font
                };
                let word = kit.text.cut(name, font, (area.w - u(16.)) as f32);
                kit.text.draw(canvas, &word, (area.x + u(8.)) as f32, y, letters);
            }
            Face::Picture(picture) => canvas.over(picture, picture.area(), area.x + u(4.), area.y + u(18.), 255),
            Face::Color(color) => {
                let inner = Area::new(area.x + 1, area.y + 1, area.w - 2, area.h - 2);
                canvas.fill(inner, u(4.) as f32, ink(*color), 255, None);
                canvas.fill(inner, u(4.) as f32, ink(tones.border), 255, Some(1.));
            }
            Face::Bare => {}
        }
    }

    /// A list or the colours, under the tool they are of.
    fn hang(&mut self, canvas: &mut Canvas, kit: &mut Kit, font: Font) {
        let u = |n: f32| (n * kit.style.scale).round() as i32;
        let tones = kit.style.tones;
        let Some(mut opened) = self.opened.take() else { return };
        let fresh = opened.scroll == i32::MIN;
        let (line, pad) = (u(26.), u(4.));
        let mut tools = Vec::new();
        let none = Area::new(0, 0, 0, 0);
        let mut item = |act: Act, face: Face, on: bool, high: i32| {
            tools.push(Tool {
                area: Area::new(0, 0, 0, high),
                act,
                face,
                tip: "",
                on,
                off: false,
                word: String::new(),
            })
        };
        let mut wide = u(190.);
        match &opened.pop {
            Pop::Parts => {
                item(Act::Part(None), Face::Item(self.word("all")), self.part.is_none(), line);
                let stacked = kit.style.design.arrange == Arrange::Stacked || kit.style.design.row.frame != Frame::None;
                for part in PARTS {
                    if part != Part::Title || stacked {
                        let on = self.part == Some(part);
                        item(Act::Part(Some(part)), Face::Item(self.word(part.key())), on, line);
                    }
                }
            }
            Pop::List(key, all) => {
                let now = self.value(key, kit.style);
                for (name, value) in all {
                    let act = Act::Set(key.clone(), value.clone());
                    item(act, Face::Item(self.word(name)), *value == now, line);
                }
            }
            Pop::Fonts(key) => {
                if fresh {
                    self.fonts = kit.text.families();
                }
                let now = self.value(key, kit.style);
                let own = [("auto", ""), ("mono", EVEN)];
                for (name, value) in own {
                    let face = Face::InFont(self.word(name), value.to_owned());
                    item(Act::Set(key.clone(), value.into()), face, now == value, line);
                }
                for name in &self.fonts {
                    let face = Face::InFont(name.clone(), name.clone());
                    item(
                        Act::Set(key.clone(), name.as_str().into()),
                        face,
                        now == name.as_str(),
                        line,
                    );
                }
            }
            Pop::Looks => {
                let room = canvas.w - u(16.);
                opened.across = (room / u(320.)).clamp(1, 3);
                wide = room.min(u(340.) * opened.across);
                let inside = (wide - pad * 2 - u(12.)) / opened.across - u(12.);
                // Each one as it is: the same few words in all of them.
                for look in LOOKS {
                    let set = along(look);
                    let style = Style {
                        look: look.into(),
                        changes: json!({}),
                        design: Design::of(look, &json!({})),
                        foreground: None,
                        background: None,
                        size: u(13.) as f32,
                        spacing: 0.,
                        opacity: (set["opacity"].as_u64().unwrap_or(78) * 255 / 100) as u32,
                        avatars: set["avatars"] == true,
                        time: false,
                        marks: false,
                        ..kit.style.clone()
                    };
                    let mut shot = Canvas::default();
                    for line in &kit.samples {
                        let art = row::draw(line, inside, &style, kit.text, kit.pictures);
                        let mut both = Canvas::new(inside, shot.h + art.canvas.h);
                        both.put(&shot, shot.area(), 0, 0, 255);
                        both.put(&art.canvas, art.canvas.area(), 0, shot.h, 255);
                        for mover in &art.movers {
                            let frame = &mover.picture.frames[0].0;
                            both.over(frame, frame.area(), mover.x, shot.h + mover.y, 255);
                        }
                        shot = both;
                    }
                    let high = shot.h + u(24.);
                    item(Act::Look(look), Face::Picture(shot), self.now["look"] == look, high);
                }
            }
            Pop::Colors(_) => {}
        }
        if let Pop::Colors(key) = &opened.pop {
            // Eight in a line, then every other one.
            let (cell, inner) = (u(24.), pad * 2);
            wide = cell * 8 + inner * 2;
            let tall = u(96.);
            let now = self.color(key, kit.style);
            let (mut y, mut all) = (inner, Vec::new());
            for (n, color) in SWATCHES.iter().enumerate() {
                let color = streamerz_common::color::from_hex(*color);
                let (cx, cy) = (n as i32 % 8, n as i32 / 8);
                all.push(Tool {
                    area: Area::new(inner + cx * cell, y + cy * cell, cell, cell),
                    act: Act::Set(key.clone(), to_hex(color).into()),
                    face: Face::Color(color),
                    tip: "",
                    on: now == Some(color),
                    off: false,
                    word: String::new(),
                });
            }
            y += cell * 3 + pad;
            let mut bare = |area: Area, act: Act| {
                all.push(Tool {
                    area,
                    act,
                    face: Face::Bare,
                    tip: "",
                    on: false,
                    off: false,
                    word: String::new(),
                })
            };
            bare(Area::new(inner, y, cell * 8, tall), Act::Shade);
            y += tall + pad * 2;
            bare(Area::new(inner, y, cell * 8, u(14.)), Act::Hue);
            y += u(14.) + pad * 2;
            // Nothing said, or whoever wrote it.
            let mut plain = vec![("auto", "")];
            if key.starts_with("design.") {
                plain.push(("person", PERSON));
            }
            let each = cell * 8 / plain.len() as i32;
            let said = self.value(key, kit.style);
            for (n, (name, value)) in plain.into_iter().enumerate() {
                all.push(Tool {
                    area: Area::new(inner + n as i32 * each, y, each, line),
                    act: Act::Set(key.clone(), value.into()),
                    face: Face::Text(self.word(name)),
                    tip: "",
                    on: said == value,
                    off: false,
                    word: String::new(),
                });
            }
            tools = all;
            opened.long = 0;
            opened.seen = y + line + inner;
            opened.area = none;
        } else {
            // Those side by side are as tall as the tallest.
            for line in tools.chunks_mut(opened.across as usize) {
                let tall = line.iter().map(|tool| tool.area.h).max().unwrap_or(0);
                line.iter_mut().for_each(|tool| tool.area.h = tall);
            }
            opened.long = tools
                .iter()
                .step_by(opened.across as usize)
                .map(|tool| tool.area.h)
                .sum();
        }

        // Under its tool, or as high as it must go to be seen.
        let edge = u(4.);
        let below = opened.from.y + opened.from.h + edge;
        let free = canvas.h - below - edge;
        let wants = if opened.long == 0 {
            opened.seen
        } else {
            opened.long + pad * 2
        };
        let high = wants.min(free.max(u(230.))).min(canvas.h - edge * 2);
        let y = below.min(canvas.h - edge - high).max(edge);
        // Never narrower than the tool it hangs from: they read as one.
        if opened.across == 1 && !matches!(opened.pop, Pop::Colors(_)) {
            wide = wide.max(opened.from.w.min(u(340.)));
        }
        let x = opened.from.x.min(canvas.w - wide - edge).max(edge);
        opened.area = Area::new(x, y, wide, high);
        if opened.long > 0 {
            opened.seen = high - pad * 2;
            if fresh {
                // What is picked, in the middle.
                let to = tools.iter().position(|tool| tool.on).unwrap_or(0);
                let before = tools[..to - to % opened.across as usize].iter();
                let over: i32 = before.step_by(opened.across as usize).map(|tool| tool.area.h).sum();
                opened.scroll = over - (opened.seen - tools[to].area.h) / 2;
            }
            opened.scroll = opened.scroll.clamp(0, (opened.long - opened.seen).max(0));
            let bar = if opened.long > opened.seen { u(12.) } else { 0 };
            let mut top = y + pad - opened.scroll;
            let each = (wide - pad * 2 - bar) / opened.across;
            for line in tools.chunks_mut(opened.across as usize) {
                for (n, tool) in line.iter_mut().enumerate() {
                    tool.area = Area::new(x + pad + n as i32 * each, top, each, tool.area.h);
                }
                top += line[0].area.h;
            }
            if bar > 0 {
                tools.push(Tool {
                    area: Area::new(x + wide - bar, y + pad, bar, opened.seen),
                    act: Act::Scroll,
                    face: Face::Bare,
                    tip: "",
                    on: false,
                    off: false,
                    word: String::new(),
                });
            }
        } else {
            for tool in &mut tools {
                (tool.area.x, tool.area.y) = (tool.area.x + x, tool.area.y + y);
            }
        }

        // Drawn on a sheet of its own: what is scrolled away ends at its edges.
        let mut sheet = Canvas::new(canvas.w, canvas.h);
        for (n, tool) in tools.iter().enumerate() {
            if tool.area.meet(opened.area).is_empty() {
                continue;
            }
            let lit = self.over == Some((true, n));
            match (&tool.face, &tool.act) {
                (Face::Bare, Act::Shade) => shades(&mut sheet, tool.area, opened.hsv, u(5.)),
                (Face::Bare, Act::Hue) => hues(&mut sheet, tool.area, opened.hsv.0, u(5.)),
                (Face::Bare, _) => {
                    let long = (opened.seen * opened.seen / opened.long.max(1)).max(u(20.));
                    let most = (opened.long - opened.seen).max(1);
                    let at = (opened.seen - long) * opened.scroll / most;
                    let thumb = Area::new(tool.area.x + u(4.), tool.area.y + at, u(5.), long);
                    sheet.fill(thumb, u(2.) as f32, ink(tones.muted_foreground), 160, None);
                }
                (Face::Picture(_), Act::Look(look)) => {
                    if tool.on || lit {
                        let edge = if tool.on { tones.primary } else { tones.nav_selected };
                        sheet.fill(tool.area, u(6.) as f32, ink(edge), if tool.on { 90 } else { 255 }, None);
                    }
                    let name = kit.text.word(&self.word(&format!("look.{look}")), font);
                    let (x, y) = (tool.area.x + u(6.), tool.area.y + u(1.));
                    kit.text
                        .draw(&mut sheet, &name, x as f32, y as f32, ink(tones.foreground));
                    if let Face::Picture(shot) = &tool.face {
                        sheet.over(shot, shot.area(), tool.area.x + u(6.), tool.area.y + u(19.), 255);
                    }
                }
                _ => Self::face(&mut sheet, tool, lit, kit, font, u(14.)),
            }
        }
        let a = opened.area;
        canvas.fill(
            a,
            u(8.) as f32,
            ink(mix(tones.sidebar, tones.background, 0.3)),
            255,
            None,
        );
        let inside = Area::new(a.x, a.y + pad, a.w, a.h - pad * 2);
        canvas.over(&sheet, inside, inside.x, inside.y, 255);
        canvas.fill(a, u(8.) as f32, ink(tones.border), 255, Some(u(1.).max(1) as f32));
        opened.tools = tools;
        self.opened = Some(opened);
    }
}

fn right(area: Area) -> i32 {
    area.x + area.w
}
/// Every shade of a hue: stronger to the right, darker to the bottom, and where the one picked is.
fn shades(canvas: &mut Canvas, area: Area, (h, s, v): (f32, f32, f32), dot: i32) {
    for y in 0..area.h {
        for x in 0..area.w {
            let color = rgb((h, x as f32 / area.w as f32, 1. - y as f32 / area.h as f32));
            canvas.dot(area.x + x, area.y + y, ink(color), 255);
        }
    }
    let at = |x: i32, y: i32, side: i32| Area::new(x - side, y - side, side * 2, side * 2);
    let (x, y) = (
        area.x + (s * area.w as f32) as i32,
        area.y + ((1. - v) * area.h as f32) as i32,
    );
    canvas.fill(at(x, y, dot + 1), dot as f32 + 1., [0; 3], 255, None);
    canvas.fill(at(x, y, dot), dot as f32, [255; 3], 255, None);
    canvas.fill(at(x, y, dot - 2), dot as f32 - 2., ink(rgb((h, s, v))), 255, None);
}
fn hues(canvas: &mut Canvas, area: Area, hue: f32, dot: i32) {
    for x in 0..area.w {
        let color = ink(rgb((x as f32 / area.w as f32, 1., 1.)));
        canvas.fill(Area::new(area.x + x, area.y, 1, area.h), 0., color, 255, None);
    }
    let x = area.x + (hue * area.w as f32) as i32;
    canvas.fill(
        Area::new(x - dot, area.y - 1, dot * 2, area.h + 2),
        dot as f32,
        [0; 3],
        255,
        None,
    );
    canvas.fill(
        Area::new(x - dot + 1, area.y, dot * 2 - 2, area.h),
        dot as f32 - 1.,
        [255; 3],
        255,
        None,
    );
    let inner = Area::new(x - dot + 3, area.y + 2, dot * 2 - 6, area.h - 4);
    canvas.fill(inner, dot as f32, ink(rgb((hue, 1., 1.))), 255, None);
}

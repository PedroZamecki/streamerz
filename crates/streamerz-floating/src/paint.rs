//! What the window shows. A line is drawn once and then only copied: a new message moves the ones above it, a fade
//! touches one line, a moving emote its own few pixels, and with nothing to change nothing is drawn.
use crate::edit::{Editor, Kit, KEYS};
use crate::pictures::{Assets, Pictures};
use crate::pixels::{ink, Area, Canvas};
use crate::row::{self, Art, Style};
use crate::text::{Font, Text};
use crate::Place;
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::time::{Duration, Instant, SystemTime};
use streamerz_common::color::{Look as Colors, Tones};
use streamerz_common::design::{Design, Part, LOOKS};

/// Lines kept while they last, shown or not.
const LINES: usize = 96;
/// A line goes away in this many steps.
const STEPS: u32 = 6;
const STEP: Duration = Duration::from_millis(45);
/// Moving emotes are drawn no more often than this, however many there are.
const BEAT: Duration = Duration::from_millis(33);
/// The bar on top while unlocked.
pub const BAR: i32 = 34;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Button {
    Lock,
    Hide,
    /// Opens the tools that change how it looks.
    Look,
}

struct Row {
    id: u64,
    value: Value,
    born: SystemTime,
    art: Option<Art>,
}
#[derive(Clone, Copy, PartialEq)]
struct Shown {
    id: u64,
    y: i32,
    h: i32,
    level: u32,
}
/// What to put on the screen.
#[derive(Default)]
pub struct Frame {
    /// The parts that changed. None: nothing to draw.
    pub damage: Vec<Area>,
    /// When to come back.
    pub next: Option<Instant>,
    /// Nothing is in the window: it needn't be there.
    pub empty: bool,
}

pub struct Paint {
    text: Text,
    /// A web page is under it: only the bar and the edges are drawn here.
    pub web: bool,
    pictures: Pictures,
    pub canvas: Canvas,
    pub edit: Editor,
    /// Where the pointer is, in pixels: what a press there would pick is shown.
    at: Option<(i32, i32)>,
    rows: VecDeque<Row>,
    /// Lines that show how it looks while it is unlocked and nobody spoke yet.
    samples: Vec<Row>,
    shown: Vec<Shown>,
    ids: u64,
    pub style: Style,
    ttl: Duration,
    fade: bool,
    persistent: bool,
    newest_first: bool,
    text_size: f32,
    scale: f32,
    locked: bool,
    /// What the core said last, for a change made here.
    last: Value,
    title: String,
    lock: String,
    hint: String,
    bar: Option<Canvas>,
    buttons: Vec<(Button, Area)>,
    pub over: Option<Button>,
    whole: bool,
    start: Instant,
    beat: Option<Instant>,
}

impl Paint {
    pub fn new(assets: Assets) -> Self {
        Self {
            text: Text::new(),
            web: false,
            pictures: Pictures::new(assets),
            canvas: Canvas::default(),
            edit: Editor::default(),
            at: None,
            rows: VecDeque::new(),
            samples: Vec::new(),
            shown: Vec::new(),
            ids: 0,
            style: Style {
                look: LOOKS[0].into(),
                changes: Value::Null,
                design: Design::default(),
                tones: Tones::of(&Colors::zinc(true)),
                foreground: None,
                background: None,
                size: 16.,
                scale: 1.,
                spacing: 0.,
                opacity: 200,
                time: false,
                badges: true,
                avatars: false,
                still: false,
                me: Vec::new(),
                marks: false,
            },
            ttl: Duration::from_secs(30),
            fade: true,
            persistent: false,
            newest_first: false,
            text_size: 16.,
            scale: 1.,
            locked: true,
            last: Value::Null,
            title: String::new(),
            lock: String::new(),
            hint: String::new(),
            bar: None,
            buttons: Vec::new(),
            over: None,
            whole: true,
            start: Instant::now(),
            beat: None,
        }
    }

    fn row(&mut self, value: Value, age: Duration) -> Row {
        self.ids += 1;
        let now = SystemTime::now();
        Row {
            id: self.ids,
            value,
            born: now.checked_sub(age).unwrap_or(now),
            art: None,
        }
    }

    /// Draws everything again, every line included.
    fn restyle(&mut self) {
        (self.style.size, self.style.scale) = ((self.text_size * self.scale).round(), self.scale);
        self.bar = None;
        self.whole = true;
        for row in self.rows.iter_mut().chain(&mut self.samples) {
            row.art = None;
        }
    }

    /// The settings as the core has them. What was changed in the window since is newer than its answer.
    pub fn told(&mut self, v: &mut Value) {
        if v["turn"].as_u64().is_some_and(|turn| turn < self.edit.turn) {
            self.edit.keep(&mut v["settings"]);
        }
        self.configure(v);
    }
    /// The look was changed in the window.
    pub fn restyled(&mut self) {
        let mut v = std::mem::take(&mut self.last);
        self.edit.keep(&mut v["settings"]);
        self.configure(&v);
    }

    pub fn configure(&mut self, v: &Value) {
        let o = &v["settings"];
        self.edit.configure(v.get("words"), o);
        let on = |key: &str, unset: bool| o[key].as_bool().unwrap_or(unset);
        let number = |key: &str, unset: u64, least: u64, most: u64| o[key].as_u64().unwrap_or(unset).clamp(least, most);
        let old_style = self.style.clone();
        let old_family = self.text.family.clone();
        let old_text_size = self.text_size;
        let old_bar = (
            self.style.tones,
            self.title.clone(),
            self.lock.clone(),
            self.hint.clone(),
        );
        if let Some(appearance) = v.get("appearance") {
            self.style.tones = Tones::of(&Colors::from_appearance(appearance));
        }
        let color = |key: &str| {
            let text = o[key].as_str().filter(|text| !text.is_empty())?;
            streamerz_common::color::parse_hex(text)
        };
        (self.style.foreground, self.style.background) = (color("foreground"), color("background"));
        self.style.spacing = number("spacing", 0, 0, 64) as f32;
        self.text.family = o["font"].as_str().unwrap_or_default().into();
        self.fade = on("fade", true);
        self.persistent = o["content"] == "text";
        self.web = matches!(o["content"].as_str(), Some("web" | "overlay"));
        self.hint = v["hint"].as_str().unwrap_or_default().into();
        self.style.look = o["look"].as_str().unwrap_or(LOOKS[0]).into();
        self.style.changes = o["design"].clone();
        self.style.design = Design::of(&self.style.look, &self.style.changes);
        self.style.opacity = (number("opacity", 78, 0, 100) * 255 / 100) as u32;
        self.style.time = on("timestamps", false);
        self.style.badges = on("badges", true);
        self.style.avatars = on("avatars", false);
        self.style.still = v["still"] == true;
        let names = v["me"].as_array().into_iter().flatten().filter_map(Value::as_str);
        self.style.me = names.map(str::to_lowercase).collect();
        self.text_size = number("textSize", 16, 10, 40) as f32;
        self.style.size = (self.text_size * self.scale).round();
        self.ttl = Duration::from_secs(number("seconds", 30, 1, 300));
        self.newest_first = on("newestFirst", false);
        self.locked = o["locked"] != false;
        self.style.marks = !self.locked && !self.web;
        if self.locked && self.edit.open {
            self.edit.hide();
            // The fonts that were looked through aren't kept.
            let family = std::mem::take(&mut self.text.family);
            self.text = Text::new();
            self.text.family = family;
        }
        self.over = self.over.filter(|_| !self.locked);
        self.title = v["title"].as_str().unwrap_or_default().into();
        self.lock = v["lockLabel"].as_str().unwrap_or_default().into();
        let samples = v["samples"].as_array().map_or(&[][..], Vec::as_slice);
        if self.samples.len() != samples.len() || self.samples.iter().zip(samples).any(|(had, next)| had.value != *next)
        {
            self.samples = samples
                .iter()
                .map(|line| self.row(line.clone(), Duration::ZERO))
                .collect();
        }
        if self.style != old_style || self.text.family != old_family || self.text_size != old_text_size {
            self.restyle();
        } else {
            if self.locked
                || old_bar.0 != self.style.tones
                || old_bar.1 != self.title
                || old_bar.2 != self.lock
                || old_bar.3 != self.hint
            {
                self.bar = None;
            }
            self.whole = true;
        }
        self.last = json!({"settings": o, "title": v["title"], "lockLabel": v["lockLabel"], "hint": v["hint"],
            "me": v["me"], "still": v["still"], "samples": v["samples"]});
    }

    /// The window was made again: nothing of it is on the screen.
    pub fn redraw(&mut self) {
        self.whole = true;
    }

    pub fn redraw_bar(&mut self) {
        (self.bar, self.whole) = (None, true);
    }

    /// All of the window as good as clear. Not quite: Windows gives the mouse to what is behind a clear pixel.
    pub fn veil(&mut self) -> Frame {
        let mut damage = Vec::new();
        if std::mem::take(&mut self.whole) {
            self.canvas.px.fill(0);
            self.canvas
                .px
                .iter_mut()
                .skip(3)
                .step_by(4)
                .for_each(|alpha| *alpha = 1);
            damage.push(self.canvas.area());
        }
        Frame {
            damage,
            ..Default::default()
        }
    }

    /// The window's size in its own pixels, and how many of them a point is.
    pub fn resize(&mut self, w: i32, h: i32, scale: f32) {
        let (wide, scaled) = (self.canvas.w != w, self.scale != scale);
        if (self.canvas.w, self.canvas.h) != (w, h) {
            self.canvas = Canvas::new(w, h);
            self.whole = true;
        }
        if wide || scaled {
            self.scale = scale;
            self.restyle();
        }
    }

    pub fn add(&mut self, value: Value, age: Duration) {
        if self.rows.len() >= LINES {
            self.rows.pop_front();
        }
        let row = self.row(value, age);
        self.rows.push_back(row);
    }

    /// Takes every line away: what may be shown changed.
    pub fn clear(&mut self) {
        self.rows.clear();
    }

    pub fn remove(&mut self, v: &Value) {
        let id = |key: &str| v[key].as_str().filter(|id| !id.is_empty());
        let (message, user) = (id("msgId"), id("userId"));
        self.rows.retain(|row| {
            let line = &row.value;
            let all = message.is_none() && user.is_none();
            line["platform"] != v["platform"]
                || !(all
                    || message.is_some_and(|id| line["msgId"] == id)
                    || user.is_some_and(|id| line["userId"] == id))
        });
    }

    /// Pictures that arrived after their lines.
    pub fn files(&mut self, files: &Value) {
        let Some(files) = files.as_object() else { return };
        for row in &mut self.rows {
            let Some(row_files) = row.value.get_mut("files").and_then(Value::as_object_mut) else {
                continue;
            };
            let mut changed = false;
            for (url, path) in files {
                if row_files
                    .get(url)
                    .is_some_and(|had| had.is_null() || (had == false && path.is_string()))
                {
                    row_files.insert(url.clone(), path.clone());
                    changed = true;
                }
            }
            if changed {
                row.art = None;
                // Drawn again in its place, whether its height changes or not.
                self.shown.retain(|shown| shown.id != row.id);
            }
        }
    }

    /// What a link leads to was found after its line.
    pub fn links(&mut self, v: &Value) {
        for row in &mut self.rows {
            let line = &mut row.value;
            if line["msgId"] == v["msgId"] && line["platform"] == v["platform"] {
                line["links"] = v["links"].clone();
                if !line["files"].is_object() {
                    line["files"] = json!({});
                }
                for (url, path) in v["files"].as_object().into_iter().flatten() {
                    line["files"][url] = path.clone();
                }
                row.art = None;
                self.shown.retain(|shown| shown.id != row.id);
            }
        }
    }

    // ---- changing how it looks

    fn pixel(&self, (x, y): (i32, i32)) -> (i32, i32) {
        ((x as f32 * self.scale) as i32, (y as f32 * self.scale) as i32)
    }
    /// The part of a message at a point of the window, and which message.
    fn part(&self, (x, y): (i32, i32)) -> Option<Part> {
        let shown = self.shown.iter().find(|line| y >= line.y && y < line.y + line.h)?;
        let mut rows = self.rows.iter().chain(&self.samples);
        let art = rows.find(|row| row.id == shown.id)?.art.as_ref()?;
        let spots = art.spots.iter().rev();
        // A little around small things too.
        let near = (2. * self.scale) as i32;
        spots
            .filter(|(_, a)| Area::new(a.x - near, a.y, a.w + near * 2, a.h).has(x, y - shown.y))
            .map(|(part, _)| *part)
            .next()
    }
    /// The edge of the names' column, when the pointer is on it: where the box begins and how wide it is.
    pub fn splits(&self, at: (i32, i32)) -> Option<(f32, f32)> {
        let (x, y) = self.pixel(at);
        let shown = self.shown.iter().find(|line| y >= line.y && y < line.y + line.h)?;
        let mut rows = self.rows.iter().chain(&self.samples);
        let (at, left, wide) = rows.find(|row| row.id == shown.id)?.art.as_ref()?.split?;
        (!self.locked && (x - at).abs() as f32 <= 5. * self.scale).then_some((left, wide))
    }
    /// Whether a point is on something that can be picked.
    pub fn picks(&self, at: (i32, i32)) -> bool {
        self.part(self.pixel(at)).is_some()
    }
    /// The edge taken from `(left, wide)` is now at a point. `first`: it was just taken.
    pub fn split(&mut self, at: (i32, i32), (left, wide): (f32, f32), first: bool) {
        let percent = ((self.pixel(at).0 as f32 - left) / wide.max(1.) * 100.).round() as i32;
        self.edit.split(percent, first);
        self.restyled();
    }
    /// A press that moved nothing: picks what is there, or puts the tools away unless it `closed` a list of them.
    pub fn pick(&mut self, at: (i32, i32), closed: bool) {
        match self.part(self.pixel(at)) {
            Some(part) => self.edit.show(Some(part)),
            None if closed => {}
            None => self.edit.hide(),
        }
        self.whole = true;
    }
    pub fn tools_have(&self, at: (i32, i32)) -> bool {
        let (x, y) = self.pixel(at);
        self.edit.has(x, y)
    }
    pub fn slides(&self, at: (i32, i32)) -> bool {
        let (x, y) = self.pixel(at);
        self.edit.slides(x, y)
    }
    pub fn press(&mut self, at: (i32, i32)) {
        let (x, y) = self.pixel(at);
        if self.edit.press(x, y, &self.style) {
            self.restyled();
        }
    }
    pub fn pull(&mut self, at: (i32, i32)) -> bool {
        let (x, y) = self.pixel(at);
        let changed = self.edit.pull(x, y);
        if changed {
            self.restyled();
        }
        changed
    }
    pub fn wheel(&mut self, at: (i32, i32), by: i32) -> bool {
        let (x, y) = self.pixel(at);
        let changed = self.edit.wheel(x, y, by, &self.style);
        if changed {
            self.restyled();
        }
        changed
    }
    /// The pointer is somewhere else over the window, or gone.
    pub fn point(&mut self, at: Option<(i32, i32)>) -> bool {
        if self.locked || self.web {
            return false;
        }
        let at = at.map(|at| self.pixel(at));
        let mut changed = self.edit.hover(at);
        let free = at.filter(|(x, y)| !self.edit.has(*x, *y));
        let part = |paint: &Self, at: Option<(i32, i32)>| at.and_then(|at| paint.part(at));
        changed |= part(self, free) != part(self, self.at);
        self.at = free;
        self.whole |= changed;
        changed
    }
    /// The first message on the window: where it is, and how it was drawn.
    #[cfg(test)]
    pub fn first(&self) -> (i32, &crate::row::Art) {
        (self.shown[0].y, self.rows[0].art.as_ref().unwrap())
    }
    /// The look as it is now, for the core to keep.
    pub fn looks(&self) -> Value {
        let now = self.edit.now.as_object();
        let own = now
            .into_iter()
            .flatten()
            .filter(|(key, _)| KEYS.contains(&key.as_str()));
        own.map(|(key, value)| (key.clone(), value.clone())).collect()
    }

    /// Around what is picked in every message, and what a press would pick.
    fn outline(&mut self) {
        let picked = self.edit.picked();
        let over = self.at.and_then(|at| self.part(at));
        let color = ink(self.style.tones.primary);
        let thick = self.scale.round().max(1.);
        let rows = self.rows.iter().chain(&self.samples);
        for row in rows {
            let Some(line) = self.shown.iter().find(|line| line.id == row.id) else {
                continue;
            };
            let Some(art) = &row.art else { continue };
            for (part, area) in &art.spots {
                let level = if Some(*part) == picked {
                    255
                } else if Some(*part) == over {
                    110
                } else {
                    continue;
                };
                let whole = matches!(part, Part::Row | Part::Title);
                let rim = if whole { 0 } else { thick as i32 * 2 };
                let area = Area::new(
                    area.x - rim,
                    line.y + area.y,
                    area.w + rim * 2,
                    area.h.min(line.h - area.y),
                );
                self.canvas.fill(area, 3. * thick, color, level, Some(thick));
            }
            if let (Some((x, ..)), true) = (art.split, self.edit.open) {
                let dash = (3. * thick) as i32;
                for y in (0..line.h).step_by(dash as usize * 2) {
                    let area = Area::new(x, line.y + y, thick as i32, dash.min(line.h - y));
                    self.canvas.fill(area, 0., color, 200, None);
                }
            }
        }
    }

    /// The button at a point of the window (in points).
    pub fn button(&self, x: i32, y: i32) -> Option<Button> {
        let at = |n: i32| (n as f32 * self.scale) as i32;
        let found = self.buttons.iter().find(|(_, area)| area.has(at(x), at(y)));
        found.map(|(button, _)| *button).filter(|_| !self.locked)
    }
    /// Lights the button under the pointer.
    pub fn hover(&mut self, over: Option<Button>) -> bool {
        let changed = self.over != over;
        if changed {
            self.over = over;
            self.bar = None;
            self.whole = true;
        }
        changed
    }

    /// The bar: what this is, and the app's own buttons.
    fn draw_bar(&mut self) -> Canvas {
        let u = |n: f32| (n * self.scale).round();
        let tones = &self.style.tones;
        let mut bar = Canvas::new(self.canvas.w, u(BAR as f32) as i32);
        bar.fill(bar.area(), 0., ink(tones.sidebar), 250, None);
        let line = Area::new(0, bar.h - u(1.) as i32, bar.w, u(1.) as i32);
        bar.fill(line, 0., ink(tones.border), 255, None);
        let font = Font {
            size: u(13.),
            line: u(18.),
            bold: false,
            italic: false,
            family: 0,
        };
        let (icon, small) = (u(14.), u(24.));
        let middle = ((bar.h as f32 - small) / 2.).floor();
        let mut right = bar.w as f32 - middle - u(1.);
        self.buttons.clear();
        let strong = ink(tones.foreground);
        let lock = self.text.word(&self.lock, font);
        let look = self.text.word(&self.edit.word("tools"), font);
        let roomy = bar.w as f32 > lock.w + u(150.);
        let wider = bar.w as f32 > lock.w + look.w + u(230.);
        let mut all = vec![(Button::Hide, "icons/x.svg"), (Button::Lock, "icons/lock.svg")];
        if !self.web {
            all.push((Button::Look, "icons/palette.svg"));
        }
        for (button, name) in all {
            let said = match button {
                Button::Lock => roomy.then_some(&lock),
                Button::Look => wider.then_some(&look),
                Button::Hide => None,
            };
            let wide = said.map_or(small, |label| label.w + icon + u(6. + 20.));
            let area = Area::new((right - wide) as i32, middle as i32, wide as i32, small as i32);
            let lit = self.over == Some(button);
            let open = button == Button::Look && self.edit.open;
            if button != Button::Hide || lit {
                let back = if lit || open { tones.nav_selected } else { tones.button };
                bar.fill(area, u(6.), ink(back), 255, None);
            }
            if button != Button::Hide {
                bar.fill(area, u(6.), ink(tones.border), 255, Some(u(1.)));
            }
            let mut x = area.x as f32 + if said.is_some() { u(10.) } else { (small - icon) / 2. };
            if let Some(picture) = self.pictures.icon(name, icon as i32, ink(tones.icon)) {
                let y = area.y + ((small - icon) / 2.) as i32;
                bar.over(&picture.frames[0].0, picture.frames[0].0.area(), x as i32, y, 255);
            }
            x += icon + u(6.);
            if let Some(label) = said {
                self.text
                    .draw(&mut bar, label, x, middle + (small - font.line) / 2., strong);
            }
            self.buttons.push((button, area));
            right = area.x as f32 - u(6.);
        }
        let mut x = u(8.);
        if let Some(grip) = self
            .pictures
            .icon("icons/grip-vertical.svg", icon as i32, ink(tones.icon))
        {
            let y = ((bar.h as f32 - icon) / 2.) as i32;
            bar.over(&grip.frames[0].0, grip.frames[0].0.area(), x as i32, y, 255);
            x += icon + u(4.);
        }
        let bold = Font { bold: true, ..font };
        if right - x > u(24.) {
            let title = self.text.cut(&self.title, bold, right - x);
            let y = (bar.h as f32 - font.line) / 2.;
            self.text.draw(&mut bar, &title, x, y, strong);
            x += title.w + u(10.);
            if right - x > u(60.) && !self.hint.is_empty() {
                let hint = self.text.cut(&self.hint, font, right - x);
                let quiet = ink(self.style.tones.muted_foreground);
                self.text.draw(&mut bar, &hint, x, y, quiet);
            }
        }
        bar
    }

    /// What is under the lines at `area`: nothing, or the panel they are placed with.
    fn ground(canvas: &mut Canvas, area: Area, style: &Style, locked: bool) {
        canvas.clear(area);
        if !locked {
            // Never see-through to the mouse: on Windows a click falls through a pixel that isn't there.
            canvas.fill(area, 0., ink(style.tones.table), 90, None);
        }
    }

    pub fn draw(&mut self) -> Frame {
        self.draw_at(Instant::now(), SystemTime::now())
    }

    #[cfg(test)]
    pub fn draw_at_age(&mut self, now: Instant, age: Duration) -> Frame {
        self.draw_at(now, self.rows[0].born + age)
    }

    fn draw_at(&mut self, now: Instant, today: SystemTime) -> Frame {
        let ttl = self.ttl;
        // A clock set back must not keep a line for ever: from the future counts as just written.
        let age = |row: &Row| today.duration_since(row.born).unwrap_or_default();
        let duration = |row: &Row| {
            row.value["seconds"]
                .as_u64()
                .map_or(ttl, |s| Duration::from_secs(s.clamp(1, 300)))
        };
        // While its look is changed the lines wait: what one is looking at doesn't go away.
        let open = self.edit.open && !self.locked;
        if !self.persistent && !open {
            self.rows.retain(|row| age(row) < duration(row));
        }
        if !self.locked && self.bar.is_none() {
            self.bar = Some(self.draw_bar());
        }
        let area = self.canvas.area();
        let top = self
            .bar
            .as_ref()
            .filter(|_| !self.locked)
            .map_or(0, |bar| bar.h.min(area.h));
        if open {
            self.whole = true;
            if self.edit.tall == 0 {
                self.tools(top);
            }
        }
        let bar_end = top;
        let top = if open { (top + self.edit.tall).min(area.h) } else { top };
        let sample = !self.locked && self.rows.is_empty();
        let mut next: Option<Instant> = None;
        let mut soon = |at: Instant| next = Some(next.map_or(at, |had| had.min(at)));

        // Which lines fit, the newest first, and where.
        let mut shown = Vec::new();
        let mut indices = Vec::new();
        let mut room = area.h - top;
        let (style, text, pictures) = (&self.style, &mut self.text, &mut self.pictures);
        let rows: &mut dyn DoubleEndedIterator<Item = (usize, &mut Row)> = if sample {
            &mut self.samples.iter_mut().enumerate()
        } else {
            &mut self.rows.iter_mut().enumerate()
        };
        let (mut above, mut below) = (top, area.h);
        for (index, row) in rows.rev() {
            // What isn't seen keeps only its words.
            if room <= 0 {
                row.art = None;
                continue;
            }
            let art = (row.art).get_or_insert_with(|| {
                crate::last::line(&row.value, || row::draw(&row.value, area.w, style, text, pictures))
            });
            let h = art.canvas.h;
            if h > room && !shown.is_empty() {
                // Cut in half it would be read without its beginning.
                (room, row.art) = (0, None);
                continue;
            }
            let h = h.min(room);
            room -= h;
            let y = if self.newest_first {
                above += h;
                above - h
            } else {
                below -= h;
                below
            };
            let left = duration(row).saturating_sub(age(row));
            let level = if sample || open || self.persistent || !self.fade {
                STEPS
            } else {
                (left.as_micros() / STEP.as_micros()).min(u128::from(STEPS)) as u32
            };
            if !sample && !open && !self.persistent {
                soon(
                    now + if self.fade {
                        left.saturating_sub(STEP * level)
                    } else {
                        left
                    },
                );
            }
            let id = row.id;
            shown.push(Shown { id, y, h, level });
            indices.push(index);
        }

        let mut damage = Vec::new();
        let clock = now - self.start;
        let beat = self.beat.is_none_or(|beat| now >= beat);
        let moved = self.whole || shown != self.shown;
        if moved {
            let changed = if self.whole {
                area
            } else {
                // The lines that are new, gone, moved or paler.
                let differ = |a: &[Shown], b: &[Shown]| {
                    a.iter()
                        .filter(|line| !b.contains(line))
                        .fold(Area::new(0, 0, 0, 0), |all, line| {
                            all.join(Area::new(0, line.y, area.w, line.h))
                        })
                };
                differ(&shown, &self.shown).join(differ(&self.shown, &shown))
            };
            if self.locked {
                // The lines lie one on another and replace what was there: only what is around them is emptied.
                let first = shown.iter().map(|line| line.y).min().unwrap_or(area.h);
                let last = shown.iter().map(|line| line.y + line.h).max().unwrap_or(area.h);
                for around in [
                    Area::new(0, 0, area.w, first),
                    Area::new(0, last, area.w, area.h - last),
                ] {
                    self.canvas.clear(around.meet(changed));
                }
            } else {
                Self::ground(&mut self.canvas, changed, &self.style, self.web);
            }
            if let Some(bar) = self.bar.as_ref().filter(|_| changed.y < bar_end) {
                self.canvas.put(bar, bar.area(), 0, 0, 255);
            }
            damage.push(changed);
        }
        let changed = damage.first().copied().unwrap_or(Area::new(0, 0, 0, 0));

        for (line, &index) in shown.iter().zip(&indices) {
            let place = Area::new(0, line.y, area.w, line.h);
            let drawn = !place.meet(changed).is_empty();
            let row = if sample {
                self.samples.get_mut(index)
            } else {
                self.rows.get_mut(index)
            };
            let Some(row) = row else { continue };
            let Some(art) = &mut row.art else { continue };
            let bubble = art.holes;
            let level = line.level * 255 / STEPS;
            let part = Area::new(0, 0, area.w, line.h);
            if drawn {
                if bubble && !self.locked {
                    // The panel stays behind the round corners.
                    self.canvas.over(&art.canvas, part, 0, line.y, level);
                } else {
                    self.canvas.put(&art.canvas, part, 0, line.y, level);
                }
            }
            // Pictures laid over one another are drawn together, the first one lowest.
            let mut late = Area::new(0, 0, 0, 0);
            for mover in &mut art.movers {
                let (frame, left) = mover.picture.at(clock);
                if left != Duration::MAX {
                    soon((now + left).max(if beat { now } else { self.beat.unwrap_or(now) } + BEAT));
                }
                if frame != mover.frame && beat {
                    mover.frame = frame;
                    late = late.join(mover.area());
                }
            }
            let late = late.meet(part);
            if !drawn && !late.is_empty() {
                if bubble && !self.locked {
                    Self::ground(
                        &mut self.canvas,
                        Area::new(late.x, line.y + late.y, late.w, late.h),
                        &self.style,
                        false,
                    );
                    self.canvas.over(&art.canvas, late, late.x, line.y + late.y, level);
                } else {
                    self.canvas.put(&art.canvas, late, late.x, line.y + late.y, level);
                }
                damage.push(Area::new(late.x, line.y + late.y, late.w, late.h));
            }
            for mover in &art.movers {
                let seen = if drawn { part } else { late }.meet(mover.area());
                if !seen.is_empty() {
                    let from = Area::new(seen.x - mover.x, seen.y - mover.y, seen.w, seen.h);
                    let picture = &mover.picture.frames[mover.frame].0;
                    self.canvas.over(picture, from, seen.x, line.y + seen.y, level);
                }
            }
        }
        if beat && !damage.is_empty() {
            self.beat = Some(now + BEAT);
        }
        if moved && !self.locked {
            let u = |n: f32| (n * self.scale).round();
            if self.web && cfg!(windows) {
                // A click falls through what isn't there at all, and these edges resize the window over the page.
                let edge = u(crate::EDGE as f32) as i32;
                for side in [
                    Area::new(0, top, edge, area.h - top),
                    Area::new(area.w - edge, top, edge, area.h - top),
                    Area::new(edge, area.h - edge, area.w - 2 * edge, edge),
                ] {
                    self.canvas.fill(side, 0., [0, 0, 0], 1, None);
                }
            }
            let edge = ink(self.style.tones.border);
            self.canvas.fill(area, 0., edge, 255, Some(u(1.)));
            // Where it is pulled larger.
            for line in 1..=3 {
                let long = (line * 4) * u(1.) as i32;
                let (x, y) = (area.w - u(4.) as i32 - long, area.h - u(4.) as i32);
                for n in 0..=long {
                    self.canvas.dot(x + n, y - n, ink(self.style.tones.icon), 255);
                }
            }
        }
        let empty = self.locked && shown.is_empty();
        (self.shown, self.whole) = (shown, false);
        if moved && self.style.marks {
            self.outline();
        }
        if open {
            let had = self.edit.tall;
            self.tools(bar_end);
            if self.edit.tall != had {
                // They took more lines, or fewer: the messages go under them in the next one.
                self.whole = true;
                next = Some(now);
            }
        }
        damage.retain(|part| !part.is_empty());
        Frame { damage, next, empty }
    }

    /// Draws the tools under the bar.
    fn tools(&mut self, top: i32) {
        let samples = self.samples.iter().map(|row| &row.value);
        let mut kit = Kit {
            text: &mut self.text,
            pictures: &mut self.pictures,
            style: &self.style,
            // A person's words and something that happened.
            samples: samples
                .clone()
                .take(1)
                .chain(samples.skip(1).filter(|line| line["event"].is_string()).take(1))
                .cloned()
                .collect(),
        };
        self.edit.draw(&mut self.canvas, top, &mut kit);
    }

    /// Every font it can write with.
    pub fn fonts(&mut self) -> Vec<String> {
        self.text.families()
    }
    pub fn shot(&self) -> Option<String> {
        encoded(&self.canvas)
    }
}

/// A picture for the core, unless it is empty or too large to send.
pub fn encoded(canvas: &Canvas) -> Option<String> {
    use base64::Engine as _;
    let png = (canvas.w > 0 && canvas.h > 0).then(|| canvas.png())?;
    (png.len() <= 4_000_000).then(|| base64::engine::general_purpose::STANDARD.encode(png))
}

/// The place in pixels of its screen, `scale` of them to a point.
pub fn pixels(place: Place, scale: f32) -> Area {
    let at = |n: i32| (n as f32 * scale).round() as i32;
    Area::new(at(place.x), at(place.y), at(place.w).max(1), at(place.h).max(1))
}

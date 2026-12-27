//! One chat line, laid out as the app's Chat page does it (`frontend/src/controls/chat.rs`, `line_content`) and
//! drawn once. The sizes there are for 13 pixel text: `Style::u` turns them into this window's.
use crate::pictures::{Fit, Picture, Pictures};
use crate::pixels::{ink, Area, Canvas, Ink};
use crate::text::{Font, Text, Word};
use serde_json::Value;
use std::rc::Rc;
use streamerz_common::color::{fix_contrast, parse_hex, Rgb, Tones};
use streamerz_common::line::{direction, visual_order, Mods};

const FONT: f32 = 13.;
const LINE: f32 = 18.;
const CAPTION: f32 = 12.;
const CAPTION_LINE: f32 = 16.;
const XS: f32 = 4.;
const SM: f32 = 8.;

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub enum Look {
    /// The Chat page's own lines.
    #[default]
    Default,
    /// The same with nothing between them and no emote taller than its line.
    Compact,
    /// Each line on a rounded card.
    Bubble,
}

#[derive(Clone, PartialEq)]
pub struct Style {
    pub look: Look,
    pub tones: Tones,
    /// Text, in the window's own pixels.
    pub size: f32,
    pub spacing: f32,
    /// Of what is behind the lines, out of 255.
    pub opacity: u32,
    pub time: bool,
    pub badges: bool,
    pub avatars: bool,
    /// Emotes show their first frame.
    pub still: bool,
    /// Names whose mention is set apart: the user's own accounts.
    pub me: Vec<String>,
}
impl Style {
    /// A size of the Chat page in this window.
    fn u(&self, n: f32) -> f32 {
        (n * self.size / FONT).round()
    }
    fn body(&self) -> Font {
        Font {
            size: self.size,
            line: self.u(LINE),
            bold: false,
            italic: false,
        }
    }
    fn caption(&self) -> Font {
        Font {
            size: self.size * CAPTION / FONT,
            line: self.u(CAPTION_LINE),
            bold: false,
            italic: false,
        }
    }
    /// A colour someone picked, moved just enough to read on the lines' background.
    fn readable(&self, hex: &Value) -> Option<Ink> {
        let ratio = if self.tones.look.contrast { 7. } else { 4.5 };
        let text = hex.as_str()?;
        let parsed = if text.starts_with('#') {
            parse_hex(text)
        } else {
            parse_hex(&format!("#{text}"))
        };
        parsed.map(|c| ink(fix_contrast(c, self.tones.row_hover, ratio)))
    }
    pub fn panel(&self) -> Rgb {
        self.tones.table
    }
    /// An edge around the letters once the game shows through enough to fight them.
    pub fn halo(&self) -> Option<(Ink, u32)> {
        (self.opacity < 190).then(|| (ink(self.panel()), 200 - self.opacity * 2 / 3))
    }
}

/// A moving picture in a line: which, where in it, and the frame drawn there last.
pub struct Mover {
    pub picture: Rc<Picture>,
    pub x: i32,
    pub y: i32,
    pub frame: usize,
}
impl Mover {
    pub fn area(&self) -> Area {
        Area::new(self.x, self.y, self.picture.w, self.picture.h)
    }
}
/// A drawn line. The pictures that move aren't in its pixels.
pub struct Art {
    pub bubble: bool,
    pub canvas: Canvas,
    pub movers: Vec<Mover>,
}

enum What {
    /// Its colour, and how far under the line's top it is.
    Word(Word, Ink, f32),
    /// An emote with the ones that go on top of it.
    Pictures(Vec<Rc<Picture>>),
    /// A mention of the user, or the channel a shared chat's message comes from.
    Chip(Option<Rc<Picture>>, Word, Ink, f32),
    Blank,
}
struct Piece {
    w: f32,
    h: f32,
    /// Nothing between it and the one before.
    joined: bool,
    way: Option<bool>,
    what: What,
}

struct Line<'a> {
    style: &'a Style,
    text: &'a mut Text,
    pictures: &'a mut Pictures,
    room: f32,
    pieces: Vec<Piece>,
}
impl Line<'_> {
    fn push(&mut self, w: f32, h: f32, what: What) {
        self.pieces.push(Piece {
            w,
            h,
            joined: false,
            way: None,
            what,
        });
    }
    /// One word, broken where it's wider than the window.
    fn word(&mut self, text: &str, font: Font, ink: Ink, joined: bool) {
        let way = direction(text);
        for (index, word) in self.text.broken(text, font, self.room).into_iter().enumerate() {
            self.pieces.push(Piece {
                w: word.w,
                h: font.line,
                joined: joined || index > 0,
                way,
                what: What::Word(word, ink, 0.),
            });
        }
    }
    /// Words between spaces. Chinese and Japanese have none: a line may end after any letter there.
    fn words(&mut self, text: &str, font: Font, ink: Ink, joined: bool) {
        for (index, word) in text.split(' ').filter(|word| !word.is_empty()).enumerate() {
            let mut joined = joined && index == 0;
            let mut rest = word;
            while let Some(first) = rest.chars().next() {
                let wide = |c: char| matches!(c as u32, 0x2E80..=0x9FFF | 0xF900..=0xFAFF | 0xFF01..=0xFF60 | 0x20000..=0x3FFFF);
                let closes = |c: char| "、。，．！？）」』】〉》：；ー…".contains(c);
                let mut end = if wide(first) {
                    first.len_utf8()
                } else {
                    rest.find(wide).unwrap_or(rest.len())
                };
                while let Some(c) = rest[end..].chars().next().filter(|c| closes(*c)) {
                    end += c.len_utf8();
                }
                self.word(&rest[..end], font, ink, joined);
                joined = true;
                rest = &rest[end..];
            }
        }
    }
    fn picture(&mut self, picture: Option<Rc<Picture>>, room: f32, blank: f32) {
        match picture {
            Some(picture) => self.push(
                picture.w as f32,
                room.max(picture.h as f32),
                What::Pictures(vec![picture]),
            ),
            None if blank > 0. => self.push(blank, room, What::Blank),
            None => {}
        }
    }
    fn chip(&mut self, icon: Option<Rc<Picture>>, word: Word, ink: Ink, pad: f32) {
        let icon_room = icon.as_ref().map_or(0., |i| i.w as f32 + self.style.u(XS));
        let line = self.style.u(LINE);
        self.push(word.w + icon_room + pad * 2., line, What::Chip(icon, word, ink, pad));
    }

    /// Where each piece goes, and how tall they are together.
    fn places(&self, gap: f32) -> (Vec<(f32, f32)>, f32) {
        let mut places = vec![(0., 0.); self.pieces.len()];
        let mut ways = Vec::new();
        let (mut top, mut first) = (0., 0);
        while first < self.pieces.len() {
            let (mut wide, mut tall, mut end) = (0., 0f32, first);
            while let Some(piece) = self.pieces.get(end) {
                let space = if end == first || piece.joined { 0. } else { gap };
                if end > first && wide + space + piece.w > self.room {
                    break;
                }
                wide += space + piece.w;
                tall = tall.max(piece.h);
                end += 1;
            }
            ways.clear();
            ways.extend(self.pieces[first..end].iter().map(|p| p.way));
            let (mut x, mut before) = (0., None);
            for at in visual_order(&ways) {
                // Between two neighbours the later one says whether they touch, whichever way they are read.
                if let Some(before) = before {
                    let later: usize = at.max(before);
                    x += if self.pieces[first + later].joined && at.abs_diff(before) == 1 {
                        0.
                    } else {
                        gap
                    };
                }
                places[first + at] = (x, top);
                x += self.pieces[first + at].w;
                before = Some(at);
            }
            top += tall;
            first = end;
        }
        (places, top)
    }
}

/// Draws `line` `width` wide.
pub fn draw(line: &Value, width: i32, style: &Style, text: &mut Text, pictures: &mut Pictures) -> Art {
    let s = style;
    let tones = &s.tones;
    let look = match line["look"].as_str() {
        Some("compact") => Look::Compact,
        Some("bubble") => Look::Bubble,
        Some("default") => Look::Default,
        _ => s.look,
    };
    let (compact, bubble) = (look == Look::Compact, look == Look::Bubble);
    let (body, caption) = (s.body(), s.caption());
    let bold = Font { bold: true, ..body };
    let quiet = ink(tones.muted_foreground);
    let plain = ink(line["foreground"]
        .as_str()
        .and_then(parse_hex)
        .unwrap_or(tones.foreground));
    let accent = line["accent"].as_str().and_then(|_| s.readable(&line["accent"]));
    let tint = accent.unwrap_or(ink(tones.primary));
    let pad = if bubble { s.u(SM + 2.) } else { s.u(SM) };
    let (above, gap) = if compact {
        (s.u(1.), 0.)
    } else if bubble {
        (s.u(XS + 1.), s.u(XS))
    } else {
        (s.u(XS), 0.)
    };
    let edge = if accent.is_some() { s.u(2.).max(1.) } else { 0. };
    let room = (width as f32 - pad * 2. - edge).max(1.);
    let file = |url: &Value| line["files"].get(url.as_str()?)?.as_str();
    let fit = |h: f32| Fit {
        h: h as i32,
        still: s.still,
        ..Default::default()
    };
    let small = s.u(16.);
    let logo = line["platform"]
        .as_str()
        .filter(|_| line["plain"] != true)
        .and_then(|p| pictures.icon(&format!("brands/{p}.svg"), small as i32, plain));
    let time = (line["time"].as_str().filter(|_| s.time)).map(|time| text.word(time, caption));

    // What stands left of the words, on every line of them. Compact lets the words use its room.
    let mut lead = 0.;
    if !compact {
        lead += time.as_ref().map_or(0., |t| t.w + s.u(SM));
        lead += logo.as_ref().map_or(0., |l| l.w as f32 + s.u(SM));
    }
    let mut flow = Line {
        style,
        text,
        pictures,
        room: (room - lead).max(s.size),
        pieces: Vec::new(),
    };
    let tall = body.line;
    if compact {
        if let Some(time) = &time {
            flow.push(
                time.w,
                tall,
                What::Word(time.clone(), quiet, (tall - caption.line) / 2.),
            );
        }
        flow.picture(logo.clone(), tall, 0.);
    }
    if let Some(name) = line["sourceChannel"]["name"].as_str().filter(|n| !n.is_empty()) {
        let icon = flow.pictures.icon("icons/users.svg", s.u(12.) as i32, quiet);
        let word = flow.text.cut(name, caption, flow.room / 2.);
        flow.chip(icon, word, quiet, s.u(6.));
    }
    if s.avatars {
        if let Some(path) = file(&line["avatar"]) {
            let fit = Fit {
                square: true,
                round: true,
                ..fit(tall)
            };
            let avatar = flow.pictures.file(path, fit);
            flow.picture(avatar, tall, 0.);
        }
    }
    if s.badges {
        for badge in line["badges"].as_array().into_iter().flatten().take(6) {
            let art = badge["art"].as_str();
            let picture = if let Some(path) = file(&badge["url"]) {
                let square = Fit {
                    square: true,
                    ..fit(small)
                };
                flow.pictures.file(path, square)
            } else if badge["url"].as_str().is_some_and(|url| !url.is_empty()) && line["files"].is_object() {
                None
            } else if let Some(art) = art {
                flow.pictures.icon(&format!("badges/{art}.svg"), small as i32, plain)
            } else {
                let icon = badge["icon"].as_str().unwrap_or("award");
                flow.pictures.icon(&format!("icons/{icon}.svg"), small as i32, plain)
            };
            flow.picture(picture, tall, small);
        }
    }
    let name = line["user"].as_str().unwrap_or_default();
    let name_ink = s.readable(&line["color"]).unwrap_or(plain);
    if !name.is_empty() {
        let first = flow.pieces.len();
        flow.word(&format!("{name}:"), bold, name_ink, false);
        // Read on its own: it never moves behind the words it introduces.
        flow.pieces[first..].iter_mut().for_each(|piece| piece.way = None);
    }
    let event = line["event"].as_str();
    if event.is_some() {
        if let Some(icon) = line["icon"].as_str().filter(|icon| !icon.is_empty()) {
            let icon = flow.pictures.icon(&format!("icons/{icon}.svg"), s.u(14.) as i32, tint);
            flow.picture(icon, tall, 0.);
        }
    }
    if let Some(event) = event {
        flow.words(event, body, tint, false);
    }
    if let Some(cost) = line["cost"].as_u64() {
        match line["costIcon"].as_str().filter(|icon| !icon.is_empty()) {
            Some(url) if url.starts_with("http") => {
                if let Some(path) = file(&line["costIcon"]) {
                    let picture = flow.pictures.file(path, fit(small));
                    flow.picture(picture, tall, 0.);
                }
            }
            Some(icon) => {
                let icon = flow.pictures.icon(&format!("icons/{icon}.svg"), s.u(14.) as i32, tint);
                flow.picture(icon, tall, 0.);
            }
            None => {}
        }
        flow.word(&cost.to_string(), bold, tint, false);
    }
    // In compact a picture is as tall as its line, whatever it is.
    let size = |n: f32| if compact { tall } else { s.u(n) };
    if let Some(path) = file(&line["picture"]) {
        let picture = flow
            .pictures
            .file(path, fit(size(if line["huge"] == true { 72. } else { 28. })));
        flow.picture(picture, tall, 0.);
    }
    let action = line["action"] == true;
    let (words, words_ink) = (Font { italic: action, ..body }, if action { name_ink } else { plain });
    let parts = line["parts"].as_array().filter(|parts| !parts.is_empty());
    if parts.is_none() {
        flow.words(line["text"].as_str().unwrap_or_default(), words, words_ink, false);
    }
    for part in parts.into_iter().flatten() {
        if let Some(said) = part["t"].as_str() {
            for word in said.split(' ').filter(|word| !word.is_empty()) {
                let name = word.trim_end_matches(|c: char| !c.is_alphanumeric() && c != '_');
                let ours = name.len() > 1
                    && name.starts_with('@')
                    && !s.me.is_empty()
                    && if name[1..].is_ascii() {
                        s.me.iter().any(|me| me.eq_ignore_ascii_case(&name[1..]))
                    } else {
                        s.me.contains(&name[1..].to_lowercase())
                    };
                if !ours {
                    flow.words(word, words, words_ink, false);
                    continue;
                }
                let shaped = flow.text.word(name, words);
                flow.chip(None, shaped, words_ink, s.u(XS));
                flow.words(&word[name.len()..], body, plain, true);
            }
        } else if let Some(emote) = part["e"].as_str() {
            let mods = Mods::from_json(&part["mods"]);
            let tall_as = fit(size(if part["big"] == true { 72. } else { 24. }));
            let picture = file(&part["u"]).and_then(|path| flow.pictures.file(path, Fit { mods, ..tall_as }));
            let bits = part["bits"].as_u64();
            let cheer = s.readable(&part["color"]).unwrap_or(tint);
            match picture {
                Some(picture) => {
                    let mut stack = vec![picture];
                    let mods = mods.without_wide();
                    for over in part["over"].as_array().into_iter().flatten() {
                        let over = file(&over["u"]).and_then(|path| flow.pictures.file(path, Fit { mods, ..tall_as }));
                        stack.extend(over);
                    }
                    let (w, h) = (stack[0].w as f32, tall.max(stack[0].h as f32));
                    flow.push(w, h, What::Pictures(stack));
                    if let Some(bits) = bits {
                        flow.word(&bits.to_string(), bold, cheer, false);
                    }
                }
                None if bits.is_some() => flow.word(emote, bold, cheer, false),
                None => flow.word(emote, body, quiet, false),
            }
        }
    }
    if let Some(path) = file(&line["gif"]) {
        let picture = flow.pictures.file(path, fit(size(96.)));
        flow.picture(picture, tall, 0.);
    }

    let (places, height) = flow.places(s.u(XS));
    let pieces = std::mem::take(&mut flow.pieces);
    let height = height.max(tall);
    let head_gap = s.u(if compact { 0. } else { XS });
    let tag = line["tag"].as_str().map(|tag| text.cut(tag, caption, room));
    let reply = line["reply"].as_object().map(|reply| {
        let said = |key: &str| reply.get(key).and_then(Value::as_str).unwrap_or_default();
        let icon = pictures.icon("icons/corner-up-left.svg", s.u(12.) as i32, quiet);
        let wide = icon.as_ref().map_or(0., |i| i.w as f32 + s.u(XS));
        (
            icon,
            text.cut(&format!("{}: {}", said("user"), said("text")), caption, room - wide),
            wide,
        )
    });
    let heads = tag.is_some() as u8 as f32 + reply.is_some() as u8 as f32;
    let card = above * 2. + heads * (caption.line + head_gap) + height;
    let mut canvas = Canvas::new(width, (card + gap + s.u(s.spacing)) as i32);
    let card = Area::new(0, 0, width, card as i32);
    let round = if bubble { s.u(SM) } else { 0. };
    canvas.fill(card, round, ink(s.panel()), s.opacity, None);
    if edge > 0. {
        // The mark on the left, inside the card's round corners.
        let mark = line["accent"].as_str().and_then(parse_hex).unwrap_or(tones.border);
        let inset = if bubble { round as i32 / 2 } else { 0 };
        let mark_area = Area::new(0, inset, edge as i32, card.h - inset * 2);
        canvas.fill(mark_area, 0., ink(mark), 255, None);
    }
    let halo = s.halo();
    let left = pad + edge;
    let mut y = above;
    if let Some(tag) = &tag {
        text.draw(&mut canvas, tag, left, y, accent.unwrap_or(quiet), halo);
        y += caption.line + head_gap;
    }
    if let Some((icon, word, wide)) = &reply {
        if let Some(icon) = icon {
            let down = (caption.line - icon.h as f32) / 2.;
            canvas.over(
                &icon.frames[0].0,
                icon.frames[0].0.area(),
                left as i32,
                (y + down) as i32,
                255,
            );
        }
        text.draw(&mut canvas, word, left + wide, y, quiet, halo);
        y += caption.line + head_gap;
    }
    let mut x = left;
    if !compact {
        if let Some(time) = &time {
            text.draw(&mut canvas, time, x, y + (tall - caption.line) / 2., quiet, halo);
            x += time.w + s.u(SM);
        }
        if let Some(logo) = &logo {
            let down = (tall - logo.h as f32) / 2.;
            canvas.over(
                &logo.frames[0].0,
                logo.frames[0].0.area(),
                x as i32,
                (y + down) as i32,
                255,
            );
        }
    }
    let mut movers = Vec::new();
    for (piece, (px, py)) in pieces.iter().zip(places) {
        let (px, py) = (left + lead + px, y + py);
        match &piece.what {
            What::Word(word, ink, down) => text.draw(&mut canvas, word, px, py + down, *ink, halo),
            What::Pictures(stack) => {
                // Drawn for good only when none of them moves: what is on top has to stay there.
                let moves = stack.iter().any(|picture| picture.frames.len() > 1);
                for picture in stack {
                    let x = (px + (piece.w - picture.w as f32) / 2.) as i32;
                    let y = (py + (piece.h - picture.h as f32) / 2.) as i32;
                    if moves {
                        movers.push(Mover {
                            picture: picture.clone(),
                            x,
                            y,
                            frame: 0,
                        });
                    } else {
                        canvas.over(&picture.frames[0].0, picture.frames[0].0.area(), x, y, 255);
                    }
                }
            }
            What::Chip(icon, word, letters, pad) => {
                let area = Area::new(px as i32, py as i32, piece.w as i32, tall as i32);
                let round = if icon.is_some() { tall / 2. } else { s.u(6.) };
                canvas.fill(area, round, ink(tones.muted), 255, None);
                canvas.fill(area, round, ink(tones.border), 255, Some(1.));
                let mut x = px + pad;
                let mut down = 0.;
                if let Some(icon) = icon {
                    let middle = (py + (tall - icon.h as f32) / 2.) as i32;
                    canvas.over(&icon.frames[0].0, icon.frames[0].0.area(), x as i32, middle, 255);
                    x += icon.w as f32 + s.u(XS);
                    down = (tall - caption.line) / 2.;
                }
                text.draw(&mut canvas, word, x, py + down, *letters, None);
            }
            What::Blank => {}
        }
    }
    Art { canvas, movers, bubble }
}

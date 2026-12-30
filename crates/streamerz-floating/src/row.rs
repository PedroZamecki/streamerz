//! One chat line, laid out as its design says (`streamerz_common::design`) and drawn once. Without one it is as on the
//! app's Chat page (`frontend/src/controls/chat.rs`, `line_content`). The sizes there are for 13 pixel text: `Style::u`
//! turns them into this window's, and `Style::p` those of a design, which are for 16.
use crate::pictures::{Fit, Picture, Pictures};
use crate::pixels::{ink, Area, Canvas, Ink};
use crate::text::{Edge, Font, Text, Word};
use serde_json::Value;
use std::rc::Rc;
use streamerz_common::color::{contrast, fix_contrast, mix, parse_hex, Rgb, Tones};
use streamerz_common::design::{Align, Arrange, Design, Frame, Part, Words, LOOKS, PERSON};
use streamerz_common::line::{direction, visual_order, Mods};

const FONT: f32 = 13.;
const LINE: f32 = 18.;
const CAPTION: f32 = 12.;
const XS: f32 = 4.;
const SM: f32 = 8.;
/// A design's numbers are for text of this size.
const DESIGN: f32 = 16.;
const WHITE: Rgb = [1.; 3];
const BLACK: Rgb = [0.; 3];

#[derive(Clone, PartialEq)]
pub struct Style {
    pub look: String,
    /// What the user changed of the look, and the two together.
    pub changes: Value,
    pub design: Design,
    pub tones: Tones,
    /// Of the text and of the box, when the window says them.
    pub foreground: Option<Rgb>,
    pub background: Option<Rgb>,
    /// Text, in the window's own pixels, and how many of those a point is.
    pub size: f32,
    pub scale: f32,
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
    /// Each line says where its parts are.
    pub marks: bool,
}
impl Style {
    /// A size of the Chat page in this window.
    fn u(&self, n: f32) -> f32 {
        (n * self.size / FONT).round()
    }
    /// A size of a design in this window, which grows with the text.
    fn p(&self, n: f32) -> f32 {
        (n * self.size / DESIGN).round()
    }
    /// A size in points: an edge is as thick with large text.
    fn px(&self, n: u32) -> f32 {
        (n as f32 * self.scale).round()
    }
    fn font(&self, text: &mut Text, words: &Words, usual: f32) -> Font {
        let size = if words.size == 0 { usual } else { self.px(words.size) };
        Font {
            size,
            line: (size * LINE / FONT).round(),
            bold: words.bold,
            italic: words.italic,
            family: text.family(&words.font),
        }
    }
    fn ratio(&self) -> f64 {
        if self.tones.look.contrast {
            7.
        } else {
            4.5
        }
    }
    /// An edge around the letters once the game shows through enough to fight them.
    fn halo(&self, on: Rgb) -> Option<Edge> {
        (self.opacity < 190).then(|| Edge {
            ink: ink(on),
            much: 200 - self.opacity * 2 / 3,
            wide: 1,
        })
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
    /// What is behind it shows around it.
    pub holes: bool,
    pub canvas: Canvas,
    pub movers: Vec<Mover>,
    /// Where its parts are, the ones on top last.
    pub spots: Vec<(Part, Area)>,
    /// The edge of the names' column, with where the box's room begins and how wide it is.
    pub split: Option<(i32, f32, f32)>,
}

/// A few words of one part: their colour and what is around the letters.
struct Said {
    word: Word,
    ink: Ink,
    edge: Option<Edge>,
}
enum What {
    Word(Said),
    /// An emote with the ones that go on top of it.
    Pictures(Vec<Rc<Picture>>),
    /// A mention of the user.
    Chip(Word, Ink, f32),
    /// The channel a shared chat's message comes from, with the platform's logo at its bottom right.
    Channel(Rc<Picture>, Option<Rc<Picture>>),
    /// A badge that is a label: its picture, its words, its colour and its edge's.
    Pill(Option<Sign>, Option<Word>, Ink, Option<Ink>),
    /// The place of a picture that is on its way.
    Blank(bool),
}
/// A picture, or the side of the place it will take.
enum Sign {
    Here(Rc<Picture>),
    Later(f32),
}
/// Something on a line, `up` over the letters' own line and `down` under it.
struct Piece {
    part: Part,
    w: f32,
    up: f32,
    down: f32,
    /// Nothing between it and the one before.
    joined: bool,
    way: Option<bool>,
    what: What,
}
impl Piece {
    fn h(&self) -> f32 {
        self.up + self.down
    }
}
/// A picture the core knows, or not yet, or never will.
enum File<'a> {
    Here(&'a str),
    Later,
    Never,
}

struct Line<'a> {
    style: &'a Style,
    text: &'a mut Text,
    pictures: &'a mut Pictures,
    room: f32,
    part: Part,
    edge: Option<Edge>,
    /// How far over the letters' line the middle of the text is: pictures are around it.
    middle: f32,
    pieces: Vec<Piece>,
}
impl Line<'_> {
    fn push(&mut self, w: f32, h: f32, what: What) {
        self.pieces.push(Piece {
            part: self.part,
            w,
            up: h / 2. + self.middle,
            down: h / 2. - self.middle,
            joined: false,
            way: None,
            what,
        });
    }
    fn shaped(&mut self, word: Word, font: Font, ink: Ink, joined: bool, way: Option<bool>) {
        self.pieces.push(Piece {
            part: self.part,
            w: word.w,
            up: word.base,
            down: font.line - word.base,
            joined,
            way,
            what: What::Word(Said {
                word,
                ink,
                edge: self.edge,
            }),
        });
    }
    /// One word, broken where it's wider than the window.
    fn word(&mut self, text: &str, font: Font, ink: Ink, joined: bool) {
        let way = direction(text);
        for (index, word) in self.text.broken(text, font, self.room).into_iter().enumerate() {
            self.shaped(word, font, ink, joined || index > 0, way);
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
    fn icon(&mut self, path: &str, size: f32, ink: Ink) {
        if let Some(icon) = self.pictures.icon(path, size as i32, ink) {
            self.push(icon.w as f32, icon.h as f32, What::Pictures(vec![icon]));
        }
    }
    fn chip(&mut self, word: Word, line: f32, ink: Ink, pad: f32) {
        self.push(word.w + pad * 2., line, What::Chip(word, ink, pad));
    }
    /// A badge `side` tall: its picture, its place while it comes, or a sign for one that won't.
    fn badge(&mut self, badge: &Value, file: File, side: f32, plain: Ink) {
        let has = |key: &str| badge[key].as_str().filter(|value| !value.is_empty());
        let hue = |key: &str| has(key).and_then(parse_hex).map(ink);
        let (said, back) = (has("text"), hue("back"));
        let label = said.is_some() || back.is_some();
        // Beside words the picture leaves a rim of the colour around it.
        let inner = if label { side - 2. } else { side };
        let fit = Fit {
            h: inner as i32,
            square: true,
            still: self.style.still,
            ..Default::default()
        };
        let here = match file {
            File::Here(path) => self.pictures.file(path, fit),
            _ => None,
        };
        let sign = match (&here, file) {
            (Some(_), _) => here.map(Sign::Here),
            (None, File::Later) => Some(Sign::Later(inner)),
            _ if said.is_some() => None,
            _ => {
                let path = match has("art") {
                    Some(art) => format!("badges/{art}.svg"),
                    None => format!("icons/{}.svg", has("icon").unwrap_or("award")),
                };
                self.pictures.icon(&path, inner as i32, plain).map(Sign::Here)
            }
        };
        if !label {
            return match sign {
                Some(Sign::Here(picture)) => self.push(side, side, What::Pictures(vec![picture])),
                Some(Sign::Later(_)) => self.push(side, side, What::Blank(false)),
                None => {}
            };
        }
        let font = Font {
            size: (side * 0.66).round(),
            line: side,
            bold: true,
            italic: false,
            family: 0,
        };
        let word = said.map(|said| self.text.cut(said, font, side * 6.));
        let wide = match (&sign, &word) {
            (Some(_), Some(word)) => 1. + inner + 2. + word.w + (side * 0.35).round(),
            (None, Some(word)) => word.w + (side * 0.8).round(),
            _ => side,
        };
        let back = back.unwrap_or(ink(self.style.tones.muted));
        self.push(wide, side, What::Pill(sign, word, back, hue("edge")));
    }
}

/// A line of pieces that were laid out: where it starts, how tall, and where its letters stand.
struct Laid {
    first: usize,
    end: usize,
    top: f32,
    h: f32,
    base: f32,
}
#[derive(Default)]
struct Block {
    places: Vec<(f32, f32)>,
    lines: Vec<Laid>,
    w: f32,
    h: f32,
}
impl Block {
    fn base(&self) -> f32 {
        self.lines.first().map_or(0., |line| line.base)
    }
}

/// Puts pieces on lines no wider than `room`, each at least as tall as text of `strut` over and under its letters.
fn flow(pieces: &[Piece], room: f32, gap: f32, align: Align, strut: (f32, f32)) -> Block {
    let mut block = Block {
        places: vec![(0., 0.); pieces.len()],
        ..Default::default()
    };
    let mut ways = Vec::new();
    let mut first = 0;
    while first < pieces.len() {
        let (mut wide, mut end) = (0., first);
        let (mut up, mut down) = strut;
        while let Some(piece) = pieces.get(end) {
            let space = if end == first || piece.joined { 0. } else { gap };
            if end > first && wide + space + piece.w > room {
                break;
            }
            wide += space + piece.w;
            (up, down) = (up.max(piece.up), down.max(piece.down));
            end += 1;
        }
        let (base, h) = (up.round(), (up + down).round());
        ways.clear();
        ways.extend(pieces[first..end].iter().map(|p| p.way));
        let spare = (room - wide).max(0.);
        let mut x = match align {
            Align::Left => 0.,
            Align::Center => (spare / 2.).round(),
            Align::Right => spare,
        };
        let mut before = None;
        for at in visual_order(&ways) {
            // Between two neighbours the later one says whether they touch, whichever way they are read.
            if let Some(before) = before {
                let later: usize = at.max(before);
                x += if pieces[first + later].joined && at.abs_diff(before) == 1 {
                    0.
                } else {
                    gap
                };
            }
            block.places[first + at] = (x, block.h + base - pieces[first + at].up);
            x += pieces[first + at].w;
            before = Some(at);
        }
        block.lines.push(Laid {
            first,
            end,
            top: block.h,
            h,
            base,
        });
        block.w = block.w.max(wide);
        block.h += h;
        first = end;
    }
    block
}

/// What a design's colour is for this line.
fn hue(text: &str, person: Option<Rgb>, tones: &Tones) -> Option<Rgb> {
    if text == PERSON {
        return Some(person.unwrap_or(tones.primary));
    }
    parse_hex(text).filter(|_| !text.is_empty())
}
/// Black or white, whichever is read better on `on`.
fn plainest(on: Rgb) -> Rgb {
    if contrast(WHITE, on) >= contrast(BLACK, on) {
        WHITE
    } else {
        BLACK
    }
}

/// A link's card: the picture's place, then its name and where it is.
struct Card {
    picture: Option<Rc<Picture>>,
    logo: Option<Rc<Picture>>,
    side: i32,
    title: Word,
    detail: Word,
}

/// Where the pieces of a block are drawn.
struct Pen<'a> {
    canvas: Canvas,
    movers: Vec<Mover>,
    spots: Vec<(Part, Area)>,
    style: &'a Style,
    text: &'a mut Text,
}
impl Pen<'_> {
    fn still(&mut self, picture: &Picture, x: f32, y: f32) {
        let frame = &picture.frames[0].0;
        self.canvas.over(frame, frame.area(), x as i32, y as i32, 255);
    }
    fn block(&mut self, pieces: &[Piece], block: &Block, (ox, oy): (f32, f32), words: &dyn Fn(Part) -> Look) {
        // What is behind the words of each part, and the line under them, go along the whole of it.
        for line in &block.lines {
            let mut runs: Vec<(Part, f32, f32, bool)> = Vec::new();
            for (piece, place) in pieces.iter().zip(&block.places).take(line.end).skip(line.first) {
                let (from, to) = (place.0, place.0 + piece.w);
                let said = matches!(piece.what, What::Word(_));
                match runs.iter_mut().find(|run| run.0 == piece.part) {
                    Some(run) => (run.1, run.2, run.3) = (run.1.min(from), run.2.max(to), run.3 | said),
                    None => runs.push((piece.part, from, to, said)),
                }
            }
            for (part, from, to, said) in runs {
                let look = words(part);
                let area = Area::new(
                    (ox + from) as i32,
                    (oy + line.top) as i32,
                    (to - from) as i32,
                    line.h as i32,
                );
                if let Some(back) = look.back {
                    let rim = self.style.u(3.) as i32;
                    let area = Area::new(area.x - rim, area.y, area.w + rim * 2, area.h);
                    self.canvas.fill(area, self.style.u(XS), back, 255, None);
                }
                if let Some(under) = look.under.filter(|_| said) {
                    let thick = (look.size / 14.).round().max(1.);
                    let y = oy + line.top + line.base + (look.size * 0.12).round().max(1.);
                    let area = Area::new(area.x, y as i32, area.w, thick as i32);
                    self.canvas.fill(area, 0., under, 255, None);
                }
                if self.style.marks {
                    self.spots.push((part, area));
                }
            }
        }
        for (piece, place) in pieces.iter().zip(&block.places) {
            if let What::Word(said) = &piece.what {
                if let Some(edge) = said.edge {
                    self.text
                        .edge(&mut self.canvas, &said.word, ox + place.0, oy + place.1, edge);
                }
            }
        }
        for (piece, place) in pieces.iter().zip(&block.places) {
            self.piece(piece, ox + place.0, oy + place.1);
        }
    }
    fn piece(&mut self, piece: &Piece, px: f32, py: f32) {
        let s = self.style;
        let tones = &s.tones;
        let h = piece.h();
        let area = Area::new(px as i32, py as i32, piece.w as i32, h as i32);
        match &piece.what {
            What::Word(said) => self.text.draw(&mut self.canvas, &said.word, px, py, said.ink),
            What::Pictures(stack) => {
                // Drawn for good only when none of them moves: what is on top has to stay there.
                let moves = stack.iter().any(|picture| picture.frames.len() > 1);
                for picture in stack {
                    let x = px + (piece.w - picture.w as f32) / 2.;
                    let y = py + (h - picture.h as f32) / 2.;
                    if moves {
                        self.movers.push(Mover {
                            picture: picture.clone(),
                            x: x as i32,
                            y: y as i32,
                            frame: 0,
                        });
                    } else {
                        self.still(picture, x, y);
                    }
                }
            }
            What::Chip(word, letters, pad) => {
                let round = s.u(6.);
                self.canvas.fill(area, round, ink(tones.muted), 255, None);
                self.canvas.fill(area, round, ink(tones.border), 255, Some(1.));
                let y = py + (h - word.line) / 2.;
                self.text.draw(&mut self.canvas, word, px + pad, y, *letters);
            }
            What::Channel(face, logo) => {
                // Until its picture is here, or when it has none, `face` is a sign on a disc.
                let area = Area::new(area.x, area.y, area.h, area.h);
                self.canvas.fill(area, h / 2., ink(tones.muted), 255, None);
                self.still(face, px + (h - face.w as f32) / 2., py + (h - face.h as f32) / 2.);
                if let Some(logo) = logo {
                    let (x, y) = (
                        px as i32 + area.w - logo.w + s.u(2.) as i32,
                        py as i32 + area.h - logo.h + s.u(1.) as i32,
                    );
                    let rim = Area::new(x - 1, y - 1, logo.w + 2, logo.h + 2);
                    self.canvas.fill(rim, s.u(3.), ink(tones.background), 255, None);
                    self.still(logo, x as f32, y as f32);
                }
            }
            What::Pill(sign, word, back, edge) => {
                self.canvas.fill(area, h / 2., *back, 255, None);
                if let Some(edge) = edge {
                    self.canvas.fill(area, h / 2., *edge, 255, Some(1.));
                }
                let mut x = px + 1.;
                match sign {
                    Some(Sign::Here(picture)) => {
                        self.still(picture, x, py + 1.);
                        x += picture.w as f32 + 2.;
                    }
                    Some(Sign::Later(side)) => {
                        let place = Area::new(x as i32, py as i32 + 1, *side as i32, *side as i32);
                        self.canvas.fill(place, side / 2., ink(WHITE), 50, None);
                        x += side + 2.;
                    }
                    None => x = px + (h * 0.4).round(),
                }
                if let Some(word) = word {
                    // The platform's colours are made for white words, on any theme.
                    self.text.draw(&mut self.canvas, word, x, py, ink(WHITE));
                }
            }
            What::Blank(round) => {
                let round = if *round { h / 2. } else { s.u(XS).min(h / 4.) };
                self.canvas.fill(area, round, ink(tones.muted), 200, None);
            }
        }
    }
    /// The nineties' edge: light from the top left, twice.
    fn raised(&mut self, area: Area, face: Rgb, thick: i32) {
        let inks = [(mix(face, WHITE, 0.5), BLACK), (WHITE, mix(face, BLACK, 0.33))];
        for (n, (light, dark)) in inks.into_iter().enumerate() {
            let inset = n as i32 * thick;
            let a = Area::new(area.x + inset, area.y + inset, area.w - inset * 2, area.h - inset * 2);
            for side in [
                Area::new(a.x, a.y + a.h - thick, a.w, thick),
                Area::new(a.x + a.w - thick, a.y, thick, a.h),
            ] {
                self.canvas.fill(side, 0., ink(dark), 255, None);
            }
            for side in [
                Area::new(a.x, a.y, a.w - thick, thick),
                Area::new(a.x, a.y, thick, a.h - thick),
            ] {
                self.canvas.fill(side, 0., ink(light), 255, None);
            }
        }
    }
    /// Minimize, maximize and close, `area` for the three. They only look like it.
    fn buttons(&mut self, area: Area, face: Rgb) {
        let wide = area.w / 3;
        let line = (area.h as f32 / 14.).round().max(1.) as i32;
        let black = ink(BLACK);
        for n in 0..3 {
            let b = Area::new(area.x + n * wide, area.y, wide - i32::from(n == 1) * line, area.h);
            self.canvas.fill(b, 0., ink(face), 255, None);
            self.raised(b, face, 1);
            let side = (area.h / 2).max(4);
            let (x, y) = (b.x + (b.w - side) / 2, b.y + (b.h - side) / 2);
            match n {
                0 => self
                    .canvas
                    .fill(Area::new(x, y + side - line, side - line, line), 0., black, 255, None),
                1 => {
                    self.canvas
                        .fill(Area::new(x, y, side, side), 0., black, 255, Some(line as f32));
                    self.canvas.fill(Area::new(x, y, side, line * 2), 0., black, 255, None);
                }
                _ => {
                    for at in 0..side {
                        for x in [x + at, x + side - 1 - at] {
                            self.canvas
                                .fill(Area::new(x, y + at, line + 1, 1), 0., black, 255, None);
                        }
                    }
                }
            }
        }
    }
}
/// How the words of a part are set off: the colour behind them, the one of the line under them, and their size.
struct Look {
    back: Option<Ink>,
    under: Option<Ink>,
    size: f32,
}

/// Draws `line` `width` wide.
pub fn draw(line: &Value, width: i32, style: &Style, text: &mut Text, pictures: &mut Pictures) -> Art {
    let s = style;
    let tones = &s.tones;
    // An event may have a look of its own.
    let other = line["look"]
        .as_str()
        .filter(|look| *look != s.look && LOOKS.contains(look))
        .map(|look| Design::of(look, &s.changes));
    let d = other.as_ref().unwrap_or(&s.design);
    let person = line["color"].as_str().and_then(|text| {
        if text.starts_with('#') {
            parse_hex(text)
        } else {
            parse_hex(&format!("#{text}"))
        }
    });

    // The colours, each readable on what is behind it unless the user said exactly which.
    let colour = |text: &str| hue(text, person, tones);
    let readable = |c: Rgb, on: Rgb| ink(fix_contrast(c, on, s.ratio()));
    let picked = |text: &str, on: Rgb| {
        let color = colour(text)?;
        Some(if text == PERSON {
            readable(color, on)
        } else {
            ink(color)
        })
    };
    let fill = s.background.or(colour(&d.row.fill)).unwrap_or(tones.table);
    let frame = d.row.frame;
    let stacked = d.arrange == Arrange::Stacked || frame != Frame::None;
    let columns = !stacked && d.arrange == Arrange::Columns;
    let band = colour(&d.title.back)
        .or(match frame {
            Frame::Retro => Some([0., 0., 0.5]),
            Frame::Desk => Some(tones.sidebar),
            Frame::None => None,
        })
        .filter(|_| stacked);
    let over = band.unwrap_or(fill);
    let mine = s.changes["message"]["color"].as_str().is_some_and(|c| !c.is_empty());
    let plain = (line["foreground"].as_str().and_then(parse_hex).map(ink))
        .or_else(|| picked(&d.message.color, fill).filter(|_| mine))
        .or(s.foreground.map(ink))
        .or_else(|| picked(&d.message.color, fill))
        .unwrap_or_else(|| readable(tones.foreground, fill));
    let name_ink = picked(&d.name.color, over).unwrap_or_else(|| match person {
        Some(color) if band == Some(color) => ink(plainest(color)),
        Some(color) => readable(color, over),
        None if band.is_some() => readable(tones.foreground, over),
        None => plain,
    });
    let quiet = readable(tones.muted_foreground, fill);
    let time_on = if stacked { over } else { fill };
    let time_ink = picked(&d.time.color, time_on).unwrap_or_else(|| match band {
        // A strip has colours of its own: a grey would disappear on many.
        Some(band) => readable(mix(plainest(band), band, 0.2), band),
        None => readable(tones.muted_foreground, fill),
    });
    let reply_ink = picked(&d.reply.color, fill).unwrap_or(quiet);
    let accent = line["accent"].as_str().and_then(parse_hex);
    let tint = picked(&d.event.color, fill).unwrap_or_else(|| readable(accent.unwrap_or(tones.primary), fill));
    let edge = |words: &Words, on: Rgb| {
        if words.outline > 0 {
            let dark = if plainest(on) == WHITE { BLACK } else { WHITE };
            return Some(Edge {
                ink: ink(colour(&words.outline_color).unwrap_or(dark)),
                much: 255,
                wide: s.px(words.outline) as i32,
            });
        }
        s.halo(on).filter(|_| on == fill || band.is_none())
    };

    let small_text = s.size * CAPTION / FONT;
    let body = s.font(text, &d.message, s.size);
    let bold = Font { bold: true, ..body };
    let name_font = s.font(text, &d.name, s.size);
    let event_font = s.font(text, &d.event, s.size);
    let time_font = s.font(text, &d.time, small_text);
    let reply_font = s.font(text, &d.reply, small_text);
    let strut = |text: &mut Text, font: Font| {
        let base = text.word("x", font).base;
        (base, font.line - base)
    };
    let (name_strut, body_strut) = (strut(text, name_font), strut(text, body));
    let middle = |(up, down): (f32, f32)| (up - down) / 2.;
    let cased = |words: &Words, text: &str| {
        if words.caps {
            text.to_uppercase()
        } else {
            text.to_owned()
        }
    };

    // The box around it.
    let thick = s.px(1).max(1.);
    let border = if frame == Frame::Retro {
        thick * 3.
    } else {
        s.px(d.row.border)
    };
    let (pad_x, pad_y) = (s.p(d.row.pad_x as f32), s.p(d.row.pad_y as f32));
    let mark = if accent.is_some() && border == 0. {
        s.u(2.).max(1.)
    } else {
        0.
    };
    let gap = s.u(XS);
    let title_pad = s.p(8.);
    let bar = |more: f32| (name_font.line + s.p(4.) * 2. - more).round();
    // What the frame puts at either end of its strip.
    let button = bar(s.p(3.) * 2.);
    let (dot, dots) = (s.p(11.).max(5.), s.p(7.));
    let (before_title, after_title) = match frame {
        Frame::Retro => (0., (button * 1.15).round() * 3. + s.p(4.)),
        Frame::Desk => (dot * 3. + dots * 2. + s.p(8.), 0.),
        Frame::None => (0., 0.),
    };
    let most = (width as f32 - border * 2. - pad_x * 2. - mark).max(s.size);

    let file = |url: &Value| match url.as_str().and_then(|url| line["files"].get(url)) {
        Some(Value::String(path)) => File::Here(path),
        Some(Value::Null) => File::Later,
        _ => File::Never,
    };
    let fit = |h: f32| Fit {
        h: h as i32,
        still: s.still,
        ..Default::default()
    };
    let sized = |size: u32, usual: f32| if size == 0 { usual } else { s.px(size) };
    let small = s.u(16.);
    let shown = line["plain"] != true;
    let name = line["user"].as_str().unwrap_or_default();
    let has_time = s.time && !d.time.hide && shown && line["time"].is_string();
    let has_logo = !d.platform.hide && shown && line["platform"].is_string();
    let has_avatar = s.avatars && !d.avatar.hide && !name.is_empty();
    let aside = has_avatar && stacked && d.avatar.aside;

    let mut l = Line {
        style,
        text,
        pictures,
        room: most,
        part: Part::Time,
        edge: None,
        middle: middle(name_strut),
        pieces: Vec::new(),
    };
    let time = |l: &mut Line| {
        l.part = Part::Time;
        l.edge = edge(&d.time, time_on);
        let word = l.text.word(line["time"].as_str().unwrap_or_default(), time_font);
        l.shaped(word, time_font, time_ink, false, None);
    };
    let shared = line["sourceChannel"].is_object();
    // A message from another channel of a shared chat has that channel's picture there, the logo on it.
    let logo = |l: &mut Line| {
        l.part = Part::Platform;
        let path = format!("brands/{}.svg", line["platform"].as_str().unwrap_or_default());
        let side = sized(d.platform.size, small);
        if !shared {
            return l.icon(&path, side, plain);
        }
        let shape = Fit {
            square: true,
            round: true,
            still: true,
            ..fit(side)
        };
        let picture = match file(&line["sourceChannel"]["avatar"]) {
            File::Here(path) => l.pictures.file(path, shape),
            _ => None,
        };
        let face = picture.or_else(|| l.pictures.icon("icons/users.svg", (side * 0.6) as i32, quiet));
        if let Some(face) = face {
            let mark = l.pictures.icon(&path, (side * 0.55) as i32, plain);
            l.push(side, side, What::Channel(face, mark));
        }
    };
    let face = |l: &mut Line, side: f32| {
        l.part = Part::Avatar;
        let round = !d.avatar.square;
        let shape = Fit {
            square: true,
            round,
            ..fit(side)
        };
        let picture = match file(&line["avatar"]) {
            File::Here(path) => l.pictures.file(path, shape),
            File::Later => return l.push(side, side, What::Blank(round)),
            File::Never => None,
        };
        // Nobody's face: the names stay in line all the same.
        match picture.or_else(|| l.pictures.icon("icons/circle-user.svg", side as i32, quiet)) {
            Some(picture) => l.push(side, side, What::Pictures(vec![picture])),
            None => l.push(side, side, What::Blank(round)),
        }
    };

    // Left of the words, on every line of them.
    let mut order = &d.order[..];
    if d.hang && !stacked {
        while let Some(part @ (Part::Time | Part::Platform)) = order.first() {
            if *part == Part::Platform && has_logo {
                logo(&mut l);
            } else if *part == Part::Time && has_time && d.time.align != Align::Right {
                time(&mut l);
            }
            order = &order[1..];
        }
    }
    let lead = std::mem::take(&mut l.pieces);
    if aside {
        face(&mut l, sized(d.avatar.size, s.u(30.)));
    }
    let side = std::mem::take(&mut l.pieces);
    if has_time && d.time.align == Align::Right {
        time(&mut l);
    }
    let trail = std::mem::take(&mut l.pieces);
    let row = |pieces: &[Piece]| flow(pieces, f32::MAX, s.u(SM), Align::Left, (0., 0.));
    let (lead_at, side_at, trail_at) = (row(&lead), row(&side), row(&trail));
    let after = |block: &Block, space: f32| if block.w > 0. { block.w + space } else { 0. };
    let lead_w = after(&lead_at, s.u(SM));
    let side_w = after(&side_at, s.p(10.));
    let trail_w = after(&trail_at, s.u(SM));
    let gutter = s.p(10.);
    // How wide the name and the words may be, in a box with `inner` of room.
    let centred = band.is_some() && d.name.align == Align::Center;
    let rooms = |inner: f32| {
        let least = s.size;
        let (head, words) = if columns {
            let column = (inner * d.name_width as f32 / 100.).round();
            (column - lead_w, inner - column - gutter - trail_w)
        } else if band.is_some() {
            let (left, right) = (before_title, after_title + trail_w);
            let taken = if centred { left.max(right) * 2. } else { left + right };
            (inner + pad_x * 2. - title_pad * 2. - taken, inner - side_w)
        } else if stacked {
            (inner - side_w - trail_w, inner - side_w)
        } else {
            (inner - lead_w - trail_w, inner - lead_w - trail_w)
        };
        (head.max(least), words.max(least))
    };
    let (head_room, body_room) = rooms(most);

    // The name and what comes with it.
    l.room = head_room;
    if shared && !has_logo {
        logo(&mut l);
    }
    let badges = |l: &mut Line, after: bool| {
        l.part = Part::Badges;
        let all = line["badges"].as_array().into_iter().flatten();
        for badge in all.filter(|badge| (badge["after"] == true) == after) {
            l.badge(badge, file(&badge["url"]), sized(d.badges.size, small), name_ink);
        }
    };
    let has_badges = s.badges && !d.badges.hide;
    for part in order {
        match part {
            Part::Time if has_time && d.time.align != Align::Right => time(&mut l),
            Part::Platform if has_logo => {
                logo(&mut l);
                // The logo sticks out of the channel's picture.
                if let Some(mark) = l.pieces.last_mut().filter(|_| shared) {
                    mark.w += s.u(2.);
                }
            }
            Part::Avatar if has_avatar && !aside => face(&mut l, sized(d.avatar.size, name_font.line)),
            Part::Badges if has_badges => badges(&mut l, false),
            Part::Name if !name.is_empty() && !d.name.hide => {
                let first = l.pieces.len();
                l.part = Part::Name;
                l.edge = edge(&d.name, over);
                let mut said = cased(&d.name, name);
                let set_off = has_badges
                    && line["badges"]
                        .as_array()
                        .is_some_and(|all| all.iter().any(|badge| badge["after"] == true));
                let sign = if set_off { "" } else { d.name.after.as_str() };
                if sign.starts_with([':', ',']) {
                    said.push_str(sign);
                }
                if columns {
                    // A name cut in two is harder to read than one that is cut short.
                    let word = l.text.cut(&said, name_font, l.room);
                    l.shaped(word, name_font, name_ink, false, None);
                } else {
                    l.word(&said, name_font, name_ink, false);
                }
                if !sign.is_empty() && !sign.starts_with([':', ',']) {
                    l.word(sign.trim(), name_font, name_ink, false);
                }
                // Read on its own: it never moves behind the words it introduces.
                l.pieces[first..].iter_mut().for_each(|piece| piece.way = None);
                if has_badges {
                    badges(&mut l, true);
                }
            }
            _ => {}
        }
    }
    let mut head = std::mem::take(&mut l.pieces);

    // What was said.
    l.room = body_room;
    l.middle = middle(body_strut);
    if let Some(event) = line["event"].as_str() {
        l.part = Part::Event;
        l.edge = edge(&d.event, fill);
        if let Some(icon) = line["icon"].as_str().filter(|icon| !icon.is_empty()) {
            l.icon(&format!("icons/{icon}.svg"), s.u(14.), tint);
        }
        l.words(&cased(&d.event, event), event_font, tint, false);
    }
    if let Some(cost) = line["cost"].as_u64() {
        l.part = Part::Event;
        l.edge = edge(&d.event, fill);
        match line["costIcon"].as_str().filter(|icon| !icon.is_empty()) {
            Some(url) if url.starts_with("http") => match file(&line["costIcon"]) {
                File::Here(path) => {
                    if let Some(picture) = l.pictures.file(path, fit(small)) {
                        l.push(picture.w as f32, small, What::Pictures(vec![picture]));
                    }
                }
                File::Later => l.push(small, small, What::Blank(false)),
                File::Never => {}
            },
            Some(icon) => l.icon(&format!("icons/{icon}.svg"), s.u(14.), tint),
            None => {}
        }
        l.word(
            &cost.to_string(),
            Font {
                bold: true,
                ..event_font
            },
            tint,
            false,
        );
    }
    // Without space between the lines a picture is as tall as its own, whatever it is.
    let size = |n: f32| {
        if d.emotes.size > 0 {
            (s.px(d.emotes.size) * n / 24.).round()
        } else if d.tight {
            body.line
        } else {
            s.u(n)
        }
    };
    l.part = Part::Emotes;
    let still = |l: &mut Line, url: &Value, tall: f32, ratio: f32| match file(url) {
        File::Here(path) => {
            if let Some(picture) = l.pictures.file(path, fit(tall)) {
                l.push(picture.w as f32, picture.h as f32, What::Pictures(vec![picture]));
            }
        }
        File::Later => l.push((tall * ratio).round(), tall, What::Blank(false)),
        File::Never => {}
    };
    let huge = if line["huge"] == true { 72. } else { 28. };
    still(&mut l, &line["picture"], size(huge), 1.);
    let action = line["action"] == true;
    let words = Font {
        italic: action != d.message.italic,
        ..body
    };
    let words_ink = if action && band.is_none() { name_ink } else { plain };
    l.edge = edge(&d.message, fill);
    let parts = line["parts"].as_array().filter(|parts| !parts.is_empty());
    if parts.is_none() {
        l.part = Part::Message;
        let said = cased(&d.message, line["text"].as_str().unwrap_or_default());
        l.words(&said, words, words_ink, false);
    }
    for part in parts.into_iter().flatten() {
        if let Some(said) = part["t"].as_str() {
            l.part = Part::Message;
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
                    l.words(&cased(&d.message, word), words, words_ink, false);
                    continue;
                }
                let shaped = l.text.word(&cased(&d.message, name), words);
                l.chip(shaped, words.line, readable(tones.foreground, tones.muted), s.u(XS));
                l.words(&word[name.len()..], body, plain, true);
            }
        } else if let Some(emote) = part["e"].as_str() {
            l.part = Part::Emotes;
            let mods = Mods::from_json(&part["mods"]);
            let tall = size(if part["big"] == true { 72. } else { 24. });
            let here = file(&part["u"]);
            let picture = match here {
                File::Here(path) => l.pictures.file(path, Fit { mods, ..fit(tall) }),
                _ => None,
            };
            let bits = part["bits"].as_u64();
            let cheer = part["color"]
                .as_str()
                .and_then(parse_hex)
                .map_or(tint, |color| readable(color, fill));
            match picture {
                Some(picture) => {
                    let mut stack = vec![picture];
                    let mods = mods.without_wide();
                    for over in part["over"].as_array().into_iter().flatten() {
                        if let File::Here(path) = file(&over["u"]) {
                            stack.extend(l.pictures.file(path, Fit { mods, ..fit(tall) }));
                        }
                    }
                    let (w, h) = (stack[0].w as f32, stack[0].h as f32);
                    l.push(w, h, What::Pictures(stack));
                }
                None if matches!(here, File::Later) => {
                    let ratio = part["w"].as_f64().unwrap_or(1.).clamp(0.1, 12.) as f32;
                    let wide = if mods.is_wide() { 2. } else { 1. };
                    l.push((tall * ratio).round() * wide, tall, What::Blank(false));
                }
                None if bits.is_some() => l.word(emote, bold, cheer, false),
                None => l.word(emote, body, quiet, false),
            }
            if let Some(bits) = bits {
                l.word(&bits.to_string(), bold, cheer, false);
            }
        }
    }
    l.part = Part::Emotes;
    // Its shape is known only once it is here: as wide as most until then, and as tall as it will be.
    still(&mut l, &line["gif"], size(96.), 1.25);
    let mut said = std::mem::take(&mut l.pieces);

    let joined = !stacked && !columns;
    let strut = if joined || columns { body_strut } else { name_strut };
    if joined {
        head.append(&mut said);
    }
    let lay = |inner: f32| {
        let (head_room, body_room) = rooms(inner);
        let align = if joined { d.message.align } else { d.name.align };
        (
            flow(&head, head_room, gap, align, strut),
            flow(&said, body_room, gap, d.message.align, body_strut),
        )
    };
    let (mut top, mut under) = lay(most);

    // Over it: what it is, and what it answers.
    let tag = line["tag"].as_str().map(|tag| l.text.cut(tag, reply_font, body_room));
    let reply = line["reply"].as_object().filter(|_| !d.reply.hide).map(|reply| {
        let said = |key: &str| reply.get(key).and_then(Value::as_str).unwrap_or_default();
        let icon = l.pictures.icon("icons/corner-up-left.svg", s.u(12.) as i32, reply_ink);
        let wide = icon.as_ref().map_or(0., |i| i.w as f32 + s.u(XS));
        let words = cased(&d.reply, &format!("{}: {}", said("user"), said("text")));
        (icon, l.text.cut(&words, reply_font, body_room - wide), wide)
    });
    // Under it: the cards of its links.
    let card_h = s.u(44.);
    let rim = s.u(XS);
    let caption = Font {
        size: small_text,
        line: s.u(16.),
        bold: true,
        italic: false,
        family: 0,
    };
    let card_w = s.u(280.).min(body_room);
    let cards: Vec<Card> = line["links"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|link| {
            let has = |key: &str| link[key].as_str().unwrap_or_default();
            let site = has("site");
            let tall = (card_h - rim * 2.) as i32;
            let square = matches!(site, "spotify" | "soundcloud");
            let side = if square { tall } else { tall * 16 / 9 };
            let picture = match file(&link["thumb"]) {
                File::Here(path) => l.pictures.file(
                    path,
                    Fit {
                        w: side,
                        still: true,
                        ..fit(tall as f32)
                    },
                ),
                _ => None,
            };
            let logo = if site == "soundcloud" {
                l.pictures.icon("icons/music.svg", small as i32, quiet)
            } else {
                let path = format!("brands/{site}.svg");
                l.pictures.icon(&path, small as i32, ink(tones.foreground))
            };
            let room = (card_w - side as f32 - rim * 2. - s.u(SM) * 2.).max(s.size);
            let title = if has("title").is_empty() {
                has("siteName")
            } else {
                has("title")
            };
            let mut detail = if has("title").is_empty() {
                has("url").trim_start_matches("https://").to_owned()
            } else if has("by").is_empty() {
                has("siteName").to_owned()
            } else {
                format!("{} / {}", has("siteName"), has("by"))
            };
            let seconds = link["duration"].as_u64().unwrap_or_default();
            if seconds > 0 {
                detail.push_str(&format!(" / {}:{:02}", seconds / 60, seconds % 60));
            }
            let light = Font { bold: false, ..caption };
            Card {
                picture,
                logo,
                side,
                title: l.text.cut(title, caption, room),
                detail: l.text.cut(&detail, light, room),
            }
        })
        .collect();

    // A box only as wide as what is in it.
    let mut inner = most;
    if d.row.fit && !columns {
        let heads = tag.as_ref().map_or(0., |tag| tag.w);
        let heads = heads.max(reply.as_ref().map_or(0., |(_, word, wide)| word.w + wide));
        let under_w = under.w.max(if cards.is_empty() { 0. } else { card_w }).max(heads);
        let used = if joined {
            (top.w + lead_w + trail_w).max(under_w + lead_w)
        } else if band.is_some() {
            let ends = if centred {
                before_title.max(after_title + trail_w) * 2.
            } else {
                before_title + after_title + trail_w
            };
            (top.w + ends + title_pad * 2. - pad_x * 2.).max(under_w + side_w)
        } else {
            (top.w + trail_w).max(under_w) + side_w
        };
        inner = used.ceil().min(most);
        (top, under) = lay(inner);
    }

    let head_gap = s.u(if d.tight { 0. } else { XS });
    let heads = f32::from(tag.is_some() as u8 + reply.is_some() as u8) * (reply_font.line + head_gap);
    let cards_h = cards.len() as f32 * (card_h + rim);
    // From the top of the box: its strip, what is over the words, and the words.
    let base = top.base().max(lead_at.base()).max(trail_at.base());
    let base = if columns { base.max(under.base()) } else { base };
    let first_down = base - top.base();
    let title_h = if band.is_some() {
        (first_down + top.h + s.p(4.) * 2.).max(bar(0.))
    } else {
        0.
    };
    let start = border + title_h + pad_y;
    let words_y = start + heads;
    let content = if joined {
        first_down + top.h + cards_h
    } else if columns {
        (first_down + top.h).max(base - under.base() + under.h + cards_h)
    } else if band.is_some() {
        (under.h + cards_h).max(side_at.h)
    } else {
        (first_down + top.h + under.h + cards_h).max(side_at.h)
    };
    let box_h = (words_y + content + pad_y + border).round();
    let box_w = (inner + pad_x * 2. + border * 2. + mark).round().min(width as f32);
    let spare = width as f32 - box_w;
    let x0 = match d.row.align {
        Align::Left => 0.,
        Align::Center => (spare / 2.).round(),
        Align::Right => spare,
    };
    let space = s.p(d.row.gap as f32) + s.px(s.spacing as u32);
    let mut pen = Pen {
        canvas: Canvas::new(width, (box_h + space) as i32),
        movers: Vec::new(),
        spots: Vec::new(),
        style,
        text: l.text,
    };
    let card = Area::new(x0 as i32, 0, box_w as i32, box_h as i32);
    let round = if frame == Frame::Retro {
        0.
    } else {
        s.p(d.row.round as f32)
    };
    let strip = Area::new(card.x, 0, card.w, (border + title_h) as i32);
    let below = Area::new(card.x, if band.is_some() { strip.h } else { 0 }, card.w, card.h);
    pen.canvas.fill_in(card, round, ink(fill), s.opacity, None, below);
    if s.marks {
        pen.spots.push((Part::Row, card));
    }
    if let Some(band) = band {
        pen.canvas.fill_in(card, round, ink(band), 255, None, strip);
        if frame == Frame::Desk {
            let line = Area::new(card.x, strip.h - 1, card.w, 1);
            pen.canvas.fill(line, 0., ink(tones.border), 255, None);
        }
        if s.marks {
            pen.spots.push((Part::Title, strip));
        }
    }
    if frame == Frame::Retro {
        // Its edge is of the box's own colour, around the strip as well.
        let wide = border as i32;
        for side in [
            Area::new(card.x, 0, card.w, wide),
            Area::new(card.x, 0, wide, strip.h),
            Area::new(card.x + card.w - wide, 0, wide, strip.h),
        ] {
            pen.canvas.fill(side, 0., ink(fill), 255, None);
        }
        pen.raised(card, fill, thick as i32);
    } else if border > 0. {
        let color = accent.or(colour(&d.row.border_color)).unwrap_or(tones.border);
        pen.canvas.fill(card, round, ink(color), 255, Some(border));
    }
    if mark > 0. {
        // The mark on the left, inside the box's round corners.
        let inset = round as i32 / 2;
        let area = Area::new(card.x, inset, mark as i32, card.h - inset * 2);
        pen.canvas
            .fill(area, 0., ink(accent.unwrap_or(tones.border)), 255, None);
    }

    let left = x0 + border + mark + pad_x;
    let right = left + inner;
    let looks = |part: Part| {
        let of = |words: &Words, ink_: Ink, font: Font| Look {
            back: colour(&words.back).map(ink),
            under: words.underline.then_some(ink_),
            size: font.size,
        };
        match part {
            Part::Time => of(&d.time, time_ink, time_font),
            Part::Name => of(&d.name, name_ink, name_font),
            Part::Message => of(&d.message, words_ink, body),
            Part::Event => of(&d.event, tint, event_font),
            _ => Look {
                back: None,
                under: None,
                size: body.size,
            },
        }
    };

    // The strip or the line with the name.
    let (top_x, top_y, trail_x) = if band.is_some() {
        let edge = x0 + border + title_pad;
        let far = x0 + box_w - border - title_pad;
        let start = if centred {
            before_title.max(after_title + trail_w)
        } else {
            before_title
        };
        if frame == Frame::Desk {
            for (n, dot_ink) in [[0x57, 0x5f, 0xff], [0x2e, 0xbc, 0xfe], [0x40, 0xc8, 0x28]]
                .into_iter()
                .enumerate()
            {
                let x = edge + n as f32 * (dot + dots);
                let area = Area::new(x as i32, (border + (title_h - dot) / 2.) as i32, dot as i32, dot as i32);
                pen.canvas.fill(area, dot / 2., dot_ink, 255, None);
            }
        }
        if frame == Frame::Retro {
            let wide = (button * 1.15).round() * 3.;
            let area = Area::new(
                (x0 + box_w - border - s.p(3.) - wide) as i32,
                (border + (title_h - button) / 2.) as i32,
                wide as i32,
                button as i32,
            );
            pen.buttons(area, fill);
        }
        let y = border + ((title_h - first_down - top.h) / 2.).round();
        (edge + start, y, far - after_title - trail_at.w)
    } else {
        let x = left + if stacked { side_w } else { lead_w };
        (x, words_y, right - trail_at.w)
    };
    pen.block(&lead, &lead_at, (left, top_y + base - lead_at.base()), &looks);
    pen.block(&trail, &trail_at, (trail_x, top_y + base - trail_at.base()), &looks);
    let side_y = if band.is_some() { start } else { words_y };
    pen.block(&side, &side_at, (left, side_y), &looks);
    pen.block(&head, &top, (top_x, top_y + first_down), &looks);

    let (under_x, under_y) = if columns {
        let column = (inner * d.name_width as f32 / 100.).round();
        (left + column + gutter, words_y + base - under.base())
    } else if band.is_some() {
        (left + side_w, words_y)
    } else if stacked {
        (left + side_w, words_y + first_down + top.h)
    } else {
        (left + lead_w, words_y + first_down + top.h)
    };
    pen.block(&said, &under, (under_x, under_y), &looks);

    let mut y = start;
    let heads_x = left + if stacked { side_w } else { 0. };
    let reply_edge = edge(&d.reply, fill);
    let mut caption_line = |pen: &mut Pen, icon: Option<&Picture>, word: &Word, wide: f32, letters: Ink| {
        if let Some(icon) = icon {
            pen.still(icon, heads_x, y + (reply_font.line - icon.h as f32) / 2.);
        }
        if let Some(edge) = reply_edge {
            pen.text.edge(&mut pen.canvas, word, heads_x + wide, y, edge);
        }
        pen.text.draw(&mut pen.canvas, word, heads_x + wide, y, letters);
        if s.marks {
            let area = Area::new(heads_x as i32, y as i32, (wide + word.w) as i32, reply_font.line as i32);
            pen.spots.push((Part::Reply, area));
        }
        y += reply_font.line + head_gap;
    };
    if let Some(tag) = &tag {
        let ink = accent.map_or(reply_ink, |accent| readable(accent, fill));
        caption_line(&mut pen, None, tag, 0., ink);
    }
    if let Some((icon, word, wide)) = &reply {
        caption_line(&mut pen, icon.as_deref(), word, *wide, reply_ink);
    }

    let mut y = under_y + under.h + rim;
    for card in &cards {
        let area = Area::new(under_x as i32, y as i32, card_w as i32, card_h as i32);
        pen.canvas.fill(area, s.u(6.), ink(tones.muted), 230, None);
        let tall = area.h - rim as i32 * 2;
        let place = Area::new(area.x + rim as i32, area.y + rim as i32, card.side, tall);
        let logo_at = |place: Area, logo: &Picture| {
            (
                place.x as f32 + (place.w - logo.w) as f32 / 2.,
                place.y as f32 + (place.h - logo.h) as f32 / 2.,
            )
        };
        match (&card.picture, &card.logo) {
            (Some(picture), _) => pen.still(picture, place.x as f32, place.y as f32),
            (None, logo) => {
                pen.canvas.fill(place, s.u(XS), ink(tones.table), 200, None);
                if let Some(logo) = logo {
                    let (x, y) = logo_at(place, logo);
                    pen.still(logo, x, y);
                }
            }
        }
        let x = (place.x + place.w) as f32 + s.u(SM);
        let first = y + ((card_h - caption.line * 2.) / 2.).round();
        let on = tones.muted;
        let strong = readable(tones.foreground, on);
        pen.text.draw(&mut pen.canvas, &card.title, x, first, strong);
        let detail = readable(tones.muted_foreground, on);
        pen.text
            .draw(&mut pen.canvas, &card.detail, x, first + caption.line, detail);
        y += card_h + rim;
    }
    Art {
        holes: box_w < width as f32 || round > 0. || space > 0.,
        canvas: pen.canvas,
        movers: pen.movers,
        spots: pen.spots,
        split: (s.marks && columns).then(|| {
            let column = (inner * d.name_width as f32 / 100.).round();
            ((left + column + gutter / 2.) as i32, left, inner)
        }),
    }
}

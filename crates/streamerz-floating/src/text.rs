//! Words, shaped and drawn by the engines GPUI uses. The app's font is in the program: the system's are looked at
//! once a letter comes that it hasn't.
use crate::pixels::{Canvas, Ink};
use cosmic_text::{
    Attrs, Buffer, Family, FontSystem, LayoutGlyph, Metrics, Shaping, Style, SwashCache, SwashContent, Weight,
};

/// Glyphs kept drawn, at most. A chat in one script needs a few hundred.
const GLYPHS: usize = 2048;

pub struct Text {
    fonts: FontSystem,
    cache: SwashCache,
    buffer: Buffer,
    system: bool,
    /// The window's own font: the app's when empty.
    pub family: String,
    /// The other ones a message is written in, as asked and as found.
    named: Vec<(String, String)>,
}
/// A word, shaped.
#[derive(Clone)]
pub struct Word {
    glyphs: Vec<LayoutGlyph>,
    /// Of the letters, from the top of the line.
    pub base: f32,
    pub w: f32,
    pub line: f32,
}
#[derive(Clone, Copy, PartialEq)]
pub struct Font {
    pub size: f32,
    pub line: f32,
    pub bold: bool,
    pub italic: bool,
    /// Which one: see [`Text::family`].
    pub family: u8,
}
/// What is drawn around the letters: its colour, how much of it, and how wide in pixels.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Edge {
    pub ink: Ink,
    pub much: u32,
    pub wide: i32,
}
/// Fonts of even letters, the nicest first.
const EVEN: [&str; 9] = [
    "Cascadia Mono",
    "JetBrains Mono",
    "JetBrainsMono Nerd Font",
    "Consolas",
    "Menlo",
    "DejaVu Sans Mono",
    "Liberation Mono",
    "Noto Sans Mono",
    "Courier New",
];

/// One of the many fonts Noto has for a single way of writing. The words in it find it by themselves, and picked for
/// everything it would change nothing else.
fn for_a_script(name: &str) -> bool {
    let of = [
        "Noto Sans ",
        "Noto Serif ",
        "Noto Kufi ",
        "Noto Naskh ",
        "Noto Nastaliq ",
        "Noto Rashi ",
        "Noto Fangsong ",
    ];
    let only = of.iter().find_map(|kind| name.strip_prefix(kind));
    only.is_some_and(|script| !["Mono", "Display"].contains(&script) && !script.starts_with("CJK"))
        || [
            "Noto Color Emoji",
            "Noto Emoji",
            "Noto Music",
            "Noto Znamenny Musical Notation",
        ]
        .contains(&name)
}

impl Text {
    pub fn new() -> Self {
        let mut db = cosmic_text::fontdb::Database::new();
        for bytes in [
            include_bytes!("../../../assets/fonts/StreamerzSans-Regular.ttf").as_slice(),
            include_bytes!("../../../assets/fonts/StreamerzSans-Bold.ttf").as_slice(),
        ] {
            db.load_font_source(cosmic_text::fontdb::Source::Binary(std::sync::Arc::new(bytes)));
        }
        Self {
            fonts: FontSystem::new_with_locale_and_db("en-US".into(), db),
            cache: SwashCache::new(),
            buffer: Buffer::new_empty(Metrics::new(16., 22.)),
            system: false,
            family: String::new(),
            named: Vec::new(),
        }
    }

    fn load_system(&mut self) {
        if !std::mem::replace(&mut self.system, true) {
            self.fonts.db_mut().load_system_fonts();
        }
    }
    /// The number a font goes by in [`Font`]. None said is the window's own.
    pub fn family(&mut self, name: &str) -> u8 {
        if name.is_empty() {
            return 0;
        }
        if let Some(at) = self.named.iter().position(|(asked, _)| asked == name) {
            return at as u8 + 1;
        }
        if self.named.len() >= 32 {
            self.named.clear();
        }
        self.load_system();
        let found = if name == streamerz_common::design::EVEN {
            let has = |name: &&&str| {
                let faces = &mut self.fonts.db().faces();
                faces.any(|face| face.families.iter().any(|(had, _)| had == **name))
            };
            EVEN.iter().find(has).copied().unwrap_or(EVEN[0])
        } else {
            name
        };
        self.named.push((name.to_owned(), found.to_owned()));
        self.named.len() as u8
    }
    /// Every font there is, by name.
    pub fn families(&mut self) -> Vec<String> {
        self.load_system();
        let faces = self.fonts.db().faces();
        let mut all: Vec<String> = faces
            .filter_map(|face| Some(face.families.first()?.0.clone()))
            .collect();
        // The system's own hidden ones start with a dot.
        all.retain(|name| !name.starts_with('.') && name != "Streamerz Sans");
        all.sort_by_cached_key(|name| name.to_lowercase());
        all.dedup();
        all.retain(|name| !for_a_script(name));
        all
    }

    fn needs_system(&mut self, text: &str) -> bool {
        if self.system || text.is_ascii() {
            return false;
        }
        let Some(id) = self.fonts.db().faces().next().map(|face| face.id) else {
            return true;
        };
        let Some(font) = self.fonts.get_font(id, Weight::NORMAL) else {
            return true;
        };
        let letters = font.as_swash().charmap();
        // Marks that only join or colour what is next to them ask for nothing by themselves.
        text.chars()
            .any(|c| !matches!(c as u32, 0..=0x7F | 0x200B..=0x200F | 0xFE00..=0xFE0F) && letters.map(c) == 0)
    }

    pub fn word(&mut self, text: &str, font: Font) -> Word {
        let text = &*one_line(text);
        if (!self.system && !self.family.is_empty()) || self.needs_system(text) {
            self.load_system();
        }
        let family = match font.family {
            0 => &self.family,
            n => self.named.get(n as usize - 1).map_or(&self.family, |(_, found)| found),
        };
        let mut attrs = Attrs::new().family(Family::Name(if family.is_empty() { "Streamerz Sans" } else { family }));
        if font.bold {
            attrs = attrs.weight(Weight::BOLD);
        }
        if font.italic {
            attrs = attrs.style(Style::Italic);
        }
        let mut buffer = self.buffer.borrow_with(&mut self.fonts);
        buffer.set_metrics_and_size(Metrics::new(font.size, font.line), None, None);
        buffer.set_text(text, &attrs, Shaping::Advanced, None);
        let mut word = Word {
            glyphs: Vec::new(),
            base: 0.,
            w: 0.,
            line: font.line,
        };
        if let Some(run) = buffer.layout_runs().next() {
            word.glyphs = run.glyphs.to_vec();
            word.base = run.line_y - run.line_top;
            word.w = run.line_w.ceil();
        }
        word
    }

    /// `text` in one line no wider than `room`, its end left out when it doesn't fit.
    pub fn cut(&mut self, text: &str, font: Font, room: f32) -> Word {
        let text = &*one_line(text);
        let whole = self.word(text, font);
        if whole.w <= room {
            return whole;
        }
        let end = fitting(&whole, room - font.size);
        self.word(&format!("{}…", text[..end].trim_end()), font)
    }

    /// The pieces `text` is broken into so that none is wider than `room`.
    pub fn broken(&mut self, text: &str, font: Font, room: f32) -> Vec<Word> {
        let text = &*one_line(text);
        let mut words = Vec::new();
        let mut rest = text;
        while !rest.is_empty() {
            let word = self.word(rest, font);
            if word.w <= room {
                words.push(word);
                break;
            }
            // One letter always goes, however narrow the window.
            let first = rest.chars().next().map_or(1, char::len_utf8);
            let end = fitting(&word, room).max(first);
            words.push(self.word(&rest[..end], font));
            rest = &rest[end..];
        }
        words
    }

    /// The edge around a word's letters. It goes under all of them, so before any is drawn.
    pub fn edge(&mut self, canvas: &mut Canvas, word: &Word, x: f32, y: f32, edge: Edge) {
        let far = edge.wide.max(1);
        let near = |x: i32, y: i32| (x, y) != (0, 0) && x * x + y * y <= far * far + far / 2;
        let around: Vec<(i32, i32)> = (-far..=far)
            .flat_map(|y| (-far..=far).map(move |x| (x, y)))
            .filter(|(x, y)| near(*x, *y))
            .collect();
        self.each(word, x, y, |px, py, alpha, _| {
            for (ox, oy) in &around {
                canvas.dot(px + ox, py + oy, edge.ink, alpha * edge.much / 255);
            }
        });
    }
    /// Draws a word with its line's top left at `x`, `y`.
    pub fn draw(&mut self, canvas: &mut Canvas, word: &Word, x: f32, y: f32, ink: Ink) {
        self.each(word, x, y, |px, py, alpha, own| {
            canvas.dot(px, py, own.unwrap_or(ink), alpha)
        });
    }
    /// Every pixel of a word's letters: where, how much of it, and its own colour when it has one.
    fn each(&mut self, word: &Word, x: f32, y: f32, mut dot: impl FnMut(i32, i32, u32, Option<Ink>)) {
        if self.cache.image_cache.len() > GLYPHS {
            self.cache = SwashCache::new();
        }
        for glyph in &word.glyphs {
            let spot = glyph.physical((x, y + word.base), 1.);
            let key = spot.cache_key;
            if !self.cache.image_cache.contains_key(&key) {
                let name = || {
                    let face = self.fonts.db().face(key.font_id);
                    let font = face.map_or("no font", |face| face.post_script_name.as_str());
                    format!("letter {} of {font}", key.glyph_id)
                };
                let name = name();
                let made = crate::last::step(|| name, || self.cache.get_image_uncached(&mut self.fonts, key));
                self.cache.image_cache.insert(key, made);
            }
            let Some(Some(image)) = self.cache.image_cache.get(&key) else {
                continue;
            };
            let place = image.placement;
            let (left, top) = (spot.x + place.left, spot.y - place.top);
            let color = matches!(image.content, SwashContent::Color);
            let step = if color { 4 } else { 1 };
            let row_bytes = place.width as usize * step;
            if row_bytes == 0 {
                continue;
            }
            for (dy, row) in image.data.chunks_exact(row_bytes).enumerate() {
                for (dx, bits) in row.chunks_exact(step).enumerate() {
                    let alpha = u32::from(bits[step - 1]);
                    if alpha != 0 {
                        let own = color.then(|| [bits[2], bits[1], bits[0]]);
                        dot(left + dx as i32, top + dy as i32, alpha, own);
                    }
                }
            }
        }
    }
}

/// `text` with a space for everything that ends a line or a paragraph: a word is one line, and the engine gives up on
/// a line with paragraphs read in different directions.
fn one_line(text: &str) -> std::borrow::Cow<'_, str> {
    let ends = |c: char| matches!(c, '\n' | '\r' | '\u{1c}'..='\u{1e}' | '\u{85}' | '\u{2029}');
    if text.contains(ends) {
        text.replace(ends, " ").into()
    } else {
        text.into()
    }
}

/// How many bytes of a word's text fit in `room`, never ending inside a letter made of several.
fn fitting(word: &Word, room: f32) -> usize {
    let mut letters: Vec<(usize, usize, f32)> = word.glyphs.iter().map(|g| (g.start, g.end, g.w)).collect();
    letters.sort_by_key(|letter| letter.0);
    let (mut end, mut wide) = (0, 0.);
    for (start, stop, w) in letters {
        wide += w;
        if wide > room && start >= end {
            break;
        }
        end = end.max(stop);
    }
    end
}

#[cfg(test)]
mod tests {
    use super::*;
    const FONT: Font = Font {
        size: 16.,
        line: 22.,
        bold: false,
        italic: false,
        family: 0,
    };

    #[test]
    fn a_long_word_is_broken_into_pieces_that_fit_and_keeps_every_letter() {
        let mut text = Text::new();
        let long = "w".repeat(200);
        let pieces = text.broken(&long, FONT, 100.);
        assert!(pieces.len() > 5);
        assert!(pieces.iter().all(|p| p.w <= 101.));
        assert_eq!(pieces.iter().map(|p| p.glyphs.len()).sum::<usize>(), 200);
        assert_eq!(text.broken("wide", FONT, 1.).len(), 4, "one letter at least");
        assert!(!text.system, "plain letters asked for the system's fonts");
    }

    #[test]
    fn a_cut_text_fits_its_room() {
        let mut text = Text::new();
        let font = Font { bold: true, ..FONT };
        let word = text.cut("A reply that is much too long for its line", font, 120.);
        assert!(word.w <= 120. && word.w > 80., "{}", word.w);
        assert!(
            !text.needs_system("\u{201c}Olá, señor… ação\u{201d}"),
            "the app's font has these"
        );
        assert!(text.needs_system("こんにちは"));
    }

    #[test]
    fn a_font_keeps_its_number_and_the_window_s_own_has_none() {
        let mut text = Text::new();
        assert_eq!(text.family(""), 0);
        assert!(!text.system, "the app's own font needs none of the system's");
        let (one, even) = (text.family("No Such Font"), text.family("mono"));
        assert_eq!((one, even, text.family("No Such Font")), (1, 2, 1));
        // One that isn't there is written in another.
        assert!(text.word("wide", Font { family: one, ..FONT }).w > 10.);
        let all = text.families();
        assert!(!all.iter().any(|name| name == "Streamerz Sans"));
        assert!(all
            .windows(2)
            .all(|two| two[0].to_lowercase() <= two[1].to_lowercase() && two[0] != two[1]));
    }
}

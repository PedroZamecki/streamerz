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
    pub family: String,
}
/// A word, shaped.
#[derive(Clone)]
pub struct Word {
    glyphs: Vec<LayoutGlyph>,
    /// Of the letters, from the top of the line.
    base: f32,
    pub w: f32,
}
#[derive(Clone, Copy, PartialEq)]
pub struct Font {
    pub size: f32,
    pub line: f32,
    pub bold: bool,
    pub italic: bool,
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
        }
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
        if (!self.system && !self.family.is_empty()) || self.needs_system(text) {
            self.fonts.db_mut().load_system_fonts();
            self.system = true;
        }
        let mut attrs = Attrs::new().family(Family::Name(if self.family.is_empty() {
            "Streamerz Sans"
        } else {
            &self.family
        }));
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
        let whole = self.word(text, font);
        if whole.w <= room {
            return whole;
        }
        let end = fitting(&whole, room - font.size);
        self.word(&format!("{}…", text[..end].trim_end()), font)
    }

    /// The pieces `text` is broken into so that none is wider than `room`.
    pub fn broken(&mut self, text: &str, font: Font, room: f32) -> Vec<Word> {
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

    /// Draws a word with its line's top left at `x`, `y`. `halo`: how much of a dark (or light) edge the letters get,
    /// for when little is behind them.
    pub fn draw(&mut self, canvas: &mut Canvas, word: &Word, x: f32, y: f32, ink: Ink, halo: Option<(Ink, u32)>) {
        if self.cache.image_cache.len() > GLYPHS {
            self.cache = SwashCache::new();
        }
        let rounds = if halo.is_some() { 2 } else { 1 };
        for round in 0..rounds {
            let back = halo.filter(|_| round == 0);
            for glyph in &word.glyphs {
                let spot = glyph.physical((x, y + word.base), 1.);
                let Some(image) = self.cache.get_image(&mut self.fonts, spot.cache_key) else {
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
                    let py = top + dy as i32;
                    for (dx, dot) in row.chunks_exact(step).enumerate() {
                        let alpha = u32::from(dot[step - 1]);
                        if alpha == 0 {
                            continue;
                        }
                        let px = left + dx as i32;
                        if let Some((edge, much)) = back {
                            for (ox, oy) in [(0, 1), (1, 0), (-1, 0), (0, -1)] {
                                canvas.dot(px + ox, py + oy, edge, alpha * much / 255);
                            }
                        } else if color {
                            canvas.dot(px, py, [dot[2], dot[1], dot[0]], alpha);
                        } else {
                            canvas.dot(px, py, ink, alpha);
                        }
                    }
                }
            }
        }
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
}

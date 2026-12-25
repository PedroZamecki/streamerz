use super::*;
use cosmic_text::{Attrs, Buffer, Color, Family, FontSystem, Metrics, Shaping, SwashCache};
use std::collections::VecDeque;

pub(super) struct Paint {
    fonts: FontSystem,
    cache: SwashCache,
    pixels: Vec<u8>,
    lines: VecDeque<Vec<u8>>,
}
impl Paint {
    pub fn new() -> Self {
        let fonts = FontSystem::new_with_fonts(
            [
                include_bytes!("../../../assets/fonts/StreamerzSans-Regular.ttf").as_slice(),
                include_bytes!("../../../assets/fonts/StreamerzSans-Bold.ttf").as_slice(),
            ]
            .map(|bytes| cosmic_text::fontdb::Source::Binary(std::sync::Arc::new(bytes))),
        );
        Self {
            fonts,
            cache: SwashCache::new(),
            pixels: vec![],
            lines: VecDeque::new(),
        }
    }
    pub fn add(&mut self, line: &Value) {
        let mut row = vec![0; 400 * 32 * 4];
        for pixel in row.as_chunks_mut::<4>().0 {
            pixel.copy_from_slice(&[24, 20, 20, 192])
        }
        let mut buf = Buffer::new(&mut self.fonts, Metrics::new(16., 24.));
        let mut buf = buf.borrow_with(&mut self.fonts);
        buf.set_size(Some(380.), Some(24.));
        buf.set_text(
            line["text"].as_str().unwrap_or_default(),
            &Attrs::new().family(Family::Name("Streamerz Sans")),
            Shaping::Advanced,
            None,
        );
        buf.draw(&mut self.cache, Color::rgb(250, 250, 250), |x, y, _, _, c| {
            if (0..400).contains(&(x + 8)) && (0..32).contains(&(y + 4)) {
                let i = ((y + 4) * 400 + x + 8) as usize * 4;
                row[i..i + 4].copy_from_slice(&[c.a(), c.a(), c.a(), 255]);
            }
        });
        if self.lines.len() == 15 {
            self.lines.pop_front();
        }
        self.lines.push_back(row);
    }
    pub fn draw(&mut self, p: Place) -> &[u8] {
        let stride = p.w as usize * 4;
        self.pixels.resize(stride * p.h as usize, 0);
        self.pixels.fill(0);
        for (src, dst) in self.lines.iter().rev().zip(self.pixels.rchunks_exact_mut(stride * 32)) {
            for (s, d) in src.as_chunks::<1600>().0.iter().zip(dst.chunks_exact_mut(stride)) {
                let n = s.len().min(d.len());
                d[..n].copy_from_slice(&s[..n]);
            }
        }
        &self.pixels
    }
}

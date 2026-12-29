//! Pixels as every desktop wants them for a see-through window: BGRA, the colours already multiplied by the alpha.
use streamerz_common::color::Rgb;

/// Blue, green, red.
pub type Ink = [u8; 3];

pub fn ink(rgb: Rgb) -> Ink {
    let [r, g, b] = rgb.map(|c| (c.clamp(0., 1.) * 255.).round() as u8);
    [b, g, r]
}

/// `n / 255`, rounded, of two bytes multiplied. In 16 bits the processor does many at once.
fn part(n: u16) -> u16 {
    let n = n + 127;
    (n + 1 + (n >> 8)) >> 8
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}
impl Area {
    pub fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }
    pub fn has(&self, x: i32, y: i32) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h
    }
    pub fn is_empty(&self) -> bool {
        self.w <= 0 || self.h <= 0
    }
    pub fn meet(self, other: Self) -> Self {
        let (x, y) = (self.x.max(other.x), self.y.max(other.y));
        let w = (self.x + self.w).min(other.x + other.w) - x;
        let h = (self.y + self.h).min(other.y + other.h) - y;
        Self::new(x, y, w.max(0), h.max(0))
    }
    pub fn join(self, other: Self) -> Self {
        if self.is_empty() {
            return other;
        }
        if other.is_empty() {
            return self;
        }
        let (x, y) = (self.x.min(other.x), self.y.min(other.y));
        let w = (self.x + self.w).max(other.x + other.w) - x;
        let h = (self.y + self.h).max(other.y + other.h) - y;
        Self::new(x, y, w, h)
    }
}

#[derive(Default)]
pub struct Canvas {
    pub w: i32,
    pub h: i32,
    pub px: Vec<u8>,
}
impl Canvas {
    pub fn new(w: i32, h: i32) -> Self {
        let (w, h) = (w.max(0), h.max(0));
        Self {
            w,
            h,
            px: vec![0; (w * h * 4) as usize],
        }
    }
    pub fn area(&self) -> Area {
        Area::new(0, 0, self.w, self.h)
    }
    /// The bytes of `area`'s line `y`, which must be inside.
    fn at(&self, area: Area, y: i32) -> std::ops::Range<usize> {
        let from = ((y * self.w + area.x) * 4) as usize;
        from..from + area.w as usize * 4
    }
    pub fn clear(&mut self, area: Area) {
        let area = area.meet(self.area());
        for y in area.y..area.y + area.h {
            let line = self.at(area, y);
            self.px[line].fill(0);
        }
    }
    /// One pixel of `ink` over what is there, `alpha` of it.
    pub fn dot(&mut self, x: i32, y: i32, [b, g, r]: Ink, alpha: u32) {
        if alpha == 0 || !self.area().has(x, y) {
            return;
        }
        self.span(Area::new(x, y, 1, 1), y, [b, g, r], alpha);
    }
    /// The same for the line `y` of `area`, which must be inside.
    fn span(&mut self, area: Area, y: i32, [b, g, r]: Ink, alpha: u32) {
        if alpha == 0 {
            return;
        }
        let line = self.at(area, y);
        if alpha >= 255 {
            self.px[line].as_chunks_mut::<4>().0.fill([b, g, r, 255]);
            return;
        }
        let alpha = alpha as u16;
        let fresh = [b, g, r, 255].map(|c| u16::from(c) * alpha);
        let inv = 255 - alpha;
        for under in self.px[line].as_chunks_mut::<4>().0 {
            for n in 0..4 {
                under[n] = part(fresh[n] + u16::from(under[n]) * inv) as u8;
            }
        }
    }
    /// `area` filled with `ink`, its corners `round`. With `line` only that wide an edge of it.
    pub fn fill(&mut self, area: Area, round: f32, ink: Ink, alpha: u32, line: Option<f32>) {
        self.fill_in(area, round, ink, alpha, line, area);
    }
    /// The same, and only what of it is in `part`: the top of a box in another colour.
    pub fn fill_in(&mut self, area: Area, round: f32, ink: Ink, alpha: u32, line: Option<f32>, part: Area) {
        let seen = area.meet(part).meet(self.area());
        if alpha == 0 || seen.is_empty() {
            return;
        }
        let round = round.min(area.w as f32 / 2.).min(area.h as f32 / 2.).max(0.);
        if round == 0. && line.is_none() {
            for y in seen.y..seen.y + seen.h {
                self.span(seen, y, ink, alpha);
            }
            return;
        }
        // How much of a pixel is inside a box `inset` smaller.
        let inside = |x: i32, y: i32, inset: f32| {
            let near = |at: i32, long: i32| {
                let at = (at as f32 + 0.5 - long as f32 / 2.).abs();
                at - (long as f32 / 2. - round)
            };
            let (dx, dy) = (near(x, area.w), near(y, area.h));
            let far = if dx > 0. && dy > 0. { dx.hypot(dy) } else { dx.max(dy) };
            (round - inset - far + 0.5).clamp(0., 1.)
        };
        let edge = line.unwrap_or(0.).max(round).ceil() as i32 + 1;
        for y in seen.y..seen.y + seen.h {
            let (ly, middle) = (y - area.y, y - area.y >= edge && y - area.y < area.h - edge);
            let mut x = seen.x;
            while x < seen.x + seen.w {
                let lx = x - area.x;
                let straight = lx >= edge && lx < area.w - edge;
                if straight || (middle && line.is_none()) {
                    // All the same up to the other edge.
                    let end = (area.x + area.w - if straight { edge } else { 0 }).min(seen.x + seen.w);
                    if line.is_none() {
                        self.span(Area::new(x, y, end - x, 1), y, ink, alpha);
                        x = end;
                        continue;
                    } else if middle {
                        x = end;
                        continue;
                    }
                }
                let much = inside(lx, ly, 0.) - line.map_or(0., |line| inside(lx, ly, line));
                self.dot(x, y, ink, (alpha as f32 * much) as u32);
                x += 1;
            }
        }
    }
    /// Another canvas's `from` over this one at `x`, `y`, `level` out of 255 of it.
    pub fn over(&mut self, other: &Canvas, from: Area, x: i32, y: i32, level: u32) {
        if level == 0 {
            return;
        }
        let from = from.meet(other.area());
        let to = Area::new(x, y, from.w, from.h).meet(self.area());
        if to.is_empty() {
            return;
        }
        let level = level.min(255) as u16;
        for line in 0..to.h {
            let source = Area::new(from.x + to.x - x, 0, to.w, 1);
            let source = &other.px[other.at(source, from.y + to.y - y + line)];
            let target = self.at(to, to.y + line);
            if level == 255 {
                for (over, under) in source
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .zip(self.px[target].as_chunks_mut::<4>().0)
                {
                    let inv = 255 - u16::from(over[3]);
                    for n in 0..4 {
                        under[n] = (u16::from(over[n]) + part(u16::from(under[n]) * inv)).min(255) as u8;
                    }
                }
            } else {
                for (over, under) in source
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .zip(self.px[target].as_chunks_mut::<4>().0)
                {
                    let inv = 255 - part(u16::from(over[3]) * level);
                    for n in 0..4 {
                        let fresh = part(u16::from(over[n]) * level);
                        under[n] = (fresh + part(u16::from(under[n]) * inv)).min(255) as u8;
                    }
                }
            }
        }
    }
    /// Another canvas's `from` in place of what is there: what nothing is under costs less this way.
    pub fn put(&mut self, other: &Canvas, from: Area, x: i32, y: i32, level: u32) {
        let from = from.meet(other.area());
        let to = Area::new(x, y, from.w, from.h).meet(self.area());
        if to.is_empty() {
            return;
        }
        if level == 0 {
            return self.clear(to);
        }
        let level = level.min(255) as u16;
        for line in 0..to.h {
            let source = Area::new(from.x + to.x - x, 0, to.w, 1);
            let source = other.at(source, from.y + to.y - y + line);
            let target = self.at(to, to.y + line);
            if level == 255 {
                self.px[target].copy_from_slice(&other.px[source]);
            } else {
                for (&over, under) in other.px[source].iter().zip(&mut self.px[target]) {
                    *under = part(u16::from(over) * level) as u8;
                }
            }
        }
    }
    /// Copies `area` into a picture of the same size (a window's memory) with `stride` bytes a line.
    pub fn copy(&self, area: Area, out: &mut [u8], stride: usize) {
        let area = area.meet(self.area());
        for y in area.y..area.y + area.h {
            let to = y as usize * stride + area.x as usize * 4;
            out[to..to + area.w as usize * 4].copy_from_slice(&self.px[self.at(area, y)]);
        }
    }
    /// The lines of `area`, one after another.
    #[cfg(any(target_os = "linux", test))]
    pub fn cut(&self, area: Area) -> Vec<u8> {
        let mut out = vec![0; (area.w * area.h * 4) as usize];
        for (line, y) in out.chunks_exact_mut(area.w as usize * 4).zip(area.y..) {
            line.copy_from_slice(&self.px[self.at(area, y)]);
        }
        out
    }
    /// A PNG of it, see-through where it is.
    pub fn png(&self) -> Vec<u8> {
        let mut data = self.px.clone();
        for pixel in data.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
            let a = u32::from(pixel[3]);
            if a != 0 && a != 255 {
                for c in &mut pixel[..3] {
                    *c = (u32::from(*c) * 255 / a).min(255) as u8;
                }
            }
        }
        streamerz_common::picture::write_png(self.w as u32, self.h as u32, &data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rounded_box_is_full_inside_and_empty_at_its_corners() {
        let mut c = Canvas::new(20, 12);
        c.fill(c.area(), 5., [10, 20, 30], 255, None);
        let alpha = |c: &Canvas, x: i32, y: i32| c.px[((y * c.w + x) * 4 + 3) as usize];
        assert_eq!((alpha(&c, 0, 0), alpha(&c, 19, 11)), (0, 0));
        for (x, y) in [(10, 0), (0, 6), (10, 6), (19, 6), (10, 11), (3, 3)] {
            assert_eq!(alpha(&c, x, y), 255, "{x} {y}");
        }
        let mut edge = Canvas::new(20, 12);
        edge.fill(edge.area(), 5., [10, 20, 30], 255, Some(1.));
        assert_eq!(
            (alpha(&edge, 10, 0), alpha(&edge, 0, 6), alpha(&edge, 19, 6)),
            (255, 255, 255)
        );
        assert_eq!(
            (alpha(&edge, 10, 6), alpha(&edge, 1, 6), alpha(&edge, 10, 1)),
            (0, 0, 0)
        );
    }

    #[test]
    fn pictures_are_cut_where_the_canvas_ends_and_blend_by_their_alpha() {
        let mut over = Canvas::new(4, 4);
        over.fill(over.area(), 0., [0, 0, 255], 128, None);
        let mut under = Canvas::new(4, 4);
        under.fill(under.area(), 0., [255, 0, 0], 255, None);
        under.over(&over, over.area(), 2, -2, 255);
        assert_eq!(under.px[(4 + 3) * 4..][..4], [127, 0, 128, 255]);
        assert_eq!(under.px[4 * 4..][..4], [255, 0, 0, 255]);
        under.put(&over, over.area(), -3, 3, 255);
        assert_eq!(under.px[12 * 4..][..4], [0, 0, 128, 128]);
        assert_eq!(under.cut(Area::new(0, 3, 1, 1)), [0, 0, 128, 128]);
    }

    #[test]
    fn two_bytes_multiplied_are_divided_exactly() {
        for n in 0..=255 * 255u16 {
            assert_eq!(u32::from(part(n)), (u32::from(n) + 127) / 255, "{n}");
        }
    }

    #[test]
    fn areas_join_and_meet() {
        let (a, b) = (Area::new(0, 0, 4, 4), Area::new(2, 3, 5, 5));
        assert_eq!(a.join(b), Area::new(0, 0, 7, 8));
        assert_eq!(a.meet(b), Area::new(2, 3, 2, 1));
        assert!(a.meet(Area::new(9, 9, 1, 1)).is_empty());
        assert_eq!(Area::new(0, 0, 0, 0).join(b), b);
    }
}

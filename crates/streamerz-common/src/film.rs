//! The film the Streamerz module plays in OBS: pictures kept the way graphics cards read them, each as what
//! changed since the one before. Playing one costs OBS next to nothing, where a video has to be decoded and its
//! pictures brought back from the card. `docs/PROTOCOL.md` in `streamerz-obs` describes the file.
//!
//! Colours are kept as brightness and two differences ("YCoCg"), in DXT5 blocks: 4 by 4 pixels in 16 bytes.
//! Brightness has a block's finer half, so soft dark gradients stay smooth.

use std::io::{Seek, SeekFrom, Write};

/// The ending of such a file.
pub const ENDING: &str = "szfilm";

/// One picture in blocks: 16 bytes each for the colours, and 8 each for how much it covers.
#[derive(Clone, Default, PartialEq)]
pub struct Blocks {
    colours: Vec<[u8; 16]>,
    covers: Vec<[u8; 8]>,
}

/// Sixteen numbers as the two ends and, for each, its place among the eight steps between them.
fn steps(of: &[u8; 16]) -> [u8; 8] {
    let (low, high) = of.iter().fold((255u8, 0u8), |(l, h), v| (l.min(*v), h.max(*v)));
    let mut out = [high, low, 0, 0, 0, 0, 0, 0];
    let range = u32::from(high - low);
    if range == 0 {
        return out;
    }
    let mut bits = 0u64;
    for (i, v) in of.iter().enumerate() {
        let step = (u32::from(high - v) * 14 + range) / (range * 2);
        // The high end is 0, the low end 1, and what is between them 2 to 7.
        let code = match step {
            0 => 0,
            7 => 1,
            n => u64::from(n) + 1,
        };
        bits |= code << (i * 3);
    }
    out[2..].copy_from_slice(&bits.to_le_bytes()[..6]);
    out
}

/// No difference in colour: numbers the 5 and 6 bits of an end can hold exactly.
const NONE: [f32; 2] = [255. * 16. / 31., 255. * 32. / 63.];

/// The colour differences of sixteen pixels (times two), stretched as far as they fit.
fn differences(of: &[[i32; 2]; 16]) -> [u8; 8] {
    let (mut low, mut high, mut sum) = ([i32::MAX; 2], [i32::MIN; 2], [0; 2]);
    for d in of {
        for i in 0..2 {
            low[i] = low[i].min(d[i]);
            high[i] = high[i].max(d[i]);
            sum[i] += d[i];
        }
    }
    let most = low.iter().chain(&high).map(|v| v.abs()).max().unwrap_or(0).max(1);
    let stretch = (244 / most).clamp(1, 8);
    // Along which of the box's two diagonals they lie.
    let along: i32 = of
        .iter()
        .map(|d| (d[0] * 16 - sum[0]) / 16 * ((d[1] * 16 - sum[1]) / 16))
        .sum();
    if along < 0 {
        std::mem::swap(&mut low[1], &mut high[1]);
    }
    let max = [31., 63.];
    let end = |d: [i32; 2]| {
        [0, 1].map(|i| {
            let value = NONE[i] + (d[i] * stretch) as f32 / 2.;
            (value * max[i] / 255.).round().clamp(0., max[i])
        })
    };
    let (a, b) = (end(high), end(low));
    let packed = |e: [f32; 2]| (e[0] as u16) << 11 | (e[1] as u16) << 5 | (stretch - 1) as u16;
    let mut out = [0; 8];
    out[..2].copy_from_slice(&packed(a).to_le_bytes());
    out[2..4].copy_from_slice(&packed(b).to_le_bytes());
    if a == b {
        return out;
    }
    let shown = |e: [f32; 2]| [0, 1].map(|i| (e[i] * 255. / max[i] - NONE[i]) * 2. / stretch as f32);
    let (a, b) = (shown(a), shown(b));
    let mix = |t: f32| [0, 1].map(|i| a[i] + (b[i] - a[i]) * t);
    let four = [a, b, mix(1. / 3.), mix(2. / 3.)];
    let mut bits = 0u32;
    for (i, d) in of.iter().enumerate() {
        let (mut best, mut least) = (0, f32::MAX);
        for (code, c) in four.iter().enumerate() {
            let (o, g) = (c[0] - d[0] as f32, c[1] - d[1] as f32);
            let far = o * o + g * g;
            if far < least {
                (best, least) = (code as u32, far);
            }
        }
        bits |= best << (i * 2);
    }
    out[4..].copy_from_slice(&bits.to_le_bytes());
    out
}

/// Colours as faint as their alpha says, the way OBS lays pictures over one another.
pub fn premultiply(rgba: &mut [u8]) {
    for p in rgba.as_chunks_mut::<4>().0 {
        let a = u32::from(p[3]);
        for c in &mut p[..3] {
            *c = ((u32::from(*c) * a + 127) / 255) as u8;
        }
    }
}

/// A picture (premultiplied RGBA) in blocks. Without `through` nothing shows through it, whatever its alpha says.
pub fn blocks(width: u32, height: u32, rgba: &[u8], through: bool) -> Blocks {
    let (w, h) = (width as usize, height as usize);
    let pixels = &rgba.as_chunks::<4>().0[..w * h];
    let (across, down) = (w.div_ceil(4), h.div_ceil(4));
    let mut out = Blocks::default();
    out.colours.reserve_exact(across * down);
    if through {
        out.covers.reserve_exact(across * down);
    }
    for at in 0..across * down {
        let (left, top) = (at % across * 4, at / across * 4);
        let (mut bright, mut colour, mut cover) = ([0u8; 16], [[0i32; 2]; 16], [0u8; 16]);
        for i in 0..16 {
            // Past the edge the last row and column go on.
            let [r, g, b, a] = pixels[(top + i / 4).min(h - 1) * w + (left + i % 4).min(w - 1)];
            let (r, g, b) = (i32::from(r), i32::from(g), i32::from(b));
            bright[i] = ((r + 2 * g + b + 2) / 4) as u8;
            colour[i] = [r - b, (2 * g - r - b) / 2];
            cover[i] = a;
        }
        let mut block = [0; 16];
        block[..8].copy_from_slice(&steps(&bright));
        block[8..].copy_from_slice(&differences(&colour));
        out.colours.push(block);
        if through {
            out.covers.push(steps(&cover));
        }
    }
    out
}

/// Writes a film as its pictures come, holding only the first and the last one.
pub struct Writer<W: Write + Seek> {
    to: W,
    start: u64,
    first: Blocks,
    last: Blocks,
    frames: u32,
}

fn runs<const N: usize>(to: &mut impl Write, before: &[[u8; N]], now: &[[u8; N]]) -> std::io::Result<()> {
    let mut all: Vec<(usize, usize)> = Vec::new();
    for (at, block) in now.iter().enumerate() {
        if before.get(at) == Some(block) {
            continue;
        }
        match all.last_mut() {
            Some((from, count)) if *from + *count == at => *count += 1,
            _ => all.push((at, 1)),
        }
    }
    let number = |n: usize| (n as u32).to_le_bytes();
    to.write_all(&number(all.len()))?;
    let mut end = 0;
    for (from, count) in all {
        to.write_all(&number(from - end))?;
        to.write_all(&number(count))?;
        to.write_all(now[from..from + count].as_flattened())?;
        end = from + count;
    }
    Ok(())
}

impl<W: Write + Seek> Writer<W> {
    pub fn new(mut to: W, width: u32, height: u32, fps: u32, through: bool) -> std::io::Result<Self> {
        let start = to.stream_position()?;
        to.write_all(b"SZFILM1\0")?;
        // The number of pictures is written at the end.
        for n in [width, height, fps, 0, 1 + u32::from(through), 0] {
            to.write_all(&n.to_le_bytes())?;
        }
        Ok(Self {
            to,
            start,
            first: Blocks::default(),
            last: Blocks::default(),
            frames: 0,
        })
    }

    fn change(&mut self, to: &Blocks) -> std::io::Result<()> {
        runs(&mut self.to, &self.last.colours, &to.colours)?;
        if !to.covers.is_empty() {
            runs(&mut self.to, &self.last.covers, &to.covers)?;
        }
        Ok(())
    }

    pub fn add(&mut self, picture: Blocks) -> std::io::Result<()> {
        self.change(&picture)?;
        if self.frames == 0 {
            self.first = picture.clone();
        }
        self.last = picture;
        self.frames += 1;
        Ok(())
    }

    /// Closes the circle: the last picture turns into the first. Gives back what was written to.
    pub fn finish(mut self) -> std::io::Result<W> {
        let first = std::mem::take(&mut self.first);
        self.change(&first)?;
        self.to.seek(SeekFrom::Start(self.start + 20))?;
        self.to.write_all(&self.frames.to_le_bytes())?;
        self.to.seek(SeekFrom::End(0))?;
        self.to.flush()?;
        Ok(self.to)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a graphics card and the module's shader make of a block: RGB, as faint as it is.
    fn shown(block: &[u8; 16]) -> [[f32; 3]; 16] {
        let (y, c) = (unstep(block[..8].try_into().unwrap()), &block[8..]);
        let end = |at: usize| {
            let v = u16::from_le_bytes([c[at], c[at + 1]]);
            [
                f32::from(v >> 11) / 31.,
                f32::from(v >> 5 & 63) / 63.,
                f32::from(v & 31) / 31.,
            ]
        };
        let (a, b) = (end(0), end(2));
        let codes = u32::from_le_bytes(c[4..].try_into().unwrap());
        std::array::from_fn(|i| {
            let t = [0., 1., 1. / 3., 2. / 3.][(codes >> (i * 2) & 3) as usize];
            let [o, g, s] = [0, 1, 2].map(|n| a[n] + (b[n] - a[n]) * t);
            let stretch = s * 31. + 1.;
            let (o, g) = ((o - 16. / 31.) / stretch * 255., (g - 32. / 63.) / stretch * 255.);
            [y[i] + o - g, y[i] + g, y[i] - o - g].map(|v| v.clamp(0., 255.))
        })
    }

    fn unstep(block: &[u8; 8]) -> [f32; 16] {
        let (high, low) = (f32::from(block[0]), f32::from(block[1]));
        let mut bits = [0; 8];
        bits[..6].copy_from_slice(&block[2..]);
        let bits = u64::from_le_bytes(bits);
        std::array::from_fn(|i| match bits >> (i * 3) & 7 {
            0 => high,
            1 => low,
            n => high + (low - high) * (n - 1) as f32 / 7.,
        })
    }

    /// The largest and the mean difference to the picture.
    fn off(width: u32, height: u32, rgba: &[u8]) -> (f32, f32) {
        let all = blocks(width, height, rgba, false);
        let across = width.div_ceil(4);
        let (mut most, mut sum) = (0f32, 0.);
        for (at, p) in rgba.as_chunks::<4>().0.iter().enumerate() {
            let (x, y) = (at as u32 % width, at as u32 / width);
            let is = shown(&all.colours[(y / 4 * across + x / 4) as usize])[(y % 4 * 4 + x % 4) as usize];
            for i in 0..3 {
                let far = (is[i] - f32::from(p[i])).abs();
                most = most.max(far);
                sum += far;
            }
        }
        (most, sum / (width * height * 3) as f32)
    }

    fn picture(width: u32, height: u32, of: impl Fn(u32, u32) -> [u8; 4]) -> Vec<u8> {
        (0..width * height).flat_map(|n| of(n % width, n / width)).collect()
    }

    #[test]
    fn dark_gradients_stay_smooth_and_greys_stay_grey() {
        let dark = picture(256, 64, |x, y| {
            [(x / 24) as u8, (x / 12 + y / 8) as u8, (x / 6 + 10) as u8, 255]
        });
        let (most, mean) = off(256, 64, &dark);
        assert!(most <= 4. && mean < 0.8, "{most} {mean}");
        for grey in [0, 1, 17, 128, 254, 255] {
            let (most, _) = off(8, 8, &picture(8, 8, |_, _| [grey, grey, grey, 255]));
            assert!(most < 0.01, "{grey}: {most}");
        }
        // The brightest colours, and an edge between two of them.
        let bright = [[255, 0, 0, 255], [0, 255, 0, 255], [0, 0, 255, 255], [255, 120, 0, 255]];
        let (most, _) = off(16, 4, &picture(16, 4, |x, _| bright[x as usize / 4]));
        assert!(most <= 7., "{most}");
        let (most, _) = off(4, 4, &picture(4, 4, |x, _| bright[x as usize / 2 * 2]));
        assert!(most <= 12., "{most}");
    }

    #[test]
    fn a_film_holds_only_what_changes_and_comes_round() {
        let still = picture(10, 6, |x, y| [x as u8 * 20, y as u8 * 30, 90, 255]);
        let mut moved = still.clone();
        moved[..4].copy_from_slice(&[255, 255, 255, 128]);
        for (through, more) in [(false, 0), (true, 1)] {
            let of = |p: &[u8]| blocks(10, 6, p, through);
            let mut film = Writer::new(std::io::Cursor::new(Vec::new()), 10, 6, 20, through).unwrap();
            for p in [&still, &moved, &moved] {
                film.add(of(p)).unwrap();
            }
            let bytes = film.finish().unwrap().into_inner();
            let number = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
            assert_eq!(&bytes[..8], b"SZFILM1\0");
            assert_eq!([8, 12, 16, 20, 24].map(number), [10, 6, 20, 3, 1 + more]);
            // Six blocks whole, one that changes, nothing, and that one back.
            let run = |blocks: usize, size: usize| 4 + 8 + blocks * size;
            let colours = run(6, 16) + run(1, 16) + 4 + run(1, 16);
            let covers = run(6, 8) + run(1, 8) + 4 + run(1, 8);
            assert_eq!(bytes.len(), 32 + colours + more as usize * covers);
        }
    }

    #[test]
    fn what_shows_through_is_as_faint_as_it_is() {
        let mut half = [200, 100, 0, 128].repeat(16);
        premultiply(&mut half);
        let all = blocks(4, 4, &half, true);
        let [r, g, b] = shown(&all.colours[0])[5];
        assert!((r - 100.).abs() < 2. && (g - 50.).abs() < 2. && b < 2., "{r} {g} {b}");
        assert_eq!(unstep(&all.covers[0]), [128.; 16]);
    }
}

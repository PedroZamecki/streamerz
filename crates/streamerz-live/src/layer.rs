//! The small see-through images that move by themselves, all on one surface over the window (`external.rs`).
//!
//! A surface for each costs the compositor its work once for each, which with a chat full of emotes is more than
//! the window spares. On one, a step of all of them is one change, and only the places that moved are drawn.
//! Everything here is in pixels of the screen.
use gpui::ImageId;
use std::collections::HashMap;

/// Left, top, right and bottom.
pub type Rect = [i32; 4];

pub fn meet(a: Rect, b: Rect) -> Option<Rect> {
    let both = [a[0].max(b[0]), a[1].max(b[1]), a[2].min(b[2]), a[3].min(b[3])];
    (both[0] < both[2] && both[1] < both[3]).then_some(both)
}

fn area(of: Rect) -> i64 {
    i64::from(of[2] - of[0]) * i64::from(of[3] - of[1])
}

/// One place of an image.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub image: ImageId,
    /// Where all of it would be.
    pub all: Rect,
    /// What may be seen of it.
    pub seen: Rect,
}

/// What an image is now, BGRA.
pub struct Newest<'a> {
    pub width: u32,
    pub height: u32,
    pub bytes: &'a [u8],
    pub version: u64,
}

/// Where the surface is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Room {
    pub at: Rect,
    /// The same in units of the window: left, top, width and height.
    pub units: [i32; 4],
}

/// Room for all of `spots` in a window as large as `window`. It has some to spare, and `had` is kept while it
/// does, as a new one needs new memory. Its edges are where a unit of the window is a whole number of pixels, or
/// the compositor would blur it.
pub fn room(spots: &[Spot], had: Option<Room>, scale: f32, window: (i32, i32)) -> Option<Room> {
    let need = spots
        .iter()
        .map(|spot| spot.seen)
        .reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])])?;
    // Wayland's scales are in steps of 1/120.
    let whole = (f64::from(scale) * 120.).round().max(1.) as i32;
    let (mut unit, mut rest) = (120, whole);
    while rest != 0 {
        (unit, rest) = (rest, unit % rest);
    }
    let (units, pixels) = (120 / unit, whole / unit);
    const SPARE: i32 = 64;
    let cell = (SPARE + units - 1) / units * pixels;
    let axis = |from: i32, to: i32, edge: i32| {
        let start = from.div_euclid(cell) * cell;
        let end = to.div_euclid(cell) * cell + cell;
        // Not past the window's edge, but for what it takes to end on a whole unit.
        let least = (to + pixels - 1).div_euclid(pixels) * pixels;
        (start, end.min(edge.div_euclid(pixels) * pixels).max(least))
    };
    let (left, right) = axis(need[0], need[2], window.0);
    let (top, bottom) = axis(need[1], need[3], window.1);
    let at = [left, top, right, bottom];
    let unit = |at: i32| at / pixels * units;
    let new = Room {
        at,
        units: [unit(left), unit(top), unit(right - left), unit(bottom - top)],
    };
    let fits = |had: &Room| {
        let same = had.units[2] * pixels == (had.at[2] - had.at[0]) * units && had.at.iter().all(|at| at % pixels == 0);
        same && meet(had.at, need) == Some(need) && area(had.at) <= 2 * area(at)
    };
    Some(had.filter(fits).unwrap_or(new))
}

/// For each pixel of a side: the first one it is made of, and how much of each.
fn weights(from: usize, to: usize) -> Vec<(usize, Vec<f32>)> {
    let ratio = from as f32 / to as f32;
    let reach = ratio.max(1.);
    let one = |at: usize| {
        let middle = (at as f32 + 0.5) * ratio - 0.5;
        let first = (middle - reach).ceil().max(0.) as usize;
        let last = ((middle + reach).floor() as usize).min(from - 1).max(first);
        let all: Vec<f32> = (first..=last)
            .map(|at| (1. - (at as f32 - middle).abs() / reach).max(1e-6))
            .collect();
        let sum: f32 = all.iter().sum();
        (first, all.iter().map(|part| part / sum).collect())
    };
    (0..to).map(one).collect()
}

/// An image as large as it is shown, its colours as strong as they cover.
fn fit(of: &Newest, width: usize, height: usize) -> Vec<u8> {
    /// What `parts` of the pixels come to.
    fn sum<'a>(parts: &[f32], pixels: impl Iterator<Item = &'a [f32; 4]>) -> [f32; 4] {
        let mut sum = [0f32; 4];
        for (part, pixel) in parts.iter().zip(pixels) {
            for (to, from) in sum.iter_mut().zip(pixel) {
                *to += from * part;
            }
        }
        sum
    }
    let (wide, high) = (of.width as usize, of.height as usize);
    let across = weights(wide, width);
    let mut rows = Vec::with_capacity(high * width);
    let mut strong = Vec::with_capacity(wide);
    for row in of.bytes.chunks_exact(wide * 4).take(high) {
        strong.clear();
        strong.extend(row.as_chunks::<4>().0.iter().map(|pixel| {
            let [blue, green, red, alpha] = pixel.map(f32::from);
            let cover = alpha / 255.;
            [blue * cover, green * cover, red * cover, alpha]
        }));
        rows.extend(across.iter().map(|(first, parts)| sum(parts, strong[*first..].iter())));
    }
    let mut out = Vec::with_capacity(width * height * 4);
    for (first, parts) in weights(high, height) {
        for x in 0..width {
            let column = rows[first * width + x..].iter().step_by(width);
            out.extend(sum(&parts, column).map(|value| (value + 0.5) as u8));
        }
    }
    out
}

/// Images as large as they are shown.
#[derive(Default)]
pub struct Blocks(HashMap<(ImageId, i32, i32), (u64, Vec<u8>)>);

impl Blocks {
    /// Has `spot` ready to be painted. False when its image is gone.
    pub fn ready(&mut self, spot: &Spot, newest: Option<Newest>) -> bool {
        let Some(newest) = newest else { return false };
        let (width, height) = (spot.all[2] - spot.all[0], spot.all[3] - spot.all[1]);
        let known = self.0.entry((spot.image, width, height)).or_insert((u64::MAX, vec![]));
        if known.0 != newest.version {
            *known = (newest.version, fit(&newest, width as usize, height as usize));
        }
        true
    }

    /// Forgets those that `spots` has no more.
    pub fn keep(&mut self, spots: &[Spot]) {
        self.0.retain(|(image, width, height), _| {
            spots.iter().any(|spot| {
                (spot.image, spot.all[2] - spot.all[0], spot.all[3] - spot.all[1]) == (*image, *width, *height)
            })
        });
    }

    /// Paints `part` again, with all that `spots` has there, the first lowest. `out` is all of `room`.
    pub fn paint(&self, out: &mut [u8], room: Rect, part: Rect, spots: &[Spot]) {
        let Some(part) = meet(room, part) else { return };
        let line = |x: i32, y: i32| ((y - room[1]) * (room[2] - room[0]) + x - room[0]) as usize * 4;
        let long = (part[2] - part[0]) as usize * 4;
        for y in part[1]..part[3] {
            out[line(part[0], y)..][..long].fill(0);
        }
        let mut empty = true;
        for spot in spots {
            let Some(part) = meet(part, spot.seen).and_then(|part| meet(part, spot.all)) else {
                continue;
            };
            let width = spot.all[2] - spot.all[0];
            let Some((_, block)) = self.0.get(&(spot.image, width, spot.all[3] - spot.all[1])) else {
                continue;
            };
            for y in part[1]..part[3] {
                let from = ((y - spot.all[1]) * width + part[0] - spot.all[0]) as usize * 4;
                let long = (part[2] - part[0]) as usize * 4;
                let (Some(from), Some(to)) = (block.get(from..from + long), out.get_mut(line(part[0], y)..)) else {
                    continue;
                };
                if empty {
                    to[..long].copy_from_slice(from);
                    continue;
                }
                for (over, under) in from.as_chunks::<4>().0.iter().zip(to.as_chunks_mut::<4>().0) {
                    let rest = 255 - u32::from(over[3]);
                    for n in 0..4 {
                        under[n] = (u32::from(over[n]) + (u32::from(under[n]) * rest + 127) / 255).min(255) as u8;
                    }
                }
            }
            empty = false;
        }
    }
}

/// Adds a part that changed, unless one there has it already.
pub fn note(parts: &mut Vec<Rect>, part: Rect) {
    if !parts.iter().any(|had| meet(*had, part) == Some(part)) {
        parts.push(part);
    }
}

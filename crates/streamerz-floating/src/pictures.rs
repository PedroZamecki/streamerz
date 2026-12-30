//! Icons, badges and emotes at the size they are drawn, with every frame of the ones that move.
use crate::pixels::{Canvas, Ink};
use image::AnimationDecoder;
use std::{borrow::Cow, collections::HashMap, io::Cursor, rc::Rc, time::Duration};
use streamerz_common::line::{modify, Mods};

/// Where the program's own icons and badges come from, by path (`icons/lock.svg`).
pub type Assets = fn(&str) -> Option<Cow<'static, [u8]>>;

/// Drawn pictures kept, at most, when no line on screen holds them.
const BUDGET: usize = 4 << 20;
/// A moving picture takes no more than this: past it only every other frame is kept, and so on.
const LARGEST: usize = 2 << 20;
/// A picture larger than this on a side isn't an emote: it is left out.
const MOST_SIDE: u32 = 4096;
const MOST_BYTES: u64 = 64 << 20;
/// GIFs ask for 0 or 10 ms meaning "as fast as you like". Browsers and the app's chat play those at 100 ms.
const FASTEST: Duration = Duration::from_millis(20);
const DEFAULT_DELAY: Duration = Duration::from_millis(100);

pub struct Picture {
    pub w: i32,
    pub h: i32,
    pub frames: Vec<(Canvas, Duration)>,
    whole: Duration,
}
impl Picture {
    /// The frame to show `clock` after the start, and how long until the next one.
    pub fn at(&self, clock: Duration) -> (usize, Duration) {
        if self.frames.len() < 2 {
            return (0, Duration::MAX);
        }
        let mut at = Duration::from_nanos((clock.as_nanos() % self.whole.as_nanos().max(1)) as u64);
        for (index, (_, delay)) in self.frames.iter().enumerate() {
            if at < *delay {
                return (index, *delay - at);
            }
            at -= *delay;
        }
        (0, self.frames[0].1)
    }
    fn bytes(&self) -> usize {
        self.frames.len() * (self.w * self.h * 4) as usize
    }
}

/// How a file is drawn: `h` tall, as wide as its shape asks (or in a square), changed by `mods`.
#[derive(Clone, Copy, Default, PartialEq, Eq, Hash, Debug)]
pub struct Fit {
    pub h: i32,
    /// Exactly this wide, what doesn't fit left out. 0: as its shape asks.
    pub w: i32,
    pub square: bool,
    pub round: bool,
    pub mods: Mods,
    pub still: bool,
}

pub struct Pictures {
    assets: Assets,
    files: HashMap<(String, Fit), Option<Rc<Picture>>>,
    icons: HashMap<(String, i32, Ink), Option<Rc<Picture>>>,
    bytes: usize,
}
impl Pictures {
    pub fn new(assets: Assets) -> Self {
        Self {
            assets,
            files: HashMap::new(),
            icons: HashMap::new(),
            bytes: 0,
        }
    }
    /// One of the program's own, `ink` in place of the text's colour.
    pub fn icon(&mut self, path: &str, size: i32, ink: Ink) -> Option<Rc<Picture>> {
        let key = (path.to_owned(), size, ink);
        if let Some(had) = self.icons.get(&key) {
            return had.clone();
        }
        if self.icons.len() > 256 {
            self.icons.clear();
        }
        let made = (self.assets)(path).and_then(|data| svg(&data, size, ink)).map(Rc::new);
        self.icons.insert(key, made.clone());
        made
    }
    /// A file the core downloaded. One that can't be read isn't tried again.
    pub fn file(&mut self, path: &str, fit: Fit) -> Option<Rc<Picture>> {
        let key = (path.to_owned(), fit);
        if let Some(had) = self.files.get(&key) {
            return had.clone();
        }
        let name = || {
            let name = std::path::Path::new(path).file_name().unwrap_or_default();
            format!("picture {}", name.to_string_lossy())
        };
        let made = crate::last::step(name, || decode(&std::fs::read(path).ok()?, fit)).map(Rc::new);
        self.bytes += made.as_ref().map_or(0, |p| p.bytes());
        if self.bytes > BUDGET || self.files.len() > 1024 {
            self.files
                .retain(|_, had| had.as_ref().is_some_and(|p| Rc::strong_count(p) > 1));
            let held = self.files.values().flatten().map(|p| p.bytes());
            self.bytes = held.sum::<usize>() + made.as_ref().map_or(0, |p| p.bytes());
        }
        self.files.insert(key, made.clone());
        made
    }
}

fn svg(data: &[u8], size: i32, [b, g, r]: Ink) -> Option<Picture> {
    let text = String::from_utf8_lossy(data);
    let ink = format!("#{r:02x}{g:02x}{b:02x}");
    // The kit's icons are drawn in black and painted in the text's colour.
    let text = text
        .replace("currentColor", &ink)
        .replace("stroke=\"black\"", &format!("stroke=\"{ink}\""));
    let tree = resvg::usvg::Tree::from_str(&text, &Default::default()).ok()?;
    let mut map = resvg::tiny_skia::Pixmap::new(size as u32, size as u32)?;
    let (w, h) = (tree.size().width(), tree.size().height());
    let scale = size as f32 / w.max(h);
    let to =
        resvg::tiny_skia::Transform::from_translate((size as f32 - w * scale) / 2., (size as f32 - h * scale) / 2.);
    resvg::render(&tree, to.pre_scale(scale, scale), &mut map.as_mut());
    let mut canvas = Canvas::new(size, size);
    for (to, from) in canvas.px.as_chunks_mut::<4>().0.iter_mut().zip(map.pixels()) {
        *to = [from.blue(), from.green(), from.red(), from.alpha()];
    }
    Some(Picture {
        w: size,
        h: size,
        frames: vec![(canvas, Duration::MAX)],
        whole: Duration::MAX,
    })
}

/// A decoded frame, `w` by `h`, as a canvas.
fn draw(frame: image::RgbaImage, w: u32, h: u32, fit: Fit) -> Canvas {
    let sized = if frame.dimensions() == (w, h) {
        frame
    } else {
        image::imageops::resize(&frame, w, h, image::imageops::FilterType::Triangle)
    };
    let mut raw = sized.into_raw();
    let swapped = fit.mods.pixel_bits() != 0;
    if swapped {
        for pixel in raw.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
        }
        raw = modify(&raw, w as usize, h as usize, fit.mods.pixel_bits());
    }
    let grey = fit.mods.is_grey();
    let (half_w, half_h, radius) = (w as f32 / 2., h as f32 / 2., w.min(h) as f32 / 2.);
    for (at, pixel) in raw.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        if !swapped {
            pixel.swap(0, 2);
        }
        if grey {
            let g = (u32::from(pixel[0]) * 18 + u32::from(pixel[1]) * 183 + u32::from(pixel[2]) * 54) / 255;
            pixel[..3].fill(g as u8);
        }
        let alpha = if fit.round {
            let (x, y) = ((at as u32 % w) as f32 + 0.5, (at as u32 / w) as f32 + 0.5);
            let far = (x - half_w).hypot(y - half_h);
            let a = (f32::from(pixel[3]) * (radius - far + 0.5).clamp(0., 1.)) as u8;
            pixel[3] = a;
            u32::from(a)
        } else {
            u32::from(pixel[3])
        };
        if alpha == 0 {
            pixel[..3].fill(0);
        } else if alpha < 255 {
            for color in &mut pixel[..3] {
                *color = ((u32::from(*color) * alpha + 127) / 255) as u8;
            }
        }
    }
    Canvas {
        w: w as i32,
        h: h as i32,
        px: raw,
    }
}

fn decode(data: &[u8], fit: Fit) -> Option<Picture> {
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MOST_SIDE);
    limits.max_image_height = Some(MOST_SIDE);
    limits.max_alloc = Some(MOST_BYTES);
    let mut reader = image::ImageReader::new(Cursor::new(data)).with_guessed_format().ok()?;
    let format = reader.format()?;
    let (w, h) = reader.into_dimensions().ok()?;
    if w == 0 || h == 0 || w > MOST_SIDE || h > MOST_SIDE {
        return None;
    }
    let tall = fit.h.max(1) as u32;
    let wide = if fit.square {
        tall
    } else if fit.w > 0 {
        fit.w as u32
    } else {
        // A strip as wide as twelve lines is a banner, not an emote.
        ((tall * w + h / 2) / h).clamp(1, tall * 12) * if fit.mods.is_wide() { 2 } else { 1 }
    };
    // In a square the picture keeps its shape.
    let (dw, dh) = if fit.square && w != h {
        let scale = tall as f32 / w.max(h) as f32;
        let side = |n: u32| ((n as f32 * scale).round() as u32).max(1);
        (side(w), side(h))
    } else if fit.w > 0 {
        let scale = (wide as f32 / w as f32).max(tall as f32 / h as f32);
        let side = |n: u32, least: u32| ((n as f32 * scale).round() as u32).clamp(least, MOST_SIDE);
        (side(w, wide), side(h, tall))
    } else {
        (wide, tall)
    };
    let place = |canvas: Canvas| {
        if (dw, dh) == (wide, tall) {
            return canvas;
        }
        let mut square = Canvas::new(wide as i32, tall as i32);
        square.put(
            &canvas,
            canvas.area(),
            (wide as i32 - dw as i32) / 2,
            (tall as i32 - dh as i32) / 2,
            255,
        );
        square
    };
    let mut frames: Vec<(Canvas, Duration)> = Vec::new();
    if !fit.still {
        let moving = match format {
            image::ImageFormat::Gif => {
                let mut gif = image::codecs::gif::GifDecoder::new(Cursor::new(data)).ok()?;
                image::ImageDecoder::set_limits(&mut gif, limits.clone()).ok()?;
                Some(gif.into_frames())
            }
            image::ImageFormat::WebP => image::codecs::webp::WebPDecoder::new(Cursor::new(data))
                .ok()
                .filter(|webp| webp.has_animation())
                .map(|webp| webp.into_frames()),
            _ => None,
        };
        // Every how many frames one is kept, once they take too much.
        let mut every = 1;
        for (index, frame) in moving.into_iter().flatten().enumerate().take(2000) {
            let Ok(frame) = frame else { break };
            let mut delay = Duration::from(frame.delay());
            if delay < FASTEST {
                delay = DEFAULT_DELAY;
            }
            if index % every != 0 {
                if let Some(last) = frames.last_mut() {
                    last.1 += delay;
                }
                continue;
            }
            frames.push((place(draw(frame.into_buffer(), dw, dh, fit)), delay));
            if frames.len() > 2 && frames.len() * (wide * tall * 4) as usize > LARGEST {
                let mut kept: Vec<(Canvas, Duration)> = Vec::with_capacity(frames.len() / 2 + 1);
                for (at, frame) in frames.drain(..).enumerate() {
                    match kept.last_mut() {
                        Some(last) if at % 2 == 1 => last.1 += frame.1,
                        _ => kept.push(frame),
                    }
                }
                frames = kept;
                every *= 2;
            }
        }
    }
    if frames.is_empty() {
        reader = image::ImageReader::new(Cursor::new(data)).with_guessed_format().ok()?;
        reader.limits(limits);
        let image = reader.decode().ok()?.into_rgba8();
        frames.push((place(draw(image, dw, dh, fit)), DEFAULT_DELAY));
    }
    Some(Picture {
        w: wide as i32,
        h: tall as i32,
        whole: frames.iter().map(|frame| frame.1).sum(),
        frames,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    pub fn gif(side: u32, frames: u32, delay: u32) -> Vec<u8> {
        let mut out = Vec::new();
        let mut encoder = image::codecs::gif::GifEncoder::new(&mut out);
        for n in 0..frames {
            let color = image::Rgba([(n * 40 % 256) as u8, 200, 30, 255]);
            let frame = image::RgbaImage::from_pixel(side, side, color);
            let delay = image::Delay::from_numer_denom_ms(delay, 1);
            encoder
                .encode_frame(image::Frame::from_parts(frame, 0, 0, delay))
                .unwrap();
        }
        drop(encoder);
        out
    }

    #[test]
    fn a_moving_emote_plays_by_its_own_delays() {
        let fit = Fit {
            h: 24,
            ..Default::default()
        };
        let picture = decode(&gif(48, 4, 60), fit).unwrap();
        assert_eq!((picture.w, picture.h, picture.frames.len()), (24, 24, 4));
        let ms = Duration::from_millis;
        assert_eq!(picture.at(ms(0)), (0, ms(60)));
        assert_eq!(picture.at(ms(130)), (2, ms(50)));
        assert_eq!(picture.at(ms(240)), (0, ms(60)));
        assert_eq!(
            decode(&gif(8, 3, 10), fit).unwrap().at(ms(0)).1,
            ms(100),
            "as browsers play it"
        );
        let still = decode(&gif(48, 4, 60), Fit { still: true, ..fit }).unwrap();
        assert_eq!(still.at(ms(130)), (0, Duration::MAX));
    }

    #[test]
    fn a_huge_animation_keeps_its_length_but_not_every_frame() {
        let fit = Fit {
            h: 96,
            ..Default::default()
        };
        let picture = decode(&gif(96, 150, 40), fit).unwrap();
        assert!(picture.bytes() <= LARGEST && picture.frames.len() > 20);
        assert_eq!(picture.whole, Duration::from_millis(150 * 40));
    }

    #[test]
    fn what_no_line_holds_is_let_go_of() {
        let folder = std::env::temp_dir().join(format!("streamerz-floating-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let mut pictures = Pictures::new(|_| None);
        let mut held = None;
        for n in 0..40u32 {
            let path = folder.join(format!("{n}.gif"));
            std::fs::write(&path, gif(64, 20, 40)).unwrap();
            let fit = Fit {
                h: 64,
                ..Default::default()
            };
            let picture = pictures.file(path.to_str().unwrap(), fit);
            held = held.or(picture);
            assert!(pictures.bytes <= BUDGET + LARGEST);
        }
        assert!(pictures
            .files
            .values()
            .flatten()
            .any(|p| Rc::ptr_eq(p, held.as_ref().unwrap())));
        assert!(pictures.file("/none", Fit::default()).is_none());
        std::fs::remove_dir_all(folder).unwrap();
    }
}

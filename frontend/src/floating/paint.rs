//! Rasterize a line once. A new message copies only the rows that still fit, and
//! fading touches just the row whose deadline has passed. BGRA is premultiplied.
use super::*;
use cosmic_text::{Attrs, Buffer, Color, Family, FontSystem, Metrics, Shaping, SwashCache, Weight};
use std::{
    collections::{HashMap, VecDeque},
    time::{Duration, SystemTime},
};
use streamerz_common::color::{parse, Look, Rgb, Tones};

struct Row {
    value: Value,
    born: SystemTime,
    pixels: Vec<u8>,
}
pub(super) struct Paint {
    fonts: FontSystem,
    cache: SwashCache,
    pixels: Vec<u8>,
    lines: VecDeque<Row>,
    options: Value,
    width: usize,
    pictures: HashMap<String, image::RgbaImage>,
    header: Vec<u8>,
    tones: Tones,
    fallback: bool,
}
fn color(rgb: Rgb) -> Color {
    let [r, g, b] = rgb.map(|x| (x * 255.).round() as u8);
    Color::rgb(r, g, b)
}
fn blend(row: &mut [u8], width: usize, x: i32, y: i32, [r, g, b, a]: [u8; 4]) {
    if x < 0 || x >= width as i32 || y < 0 {
        return;
    }
    let i = (y as usize * width + x as usize) * 4;
    if let Some(pixel) = row.get_mut(i..i + 4) {
        for (to, c) in pixel.iter_mut().zip([b, g, r, 255]) {
            *to = ((c as u32 * a as u32 + *to as u32 * (255 - a as u32) + 127) / 255) as u8
        }
    }
}
fn asset(name: &str, size: u32) -> Option<image::RgbaImage> {
    let data = crate::asset(name)?;
    let svg = String::from_utf8_lossy(&data)
        .replace("currentColor", "#fafafa")
        .replace("stroke=\"black\"", "stroke=\"#fafafa\"");
    let tree = resvg::usvg::Tree::from_str(&svg, &Default::default()).ok()?;
    let mut pix = resvg::tiny_skia::Pixmap::new(size, size)?;
    let scale = size as f32 / tree.size().width().max(tree.size().height());
    let transform = resvg::tiny_skia::Transform::from_translate(
        (size as f32 - tree.size().width() * scale) / 2.,
        (size as f32 - tree.size().height() * scale) / 2.,
    )
    .pre_scale(scale, scale);
    resvg::render(&tree, transform, &mut pix.as_mut());
    Some(image::RgbaImage::from_fn(size, size, |x, y| {
        let c = pix.pixel(x, y).unwrap().demultiply();
        image::Rgba([c.red(), c.green(), c.blue(), c.alpha()])
    }))
}
fn picture(path: &str, size: u32) -> Option<image::RgbaImage> {
    let mut decoder = image::ImageReader::open(path).ok()?.with_guessed_format().ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    limits.max_alloc = Some(32 << 20);
    decoder.limits(limits);
    Some(decoder.decode().ok()?.thumbnail(size, size).into_rgba8())
}

impl Paint {
    pub fn new() -> Self {
        let mut db = cosmic_text::fontdb::Database::new();
        for bytes in [
            include_bytes!("../../../assets/fonts/StreamerzSans-Regular.ttf").as_slice(),
            include_bytes!("../../../assets/fonts/StreamerzSans-Bold.ttf").as_slice(),
        ] {
            db.load_font_source(cosmic_text::fontdb::Source::Binary(std::sync::Arc::new(bytes)));
        }
        let fonts = FontSystem::new_with_locale_and_db("en-US".into(), db);
        Self {
            fonts,
            cache: SwashCache::new(),
            pixels: vec![],
            lines: VecDeque::new(),
            options: Value::Null,
            width: 0,
            pictures: HashMap::new(),
            header: vec![],
            tones: Tones::of(&Look::zinc(true)),
            fallback: false,
        }
    }
    pub fn configure(&mut self, v: &Value) {
        let mut o = v["settings"].clone();
        if let Some(appearance) = v.get("appearance") {
            self.tones = Tones::of(&Look::from_appearance(appearance));
        }
        o["lockLabel"] = v["lockLabel"].clone();
        o["title"] = v["title"].clone();
        if [
            "twitch",
            "youtube",
            "kick",
            "tiktok",
            "events",
            "hideCommands",
            "hideBots",
            "hidden",
        ]
        .iter()
        .any(|k| self.options[*k] != o[*k])
        {
            self.lines.clear();
        }
        if self.options["textSize"] != o["textSize"] {
            self.pictures.clear();
        }
        self.options = o;
        self.width = 0;
    }
    pub fn add(&mut self, value: Value) {
        if self.lines.len() >= 96 {
            self.lines.pop_front();
        }
        self.lines.push_back(Row {
            value,
            born: SystemTime::now(),
            pixels: vec![],
        });
    }
    pub fn remove(&mut self, v: &Value) {
        let id = |k: &str| v[k].as_str().is_some_and(|s| !s.is_empty());
        self.lines.retain(|row| {
            let l = &row.value;
            l["platform"] != v["platform"]
                || ((id("msgId") || id("userId"))
                    && !(id("msgId") && v["msgId"] == l["msgId"])
                    && !(id("userId") && v["userId"] == l["userId"]))
        })
    }
    pub fn files(&mut self, files: &Value) -> bool {
        let mut changed = false;
        for row in &mut self.lines {
            for (url, path) in files.as_object().into_iter().flatten() {
                if row.value["files"].get(url).is_some_and(Value::is_null) {
                    row.value["files"][url] = path.clone();
                    row.pixels.clear();
                    changed = true;
                }
            }
        }
        changed
    }
    fn raster(&mut self, v: &Value, header: bool) -> Vec<u8> {
        let o = &self.options;
        let compact = o["look"] == "compact";
        let bubble = o["look"] == "bubble" && !header;
        let size = if header {
            14
        } else {
            o["textSize"].as_u64().unwrap_or(16).clamp(10, 40) as usize
        };
        let line = if header { 24 } else { size + if compact { 4 } else { 8 } };
        let pad = if header || compact { 4 } else { 8 };
        let width = self.width;
        let gap = if bubble { 6 } else { 0 };
        let inset = if compact { 6 } else { 10 };
        let mut spans = Vec::<(String, Attrs)>::new();
        let mut icons = Vec::<String>::new();
        let base = Attrs::new().family(Family::Name("Streamerz Sans"));
        let strong = base.clone().weight(Weight::BOLD);
        let quiet = base.clone().color(color(self.tones.quiet));
        let icon = |spans: &mut Vec<(String, Attrs)>, icons: &mut Vec<String>, name: String| {
            icons.push(name);
            spans.push(("     ".into(), base.clone().metadata(icons.len())));
        };
        if header {
            spans.push((o["title"].as_str().unwrap_or_default().into(), strong.clone()));
        } else {
            if let Some(brand) = v["platform"].as_str() {
                icon(&mut spans, &mut icons, format!("brands/{brand}.svg"))
            }
            if o["timestamps"] == true {
                if let Some(time) = v["time"].as_str() {
                    spans.push((format!("{time}  "), quiet.clone()));
                }
            }
            let file = |url: &Value| v["files"].get(url.as_str()?)?.as_str().map(str::to_owned);
            if o["avatars"] == true {
                if let Some(path) = file(&v["avatar"]) {
                    icon(&mut spans, &mut icons, path)
                }
            }
            if o["badges"] != false {
                for badge in v["badges"].as_array().into_iter().flatten().take(6) {
                    let path = file(&badge["url"])
                        .or_else(|| badge["art"].as_str().map(|s| format!("badges/{s}.svg")))
                        .unwrap_or_else(|| format!("icons/{}.svg", badge["icon"].as_str().unwrap_or("award")));
                    icon(&mut spans, &mut icons, path);
                }
            }
            let name = v["user"].as_str().unwrap_or_default();
            if !name.is_empty() {
                spans.push((
                    format!("{name}  "),
                    strong
                        .clone()
                        .color(color(parse(&v["color"]).unwrap_or(self.tones.strong))),
                ));
            }
            if let Some(event) = v["event"].as_str().or_else(|| v["tag"].as_str()) {
                spans.push((
                    format!("{event}  "),
                    strong
                        .clone()
                        .color(color(parse(&v["accent"]).unwrap_or(self.tones.primary))),
                ));
            }
            if let Some(parts) = v["parts"].as_array().filter(|p| !p.is_empty()) {
                for part in parts.iter().take(256) {
                    if let Some(path) = file(&part["u"]) {
                        icon(&mut spans, &mut icons, path)
                    } else if let Some(text) = part["t"].as_str().or_else(|| part["e"].as_str()) {
                        spans.push((text.into(), base.clone()));
                    }
                }
            } else {
                spans.push((v["text"].as_str().unwrap_or_default().into(), base.clone()));
            }
        }
        if !self.fallback && spans.iter().any(|(text, _)| text.chars().any(|c| c as u32 > 0x24f)) {
            self.fonts.db_mut().load_system_fonts();
            self.fallback = true;
        }
        if self.cache.image_cache.len() > 2048 {
            self.cache = SwashCache::new()
        }
        let mut buffer = Buffer::new(&mut self.fonts, Metrics::new(size as f32, line as f32));
        let mut buf = buffer.borrow_with(&mut self.fonts);
        buf.set_size(
            Some(width.saturating_sub(inset * 2 + if header { 84 } else { 0 }).max(1) as f32),
            Some((if header { 1 } else { 6 } * line) as f32),
        );
        buf.set_rich_text(
            spans.iter().map(|(s, a)| (s.as_str(), a.clone())),
            &base,
            Shaping::Advanced,
            None,
        );
        let height = buf.layout_runs().count().clamp(1, 6) * line + 2 * pad;
        let mut row = vec![0; width * (height + gap) * 4];
        let opacity = if header {
            245
        } else {
            (o["opacity"].as_u64().unwrap_or(78).min(100) * 255 / 100) as u8
        };
        let [r, g, b, _] = color(if header {
            self.tones.muted
        } else {
            self.tones.background
        })
        .as_rgba();
        let bg = [b, g, r, 255].map(|v| (v as u32 * opacity as u32 / 255) as u8);
        for (y, scan) in row.chunks_exact_mut(width * 4).take(height).enumerate() {
            let cut = if bubble {
                match y.min(height - y - 1) {
                    0 => 8,
                    1 => 5,
                    2 => 4,
                    3 => 3,
                    4 | 5 => 2,
                    6 | 7 => 1,
                    _ => 0,
                }
            } else {
                0
            };
            if width > cut * 2 {
                scan.as_chunks_mut::<4>().0[cut..width - cut].fill(bg);
            }
        }
        if let Some(accent) = parse(&v["accent"]) {
            for y in 6..height - 6 {
                for x in 1..4 {
                    blend(&mut row, width, x, y as i32, color(accent).as_rgba())
                }
            }
        }
        let mut last = 0;
        for run in buf.layout_runs() {
            for glyph in run.glyphs {
                let id = glyph.metadata;
                if id == 0 || id == last {
                    continue;
                }
                last = id;
                let key = &icons[id - 1];
                if !self.pictures.contains_key(key) {
                    let img = if key.starts_with("brands/") || key.starts_with("icons/") || key.starts_with("badges/") {
                        asset(key, size as u32)
                    } else {
                        picture(key, size as u32)
                    };
                    if let Some(img) = img {
                        if self.pictures.len() >= 256 {
                            self.pictures.clear()
                        }
                        self.pictures.insert(key.clone(), img);
                    }
                }
                if let Some(img) = self.pictures.get(key) {
                    for (x, y, pixel) in img.enumerate_pixels() {
                        blend(
                            &mut row,
                            width,
                            inset as i32 + glyph.x.round() as i32 + x as i32,
                            pad as i32 + run.line_top as i32 + (line as i32 - img.height() as i32) / 2 + y as i32,
                            pixel.0,
                        )
                    }
                }
            }
        }
        let mut draw = |x: i32, y: i32, _: u32, _: u32, c: Color| {
            if opacity < 150 {
                blend(
                    &mut row,
                    width,
                    x + 1 + inset as i32,
                    y + 1 + pad as i32,
                    [0, 0, 0, c.a()],
                )
            }
            blend(&mut row, width, x + inset as i32, y + pad as i32, c.as_rgba());
        };
        buf.draw(&mut self.cache, color(self.tones.foreground), &mut draw);
        if header {
            buf.set_size(Some(84.), Some(24.));
            buf.set_text(
                o["lockLabel"].as_str().unwrap_or_default(),
                &strong,
                Shaping::Advanced,
                None,
            );
            buf.draw(&mut self.cache, color(self.tones.strong), |x, y, w, h, c| {
                draw(x + width as i32 - 92, y, w, h, c)
            });
        }
        row
    }

    pub fn draw(&mut self, p: Place, locked: bool, until: &mut Option<Instant>) -> &[u8] {
        let stride = p.w as usize * 4;
        let len = stride * p.h as usize;
        self.pixels.resize(len, 0);
        self.pixels.fill(0);
        if self.width != p.w as usize {
            self.width = p.w as usize;
            self.header.clear();
            for row in &mut self.lines {
                row.pixels.clear();
            }
        }
        let mut top = 0;
        let mut bottom = len;
        if !locked {
            if self.header.is_empty() {
                self.header = self.raster(&Value::Null, true)
            }
            top = self.header.len().min(len);
            self.pixels[..top].copy_from_slice(&self.header[..top]);
        }
        let now = SystemTime::now();
        let ttl = Duration::from_secs(self.options["seconds"].as_u64().unwrap_or(30).clamp(1, 300));
        let first = self.options["newestFirst"] == true;
        *until = None;
        while self
            .lines
            .front()
            .is_some_and(|r| now.duration_since(r.born).unwrap_or(ttl) >= ttl)
        {
            self.lines.pop_front();
        }
        for i in (0..self.lines.len()).rev() {
            if bottom == top {
                self.lines.drain(..=i);
                break;
            }
            if self.lines[i].pixels.is_empty() {
                let value = self.lines[i].value.take();
                let pixels = self.raster(&value, false);
                let row = &mut self.lines[i];
                row.pixels = pixels;
                row.value = value;
            }
            let row = &self.lines[i];
            let n = (bottom - top).min(row.pixels.len());
            // A clipped oldest line would show a fragment without its context.
            if n < row.pixels.len() && i + 1 < self.lines.len() {
                self.lines.drain(..=i);
                break;
            }
            let start = if first {
                let at = top;
                top += n;
                at
            } else {
                bottom -= n;
                bottom
            };
            let left = ttl.saturating_sub(now.duration_since(row.born).unwrap_or(ttl));
            let step = Duration::from_millis(80);
            let level = (left.as_millis() / 80).min(3) as u32;
            let next = Instant::now() + left.saturating_sub(step * level);
            *until = Some(until.map_or(next, |t| t.min(next)));
            let dest = &mut self.pixels[start..start + n];
            if level == 3 {
                dest.copy_from_slice(&row.pixels[..n])
            } else {
                for (d, s) in dest.iter_mut().zip(&row.pixels) {
                    *d = (*s as u32 * (level + 1) / 4) as u8
                }
            }
        }
        if !locked && p.w >= 32 && p.h >= 32 {
            for y in 0..p.h as usize {
                for x in [0, p.w as usize - 1] {
                    blend(
                        &mut self.pixels,
                        self.width,
                        x as i32,
                        y as i32,
                        color(self.tones.quiet).as_rgba(),
                    )
                }
            }
            for x in 0..p.w {
                blend(
                    &mut self.pixels,
                    self.width,
                    x,
                    p.h - 1,
                    color(self.tones.quiet).as_rgba(),
                )
            }
        }
        &self.pixels
    }
    pub fn shot(&self) -> Option<String> {
        use base64::Engine as _;
        use image::ImageEncoder;
        let stride = self.width * 4;
        if stride == 0 {
            return None;
        }
        let mut data = self.pixels.clone();
        for pixel in data.as_chunks_mut::<4>().0.iter_mut() {
            let a = pixel[3];
            pixel.swap(0, 2);
            if a != 0 && a != 255 {
                for c in &mut pixel[..3] {
                    *c = (*c as u32 * 255 / a as u32).min(255) as u8
                }
            }
        }
        let mut png = vec![];
        image::codecs::png::PngEncoder::new(&mut png)
            .write_image(
                &data,
                self.width as u32,
                (data.len() / stride) as u32,
                image::ExtendedColorType::Rgba8,
            )
            .ok()?;
        (png.len() <= 2_000_000).then(|| base64::engine::general_purpose::STANDARD.encode(png))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn place() -> Place {
        Place {
            x: 0,
            y: 0,
            w: 400,
            h: 480,
        }
    }

    #[test]
    fn floating_rows_expire_after_sleep_and_moderation_removes_the_right_one() {
        let mut paint = Paint::new();
        paint.configure(&json!({"settings":{"seconds":2}}));
        for id in ["one", "two"] {
            paint.add(json!({"platform":"kick","user":"Sam","text":"Hello","msgId":id}));
        }
        let mut timer = None;
        let buf = paint.draw(place(), true, &mut timer);
        assert!(buf[..400 * 100 * 4].iter().all(|b| *b == 0));
        assert!(buf.iter().any(|b| *b != 0));
        assert!(timer.is_some());
        paint.remove(&json!({"platform":"kick","msgId":"one"}));
        assert_eq!(paint.lines.len(), 1);
        assert_eq!(paint.lines[0].value["msgId"], "two");
        paint.lines[0].born -= Duration::from_secs(3600);
        assert!(paint.draw(place(), true, &mut timer).iter().all(|b| *b == 0));
        assert!(timer.is_none());
    }

    #[test]
    fn floating_rows_are_bounded_and_shots_have_no_desktop_pixels() {
        let mut paint = Paint::new();
        paint.configure(&json!({"settings":{"seconds":300,"look":"bubble","newestFirst":true}}));
        for n in 0..500 {
            paint.add(json!({"platform":"twitch","text":"A message","msgId":n}));
        }
        let mut timer = None;
        paint.draw(place(), true, &mut timer);
        assert!(paint.lines.len() <= 12);
        let encoded = paint.shot().unwrap();
        use base64::Engine as _;
        let png = base64::engine::general_purpose::STANDARD.decode(encoded).unwrap();
        let image = image::load_from_memory(&png).unwrap().into_rgba8();
        assert_eq!(image.dimensions(), (400, 480));
        assert_eq!(image.get_pixel(0, 0).0, [0; 4]);
        assert!(image.get_pixel(40, 4).0[3] > 0);
        paint.remove(&json!({"platform":"twitch"}));
        assert!(paint.lines.is_empty());
    }

    #[test]
    fn floating_placement_follows_a_smaller_screen() {
        let mut p = Place {
            x: 2500,
            y: 1600,
            w: 800,
            h: 600,
        };
        p.fit(640, 480);
        assert_eq!((p.x, p.y, p.w, p.h), (0, 0, 640, 480));
        let mut p = Place {
            x: 65535,
            y: 65535,
            ..place()
        };
        p.fit(1920, 1080);
        assert_eq!((p.x, p.y), (760, 300));
    }
}

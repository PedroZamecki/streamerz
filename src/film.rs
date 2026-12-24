//! An overlay whose picture nothing can change (a moving background, a frame) as a film that plays again
//! and again, or as a picture when it doesn't move: OBS then draws no web page for it.
//!
//! The page is drawn by the browser on this computer with a clock of ours, as a stinger is. First it is
//! looked at: one that follows the chat, events, the hour or the network stays a page. Then the moment is
//! found where it looks most as it did at the start, and the end runs into the start there.

use crate::stinger::{self, Page, Pages};
use crate::{mp4, webm};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde_json::{json, Value};
use std::path::Path;
use std::time::Duration;
pub use streamerz_common::film::ENDING;
use streamerz_common::{film, picture};

const PROBE: &str = include_str!("../assets/films/probe.js");
/// The longest the pictures go on before they start again, and the shortest.
const LONGEST_MS: u64 = 14_000;
const SHORTEST_MS: u64 = 4_000;
/// How long the end takes to become the start.
const FADE_MS: u64 = 800;
/// A page that comes in with an animation is left to settle, at most this long.
const SETTLE_MS: u64 = 8_000;
/// The longest a film gets so that its sound fits.
const SOUND_MS: u64 = 120_000;
/// How wide the small pictures are that are compared with each other.
const SMALL: u32 = 96;
/// The rates a film is made at: the lowest that shows every picture of the page is taken.
const RATES: [u32; 6] = [10, 12, 15, 20, 24, 30];

const CALM_FPS: u32 = 15;

#[derive(Clone, Debug)]
pub struct Ask {
    pub url: String,
    pub width: u32,
    pub height: u32,
}

/// What becomes of a page.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Kind {
    /// It never moves.
    #[default]
    Picture,
    Film,
    /// It stays a page: something can change it.
    Live,
    /// It moves seldom. It stays a page without the module: a video costs more.
    Calm,
    /// It moves and what is behind it shows. It stays a page without the module: OBS plays videos that are
    /// see-through at a much higher cost.
    SeeThrough,
}

impl Kind {
    /// Whether it can be a film at all.
    pub fn moves(self) -> bool {
        matches!(self, Self::Film | Self::Calm | Self::SeeThrough)
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Picture => "picture",
            Self::Film => "film",
            Self::Live => "live",
            Self::Calm => "calm",
            Self::SeeThrough => "seeThrough",
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Look {
    pub kind: Kind,
    /// What can change it: `events`, `clock`, `network`, `media`, `worker`.
    pub live: Vec<String>,
    pub fps: u32,
    /// What the page costs OBS, in percent of one processor core: a guess from the browser's work here.
    pub cost: f64,
    /// When what plays only once is over.
    settled: u64,
}

#[cfg(test)]
impl Look {
    pub fn film(fps: u32, cost: f64) -> Self {
        Self {
            kind: Kind::Film,
            live: Vec::new(),
            fps,
            cost,
            settled: 0,
        }
    }
}

/// What came out of it.
pub struct Made {
    pub bytes: Vec<u8>,
    /// The file's ending: `png`, `mp4`, or `webm` where the browser can't write H.264.
    pub ending: &'static str,
    pub ms: u64,
    pub fps: u32,
    /// How much the end differs from the start, 0 to 100: over 2 the eye may notice.
    pub seam: f64,
    /// Frames side by side as a PNG, to look at.
    pub sheet: Vec<u8>,
    pub errors: Vec<String>,
}

/// A sound that plays with the film: its bytes, and how loud (0 to 1).
pub struct Sound {
    pub bytes: Vec<u8>,
    pub volume: f64,
}

/// What a film costs OBS here in percent of one core, as measured: most of it is moving the pictures.
pub fn film_cost(width: u32, height: u32, fps: u32) -> f64 {
    let area = f64::from(width) * f64::from(height) / (1920. * 1080.);
    (4. + area * f64::from(fps) * 0.43).round()
}

/// What one the module plays costs, whatever its size.
pub const LIGHT_COST: f64 = 3.;

/// What a page that doesn't move costs OBS all the same, measured the same way.
pub const STILL_COST: f64 = 8.;

type Small = Vec<u8>;

/// A small picture, and whether nothing shows through it.
fn small(png: &str) -> Result<(Small, bool), String> {
    let bytes = STANDARD.decode(png).map_err(|e| e.to_string())?;
    let (_, _, _, rgba) = picture::decode_scaled(&bytes, 16_000_000, SMALL)?;
    let covers = rgba.as_chunks::<4>().0.iter().all(|p| p[3] > 250);
    Ok((rgba, covers))
}

/// How far apart two small pictures are, 0 to 100.
fn apart(a: &[u8], b: &[u8]) -> f64 {
    let sum: u64 = a.iter().zip(b).map(|(a, b)| u64::from(a.abs_diff(*b))).sum();
    sum as f64 / a.len().max(1) as f64 / 2.55
}

/// The length (in frames) after which the pictures look most as they did, and how far apart they are then.
/// The end is compared over the whole time it takes to become the start.
fn best_loop(all: &[Small], fade: usize, shortest: usize) -> (usize, f64) {
    let longest = all.len().saturating_sub(fade);
    let at = |length: usize| {
        let sum: f64 = (0..fade).map(|i| apart(&all[i], &all[length + i])).sum();
        sum / fade.max(1) as f64
    };
    let costs: Vec<(usize, f64)> = (shortest..=longest).map(|length| (length, at(length))).collect();
    let least = costs.iter().map(|(_, cost)| *cost).fold(f64::MAX, f64::min);
    // The shortest of those that are about as good: a smaller file.
    costs
        .into_iter()
        .find(|(_, cost)| *cost <= least * 1.1 + 0.02)
        .unwrap_or((longest, 100.))
}

/// The lowest rate that shows `seen` different pictures a second.
fn rate(seen: usize) -> u32 {
    let near = RATES.into_iter().find(|rate| *rate as usize + 1 >= seen);
    near.unwrap_or(RATES[RATES.len() - 1])
}

/// Its own address, asked to stay silent: a copy that neither talks nor counts.
fn silent(url: &str) -> String {
    let (url, _) = url.split_once('#').unwrap_or((url, ""));
    let mark = if url.contains('?') { '&' } else { '?' };
    format!("{url}{mark}stage=1")
}

impl Pages {
    async fn shot(&mut self, page: &str, clip: Value) -> Result<String, String> {
        match self.pictured(page, clip).await?["data"].take() {
            Value::String(png) => Ok(png),
            _ => Err("the browser gave no picture".into()),
        }
    }

    async fn at(&mut self, page: &str, ms: f64) -> Result<(), String> {
        self.run(page, format!("__frame({ms})")).await.map(|_| ())
    }

    /// The page with a clock of ours, brought from its start to `until` in steps of a frame.
    async fn started(&mut self, ask: &Ask, until: u64, fps: u32) -> Result<String, String> {
        let address = silent(&ask.url);
        let page = Page::Address(&address, (ask.width, ask.height), &[stinger::CLOCK, PROBE]);
        let page = self.open(page).await?;
        self.to(&page, 0, until, fps).await?;
        Ok(page)
    }

    /// All the frames from one moment to the next, drawn by the page but not looked at.
    async fn to(&mut self, page: &str, from: u64, until: u64, fps: u32) -> Result<(), String> {
        let step = 1000. / f64::from(fps);
        let first = (from as f64 / step).ceil();
        let last = (until as f64 / step).ceil();
        let script = format!("for (let n = {first}; n < {last}; n++) __frame(n * {step})");
        self.run(page, script).await.map(|_| ())
    }

    async fn live(&mut self, page: &str) -> Result<Vec<String>, String> {
        let told = self.run(page, "__live()".into()).await?;
        Ok(told
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|v| v.as_str().map(str::to_owned))
            .collect())
    }

    async fn close_page(&mut self, page: &str) {
        let _ = self.call(Some(page), "Page.close", json!({})).await;
    }

    /// The processor time of the browser so far, in seconds.
    async fn worked(&mut self) -> Result<f64, String> {
        let told = self.call(None, "SystemInfo.getProcessInfo", json!({})).await?;
        let all = told["processInfo"].as_array().into_iter().flatten();
        Ok(all.filter_map(|p| p["cpuTime"].as_f64()).sum())
    }

    /// What the page costs OBS, from its work here when it runs by itself for a moment. Measured beside a
    /// real OBS: one that draws every picture itself (`drawn`) costs about twice as much there, and one
    /// that only moves things less, as OBS asks for fewer pictures.
    async fn cost(&mut self, ask: &Ask, drawn: bool) -> Result<f64, String> {
        let address = silent(&ask.url);
        let page = self
            .open(Page::Address(&address, (ask.width, ask.height), &[PROBE]))
            .await?;
        tokio::time::sleep(Duration::from_millis(500)).await;
        let (before, from) = (self.worked().await?, std::time::Instant::now());
        tokio::time::sleep(Duration::from_millis(1200)).await;
        let share = (self.worked().await? - before) / from.elapsed().as_secs_f64();
        self.close_page(&page).await;
        Ok((share * if drawn { 190. } else { 65. }).round())
    }
}

fn clip(ask: &Ask, scale: f64) -> Value {
    json!({"x": 0, "y": 0, "width": ask.width, "height": ask.height, "scale": scale})
}

/// Looks at one page: whether anything can change it, whether it moves, and how often.
async fn look_at(pages: &mut Pages, ask: &Ask) -> Result<Look, String> {
    const SECOND: u32 = 60;
    let page = pages.started(ask, 500, SECOND).await?;
    let mut look = Look {
        kind: Kind::Live,
        live: pages.live(&page).await?,
        fps: 0,
        cost: 0.,
        settled: 0,
    };
    if look.live.is_empty() {
        let settled = pages.run(&page, "__settled()".into()).await?;
        look.settled = (settled.as_f64().unwrap_or(0.).max(500.) as u64).min(SETTLE_MS);
        let mut at = look.settled;
        pages.to(&page, 500, at, SECOND).await?;
        // A second of it, a frame at a time, then a glance now and then.
        let little = clip(ask, 480. / f64::from(ask.width.max(ask.height)).max(480.));
        let (mut seen, mut covers) = (0, true);
        let mut before = None;
        let mut moves = false;
        for n in 0..SECOND + 6 {
            if n >= SECOND {
                let next = at + 2_300;
                pages.to(&page, at, next, SECOND).await?;
                at = next;
            } else {
                pages
                    .at(&page, look.settled as f64 + f64::from(n) * 1000. / f64::from(SECOND))
                    .await?;
                at = look.settled + 1000;
            }
            let png = pages.shot(&page, little.clone()).await?;
            covers &= small(&png)?.1;
            if before.as_ref().is_some_and(|before| *before != png) {
                moves = true;
                seen += usize::from(n < SECOND);
            }
            before = Some(png);
        }
        look.live = pages.live(&page).await?;
        look.fps = rate(seen);
        look.kind = match (look.live.is_empty(), moves, seen) {
            (false, ..) => Kind::Live,
            (_, false, _) => Kind::Picture,
            (_, _, 0..5) => Kind::Calm,
            _ if covers => Kind::Film,
            _ => Kind::SeeThrough,
        };
        if look.kind == Kind::Calm {
            // The moment it moves may be another one than was looked at.
            look.fps = CALM_FPS;
        }
    }
    let drawn = pages.run(&page, "__drawn()".into()).await? == true;
    pages.close_page(&page).await;
    if look.kind != Kind::Picture {
        look.cost = pages.cost(ask, drawn).await?;
    }
    Ok(look)
}

/// Looks at pages one after the other in one browser, and tells of each as it is done.
pub async fn look(asks: &[Ask], mut done: impl FnMut(usize, Result<Look, String>)) -> Result<(), String> {
    let largest = asks.iter().map(|a| (a.width, a.height)).max().unwrap_or((1920, 1080));
    let browser = crate::overlay_shot::launch(largest.0, largest.1, true)?;
    let all = async {
        let mut pages = Pages::connect(&browser.profile).await?;
        for (at, ask) in asks.iter().enumerate() {
            let limit = Duration::from_secs(40);
            let one = tokio::time::timeout(limit, look_at(&mut pages, ask)).await;
            let late = one.is_err();
            done(at, one.unwrap_or_else(|_| Err("the page took too long to draw".into())));
            if late {
                // Its late answers would be taken for the next page's.
                pages = Pages::connect(&browser.profile).await?;
            }
        }
        Ok(())
    };
    let looked = all.await;
    browser.close(Duration::ZERO).await;
    looked
}

/// Draws a page as a film or a picture. `told` hears how far it is, 0 to 1.
///
/// With `light` it becomes a film the Streamerz module plays, written there: it costs OBS next to nothing and may
/// be see-through. One with a sound is a video all the same.
pub async fn make(ask: &Ask, sound: Option<Sound>, light: Option<&Path>, told: impl Fn(f64)) -> Result<Made, String> {
    if !(16..=3840).contains(&ask.width) || !(16..=3840).contains(&ask.height) {
        return Err("a page is 16 to 3840 pixels wide and tall".into());
    }
    let browser = crate::overlay_shot::launch_quick(ask.width, ask.height)?;
    let made = tokio::time::timeout(
        Duration::from_secs(300),
        draw(&browser.profile, ask, sound, light, told),
    )
    .await
    .unwrap_or_else(|_| Err(format!("{} took too long to draw it", browser.name)));
    browser.close(Duration::ZERO).await;
    made
}

async fn draw(
    profile: &Path,
    ask: &Ask,
    sound: Option<Sound>,
    light: Option<&Path>,
    told: impl Fn(f64),
) -> Result<Made, String> {
    let light = light.filter(|_| sound.is_none());
    let mut pages = Pages::connect(profile).await?;
    let look = look_at(&mut pages, ask).await?;
    told(0.1);
    // H.264 has whole pairs of pixels.
    let odd = if light.is_some() { 0 } else { 1 };
    let ask = &Ask {
        width: ask.width & !odd,
        height: ask.height & !odd,
        ..ask.clone()
    };
    if look.kind == Kind::Picture {
        let page = pages.started(ask, look.settled, 30).await?;
        let png = pages.shot(&page, Value::Null).await?;
        let bytes = STANDARD.decode(png).map_err(|e| e.to_string())?;
        return Ok(Made {
            sheet: Vec::new(),
            bytes,
            ending: "png",
            ms: 0,
            fps: 0,
            seam: 0.,
            errors: pages.errors,
        });
    }
    if look.kind != Kind::Film && !(light.is_some() && look.kind.moves()) {
        return Err(look.kind.name().into());
    }
    let fps = look.fps;
    let frames = |ms: u64| (ms * u64::from(fps) / 1000) as usize;
    let step = 1000. / f64::from(fps);
    let first = frames(look.settled);
    let moment = |n: usize| (first + n) as f64 * step;
    let fade = frames(FADE_MS).max(2);

    // Small and quick first, to find where it comes round.
    let page = pages.started(ask, look.settled, fps).await?;
    let little = clip(ask, f64::from(SMALL) / f64::from(ask.width.max(ask.height)));
    let count = frames(LONGEST_MS) + fade;
    let mut all = Vec::with_capacity(count);
    for n in 0..count {
        pages.at(&page, moment(n)).await?;
        all.push(small(&pages.shot(&page, little.clone()).await?)?.0);
        told(0.1 + 0.2 * n as f64 / count as f64);
    }
    pages.close_page(&page).await;
    let (length, seam) = best_loop(&all, fade, frames(SHORTEST_MS));
    drop(all);

    // Then the same again, each frame whole.
    let through = look.kind == Kind::SeeThrough;
    if let Some(file) = light {
        let made = Made {
            bytes: Vec::new(),
            ending: film::ENDING,
            ms: (length as f64 * step).round() as u64,
            fps,
            seam: (seam * 100.).round() / 100.,
            sheet: Vec::new(),
            errors: Vec::new(),
        };
        let page = pages.started(ask, look.settled, fps).await?;
        let sheet = light_film(&mut pages, &page, ask, file, through, (length, fade), &moment, &told).await;
        let _ = pages.call(None, "Browser.close", json!({})).await;
        return Ok(Made {
            sheet: sheet?,
            errors: pages.errors,
            ..made
        });
    }
    let encoder = profile.join("encoder.html");
    std::fs::write(&encoder, stinger::ENCODER).map_err(|e| e.to_string())?;
    let encoder = pages.open(Page::File(&encoder)).await?;
    let size = json!({"width": ask.width, "height": ask.height, "fps": fps, "opaque": true});
    let codec = pages.run(&encoder, format!("begin({size})")).await?;
    let page = pages.started(ask, look.settled, fps).await?;
    // The first ones wait: the end is drawn over with them, and the film starts right after.
    let mut opening = Vec::with_capacity(fade);
    let mut tiles = Vec::new();
    // While one frame is encoded the next is drawn.
    let mut encoding = None;
    for n in 0..length + fade {
        pages.at(&page, moment(n)).await?;
        let png = pages.shot(&page, Value::Null).await?;
        if n * 6 / length >= tiles.len() && tiles.len() < 6 {
            tiles.push(tile(&png)?);
        }
        if n < fade {
            opening.push(png);
            continue;
        }
        let add = match n.checked_sub(length).map(|i| (&opening[i], i + 1)) {
            Some((start, i)) => format!(
                "add({}, \"{png}\", \"{start}\", {})",
                n - fade,
                i as f64 / (fade + 1) as f64
            ),
            None => format!("add({}, \"{png}\")", n - fade),
        };
        if let Some(id) = encoding {
            pages.ran(id).await?;
        }
        encoding = Some(pages.start(&encoder, add).await?);
        told(0.3 + 0.65 * n as f64 / (length + fade) as f64);
    }
    if let Some(id) = encoding {
        pages.ran(id).await?;
    }
    let once = (length as f64 * step).round() as u64;
    let mut times = 1;
    if let Some(sound) = &sound {
        let file = STANDARD.encode(&sound.bytes);
        let failed = |e: String| format!("the sound couldn't be used: {e}");
        // Whole rounds of the pictures, as many as the sound needs.
        let long = pages
            .run(&encoder, format!("lasts(\"{file}\")"))
            .await
            .map_err(failed)?;
        let long = long.as_f64().unwrap_or(0.).min(SOUND_MS as f64);
        times = ((long / once as f64).round() as u64).max(1);
        let add = format!("addSound(\"{file}\", 0, {}, {}, true)", sound.volume, once * times);
        pages.run(&encoder, add).await.map_err(failed)?;
    }
    let done = pages.run(&encoder, "finish()".into()).await?;
    let _ = pages.call(None, "Browser.close", json!({})).await;
    let mut video = stinger::chunks(&done["film"])?;
    if video.is_empty() {
        return Err("the browser encoded nothing".into());
    }
    let round = video.clone();
    for n in 1..times {
        video.extend(round.iter().cloned().map(|mut chunk| {
            chunk.at_ms += n * once;
            chunk
        }));
    }
    let film = webm::Clip {
        width: ask.width,
        height: ask.height,
        fps,
        ms: once * times,
        video,
        sound: stinger::sound_of(&done)?,
    };
    let (bytes, ending) = if codec == "h264" {
        (mp4::write(&film, &stinger::bytes(&done["setup"])?), "mp4")
    } else {
        (webm::write(&film), "webm")
    };
    Ok(Made {
        bytes,
        ending,
        ms: film.ms,
        fps,
        seam: (seam * 100.).round() / 100.,
        sheet: sheet(&tiles),
        errors: pages.errors,
    })
}

type Tile = (u32, u32, Vec<u8>);

fn tile(png: &str) -> Result<Tile, String> {
    let bytes = STANDARD.decode(png).map_err(|e| e.to_string())?;
    let (_, w, h, rgba) = picture::decode_scaled(&bytes, 16_000_000, 420)?;
    Ok((w, h, rgba))
}

fn sheet(tiles: &[Tile]) -> Vec<u8> {
    let (w, h, sheet) = picture::contact_sheet(tiles, 3, 8, [24, 24, 27, 255]);
    picture::write_png(w, h, &sheet)
}

/// A frame for the module, with the one it turns into over it, as much as `share` says.
fn light_frame(png: &str, over: Option<(&str, f64)>, size: (u32, u32), through: bool) -> Result<film::Blocks, String> {
    let read = |png: &str| {
        let bytes = STANDARD.decode(png).map_err(|e| e.to_string())?;
        let (w, h, mut rgba) = picture::decode_png(&bytes, 16_000_000)?;
        if (w, h) != size {
            return Err("the browser gave a picture of another size".to_owned());
        }
        if through {
            film::premultiply(&mut rgba);
        }
        Ok(rgba)
    };
    let mut frame = read(png)?;
    if let Some((over, share)) = over {
        let share = (share * 256.) as u32;
        for (a, b) in frame.iter_mut().zip(read(over)?) {
            *a = ((u32::from(*a) * (256 - share) + u32::from(b) * share + 128) >> 8) as u8;
        }
    }
    Ok(film::blocks(size.0, size.1, &frame, through))
}

/// Draws each frame of the round (`length`, after which it fades into its first ones) into a film for the module.
/// Gives some of them side by side.
#[allow(clippy::too_many_arguments)]
async fn light_film(
    pages: &mut Pages,
    page: &str,
    ask: &Ask,
    file: &Path,
    through: bool,
    (length, fade): (usize, usize),
    moment: &impl Fn(usize) -> f64,
    told: &impl Fn(f64),
) -> Result<Vec<u8>, String> {
    let failed = |e: std::io::Error| e.to_string();
    let to = std::io::BufWriter::new(std::fs::File::create(file).map_err(failed)?);
    let size = (ask.width, ask.height);
    let fps = (1000. / (moment(1) - moment(0))).round() as u32;
    let mut film = film::Writer::new(to, size.0, size.1, fps, through).map_err(failed)?;
    let mut opening: Vec<std::sync::Arc<str>> = Vec::with_capacity(fade);
    let mut tiles = Vec::new();
    // The next frames are drawn while these become blocks.
    let mut work = std::collections::VecDeque::new();
    for n in 0..length + fade {
        pages.at(page, moment(n)).await?;
        let png: std::sync::Arc<str> = pages.shot(page, Value::Null).await?.into();
        if n * 6 / length >= tiles.len() && tiles.len() < 6 {
            tiles.push(tile(&png)?);
        }
        if n < fade {
            opening.push(png);
            continue;
        }
        let over = n
            .checked_sub(length)
            .map(|i| (opening[i].clone(), (i + 1) as f64 / (fade + 1) as f64));
        work.push_back(tokio::task::spawn_blocking(move || {
            light_frame(&png, over.as_ref().map(|(png, share)| (&**png, *share)), size, through)
        }));
        if work.len() >= 4 {
            if let Some(done) = work.pop_front() {
                film.add(done.await.map_err(|e| e.to_string())??).map_err(failed)?;
            }
        }
        told(0.3 + 0.65 * n as f64 / (length + fade) as f64);
    }
    for done in work {
        film.add(done.await.map_err(|e| e.to_string())??).map_err(failed)?;
    }
    let file = film.finish().and_then(|to| to.into_inner().map_err(|e| e.into_error()));
    file.and_then(|file| file.sync_all()).map_err(failed)?;
    Ok(sheet(&tiles))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_loop_ends_where_it_looks_as_it_started() {
        // Comes round every 25 frames, with a light that doesn't.
        let shot = |n: usize| vec![(n % 25 * 10) as u8, (n / 10) as u8];
        let all: Vec<Small> = (0..100).map(shot).collect();
        assert_eq!(best_loop(&all, 5, 20).0, 25);
        assert_eq!(best_loop(&all, 5, 40).0, 50);
        // Too short to choose from: all of it.
        assert_eq!(best_loop(&all[..10], 5, 20).0, 5);
    }

    #[test]
    fn a_film_shows_each_picture_of_the_page_and_no_more() {
        assert_eq!([rate(9), rate(20), rate(21), rate(23), rate(59)], [10, 20, 20, 24, 30]);
        assert!(film_cost(1920, 1080, 30) > film_cost(1920, 1080, 20));
    }

    #[test]
    fn a_copy_stays_silent() {
        assert_eq!(silent("http://a/b.html"), "http://a/b.html?stage=1");
        assert_eq!(silent("http://a/b.html?x=1#top"), "http://a/b.html?x=1&stage=1");
    }

    /// Looks at the pages in FILM_PAGES (addresses, with a space between) and makes films of them.
    /// `cargo test films_for_real -- --ignored --nocapture`
    #[test]
    #[ignore = "needs a Chromium browser and pages"]
    fn films_for_real() {
        let out = std::path::PathBuf::from(std::env::var("FILM_OUT").unwrap_or_else(|_| "/tmp/films".into()));
        std::fs::create_dir_all(&out).unwrap();
        let asks: Vec<Ask> = std::env::var("FILM_PAGES")
            .unwrap()
            .split(' ')
            .map(|url| Ask {
                url: url.into(),
                width: 1920,
                height: 1080,
            })
            .collect();
        crate::engine::tests::run(async {
            let from = std::time::Instant::now();
            let mut films = Vec::new();
            look(&asks, |at, look| {
                println!("{:?} {} {look:?}", from.elapsed(), asks[at].url);
                if look.is_ok_and(|l| l.kind.moves()) {
                    films.push(at);
                }
            })
            .await
            .unwrap();
            for at in films {
                let from = std::time::Instant::now();
                let sound = std::env::var("FILM_SOUND").ok().map(|f| Sound {
                    bytes: std::fs::read(f).unwrap(),
                    volume: 0.8,
                });
                let light = out.join(format!("{at}.{}", film::ENDING));
                let light = std::env::var_os("FILM_LIGHT").map(|_| light.as_path());
                let made = make(&asks[at], sound, light, |_| ()).await.unwrap();
                println!(
                    "{}: {} KB {} {} ms {} fps seam {} {:?} {:?}",
                    asks[at].url,
                    made.bytes.len() / 1024,
                    made.ending,
                    made.ms,
                    made.fps,
                    made.seam,
                    made.errors,
                    from.elapsed()
                );
                if light.is_none() {
                    std::fs::write(out.join(format!("{at}.{}", made.ending)), made.bytes).unwrap();
                }
                std::fs::write(out.join(format!("{at}-sheet.png")), made.sheet).unwrap();
            }
        });
    }
}

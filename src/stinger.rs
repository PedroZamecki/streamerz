//! Stinger transitions from a web page: the page's animation is drawn frame by frame by the browser on
//! this computer and becomes a small WebM with transparency, which OBS plays while it changes scenes.
//!
//! The page's clock moves one frame at a time (`assets/stingers/clock.js`), so nothing is dropped on a
//! slow computer. The browser encodes too: nothing else has to be installed. It is gone when it is done.

use crate::webm;
use base64::{engine::general_purpose::STANDARD, Engine as _};
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio_tungstenite::tungstenite::Message;

/// The looks that come with Streamerz.
const STYLES: [(&str, &str); 4] = [
    ("slats", include_str!("../assets/stingers/slats.html")),
    ("circles", include_str!("../assets/stingers/circles.html")),
    ("blocks", include_str!("../assets/stingers/blocks.html")),
    ("waves", include_str!("../assets/stingers/waves.html")),
];
const BASE: &str = include_str!("../assets/stingers/base.html");
pub(crate) const CLOCK: &str = include_str!("../assets/stingers/clock.js");
pub(crate) const ENCODER: &str = include_str!("../assets/stingers/encoder.html");

pub fn styles() -> impl Iterator<Item = &'static str> {
    STYLES.iter().map(|(id, _)| *id)
}

/// What a built-in look is made with.
pub struct Look<'a> {
    pub style: &'a str,
    /// The three colours: the one that covers the scene, and two for what moves before it.
    pub colours: [&'a str; 3],
    /// Shown in the middle while the scene changes: a picture (a data address) or a few words.
    pub logo: &'a str,
    pub text: &'a str,
    pub ms: u64,
    pub width: u32,
    pub height: u32,
}

fn colour(text: &str) -> Result<&str, String> {
    let hex = text.trim().strip_prefix('#').unwrap_or_default();
    if matches!(hex.len(), 3 | 6) && hex.chars().all(|c| c.is_ascii_hexdigit()) {
        Ok(text.trim())
    } else {
        Err(format!("{text}: a colour is written #rrggbb"))
    }
}

/// The page of a built-in look.
pub fn page(look: &Look) -> Result<String, String> {
    let (_, source) = STYLES.iter().find(|(id, _)| *id == look.style).ok_or_else(|| {
        format!(
            "no style {} (there are {})",
            look.style,
            styles().collect::<Vec<_>>().join(", ")
        )
    })?;
    let part = |tag: &str| {
        let (open, close) = (format!("<{tag}>"), format!("</{tag}>"));
        let from = source.find(&open).map(|at| at + open.len());
        from.and_then(|from| Some(&source[from..from + source[from..].find(&close)?]))
            .unwrap_or_default()
    };
    let script = source.find("<script>").unwrap_or(source.len());
    let body = source.find("</style>").map_or("", |at| &source[at + 8..script]);
    let escape = |text: &str| {
        text.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
    };
    let badge = if !look.logo.is_empty() {
        format!("<img src=\"{}\" alt=\"\">", escape(look.logo))
    } else if !look.text.trim().is_empty() {
        format!("<b>{}</b>", escape(look.text.trim()))
    } else {
        String::new()
    };
    let [a, b, c] = look.colours;
    let mut html = BASE.to_owned();
    for (name, value) in [
        ("{{a}}", colour(a)?),
        ("{{b}}", colour(b)?),
        ("{{c}}", colour(c)?),
        ("{{ms}}", &look.ms.to_string()),
        ("{{w}}", &look.width.to_string()),
        ("{{h}}", &look.height.to_string()),
        ("{{css}}", part("style").trim()),
        ("{{body}}", body.trim()),
        ("{{js}}", part("script").trim()),
        // Last: words the streamer typed never fill another place.
        ("{{badge}}", &badge),
    ] {
        html = html.replace(name, value);
    }
    Ok(html)
}

pub struct Ask {
    pub html: String,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub ms: u64,
    /// A sound file played with it: its bytes, when it starts, and how loud (0 to 1).
    pub sound: Option<(Vec<u8>, u64, f64)>,
    /// When the scene changes behind it; None for the moment the most of the screen is covered.
    pub cut_ms: Option<u64>,
}

/// What came out of it.
pub struct Made {
    pub webm: Vec<u8>,
    pub cut_ms: u64,
    /// How much of the screen is covered at the cut, 0 to 1: under 1 the change shows.
    pub covered: f64,
    /// Frames side by side as a PNG, to look at.
    pub sheet: Vec<u8>,
    pub errors: Vec<String>,
}

/// The middle of the stretch where the most of the screen is covered.
fn best_cut(covered: &[f64], fps: u32) -> (u64, f64) {
    let most = covered.iter().copied().fold(0., f64::max);
    let near = |at: &usize| covered[*at] >= most - 0.002;
    let first = (0..covered.len()).find(near).unwrap_or(0);
    let last = (first..covered.len()).take_while(near).last().unwrap_or(first);
    let middle = (first + last) / 2;
    (middle as u64 * 1000 / u64::from(fps.max(1)), most)
}

fn gone(e: tokio_tungstenite::tungstenite::Error) -> String {
    format!("the browser went away: {e}")
}

/// The browser's debugging socket, with one page's session at a time.
pub(crate) struct Pages {
    ws: tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>,
    next: u64,
    /// Answers that came while another was waited for.
    early: std::collections::HashMap<u64, Value>,
    pub(crate) errors: Vec<String>,
}

#[derive(Clone, Copy)]
pub(crate) enum Page<'a> {
    File(&'a Path),
    Stinger(&'a str, (u32, u32)),
    /// A page by its address, its size, and the scripts that run before its own.
    Address(&'a str, (u32, u32), &'a [&'a str]),
}

impl Pages {
    /// Talks to a browser `launch` started.
    pub(crate) async fn connect(profile: &Path) -> Result<Self, String> {
        let address = crate::overlay_shot::devtools_address(profile).await?;
        // Frames of a 4K page are larger than the socket's usual limit for a message.
        let limits = tokio_tungstenite::tungstenite::protocol::WebSocketConfig::default()
            .max_message_size(None)
            .max_frame_size(None);
        let (ws, _) = tokio_tungstenite::connect_async_with_config(address, Some(limits), false)
            .await
            .map_err(|e| format!("cannot talk to the browser: {e}"))?;
        Ok(Self {
            ws,
            next: 0,
            early: Default::default(),
            errors: Vec::new(),
        })
    }

    pub(crate) async fn call(&mut self, session: Option<&str>, method: &str, params: Value) -> Result<Value, String> {
        // One step that never answers says which it was, long before the whole of it gives up.
        tokio::time::timeout(Duration::from_secs(20), self.answer(session, method, params))
            .await
            .unwrap_or_else(|_| Err(format!("the browser never answered {method}")))
    }

    async fn answer(&mut self, session: Option<&str>, method: &str, params: Value) -> Result<Value, String> {
        let id = self.post(session, method, params).await?;
        self.answered(id).await
    }

    /// Asks for something, and goes on: `answered` waits for it.
    async fn post(&mut self, session: Option<&str>, method: &str, params: Value) -> Result<u64, String> {
        self.next += 1;
        let mut request = json!({"id": self.next, "method": method, "params": params});
        if let Some(session) = session {
            request["sessionId"] = session.into();
        }
        self.ws.send(Message::text(request.to_string())).await.map_err(gone)?;
        Ok(self.next)
    }

    async fn answered(&mut self, id: u64) -> Result<Value, String> {
        let mut answer = loop {
            if let Some(answer) = self.early.remove(&id) {
                break answer;
            }
            let message = self.ws.next().await.ok_or("the browser went away")?.map_err(gone)?;
            let Message::Text(text) = message else { continue };
            let message: Value = serde_json::from_str(&text).unwrap_or_default();
            if message["method"] == "Runtime.exceptionThrown" && self.errors.len() < 20 {
                let details = &message["params"]["exceptionDetails"];
                let what = details["exception"]["description"]
                    .as_str()
                    .or(details["text"].as_str());
                self.errors
                    .extend(what.and_then(|what| what.lines().next()).map(str::to_owned));
            }
            if let Some(id) = message["id"].as_u64() {
                self.early.insert(id, message);
            }
        };
        match answer["error"]["message"].as_str() {
            Some(error) => Err(error.to_owned()),
            None => Ok(answer["result"].take()),
        }
    }

    /// A picture of the page as it is now. The browser draws only the page in front, and now and then
    /// it loses the request while the page comes up: asked again, it answers.
    pub(crate) async fn picture(&mut self, session: &str) -> Result<Value, String> {
        self.pictured(session, Value::Null).await
    }

    /// The same, of a part of the page or at another scale (`clip`).
    pub(crate) async fn pictured(&mut self, session: &str, clip: Value) -> Result<Value, String> {
        for wait in [2, 6, 12] {
            let mut asked = json!({"format": "png", "optimizeForSpeed": true});
            if clip.is_object() {
                asked["clip"] = clip.clone();
            }
            let shot = self.answer(Some(session), "Page.captureScreenshot", asked);
            if let Ok(shot) = tokio::time::timeout(Duration::from_secs(wait), shot).await {
                return shot;
            }
            self.call(Some(session), "Page.bringToFront", json!({})).await?;
        }
        Err("the browser gave no picture".into())
    }

    /// Runs script in a page and gives what it answers.
    pub(crate) async fn run(&mut self, session: &str, script: String) -> Result<Value, String> {
        let asked = json!({"expression": script, "awaitPromise": true, "returnByValue": true});
        value_of(self.call(Some(session), "Runtime.evaluate", asked).await?)
    }

    /// The same, not waiting for it: `ran` does. Another page goes on meanwhile.
    pub(crate) async fn start(&mut self, session: &str, script: String) -> Result<u64, String> {
        let asked = json!({"expression": script, "awaitPromise": true, "returnByValue": true});
        self.post(Some(session), "Runtime.evaluate", asked).await
    }

    pub(crate) async fn ran(&mut self, id: u64) -> Result<Value, String> {
        let answer = tokio::time::timeout(Duration::from_secs(20), self.answered(id)).await;
        value_of(answer.map_err(|_| "the browser never answered")??)
    }

    /// A page of its own. One with a size is a stinger's: drawn see-through, its clock ours.
    pub(crate) async fn open(&mut self, page: Page<'_>) -> Result<String, String> {
        let (size, scripts): (_, &[&str]) = match page {
            Page::Stinger(_, size) => (Some(size), &[CLOCK]),
            Page::Address(_, size, scripts) => (Some(size), scripts),
            Page::File(_) => (None, &[]),
        };
        let target = self
            .call(None, "Target.createTarget", json!({"url": "about:blank"}))
            .await?;
        let attached = json!({"targetId": target["targetId"], "flatten": true});
        let session = self.call(None, "Target.attachToTarget", attached).await?["sessionId"]
            .as_str()
            .ok_or("the browser opened no page")?
            .to_owned();
        let tab = Some(session.as_str());
        self.call(tab, "Page.enable", json!({})).await?;
        self.call(tab, "Runtime.enable", json!({})).await?;
        if let Some((width, height)) = size {
            let metrics = json!({"width": width, "height": height, "deviceScaleFactor": 1, "mobile": false});
            self.call(tab, "Emulation.setDeviceMetricsOverride", metrics).await?;
            let clear = json!({"color": crate::overlay_shot::backdrop("transparent")});
            self.call(tab, "Emulation.setDefaultBackgroundColorOverride", clear)
                .await?;
        }
        for script in scripts {
            let script = json!({"source": script});
            self.call(tab, "Page.addScriptToEvaluateOnNewDocument", script).await?;
        }
        let address = match page {
            Page::File(file) => file_address(file),
            Page::Address(address, ..) => address.to_owned(),
            Page::Stinger(..) => "about:blank".into(),
        };
        let went = self.call(tab, "Page.navigate", json!({"url": address})).await?;
        if let Some(error) = went["errorText"].as_str().filter(|e| !e.is_empty()) {
            return Err(format!("the page did not open: {error}"));
        }
        if let Page::Stinger(html, _) = page {
            // Written into the blank page rather than opened as a file: it can't show this computer's files.
            let write = format!("document.open(); document.write({}); document.close();", json!(html));
            self.run(&session, write).await?;
        }
        if size.is_some() {
            self.call(tab, "Page.bringToFront", json!({})).await?;
        }
        // Loaded once its pictures and fonts are there too. `complete` alone can still be the blank page.
        let script = r#"(document.body && document.readyState === "complete" && document.styleSheets.length + document.scripts.length > 0)
            ? document.fonts.ready.then(() => true) : false"#;
        for _ in 0..200 {
            if self.run(&session, script.into()).await.unwrap_or_default() == true {
                return Ok(session);
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        Err("the page took too long to load".into())
    }
}

fn value_of(mut answer: Value) -> Result<Value, String> {
    let failed = &answer["exceptionDetails"];
    if failed.is_object() {
        let why = failed["exception"]["description"].as_str().or(failed["text"].as_str());
        return Err(why.unwrap_or("error").lines().next().unwrap_or_default().to_owned());
    }
    Ok(answer["result"]["value"].take())
}

/// A file as the browser's address of it.
fn file_address(file: &Path) -> String {
    let path = file.display().to_string().replace('\\', "/");
    let path: String = path
        .bytes()
        .map(|b| match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'/' | b':' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            other => format!("%{other:02X}"),
        })
        .collect();
    format!("file://{}{path}", if path.starts_with('/') { "" } else { "/" })
}

/// How many frames the picture of it shows.
const SHOWN: usize = 9;

pub async fn make(ask: Ask) -> Result<Made, String> {
    let frames = ask.ms * u64::from(ask.fps) / 1000;
    if !(200..=10_000).contains(&ask.ms) || !(10..=60).contains(&ask.fps) || frames < 4 {
        return Err("a stinger is 0.2 to 10 seconds long, at 10 to 60 frames a second".into());
    }
    if !(64..=3840).contains(&ask.width) || !(64..=3840).contains(&ask.height) || ask.width % 2 + ask.height % 2 > 0 {
        return Err("a stinger is 64 to 3840 pixels wide and tall, both even".into());
    }
    let browser = crate::overlay_shot::launch_quick(ask.width, ask.height)?;
    let within = Duration::from_secs(60 + frames);
    let made = tokio::time::timeout(within, draw(&browser.profile, &ask, frames))
        .await
        .unwrap_or_else(|_| Err(format!("{} took too long to draw it", browser.name)));
    browser.close(Duration::ZERO).await;
    made
}

async fn draw(profile: &Path, ask: &Ask, frames: u64) -> Result<Made, String> {
    let encoder: PathBuf = profile.join("encoder.html");
    std::fs::write(&encoder, ENCODER).map_err(|e| e.to_string())?;
    let mut pages = Pages::connect(profile).await?;
    let encoder = pages.open(Page::File(&encoder)).await?;
    let size = json!({"width": ask.width, "height": ask.height, "fps": ask.fps});
    pages.run(&encoder, format!("begin({size})")).await?;
    let page = pages.open(Page::Stinger(&ask.html, (ask.width, ask.height))).await?;
    let tile = 420;
    let mut covered = Vec::with_capacity(frames as usize);
    let mut tiles = Vec::new();
    // While one frame is encoded the next is drawn.
    let mut encoding = None;
    for index in 0..frames {
        let at = index as f64 * 1000. / f64::from(ask.fps);
        pages.run(&page, format!("__frame({at})")).await?;
        let mut shot = pages.picture(&page).await?;
        let Value::String(png) = shot["data"].take() else {
            return Err("the browser gave no picture".into());
        };
        if index * SHOWN as u64 / frames >= tiles.len() as u64 {
            let bytes = STANDARD.decode(&png).map_err(|e| e.to_string())?;
            let (_, w, h, mut rgba) = streamerz_common::picture::decode_scaled(&bytes, 16_000_000, tile)?;
            checkered(&mut rgba, w);
            tiles.push((w, h, rgba));
        }
        if let Some(id) = encoding {
            covered.push(pages.ran(id).await?.as_f64().unwrap_or(0.));
        }
        encoding = Some(pages.start(&encoder, format!("add({index}, \"{png}\")")).await?);
    }
    if let Some(id) = encoding {
        covered.push(pages.ran(id).await?.as_f64().unwrap_or(0.));
    }
    if let Some((file, at, volume)) = &ask.sound {
        let sound = format!("addSound(\"{}\", {at}, {volume}, {})", STANDARD.encode(file), ask.ms);
        pages
            .run(&encoder, sound)
            .await
            .map_err(|e| format!("the sound couldn't be used: {e}"))?;
    }
    let done = pages.run(&encoder, "finish()".into()).await?;
    let _ = pages.call(None, "Browser.close", json!({})).await;
    let clip = clip_of(ask, &done)?;
    let (best, most) = best_cut(&covered, ask.fps);
    let cut_ms = ask.cut_ms.unwrap_or(best).min(ask.ms);
    let at_cut = covered
        .get((cut_ms * u64::from(ask.fps) / 1000) as usize)
        .copied()
        .unwrap_or(0.);
    let (w, h, sheet) = streamerz_common::picture::contact_sheet(&tiles, 3, 8, [24, 24, 27, 255]);
    Ok(Made {
        webm: webm::write(&clip),
        cut_ms,
        covered: if ask.cut_ms.is_some() { at_cut } else { most },
        sheet: streamerz_common::picture::write_png(w, h, &sheet),
        errors: pages.errors,
    })
}

/// Puts a grey pattern behind a see-through picture.
fn checkered(rgba: &mut [u8], width: u32) {
    for (i, pixel) in rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (x, y) = (i as u32 % width, i as u32 / width);
        let back: u32 = if (x / 12 + y / 12) % 2 == 0 { 70 } else { 100 };
        let seen = u32::from(pixel[3]);
        for part in &mut pixel[..3] {
            *part = ((u32::from(*part) * seen + back * (255 - seen)) / 255) as u8;
        }
        pixel[3] = 255;
    }
}

/// What the encoder's page gives back, in order.
pub(crate) fn chunks(value: &Value) -> Result<Vec<webm::Chunk>, String> {
    value
        .as_array()
        .ok_or("the browser encoded nothing")?
        .iter()
        .map(|chunk| {
            Ok(webm::Chunk {
                at_ms: (chunk["at"].as_f64().unwrap_or(0.) / 1000.).round().max(0.) as u64,
                key: chunk["key"] == true,
                data: bytes(&chunk["data"])?,
                alpha: Vec::new(),
            })
        })
        .collect()
}

pub(crate) fn bytes(text: &Value) -> Result<Vec<u8>, String> {
    STANDARD
        .decode(text.as_str().unwrap_or_default())
        .map_err(|e| e.to_string())
}

pub(crate) fn sound_of(done: &Value) -> Result<Option<webm::Sound>, String> {
    let sound = &done["sound"];
    if !sound.is_object() {
        return Ok(None);
    }
    Ok(Some(webm::Sound {
        head: bytes(&sound["head"])?,
        rate: sound["rate"].as_f64().unwrap_or(48_000.),
        channels: sound["channels"].as_u64().unwrap_or(2) as u8,
        chunks: chunks(&sound["chunks"])?,
    }))
}

fn clip_of(ask: &Ask, done: &Value) -> Result<webm::Clip, String> {
    let mut video = chunks(&done["film"])?;
    let mask = chunks(&done["mask"])?;
    if video.is_empty() || video.len() != mask.len() {
        return Err("the browser encoded nothing".into());
    }
    for (picture, mask) in video.iter_mut().zip(mask) {
        picture.alpha = mask.data;
    }
    Ok(webm::Clip {
        width: ask.width,
        height: ask.height,
        fps: ask.fps,
        ms: ask.ms,
        video,
        sound: sound_of(done)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn look(style: &str) -> Look<'_> {
        Look {
            style,
            colours: ["#1e40af", "#38bdf8", "#fff"],
            logo: "",
            text: "Be <right> back",
            ms: 1200,
            width: 640,
            height: 360,
        }
    }

    #[test]
    fn every_look_is_a_whole_page_with_the_words_as_words() {
        for style in styles() {
            let html = page(&look(style)).unwrap();
            assert!(!html.contains("{{"), "{style} leaves a place unfilled");
            assert!(html.contains("<b>Be &lt;right&gt; back</b>") && html.contains("#38bdf8"));
        }
        assert!(page(&look("sparkle")).is_err());
        let mut bad = look("slats");
        bad.colours[1] = "red;}";
        assert!(page(&bad).is_err());
    }

    #[test]
    fn the_scene_changes_in_the_middle_of_the_covered_part() {
        assert_eq!(best_cut(&[0., 0.4, 1., 1., 1., 0.5], 10), (300, 1.));
        assert_eq!(best_cut(&[0., 0.3, 0.8, 0.2], 10), (200, 0.8));
        assert_eq!(best_cut(&[], 60), (0, 0.));
    }

    #[test]
    fn a_folder_with_spaces_opens_as_an_address() {
        assert_eq!(file_address(Path::new("/tmp/a b/x.html")), "file:///tmp/a%20b/x.html");
    }

    /// Draws every look with the browser here and lets ffprobe read them back.
    /// `cargo test stingers_for_real -- --ignored --nocapture`
    #[test]
    #[ignore = "needs a Chromium browser and ffmpeg"]
    fn stingers_for_real() {
        let out = PathBuf::from(std::env::var("STINGER_OUT").unwrap_or_else(|_| "/tmp/stingers".into()));
        std::fs::create_dir_all(&out).unwrap();
        crate::engine::tests::run(async {
            let only = std::env::var("STINGER_STYLE").ok();
            for style in styles().filter(|style| only.as_deref().is_none_or(|only| only == *style)) {
                let from = std::time::Instant::now();
                let ask = Ask {
                    html: page(&Look {
                        width: 1920,
                        height: 1080,
                        ..look(style)
                    })
                    .unwrap(),
                    width: 1920,
                    height: 1080,
                    fps: 60,
                    ms: 1200,
                    sound: std::env::var("STINGER_SOUND")
                        .ok()
                        .map(|f| (std::fs::read(f).unwrap(), 100, 0.8)),
                    cut_ms: None,
                };
                let made = make(ask).await.unwrap();
                println!(
                    "{style}: {} KB, cut {} ms, covered {:.4}, {:?}, {:?}",
                    made.webm.len() / 1024,
                    made.cut_ms,
                    made.covered,
                    made.errors,
                    from.elapsed()
                );
                assert!(made.covered > 0.999 && made.errors.is_empty());
                std::fs::write(out.join(format!("{style}.webm")), made.webm).unwrap();
                std::fs::write(out.join(format!("{style}.png")), made.sheet).unwrap();
            }
        });
    }

    /// A page can't show a file of this computer, and a small one is made as well as a large one.
    /// `cargo test a_page_keeps_to_itself -- --ignored`
    #[test]
    #[ignore = "needs a Chromium browser"]
    fn a_page_keeps_to_itself() {
        let picture = std::env::temp_dir().join(format!("streamerz-private-{}.png", std::process::id()));
        std::fs::write(&picture, streamerz_common::picture::write_png(8, 8, &[255; 8 * 8 * 4])).unwrap();
        crate::engine::tests::run(async {
            let made = make(Ask {
                html: format!(
                    "<style>body{{margin:0;width:100vw;height:100vh;background:url('{}')}}</style>",
                    file_address(&picture)
                ),
                width: 64,
                height: 64,
                fps: 10,
                ms: 500,
                sound: None,
                cut_ms: None,
            });
            assert_eq!(made.await.map(|made| made.covered), Ok(0.));
        });
        let _ = std::fs::remove_file(picture);
    }
}

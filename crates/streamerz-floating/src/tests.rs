use super::*;
use crate::pixels::Area;
use std::borrow::Cow;

fn assets(path: &str) -> Option<Cow<'static, [u8]>> {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/");
    if let Some(name) = path.strip_prefix("brands/") {
        return std::fs::read(format!("{root}icons/{name}")).ok().map(Cow::Owned);
    }
    if path.starts_with("badges/") {
        return std::fs::read(format!("{root}{path}")).ok().map(Cow::Owned);
    }
    let icon = r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><circle cx="12" cy="12" r="9"/></svg>"#;
    Some(Cow::Borrowed(icon.as_bytes()))
}
fn paint(settings: Value) -> Paint {
    let mut paint = Paint::new(assets);
    paint.configure(&json!({"settings": settings, "title": "Floating chat", "lockLabel": "Lock"}));
    paint.resize(400, 480, 1.);
    // A new window is drawn whole once.
    paint.draw();
    paint
}
fn say_hello(paint: &mut Paint, id: &str) {
    let line = json!({"platform": "kick", "user": "Sam", "userId": "u1", "text": "Hello", "msgId": id});
    paint.add(line, Duration::ZERO);
}
fn seen(paint: &Paint, area: Area) -> bool {
    (area.y..area.y + area.h).any(|y| {
        let at = |x: i32| ((y * paint.canvas.w + x) * 4 + 3) as usize;
        (area.x..area.x + area.w).any(|x| paint.canvas.px[at(x)] != 0)
    })
}

#[test]
fn a_locked_window_shows_its_lines_and_nothing_else() {
    let mut paint = paint(json!({"locked": true, "seconds": 300}));
    let frame = paint.draw();
    assert!(
        frame.empty && frame.next.is_none(),
        "a window with nothing in it stayed"
    );
    say_hello(&mut paint, "one");
    let frame = paint.draw();
    assert!(!frame.empty);
    let line = frame.damage[0];
    assert!(line.y > 440 && line.y + line.h == 480, "{line:?}");
    assert!(seen(&paint, line) && !seen(&paint, Area::new(0, 0, 400, line.y)));
    // Unlocked it has its bar, its frame and a panel; locked again none of that is left.
    let mut unlocked = json!({"settings": {"locked": false, "seconds": 300}, "title": "Chat", "lockLabel": "Lock"});
    paint.configure(&unlocked);
    paint.draw();
    assert!(seen(&paint, Area::new(0, 0, 1, 1)) && seen(&paint, Area::new(200, 200, 1, 1)));
    assert_eq!(paint.button(370, 16), Some(Button::Hide));
    unlocked["settings"]["locked"] = true.into();
    paint.configure(&unlocked);
    let frame = paint.draw();
    assert_eq!(frame.damage, [Area::new(0, 0, 400, 480)]);
    assert!(
        !seen(&paint, Area::new(0, 0, 400, line.y)),
        "the bar stayed after locking"
    );
    assert_eq!(paint.button(370, 16), None);
}

#[test]
fn quiet_draws_nothing_and_a_message_draws_only_its_lines() {
    let mut paint = paint(json!({"seconds": 300}));
    say_hello(&mut paint, "one");
    let first = paint.draw().damage[0];
    for _ in 0..5 {
        let frame = paint.draw();
        assert!(frame.damage.is_empty());
        assert!(frame.next.unwrap() > Instant::now() + Duration::from_secs(290));
    }
    say_hello(&mut paint, "two");
    let second = paint.draw().damage;
    assert_eq!(second, [Area::new(0, first.y - first.h, 400, first.h * 2)]);
}

#[test]
fn lines_fade_in_a_few_frames_and_the_window_goes_with_the_last() {
    let mut paint = paint(json!({"seconds": 1}));
    say_hello(&mut paint, "one");
    let (mut frames, mut last) = (0, 256u32);
    let end = Instant::now() + Duration::from_secs(4);
    loop {
        let frame = paint.draw();
        if frame.empty {
            assert!(frame.next.is_none());
            assert_eq!(frame.damage.len(), 1, "what was there has to be cleared");
            break;
        }
        if !frame.damage.is_empty() {
            frames += 1;
            let most = paint
                .canvas
                .px
                .as_chunks::<4>()
                .0
                .iter()
                .map(|p| u32::from(p[3]))
                .max()
                .unwrap();
            assert!(most < last, "a fade goes one way: {most} after {last}");
            last = most;
        }
        assert!(Instant::now() < end, "never went away");
        std::thread::sleep(frame.next.unwrap().saturating_duration_since(Instant::now()));
    }
    assert!((4..=7).contains(&frames), "{frames} frames for one line");
    assert!(!seen(&paint, paint.canvas.area()));
}

#[test]
fn lines_from_before_a_sleep_are_gone_and_moderation_takes_the_right_ones() {
    let mut paint = paint(json!({"seconds": 60}));
    paint.add(
        json!({"platform": "kick", "user": "Sam", "text": "Old"}),
        Duration::from_secs(3600),
    );
    for id in ["one", "two"] {
        say_hello(&mut paint, id);
    }
    let whole = paint.draw().damage[0];
    paint.remove(&json!({"platform": "twitch"}));
    paint.remove(&json!({"platform": "kick", "msgId": "none", "userId": ""}));
    assert!(paint.draw().damage.is_empty());
    paint.remove(&json!({"platform": "kick", "msgId": "one"}));
    assert_eq!(
        paint.draw().damage[0],
        Area::new(0, whole.y, 400, whole.h / 2),
        "only the older of two"
    );
    paint.remove(&json!({"platform": "kick", "userId": "u1"}));
    assert!(paint.draw().empty);
}

#[test]
fn a_flood_keeps_what_fits() {
    for look in ["default", "compact", "bubble"] {
        let mut paint = paint(json!({"seconds": 300, "look": look, "newestFirst": look == "compact"}));
        for n in 0..5000 {
            say_hello(&mut paint, &n.to_string());
        }
        let frame = paint.draw();
        assert!(!frame.empty && seen(&paint, Area::new(200, 20, 1, 60)), "{look}");
    }
}

#[test]
fn every_kind_of_line_is_drawn_at_any_width_and_scale() {
    let line = json!({"platform": "twitch", "time": "18:25", "user": "a_very_long_name_that_goes_on_and_on_for_ever", "color": "#0000aa",
        "tag": "First message", "accent": "#53fc18", "event": "Gifted 5 subs", "icon": "gift", "cost": 500, "costIcon": "gem",
        "reply": {"user": "Ana", "text": "is it live yet? I thought it was at eight today"},
        "sourceChannel": {"name": "Another channel with a long name"},
        "badges": [{"url": "", "icon": "gem"}, {"art": "kick-vip"}, {"url": "https://x/none.png"}],
        "parts": [{"t": "@ana, look at this שלום עולם 日本語の長い文章はどこでも折り返せます。"}, {"e": "Kappa", "u": "https://x"}, {"e": "Cheer", "bits": 100, "color": "#f00000"}, {"t": " wwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwww"}],
        "files": {"https://x": null, "https://x/none.png": null}});
    for look in ["default", "compact", "bubble"] {
        for (width, scale) in [(160, 1.), (400, 1.), (600, 1.5), (3200, 2.)] {
            let mut paint = Paint::new(assets);
            let settings = json!({"look": look, "timestamps": true, "avatars": true, "opacity": 40, "locked": false});
            paint.configure(&json!({"settings": settings, "me": ["Ana"], "samples": [line]}));
            paint.resize(width, 900, scale);
            assert!(!paint.draw().empty);
            paint.add(line.clone(), Duration::ZERO);
            paint.draw();
            // The files that never came leave their names.
            paint.files(&json!({"https://x": "/none"}));
            assert_eq!(paint.draw().damage.len(), 1);
        }
    }
}

#[test]
fn a_damaged_picture_leaves_its_name_and_a_good_one_takes_its_place() {
    let folder = std::env::temp_dir().join(format!("streamerz-floating-damaged-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let (good, cut) = (folder.join("good.png"), folder.join("cut.png"));
    let red = image::RgbaImage::from_pixel(28, 28, image::Rgba([255, 0, 0, 255]));
    red.save_with_format(&good, image::ImageFormat::Png).unwrap();
    let whole = std::fs::read(&good).unwrap();
    std::fs::write(&cut, &whole[..whole.len() / 2]).unwrap();
    let reds = |file: &std::path::Path| {
        let mut paint = paint(json!({"seconds": 300}));
        let line = json!({"platform": "twitch", "user": "Sam", "parts": [{"e": "Wave", "u": "https://w"}], "files": {"https://w": null}});
        paint.add(line, Duration::ZERO);
        assert!(!paint.draw().empty);
        paint.files(&json!({"https://w": file}));
        assert!(!paint.draw().empty);
        paint.canvas.px.chunks(4).filter(|px| *px == [0, 0, 255, 255]).count()
    };
    assert!(reds(&good) > 300);
    assert_eq!(reds(&cut), 0);
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn a_moving_emote_draws_its_own_pixels_only() {
    let folder = std::env::temp_dir().join(format!("streamerz-floating-emote-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("emote.gif");
    let mut out = Vec::new();
    let mut encoder = image::codecs::gif::GifEncoder::new(&mut out);
    for n in 0..3u8 {
        let frame = image::RgbaImage::from_pixel(28, 28, image::Rgba([n * 100, 200, 30, 255]));
        let delay = image::Delay::from_numer_denom_ms(50, 1);
        encoder
            .encode_frame(image::Frame::from_parts(frame, 0, 0, delay))
            .unwrap();
    }
    drop(encoder);
    std::fs::write(&path, out).unwrap();
    let line = json!({"platform": "twitch", "user": "Sam", "parts": [{"t": "hi "}, {"e": "Wave", "u": "https://w"}], "files": {"https://w": path}});
    let play = |still: bool, locked: bool, look: &str| {
        let mut paint = Paint::new(assets);
        paint.configure(&json!({"settings": {"seconds": 300, "locked": locked, "look": look}, "still": still}));
        paint.resize(400, 480, 1.);
        paint.add(line.clone(), Duration::ZERO);
        paint.draw();
        let end = Instant::now() + Duration::from_millis(400);
        let mut frames = 0;
        loop {
            let next = paint.draw();
            for part in &next.damage {
                assert!(part.w <= 30 && part.h <= 30, "{part:?}");
                let at = ((part.y + part.h / 2) * 400 + part.x + part.w / 2) as usize * 4;
                assert_eq!(paint.canvas.px[at + 3], 255);
                frames += 1;
            }
            match next.next.filter(|at| *at < end) {
                Some(at) => std::thread::sleep(at.saturating_duration_since(Instant::now())),
                None => return frames,
            }
        }
    };
    assert!((5..=9).contains(&play(false, true, "default")));
    assert!((5..=9).contains(&play(false, false, "bubble")));
    assert_eq!(play(true, true, "default"), 0);
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn the_window_stays_on_a_smaller_screen() {
    let place = |x, y, w, h| Place { x, y, w, h };
    let mut p = place(2500, 1600, 800, 600);
    p.fit((640, 480));
    assert_eq!(p, place(0, 0, 640, 480));
    let mut p = place(CENTER, CENTER, 400, 480);
    p.fit((1920, 1080));
    assert_eq!((p.x, p.y), (760, 300));
}

#[test]
fn dragging_moves_it_to_the_edges_and_pulling_keeps_the_other_side() {
    let start = Place {
        x: 100,
        y: 100,
        w: 400,
        h: 300,
    };
    let screen = (1920, 1080);
    let after = |hold, by| {
        let p = dragged(start, hold, by, screen);
        (p.x, p.y, p.w, p.h)
    };
    assert_eq!(after(Hold::Move, (50, 40)), (150, 140, 400, 300));
    assert_eq!(
        after(Hold::Move, (-93, 2000)),
        (0, 780, 400, 300),
        "near an edge it goes to it"
    );
    assert_eq!(after(Hold::Pull(1, 1), (50, -50)), (100, 100, 450, 250));
    assert_eq!(after(Hold::Pull(-1, -1), (-500, 20)), (0, 120, 500, 280));
    assert_eq!(
        after(Hold::Pull(-1, 0), (900, 0)),
        (340, 100, 160, 300),
        "no smaller than it can be read"
    );
    assert_eq!(after(Hold::Pull(1, 0), (9000, 0)), (100, 100, 1600, 300));
}

#[test]
fn a_preview_leaves_the_form_alone_and_dodges_the_mouse() {
    let mut chat = Chat::new(assets).unwrap();
    chat.bounds = (1536, 864);
    let mut ask = json!({"editing": true, "title": "Chat", "lockLabel": "Lock", "page": {"url": "about:blank"},
        "settings": {"content": "web", "locked": false, "x": 500, "y": 200, "width": 700, "height": 300}});
    chat.command(ask.clone());
    assert!(!chat.through() && chat.page["locked"] == true);
    let frame = chat.frame();
    assert!(!frame.empty && chat.paint.canvas.px.iter().skip(3).step_by(4).all(|alpha| *alpha == 1));
    // Clear of a form in the middle, on either side.
    assert_eq!((chat.place.x, chat.place.w), (0, 478));
    let touch = |chat: &mut Chat| chat.pointer((10, 10), (10., 10.), None);
    touch(&mut chat);
    chat.frame();
    assert_eq!(chat.place.x, 0, "a word from the place it left sent it away");
    chat.side.1 = Some(Instant::now() - SETTLE * 2);
    chat.pointer((900, 10), (900., 10.), None);
    chat.frame();
    assert_eq!(chat.place.x, 0, "a mouse that isn't over it sent it away");
    touch(&mut chat);
    touch(&mut chat);
    chat.frame();
    assert_eq!(chat.place.x, 1536 - 478, "it stays, or came back at once");
    // The form of another window: on the other side, at its own height.
    ask["editing"] = "aside".into();
    chat.command(ask.clone());
    chat.frame();
    assert_eq!((chat.place.x, chat.place.y), (1536 - 478, 200));
    // The form is closed: where it was, and how.
    ask["editing"] = false.into();
    chat.command(ask);
    chat.frame();
    assert_eq!((chat.place.x, chat.place.y, chat.place.w), (500, 200, 700));
    assert!(!chat.locked && chat.page.is_null() || chat.page["locked"] == false);
}

#[test]
fn a_page_is_told_the_look_once_and_an_overlay_keeps_its_own() {
    let page = json!({"transparent": true, "onlyMessages": true, "locked": true, "chat": "twitch", "css": "a{}", "opacity": 50});
    let script = backdrop::script(&page);
    assert!(script.contains(r#""clear":true"#) && script.contains(r#""opacity":0.5"#) && script.contains("a{}"));
    let mut other = page.clone();
    other["css"] = "b{}".into();
    assert!(!backdrop::changed(&page, &other), "a new look loads the page again");
    other["locked"] = false.into();
    assert!(backdrop::changed(&page, &other));
    other["overlay"] = true.into();
    assert!(backdrop::script(&other).contains(r#""clear":false"#));
}

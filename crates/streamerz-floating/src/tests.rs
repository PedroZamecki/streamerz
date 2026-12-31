use super::*;
use crate::pixels::Area;
use std::borrow::Cow;
use streamerz_common::design::Part;

#[path = "../../../assets/lucide.rs"]
mod lucide;
static ICONS: streamerz_common::pack::Pack = streamerz_common::pack::Pack(include_bytes!("../../../assets/icons.pack"));

fn assets(path: &str) -> Option<Cow<'static, [u8]>> {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/");
    if let Some(name) = path.strip_prefix("brands/") {
        return std::fs::read(format!("{root}icons/{name}")).ok().map(Cow::Owned);
    }
    if path.starts_with("badges/") {
        return std::fs::read(format!("{root}{path}")).ok().map(Cow::Owned);
    }
    // The icons of the app itself, so a name it doesn't have fails here.
    let name = path.strip_prefix("icons/")?.strip_suffix(".svg")?;
    let icon = match lucide::ICONS.iter().find(|(own, _)| *own == name) {
        Some((_, body)) => format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">{body}</svg>"#
        )
        .into_bytes(),
        None => ICONS.get(name).unwrap_or_else(|| panic!("no icon called {name}")),
    };
    Some(Cow::Owned(icon))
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
    let start = Instant::now();
    let expires = start + Duration::from_secs(1);
    let mut now = start;
    loop {
        let frame = paint.draw_at_age(now, now - start);
        if frame.empty {
            assert_eq!(now, expires);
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
        // Wake just past each deadline. A busy test runner can sleep through several steps.
        let next = frame.next.unwrap();
        assert!(next > now && next <= expires);
        now = (next + Duration::from_millis(1)).min(expires);
    }
    assert_eq!(frames, 7, "one full frame and six fade steps");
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
fn a_shared_chat_line_wears_its_channels_picture_with_the_logo_on_it() {
    let folder = std::env::temp_dir().join(format!("streamerz-floating-shared-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join("face.png");
    let red = image::RgbaImage::from_pixel(64, 64, image::Rgba([255, 0, 0, 255]));
    red.save(&file).unwrap();
    let count = |paint: &Paint, want: [u8; 4]| paint.canvas.px.chunks(4).filter(|px| *px == want).count();
    let (red, purple) = ([0, 0, 255, 255], [0xff, 0x46, 0x91, 255]);
    for hide in [false, true] {
        let mut paint = paint(json!({"seconds": 300, "design": {"platform": {"hide": hide}}}));
        let line = json!({"platform": "twitch", "user": "Sam", "text": "hi", "files": {"channel:twitch:id:42": null},
            "sourceChannel": {"id": "42", "name": "A channel with a long name", "avatar": "channel:twitch:id:42"}});
        paint.add(line, Duration::ZERO);
        assert!(!paint.draw().empty);
        assert_eq!(count(&paint, red), 0);
        // Looked up after the line came: it takes its place there.
        paint.files(&json!({"channel:twitch:id:42": file}));
        paint.draw();
        assert!(count(&paint, red) > 80, "{}", count(&paint, red));
        assert!(count(&paint, purple) > 5, "{}", count(&paint, purple));
    }
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn lines_and_paragraphs_that_end_inside_a_message_are_drawn_as_spaces() {
    // Text read in both directions with these in it ended the window.
    for text in [
        "\u{5d0}\u{2029}b",
        "b\u{1d}\u{5d0}",
        "a\u{85}\u{5d0}",
        "\u{5d0}\r\nb",
        "\u{2029}",
    ] {
        let mut paint = paint(json!({"seconds": 300}));
        paint.add(
            json!({"platform": "kick", "user": text, "text": text, "reply": {"user": text, "text": text}, "tag": text}),
            Duration::ZERO,
        );
        assert!(!paint.draw().empty, "{text:?}");
    }
}

#[test]
fn what_ended_the_window_before_is_left_out() {
    let folder = std::env::temp_dir().join(format!("streamerz-floating-avoid-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join("bad.png");
    let red = image::RgbaImage::from_pixel(28, 28, image::Rgba([255, 0, 0, 255]));
    red.save(&file).unwrap();
    let reds = |avoid: Value| {
        crate::last::configure(&json!({"avoid": avoid}));
        let mut paint = paint(json!({"seconds": 300}));
        paint.add(json!({"platform": "kick", "user": "Sam", "parts": [{"e": "Wave", "u": "https://w"}], "files": {"https://w": file}}), Duration::ZERO);
        assert!(!paint.draw().empty);
        paint.canvas.px.chunks(4).filter(|px| *px == [0, 0, 255, 255]).count()
    };
    assert!(reds(json!([])) > 300);
    assert_eq!(reds(json!(["picture bad.png"])), 0);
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
    let start = |still: bool, locked: bool, look: &str| {
        let mut paint = Paint::new(assets);
        paint.configure(&json!({"settings": {"seconds": 300, "locked": locked, "look": look}, "still": still}));
        paint.resize(400, 480, 1.);
        paint.add(line.clone(), Duration::ZERO);
        paint.draw();
        paint
    };
    // Until it moved a few times, however long a busy computer takes: only being too fast is wrong.
    for (locked, look) in [(true, "default"), (false, "bubble")] {
        let mut paint = start(false, locked, look);
        let began = Instant::now();
        let mut frames = 0u32;
        while frames < 7 {
            let next = paint.draw();
            for part in &next.damage {
                assert!(part.w <= 30 && part.h <= 30, "{part:?}");
                let at = ((part.y + part.h / 2) * 400 + part.x + part.w / 2) as usize * 4;
                assert_eq!(paint.canvas.px[at + 3], 255);
                frames += 1;
            }
            assert!(began.elapsed() < Duration::from_secs(20), "{look}: {frames} in 20 s");
            let at = next.next.expect("a moving emote asks for its next picture");
            std::thread::sleep(at.saturating_duration_since(Instant::now()));
        }
        let took = began.elapsed();
        assert!(took >= Duration::from_millis(250), "{look}: {frames} in {took:?}");
    }
    let mut still = start(true, true, "default");
    std::thread::sleep(Duration::from_millis(120));
    assert!(still.draw().damage.is_empty());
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
    assert_eq!(after(Hold::Move(false), (50, 40)), (150, 140, 400, 300));
    assert_eq!(
        after(Hold::Move(false), (-93, 2000)),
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

/// A window with a message in it and the tools open.
fn styling(look: &str, part: Option<Part>) -> Paint {
    let mut settings = json!({"locked": false, "timestamps": true});
    for (key, value) in streamerz_common::design::along(look).as_object().unwrap() {
        settings[key] = value.clone();
    }
    let mut paint = Paint::new(assets);
    let sample = json!({"platform": "kick", "user": "Streamerz", "text": "Hello"});
    paint.configure(&json!({"settings": settings, "title": "Floating chat", "words": {}, "samples": [sample]}));
    paint.resize(460, 700, 1.);
    say_hello(&mut paint, "one");
    paint.edit.show(part);
    paint.draw();
    paint
}
fn press(paint: &mut Paint, tip: &str) {
    let at = paint.edit.find(tip).unwrap_or_else(|| panic!("no tool called {tip}"));
    paint.press(at);
    paint.edit.release();
    paint.draw();
}

#[test]
fn whatever_the_tools_do_can_be_saved_and_drawn() {
    use streamerz_common::design::{check, Design, LOOKS};
    let parts = [
        Part::Time,
        Part::Platform,
        Part::Avatar,
        Part::Badges,
        Part::Name,
        Part::Message,
        Part::Event,
        Part::Reply,
        Part::Emotes,
        Part::Row,
        Part::Title,
    ];
    // One look for each way of placing things, and the two with a window of their own.
    let looks = LOOKS
        .into_iter()
        .filter(|look| ["default", "columns", "cards", "retro", "desk"].contains(look));
    std::thread::scope(|scope| {
        for look in looks {
            scope.spawn(move || {
                for part in std::iter::once(None).chain(parts.map(Some)) {
                    let mut paint = styling(look, part);
                    let tools = paint.edit.all();
                    assert!(tools.len() > 5, "{look} {part:?}");
                    for at in tools {
                        paint.edit.show(part);
                        paint.draw();
                        paint.press(at);
                        paint.edit.release();
                        paint.draw();
                        // And the last of what it opened: a colour, a font, a side.
                        if let Some(at) = paint.edit.all().last().copied() {
                            paint.press(at);
                            paint.pull((at.0 + 40, at.1));
                            paint.edit.release();
                        }
                        let now = paint.looks();
                        check(&now["design"]).unwrap_or_else(|error| panic!("{look} {part:?}: {error} in {now}"));
                        let kept = Design::of(now["look"].as_str().unwrap(), &now["design"]);
                        assert_eq!(kept, paint.style.design, "{now}");
                    }
                }
            });
        }
    });
}

#[test]
fn the_tools_fill_every_line_at_any_size_and_stay_put_while_a_number_is_counted() {
    let languages = [
        words(include_str!("../../../assets/locales/en_US.json")),
        words(include_str!("../../../assets/locales/pt_BR.json")),
    ];
    let parts = [
        None,
        Some(Part::Name),
        Some(Part::Row),
        Some(Part::Emotes),
        Some(Part::Avatar),
        Some(Part::Time),
    ];
    std::thread::scope(|scope| {
        for words in &languages {
            for part in parts {
                scope.spawn(move || {
                    let mut paint = styling("cards", part);
                    paint
                        .edit
                        .configure(Some(words), &json!({"look": "cards", "textSize": 16, "opacity": 90}));
                    for (wide, scale) in [
                        (400, 1.),
                        (470, 1.),
                        (560, 1.),
                        (700, 1.),
                        (900, 1.),
                        (1600, 1.),
                        (600, 1.5),
                        (1100, 2.),
                    ] {
                        paint.resize(wide, 900, scale);
                        paint.edit.show(part);
                        paint.draw();
                        paint.draw();
                        let all = paint.edit.places();
                        let side = (8. * scale).round() as i32;
                        let mut lines: Vec<i32> = all.iter().map(|(area, _)| area.y).collect();
                        lines.sort_unstable();
                        lines.dedup();
                        for y in &lines {
                            let line: Vec<Area> =
                                all.iter().map(|(area, _)| *area).filter(|area| area.y == *y).collect();
                            let (first, last) = (line.iter().map(|a| a.x).min(), line.iter().map(|a| a.x + a.w).max());
                            let ends = (first.unwrap(), last.unwrap());
                            assert_eq!(ends, (side, wide - side), "{part:?} {wide} {y}: a line with a gap");
                            for (n, a) in line.iter().enumerate() {
                                assert!(
                                    a.w >= (24. * scale) as i32,
                                    "{part:?} {wide}: a tool too small to press"
                                );
                                assert!(
                                    line[..n].iter().all(|b| a.meet(*b).is_empty()),
                                    "{part:?} {wide}: one over another"
                                );
                            }
                        }
                        assert!(
                            paint.edit.tall <= (220. * scale) as i32,
                            "{part:?} {wide}: {} tall",
                            paint.edit.tall
                        );
                        // From one figure to two, nothing goes anywhere.
                        if let Some((at, _)) = all
                            .iter()
                            .find(|(_, act)| act.starts_with("Step") && act.ends_with("1)"))
                        {
                            let at = (at.x + at.w / 2, at.y + at.h / 2);
                            let before: Vec<Area> = all.iter().map(|(area, _)| *area).collect();
                            for _ in 0..12 {
                                paint.press(at);
                                paint.edit.release();
                                paint.draw();
                            }
                            let after: Vec<Area> = paint.edit.places().iter().map(|(area, _)| *area).collect();
                            assert_eq!(before, after, "{part:?} {wide}");
                        }
                    }
                });
            }
        }
    });
}

#[test]
fn a_change_is_undone_done_again_and_taken_back_whole() {
    let mut paint = styling("default", Some(Part::Name));
    let before = paint.looks();
    press(&mut paint, "italic");
    let slanted = paint.looks();
    assert_eq!(slanted["design"], json!({"name": {"italic": true}}));
    press(&mut paint, "undo");
    assert_eq!(paint.looks(), before);
    press(&mut paint, "redo");
    assert_eq!(paint.looks(), slanted);
    // A test message isn't a change.
    press(&mut paint, "test");
    assert!(std::mem::take(&mut paint.edit.test));
    press(&mut paint, "flow");
    assert!(paint.edit.flow);
    assert_eq!(paint.looks(), slanted);
    // On and off again is nothing to keep.
    press(&mut paint, "italic");
    assert_eq!(paint.looks()["design"], json!({"name": {"italic": false}}));
    press(&mut paint, "reset");
    assert_eq!(paint.looks()["design"], json!({}));
}

#[test]
fn the_names_column_follows_the_pointer_and_a_press_picks_what_is_there() {
    let mut paint = styling("columns", None);
    let (y, art) = paint.first();
    let ((edge, left, wide), spots) = (art.split.unwrap(), art.spots.clone());
    assert!(paint.splits((edge + 40, y + 4)).is_none());
    // A fast hand is far from the edge by the first move.
    let held = paint.splits((edge, y + 4)).unwrap();
    let half = (left + wide / 2.) as i32;
    paint.split((half, y + 4), held, true);
    assert_eq!(paint.looks()["design"]["nameWidth"], 50);
    // As far as it may go, and one undo takes the whole pull back.
    paint.split((4000, y + 4), held, false);
    assert_eq!(paint.looks()["design"]["nameWidth"], 80);
    paint.draw();
    press(&mut paint, "undo");
    assert_eq!(paint.looks()["design"], json!({}));

    let (_, name) = spots.iter().find(|(part, _)| *part == Part::Name).unwrap();
    let shown = paint.first().0;
    paint.pick((name.x + name.w / 2, shown + name.y + name.h / 2), false);
    assert_eq!(paint.edit.picked(), Some(Part::Name));
    // Beside every message: first a list goes, then the tools.
    paint.pick((300, shown - 40), true);
    assert_eq!(paint.edit.picked(), Some(Part::Name));
    paint.pick((300, shown - 40), false);
    assert!(!paint.edit.open);
}

#[test]
fn lines_stay_while_they_are_being_styled_and_settings_from_before_are_not_put_back() {
    let mut paint = styling("default", Some(Part::Name));
    press(&mut paint, "italic");
    paint.edit.turn += 1;
    // The core answers an older turn: what was just changed stays.
    let mut late = json!({"settings": {"locked": false, "look": "default", "design": {}}, "turn": 0, "title": "Chat"});
    paint.told(&mut late);
    paint.configure(&late);
    assert_eq!(paint.looks()["design"], json!({"name": {"italic": true}}));
}

#[test]
fn a_link_gets_its_card_and_a_picture_that_never_comes_gives_its_place_up() {
    let mut paint = paint(json!({}));
    let url = "https://pictures.test/wave.png";
    paint.add(
        json!({"platform": "kick", "user": "Sam", "text": "Wave https://youtu.be/dQw4w9WgXcQ", "msgId": "one",
            "parts": [{"e": "Wave", "u": url}, {"t": "https://youtu.be/dQw4w9WgXcQ"}], "files": {(url): null}}),
        Duration::ZERO,
    );
    paint.draw();
    let high = |paint: &Paint| paint.first().1.canvas.h;
    let bare = high(&paint);
    let card = |state: &str| {
        json!({"platform": "kick", "msgId": "one", "links": [{"url": "https://youtu.be/dQw4w9WgXcQ", "site": "youtube",
            "siteName": "YouTube", "state": state, "title": if state == "ready" { "A film" } else { "" }}]})
    };
    paint.links(&card("pending"));
    paint.draw();
    let waiting = high(&paint);
    assert!(waiting > bare);
    // Nothing moves when it is known.
    paint.links(&card("ready"));
    paint.draw();
    assert_eq!(high(&paint), waiting);
    // Its name takes the place of a picture that was given up, as low as the words.
    paint.files(&json!({(url): false}));
    paint.draw();
    assert!(high(&paint) < waiting && high(&paint) > bare);
}

/// What the tools say in a language.
fn words(locale: &str) -> Value {
    let all = serde_json::from_str::<Value>(locale).unwrap();
    let all = all["strings"].as_object().or(all.as_object()).unwrap();
    let style = |(key, value): (&String, &Value)| Some((key.strip_prefix("style.")?.to_owned(), value.clone()));
    all.iter().filter_map(style).collect::<serde_json::Map<_, _>>().into()
}

/// Pictures of every look and of the tools, to look at: `SHOW=/tmp/looks cargo test -p streamerz-floating -- --ignored`.
#[test]
#[ignore]
fn show() {
    let Some(folder) = std::env::var_os("SHOW").map(std::path::PathBuf::from) else {
        return;
    };
    std::fs::create_dir_all(&folder).unwrap();
    let pt = words(include_str!("../../../assets/locales/pt_BR.json"));
    let words = words(include_str!("../../../assets/locales/en_US.json"));
    let lines = [
        json!({"platform": "twitch", "time": "18:25", "user": "Ana", "color": "#ff7f50", "text": "Is that the new boss? It looks huge", "badges": [{"art": "kick-vip"}]}),
        json!({"platform": "tiktok", "time": "18:25", "user": "luz_e_som", "color": "#53fc18", "event": "Sent a rose", "icon": "gift", "accent": "#53fc18", "cost": 5, "costIcon": "gem"}),
        json!({"platform": "kick", "time": "18:26", "user": "a_rather_long_name_here", "color": "#0000aa", "reply": {"user": "Ana", "text": "Is that the new boss? It looks huge"},
            "badges": [{"text": "Zong", "back": "#b43a1c", "url": "https://later"}, {"text": "Host", "back": "#202021", "after": true}],
            "parts": [{"t": "@Ana it is, and nobody has beaten it yet, so this will take a while"}, {"e": "Wave", "u": "https://later", "w": 1.6}, {"e": "Gone", "u": "https://gone"}],
            "files": {"https://later": null, "https://gone": false}, "avatar": "https://later"}),
        json!({"platform": "twitch", "time": "18:26", "user": "guest", "color": "#53fc18", "text": "hello from another channel", "badges": [{"art": "kick-vip"}],
            "sourceChannel": {"id": "42", "name": "Partner", "avatar": "channel:face"}, "files": {"channel:face": std::env::var("FACE").ok()}}),
        json!({"platform": "youtube", "time": "18:26", "user": "Sam", "text": "https://youtu.be/dQw4w9WgXcQ",
            "links": [{"site": "youtube", "siteName": "YouTube", "title": "Never Gonna Give You Up", "by": "Rick Astley", "thumb": "https://later", "duration": 212}]}),
    ];
    let save = |paint: &Paint, name: String| std::fs::write(folder.join(name), paint.canvas.png()).unwrap();
    let settings = |look: &str| {
        let mut all = json!({"locked": false, "timestamps": true, "textSize": 16});
        for (key, value) in streamerz_common::design::along(look).as_object().unwrap() {
            all[key] = value.clone();
        }
        all
    };
    let open = |settings: Value, h: i32| {
        let mut paint = Paint::new(assets);
        paint.configure(&json!({"settings": settings, "title": "Floating chat", "lockLabel": "Lock", "me": ["Ana"], "words": words, "samples": lines}));
        paint.resize(420, h, 1.);
        for line in &lines {
            paint.add(line.clone(), Duration::ZERO);
        }
        paint.draw();
        paint
    };
    for look in streamerz_common::design::LOOKS {
        save(&open(settings(look), 520), format!("look-{look}.png"));
    }
    for (name, part) in [
        ("all", None),
        ("name", Some(Part::Name)),
        ("row", Some(Part::Row)),
        ("time", Some(Part::Time)),
        ("message", Some(Part::Message)),
    ] {
        let mut paint = open(settings("columns"), 640);
        paint.edit.show(part);
        paint.draw();
        paint.draw();
        save(&paint, format!("tools-{name}.png"));
    }
    for (name, part) in [
        ("all", None),
        ("name", Some(Part::Name)),
        ("row", Some(Part::Row)),
        ("emotes", Some(Part::Emotes)),
    ] {
        for (language, words) in [("en", &words), ("pt", &pt)] {
            for wide in [400, 560, 760, 1000, 1400] {
                let mut paint = Paint::new(assets);
                paint.configure(&json!({"settings": settings("columns"), "title": "Floating chat", "lockLabel": "Lock", "words": words, "samples": lines}));
                paint.resize(wide, 440, 1.);
                paint.edit.show(part);
                paint.draw();
                paint.draw();
                save(&paint, format!("wide-{name}-{language}-{wide}.png"));
            }
        }
    }
    for (name, tip) in [
        ("looks", "look"),
        ("fonts", "font"),
        ("colors", "color"),
        ("parts", "part"),
    ] {
        let mut paint = open(settings("cards"), 760);
        paint.edit.show(Some(Part::Name));
        paint.draw();
        paint.draw();
        let at = paint.edit.find(tip).unwrap();
        paint.press(at);
        paint.draw();
        save(&paint, format!("open-{name}.png"));
        paint.resize(1000, 500, 1.);
        paint.edit.show(Some(Part::Name));
        paint.draw();
        paint.draw();
        paint.press(paint.edit.find(tip).unwrap());
        paint.draw();
        save(&paint, format!("open-wide-{name}.png"));
    }
}

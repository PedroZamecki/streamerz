//! Messages nobody wrote, to try a window with: its own button, the form in the list, or an assistant. Only that
//! window shows them: they reach no chat, no action and no other window.
use super::*;
use crate::core::overlay_test::{made_up, EVENTS};
use crate::engine::chatlog::{alert_kind, alert_value, event_line, platform_name};

/// The most at once, and the longest between two of them.
pub(super) const MOST: usize = 50;
const APART: u64 = 10_000;
/// One after another while the window's button is on.
pub(super) const PACE: Duration = Duration::from_millis(1800);

pub(super) const ROLES: [&str; 5] = ["viewer", "subscriber", "vip", "moderator", "broadcaster"];
/// What each one is: who, where, as what, and the text or the event. Short and long, with and without the rest.
const ROUNDS: [(&str, &str, &str, &str, &str); 10] = [
    ("twitch", "ana_plays", "subscriber", "#ff7f50", "trial.hello"),
    ("tiktok", "luz_e_som", "", "", "gift"),
    ("youtube", "Leo Martins", "viewer", "#5ab0ff", "trial.long"),
    ("kick", "kai_k", "moderator", "#53fc18", "trial.reply"),
    ("twitch", "noobmaster69", "", "", "follow"),
    ("tiktok", "bia.live", "viewer", "#25f4ee", "trial.emoji"),
    ("kick", "duda", "", "", "sub"),
    ("youtube", "a_rather_long_name_here", "vip", "#c792ea", "trial.short"),
    ("twitch", "mod_sam", "broadcaster", "#a970ff", "trial.question"),
    ("youtube", "Rafa Gomes", "", "", "superchat"),
];

/// What can be sent: a message, or any event a window can show.
pub(super) fn kinds() -> Vec<&'static str> {
    let mut kinds = vec!["message"];
    for kind in EVENTS.iter().map(|code| alert_kind(*code)) {
        if !kinds.contains(&kind) {
            kinds.push(kind);
        }
    }
    kinds
}

/// The event of this kind on this platform, or on the first one that has it.
fn event(kind: &str, platform: &str) -> Result<u32, String> {
    let of = |code: u32| match code {
        4000..=4999 => "youtube",
        35000..=35999 => "kick",
        41000..=41999 => "tiktok",
        _ => "twitch",
    };
    let all = || EVENTS.iter().copied().filter(|code| alert_kind(*code) == kind);
    if platform.is_empty() {
        return all().next().ok_or_else(|| problem("kind", &kinds().join(", ")));
    }
    all().find(|code| of(*code) == platform).ok_or_else(|| {
        let on = all().map(|code| platform_name(of(code))).collect::<Vec<_>>().join(", ");
        let kinds = kinds().join(", ");
        problem("kind", if on.is_empty() { &kinds } else { &on })
    })
}

/// A line from what was asked: `user`, `platform`, `text`, `role`, `color`, `badges`, `avatar`, `reply`, `kind`, and
/// `args` with an event's own values (`repeatCount`, `giftName`, `viewers`...).
fn line(e: &Rc<Engine>, asked: &Value, round: usize) -> Result<Value, String> {
    const KEYS: [&str; 11] = [
        "user", "platform", "text", "role", "color", "badges", "avatar", "reply", "kind", "args", "emotes",
    ];
    let fields = asked.as_object().ok_or(tr("windows.object"))?;
    if let Some(key) = fields.keys().find(|key| !KEYS.contains(&key.as_str())) {
        return Err(trf("windows.unknown", &[("key", key)]));
    }
    let get = |key: &str| asked[key].as_str().unwrap_or_default().trim();
    let platform = get("platform");
    if !platform.is_empty() && !crate::engine::PLATFORMS.contains(&platform) {
        return Err(problem("platform", &crate::engine::PLATFORMS.join(", ")));
    }
    let text: String = get("text").chars().take(4096).collect();
    let mut line = if matches!(get("kind"), "" | "message") {
        let role = Some(get("role")).filter(|role| !role.is_empty()).unwrap_or(ROLES[0]);
        if !ROLES.contains(&role) {
            return Err(problem("role", &ROLES.join(", ")));
        }
        let platform = if platform.is_empty() { "twitch" } else { platform };
        let user = Some(get("user"))
            .filter(|user| !user.is_empty())
            .unwrap_or(ROUNDS[round % 2 * 2].1);
        let text = if text.is_empty() { tr("trial.hello") } else { &text };
        let mut extra = json!({"badges": asked["badges"], "emotes": asked["emotes"], "args": asked["args"]});
        if !extra["args"].is_object() {
            extra["args"] = json!({});
        }
        if !get("color").is_empty() {
            extra["args"]["color"] = get("color").into();
        }
        let chat = Engine::made_chat(platform, user, "", role, text, &extra)?;
        e.chat_as_shown(&chat, get("avatar"))
    } else {
        let code = event(get("kind"), platform)?;
        let mut args = made_up(code, round);
        if !get("user").is_empty() {
            args.insert("user".into(), get("user").into());
            args.insert("userName".into(), get("user").into());
        }
        if !text.is_empty() {
            args.insert("message".into(), text.as_str().into());
            args.insert("rawInput".into(), text.as_str().into());
        }
        for (key, value) in asked["args"].as_object().into_iter().flatten() {
            args.insert(key.clone(), value.clone());
        }
        let shown = event_line(code, &args).ok_or(tr("windows.choice"))?;
        alert_value(e, code, &args, &shown, get("avatar"))
    };
    if let Some(said) = asked["reply"].as_str().filter(|said| !said.is_empty()) {
        line["reply"] = json!({"user": ROUNDS[0].1, "text": said});
    } else if asked["reply"]["text"].is_string() {
        line["reply"] = json!({"user": asked["reply"]["user"], "text": asked["reply"]["text"]});
    }
    line["trial"] = true.into();
    Ok(line)
}

/// The next made-up one this window shows. One that shows none of them gets it all the same: it is its look that is
/// tried. `turn` goes on from there.
pub(super) fn next(e: &Rc<Engine>, s: &Settings, turn: &mut usize) -> Option<Value> {
    let mut first = None;
    for n in 0..ROUNDS.len() {
        let round = *turn + n;
        let (platform, user, role, color, what) = ROUNDS[round % ROUNDS.len()];
        let asked = if role.is_empty() {
            json!({"platform": platform, "user": user, "kind": what})
        } else {
            let reply = if what == "trial.reply" {
                tr("trial.question")
            } else {
                ""
            };
            json!({"platform": platform, "user": user, "role": role, "color": color,
                "text": crate::i18n::lookup(what), "reply": reply})
        };
        let Ok(mut line) = line(e, &asked, round) else { continue };
        if s.refuses(&line).is_none() {
            *turn = round + 1;
            return Some(line);
        }
        if first.is_none() && (s.content != "events" || line["kind"].is_string()) {
            line["trial"] = "always".into();
            first = Some(line);
        }
    }
    *turn += 1;
    first
}

/// What a request asks for, and what of it the window shows. `count` made-up ones or its own `lines`, `every` that
/// many milliseconds.
pub(super) fn request(e: &Rc<Engine>, s: &Settings, req: &Value) -> Result<Value, String> {
    if s.web() || s.content == "text" {
        return Err(tr("trial.no_lines").into());
    }
    let Some(ask) = e.floating.borrow().get(&s.id).map(|live| live.ask.clone()) else {
        return Err(tr("trial.off").into());
    };
    let own = req["lines"].as_array().map(Vec::as_slice).unwrap_or_default();
    let count = match req["count"].as_u64() {
        Some(n) if (1..=MOST as u64).contains(&n) => n as usize,
        None => own.len().max(1),
        _ => return Err(problem("count", &range(1, MOST as u32))),
    };
    if own.len() > MOST {
        return Err(problem("lines", &range(1, MOST as u32)));
    }
    let every = req["every"].as_u64().unwrap_or(0);
    if every > APART {
        return Err(problem("every", &range(0, APART as u32)));
    }
    let mut turn = 0;
    let mut lines = Vec::new();
    for n in 0..count {
        lines.extend(match own.get(n % own.len().max(1)) {
            Some(asked) => Some(line(e, asked, n)?),
            None => next(e, s, &mut turn),
        });
    }
    let told: Vec<Value> = lines
        .iter()
        .map(|line| {
            let why = s.refuses(line).filter(|_| line["trial"] != "always");
            json!({"user": line["user"], "platform": line["platform"], "kind": line["kind"].as_str().unwrap_or("message"),
                "text": line["text"], "event": line["event"], "shown": why.is_none(), "hiddenBy": why})
        })
        .collect();
    let shown = told.iter().filter(|line| line["shown"] == true).count();
    let busy = || tr("trial.busy").to_owned();
    if every == 0 {
        ask.try_send(Ask::Try(lines)).map_err(|_| busy())?;
    } else {
        // The first now, so that one that can't is told. It ends with the last one, or with the window.
        let mut lines = lines.into_iter();
        ask.try_send(Ask::Try(lines.by_ref().take(1).collect()))
            .map_err(|_| busy())?;
        tokio::task::spawn_local(async move {
            for line in lines {
                tokio::time::sleep(Duration::from_millis(every)).await;
                if ask.send(Ask::Try(vec![line])).await.is_err() {
                    return;
                }
            }
        });
    }
    Ok(json!({"shown": shown, "lines": told, "window": s.id, "locked": s.locked}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::tests::{engine, run};

    fn window(e: &Rc<Engine>, s: &Settings) -> mpsc::Receiver<Ask> {
        let (ask, asked) = mpsc::channel(8);
        let live = Live {
            listener: 0,
            _task: crate::emote_events::Abort(tokio::task::spawn_local(async {})),
            settings: watch::channel(s.clone()).0,
            ask,
            info: Value::Null,
            no_media: None,
        };
        e.floating.borrow_mut().insert(s.id.clone(), live);
        asked
    }

    #[test]
    fn a_window_is_tried_with_made_up_and_with_ones_own_and_nothing_else_hears_of_it() {
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        run(async {
            let e = engine(json!({"actions":[]}));
            let s = Settings::default().patch(&json!({"tiktok":false})).unwrap();
            assert_eq!(request(&e, &s, &json!({})).unwrap_err(), tr("trial.off"));
            let mut asked = window(&e, &s);
            let mut sent = |req: Value| {
                let told = request(&e, &s, &req)?;
                match asked.try_recv() {
                    Ok(Ask::Try(lines)) => Ok((told, lines)),
                    _ => Err("nothing was sent".to_owned()),
                }
            };
            // As many different ones as are asked for, all of which it shows.
            let (told, lines) = sent(json!({"count":7})).unwrap();
            assert_eq!((told["shown"].as_u64(), lines.len()), (Some(7), 7));
            assert!(lines
                .iter()
                .all(|line| line["platform"] != "tiktok" && line["trial"] == true));
            assert!((1..7).all(|n| lines[n]["user"] != lines[n - 1]["user"]));
            // One's own, and why one of them isn't seen.
            let own = json!({"lines":[
                {"user":"Kim","platform":"kick","text":"Hi","role":"moderator","color":"#ffcc00","reply":"Hello?"},
                {"user":"Bo","platform":"tiktok","text":"Hi"},
                {"kind":"raid","user":"Lee","args":{"viewers":42}},
            ]});
            let (told, lines) = sent(own).unwrap();
            assert_eq!(
                (&lines[0]["user"], &lines[0]["moderator"]),
                (&json!("Kim"), &json!(true))
            );
            assert_eq!(
                (&lines[0]["color"], &lines[0]["reply"]["text"]),
                (&json!("#ffcc00"), &json!("Hello?"))
            );
            assert_eq!(
                (&told["lines"][1]["shown"], &told["lines"][1]["hiddenBy"]),
                (&json!(false), &json!("tiktok"))
            );
            assert_eq!(lines[2]["kind"], "raid");
            assert!(lines[2]["event"].as_str().unwrap().contains("42"), "{}", lines[2]);
            for bad in [
                json!({"count":51}),
                json!({"every":10001}),
                json!({"lines":[{"platform":"no"}]}),
                json!({"lines":[{"kind":"no"}]}),
                json!({"lines":[{"kind":"raid","platform":"tiktok"}]}),
                json!({"lines":[{"role":"king"}]}),
                json!({"lines":[{"nome":"Kim"}]}),
                json!({"lines":["Hi"]}),
            ] {
                assert!(sent(bad.clone()).is_err(), "{bad}");
            }
            assert!(e.chat_recent(50, true, true).is_empty());
            assert!(e.history().is_empty());
        });
    }

    #[test]
    fn a_window_that_would_show_none_of_them_still_shows_how_it_looks() {
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        run(async {
            let e = engine(json!({"actions":[]}));
            let of = |patch: Value| Settings::default().patch(&patch).unwrap();
            let mut turn = 0;
            let line = next(&e, &of(json!({"users":"nobody_else"})), &mut turn).unwrap();
            assert_eq!(line["trial"], "always");
            let mut none = (Default::default(), Vec::new());
            assert!(ready(&e, &of(json!({"users":"nobody_else"})), line, &mut none.0, &mut none.1).is_some());
            let events = Settings {
                content: "events".into(),
                kinds: "sub".into(),
                ..Default::default()
            };
            for _ in 0..3 {
                assert_eq!(next(&e, &events, &mut turn).unwrap()["kind"], "sub");
            }
            assert!(request(
                &e,
                &Settings {
                    content: "text".into(),
                    ..Default::default()
                },
                &json!({})
            )
            .is_err());
        });
    }
}

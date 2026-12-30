//! The log page's model: the lines of this run or an earlier one, at or above a level, of one part of Streamerz,
//! matching a search. They are read from the files, so nothing more is kept in memory for it.

use crate::{
    engine::Engine,
    i18n::{tr, trf},
    logs, Level,
};
use serde_json::{json, Value};
use std::path::Path;
use std::rc::Rc;

/// The level filter's choices: the lowest level each shows.
const LEVELS: [Level; 4] = [Level::Debug, Level::Info, Level::Warn, Level::Error];
/// The most lines a page gets, the newest: older ones are found with the filters.
const SHOWN: usize = 3000;
/// The lines shown before and after one whose surroundings are asked for.
const AROUND: usize = 300;

/// The lines shown. A window says how its own look (`look`) and where it read up to (`after`): the lines it
/// has aren't sent again, only the ones written since (`more`). `view` holds the run (`session`: "now", the
/// time an earlier one ended, or `file:` and the path of a log somebody sent), the part (`source`) and a line whose
/// surroundings are shown instead of the newest lines (`around`, its `n`).
pub fn read(request: &Value) -> Value {
    read_in(&logs::folder(), request)
}

fn read_in(dir: &Path, request: &Value) -> Value {
    let level = request["level"].as_u64().unwrap_or(1).min(LEVELS.len() as u64 - 1) as usize;
    let search = request["search"].as_str().unwrap_or_default();
    // Only the window opens a file from elsewhere: a person picked it there.
    let session = request["view"]["session"]
        .as_str()
        .filter(|id| !id.is_empty() && !(request["peek"] == true && id.starts_with("file:")))
        .unwrap_or("now");
    let source = request["view"]["source"].as_str().unwrap_or_default();
    let around = request["view"]["around"].as_u64().map(|at| at as usize);
    // An afternoon hour tells the ways to write the time apart.
    let look = super::protocol::fingerprint(&(
        (level, search, session, source, around),
        (tr("log.search"), crate::fmt::shown_when(50_000)),
    ));
    let file = logs::file(dir, session);
    let size = file
        .as_ref()
        .and_then(|file| std::fs::metadata(file).ok())
        .map_or(0, |file| file.len());
    let after = request["after"]
        .as_u64()
        .filter(|after| request["look"] == look && *after <= size && *after > 0);
    // An earlier run says nothing new, and what was around a line stays the same.
    if after.is_some_and(|after| after == size || session != "now" || around.is_some()) {
        return json!({"same": true});
    }
    let from = after.unwrap_or(0) as usize;
    let (text, end) = file.and_then(|file| logs::text(&file, from).ok()).unwrap_or_default();
    if from > 0 && text.is_empty() {
        return json!({"same": true});
    }
    let first = if from > 0 {
        logs::today()
    } else {
        logs::first_day(&text, end)
    };
    let minimum = LEVELS[level];
    let words = search.to_lowercase();
    let mut any = false;
    let mut lines: Vec<_> = logs::Lines::new(&text, from, first)
        .inspect(|_| any = true)
        .filter(|line| {
            line.level >= minimum
                && (source.is_empty() || logs::source(line.text) == source)
                && (words.is_empty() || line.text.to_lowercase().contains(&words))
        })
        .collect();
    let mut older = lines.len().saturating_sub(SHOWN);
    if let Some(around) = around {
        let at = lines.partition_point(|line| line.at < around);
        lines.truncate(at + AROUND);
        older = at.saturating_sub(AROUND);
    }
    lines.drain(..older);
    let lines: Vec<Value> = lines
        .iter()
        .map(|line| {
            let part = logs::source(line.text);
            json!({"n": line.at, "time": crate::fmt::shown_seconds(line.secs), "clock": line.clock,
                "day": crate::fmt::shown_date(&crate::fmt::local_time(line.secs)),
                "level": line.level.tag().to_lowercase(), "text": line.text,
                "source": source_name(part), "brand": brand(part),
                // Its own lines are most of them: a picture on each would tell nothing.
                "icon": (part != "app").then(|| icon(part))})
        })
        .collect();
    // An earlier run is read once, whatever its size is unzipped.
    let next = if session == "now" {
        (from + text.len()) as u64
    } else {
        size
    };
    if from > 0 {
        return json!({"domain": "log", "log": {"more": true, "lines": lines, "look": look, "next": next}});
    }
    let mut sessions: Vec<Value> = logs::sessions(dir)
        .iter()
        .map(|run| json!({"id": run.id, "label": label(run)}))
        .collect();
    if let Some(path) = session.strip_prefix("file:") {
        let name = Path::new(path).file_name().unwrap_or_default().to_string_lossy();
        sessions.insert(0, json!({"id": session, "label": name}));
    }
    let sources: Vec<Value> = std::iter::once(json!({"id": "", "label": tr("log.source.all"), "icon": icon("")}))
        .chain(
            logs::sources().map(|id| json!({"id": id, "label": source_name(id), "brand": brand(id), "icon": icon(id)})),
        )
        .collect();
    let empty = if any || session == "now" {
        "log.none"
    } else {
        "log.unreadable"
    };
    json!({"domain": "log", "log": {
        "levels": [tr("log.level.everything"), tr("log.level.info"), tr("log.level.warn"), tr("log.level.error")],
        "level": level, "search": search, "sessions": sessions, "session": session, "sources": sources,
        "source": source, "around": around, "older": older, "empty": tr(empty),
        "lines": lines, "look": look, "next": next,
    }})
}

fn label(run: &logs::Session) -> String {
    let (from, to) = (crate::fmt::local_time(run.start), crate::fmt::local_time(run.end));
    let start = crate::fmt::shown_time(&from);
    if run.id == "now" {
        return trf("log.session.now", &[("start", &start)]);
    }
    trf(
        "log.session.past",
        &[
            ("date", &crate::fmt::shown_date(&from)),
            ("start", &start),
            ("end", &crate::fmt::shown_time(&to)),
        ],
    )
}

fn source_name(id: &str) -> &'static str {
    match id {
        "twitch" => "Twitch",
        "youtube" => "YouTube",
        "kick" => "Kick",
        "tiktok" => "TikTok",
        "obs" => "OBS",
        "chat" => tr("log.source.chat"),
        "actions" => tr("nav.page.actions"),
        "shortcuts" => tr("log.source.shortcuts"),
        "music" => tr("nav.page.integrations"),
        "network" => tr("log.source.network"),
        "window" => tr("log.source.window"),
        _ => "Streamerz",
    }
}

fn brand(id: &str) -> Value {
    match id {
        "twitch" | "youtube" | "kick" | "tiktok" => id.into(),
        "obs" => "obsstudio".into(),
        _ => Value::Null,
    }
}

fn icon(id: &str) -> &'static str {
    match id {
        "" => "list",
        "chat" => "message-square",
        "actions" => "zap",
        "shortcuts" => "keyboard",
        "music" => "plug",
        "network" => "globe",
        "window" => "app-window",
        _ => "settings",
    }
}

/// Puts the logs of the last days and how things stand now in one file, in a folder of its own, and opens it: what to
/// send to whoever helps.
pub fn save(engine: &Rc<Engine>) -> Result<Value, String> {
    let dir = logs::folder();
    let to = dir.join("to-send");
    let name = format!(
        "Streamerz-log-{}.log.gz",
        crate::fmt::date(&crate::fmt::now(), "yyyy-MM-dd-HHmm")
    );
    let failed = |error: std::io::Error| trf("log.save_failed", &[("error", &error.to_string())]);
    let _ = std::fs::remove_dir_all(&to);
    std::fs::create_dir_all(&to).map_err(failed)?;
    let state = format!("How things stand: {}", super::status::state(engine));
    crate::fileio::replace(&to.join(&name), None, |file| {
        std::io::Write::write_all(file, &logs::bundle(&dir, &state))
    })
    .map_err(failed)?;
    crate::oauth::open_browser(&to.display().to_string());
    Ok(json!({"accepted": true, "name": name, "message": tr("log.saved")}))
}

/// Open the folder the log files are written to.
pub fn open_folder() -> serde_json::Value {
    let folder = crate::config_path().with_file_name("logs");
    crate::oauth::open_browser(&folder.display().to_string());
    json!({"accepted": true})
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str, log: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("streamerz-log-page-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("latest.log"), log).unwrap();
        dir
    }

    fn texts(page: &Value) -> Vec<&str> {
        let lines = page["log"]["lines"].as_array().unwrap();
        lines.iter().map(|line| line["text"].as_str().unwrap()).collect()
    }

    const LOG: &str = "# 2026-12-29 Streamerz v1\n\
        10:00:00.001 [DEBUG] kick: message sent in 5 ms\n\
        10:00:01.001 [INFO] TikTok: connected\n\
        10:00:02.001 [ERROR] tiktok: a message was not sent\n";

    #[test]
    fn the_log_filters_by_level_part_and_words() {
        let dir = folder("filter", LOG);
        let read = |level: u64, search: &str, source: &str| {
            read_in(
                &dir,
                &json!({"level": level, "search": search, "view": {"source": source}}),
            )
        };
        assert_eq!(texts(&read(0, "", "")).len(), 3);
        assert_eq!(texts(&read(1, "", "")).len(), 2);
        assert_eq!(texts(&read(0, "", "kick")), ["kick: message sent in 5 ms"]);
        assert_eq!(texts(&read(0, "MESSAGE", "tiktok")), ["tiktok: a message was not sent"]);
        let errors = read(3, "", "");
        assert_eq!(errors["log"]["lines"][0]["level"], "error");
        assert_eq!(errors["log"]["lines"][0]["brand"], "tiktok");
        assert!(texts(&read(1, "no such words", "")).is_empty());
        assert_eq!(read(99, "", "")["log"]["level"], 3);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    // Every new line made the open Log page get all of them again.
    #[test]
    fn a_window_gets_only_the_lines_written_since() {
        use std::io::Write;
        let dir = folder("since", LOG);
        let add = |text: &str| {
            let mut file = std::fs::OpenOptions::new()
                .append(true)
                .open(dir.join("latest.log"))
                .unwrap();
            file.write_all(text.as_bytes()).unwrap();
        };
        let ask = |held: &Value, level: u64| {
            read_in(
                &dir,
                &json!({"level": level, "look": held["log"]["look"], "after": held["log"]["next"]}),
            )
        };
        let all = ask(&Value::Null, 1);
        assert!(all["log"]["more"].is_null());
        assert_eq!(ask(&all, 1), json!({"same": true}));
        add("10:00:03.001 [WARN] Kick: two\n10:00:04.001 [IN");
        let news = ask(&all, 1);
        assert_eq!(news["log"]["more"], true);
        assert_eq!(texts(&news), ["Kick: two"]);
        assert_eq!(news["log"]["lines"][0]["n"], LOG.len());
        // Half a line waits for its end.
        assert_eq!(ask(&news, 1), json!({"same": true}));
        add("FO] Kick: three\n");
        assert_eq!(texts(&ask(&news, 1)), ["Kick: three"]);
        // Another filter, or a log that went on in a new file: all of them.
        assert_eq!(texts(&ask(&news, 0)).len(), 5);
        std::fs::write(dir.join("latest.log"), "# 2026-12-30\n00:00:01.000 [INFO] new\n").unwrap();
        let fresh = ask(&news, 1);
        assert!(fresh["log"]["more"].is_null());
        assert_eq!(texts(&fresh), ["new"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_log_somebody_sent_opens_like_any_other_run() {
        let dir = folder("sent", LOG);
        let hers = dir.join("hers.log");
        std::fs::write(&hers, "12:38:31 [ERROR] kick: Bad Request\n").unwrap();
        let view = json!({"session": format!("file:{}", hers.display())});
        let page = read_in(&dir, &json!({"level": 1, "view": view}));
        assert_eq!(texts(&page), ["kick: Bad Request"]);
        assert_eq!(page["log"]["sessions"][0]["label"], "hers.log");
        assert_eq!(page["log"]["sessions"].as_array().unwrap().len(), 2);
        let again = json!({"level": 1, "view": view, "look": page["log"]["look"], "after": page["log"]["next"]});
        assert_eq!(read_in(&dir, &again), json!({"same": true}));
        // An assistant doesn't get to read a file from elsewhere.
        let peek = read_in(&dir, &json!({"level": 1, "view": view, "peek": true}));
        assert_eq!(peek["log"]["session"], "now");
        std::fs::write(&hers, "a poem\n").unwrap();
        let other = read_in(&dir, &json!({"level": 1, "view": view}));
        assert_eq!(other["log"]["empty"], tr("log.unreadable"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_long_log_shows_its_newest_lines_and_says_so() {
        let many: String = (0..SHOWN + 5)
            .map(|n| format!("10:00:00.000 [INFO] line {n}\n"))
            .collect();
        let dir = folder("long", &many);
        let page = read_in(&dir, &json!({"level": 1}));
        assert_eq!(texts(&page).len(), SHOWN);
        assert_eq!(texts(&page)[0], "line 5");
        assert_eq!(page["log"]["older"], 5);
        // What was around a line is found however old it is, and stays as it is.
        let at = page["log"]["lines"][0]["n"].as_u64().unwrap() - 1;
        let view = json!({"around": at});
        let near = read_in(&dir, &json!({"level": 0, "view": view}));
        assert_eq!(texts(&near)[5], "line 5");
        assert_eq!(texts(&near).len(), 5 + AROUND);
        let held = json!({"level": 0, "view": view, "look": near["log"]["look"], "after": near["log"]["next"]});
        assert_eq!(read_in(&dir, &held), json!({"same": true}));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

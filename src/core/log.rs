//! The log page's model: recent lines at or above a level, matching a search.

use crate::{i18n::tr, Level};
use serde_json::{json, Value};

/// The level filter's choices: the lowest level each shows.
const LEVELS: [Level; 4] = [Level::Debug, Level::Info, Level::Warn, Level::Error];

/// The lines shown. A window says how its own look (`look`) and the count it read up to (`after`): the lines it
/// has aren't sent again, only the ones logged since (`more`), and which is the oldest still kept (`first`).
pub fn read(request: &Value) -> Value {
    let level = request["level"].as_u64().unwrap_or(1).min(LEVELS.len() as u64 - 1) as usize;
    let search = request["search"].as_str().unwrap_or_default();
    let minimum = LEVELS[level];
    let words = search.to_lowercase();
    let mut log = json!({
        "levels": [tr("log.level.everything"), tr("log.level.info"), tr("log.level.warn"), tr("log.level.error")],
        "level": level, "search": search,
        "show": tr("log.show"), "searchHint": tr("log.search"), "folder": tr("btn.open_folder"),
    });
    // An afternoon hour tells the ways to write the time apart.
    let look = super::protocol::fingerprint(&(&log, crate::fmt::shown_clock(50_000)));
    let after = request["after"].as_u64().filter(|_| request["look"] == look);
    let (mut lines, mut first, mut next, mut more) = (Vec::new(), 0, 0, false);
    crate::status(|status| {
        next = status.logged;
        first = next - status.log.len() as u64;
        let from = after.filter(|after| (first..=next).contains(after));
        more = from.is_some();
        lines = (first..)
            .zip(&status.log)
            .skip((from.unwrap_or(first) - first) as usize)
            .filter(|(_, (line_level, _, text))| *line_level >= minimum && (words.is_empty() || text.to_lowercase().contains(&words)))
            .map(|(n, (line_level, at, text))| {
                json!({"n": n, "time": crate::fmt::shown_clock(*at), "level": line_level.tag().to_lowercase(), "tag": format!("{:<5}", line_level.tag()), "text": text})
            })
            .collect();
    });
    if more && after == Some(next) {
        return json!({"same": true});
    }
    if more {
        log = json!({"more": true});
    }
    log["lines"] = lines.into();
    for (key, value) in [("look", look), ("first", first), ("next", next)] {
        log[key] = value.into();
    }
    json!({"domain": "log", "log": log})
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

    #[test]
    fn the_log_filters_by_level_and_words() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        let read = |level: usize, search: &str| super::read(&json!({"level": level, "search": search}));
        crate::say("log-test info line".into());
        crate::error("log-test error line".into());
        let all = read(0, "log-test");
        assert!(all["log"]["lines"].as_array().unwrap().len() >= 2);
        let errors = read(3, "log-test");
        assert!(errors["log"]["lines"]
            .as_array()
            .unwrap()
            .iter()
            .all(|line| line["level"] == "error"));
        assert!(!errors["log"]["lines"].as_array().unwrap().is_empty());
        assert!(read(1, "no such words anywhere 9f3").get("log").unwrap()["lines"]
            .as_array()
            .unwrap()
            .is_empty());
        assert_eq!(read(99, "")["log"]["level"], 3);
    }

    // Every new line made the open Log page get all 200 again.
    #[test]
    fn a_window_gets_only_the_lines_logged_since() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::say("log-since one".into());
        let ask = |held: &Value, search: &str| {
            read(&json!({"level": 1, "search": search, "look": held["log"]["look"], "after": held["log"]["next"]}))
        };
        let all = ask(&Value::Null, "log-since");
        assert!(all["log"]["more"].is_null() && all["log"]["show"].is_string());
        assert_eq!(ask(&all, "log-since"), json!({"same": true}));
        crate::say("log-since two".into());
        let news = ask(&all, "log-since");
        assert_eq!(news["log"]["more"], true);
        assert_eq!(news["log"]["lines"].as_array().unwrap().len(), 1);
        assert_eq!(news["log"]["lines"][0]["text"], "log-since two");
        assert_eq!(news["log"]["lines"][0]["n"], all["log"]["next"]);
        // Another filter, or a window that fell too far behind: all of them.
        assert!(ask(&news, "since")["log"]["lines"].as_array().unwrap().len() >= 2);
        for _ in 0..=crate::LOG_LINES {
            crate::say("log-since many".into());
        }
        let far = ask(&news, "log-since");
        assert!(far["log"]["more"].is_null());
        assert_eq!(far["log"]["lines"].as_array().unwrap().len(), crate::LOG_LINES);
    }
}

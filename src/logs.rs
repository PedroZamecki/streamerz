//! The log on disk, next to the settings (`logs` folder): this run's in `latest.log`, the ones before gzipped.
//! Every line is kept, the details too: what went wrong is only asked about later. No line says what was
//! written in a chat. Also reads them back, for the Log page and for the file a person sends when asking for help.

use crate::fmt::{self, Time};
use crate::Level;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Logs kept, beside the current one.
const KEEP: usize = 30;
/// The current log goes on in a new file from here, at most once in a while: a runaway loop shouldn't fill the disk.
const PART: u64 = 4 * 1024 * 1024;
const PART_EVERY: Duration = Duration::from_secs(60);
/// The same line again within this time is counted instead of written.
const FOLD: Duration = Duration::from_secs(60);
/// The most of a log that is read, once unzipped.
const READ_MAX: u64 = 32 * 1024 * 1024;
const LATEST: &str = "latest.log";
const ENDED: &str = "ended.log";

static LOG: Mutex<Option<Writer>> = Mutex::new(None);

pub fn folder() -> PathBuf {
    crate::config_path().with_file_name("logs")
}

struct Writer {
    dir: PathBuf,
    file: std::fs::File,
    size: u64,
    /// The day the lines are of, which only a line of its own says.
    day: (i32, u32, u32),
    last: Option<(Level, String, Instant)>,
    /// How often the last line came again, and when last.
    again: (u32, String),
    began: Instant,
    left_out: u64,
}

fn clock(t: &Time) -> String {
    format!(
        "{:02}:{:02}:{:02}.{:03}",
        t.hour,
        t.min,
        t.sec,
        t.nanos / 1_000_000 % 1000
    )
}

impl Writer {
    fn new(dir: &Path, now: &Time) -> std::io::Result<Self> {
        let mut log = Self {
            dir: dir.to_owned(),
            file: std::fs::File::create(dir.join(LATEST))?,
            size: 0,
            day: (0, 0, 0),
            last: None,
            again: (0, String::new()),
            began: Instant::now(),
            left_out: 0,
        };
        log.new_day(now);
        Ok(log)
    }

    fn write(&mut self, text: &str) {
        self.size += text.len() as u64;
        let _ = self.file.write_all(text.as_bytes());
    }

    fn new_day(&mut self, now: &Time) {
        let day = (now.year, now.month, now.day);
        if self.day != day {
            self.day = day;
            self.write(&format!(
                "# {:04}-{:02}-{:02} Streamerz {}\n",
                day.0,
                day.1,
                day.2,
                crate::brand::VERSION
            ));
        }
    }

    fn unfold(&mut self) {
        let (times, last) = std::mem::take(&mut self.again);
        if times > 0 {
            let level = self.last.as_ref().map_or(Level::Info, |(level, ..)| *level);
            let more = if times == 1 {
                "once more".to_owned()
            } else {
                format!("{times} more times")
            };
            self.write(&format!("{last} [{}] The line above came {more}\n", level.tag()));
        }
    }

    fn put(&mut self, level: Level, text: &str, now: &Time) {
        let at = clock(now);
        if let Some((last_level, last, when)) = &self.last {
            if *last_level == level && last == text && when.elapsed() < FOLD {
                self.again = (self.again.0 + 1, at);
                return;
            }
        }
        self.unfold();
        self.last = Some((level, text.to_owned(), Instant::now()));
        if self.size >= PART && !self.go_on(now) {
            self.left_out += 1;
            return;
        }
        self.new_day(now);
        if self.left_out > 0 {
            let missing = std::mem::take(&mut self.left_out);
            self.write(&format!(
                "{at} [WARN] {missing} lines came too fast and were left out\n"
            ));
        }
        let text = text.trim_end().replace('\n', "\n    ");
        self.write(&format!("{at} [{}] {text}\n", level.tag()));
    }

    /// Goes on in a new file. False when the last one began a moment ago.
    fn go_on(&mut self, now: &Time) -> bool {
        if self.began.elapsed() < PART_EVERY {
            return false;
        }
        end(&self.dir);
        let Ok(next) = Writer::new(&self.dir, now) else {
            return false;
        };
        let left_out = self.left_out;
        let last = self.last.take();
        *self = next;
        (self.left_out, self.last) = (left_out, last);
        let dir = self.dir.clone();
        let _ = std::thread::Builder::new()
            .name("log".into())
            .spawn(move || put_away(&dir));
        true
    }
}

/// Starts this run's log. The last run's is put away.
pub fn start(dir: &Path) {
    end(dir);
    if let (Ok(writer), Ok(mut log)) = (Writer::new(dir, &fmt::now()), LOG.lock()) {
        *log = Some(writer);
    }
    let dir = dir.to_owned();
    let _ = std::thread::Builder::new().name("log".into()).spawn(move || {
        // The start needs the disk now. Cut short here, the next start does it.
        std::thread::sleep(Duration::from_secs(3));
        put_away(&dir);
    });
}

pub fn running() -> bool {
    LOG.lock().is_ok_and(|log| log.is_some())
}

/// Sets the current log aside at once. `put_away` then gzips it, now or at the next start.
fn end(dir: &Path) {
    let (latest, ended) = (dir.join(LATEST), dir.join(ENDED));
    if ended.exists() {
        put_away(dir);
    }
    let _ = std::fs::rename(latest, ended);
}

/// Gzips the log that ended, named by when it did, and deletes the oldest ones.
fn put_away(dir: &Path) {
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let ended = dir.join(ENDED);
    if let Ok(old) = std::fs::read(&ended) {
        let mut stamp = std::fs::metadata(&ended)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_secs());
        while dir.join(format!("{stamp}.log.gz")).exists() {
            stamp += 1;
        }
        if old.is_empty()
            || crate::fileio::replace(&dir.join(format!("{stamp}.log.gz")), None, |file| {
                file.write_all(&gzip(&old))
            })
            .is_ok()
        {
            let _ = std::fs::remove_file(&ended);
        }
    }
    crate::crash::keep(dir, "", ".log.gz", KEEP);
}

fn gzip(bytes: &[u8]) -> Vec<u8> {
    let mut z = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    let _ = z.write_all(bytes);
    z.finish().unwrap_or_default()
}

/// One line of the log (credentials already hidden).
pub fn line(level: Level, text: &str) {
    if let Ok(mut log) = LOG.lock() {
        if let Some(log) = log.as_mut() {
            log.put(level, &crate::crash::without_home(text), &fmt::now());
        }
    }
}

/// The same from a panic: never waits, it may have come while a line was written.
pub fn last_line(level: Level, text: &str) {
    if let Ok(mut log) = LOG.try_lock() {
        if let Some(log) = log.as_mut() {
            log.put(level, text, &fmt::now());
        }
    }
}

/// Writes what is still only counted. Before quitting.
pub fn finish() {
    if let Ok(mut log) = LOG.try_lock() {
        if let Some(log) = log.as_mut() {
            log.unfold();
        }
    }
}

/// Whether a line that can come many times a minute is written now: once in `every` for the same `what`, with how
/// many were left out since the last one. A busy chat must not push everything else out of the log.
pub fn seldom(what: &str, every: Duration) -> Option<u32> {
    seldom_unless_changed(what, "", every)
}

/// Count repeats only while the answer stays the same. The first recovery is always visible.
pub fn seldom_unless_changed(what: &str, state: &'static str, every: Duration) -> Option<u32> {
    use std::collections::BTreeMap;
    static SEEN: Mutex<BTreeMap<String, (Instant, u32, &'static str)>> = Mutex::new(BTreeMap::new());
    const MOST: usize = 256;
    let mut seen = SEEN.lock().ok()?;
    if let Some((last, left_out, previous)) = seen.get_mut(what) {
        if *previous != state {
            *previous = state;
            *left_out = 0;
        } else if last.elapsed() < every {
            *left_out += 1;
            return None;
        }
        *last = Instant::now();
        return Some(std::mem::take(left_out));
    }
    if seen.len() >= MOST {
        seen.retain(|_, (last, _, _)| last.elapsed() < every);
        if seen.len() >= MOST {
            seen.clear();
        }
    }
    seen.insert(what.to_owned(), (Instant::now(), 0, state));
    Some(0)
}

/// What `seldom` left out, as the end of a line.
pub fn more(left_out: u32) -> String {
    match left_out {
        0 => String::new(),
        1 => ", and once more before".into(),
        n => format!(", and {n} more times before"),
    }
}

/// One run's log (or a part of a long one).
pub struct Session {
    /// "now", or the unix time it ended at.
    pub id: String,
    pub start: i64,
    pub end: i64,
}

/// The logs in `dir`, the newest first.
pub fn sessions(dir: &Path) -> Vec<Session> {
    // Asked for right after a start: the last run is wanted now.
    if dir.join(ENDED).exists() {
        put_away(dir);
    }
    let mut past: Vec<i64> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|file| file.file_name().to_str()?.strip_suffix(".log.gz")?.parse().ok())
        .collect();
    past.sort_unstable_by(|a, b| b.cmp(a));
    let first = |file: &Path, end: i64| {
        let mut head = [0; 512];
        let mut at = 0;
        if let Ok(mut text) = open(file) {
            while let Ok(n @ 1..) = text.read(&mut head[at..]) {
                at += n;
            }
        }
        let head = String::from_utf8_lossy(&head[..at]);
        let day = first_day(&head, end);
        Lines::new(&head, 0, day).next().map_or(end, |line| line.secs)
    };
    let now = fmt::now_secs() as i64;
    let latest = dir.join(LATEST);
    let mut list = Vec::with_capacity(past.len() + 1);
    if latest.exists() {
        list.push(Session {
            id: "now".into(),
            start: first(&latest, now),
            end: now,
        });
    }
    list.extend(past.into_iter().map(|end| Session {
        id: end.to_string(),
        start: first(&dir.join(format!("{end}.log.gz")), end),
        end,
    }));
    list
}

fn open(file: &Path) -> std::io::Result<Box<dyn Read>> {
    let mut start = [0; 2];
    let gzipped = std::fs::File::open(file)?.read(&mut start)? == 2 && start == [0x1f, 0x8b];
    let bytes = std::io::BufReader::new(std::fs::File::open(file)?);
    Ok(if gzipped {
        Box::new(flate2::read::MultiGzDecoder::new(bytes).take(READ_MAX))
    } else {
        Box::new(bytes.take(READ_MAX))
    })
}

/// The file of a session: one in the folder, or a log somebody sent (`file:` and its path).
pub fn file(dir: &Path, id: &str) -> Option<PathBuf> {
    match id.strip_prefix("file:") {
        Some(path) => {
            let name = path.to_ascii_lowercase();
            let is_log = [".log", ".log.gz", ".gz", ".txt"].iter().any(|end| name.ends_with(end));
            is_log.then(|| path.into())
        }
        None if id == "now" => Some(dir.join(LATEST)),
        None => id.parse::<i64>().ok().map(|end| dir.join(format!("{end}.log.gz"))),
    }
}

/// A log's text from the byte `from` on, up to its last whole line, and when it was last written to.
pub fn text(file: &Path, from: usize) -> std::io::Result<(String, i64)> {
    use std::io::{Seek, SeekFrom};
    let end = std::fs::metadata(file)?
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs() as i64);
    let mut bytes = Vec::new();
    if from > 0 {
        let mut plain = std::fs::File::open(file)?;
        plain.seek(SeekFrom::Start(from as u64))?;
        plain.take(READ_MAX).read_to_end(&mut bytes)?;
    } else {
        open(file)?.read_to_end(&mut bytes)?;
    }
    let whole = bytes.iter().rposition(|b| *b == b'\n').map_or(0, |at| at + 1);
    bytes.truncate(whole);
    // The places are counted in bytes, so a damaged character must keep its length.
    let text = String::from_utf8(bytes).unwrap_or_else(|bad| {
        let ascii = |b: u8| if b.is_ascii() { b as char } else { '?' };
        bad.into_bytes().into_iter().map(ascii).collect()
    });
    Ok((text, end))
}

/// A line as it was written.
#[derive(Debug, PartialEq, Eq)]
pub struct Line<'a> {
    /// Where it starts, in bytes.
    pub at: usize,
    /// When, in unix seconds.
    pub secs: i64,
    /// The time as it stands in the file.
    pub clock: &'a str,
    pub level: Level,
    /// With the lines that belong to it.
    pub text: &'a str,
}

const DAY: i64 = 86_400;

fn head(line: &str) -> Option<(i64, &str, Level, usize)> {
    let b = line.as_bytes();
    let two =
        |at: usize| Some(i64::from(b.get(at)?.checked_sub(b'0')?) * 10 + i64::from(b.get(at + 1)?.checked_sub(b'0')?));
    if b.get(2) != Some(&b':') || b.get(5) != Some(&b':') {
        return None;
    }
    let secs = two(0)? * 3600 + two(3)? * 60 + two(6)?;
    let (clock, rest) = line.split_once(" [")?;
    let (tag, _) = rest.split_once(']')?;
    let level = Level::ALL.into_iter().find(|level| level.tag() == tag)?;
    Some((secs, clock, level, (clock.len() + tag.len() + 4).min(line.len())))
}

fn day_of(line: &str) -> Option<i64> {
    let mut date = line
        .strip_prefix("# ")?
        .get(..10)?
        .splitn(3, '-')
        .map(str::parse::<i64>);
    let (y, m, d) = (date.next()?.ok()?, date.next()?.ok()?, date.next()?.ok()?);
    Some(fmt::days_from_civil(y, m, d))
}

/// The day a log starts on (days since 1970). Those from before 1.17.2 don't say it: it is counted back from
/// when they ended.
pub fn first_day(text: &str, end: i64) -> i64 {
    if let Some(day) = text.lines().next().and_then(day_of) {
        return day;
    }
    let (mut nights, mut last) = (0, 0);
    for (secs, ..) in text.lines().filter_map(head) {
        nights += i64::from(secs + DAY / 2 < last);
        last = secs;
    }
    let t = fmt::local_time(end);
    let end = fmt::days_from_civil(t.year.into(), t.month.into(), t.day.into());
    end - nights
}

pub fn today() -> i64 {
    let t = fmt::now();
    fmt::days_from_civil(t.year.into(), t.month.into(), t.day.into())
}

/// The lines of a log's text, which starts at the byte `from` and on `day`.
pub struct Lines<'a> {
    text: &'a str,
    at: usize,
    from: usize,
    day: i64,
    last: i64,
}

impl<'a> Lines<'a> {
    pub fn new(text: &'a str, from: usize, day: i64) -> Self {
        Self {
            text,
            at: 0,
            from,
            day,
            last: 0,
        }
    }
}

impl<'a> Iterator for Lines<'a> {
    type Item = Line<'a>;

    fn next(&mut self) -> Option<Line<'a>> {
        loop {
            let rest = &self.text[self.at..];
            if rest.is_empty() {
                return None;
            }
            let start = self.at;
            let mut end = rest.find('\n').map_or(self.text.len(), |n| start + n);
            self.at = (end + 1).min(self.text.len());
            let first = &self.text[start..end];
            let Some((secs, clock, level, skip)) = head(first) else {
                if let Some(day) = day_of(first) {
                    (self.day, self.last) = (day, 0);
                }
                continue;
            };
            // What follows without a time belongs to it.
            while self.at < self.text.len() {
                let more = &self.text[self.at..];
                let stop = more.find('\n').unwrap_or(more.len());
                if head(&more[..stop]).is_some() || more.starts_with("# ") {
                    break;
                }
                end = self.at + stop;
                self.at = (end + 1).min(self.text.len());
            }
            self.day += i64::from(secs + DAY / 2 < self.last);
            self.last = secs;
            return Some(Line {
                at: self.from + start,
                secs: fmt::from_local(self.day * DAY + secs),
                clock,
                level,
                text: self.text[start + skip..end].trim_end(),
            });
        }
    }
}

/// The parts of Streamerz the Log page can show alone: how their lines start. The rest is Streamerz itself.
const SOURCES: &[(&str, &[&str])] = &[
    ("twitch", &["twitch"]),
    ("youtube", &["youtube"]),
    ("kick", &["kick"]),
    ("tiktok", &["tiktok"]),
    ("obs", &["obs", "streamlabs desktop"]),
    ("chat", &["command ", "chat", "floating chat"]),
    ("actions", &["action ", "sub-action", "trigger", "timer"]),
    ("shortcuts", &["shortcuts", "hotkeys"]),
    (
        "music",
        &[
            "spotify",
            "pear",
            "song request",
            "streamlabs",
            "streamelements",
            "donordrive",
        ],
    ),
    ("network", &["request ", "http server", "websocket", "udp server"]),
    ("window", &["[ui]", "the window ", "mesa", "stderr"]),
];

/// The parts, in the order of the page's list. "app" is what belongs to none of the others.
pub fn sources() -> impl Iterator<Item = &'static str> {
    SOURCES.iter().map(|(id, _)| *id).chain(["app"])
}

/// The part of Streamerz a line is about.
pub fn source(text: &str) -> &'static str {
    let starts = |word: &str| {
        text.get(..word.len())
            .is_some_and(|start| start.eq_ignore_ascii_case(word))
    };
    SOURCES
        .iter()
        .find(|(_, words)| words.iter().any(|word| starts(word)))
        .map_or("app", |(id, _)| id)
}

/// Everything a person who helps needs, in one file: the logs of the last three days (last night's
/// live is often looked at the evening after), then how things stand now.
pub fn bundle(dir: &Path, state: &str) -> Vec<u8> {
    finish();
    let since = fmt::now_secs() as i64 - 3 * DAY;
    let mut all = String::new();
    let mut list: Vec<Session> = sessions(dir);
    list.retain(|session| session.id == "now" || session.end >= since);
    for session in list.iter().rev() {
        let Some((text, end)) = file(dir, &session.id).and_then(|file| text(&file, 0).ok()) else {
            continue;
        };
        if day_of(&text).is_none() {
            let t = fmt::civil(first_day(&text, end.min(session.end)) * DAY);
            all += &format!("# {:04}-{:02}-{:02}\n", t.year, t.month, t.day);
        }
        all += &text;
    }
    let now = clock(&fmt::now());
    all += &format!("{now} [INFO] {}\n", state.trim_end().replace('\n', "\n    "));
    gzip(crate::crash::private(&all).as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_quick_recovery_is_not_a_repeat_of_the_last_success() {
        let log = |state| seldom_unless_changed("module test", state, Duration::from_secs(60));
        assert_eq!(log("ready"), Some(0));
        assert_eq!(log("ready"), None);
        assert_eq!(log("busy"), Some(0));
        assert_eq!(log("busy"), None);
        assert_eq!(log("ready"), Some(0));
    }

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("streamerz-logs-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn at(day: u32, hour: u32, sec: u32) -> Time {
        Time {
            year: 2026,
            month: 12,
            day,
            hour,
            min: 0,
            sec,
            nanos: 5_000_000,
            weekday: 0,
            offset: 0,
        }
    }

    #[test]
    fn a_log_says_its_day_folds_repeats_and_keeps_long_lines_together() {
        let dir = folder("write");
        let mut log = Writer::new(&dir, &at(29, 23, 0)).unwrap();
        log.put(Level::Info, "TikTok: connected", &at(29, 23, 1));
        for sec in 2..5 {
            log.put(Level::Warn, "Kick: retrying", &at(29, 23, sec));
        }
        log.put(Level::Error, "first\nsecond", &at(30, 0, 1));
        let (text, _) = text(&dir.join(LATEST), 0).unwrap();
        let lines: Vec<_> = Lines::new(&text, 0, first_day(&text, 0)).collect();
        let said: Vec<_> = lines.iter().map(|l| (l.level, l.clock, l.text)).collect();
        assert_eq!(
            said,
            [
                (Level::Info, "23:00:01.005", "TikTok: connected"),
                (Level::Warn, "23:00:02.005", "Kick: retrying"),
                (Level::Warn, "23:00:04.005", "The line above came 2 more times"),
                (Level::Error, "00:00:01.005", "first\n    second"),
            ]
        );
        assert_eq!(lines[3].secs - lines[0].secs, 3600);
        assert!(text[lines[1].at..].starts_with("23:00:02.005 [WARN]"));
        // Read on from where the last read ended.
        let rest: Vec<_> = Lines::new(&text[lines[3].at..], lines[3].at, 0).collect();
        assert_eq!((rest.len(), rest[0].at), (1, lines[3].at));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A long live filled the file, and the log said nothing more.
    #[test]
    fn a_full_log_goes_on_in_a_new_one() {
        let dir = folder("full");
        let mut log = Writer::new(&dir, &at(29, 23, 0)).unwrap();
        log.put(Level::Info, "before", &at(29, 23, 0));
        log.size = PART;
        log.put(Level::Info, "too soon", &at(29, 23, 1));
        log.began = Instant::now().checked_sub(PART_EVERY).unwrap();
        log.put(Level::Info, "after", &at(29, 23, 2));
        let (now, _) = text(&dir.join(LATEST), 0).unwrap();
        assert!(now.starts_with("# 2026-12-29") && now.contains("1 lines came too fast") && now.contains("after"));
        let list = sessions(&dir);
        assert_eq!(list.len(), 2);
        let (old, _) = text(&file(&dir, &list[1].id).unwrap(), 0).unwrap();
        assert!(old.contains("before") && !dir.join(ENDED).exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_log_from_before_gets_its_days_from_when_it_ended() {
        let old = "23:59:58 [INFO] one\n00:00:03 [WARN] two\nmore of two\n";
        let end = fmt::from_local(fmt::days_from_civil(2026, 12, 30) * DAY + 10);
        let lines: Vec<_> = Lines::new(old, 0, first_day(old, end)).collect();
        assert_eq!(lines.len(), 2);
        assert_eq!((end - lines[0].secs, end - lines[1].secs), (12, 7));
        assert_eq!(lines[1].text, "two\nmore of two");
        assert!(Lines::new("not a log\n[x\n12:3\n", 0, 0).next().is_none());
    }

    #[test]
    fn a_line_names_its_part() {
        for (text, part) in [
            ("tiktok: message sent", "tiktok"),
            ("TikTok extension: x", "tiktok"),
            ("OBS 'OBS': failed", "obs"),
            ("Streamlabs Desktop: x", "obs"),
            ("Streamlabs: x", "music"),
            ("Request POST api.kick.com", "network"),
            ("[UI] x", "window"),
            ("Shortcuts: F9 pressed", "shortcuts"),
            ("é", "app"),
            ("Streamerz v1", "app"),
        ] {
            assert_eq!(source(text), part, "{text}");
        }
        assert_eq!(sources().count(), SOURCES.len() + 1);
    }

    #[test]
    fn a_file_somebody_sent_is_read_and_others_are_not() {
        let dir = folder("sent");
        let sent = dir.join("hers.log.gz");
        std::fs::write(&sent, gzip(b"10:00:00 [ERROR] kick: x\n10:00:01 [IN")).unwrap();
        let id = format!("file:{}", sent.display());
        let (text, end) = text(&file(&dir, &id).unwrap(), 0).unwrap();
        assert_eq!(text, "10:00:00 [ERROR] kick: x\n", "only whole lines");
        assert!(end > 0);
        assert!(file(&dir, "file:/home/me/streamerz.json").is_none());
        assert!(file(&dir, "../../etc/passwd").is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn what_a_person_sends_has_the_last_days_and_the_state() {
        let dir = folder("bundle");
        std::fs::write(dir.join("5.log.gz"), gzip(b"10:00:00 [INFO] long ago\n")).unwrap();
        let evening_before = fmt::now_secs() - 100_000;
        std::fs::write(
            dir.join(format!("{evening_before}.log.gz")),
            gzip(b"10:00:00 [INFO] the run before\n"),
        )
        .unwrap();
        Writer::new(&dir, &fmt::now())
            .unwrap()
            .put(Level::Info, "this run access_token=abc", &fmt::now());
        std::fs::write(dir.join("all.log.gz"), bundle(&dir, "Now\nTikTok: connected")).unwrap();
        let (all, _) = text(&dir.join("all.log.gz"), 0).unwrap();
        assert!(!all.contains("long ago") && !all.contains("abc"), "{all}");
        let lines: Vec<_> = Lines::new(&all, 0, first_day(&all, 0)).map(|l| l.text).collect();
        assert_eq!(lines.len(), 3, "{all}");
        assert!(lines[0].contains("before") && lines[2].contains("TikTok: connected"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

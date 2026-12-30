//! Crash reports, beside the logs (`logs.rs`): one for every panic, and for a run that ended without a word.
//! A report nobody has dealt with is offered at the next start as a prefilled GitHub issue.

use std::collections::{BTreeMap, VecDeque};
#[cfg(unix)]
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Crash reports kept.
const KEEP_CRASHES: usize = 20;

fn dir() -> PathBuf {
    crate::logs::folder()
}

/// How many of the last things done are kept.
const STEPS: usize = 40;

/// What the user was doing: the last things done in the window and the state around them. Kept in
/// `logs/context.txt` as it changes, so a run that dies without a panic (killed, the display ended it) is
/// understood too.
#[derive(Default)]
struct Trail {
    steps: VecDeque<(String, String)>,
    facts: BTreeMap<&'static str, String>,
}

static TRAIL: Mutex<Option<Trail>> = Mutex::new(None);
static STARTED: Mutex<Option<std::time::Instant>> = Mutex::new(None);

/// Notes something the user did ("opened page Chat"), newest last.
pub fn step(text: &str) {
    let body = {
        let Ok(mut guard) = TRAIL.lock() else { return };
        let t = guard.get_or_insert_with(Trail::default);
        if t.steps.len() >= STEPS {
            t.steps.pop_front();
        }
        t.steps
            .push_back((crate::fmt::date(&crate::fmt::now(), "HH:mm:ss"), text.to_string()));
        private(&trail_text(t))
    };
    // Only once the log runs (a test or a tool has no run to describe).
    if crate::logs::running() {
        let _ = std::fs::write(dir().join("context.txt"), body);
    }
}

/// Notes how things stand ("page", "window"...): replaces the last value of `key`.
pub fn fact(key: &'static str, value: &str) {
    if let Ok(mut t) = TRAIL.lock() {
        t.get_or_insert_with(Trail::default)
            .facts
            .insert(key, value.to_string());
    }
}

/// The system Streamerz runs on, in a line: what a bug may depend on.
pub(crate) fn system() -> String {
    let mut parts = vec![format!("{} {}", std::env::consts::OS, std::env::consts::ARCH)];
    if let Some(name) = std::fs::read_to_string("/etc/os-release").ok().and_then(|t| {
        t.lines()
            .find_map(|l| l.strip_prefix("PRETTY_NAME=").map(str::to_string))
    }) {
        parts.push(name.trim_matches('"').to_string());
    }
    for (label, var) in [("desktop", "XDG_CURRENT_DESKTOP"), ("session", "XDG_SESSION_TYPE")] {
        if let Ok(v) = std::env::var(var) {
            parts.push(format!("{label} {v}"));
        }
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Registry::HKEY_LOCAL_MACHINE;
        let about = |name| {
            let key = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
            crate::tray::reg_text(HKEY_LOCAL_MACHINE, key, name).unwrap_or_default()
        };
        parts.push(windows_name(&about("CurrentBuild"), &about("DisplayVersion")));
    }
    #[cfg(not(windows))]
    parts.push(
        display_description(
            std::env::var_os("WAYLAND_DISPLAY").is_some(),
            std::env::var_os("DISPLAY").is_some(),
        )
        .into(),
    );
    if crate::update::appimage().is_some() {
        parts.push("AppImage".into());
    }
    parts.join(", ")
}

/// Windows still calls 11 "Windows 10" in the registry: only the build tells.
#[cfg(any(windows, test))]
fn windows_name(build: &str, release: &str) -> String {
    let eleven = build.parse::<u32>().is_ok_and(|build| build >= 22_000);
    format!("Windows {} {release} (build {build})", if eleven { 11 } else { 10 })
}

#[cfg(not(windows))]
fn display_description(wayland: bool, x11: bool) -> &'static str {
    match (wayland, x11) {
        (true, true) => "Wayland and X11 available",
        (true, false) => "Wayland",
        (false, true) => "X11",
        _ => "no display",
    }
}

/// Resident memory in MB (Linux), for a report.
pub(crate) fn memory_mb() -> Option<u64> {
    let t = std::fs::read_to_string("/proc/self/statm").ok()?;
    let pages: u64 = t.split_whitespace().nth(1)?.parse().ok()?;
    Some(pages * 4096 / 1_000_000)
}

/// How long this run has lasted, in seconds.
pub(crate) fn running_for() -> u64 {
    STARTED
        .lock()
        .ok()
        .and_then(|s| s.map(|i| i.elapsed().as_secs()))
        .unwrap_or(0)
}

/// The context of a report: system, how long it ran, the state, then the last steps.
fn trail_text(t: &Trail) -> String {
    let mut out = String::from("Context:\n");
    out += &format!("  System: {}\n", system());
    let up = STARTED.lock().ok().and_then(|s| s.map(|i| i.elapsed().as_secs()));
    if let Some(s) = up {
        out += &format!("  Running for: {}h {:02}m\n", s / 3600, s / 60 % 60);
    }
    if let Some(mb) = memory_mb() {
        out += &format!("  Memory: {mb} MB\n");
    }
    for (k, v) in &t.facts {
        out += &format!("  {k}: {v}\n");
    }
    out += "Last steps (newest last):\n";
    if t.steps.is_empty() {
        out += "  (none)\n";
    }
    for (at, what) in &t.steps {
        out += &format!("  {at} {what}\n");
    }
    out
}

/// The context as it stands now.
fn context() -> String {
    live_context().unwrap_or_else(|| trail_text(&Trail::default()))
}

/// The saved trail is a fallback when the current process cannot read its own trail.
fn live_context() -> Option<String> {
    TRAIL.try_lock().ok()?.as_ref().map(trail_text)
}

/// Starts this run's log: the last one is gzipped away, the oldest ones deleted. Call once, early.
pub fn start() {
    if let Ok(mut s) = STARTED.lock() {
        *s = Some(std::time::Instant::now());
    }
    let dir = dir();
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    crate::comeback::start(&dir);
    // The last run left its marker: it never got to quit. Whatever it said last is the report.
    let running = dir.join("running");
    // The trail was once taken for a report (an old bug): it isn't one.
    let _ = std::fs::remove_file(dir.join("context.reported"));
    // One that this run was started for may still be ending: it crashed all the same.
    if running.exists() && (crate::comeback::after_crash() || !still_running(&running)) {
        let tail = |name: &str, n: usize| {
            let t = std::fs::read_to_string(dir.join(name)).unwrap_or_default();
            let lines: Vec<&str> = t.lines().collect();
            lines[lines.len().saturating_sub(n)..].join("\n")
        };
        let context = std::fs::read_to_string(dir.join("context.txt")).unwrap_or_default();
        let body = private(&unclean_report(
            &tail("latest.log", 60),
            &tail("stderr.log", 20),
            &context,
        ));
        let _ = std::fs::write(unique_crash_path(&dir, "crash-"), body);
        keep(&dir, "crash-", ".txt", KEEP_CRASHES);
    }
    // A fault writes its last words there (`comeback.rs`): they are of the last run only.
    #[cfg(windows)]
    let _ = std::fs::remove_file(dir.join("stderr.log"));
    let _ = std::fs::write(&running, std::process::id().to_string());
    crate::logs::start(&dir);
    #[cfg(unix)]
    capture_stderr(&dir);
    std::panic::set_hook({
        let previous = std::panic::take_hook();
        Box::new(move |info| {
            report(info);
            previous(info);
        })
    });
}

/// Whether the run that left the marker is still going (a second window was started): the marker holds its
/// pid, and on Linux `/proc` says whether that pid is a Streamerz.
fn still_running(marker: &Path) -> bool {
    let Some(pid) = std::fs::read_to_string(marker)
        .ok()
        .and_then(|t| t.trim().parse::<u32>().ok())
    else {
        return false;
    };
    pid != std::process::id()
        && std::fs::read_to_string(format!("/proc/{pid}/comm")).is_ok_and(|c| c.trim() == "Streamerz")
}

/// The read end of the stderr pipe, for the last read at exit.
#[cfg(unix)]
static STDERR_PIPE: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(-1);

/// Everything written to stderr, by Streamerz, a library or a program it starts (a file manager, the
/// browser), goes to the log instead of the terminal: a pipe replaces stderr and a thread reads it line by
/// line. Each line is kept in `logs/stderr.log` first, so a library that prints and then exits (a Wayland
/// protocol error) still leaves its last words for the next start's report.
#[cfg(unix)]
fn capture_stderr(dir: &Path) {
    use std::io::BufReader;
    use std::os::fd::FromRawFd;
    extern "C" {
        fn pipe(fds: *mut i32) -> i32;
        fn dup2(old: i32, new: i32) -> i32;
        fn close(fd: i32) -> i32;
        fn atexit(f: extern "C" fn()) -> i32;
    }
    let Ok(mut file) = std::fs::File::create(dir.join("stderr.log")) else {
        return;
    };
    let mut fds = [0i32; 2];
    // SAFETY: plain libc calls on a pipe we just made; dup2 copies its write end over stderr.
    unsafe {
        if pipe(fds.as_mut_ptr()) != 0 {
            return;
        }
        if dup2(fds[1], 2) < 0 {
            close(fds[0]);
            close(fds[1]);
            return;
        }
        close(fds[1]);
        STDERR_PIPE.store(fds[0], std::sync::atomic::Ordering::Relaxed);
        atexit(drain_stderr);
    }
    // SAFETY: the read end is ours alone from here on.
    let read = unsafe { std::fs::File::from_raw_fd(fds[0]) };
    let _ = std::thread::Builder::new()
        .name("stderr".into())
        .stack_size(64 * 1024)
        .spawn(move || {
            for line in stderr_lines(BufReader::new(read)) {
                let _ = writeln!(file, "{}", crate::error::redact(&line));
                if !line.trim().is_empty() {
                    crate::log(stderr_level(&line), stderr_message(line.trim_end()));
                }
            }
        });
}

/// A tool can write in the system encoding. One bad byte must not close the pipe for everyone.
#[cfg(any(unix, test))]
fn stderr_lines(input: impl std::io::BufRead) -> impl Iterator<Item = String> {
    input
        .split(b'\n')
        .map_while(Result::ok)
        .map(|line| String::from_utf8(line).unwrap_or_else(|bad| String::from_utf8_lossy(bad.as_bytes()).into_owned()))
}

/// The inherited descriptor mixes native libraries and programs opened from the
/// desktop. GLib puts the process name before the PID. Keep unidentified output
/// verbatim too. Streamerz failures have their own log, panic and exit paths.
#[cfg_attr(not(unix), allow(dead_code))]
fn stderr_message(line: &str) -> String {
    // Mesa and similar libraries already identify themselves before the severity.
    if let Some((name, message)) = line.split_once(": ") {
        if !name.is_empty()
            && name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
            && message
                .split_once(':')
                .is_some_and(|(level, _)| matches!(level, "info" | "warning" | "error" | "fatal" | "debug"))
        {
            return line.to_owned();
        }
    }
    let source = stderr_source(line);
    format!("{source}: {line}")
}

#[cfg_attr(not(unix), allow(dead_code))]
fn stderr_source(line: &str) -> &str {
    let prefix = line.trim_start_matches(['*', ' ']);
    prefix
        .strip_prefix('(')
        .and_then(|s| s.split_once("):"))
        .and_then(|(tag, _)| tag.rsplit_once(':'))
        .filter(|(name, pid)| !name.is_empty() && pid.parse::<u32>().is_ok())
        .map_or("stderr", |(name, _)| name)
}

#[cfg_attr(not(unix), allow(dead_code))]
fn stderr_level(line: &str) -> crate::Level {
    let lower = line.to_ascii_lowercase();
    // A Rust child can panic too. Our own panic hook records the fatal error separately.
    if lower.split(|c: char| !c.is_ascii_alphanumeric()).any(|word| {
        matches!(
            word,
            "error" | "fatal" | "critical" | "warning" | "warn" | "failed" | "panic" | "panicked"
        )
    }) {
        crate::Level::Warn
    } else {
        crate::Level::Info
    }
}

/// At exit: what's still in the pipe (the thread may not have read it yet) goes to `logs/stderr.log`.
#[cfg(unix)]
extern "C" fn drain_stderr() {
    extern "C" {
        fn fcntl(fd: i32, cmd: i32, arg: i32) -> i32;
    }
    use std::io::Read;
    use std::os::fd::FromRawFd;
    #[cfg(target_os = "linux")]
    const O_NONBLOCK: i32 = 0o4000;
    #[cfg(not(target_os = "linux"))]
    const O_NONBLOCK: i32 = 4;
    const F_SETFL: i32 = 4;
    let fd = STDERR_PIPE.load(std::sync::atomic::Ordering::Relaxed);
    if fd < 0 {
        return;
    }
    let mut rest = Vec::new();
    let mut buf = [0u8; 4096];
    // SAFETY: our own pipe, made non-blocking; ManuallyDrop leaves the fd open for the reading thread.
    let pipe = unsafe {
        fcntl(fd, F_SETFL, O_NONBLOCK);
        std::mem::ManuallyDrop::new(std::fs::File::from_raw_fd(fd))
    };
    while let Ok(n @ 1..) = (&*pipe).read(&mut buf) {
        rest.extend_from_slice(&buf[..n]);
    }
    if !rest.is_empty() {
        if let Ok(mut f) = std::fs::OpenOptions::new().append(true).open(dir().join("stderr.log")) {
            let clean = crate::error::redact(&String::from_utf8_lossy(&rest));
            let _ = f.write_all(clean.as_bytes());
        }
    }
}

/// A run that ended without a panic: no message, so the end of the log and of stderr.
fn unclean_report(log: &str, stderr: &str, context: &str) -> String {
    format!(
        "Streamerz {} on {} {}\nIt stopped without a crash message (killed, or the display or a library ended it).\n\n{context}\nLast stderr lines:\n{stderr}\n\nLast log lines:\n{log}\n",
        crate::brand::VERSION,
        std::env::consts::OS,
        std::env::consts::ARCH,
    )
}

/// Quits for good: the marker that says "it stopped unexpectedly" is removed first.
pub fn quit(code: i32) -> ! {
    crate::engine::shutdown_and_wait();
    finish_quit(code)
}

pub fn quit_after_restore() -> ! {
    finish_quit(0)
}

fn finish_quit(code: i32) -> ! {
    crate::comeback::leave();
    crate::logs::finish();
    crate::wait_for_saves();
    crate::hotkeys::release();
    crate::cleanup_first_words();
    let _ = std::fs::remove_file(dir().join("running"));
    crate::cleanup_dev();
    std::process::exit(code)
}

/// Deletes the oldest files of `dir` named `prefix...ext`, keeping `n`.
pub(crate) fn keep(dir: &Path, prefix: &str, ext: &str, n: usize) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut files: Vec<_> = rd
        .flatten()
        .filter(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            name.starts_with(prefix) && name.ends_with(ext)
        })
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    files.sort();
    for (_, p) in files.iter().take(files.len().saturating_sub(n)) {
        let _ = std::fs::remove_file(p);
    }
}

/// A panic's message and where it happened.
fn what_at(info: &std::panic::PanicHookInfo<'_>) -> (String, String) {
    let what = info
        .payload()
        .downcast_ref::<&str>()
        .map(|s| s.to_string())
        .or_else(|| info.payload().downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "(no message)".into());
    let at = info
        .location()
        .map_or(String::new(), |l| format!("{}:{}", l.file(), l.line()));
    (what, at)
}

/// The report of a panic: what, where, the recent log and a backtrace, with the home folder hidden.
fn text(info: &std::panic::PanicHookInfo<'_>, log: &[String]) -> String {
    let (what, at) = what_at(info);
    let thread = std::thread::current().name().unwrap_or("?").to_string();
    let trace = std::backtrace::Backtrace::force_capture();
    let report = format!(
        "Streamerz {} on {} {}\nPanic in thread '{thread}' at {at}:\n{what}\n\n{}\nBacktrace:\n{trace}\n\nLast log lines:\n{}\n",
        crate::brand::VERSION,
        std::env::consts::OS,
        std::env::consts::ARCH,
        context(),
        log.join("\n"),
    );
    private(&report)
}

/// `text` with the user's home folder and credentials hidden.
pub(crate) fn private(text: &str) -> String {
    without_home(&crate::error::redact(text)).into_owned()
}

/// `text` with the user's home folder hidden: it often has their name.
pub(crate) fn without_home(text: &str) -> std::borrow::Cow<'_, str> {
    static HOMES: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    let homes = HOMES.get_or_init(|| {
        let home = std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE"));
        let short = std::env::var("TEMP").ok().and_then(|temp| short_home(&temp));
        home.into_iter().chain(short).collect()
    });
    homes
        .iter()
        .fold(text.into(), |text, home| match hide_home(&text, home) {
            std::borrow::Cow::Owned(hidden) => hidden.into(),
            std::borrow::Cow::Borrowed(_) => text,
        })
}

/// The home folder as Windows shortens it for a long name, which is how its Temp folder is often written.
fn short_home(temp: &str) -> Option<String> {
    let (home, _) = temp.split_once(r"\AppData\")?;
    home.contains('~').then(|| home.to_owned())
}

fn hide_home<'a>(text: &'a str, home: &str) -> std::borrow::Cow<'a, str> {
    if home.len() <= 3 {
        return text.into();
    }
    let (mut out, mut from, mut at) = (String::new(), 0, 0);
    while at < text.len() {
        if let Some(length) = home_at(&text.as_bytes()[at..], home) {
            out += &text[from..at];
            out.push('~');
            at += length;
            from = at;
        } else {
            at += 1;
        }
    }
    if from == 0 {
        return text.into();
    }
    (out + &text[from..]).into()
}

/// The length of the home folder at the start of `text`, if it is there. Windows' is also written in either case, with
/// `/`, with `\\` inside JSON and with `%20` and the like in an address.
fn home_at(text: &[u8], home: &str) -> Option<usize> {
    let windows = home.contains('\\');
    let hex = |byte: u8| [byte >> 4, byte & 15].map(|half| b"0123456789abcdef"[usize::from(half)]);
    let mut at = 0;
    for &wanted in home.as_bytes() {
        let rest = &text[at..];
        at += match wanted {
            b'\\' if rest.starts_with(br"\\") => 2,
            b'\\' if rest.starts_with(b"/") => 1,
            _ if rest.len() > 2 && rest[0] == b'%' && rest[1..3].eq_ignore_ascii_case(&hex(wanted)) => 3,
            _ if rest.first() == Some(&wanted) => 1,
            _ if windows && rest.first()?.eq_ignore_ascii_case(&wanted) => 1,
            _ => return None,
        };
    }
    Some(at)
}

fn report(info: &std::panic::PanicHookInfo<'_>) {
    // The log file says it too. Never waits: the panic may have come while writing a line.
    let (what, at) = what_at(info);
    crate::logs::last_line(crate::Level::Fatal, &format!("{} ({at})", private(&what)));
    let log = crate::log_tail_try(60);
    let body = text(info, &log);
    let dir = dir();
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(unique_crash_path(&dir, "crash-"), body);
    // This report says it; the next start needn't make another from the marker.
    let _ = std::fs::remove_file(dir.join("running"));
    keep(&dir, "crash-", ".txt", KEEP_CRASHES);
    keep(&dir, "crash-", ".reported", KEEP_CRASHES);
    // The report is written: now keep what would be lost, and go on in a new copy.
    crate::engine::save_and_wait();
    crate::wait_for_saves_within(std::time::Duration::from_secs(3));
    crate::comeback::again();
}

fn unique_crash_path_for(dir: &Path, prefix: &str, stamp: &str, pid: u32) -> PathBuf {
    for seq in 0..1000u32 {
        let name = if seq == 0 {
            format!("{prefix}{stamp}.txt")
        } else {
            format!("{prefix}{stamp}-{pid}-{seq}.txt")
        };
        let candidate = dir.join(name);
        if !candidate.exists() && !candidate.with_extension("reported").exists() {
            return candidate;
        }
    }
    dir.join(format!("{prefix}{stamp}-{pid}-overflow.txt"))
}

fn unique_crash_path(dir: &Path, prefix: &str) -> PathBuf {
    let stamp = crate::fmt::date(&crate::fmt::now(), "yyyyMMdd-HHmmss");
    unique_crash_path_for(dir, prefix, &stamp, std::process::id())
}

/// Logs a UI process panic to the unified backend log and saves/enriches `crash-ui-*.txt`.
pub fn record_ui_panic(
    thread: &str,
    location: &str,
    message: &str,
    context: &str,
    backtrace: &str,
    existing_path: Option<&Path>,
) -> PathBuf {
    crate::fatal_ui(format!(
        "Panic in thread '{thread}' at {}: {}",
        if location.is_empty() { "?" } else { location },
        private(message)
    ));
    let log = crate::log_tail_try(60);
    record_ui_panic_in(
        &dir(),
        thread,
        location,
        message,
        context,
        backtrace,
        existing_path,
        &log,
    )
}

#[allow(clippy::too_many_arguments)]
fn record_ui_panic_in(
    dir: &Path,
    thread: &str,
    location: &str,
    message: &str,
    context: &str,
    backtrace: &str,
    existing_path: Option<&Path>,
    log: &[String],
) -> PathBuf {
    let _ = std::fs::create_dir_all(dir);
    let log_section = if log.is_empty() {
        String::new()
    } else {
        format!("\nLast log lines:\n{}\n", private(&log.join("\n")))
    };

    if let Some(existing) = existing_path.filter(|p| p.parent() == Some(dir) && p.is_file()) {
        if let Ok(mut content) = std::fs::read_to_string(existing) {
            if !content.contains("\nLast log lines:\n") && !log_section.is_empty() {
                if !content.ends_with('\n') {
                    content.push('\n');
                }
                content.push_str(&log_section);
                let _ = std::fs::write(existing, private(&content));
            }
            keep(dir, "crash-", ".txt", KEEP_CRASHES);
            keep(dir, "crash-", ".reported", KEEP_CRASHES);
            return existing.to_path_buf();
        }
    }

    let report = format!(
        "Streamerz {} on {} {}\nPanic in UI thread '{thread}' at {location}:\n{message}\n\n{context}\nBacktrace:\n{backtrace}\n{log_section}",
        crate::brand::VERSION,
        std::env::consts::OS,
        std::env::consts::ARCH,
    );
    let path = unique_crash_path(dir, "crash-ui-");
    let _ = std::fs::write(&path, private(&report));
    keep(dir, "crash-", ".txt", KEEP_CRASHES);
    keep(dir, "crash-", ".reported", KEEP_CRASHES);
    path
}

/// Logs an unexpected UI process termination (without a Rust panic frame) and writes `crash-ui-*.txt`.
pub fn record_ui_unclean(status: &str) -> PathBuf {
    crate::fatal_ui(format!("Stopped unexpectedly ({status})"));
    let log = crate::log_tail_try(60);
    record_ui_unclean_in(&dir(), status, &log, live_context())
}

fn record_ui_unclean_in(dir: &Path, status: &str, log: &[String], live: Option<String>) -> PathBuf {
    let _ = std::fs::create_dir_all(dir);
    let tail_file = |name: &str, n: usize| {
        let t = std::fs::read_to_string(dir.join(name)).unwrap_or_default();
        let lines: Vec<&str> = t.lines().collect();
        lines[lines.len().saturating_sub(n)..].join("\n")
    };
    let ctx = live
        .or_else(|| {
            std::fs::read_to_string(dir.join("context.txt"))
                .ok()
                .filter(|text| !text.trim().is_empty())
        })
        .unwrap_or_else(|| trail_text(&Trail::default()));
    let stderr = tail_file("stderr.log", 40);
    let report = format!(
        "Streamerz {} on {} {}\nUI stopped without a crash message ({status}).\n\n{ctx}\nLast stderr lines:\n{stderr}\n\nLast log lines:\n{}\n",
        crate::brand::VERSION,
        std::env::consts::OS,
        std::env::consts::ARCH,
        log.join("\n"),
    );
    let path = unique_crash_path(dir, "crash-ui-");
    let _ = std::fs::write(&path, private(&report));
    keep(dir, "crash-", ".txt", KEEP_CRASHES);
    keep(dir, "crash-", ".reported", KEEP_CRASHES);
    path
}

/// The newest crash report nobody has dealt with, and its text. Only `crash-*.txt`: the folder also holds
/// the trail (`context.txt`), which is no report.
fn pending() -> Option<(PathBuf, String)> {
    pending_in(&dir())
}

fn pending_in(dir: &Path) -> Option<(PathBuf, String)> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("crash-"))
                && p.extension().is_some_and(|x| x == "txt")
        })
        .collect();
    found.sort();
    let path = found.pop()?;
    let body = std::fs::read_to_string(&path).ok()?;
    Some((path, body))
}

/// The first `n` chars of `text`.
fn head(text: &str, n: usize) -> String {
    text.chars().take(n).collect()
}

/// The last `n` chars of `text`.
fn tail(text: &str, n: usize) -> String {
    let skip = text.chars().count().saturating_sub(n);
    text.chars().skip(skip).collect()
}

/// The issue's address: what happened first (the message, the system, what the user was doing), then the
/// start of the backtrace and the end of the log, cut to fit (the full report stays in the logs folder).
fn issue_url(report: &str) -> String {
    let (top, rest) = report.split_once("\nBacktrace:\n").unwrap_or((report, ""));
    let (trace, log) = rest.split_once("\nLast log lines:\n").unwrap_or((rest, ""));
    if rest.is_empty() {
        // No panic message: the log tail is what there is.
        let (top, log) = report.split_once("\nLast log lines:\n").unwrap_or((report, ""));
        return issue_address(&head(top, 2000), "", &tail(log, 1200));
    }
    issue_address(&head(top, 2000), &head(trace, 900), &tail(log, 600))
}

fn issue_address(top: &str, trace: &str, log: &str) -> String {
    let section = |name: &str, text: &str| {
        if text.trim().is_empty() {
            String::new()
        } else {
            format!(
                "<details><summary>{name}</summary>\n\n```\n{}\n```\n</details>\n\n",
                text.trim_end()
            )
        }
    };
    let body = format!(
        "**What were you doing when it closed?**\n\n\n\n**What did you expect to happen?**\n\n\n\n{}{}{}The full report is in the logs folder (Crashes page, Open folder): attach it if it helps.\n",
        section("Crash report", top),
        section("Backtrace (start)", trace),
        section("Last log lines", log),
    );
    format!(
        "https://github.com/{}/issues/new?labels=crash&title={}&body={}",
        crate::brand::REPO,
        crate::commands::url_encode(&format!("Crash in {}", crate::brand::VERSION)),
        crate::commands::url_encode(&body)
    )
}

/// A crash report, for the Crashes page.
pub struct Report {
    pub path: PathBuf,
    /// When it was written (unix seconds).
    pub made: i64,
    /// The version that crashed, and what it said (or that it said nothing).
    pub version: String,
    pub what: String,
    /// Offered at a start already (and reported or dismissed).
    pub seen: bool,
}

impl Report {
    pub fn text(&self) -> String {
        std::fs::read_to_string(&self.path).unwrap_or_default()
    }
}

/// The version and the message of a report's text.
fn summary(text: &str) -> (String, String) {
    let mut lines = text.lines();
    let version = lines
        .next()
        .and_then(|l| l.strip_prefix("Streamerz "))
        .and_then(|l| l.split(" on ").next())
        .unwrap_or("")
        .to_string();
    let what = match lines.next() {
        Some(l) if l.starts_with("Panic in") => lines.next().unwrap_or(l),
        Some(l) => l,
        None => "",
    };
    (version, what.to_string())
}

/// The crash reports, newest first.
pub fn reports() -> Vec<Report> {
    let Ok(rd) = std::fs::read_dir(dir()) else {
        return Vec::new();
    };
    let mut out: Vec<Report> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            name.starts_with("crash-") && (name.ends_with(".txt") || name.ends_with(".reported"))
        })
        .map(|path| {
            let made = std::fs::metadata(&path)
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_secs() as i64);
            let head: String = std::fs::read_to_string(&path)
                .unwrap_or_default()
                .lines()
                .take(3)
                .collect::<Vec<_>>()
                .join("\n");
            let (version, what) = summary(&head);
            let seen = path.extension().is_some_and(|x| x == "reported");
            Report {
                path,
                made,
                version,
                what,
                seen,
            }
        })
        .collect();
    out.sort_by(|a, b| b.made.cmp(&a.made).then_with(|| b.path.cmp(&a.path)));
    out
}

/// Opens a prefilled GitHub issue for `r`, and marks it seen.
pub fn report_on_github(r: &Report) {
    crate::oauth::open_browser(&issue_url(&r.text()));
    if !r.seen {
        let _ = std::fs::rename(&r.path, r.path.with_extension("reported"));
    }
}

pub fn delete(r: &Report) -> Result<(), String> {
    std::fs::remove_file(&r.path).map_err(|e| format!("{}: {e}", r.path.display()))
}

/// The folder with the logs and the crash reports.
pub fn folder() -> PathBuf {
    dir()
}

/// At start: if the last run left a crash report, offers to report it. Either answer settles it.
pub async fn offer() {
    use crate::i18n::tr;
    // It came back by itself, maybe in the middle of a stream: asked at the next start.
    if crate::comeback::after_crash() {
        return;
    }
    let Some((path, body)) = pending() else { return };
    let yes = crate::host::confirm(tr("crash.ask").to_string(), tr("crash.dismiss"), tr("crash.report"))
        .await
        .unwrap_or(false);
    let _ = std::fs::rename(&path, path.with_extension("reported"));
    if yes {
        crate::oauth::open_browser(&issue_url(&body));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crash_text_hides_credentials_from_panic_and_stderr() {
        assert_eq!(
            private("Panic: password='with spaces'\nLast stderr line: Authorization: Bearer hidden"),
            "Panic: password='***'\nLast stderr line: Authorization: Bearer ***"
        );
    }

    #[test]
    fn windows_is_named_by_its_build() {
        assert_eq!(windows_name("26200", "25H2"), "Windows 11 25H2 (build 26200)");
        assert_eq!(windows_name("19045", "22H2"), "Windows 10 22H2 (build 19045)");
    }

    #[test]
    fn a_report_says_its_version_and_message() {
        let panic =
            "Streamerz 1.0.0 on linux x86_64\nPanic in thread 'main' at src/main.rs:9:\nInvalid box\n\nBacktrace:";
        assert_eq!(summary(panic), ("1.0.0".into(), "Invalid box".into()));
        let quiet = unclean_report("", "", "");
        let (v, what) = summary(&quiet);
        assert!(!v.is_empty() && what.starts_with("It stopped without a crash message"));
    }

    #[test]
    fn the_issue_address_is_short_and_carries_the_report() {
        let long = "line of the report\n".repeat(2000);
        let url = issue_url(&long);
        assert!(url.len() < 8000, "{}", url.len());
        assert!(url.starts_with("https://github.com/") && url.contains("labels=crash"));
        assert!(url.contains("line+of+the+report"));
    }

    #[test]
    fn a_run_that_never_quit_is_reported_with_its_last_words() {
        let r = unclean_report(
            "12:00:01 connected",
            "[destroyed object]: error 0: Invalid box",
            "Context:\n  page: Chat\n",
        );
        assert!(
            r.contains("without a crash message")
                && r.contains("Invalid box")
                && r.contains("12:00:01")
                && r.contains("page: Chat")
        );
    }

    #[test]
    fn the_context_says_the_last_steps_and_the_state() {
        fact("Page", "Chat");
        for i in 0..STEPS + 5 {
            step(&format!("did {i}"));
        }
        let c = context();
        assert!(c.contains("System:") && c.contains("Page: Chat"));
        assert!(c.contains(&format!("did {}", STEPS + 4)) && !c.contains("did 0\n"));
    }

    #[test]
    fn the_issue_leads_with_the_context_and_cuts_the_rest() {
        let report = format!(
            "Streamerz 1.1.0 on linux x86_64\nPanic in thread 'main' at a.rs:1:\nboom\n\nContext:\n  Page: Chat\n\nBacktrace:\n{}\nLast log lines:\n{}",
            "frame\n".repeat(900),
            "log line\n".repeat(900)
        );
        let url = issue_url(&report);
        assert!(url.len() < 9000, "{}", url.len());
        assert!(url.contains("Page") && url.contains("expect") && url.contains("Context"));
        assert!(url.find("Context").unwrap() < url.find("frame").unwrap());
    }

    #[test]
    fn only_crash_reports_are_offered() {
        let d = std::env::temp_dir().join(format!("streamerz-pending-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("context.txt"), "Context:").unwrap();
        std::fs::write(d.join("crash-20260101-000000.reported"), "old").unwrap();
        assert!(
            pending_in(&d).is_none(),
            "the trail and a dealt-with report aren't pending"
        );
        std::fs::write(d.join("crash-20260102-000000.txt"), "new").unwrap();
        assert_eq!(pending_in(&d).unwrap().1, "new");
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_live_run_isnt_a_crash() {
        let d = std::env::temp_dir().join(format!("streamerz-marker-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let m = d.join("running");
        // A pid that isn't running (or isn't Streamerz) left the marker: it crashed.
        std::fs::write(&m, "999999999").unwrap();
        assert!(!still_running(&m));
        std::fs::write(&m, "garbage").unwrap();
        assert!(!still_running(&m));
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn malformed_stderr_does_not_lose_the_next_line() {
        let lines: Vec<_> = stderr_lines(&b"one\xff\ntwo\n"[..]).collect();
        assert_eq!(lines, ["one\u{fffd}", "two"]);
    }

    #[test]
    fn stderr_lines_get_a_level() {
        use crate::Level;
        assert_eq!(
            stderr_level("** (org.gnome.Nautilus:1): WARNING **: GDK backend forced"),
            Level::Warn
        );
        assert_eq!(stderr_level("(x:1): Gtk-CRITICAL **: assertion failed"), Level::Warn);
        assert_eq!(
            stderr_source("** (WebKitWebProcess:2): WARNING **: stopped"),
            "WebKitWebProcess"
        );
        assert_eq!(stderr_level("thread 'worker' panicked at src/main.rs:42"), Level::Warn);
        let mesa = "MESA-EGL: warning: DRI3 error";
        assert_eq!(stderr_message(mesa), mesa);
        assert_eq!(stderr_message("a diagnostic"), "stderr: a diagnostic");
        assert_eq!(stderr_level("tool: fatal error"), Level::Warn);
        assert_eq!(stderr_level("an errorless run"), Level::Info);
        assert_eq!(
            stderr_level("** Message: Connecting to org.freedesktop.Tracker3"),
            Level::Info
        );
    }

    #[test]
    fn the_home_folder_is_hidden() {
        assert_eq!(hide_home("at /home/someone/x.rs", "/home/someone"), "at ~/x.rs");
        assert_eq!(hide_home("at /x.rs", "/"), "at /x.rs");
        assert_eq!(
            hide_home("at /home/Someone/x.rs", "/home/someone"),
            "at /home/Someone/x.rs"
        );
        // Every way Windows' own is written.
        let home_folder = r"C:\Users\user Conceição";
        for (text, hidden) in [
            (
                r"config: C:\Users\user Conceição\s.json, twice C:\Users\user Conceição",
                r"config: ~\s.json, twice ~",
            ),
            (r"can't read c:\users\USER Conceição\clip.mp4", r"can't read ~\clip.mp4"),
            (
                r#"{"path":"C:\\Users\\user Conceição\\a.mp3"}"#,
                r#"{"path":"~\\a.mp3"}"#,
            ),
            ("file:///C:/Users/user%20Conceição/a.png", "file:///~/a.png"),
            ("file:///C:/Users/user%20Concei%C3%A7%C3%A3o/a.png", "file:///~/a.png"),
            (r"C:\Users\you\ç.png and Cç", r"C:\Users\you\ç.png and Cç"),
        ] {
            assert_eq!(hide_home(text, home_folder), hidden);
        }
        let short = short_home(r"C:\Users\USERCO~1\AppData\Local\Temp").unwrap();
        assert_eq!(hide_home(r"at C:\Users\USERCO~1\x", &short), r"at ~\x");
        assert_eq!(short_home(r"C:\Users\user\AppData\Local\Temp"), None);
    }

    #[test]
    fn only_the_newest_files_are_kept() {
        let d = std::env::temp_dir().join(format!("streamerz-crash-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        for i in 0..5 {
            std::fs::write(d.join(format!("{i}.log.gz")), "x").unwrap();
            std::thread::sleep(std::time::Duration::from_millis(15));
        }
        keep(&d, "", "log.gz", 2);
        let mut left: Vec<_> = std::fs::read_dir(&d)
            .unwrap()
            .flatten()
            .map(|e| e.file_name())
            .collect();
        left.sort();
        assert_eq!(left, ["3.log.gz", "4.log.gz"]);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn ui_exit_reports_prefer_current_context_to_the_last_saved_step() {
        let path = std::env::temp_dir().join(format!("streamerz-ui-trail-{}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        std::fs::write(path.join("context.txt"), "Context:\n  UI page: Actions\n").unwrap();
        let report = record_ui_unclean_in(&path, "exit status: 1", &[], Some("Context:\n  UI page: Chat\n".into()));
        let body = std::fs::read_to_string(report).unwrap();
        assert!(body.contains("UI page: Chat"));
        assert!(!body.contains("UI page: Actions"));
        std::fs::remove_dir_all(&path).unwrap();
    }

    #[test]
    fn ui_crash_paths_and_reports_do_not_collide_and_parse_cleanly() {
        let d = std::env::temp_dir().join(format!("streamerz-ui-crash-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();

        let p0 = unique_crash_path_for(&d, "crash-ui-", "20260401-120000", 42);
        assert_eq!(p0.file_name().unwrap(), "crash-ui-20260401-120000.txt");
        std::fs::write(&p0, "first").unwrap();
        let p1 = unique_crash_path_for(&d, "crash-ui-", "20260401-120000", 42);
        assert_eq!(p1.file_name().unwrap(), "crash-ui-20260401-120000-42-1.txt");
        std::fs::write(p1.with_extension("reported"), "seen").unwrap();
        let p2 = unique_crash_path_for(&d, "crash-ui-", "20260401-120000", 42);
        assert_eq!(p2.file_name().unwrap(), "crash-ui-20260401-120000-42-2.txt");

        // Enriching an existing report written by the UI process appends Last log lines without overwriting it.
        let child_written = d.join("crash-ui-child.txt");
        std::fs::write(
            &child_written,
            "Streamerz 1.9.0 on linux x86_64\nPanic in UI thread 'main' at form.rs:10:\nslider boom\n\nContext:\n  UI page: Overlays\n\nBacktrace:\nframe 0\n",
        )
        .unwrap();
        let enriched = record_ui_panic_in(
            &d,
            "main",
            "form.rs:10",
            "slider boom",
            "Context:\n",
            "frame 0",
            Some(&child_written),
            &["[INFO] [UI] navigated".into(), "[FATAL] [UI] boom".into()],
        );
        assert_eq!(enriched, child_written);
        let body = std::fs::read_to_string(&enriched).unwrap();
        assert!(body.contains("Last log lines:\n[INFO] [UI] navigated\n[FATAL] [UI] boom"));
        assert_eq!(summary(&body), ("1.9.0".into(), "slider boom".into()));

        // Without a pre-written child report (e.g. abrupt SIGKILL/abort), record_ui_unclean builds one from context and stderr.
        std::fs::write(d.join("context.txt"), "Context:\n  UI page: Overlays\n").unwrap();
        std::fs::write(d.join("stderr.log"), "Wayland protocol error\n").unwrap();
        let created = record_ui_panic_in(
            &d,
            "main",
            "app.rs:5",
            "direct panic",
            "Context:\n  UI page: Overlays\n",
            "bt",
            None,
            &["[WARN] [UI] warning".into()],
        );
        assert!(created.file_name().unwrap().to_string_lossy().starts_with("crash-ui-"));
        let created_body = std::fs::read_to_string(&created).unwrap();
        assert_eq!(summary(&created_body).1, "direct panic");

        // Sleep or distinct name ensured by unique_crash_path for unclean exit too.
        let unclean = record_ui_unclean_in(&d, "exit status: 139", &["[FATAL] [UI] signal".into()], None);
        assert_ne!(unclean, created);
        let unclean_body = std::fs::read_to_string(&unclean).unwrap();
        assert!(unclean_body.contains("Wayland protocol error"), "{unclean_body}");
        assert!(unclean_body.contains("UI page: Overlays"), "{unclean_body}");
        assert_eq!(
            summary(&unclean_body).1,
            "UI stopped without a crash message (exit status: 139)."
        );

        let _ = std::fs::remove_dir_all(&d);
    }
}

//! A crash isn't the end of a stream: Streamerz starts itself again at once, hidden when its window was,
//! and everything reconnects. A panic, a fault in a library and (on Windows) whatever else ends it badly
//! are covered; being killed from outside isn't. One that keeps crashing stays closed after a few times.

use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// The argument of a copy started by a crash.
pub const FLAG: &str = "--after-crash";
/// What this copy was started with that its replacement decides for itself.
const OURS: [&str; 3] = ["--restart-handover", FLAG, "--hidden"];
/// Crashes in this many seconds before it stays closed.
const WINDOW: u64 = 10 * 60;
const MOST: usize = 3;

/// Whether a crash from now on starts a replacement. Off once one was started.
static READY: AtomicBool = AtomicBool::new(false);
/// When the last run was last seen alive, in milliseconds. 0: not known.
static ALIVE: AtomicU64 = AtomicU64::new(0);
/// This crash was one of too many.
static LAST: AtomicBool = AtomicBool::new(false);

fn started_with(flag: &str) -> bool {
    std::env::args_os().any(|arg| arg == flag)
}

/// Whether this copy was started by a crash of the one before.
pub fn after_crash() -> bool {
    started_with(FLAG)
}

/// Whether this copy took over from another a moment ago (a crash, an update).
pub fn took_over() -> bool {
    started_with("--restart-handover")
}

/// When the last run was last seen alive (Unix milliseconds), for what counts time.
pub fn alive_until() -> Option<u64> {
    Some(ALIVE.load(Ordering::Relaxed)).filter(|at| *at > 0)
}

/// The arguments of a replacement.
fn arguments(now: impl Iterator<Item = std::ffi::OsString>, hidden: bool) -> Vec<std::ffi::OsString> {
    let mut args: Vec<_> = now.filter(|arg| !OURS.iter().any(|ours| arg == ours)).collect();
    args.extend(["--restart-handover".into(), FLAG.into()]);
    if hidden {
        args.push("--hidden".into());
    }
    args
}

/// Notes a crash at `now` in the list of them (Unix seconds, one a line). How many were lately.
fn note(list: &str, now: u64, crashed: bool) -> (String, usize) {
    let mut times: Vec<u64> = list
        .lines()
        .filter_map(|line| line.parse().ok())
        .filter(|at| now.saturating_sub(*at) < WINDOW)
        .collect();
    if crashed {
        times.push(now);
    }
    let text = times.iter().map(|at| format!("{at}\n")).collect();
    (text, times.len())
}

/// At start, before the logs of the last run are touched.
pub fn start(logs: &Path) {
    let now = crate::fmt::now_ms();
    let seen = std::fs::read_dir(logs)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|file| file.metadata().ok()?.modified().ok())
        .filter_map(|at| at.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|at| at.as_millis() as u64)
        .max();
    ALIVE.store(if after_crash() { now } else { seen.unwrap_or(0) }, Ordering::Relaxed);
    if crate::brand::IS_DEV {
        return;
    }
    let file = logs.join("restarts");
    let known = std::fs::read_to_string(&file).unwrap_or_default();
    let (list, lately) = note(&known, now / 1_000, after_crash());
    if list != known {
        let _ = std::fs::write(&file, list);
    }
    LAST.store(lately >= MOST, Ordering::Relaxed);
    if lately < MOST {
        #[cfg(target_os = "linux")]
        faults::watch();
        #[cfg(windows)]
        windows_restart(true);
        READY.store(true, Ordering::Relaxed);
    }
}

/// After a panic was reported and what could be saved was: starts the replacement. It waits for this
/// one to be gone.
pub fn again() {
    if !READY.swap(false, Ordering::SeqCst) {
        return;
    }
    // Windows would start one too.
    #[cfg(windows)]
    windows_restart(false);
    let Some(exe) = crate::update::exe() else { return };
    let mut command = std::process::Command::new(exe);
    command.args(arguments(std::env::args_os().skip(1), !crate::host::attached()));
    for name in crate::update::APPIMAGE_VARS {
        command.env_remove(name);
    }
    use std::process::Stdio;
    let _ = command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

/// It quits because it was asked to: whatever goes wrong on the way out starts nothing.
pub fn leave() {
    READY.store(false, Ordering::SeqCst);
    #[cfg(windows)]
    windows_restart(false);
}

/// Tells once that it came back, without opening anything over what the person is doing.
pub fn tell() {
    if after_crash() {
        let text = if LAST.load(Ordering::Relaxed) {
            "crash.back_last"
        } else {
            "crash.back"
        };
        let text = crate::i18n::lookup(text).unwrap_or_default();
        crate::warn(text.into());
        crate::notify::critical("Streamerz", text);
    }
}

/// Asks Windows to start Streamerz again when it ends badly without a panic (a fault in a library), or not to.
#[cfg(windows)]
fn windows_restart(on: bool) {
    use windows_sys::Win32::System::Recovery::{
        RegisterApplicationRestart, UnregisterApplicationRestart, RESTART_NO_HANG, RESTART_NO_PATCH, RESTART_NO_REBOOT,
    };
    // SAFETY: a NUL-terminated string that Windows copies.
    unsafe {
        if on {
            let line = arguments(std::env::args_os().skip(1), true)
                .iter()
                .map(|arg| format!("\"{}\"", arg.to_string_lossy().replace('"', "")))
                .collect::<Vec<_>>()
                .join(" ");
            let line: Vec<u16> = line.encode_utf16().chain([0]).collect();
            RegisterApplicationRestart(line.as_ptr(), RESTART_NO_HANG | RESTART_NO_PATCH | RESTART_NO_REBOOT);
        } else {
            UnregisterApplicationRestart();
        }
    }
}

/// Faults (a bad memory access in a driver or a library) run no Rust code after them: only what is safe in
/// a signal handler, with everything made ready before.
#[cfg(target_os = "linux")]
mod faults {
    use super::*;
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    use std::sync::OnceLock;

    const SIGNALS: [i32; 5] = [libc::SIGSEGV, libc::SIGBUS, libc::SIGILL, libc::SIGFPE, libc::SIGABRT];

    /// Texts as the system wants them: the pointers point into the texts, and end with a null.
    struct Texts(Vec<*const libc::c_char>);

    impl Texts {
        fn new(texts: Vec<CString>) -> Texts {
            let ends = [std::ptr::null()];
            Texts(
                texts
                    .into_iter()
                    .map(|t| t.into_raw().cast_const())
                    .chain(ends)
                    .collect(),
            )
        }
    }

    struct Ready {
        exe: CString,
        shown: Texts,
        hidden: Texts,
        env: Texts,
        before: Vec<(i32, libc::sigaction)>,
    }
    // SAFETY: made once, never changed, and its pointers live as long as the program.
    unsafe impl Sync for Ready {}
    unsafe impl Send for Ready {}

    static FAULT: OnceLock<Ready> = OnceLock::new();

    pub fn watch() {
        let Some(exe) = crate::update::exe().and_then(|exe| CString::new(exe.as_os_str().as_bytes()).ok()) else {
            return;
        };
        let args = |hidden| {
            let args = arguments(std::env::args_os().skip(1), hidden);
            let args = args.iter().filter_map(|arg| CString::new(arg.as_bytes()).ok());
            Texts::new([exe.clone()].into_iter().chain(args).collect())
        };
        let env = std::env::vars_os()
            .filter(|(name, _)| !crate::update::APPIMAGE_VARS.iter().any(|gone| name == gone))
            .filter_map(|(name, value)| CString::new([name.as_bytes(), b"=", value.as_bytes()].concat()).ok());
        let (shown, hidden, env) = (args(false), args(true), Texts::new(env.collect()));
        // SAFETY: `sigaction` is plain data and only read here.
        let before = SIGNALS
            .iter()
            .map(|&signal| unsafe {
                let mut now: libc::sigaction = std::mem::zeroed();
                libc::sigaction(signal, std::ptr::null(), &mut now);
                (signal, now)
            })
            .collect();
        let ready = Ready {
            exe,
            shown,
            hidden,
            env,
            before,
        };
        if FAULT.set(ready).is_err() {
            return;
        }
        for signal in SIGNALS {
            // SAFETY: the handler only does what is allowed in one, on the thread's own signal stack.
            unsafe {
                let mut ours: libc::sigaction = std::mem::zeroed();
                ours.sa_sigaction = fault as extern "C" fn(i32, *const libc::siginfo_t) as usize;
                ours.sa_flags = libc::SA_ONSTACK | libc::SA_SIGINFO;
                libc::sigemptyset(&mut ours.sa_mask);
                libc::sigaction(signal, &ours, std::ptr::null_mut());
            }
        }
    }

    extern "C" fn fault(signal: i32, about: *const libc::siginfo_t) {
        let Some(ready) = FAULT.get() else { return };
        // SAFETY: system calls only, on memory made ready at start.
        unsafe {
            if READY.swap(false, Ordering::SeqCst) {
                let args = if crate::host::attached() {
                    &ready.shown
                } else {
                    &ready.hidden
                };
                // Not `fork`: the C library's takes locks this very thread may hold.
                if libc::syscall(libc::SYS_clone, libc::SIGCHLD, 0, 0, 0, 0) == 0 {
                    let mut none: libc::sigset_t = std::mem::zeroed();
                    libc::sigemptyset(&mut none);
                    libc::sigprocmask(libc::SIG_SETMASK, &none, std::ptr::null_mut());
                    libc::execve(ready.exe.as_ptr(), args.0.as_ptr(), ready.env.0.as_ptr());
                    libc::_exit(127);
                }
            }
            if (*about).si_code <= 0 {
                // Sent by a program (`abort` too), so it wouldn't come again by itself.
                libc::signal(signal, libc::SIG_DFL);
                libc::raise(signal);
                return;
            }
            // The fault comes again as this returns, to whoever had it before.
            for (known, before) in &ready.before {
                if *known == signal {
                    libc::sigaction(signal, before, std::ptr::null_mut());
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_replacement_opens_as_this_one_was_and_waits_for_it() {
        let now = || {
            ["--verbose", "--hidden", "--restart-handover", FLAG]
                .map(Into::into)
                .into_iter()
        };
        assert_eq!(arguments(now(), false), ["--verbose", "--restart-handover", FLAG]);
        assert_eq!(
            arguments(now(), true),
            ["--verbose", "--restart-handover", FLAG, "--hidden"]
        );
    }

    #[test]
    fn one_that_keeps_crashing_stays_closed() {
        let (list, n) = note("", 1_000, true);
        assert_eq!(n, 1);
        let (list, n) = note(&list, 1_100, true);
        assert_eq!(n, 2);
        // Started by hand: nothing is added.
        assert_eq!(note(&list, 1_150, false).1, 2);
        let (list, n) = note(&list, 1_200, true);
        assert_eq!(n, MOST);
        assert_eq!(note(&list, 1_200 + WINDOW, true).1, 1, "old ones don't count");
        assert_eq!(note("broken\n\n12x", 1_000, false), (String::new(), 0));
    }
}

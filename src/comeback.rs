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
        {
            windows_restart(true);
            faults::watch(logs);
        }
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

/// The arguments of a replacement as Windows takes them: one line, each in quotes.
#[cfg(any(windows, test))]
fn line(args: &[std::ffi::OsString]) -> String {
    args.iter()
        .map(|arg| format!("\"{}\"", arg.to_string_lossy().replace('"', "")))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Asks Windows to start Streamerz again when it ends badly without a panic, or not to. Windows does so only for a
/// program that ran for a minute, so it is what is left when `faults` can't: a full stack, a damaged heap.
#[cfg(windows)]
fn windows_restart(on: bool) {
    use windows_sys::Win32::System::Recovery::{
        RegisterApplicationRestart, UnregisterApplicationRestart, RESTART_NO_HANG, RESTART_NO_PATCH, RESTART_NO_REBOOT,
    };
    // SAFETY: a NUL-terminated string that Windows copies.
    unsafe {
        if on {
            let line = line(&arguments(std::env::args_os().skip(1), true));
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

/// The same on Windows: the replacement is started by the thread that failed, before Windows closes the program.
#[cfg(windows)]
mod faults {
    use super::*;
    use std::os::windows::ffi::OsStrExt;
    use std::sync::atomic::AtomicPtr;
    use windows_sys::Win32::Foundation::{CloseHandle, GENERIC_WRITE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{CreateFileW, WriteFile, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL};
    use windows_sys::Win32::System::Diagnostics::Debug::{SetUnhandledExceptionFilter, EXCEPTION_POINTERS};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::System::Threading::{CreateProcessW, DETACHED_PROCESS, PROCESS_INFORMATION, STARTUPINFOW};

    /// The program and its two command lines, made at start: nothing is allocated once it failed.
    static EXE: AtomicPtr<u16> = AtomicPtr::new(std::ptr::null_mut());
    static SHOWN: AtomicPtr<u16> = AtomicPtr::new(std::ptr::null_mut());
    static HIDDEN: AtomicPtr<u16> = AtomicPtr::new(std::ptr::null_mut());
    /// Where its last words go: the next start puts them in its report (`crash.rs`).
    static WORDS: AtomicPtr<u16> = AtomicPtr::new(std::ptr::null_mut());

    pub fn watch(logs: &Path) {
        let Some(exe) = crate::update::exe() else { return };
        // Kept for as long as the program runs. Windows may write in a command line, so each is its own.
        let keep = |text: &std::ffi::OsStr| Vec::leak(text.encode_wide().chain([0]).collect()).as_mut_ptr();
        let all = |hidden| {
            let mut args = vec![exe.as_os_str().to_owned()];
            args.extend(arguments(std::env::args_os().skip(1), hidden));
            keep(line(&args).as_ref())
        };
        EXE.store(keep(exe.as_os_str()), Ordering::Release);
        SHOWN.store(all(false), Ordering::Release);
        HIDDEN.store(all(true), Ordering::Release);
        WORDS.store(keep(logs.join("stderr.log").as_os_str()), Ordering::Release);
        // SAFETY: the filter lives as long as the program.
        unsafe { SetUnhandledExceptionFilter(Some(fault)) };
    }

    /// Text on the stack: nothing may be allocated.
    struct Words([u8; 160], usize);

    impl std::fmt::Write for Words {
        fn write_str(&mut self, text: &str) -> std::fmt::Result {
            let room = self.0.get_mut(self.1..self.1 + text.len()).ok_or(std::fmt::Error)?;
            room.copy_from_slice(text.as_bytes());
            self.1 += text.len();
            Ok(())
        }
    }

    unsafe fn last_words(about: *const EXCEPTION_POINTERS) {
        use std::fmt::Write;
        let what = &*(*about).ExceptionRecord;
        let mut words = Words([0; 160], 0);
        let _ = writeln!(
            words,
            "Fault {:#x} at {:#x}, Streamerz is at {:#x}",
            what.ExceptionCode as u32,
            what.ExceptionAddress as usize,
            GetModuleHandleW(std::ptr::null()) as usize
        );
        let path = WORDS.load(Ordering::Acquire);
        let none = std::ptr::null();
        let file = CreateFileW(
            path,
            GENERIC_WRITE,
            0,
            none,
            CREATE_ALWAYS,
            FILE_ATTRIBUTE_NORMAL,
            std::ptr::null_mut(),
        );
        if file != INVALID_HANDLE_VALUE {
            WriteFile(file, words.0.as_ptr(), words.1 as u32, &mut 0, std::ptr::null_mut());
            CloseHandle(file);
        }
    }

    unsafe extern "system" fn fault(about: *const EXCEPTION_POINTERS) -> i32 {
        // SAFETY: Windows hands over what failed; the text is made on the stack.
        unsafe { last_words(about) };
        if READY.swap(false, Ordering::SeqCst) {
            let line = if crate::host::attached() { &SHOWN } else { &HIDDEN };
            // SAFETY: texts that end in a null and are never freed; the two structures are plain data.
            unsafe {
                let mut start: STARTUPINFOW = std::mem::zeroed();
                start.cb = size_of::<STARTUPINFOW>() as u32;
                let mut made: PROCESS_INFORMATION = std::mem::zeroed();
                let started = CreateProcessW(
                    EXE.load(Ordering::Acquire),
                    line.load(Ordering::Acquire),
                    std::ptr::null(),
                    std::ptr::null(),
                    0,
                    DETACHED_PROCESS,
                    std::ptr::null(),
                    std::ptr::null(),
                    &start,
                    &mut made,
                );
                if started != 0 {
                    CloseHandle(made.hThread);
                    CloseHandle(made.hProcess);
                    // Windows would start one too.
                    windows_restart(false);
                    // Ends here and now. Windows' own report would keep this one, and the port and files the
                    // replacement waits for, some three seconds more.
                    return 1;
                }
            }
        }
        // Windows goes on as it would have: its report, then the end.
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_line_keeps_folders_with_spaces_whole() {
        let args = [r"C:\Program Files\Streamerz.exe", "--config", "a b.json"].map(Into::into);
        assert_eq!(line(&args), r#""C:\Program Files\Streamerz.exe" "--config" "a b.json""#);
    }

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

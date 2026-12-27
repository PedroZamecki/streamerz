//! Process Started and Process Stopped (Streamer.bot's Process Watcher): the process list is compared
//! every 2 s, only while an enabled action uses one of them (no system gives an unprivileged event for
//! it; Streamer.bot's WMI query polls too). New processes are read once; the rest is a list of ids.
//! The arguments are those Streamer.bot documents: name, executable, path, fullPath, processId and
//! parentProcessId.

use super::{s, Engine, Obj};
use serde_json::Value;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

pub const T_STARTED: u32 = 703;
pub const T_STOPPED: u32 = 704;
const EVERY: Duration = Duration::from_secs(2);

/// What is known of a running process.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Proc {
    /// Its name without `.exe`, as Windows lists it.
    pub name: String,
    /// The executable's file name.
    pub executable: String,
    pub full_path: String,
    pub parent: u32,
}

impl Proc {
    fn args(&self, pid: u32) -> Obj {
        let mut a = Obj::new();
        let dir = std::path::Path::new(&self.full_path)
            .parent()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();
        a.insert("name".into(), self.name.as_str().into());
        a.insert("executable".into(), self.executable.as_str().into());
        a.insert("path".into(), dir.into());
        a.insert("fullPath".into(), self.full_path.as_str().into());
        a.insert("processId".into(), pid.to_string().into());
        a.insert("parentProcessId".into(), self.parent.to_string().into());
        a
    }

    /// The trigger's name (empty: any) is this process, with or without `.exe`, any case.
    fn is(&self, want: &str) -> bool {
        let w = want.trim();
        let w = without_exe(w);
        w.is_empty() || w.eq_ignore_ascii_case(&self.name) || {
            let e = &self.executable;
            without_exe(e).eq_ignore_ascii_case(w)
        }
    }
}

fn without_exe(name: &str) -> &str {
    match name.get(name.len().saturating_sub(4)..) {
        Some(ext) if ext.eq_ignore_ascii_case(".exe") => &name[..name.len() - 4],
        _ => name,
    }
}

impl Engine {
    /// Start or stop the process watch to match the actions (called when the settings change).
    pub fn processes_sync(self: &Rc<Self>) {
        let want = self.uses_trigger(T_STARTED) || self.uses_trigger(T_STOPPED);
        let mut st = self.st.borrow_mut();
        match (want, st.process_task.as_ref().is_some_and(|t| !t.is_finished())) {
            (true, false) => {
                st.process_task = Some(tokio::task::spawn_local(self.clone().process_watch()).abort_handle());
            }
            (false, true) => {
                if let Some(t) = st.process_task.take() {
                    t.abort();
                }
            }
            _ => {}
        }
    }

    async fn process_watch(self: Rc<Self>) {
        let mut known: HashMap<u32, Proc> = HashMap::new();
        list(&mut known);
        loop {
            tokio::time::sleep(EVERY).await;
            let seen = list(&mut known);
            for pid in seen.started {
                if let Some(p) = known.get(&pid) {
                    self.process_fire(T_STARTED, pid, p);
                }
            }
            for (pid, p) in seen.stopped {
                self.process_fire(T_STOPPED, pid, &p);
            }
        }
    }

    pub(crate) fn process_fire(self: &Rc<Self>, kind: u32, pid: u32, p: &Proc) {
        let args = p.args(pid);
        let name = if kind == T_STARTED {
            "Process Started"
        } else {
            "Process Stopped"
        };
        self.fire(kind, name, "Core/Processes", "processes", &args, |t| {
            p.is(s(t, "processName"))
        });
        let ev = if kind == T_STARTED {
            "ProcessStarted"
        } else {
            "ProcessStopped"
        };
        self.emit("Misc", ev, || Value::Object(args));
    }
}

/// What changed since the last look: the new processes' ids, and the ones gone.
#[derive(Default)]
struct Seen {
    started: Vec<u32>,
    stopped: Vec<(u32, Proc)>,
}

/// Take out of `known` the processes no longer running.
fn forget_gone(known: &mut HashMap<u32, Proc>, running: impl Fn(&u32) -> bool) -> Vec<(u32, Proc)> {
    let gone: Vec<u32> = known.keys().filter(|pid| !running(pid)).copied().collect();
    gone.into_iter().filter_map(|pid| known.remove_entry(&pid)).collect()
}

/// Update `known` to the running processes: gone ones leave, new ones are read.
#[cfg(target_os = "linux")]
fn list(known: &mut HashMap<u32, Proc>) -> Seen {
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return Seen::default();
    };
    let now: std::collections::HashSet<u32> = entries
        .flatten()
        .filter_map(|e| e.file_name().to_str()?.parse().ok())
        .collect();
    let mut seen = Seen {
        stopped: forget_gone(known, |pid| now.contains(pid)),
        ..Seen::default()
    };
    for pid in now {
        if known.contains_key(&pid) {
            continue;
        }
        let base = format!("/proc/{pid}");
        let Ok(stat) = std::fs::read_to_string(format!("{base}/stat")) else {
            continue;
        };
        // "pid (comm) state ppid ...": the name may hold spaces and parentheses.
        let (Some(open), Some(close)) = (stat.find('('), stat.rfind(')')) else {
            continue;
        };
        let comm = stat[open + 1..close].to_string();
        let parent = stat[close + 1..]
            .split_whitespace()
            .nth(1)
            .and_then(|x| x.parse().ok())
            .unwrap_or(0);
        let full = std::fs::read_link(format!("{base}/exe"))
            .map(|p| p.to_string_lossy().trim_end_matches(" (deleted)").to_string())
            .unwrap_or_default();
        let executable = std::path::Path::new(&full)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| comm.clone());
        let name = without_exe(&executable).to_string();
        known.insert(
            pid,
            Proc {
                name,
                executable,
                full_path: full,
                parent,
            },
        );
        seen.started.push(pid);
    }
    seen
}

/// Tells `each` every program running now: its id, its parent's and its file name, until it answers false. False when
/// Windows doesn't say.
#[cfg(windows)]
pub fn each_running(mut each: impl FnMut(u32, u32, String) -> bool) -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
    };
    // SAFETY: a snapshot handle, read with the documented first/next calls, closed once.
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return false;
        }
        let mut e: PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let first = Process32FirstW(snap, &mut e) != 0;
        let mut more = first;
        while more {
            let len = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(e.szExeFile.len());
            // Exited processes stay in the Toolhelp snapshot with zero threads while an open
            // handle keeps their PID alive (including a parent's Child handle).
            more = (e.cntThreads == 0
                || each(
                    e.th32ProcessID,
                    e.th32ParentProcessID,
                    String::from_utf16_lossy(&e.szExeFile[..len]),
                ))
                && Process32NextW(snap, &mut e) != 0;
        }
        CloseHandle(snap);
        first
    }
}

/// The whole path of a running program, when Windows lets this user know it.
#[cfg(windows)]
pub fn image(pid: u32) -> Option<String> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    let mut buf = vec![0u16; 4096];
    let mut n = buf.len() as u32;
    // SAFETY: a handle opened to ask one thing and closed once. The buffer is as long as it says.
    let found = unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        let found = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, buf.as_mut_ptr(), &mut n) != 0;
        CloseHandle(h);
        found
    };
    found.then(|| String::from_utf16_lossy(&buf[..n as usize]))
}

#[cfg(windows)]
fn list(known: &mut HashMap<u32, Proc>) -> Seen {
    let mut now = HashMap::new();
    if !each_running(|pid, parent, executable| {
        now.insert(pid, (executable, parent));
        true
    }) {
        return Seen::default();
    }
    let mut seen = Seen {
        stopped: forget_gone(known, |pid| now.contains_key(pid)),
        ..Seen::default()
    };
    for (pid, (executable, parent)) in now {
        if known.contains_key(&pid) {
            continue;
        }
        let name = without_exe(&executable).to_string();
        known.insert(
            pid,
            Proc {
                name,
                executable,
                full_path: image(pid).unwrap_or_default(),
                parent,
            },
        );
        seen.started.push(pid);
    }
    seen
}

#[cfg(not(any(target_os = "linux", windows)))]
fn list(_: &mut HashMap<u32, Proc>) -> Seen {
    Seen::default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gone_processes_leave_with_what_was_known_of_them() {
        let mut known: HashMap<u32, Proc> = [(1, "init"), (7, "obs64"), (9, "game")]
            .into_iter()
            .map(|(pid, name)| {
                let p = Proc {
                    name: name.into(),
                    ..Proc::default()
                };
                (pid, p)
            })
            .collect();
        let mut gone = forget_gone(&mut known, |pid| *pid != 7 && *pid != 9);
        gone.sort_by_key(|(pid, _)| *pid);
        assert_eq!(
            gone.iter().map(|(pid, p)| (*pid, p.name.as_str())).collect::<Vec<_>>(),
            [(7, "obs64"), (9, "game")]
        );
        assert_eq!(known.keys().copied().collect::<Vec<_>>(), [1]);
    }

    #[test]
    fn a_name_loses_its_exe_in_any_case_and_keeps_the_rest() {
        assert_eq!(without_exe("OBS64.EXE"), "OBS64");
        assert_eq!(without_exe("game.Exe"), "game");
        assert_eq!(without_exe("exe"), "exe");
        assert_eq!(without_exe("sleep"), "sleep");
        assert_eq!(without_exe("名前.exe"), "名前");
        assert_eq!(without_exe("é.ex"), "é.ex");
    }

    #[test]
    fn a_process_s_arguments_are_streamer_bot_s() {
        let p = Proc {
            name: "obs64".into(),
            executable: "obs64.exe".into(),
            full_path: "/opt/obs/obs64.exe".into(),
            parent: 3,
        };
        let a = p.args(42);
        assert_eq!(a["processId"], "42");
        assert_eq!(a["parentProcessId"], "3");
        assert_eq!(a["path"], "/opt/obs");
        assert_eq!(a["fullPath"], "/opt/obs/obs64.exe");
        assert_eq!(a["executable"], "obs64.exe");
    }

    #[test]
    fn process_names_match_exe_extension_in_any_case() {
        let p = Proc {
            name: "OBS64".into(),
            executable: "OBS64.ExE".into(),
            ..Proc::default()
        };
        assert!(p.is("obs64.eXe"));
        assert!(p.is("obs64"));
        assert!(!p.is("other.ExE"));
    }

    #[cfg(windows)]
    #[test]
    fn a_running_program_is_found_with_its_whole_path() {
        let ours = std::env::current_exe().unwrap();
        let mut found = None;
        assert!(each_running(|pid, _, name| {
            if pid == std::process::id() {
                found = Some((name, image(pid).unwrap()));
            }
            found.is_none()
        }));
        let (name, path) = found.unwrap();
        assert!(ours.file_name().unwrap().eq_ignore_ascii_case(&name));
        assert!(ours.as_os_str().eq_ignore_ascii_case(&path));
    }

    /// A program started and ended is seen as new, then gone, with its name and paths.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_new_process_is_listed_then_gone() {
        let mut known = HashMap::new();
        list(&mut known);
        assert!(known.contains_key(&std::process::id()));
        let mut child = std::process::Command::new("sleep").arg("5").spawn().unwrap();
        let seen = list(&mut known);
        assert!(seen.started.contains(&child.id()));
        let p = known.get(&child.id()).cloned().expect("the new process");
        assert_eq!(p.name, "sleep");
        assert!(p.full_path.ends_with("/sleep"), "{p:?}");
        assert_eq!(p.parent, std::process::id());
        assert!(p.is("sleep") && p.is("SLEEP.exe") && p.is("") && !p.is("obs64.exe"));
        child.kill().unwrap();
        child.wait().unwrap();
        let seen = list(&mut known);
        assert!(!known.contains_key(&child.id()));
        assert!(seen
            .stopped
            .iter()
            .any(|(pid, gone)| *pid == child.id() && gone.name == "sleep"));
        assert!(!seen.started.contains(&child.id()));
    }
    /// The same on Windows, with a program every Windows has.
    #[cfg(windows)]
    #[test]
    fn a_new_process_is_listed_then_gone() {
        let mut known = HashMap::new();
        list(&mut known);
        assert!(known.contains_key(&std::process::id()));
        let mut child = std::process::Command::new("ping")
            .args(["-n", "10", "127.0.0.1"])
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let pid = child.id();
        let seen = list(&mut known);
        assert!(seen.started.contains(&pid));
        let p = known.get(&pid).cloned().expect("the new process");
        assert_eq!(p.name.to_lowercase(), "ping", "{p:?}");
        assert!(p.full_path.to_lowercase().ends_with("\\ping.exe"), "{p:?}");
        assert_eq!(p.parent, std::process::id());
        assert!(p.is("ping") && p.is("PING.exe") && !p.is("obs64.exe"));
        child.kill().unwrap();
        child.wait().unwrap();
        // Exited process is reported stopped even while `child` still holds its handle. Windows may
        // list it with live threads for a moment after the wait returns, so look again for up to 5 s.
        let mut stopped = Vec::new();
        for _ in 0..50 {
            let seen = list(&mut known);
            assert!(!seen.started.contains(&pid));
            stopped.extend(seen.stopped);
            if !known.contains_key(&pid) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        drop(child);
        assert!(!known.contains_key(&pid));
        assert!(stopped
            .iter()
            .any(|(stopped_pid, gone)| *stopped_pid == pid && gone.name.eq_ignore_ascii_case("ping")));
    }
}

//! The chats on disk (`ai-chats.json`, beside the settings, only its owner can read it): what was asked
//! and done outlives a crash, an update and a power cut. Read when the assistant is first used, and at
//! start only when a chat was cut off.

use super::*;
use std::path::{Path, PathBuf};

/// While a turn runs, what it did is written at most this often.
const EVERY: u64 = 5_000;

/// How the file starts when a chat has something to go on with (`Saved::going` comes first).
const GOING: &[u8] = br#"{"going":true"#;

#[derive(Serialize)]
struct Saving<'a> {
    going: bool,
    next: u64,
    active: &'a Option<String>,
    unsent: &'a chats::Typed,
    sessions: &'a [Session],
}

#[derive(Deserialize)]
struct Saved {
    next: u64,
    active: Option<String>,
    #[serde(default)]
    unsent: chats::Typed,
    sessions: Vec<Session>,
}

static WRITER: crate::saver::Saver<(PathBuf, Vec<u8>)> = crate::saver::Saver::new(|(path, bytes)| {
    let written = write(path, bytes);
    match &written {
        Ok(()) => {
            crate::error::clear_active("ai.chats");
        }
        Err(error) => {
            let error = crate::error::StreamerzError::config_save(&path.display().to_string(), &error.to_string());
            crate::error::record_active("ai.chats", error);
        }
    }
    written
});

fn write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    crate::fileio::make_parent(path)?;
    crate::fileio::replace(path, crate::private_file(), |file| {
        std::io::Write::write_all(file, bytes)
    })
}

/// Before the app quits.
pub fn wait_for_saves(most: std::time::Duration) {
    WRITER.finish(most);
}

#[cfg(not(test))]
fn path() -> Option<PathBuf> {
    Some(crate::config_path().with_file_name("ai-chats.json"))
}

#[cfg(test)]
thread_local! {
    /// Tests share one process: only one that asks for it writes chats, to a file of its own.
    pub(super) static PATH: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
}

#[cfg(test)]
fn path() -> Option<PathBuf> {
    PATH.with_borrow(Clone::clone)
}

/// Writes the chats soon, without waiting for the disk.
pub(super) fn save(assistant: &mut Assistant) {
    let Some(path) = path() else { return };
    let going = assistant
        .sessions
        .iter()
        .any(|chat| chat.running.is_some() || chat.waits() || !chat.queued.is_empty() && !chat.held);
    let saving = Saving {
        going,
        next: assistant.next,
        active: &assistant.active,
        unsent: &assistant.unsent,
        sessions: &assistant.sessions,
    };
    if let Ok(bytes) = serde_json::to_vec(&saving) {
        WRITER.put((path, bytes));
    }
    assistant.saved_at = crate::fmt::now_ms();
}

/// Writes what the running turn did, now and then: called as it moves on, so nothing ticks for it.
pub(super) fn save_some(assistant: &mut Assistant) {
    let now = crate::fmt::now_ms();
    if now.saturating_sub(assistant.saved_at) < EVERY {
        return;
    }
    if let Some(id) = assistant.turn.as_ref().map(|turn| turn.session.clone()) {
        if let Some(chat) = assistant.session(&id) {
            chat.running = Some(now);
        }
    }
    save(assistant);
}

/// Whether a chat was cut off when Streamerz last ended. Reads the first bytes only.
pub(super) fn going() -> bool {
    let mut start = [0u8; GOING.len()];
    path()
        .and_then(|path| std::fs::File::open(path).ok())
        .is_some_and(|mut file| std::io::Read::read_exact(&mut file, &mut start).is_ok() && start == GOING)
}

/// The assistant with the chats of the last run. A file that can't be read is kept aside, and it starts anew.
pub(super) fn load() -> Assistant {
    let mut assistant = Assistant::new();
    let Some(path) = path() else {
        return assistant;
    };
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) => {
            if error.kind() != std::io::ErrorKind::NotFound {
                crate::error(format!("Can't read the assistant's chats: {error}"));
            }
            return assistant;
        }
    };
    match serde_json::from_slice::<Saved>(&bytes) {
        Ok(saved) => {
            assistant.next = saved.next;
            assistant.active = saved.active;
            assistant.unsent = saved.unsent;
            assistant.sessions = saved.sessions;
            // One opened and never used isn't worth finding again.
            let active = assistant.active.clone();
            assistant.sessions.retain(|chat| {
                let used = !chat.entries.is_empty() || !chat.queued.is_empty() || !chat.draft.is_empty();
                used || Some(&chat.id) == active.as_ref()
            });
            let now = crate::fmt::now_ms();
            assistant
                .sessions
                .iter_mut()
                .for_each(|chat| recovery::after_restart(chat, now));
            files::sweep(&assistant);
        }
        Err(error) => {
            let aside = path.with_extension("json.damaged");
            let _ = std::fs::rename(&path, &aside);
            crate::error(format!(
                "The assistant's chats can't be read ({error}): kept as {}, starting anew.",
                aside.display()
            ));
        }
    }
    assistant
}

//! What changed since community.json was last written, appended to a file beside it. A save in a busy chat
//! writes the few people who spoke, not everyone who ever did.
//!
//! The first line names the community.json it follows (its `saved`), so the changes are never put on
//! another file: a restored backup, one an older version wrote, or a newer one after a crash between the
//! two writes. Its last line may be half written (a power cut): reading stops there.

use super::{Community, Credits};
use crate::model::Obj;
use serde::{Deserialize, Serialize};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// A journal this small is never worth folding into the file.
const SMALL: u64 = 512 * 1024;

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum Entry {
    /// The `saved` of the community.json these changes come after.
    After(String),
    /// A person's whole record.
    User(Obj),
    /// A name in a list of the credits' events.
    Event(String, String),
    /// A name in a list of who spoke.
    Spoke(String, String),
    /// How many times a person redeemed a reward.
    Redeem(String, u64),
    /// When the credits were last added to.
    At(u64),
}

/// Where the files on disk stand.
#[derive(Default)]
pub(super) struct Journal {
    /// The `saved` of the community.json on disk; empty when it has none, or can't be added to.
    after: String,
    /// The journal's size, and the size of the file it follows.
    len: u64,
    base_len: u64,
}

pub(super) fn beside(path: &Path) -> PathBuf {
    path.with_extension("changes")
}

impl Journal {
    /// community.json was just written with this `saved`: what the journal had is in it.
    pub fn written(&mut self, path: &Path, saved: String) {
        let _ = std::fs::remove_file(beside(path));
        *self = Self {
            after: saved,
            len: 0,
            base_len: std::fs::metadata(path).map_or(0, |m| m.len()),
        };
    }
}

impl Community {
    /// Whether the next save can only add to the journal.
    pub(super) fn can_append(&self) -> bool {
        !self.journal.after.is_empty()
            && !self.users.rebuilt()
            && !self.credits.replaced
            && self.journal.len < self.journal.base_len.max(SMALL)
    }

    /// Appends the changes since the last save. An error leaves them pending, for a whole save.
    pub(super) fn append(&mut self, path: &Path) -> io::Result<()> {
        let mut out = Vec::new();
        let mut line = |entry: &Entry| -> io::Result<()> {
            serde_json::to_writer(&mut out, entry)?;
            out.push(b'\n');
            Ok(())
        };
        if self.journal.len == 0 {
            line(&Entry::After(self.journal.after.clone()))?;
        }
        for entry in &self.credits.added {
            line(entry)?;
        }
        line(&Entry::At(self.credits.last_write))?;
        self.users.write_changed(&mut out)?;
        let _guard = crate::dev_write_guard()?;
        // Not flushed to the disk itself: the system does that within half a minute, and waiting for it
        // would hold up the chat.
        let mut options = std::fs::OpenOptions::new();
        if self.journal.len == 0 {
            options.write(true).create(true).truncate(true);
        } else {
            options.append(true);
        }
        if let Err(error) = options.open(beside(path)).and_then(|mut file| file.write_all(&out)) {
            // Its end may be half written: nothing more is added to it.
            self.journal = Journal::default();
            return Err(error);
        }
        self.journal.len += out.len() as u64;
        self.saved_pending();
        Ok(())
    }

    /// Whether community.json on disk already has everything.
    pub(super) fn is_on_disk(&self) -> bool {
        self.can_append() && self.journal.len == 0 && !self.users.changed() && self.credits.added.is_empty()
    }

    /// Nothing is waiting to be saved.
    pub(super) fn saved_pending(&mut self) {
        self.users.saved();
        self.credits.added.clear();
        self.credits.replaced = false;
        self.unsaved = 0;
        self.saved_at = super::unix();
    }

    /// Puts back what the journal beside `path` has, when it follows this file.
    pub(super) fn replay(&mut self, path: &Path, base_len: u64) {
        let saved = std::mem::take(&mut self.saved);
        let text = std::fs::read(beside(path)).unwrap_or_default();
        let mut entries = serde_json::Deserializer::from_slice(&text).into_iter::<Entry>();
        let follows = matches!(entries.next(), Some(Ok(Entry::After(after))) if !after.is_empty() && after == saved);
        if follows {
            for entry in entries.map_while(Result::ok) {
                self.apply(entry);
            }
            // The next save writes it all in one file, whatever state the journal's end is in.
            self.journal = Journal::default();
        } else {
            self.journal = Journal {
                after: saved,
                len: 0,
                base_len,
            };
        }
        self.saved_pending();
    }

    fn apply(&mut self, entry: Entry) {
        match entry {
            Entry::After(_) => {}
            Entry::User(user) => {
                let of = |key| super::s(&user, key);
                match self.users.find(of("type"), of("id"), of("channel")) {
                    Some(index) => self.users.put(index, user),
                    None => self.users.push(user),
                }
            }
            Entry::Event(list, name) => self.credits.add(&list, &name, false),
            Entry::Spoke(list, name) => self.credits.add(&list, &name, true),
            Entry::Redeem(name, count) => {
                self.credits.redeems.insert(name, count);
            }
            Entry::At(at) => self.credits.last_write = at,
        }
    }
}

impl Credits {
    /// Notes something added, unless a whole save is due anyway.
    pub(super) fn note(&mut self, entry: Entry) {
        if self.added.len() >= super::users::MANY {
            self.replaced = true;
        }
        if self.replaced {
            self.added = Vec::new();
        } else {
            self.added.push(entry);
        }
    }

    /// One more channel point redemption of `name`.
    pub(super) fn redeemed(&mut self, name: String) {
        let count = self.redeems.entry(name.clone()).or_default();
        *count += 1;
        let entry = Entry::Redeem(name, *count);
        self.note(entry);
    }

    /// Starts over: the next save writes everything.
    pub(super) fn clear(&mut self) {
        *self = Self {
            replaced: true,
            ..Self::default()
        };
    }
}

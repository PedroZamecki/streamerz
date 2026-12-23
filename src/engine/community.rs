//! Quotes, credits, users and first words: Streamer.bot's quotes.dat (kept in the config), credits.cache
//! and users.dat (kept in community.json next to it, with the latest changes in community.changes).

mod journal;
mod speakers;
mod users;

use super::{n, s, Ctx, Engine};
use crate::commands::Chat;
use crate::model::Obj;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashSet};
use std::rc::Rc;
pub(crate) use users::UserRow;
use users::{Names, Users};

/// GetCredits' events, in its order.
const EVENTS: [&str; 12] = [
    "follows",
    "cheers",
    "subs",
    "resubs",
    "giftsubs",
    "giftbombs",
    "raided",
    "rewardredemptions",
    "goalcontributions",
    "gameupdates",
    "pyramids",
    "hypetrains",
];

/// Credits forget a stream 12 hours after it was last written, like Streamer.bot's default.
const STALE: u64 = 12 * 60 * 60;

pub const T_QUOTE_ADDED: u32 = 601;

/// The credits event a trigger adds to.
fn event_of(kind: u32) -> Option<&'static str> {
    Some(match kind {
        101 | 35011 | 41004 | 4018 => "follows",
        102 => "cheers",
        103 | 35014 | 4008 => "subs",
        104 | 35015 | 4009 => "resubs",
        105 | 35016 | 4014 => "giftsubs",
        106 => "giftbombs",
        107 => "raided",
        112 | 35024 => "rewardredemptions",
        149 => "goalcontributions",
        118 => "gameupdates",
        162 => "pyramids",
        111 => "hypetrains",
        _ => return None,
    })
}

/// What happened this stream, as display names.
#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Credits {
    events: BTreeMap<String, Names>,
    /// Who spoke: "users", and by role "moderators", "vips", "subscribers".
    users: BTreeMap<String, Names>,
    /// Channel point redemptions per name, for top channelRewards.
    redeems: BTreeMap<String, u64>,
    /// Unix seconds.
    last_write: u64,
    /// Added since the last save, for the journal.
    #[serde(skip)]
    added: Vec<journal::Entry>,
    /// Emptied since the last save: the journal can't say that.
    #[serde(skip)]
    replaced: bool,
}

impl Credits {
    fn add(&mut self, list: &str, name: &str, users: bool) {
        let to = if users { &mut self.users } else { &mut self.events };
        if !to.entry(list.into()).or_default().add(name) {
            return;
        }
        let (list, name) = (list.to_string(), name.to_string());
        self.note(if users {
            journal::Entry::Spoke(list, name)
        } else {
            journal::Entry::Event(list, name)
        });
    }

    /// Streamer.bot's GetCredits shape.
    pub fn json(&self) -> Value {
        let list = |m: &BTreeMap<String, Names>, k: &str| json!(m.get(k).map_or(&[][..], Names::as_slice));
        let events: serde_json::Map<String, Value> =
            EVENTS.iter().map(|k| ((*k).into(), list(&self.events, k))).collect();
        let mut top: Vec<(&String, &u64)> = self.redeems.iter().collect();
        top.sort_by(|a, b| b.1.cmp(a.1));
        json!({
            "events": events,
            "hypeTrain": {"conductors": [], "contributors": []},
            "users": {
                "editors": [],
                "moderators": list(&self.users, "moderators"),
                "subscribers": list(&self.users, "subscribers"),
                "vips": list(&self.users, "vips"),
                "groups": [],
                "users": list(&self.users, "users"),
            },
            "groups": {},
            // ponytail: bits tops need Helix bits/leaderboard; add when an overlay uses them.
            "top": {"allBits": [], "monthBits": [], "weekBits": [], "channelRewards": top.iter().map(|x| x.0).collect::<Vec<_>>()},
            "custom": {},
        })
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Community {
    /// users.dat's users: id, name, display, role, subscribed, type, firstMessage, present,
    /// previousActive, lastActive, exempt.
    users: Users,
    pub credits: Credits,
    /// Names this very file, for the journal that follows it.
    saved: String,
    #[serde(skip)]
    journal: journal::Journal,
    /// First Words: "platform:id" of who spoke since the last reset.
    #[serde(skip)]
    speakers: HashSet<String>,
    #[serde(skip)]
    disk_speakers: Option<speakers::Speakers>,
    #[serde(skip)]
    speakers_failed: bool,
    /// Changes since the last save.
    #[serde(skip)]
    unsaved: u32,
    /// Changes since start, so the Community tab reloads only when something changed.
    #[serde(skip)]
    rev: u64,
    /// When it was last written (unix seconds).
    #[serde(skip)]
    saved_at: u64,
    /// A failed read must never turn into a write of the empty in-memory state.
    #[serde(skip)]
    read_failed: bool,
}

fn file() -> std::path::PathBuf {
    crate::config_path().with_file_name("community.json")
}

use crate::fmt::now_secs as unix;

/// Streamer.bot's never.
const NEVER: &str = "0001-01-01T00:00:00";

/// Half an hour of silence separates visits and stops adding to `activeSecs`.
const VISIT_GAP_SECS: i64 = 30 * 60;

/// Compare two ISO 8601 timestamps, using parsed Unix seconds when possible.
fn earlier_iso(a: &str, b: &str) -> bool {
    match (crate::fmt::parse_iso(a), crate::fmt::parse_iso(b)) {
        (Some(ta), Some(tb)) => ta < tb,
        _ => a < b,
    }
}

/// Whether `last` is more than half an hour before `now` (a new visit), and the active gap in seconds
/// to add when they belong to the same visit.
fn activity_gap(last: &str, now: &str) -> (bool, Option<u64>) {
    if last.is_empty() || last == NEVER {
        return (true, None);
    }
    let Some((a, b)) = crate::fmt::parse_iso(last).zip(crate::fmt::parse_iso(now)) else {
        return (true, None);
    };
    let delta = b - a;
    if delta > VISIT_GAP_SECS {
        (true, None)
    } else if delta >= 0 {
        (false, Some(delta as u64))
    } else {
        // Clock moved backwards slightly: same visit, no negative time added.
        (false, Some(0))
    }
}

/// "YYYY-MM-DDTHH:MM:SS..." as a time (the offset is kept as written, no conversion).
fn parse(iso: &str) -> Option<crate::fmt::Time> {
    let p = |a: usize, b: usize| iso.get(a..b)?.parse::<u32>().ok();
    Some(crate::fmt::Time {
        year: p(0, 4)? as i32,
        month: p(5, 7)?,
        day: p(8, 10)?,
        hour: p(11, 13)?,
        min: p(14, 16)?,
        sec: p(17, 19)?,
        nanos: 0,
        weekday: 0,
        offset: 0,
    })
}

/// What a user's record has when it is new: written down, it only takes room.
fn defaults() -> [(&'static str, Value); 7] {
    [
        ("role", json!(1)),
        ("subscribed", json!(false)),
        ("present", json!(false)),
        ("exempt", json!(false)),
        ("previousActive", json!(NEVER)),
        ("messages", json!(0)),
        ("activeSecs", json!(0)),
    ]
}

/// "2026-10-28T11:36:49.6161799-03:00" without its fraction of a second.
fn whole_seconds(t: &str) -> String {
    match (t.get(19..20), t.get(20..)) {
        (Some("."), Some(rest)) => {
            let at = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
            format!("{}{}", &t[..19], &rest[at..])
        }
        _ => t.to_string(),
    }
}

/// A user's record as it is written to the file: what is only the default, and what is empty, is left out,
/// and times lose their fractions of a second. `expand` puts the defaults back when it is read.
fn shrink(u: &mut Obj) {
    for (k, d) in defaults() {
        if u.get(k) == Some(&d) {
            u.remove(k);
        }
    }
    u.retain(|_, v| v.as_str() != Some("") && !v.is_null());
    for k in ["firstMessage", "lastActive", "previousActive"] {
        if let Some(t) = u.get(k).and_then(Value::as_str).map(whole_seconds) {
            u.insert(k.into(), t.into());
        }
    }
}

/// Save compact records without cloning the full collection or building a JSON tree.
struct SavedUser<'a>(&'a Obj);

impl Serialize for SavedUser<'_> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeMap;
        let mut map = serializer.serialize_map(None)?;
        for (k, v) in self.0 {
            let default = match k.as_str() {
                "role" => v.as_u64() == Some(1),
                "subscribed" | "present" | "exempt" => v.as_bool() == Some(false),
                "previousActive" => v.as_str() == Some(NEVER),
                "messages" | "activeSecs" => v.as_u64() == Some(0),
                _ => false,
            };
            if default || v.is_null() || v.as_str() == Some("") {
                continue;
            }
            if matches!(k.as_str(), "firstMessage" | "lastActive" | "previousActive") {
                if let Some(t) = v.as_str() {
                    map.serialize_entry(k, &whole_seconds(t))?;
                    continue;
                }
            }
            map.serialize_entry(k, v)?;
        }
        map.end()
    }
}

#[derive(Serialize)]
struct Snapshot<'a> {
    users: &'a Users,
    credits: &'a Credits,
    saved: &'a str,
}

fn write_snapshot(path: &std::path::Path, value: &impl Serialize) -> std::io::Result<()> {
    use std::io::Write;
    let _guard = crate::dev_write_guard()?;
    crate::fileio::make_parent(path)?;
    crate::fileio::replace(path, None, |f| {
        let mut writer = std::io::BufWriter::with_capacity(64 * 1024, f);
        serde_json::to_writer(&mut writer, value)?;
        writer.flush()
    })
}

/// `shrink`'s other way: the record as the program works with it.
fn expand(u: &mut Obj) {
    for (k, d) in defaults() {
        u.entry(k).or_insert(d);
    }
}

/// A record kept for later, of a channel that is not read now: only who they are and how much they
/// were there (nothing of the moment, like whether they are here or what colour their name was).
fn archive(u: &mut Obj) {
    for k in ["present", "previousActive", "color", "exempt", "subscribed"] {
        u.remove(k);
    }
    shrink(u);
}

/// What to do with the people of a channel that was left.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Leftover {
    /// Keep them apart, in the smallest form (they come back with the channel).
    Keep,
    /// They are the new channel's people now.
    Move,
    /// Gone.
    Delete,
}

/// A change makes a save due: the 50th since the last, or the first a minute after the last save.
fn due(unsaved: u32, saved_at: u64, now: u64) -> bool {
    unsaved == 0 || now.saturating_sub(saved_at) >= 60
}

impl Engine {
    pub fn load_community(&self) {
        if self.memory_saver {
            return;
        }
        self.load_community_from(&file());
    }

    fn load_community_from(&self, path: &std::path::Path) {
        // Read whole: each record is kept as it is in the file, so this only copies them once.
        let loaded = std::fs::read(path).and_then(|bytes| {
            let community = serde_json::from_slice::<Community>(&bytes).map_err(std::io::Error::from)?;
            Ok((community, bytes.len() as u64))
        });
        let mut c = match loaded {
            Ok((mut c, len)) => {
                c.replay(path, len);
                c
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return,
            Err(error) => {
                use std::io::ErrorKind::{InvalidData, UnexpectedEof};
                // Damaged: kept aside, and counted anew. One that can't be read may be fine, so it is
                // left alone and nothing is saved over it.
                let kept = if matches!(error.kind(), InvalidData | UnexpectedEof) {
                    crate::keep_damaged(&journal::beside(path)).and_then(|()| crate::keep_damaged(path))
                } else {
                    Err(error)
                };
                self.st.borrow_mut().community.read_failed = kept.is_err();
                crate::error(match kept {
                    Ok(()) => "community.json is damaged: it is kept beside it as .damaged, and the community \
                               is counted anew."
                        .to_owned(),
                    Err(error) => {
                        format!(
                            "Can't read community.json: {error}. The community isn't saved until Streamerz restarts."
                        )
                    }
                });
                return;
            }
        };
        if c.credits.last_write != 0 && unix().saturating_sub(c.credits.last_write) > STALE {
            c.credits.clear();
        }
        self.st.borrow_mut().community = c;
        // The file's text is gone, but the allocator keeps its room for later: 3.6 MB with 20,000 people.
        crate::trim_memory();
    }

    /// Write community.json now, whole.
    pub fn flush_community(&self) -> std::io::Result<()> {
        self.flush_community_to(&file())
    }

    fn flush_community_to(&self, path: &std::path::Path) -> std::io::Result<()> {
        if self.memory_saver || self.st.borrow().community.read_failed {
            return Ok(());
        }
        let saved = super::uuid();
        {
            let c = &self.st.borrow().community;
            write_snapshot(
                path,
                &Snapshot {
                    users: &c.users,
                    credits: &c.credits,
                    saved: &saved,
                },
            )?;
        }
        let c = &mut self.st.borrow_mut().community;
        c.journal.written(path, saved);
        c.saved_pending();
        Ok(())
    }

    /// Everything in community.json itself, as on quit; nothing is written when it already is.
    pub fn save_community(&self) {
        let path = file();
        {
            let c = &self.st.borrow().community;
            if c.is_on_disk() && path.exists() {
                return;
            }
        }
        if self.flush_community_to(&path).is_err() {
            crate::error(format!("can't save {}", path.display()));
        }
    }

    /// Saves what changed: added to the journal, or everything when that can't tell it.
    fn save_community_changes(&self, path: &std::path::Path) -> std::io::Result<()> {
        {
            let c = &mut self.st.borrow_mut().community;
            if c.read_failed {
                return Ok(());
            }
            if c.can_append() && c.append(path).is_ok() {
                return Ok(());
            }
        }
        self.flush_community_to(path)
    }

    /// Saved every 50 changes, on the first change a minute after the last save, on quit, and on a
    /// crash (see `crash`). No timer: a quiet channel has nothing new to lose.
    fn community_changed(&self) {
        if self.memory_saver {
            return;
        }
        let due = {
            let c = &mut self.st.borrow_mut().community;
            c.rev += 1;
            c.unsaved = (c.unsaved + 1) % 50;
            due(c.unsaved, c.saved_at, unix())
        };
        if due && !cfg!(test) {
            let path = file();
            if self.save_community_changes(&path).is_err() {
                crate::error(format!("can't save {}", path.display()));
            }
        }
    }

    /// Whether this is `user`'s first message on `platform` since First Words were reset.
    pub fn first_words(&self, platform: &str, user: &str) -> bool {
        if user.is_empty() {
            return false;
        }
        if self.memory_saver {
            let c = &mut self.st.borrow_mut().community;
            if c.speakers_failed {
                return false;
            }
            let result = (|| {
                if c.disk_speakers.is_none() {
                    c.disk_speakers = Some(speakers::Speakers::new()?);
                }
                c.disk_speakers.as_ref().unwrap().insert(platform, &user.to_lowercase())
            })();
            return match result {
                Ok(first) => first,
                Err(err) => {
                    c.speakers_failed = true;
                    crate::error(format!(
                        "First Words storage failed: {err}. Reset First Words to retry."
                    ));
                    false
                }
            };
        }
        self.st
            .borrow_mut()
            .community
            .speakers
            .insert(format!("{platform}:{}", user.to_lowercase()))
    }

    /// Forget who spoke: everyone's (None) or one platform's (its stream started).
    pub fn reset_first_words(&self, platform: Option<&str>) {
        if self.memory_saver {
            let c = &mut self.st.borrow_mut().community;
            if let Some(disk) = &c.disk_speakers {
                if let Err(err) = disk.reset(platform) {
                    c.speakers_failed = true;
                    crate::error(format!("First Words reset failed: {err}"));
                    return;
                }
            }
            c.speakers_failed = false;
            return;
        }
        let speakers = &mut self.st.borrow_mut().community.speakers;
        match platform {
            Some(p) => {
                let prefix = format!("{p}:");
                speakers.retain(|k| !k.starts_with(&prefix));
            }
            None => speakers.clear(),
        }
    }

    pub fn credits(&self) -> Value {
        self.st.borrow().community.credits.json()
    }

    pub fn reset_credits(self: &Rc<Self>) {
        self.st.borrow_mut().community.credits.clear();
        self.community_changed();
        crate::host::changed();
    }

    /// TestCredits: a few names in every list.
    pub fn test_credits(self: &Rc<Self>) -> Value {
        if self.memory_saver {
            return self.credits();
        }
        {
            let c = &mut self.st.borrow_mut().community.credits;
            for (i, k) in EVENTS.iter().enumerate() {
                c.add(k, &format!("TestUser{}", i + 1), false);
            }
            for k in ["users", "moderators", "vips", "subscribers"] {
                c.add(k, "TestUser1", true);
            }
            c.last_write = unix();
        }
        self.community_changed();
        self.credits()
    }

    /// Bumped on every change to users or credits.
    pub fn community_rev(&self) -> u64 {
        self.st.borrow().community.rev
    }

    /// Only list columns cross to the window; opening a card fetches its full record separately.
    pub(crate) fn user_rows(&self) -> Vec<UserRow> {
        let keys: Vec<(&str, String)> = super::chatlog::PLATFORMS
            .iter()
            .map(|p| (*p, self.broadcaster(p)))
            .collect();
        self.st
            .borrow()
            .community
            .users
            .rows()
            .filter(|u| u.channel.is_empty() || keys.iter().any(|(p, k)| *p == u.platform && k == &u.channel))
            .collect()
    }

    /// The Community tab's people: those of the channels read now.
    #[cfg(test)]
    pub fn users(&self) -> Vec<Obj> {
        let st = self.st.borrow();
        let keys: Vec<(&str, String)> = super::chatlog::PLATFORMS
            .iter()
            .map(|p| (*p, self.broadcaster(p)))
            .collect();
        st.community
            .users
            .iter()
            .filter(|u| {
                let ch = s(u, "channel");
                ch.is_empty() || keys.iter().any(|(p, k)| *p == s(u, "type") && k == ch)
            })
            .map(|mut u| {
                expand(&mut u);
                u
            })
            .collect()
    }

    /// Whose channel `platform` reads now (a lowercase login, handle or id; empty until one is set up):
    /// what its community and chat belong to. Changing the channel switches to another set of people,
    /// and coming back brings the first one back.
    pub fn broadcaster(&self, platform: &str) -> String {
        let c = self.cfg.borrow();
        let own = |s: Option<&str>| s.unwrap_or("").trim().to_lowercase();
        let (set, mine) = match platform {
            "twitch" => (
                c.twitch.channel.trim().trim_start_matches('@'),
                c.twitch.broadcaster.as_ref().map(|b| b.login.as_str()),
            ),
            "kick" => (c.kick.channel.trim(), None),
            "youtube" => (
                c.youtube.channel_id.trim(),
                c.youtube.broadcaster.as_ref().map(|b| b.channel_id.as_str()),
            ),
            "tiktok" => {
                return if c.tiktok.channel.trim().is_empty() {
                    self.tiktok_bridge.user().to_lowercase()
                } else {
                    c.tiktok.channel.trim().trim_start_matches('@').to_lowercase()
                }
            }
            _ => return String::new(),
        };
        if set.is_empty() {
            own(mine)
        } else {
            set.to_lowercase()
        }
    }

    /// One user of the Community tab, without decoding unrelated historical records.
    pub fn community_user(&self, platform: &str, id: &str) -> Option<Obj> {
        let channel = self.broadcaster(platform);
        let st = self.st.borrow();
        let index = st.community.users.find(platform, id, &channel)?;
        let mut user = st.community.users.get(index);
        expand(&mut user);
        Some(user)
    }

    /// How many people are saved from `channel` of `platform`.
    pub fn community_of(&self, platform: &str, channel: &str) -> usize {
        let channel = channel.trim().to_lowercase();
        self.st
            .borrow()
            .community
            .users
            .iter()
            .filter(|u| s(u, "type") == platform && s(u, "channel") == channel)
            .count()
    }

    /// The channel of `platform` was changed from `old`: its chat lines, pins and who spoke are of the old
    /// one, so they go, and its people are dealt with as asked (`what`).
    pub fn channel_changed(self: &Rc<Self>, platform: &str, old: &str, what: Leftover) {
        self.chat_forget(platform);
        self.reset_first_words(Some(platform));
        let (old, new) = (old.trim().to_lowercase(), self.broadcaster(platform));
        if !old.is_empty() && old != new {
            let mut st = self.st.borrow_mut();
            let c = &mut st.community;
            let of_old = |u: &Obj| s(u, "type") == platform && s(u, "channel") == old;
            match what {
                Leftover::Keep => c.users.edit_matching(of_old, archive),
                Leftover::Delete => {
                    c.users.retain(|u| !of_old(u));
                    c.credits.clear();
                }
                Leftover::Move => {
                    let moved: Vec<Obj> = c.users.iter().filter(|u| of_old(u)).collect();
                    c.users.retain(|u| !of_old(u));
                    // Who is already in the new channel, by id: a lookup, not a scan per person.
                    let mut at: std::collections::HashMap<String, usize> = c
                        .users
                        .iter()
                        .enumerate()
                        .filter(|(_, x)| s(x, "type") == platform && s(x, "channel") == new)
                        .map(|(i, x)| (s(&x, "id").to_string(), i))
                        .collect();
                    for mut u in moved {
                        // Somebody already there in the new channel: their numbers add up.
                        let id = s(&u, "id").to_string();
                        let there = at.get(&id).copied();
                        match there {
                            Some(index) => {
                                let mut x = c.users.get(index);
                                for k in ["messages", "activeSecs"] {
                                    let sum = (n(&x, k).max(0.0) as u64).saturating_add(n(&u, k).max(0.0) as u64);
                                    x.insert(k.into(), json!(sum));
                                }
                                // The first time seen is the earlier one.
                                let u_first = s(&u, "firstMessage");
                                let x_first = s(&x, "firstMessage");
                                if !u_first.is_empty() && (x_first.is_empty() || earlier_iso(u_first, x_first)) {
                                    x.insert("firstMessage".into(), u["firstMessage"].clone());
                                }
                                // Keep the newer lastActive timestamp.
                                let u_last = s(&u, "lastActive");
                                let x_last = s(&x, "lastActive");
                                if !u_last.is_empty()
                                    && u_last != NEVER
                                    && (x_last.is_empty() || x_last == NEVER || earlier_iso(x_last, u_last))
                                {
                                    x.insert("lastActive".into(), u["lastActive"].clone());
                                }
                                c.users.put(index, x);
                            }
                            None => {
                                u.insert("channel".into(), new.clone().into());
                                let pushed = c.users.len();
                                c.users.push(u);
                                at.insert(id, pushed);
                            }
                        }
                    }
                }
            }
        }
        self.community_changed();
        crate::host::chat();
        crate::host::changed();
    }

    /// Credits and users from a trigger that fired.
    pub(super) fn record(self: &Rc<Self>, kind: u32, args: &Obj) {
        // A test (an overlay's, a trigger's) gives no credits.
        if self.memory_saver || args.get("isTest") == Some(&Value::Bool(true)) {
            return;
        }
        let name = |k: &str| s(args, k).to_string();
        let who = [name("user"), name("userName"), name("gameName")]
            .into_iter()
            .find(|x| !x.is_empty())
            .unwrap_or_default();
        match kind {
            118 => self.credit("gameupdates", &name("gameName")),
            111 => self.credit("hypetrains", &format!("Level {}", n(args, "level"))),
            112 | 35024 => {
                self.credit("rewardredemptions", &who);
                if !who.is_empty() {
                    self.st.borrow_mut().community.credits.redeemed(who);
                }
            }
            _ => {
                if let Some(ev) = event_of(kind) {
                    self.credit(ev, &who);
                }
            }
        }
    }

    fn credit(&self, list: &str, name: &str) {
        if self.memory_saver {
            return;
        }
        {
            let c = &mut self.st.borrow_mut().community.credits;
            c.add(list, name, false);
            c.last_write = unix();
        }
        self.community_changed();
    }

    /// Someone seen in a platform's recent history (read when joining): added to the Community tab when
    /// not there yet, with no message counted and no credits.
    pub(super) fn seen_in_history(&self, l: &super::chatlog::Line) {
        if self.memory_saver {
            return;
        }
        if l.user_id.is_empty() || l.note {
            return;
        }
        let channel = self.broadcaster(&l.platform);
        let mut st = self.st.borrow_mut();
        let users = &mut st.community.users;
        if users.find(&l.platform, &l.user_id, &channel).is_some() {
            return;
        }
        let role = if l.broadcaster {
            4
        } else if l.moderator {
            3
        } else if l.vip {
            2
        } else {
            1
        };
        let now = super::globals::iso_now();
        let u = json!({"id": l.user_id, "name": l.user.to_lowercase(), "display": l.user, "role": role,
            "subscribed": l.subscriber, "type": l.platform, "channel": channel, "firstMessage": now,
            "present": false, "previousActive": NEVER, "lastActive": now, "exempt": false, "color": l.color});
        if let Value::Object(u) = u {
            users.push(u);
        }
        drop(st);
        self.community_changed();
    }

    /// A chat message: the users present for the credits, and the user's record.
    pub(super) fn spoke(&self, c: &Chat) {
        if self.memory_saver {
            return;
        }
        let (id, platform, display) = (c.user_id.as_str(), c.platform.as_str(), c.user.as_str());
        if id.is_empty() || c.bot || c.internal {
            return;
        }
        let role = if c.broadcaster {
            4
        } else if c.moderator {
            3
        } else if c.vip {
            2
        } else {
            1
        };
        let now = super::globals::iso_now();
        let channel = self.broadcaster(platform);
        {
            let mut st = self.st.borrow_mut();
            let cm = &mut st.community;
            cm.credits.add("users", display, true);
            match role {
                3 => cm.credits.add("moderators", display, true),
                2 => cm.credits.add("vips", display, true),
                _ => {}
            }
            if c.subscriber {
                cm.credits.add("subscribers", display, true);
            }
            cm.credits.last_write = unix();
            let index = cm.users.find(platform, id, &channel);
            let mut u = match index {
                Some(i) => cm.users.get(i),
                None => match json!({"id": id, "name": "", "display": "", "role": 1, "subscribed": false,
                    "type": platform, "channel": channel, "firstMessage": now, "present": true,
                    "previousActive": NEVER, "lastActive": NEVER, "exempt": false})
                {
                    Value::Object(u) => u,
                    _ => unreachable!("user record"),
                },
            };
            if s(&u, "channel").is_empty() {
                u.insert("channel".into(), channel.clone().into());
            }
            // A new visit (half an hour quiet): the last one becomes the previous.
            // What the Community tab shows: messages sent, and the time spent chatting (gaps under half an
            // hour between messages add up).
            let last = s(&u, "lastActive").to_string();
            let (quiet, gap) = activity_gap(&last, &now);
            if quiet && last != NEVER {
                u.insert("previousActive".into(), last.clone().into());
            }
            let (messages, active) = (n(&u, "messages").max(0.0) as u64, n(&u, "activeSecs").max(0.0) as u64);
            u.insert("messages".into(), json!(messages.saturating_add(1)));
            u.insert("activeSecs".into(), json!(active.saturating_add(gap.unwrap_or(0))));
            let login = s(&c.args, "userName");
            let name = if login.is_empty() {
                display.to_lowercase()
            } else {
                login.to_lowercase()
            };
            for (k, v) in [
                ("name", json!(name)),
                ("display", json!(display)),
                ("role", json!(role)),
                ("subscribed", json!(c.subscriber)),
                ("color", json!(s(&c.args, "color"))),
                ("present", json!(true)),
                ("lastActive", json!(now)),
            ] {
                u.insert(k.into(), v);
            }
            match index {
                Some(i) => cm.users.put(i, u),
                None => cm.users.push(u),
            }
        }
        self.community_changed();
    }

    /// The quote sub-actions (1000, 1035-1037) and Reset First Words / Reset Credits (1026, 1027).
    pub(super) fn community_sub(self: &Rc<Self>, ctx: &mut Ctx, o: &Obj, kind: u64) {
        let quote_id = |ctx: &Ctx| {
            let id = o
                .get("quoteId")
                .map(|v| v.as_str().map_or_else(|| v.to_string(), String::from));
            self.expand(ctx, &id.unwrap_or_default()).trim().parse::<u64>().ok()
        };
        match kind {
            1026 => self.reset_first_words(None),
            1027 => self.reset_credits(),
            1035 => drop(
                ctx.args
                    .insert("quoteCount".into(), self.cfg.borrow().quotes.len().into()),
            ),
            1000 => {
                let id = quote_id(ctx);
                let cfg = self.cfg.borrow();
                let quotes = &cfg.quotes;
                let q = if n(o, "quoteType") as u64 == 1 {
                    quotes.iter().find(|q| q.get("id").and_then(Value::as_u64) == id)
                } else if quotes.is_empty() {
                    None
                } else {
                    quotes.get((crate::math::random() * quotes.len() as f64) as usize % quotes.len())
                };
                if let Some(q) = q {
                    ctx.args.extend(quote_args(q));
                }
            }
            1036 => {
                let id = quote_id(ctx).unwrap_or(0);
                let found = self
                    .cfg
                    .borrow()
                    .quotes
                    .iter()
                    .any(|q| q.get("id").and_then(Value::as_u64) == Some(id));
                let a = &mut ctx.args;
                a.insert("success".into(), found.into());
                if found {
                    self.change(|c| c.quotes.retain(|q| q.get("id").and_then(Value::as_u64) != Some(id)));
                    a.insert("quoteId".into(), id.to_string().into());
                } else {
                    a.insert(
                        "error".into(),
                        format!("Unable to delete quote {id}, it does not exist").into(),
                    );
                }
            }
            1037 => {
                let text = self.expand(ctx, s(o, "quoteVariable"));
                // The caller, else the broadcaster.
                let a = &ctx.args;
                let caller_id = a
                    .get("userId")
                    .filter(|v| !v.is_null())
                    .map(crate::vars::text)
                    .unwrap_or_default();
                let (user, id, platform) = if caller_id.is_empty() {
                    let bid = a
                        .get("broadcastUserId")
                        .filter(|v| !v.is_null())
                        .map(crate::vars::text)
                        .unwrap_or_default();
                    (s(a, "broadcastUser"), bid, "twitch")
                } else {
                    (s(a, "user"), caller_id, s(a, "userType"))
                };
                let q = self.add_quote(&text, user, &id, if platform.is_empty() { "twitch" } else { platform });
                ctx.args.insert("success".into(), true.into());
                ctx.args.extend(quote_args(&q));
            }
            _ => {}
        }
    }

    /// Adds a quote (Quote Added fires) and gives it back.
    pub fn add_quote(self: &Rc<Self>, text: &str, user: &str, user_id: &str, platform: &str) -> Obj {
        let (game_id, game) = crate::twitch::current_game();
        let id = self
            .cfg
            .borrow()
            .quotes
            .iter()
            .filter_map(|q| q.get("id").and_then(Value::as_u64))
            .max()
            .unwrap_or(0)
            .saturating_add(1);
        let q = json!({"id": id, "timestamp": super::globals::iso_now(), "userId": user_id, "user": user,
            "platform": platform, "gameId": game_id, "gameName": game, "quote": text});
        let q = q.as_object().cloned().unwrap_or_default();
        self.change(|c| c.quotes.push(q.clone()));
        let mut args = quote_args(&q);
        args.retain(|k, _| {
            matches!(
                k.as_str(),
                "quote" | "quoteId" | "quoteUser" | "quoteGame" | "quoteTime"
            )
        });
        self.fire(T_QUOTE_ADDED, "Quote Added", "Core/Quotes", "Quote", &args, |_| true);
        self.emit("Quote", "Added", || json!(args));
        q
    }
}

/// A quote's variables, as Get Quote sets them.
pub fn quote_args(q: &Obj) -> Obj {
    let ts = s(q, "timestamp");
    let day = parse(ts).map(|t| crate::fmt::date(&t, "d")).unwrap_or_default();
    let mut a = Obj::new();
    for (k, v) in [
        ("quoteTimestamp", json!(ts)),
        ("quoteTime", json!(day)),
        (
            "quoteId",
            json!(q.get("id").and_then(Value::as_u64).unwrap_or(0).to_string()),
        ),
        ("quoteUserId", json!(s(q, "userId"))),
        ("quoteUser", json!(s(q, "user"))),
        ("quotePlatform", json!(s(q, "platform"))),
        ("quoteGame", json!(s(q, "gameName"))),
        ("quote", json!(s(q, "quote"))),
    ] {
        a.insert(k.into(), v);
    }
    a
}

#[cfg(test)]
mod tests {
    use super::*;

    fn engine() -> Rc<Engine> {
        let cfg = std::sync::Arc::new(tokio::sync::watch::channel(crate::Config::default()).0);
        Engine::new(cfg, |_| {})
    }

    #[test]
    fn saver_skips_community_and_chat_but_keeps_processing() {
        let cfg = crate::Config {
            memory_saver: true,
            ..Default::default()
        };
        let cfg = std::sync::Arc::new(tokio::sync::watch::channel(cfg).0);
        let e = Engine::new(cfg.clone(), |_| {});
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        tokio::task::LocalSet::new().block_on(&rt, async {
            for i in 0..10000 {
                let c = Chat {
                    platform: "twitch".into(),
                    user_id: i.to_string(),
                    user: format!("viewer{i}"),
                    ..Default::default()
                };
                e.chat(&c);
                e.record(112, &json!({"user":format!("viewer{i}")}).as_object().unwrap().clone());
            }
            assert!(e.users().is_empty());
            assert_eq!(e.community_rev(), 0);
            assert!(e.st.borrow().community.speakers.is_empty());
            assert!(e.chat_sync(0, 0).2.is_empty());
            assert!(e.chatters("twitch").is_empty());
            assert!(e.chat_emotes("twitch").is_empty());
            assert_eq!(e.st.borrow().chat_lines, 10000);
            // A pending disable does not partially change the running policy.
            cfg.send_modify(|c| c.memory_saver = false);
            assert!(e.memory_saver);
        });
    }

    #[test]
    fn credits_and_users_from_triggers() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        tokio::task::LocalSet::new().block_on(&rt, async {
            let e = engine();
            let args = |v: Value| v.as_object().cloned().unwrap();
            assert_eq!(e.community_rev(), 0);
            e.record(101, &args(json!({"user": "Ana"})));
            e.record(101, &args(json!({"user": "Ana"})));
            e.record(112, &args(json!({"user": "Bo"})));
            e.spoke(&Chat {
                platform: "twitch".into(),
                user_id: "7".into(),
                user: "Cy".into(),
                moderator: true,
                ..Default::default()
            });
            // Every change moves the revision, so the Community tab knows to reload.
            assert_eq!(e.community_rev(), 4);
            let c = e.credits();
            assert_eq!(c["events"]["follows"], json!(["Ana"]));
            assert_eq!(c["top"]["channelRewards"], json!(["Bo"]));
            assert_eq!(c["users"]["moderators"], json!(["Cy"]));
            let u = &e.users()[0];
            assert_eq!((s(u, "display"), u["role"].as_u64()), ("Cy", Some(3)));
            assert!(e.first_words("twitch", "Cy") && !e.first_words("twitch", "cy"));
            e.reset_first_words(Some("kick"));
            assert!(!e.first_words("twitch", "cy"));
            e.reset_first_words(None);
            assert!(e.first_words("twitch", "cy"));
        });
    }

    /// The community and the chat belong to the channel read: another channel starts clean, and the
    /// first comes back as it was.
    #[test]
    fn each_channel_keeps_its_own_community() {
        let local = tokio::task::LocalSet::new();
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        local.block_on(&rt, async {
            let e = engine();
            let say = |id: &str, name: &str| {
                e.spoke(&Chat {
                    platform: "kick".into(),
                    user_id: id.into(),
                    user: name.into(),
                    ..Default::default()
                })
            };
            e.cfg.send_modify(|c| c.kick.channel = "Ana".into());
            say("1", "Zed");
            assert_eq!(e.users().len(), 1);
            assert_eq!(e.broadcaster("kick"), "ana");
            // Another channel: nobody there yet, and the old chat is gone.
            e.cfg.send_modify(|c| c.kick.channel = "bia".into());
            e.channel_changed("kick", "ana", Leftover::Keep);
            assert!(e.users().is_empty() && e.community_user("kick", "1").is_none());
            say("2", "Yan");
            assert_eq!(e.users().len(), 1);
            // Back to the first: its people, not the other's.
            e.cfg.send_modify(|c| c.kick.channel = "ana".into());
            let names: Vec<_> = e.users().iter().map(|u| s(u, "display").to_string()).collect();
            assert_eq!(names, ["Zed"]);
            // The same person in two channels is two records.
            say("2", "Yan");
            assert_eq!(e.users().len(), 2);
        });
    }

    fn user(id: &str, channel: &str, messages: u64, first: &str) -> Obj {
        json!({"id": id, "name": id, "display": id, "role": 1, "subscribed": true, "type": "kick", "channel": channel,
            "firstMessage": first, "present": true, "previousActive": "2026-01-01T10:00:00.1234567-03:00",
            "lastActive": "2026-02-02T10:00:00.5-03:00", "exempt": false, "color": "#FF0000",
            "messages": messages, "activeSecs": 60})
        .as_object()
        .cloned()
        .unwrap()
    }

    #[test]
    fn a_record_is_written_small_and_read_back_whole() {
        let mut u = user("7", "ana", 0, "2026-01-01T09:00:00.9999999-03:00");
        u.insert("role".into(), json!(1));
        u.insert("subscribed".into(), json!(false));
        u.insert("present".into(), json!(false));
        u.insert("previousActive".into(), json!(NEVER));
        let whole = u.clone();
        shrink(&mut u);
        assert!(!u.contains_key("role") && !u.contains_key("present") && !u.contains_key("messages"));
        assert_eq!(
            s(&u, "firstMessage"),
            "2026-01-01T09:00:00-03:00",
            "no fraction of a second"
        );
        assert_eq!(s(&u, "lastActive"), "2026-02-02T10:00:00-03:00");
        expand(&mut u);
        assert_eq!(u["role"], 1);
        assert_eq!(u["present"], false);
        assert_eq!(u["previousActive"], NEVER);
        assert_eq!(u["messages"], 0);
        assert_eq!(s(&u, "id"), s(&whole, "id"));
    }

    #[test]
    fn leaving_a_channel_keeps_moves_or_deletes_its_people() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        tokio::task::LocalSet::new().block_on(&rt, async {
            let channels = |e: &Rc<Engine>| {
                e.st.borrow()
                    .community
                    .users
                    .iter()
                    .map(|u| format!("{}@{}", s(&u, "id"), s(&u, "channel")))
                    .collect::<Vec<_>>()
            };
            let setup = || {
                let e = engine();
                e.cfg.send_modify(|c| c.kick.channel = "bia".into());
                {
                    let c = &mut e.st.borrow_mut().community;
                    c.users = vec![
                        user("1", "ana", 5, "2026-01-01T09:00:00-03:00"),
                        user("2", "ana", 1, "2026-01-02T09:00:00-03:00"),
                        user("1", "bia", 2, "2026-03-01T09:00:00-03:00"),
                    ]
                    .into();
                    c.credits.add("users", "Zed", true);
                }
                e
            };
            // Apart: still there, as an archive (nothing of the moment).
            let e = setup();
            assert_eq!(e.community_of("kick", "Ana"), 2);
            e.channel_changed("kick", "ana", Leftover::Keep);
            assert_eq!(channels(&e), ["1@ana", "2@ana", "1@bia"]);
            let kept = e.st.borrow().community.users.get(0);
            assert!(!kept.contains_key("color") && !kept.contains_key("present"));
            assert_eq!(kept["messages"], 5);
            // Moved: they are the new channel's, and who was there already adds up.
            let e = setup();
            e.channel_changed("kick", "ana", Leftover::Move);
            assert_eq!(channels(&e), ["1@bia", "2@bia"]);
            let st = e.st.borrow();
            let one = st.community.users.iter().find(|u| s(u, "id") == "1").unwrap();
            assert_eq!(one["messages"], 7, "5 and 2");
            assert_eq!(
                s(&one, "firstMessage"),
                "2026-01-01T09:00:00-03:00",
                "the earlier first time"
            );
            drop(st);
            // Deleted: gone, with the stream's credits.
            let e = setup();
            e.channel_changed("kick", "ana", Leftover::Delete);
            assert_eq!(channels(&e), ["1@bia"]);
            assert!(e.st.borrow().community.credits.users.is_empty());
        });
    }

    #[test]
    fn a_damaged_community_is_kept_aside_and_counting_goes_on() {
        let (dir, path, _) = scratch();
        std::fs::write(&path, b"{bad").unwrap();
        let e = engine();
        e.load_community_from(&path);
        assert!(!e.st.borrow().community.read_failed);
        assert_eq!(std::fs::read(dir.join("community.json.damaged")).unwrap(), b"{bad");
        e.flush_community_to(&path).unwrap();
        assert!(serde_json::from_reader::<_, Community>(std::fs::File::open(&path).unwrap()).is_ok());
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// A folder where the file should be stands in for one the system won't let us read.
    #[test]
    fn a_community_that_cant_be_read_is_never_written_over() {
        let (dir, path, _) = scratch();
        std::fs::create_dir(&path).unwrap();
        let e = engine();
        e.load_community_from(&path);
        assert!(e.st.borrow().community.read_failed);
        e.flush_community_to(&path).unwrap();
        assert!(path.is_dir());
        std::fs::remove_dir(&path).unwrap();
        std::fs::write(&path, br#"{"users":[],"credits":{}}"#).unwrap();
        e.load_community_from(&path);
        assert!(!e.st.borrow().community.read_failed);
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// A folder of its own, with the paths of the file and of its journal.
    fn scratch() -> (std::path::PathBuf, std::path::PathBuf, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("streamerz-community-{}", crate::engine::uuid()));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("community.json");
        let changes = journal::beside(&path);
        (dir, path, changes)
    }

    fn says(e: &Engine, id: &str) {
        e.spoke(&Chat {
            platform: "twitch".into(),
            user_id: id.into(),
            user: format!("Viewer{id}"),
            ..Default::default()
        });
    }

    fn counts(e: &Engine) -> Vec<(String, u64)> {
        e.users()
            .iter()
            .map(|u| (s(u, "id").to_string(), n(u, "messages") as u64))
            .collect()
    }

    fn loaded(path: &std::path::Path) -> Rc<Engine> {
        let e = engine();
        e.load_community_from(path);
        e
    }

    #[test]
    fn a_save_adds_only_what_changed_and_a_crash_loses_none_of_it() {
        let (dir, path, changes) = scratch();
        let e = engine();
        for i in 0..300 {
            says(&e, &i.to_string());
        }
        e.save_community_changes(&path).unwrap();
        assert!(!changes.exists(), "nothing on disk to add to yet: written whole");
        let whole = std::fs::read(&path).unwrap();

        says(&e, "7");
        says(&e, "7");
        says(&e, "new");
        e.record(112, &json!({"user": "Bo"}).as_object().cloned().unwrap());
        e.record(101, &json!({"user": "Ana"}).as_object().cloned().unwrap());
        e.save_community_changes(&path).unwrap();
        e.record(112, &json!({"user": "Bo"}).as_object().cloned().unwrap());
        says(&e, "7");
        e.save_community_changes(&path).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), whole, "the file itself is left alone");
        let added = std::fs::read_to_string(&changes).unwrap();
        assert_eq!(added.matches("\"user\":").count(), 3, "{added}");

        // No quit: what a start after a crash finds.
        let back = loaded(&path);
        assert_eq!(counts(&back), counts(&e));
        assert_eq!(back.credits(), e.credits());
        assert_eq!(back.st.borrow().community.credits.redeems["Bo"], 2);
        // The next save puts it all in the one file again.
        says(&back, "8");
        back.save_community_changes(&path).unwrap();
        assert!(!changes.exists());
        assert_eq!(counts(&loaded(&path)), counts(&back));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn changes_never_go_on_a_file_they_do_not_follow() {
        let (dir, path, changes) = scratch();
        let e = engine();
        says(&e, "1");
        e.flush_community_to(&path).unwrap();
        let first = std::fs::read(&path).unwrap();
        says(&e, "1");
        e.save_community_changes(&path).unwrap();
        let old_changes = std::fs::read(&changes).unwrap();
        // The program ended between writing the file and removing the changes already in it.
        says(&e, "1");
        e.flush_community_to(&path).unwrap();
        assert!(!changes.exists());
        std::fs::write(&changes, &old_changes).unwrap();
        assert_eq!(counts(&loaded(&path)), [("1".into(), 3)]);
        // A file an older version wrote has no name to follow.
        std::fs::write(
            &path,
            br#"{"users":[{"id":"1","type":"twitch","messages":9}],"credits":{}}"#,
        )
        .unwrap();
        let old = loaded(&path);
        assert_eq!(counts(&old), [("1".into(), 9)]);
        says(&old, "1");
        old.save_community_changes(&path).unwrap();
        assert!(!changes.exists());
        // The very file they follow, put back.
        std::fs::write(&path, first).unwrap();
        std::fs::write(&changes, &old_changes).unwrap();
        assert_eq!(counts(&loaded(&path)), [("1".into(), 2)]);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn half_written_changes_are_read_up_to_the_break() {
        let (dir, path, changes) = scratch();
        let e = engine();
        says(&e, "1");
        e.flush_community_to(&path).unwrap();
        for id in ["1", "2", "3"] {
            says(&e, id);
            e.save_community_changes(&path).unwrap();
        }
        let whole = std::fs::read(&changes).unwrap();
        for lost in [1, 20, 60] {
            std::fs::write(&changes, &whole[..whole.len() - lost]).unwrap();
            let back = loaded(&path);
            assert_eq!(counts(&back)[..2], [("1".into(), 2), ("2".into(), 1)]);
            // Nothing is added after the break, where it would never be read.
            assert!(!back.st.borrow().community.can_append());
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn what_the_changes_cannot_tell_is_saved_whole() {
        let (dir, path, changes) = scratch();
        let e = engine();
        e.cfg.send_modify(|c| c.twitch.channel = "ana".into());
        says(&e, "1");
        e.record(101, &json!({"user": "Ana"}).as_object().cloned().unwrap());
        e.flush_community_to(&path).unwrap();
        // Credits emptied.
        e.st.borrow_mut().community.credits.clear();
        e.save_community_changes(&path).unwrap();
        assert!(!changes.exists());
        assert_eq!(loaded(&path).credits()["events"]["follows"], json!([]));
        // The people of a channel deleted.
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        tokio::task::LocalSet::new().block_on(&rt, async {
            e.cfg.send_modify(|c| c.twitch.channel = "bia".into());
            e.channel_changed("twitch", "ana", Leftover::Delete);
        });
        e.save_community_changes(&path).unwrap();
        assert!(!changes.exists() && !std::fs::read_to_string(&path).unwrap().contains("Viewer1"));
        // More people than are worth telling one by one.
        for i in 0..users::MANY + 5 {
            says(&e, &format!("x{i}"));
        }
        assert!(e.st.borrow().community.credits.added.is_empty());
        e.save_community_changes(&path).unwrap();
        assert!(!changes.exists());
        assert_eq!(loaded(&path).st.borrow().community.users.len(), users::MANY + 5);
        // The changes grown past the file they follow.
        for _ in 0..3000 {
            for i in 0..5 {
                says(&e, &format!("x{i}"));
            }
            e.save_community_changes(&path).unwrap();
        }
        assert!(std::fs::metadata(&changes).map_or(0, |m| m.len()) < 600 * 1024);
        let back = loaded(&path);
        assert_eq!(back.st.borrow().community.users.len(), users::MANY + 5);
        let messages = |e: &Engine| {
            e.st.borrow()
                .community
                .users
                .iter()
                .map(|u| n(&u, "messages") as u64)
                .sum::<u64>()
        };
        assert_eq!(messages(&back), (users::MANY + 5 + 3000 * 5) as u64);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn changes_that_cannot_be_written_are_kept_for_a_whole_save() {
        let (dir, path, changes) = scratch();
        let e = engine();
        says(&e, "1");
        e.flush_community_to(&path).unwrap();
        // A folder in the journal's place.
        std::fs::create_dir(&changes).unwrap();
        says(&e, "2");
        assert!(e.st.borrow_mut().community.append(&path).is_err());
        e.save_community_changes(&path).unwrap();
        assert_eq!(counts(&loaded(&path)), [("1".into(), 1), ("2".into(), 1)]);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn failed_streaming_save_preserves_the_previous_file() {
        struct Broken;
        impl Serialize for Broken {
            fn serialize<S: serde::Serializer>(&self, _: S) -> Result<S::Ok, S::Error> {
                Err(serde::ser::Error::custom("test failure"))
            }
        }
        let dir = std::env::temp_dir().join(format!(
            "streamerz-community-save-{}-{}",
            std::process::id(),
            crate::fmt::unix_now().as_nanos()
        ));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("community.json");
        std::fs::write(&path, b"previous").unwrap();
        assert!(write_snapshot(&path, &Broken).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"previous");
        // Failed atomic save leaves no orphan temporary files behind.
        let leftover: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(leftover, ["community.json"]);
        let value = json!({"users":[],"credits":{}});
        write_snapshot(&path, &value).unwrap();
        assert_eq!(
            serde_json::from_slice::<Value>(&std::fs::read(&path).unwrap()).unwrap(),
            value
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn activity_gap_uses_exact_calendar_and_handles_never_and_month_rollover() {
        assert_eq!(activity_gap(NEVER, "2026-03-01T00:05:00Z"), (true, None));
        assert_eq!(activity_gap("", "2026-03-01T00:05:00Z"), (true, None));
        // Feb 28 23:55 to Mar 1 00:05 is 10 minutes (same visit, 600s active).
        assert_eq!(
            activity_gap("2026-02-28T23:55:00Z", "2026-03-01T00:05:00Z"),
            (false, Some(600))
        );
        // 30 minutes and 1 second starts a new visit.
        assert_eq!(
            activity_gap("2026-03-01T00:00:00Z", "2026-03-01T00:30:01Z"),
            (true, None)
        );
        // Different timezone offsets representing 5 minutes apart.
        assert_eq!(
            activity_gap("2026-03-01T00:00:00-03:00", "2026-03-01T03:05:00Z"),
            (false, Some(300))
        );
        // Slight clock skew backwards stays in the same visit with 0 added seconds.
        assert_eq!(
            activity_gap("2026-03-01T00:05:00Z", "2026-03-01T00:04:50Z"),
            (false, Some(0))
        );
    }

    #[test]
    fn spoke_falls_back_to_display_login_and_empty_first_words_is_ignored() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        tokio::task::LocalSet::new().block_on(&rt, async {
            let e = engine();
            assert!(!e.first_words("twitch", ""));
            e.spoke(&Chat {
                platform: "twitch".into(),
                user_id: "99".into(),
                user: "MixedCase".into(),
                ..Default::default()
            });
            let u = e.community_user("twitch", "99").unwrap();
            assert_eq!(s(&u, "name"), "mixedcase");
            assert_eq!(s(&u, "display"), "MixedCase");
            assert_eq!(u["messages"], 1);
            assert_eq!(u["activeSecs"], 0);
            // Empty reward redemption user is not recorded in top.channelRewards.
            e.record(112, &Obj::new());
            assert_eq!(e.credits()["top"]["channelRewards"], json!([]));
        });
    }

    #[test]
    fn move_merges_empty_first_message_and_keeps_newer_last_active() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        tokio::task::LocalSet::new().block_on(&rt, async {
            let e = engine();
            e.cfg.send_modify(|c| c.kick.channel = "newch".into());
            {
                let c = &mut e.st.borrow_mut().community;
                let mut old_rec = user("1", "oldch", 3, "2026-01-10T10:00:00Z");
                old_rec.insert("lastActive".into(), json!("2026-05-01T12:00:00Z"));
                let mut new_rec = user("1", "newch", 2, "");
                new_rec.insert("lastActive".into(), json!("2026-03-01T12:00:00Z"));
                c.users = vec![old_rec, new_rec].into();
            }
            e.channel_changed("kick", "oldch", Leftover::Move);
            let merged = e.community_user("kick", "1").unwrap();
            assert_eq!(merged["messages"], 5);
            assert_eq!(s(&merged, "firstMessage"), "2026-01-10T10:00:00Z");
            assert_eq!(s(&merged, "lastActive"), "2026-05-01T12:00:00Z");
        });
    }

    #[test]
    fn add_quote_sub_action_handles_numeric_and_empty_user_ids() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        tokio::task::LocalSet::new().block_on(&rt, async {
            let e = engine();
            let o = |v: Value| v.as_object().cloned().unwrap();
            // Numeric userId from platform args.
            let mut ctx = Ctx {
                args: o(json!({"user": "Ana", "userId": 12345, "userType": "kick"})),
                group: String::new(),
            };
            e.community_sub(&mut ctx, &o(json!({"quoteVariable": "hello"})), 1037);
            assert_eq!(s(&ctx.args, "quoteUserId"), "12345");
            assert_eq!(s(&ctx.args, "quotePlatform"), "kick");
            // Empty/null userId falls back to broadcaster.
            let mut ctx2 = Ctx {
                args: o(json!({"userId": "", "broadcastUser": "Host", "broadcastUserId": 77})),
                group: String::new(),
            };
            e.community_sub(&mut ctx2, &o(json!({"quoteVariable": "world"})), 1037);
            assert_eq!(s(&ctx2.args, "quoteUser"), "Host");
            assert_eq!(s(&ctx2.args, "quoteUserId"), "77");
        });
    }

    /// A busy chat saves every 50 changes; a slow one a minute after the last save, so a crash loses
    /// little.
    #[test]
    fn community_save_is_due() {
        assert!(due(0, 1000, 1001));
        assert!(!due(7, 1000, 1059));
        assert!(due(7, 1000, 1060));
    }

    #[test]
    fn quotes_add_get_delete() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        tokio::task::LocalSet::new().block_on(&rt, async {
            let e = engine();
            let q = e.add_quote("hi there", "Ana", "1", "twitch");
            assert_eq!(q["id"], 1);
            e.add_quote("second", "Bo", "2", "kick");
            let mut ctx = Ctx {
                args: Obj::new(),
                group: String::new(),
            };
            let o = |v: Value| v.as_object().cloned().unwrap();
            e.community_sub(&mut ctx, &o(json!({"quoteType": 1, "quoteId": 2})), 1000);
            assert_eq!((s(&ctx.args, "quote"), s(&ctx.args, "quoteUser")), ("second", "Bo"));
            e.community_sub(&mut ctx, &o(json!({"quoteId": 1})), 1036);
            assert_eq!(ctx.args["success"], true);
            e.community_sub(&mut ctx, &o(json!({})), 1035);
            assert_eq!(ctx.args["quoteCount"], 1);
        });
    }
}

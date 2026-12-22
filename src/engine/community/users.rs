//! Compact resident user records. Only the record being changed becomes a JSON map.

use super::{s, SavedUser};
use crate::model::Obj;
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;
use std::borrow::Cow;
use std::collections::HashMap;
use std::hash::{BuildHasher, BuildHasherDefault, Hasher, RandomState};
use std::io::{self, Write};

/// Past this many changes to write, a whole save is as good.
pub(super) const MANY: usize = 1000;

/// Only the columns needed by the Community list. Full records stay packed in the engine.
#[derive(Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub(crate) struct UserRow {
    #[serde(rename = "type")]
    pub platform: String,
    pub id: String,
    pub channel: String,
    pub display: String,
    pub role: u64,
    pub first_message: String,
    pub last_active: String,
}

impl Default for UserRow {
    fn default() -> Self {
        Self {
            platform: String::new(),
            id: String::new(),
            channel: String::new(),
            display: String::new(),
            role: 1,
            first_message: String::new(),
            last_active: String::new(),
        }
    }
}

impl UserRow {
    fn from_obj(value: &Obj) -> Self {
        Self {
            platform: s(value, "type").into(),
            id: s(value, "id").into(),
            channel: s(value, "channel").into(),
            display: s(value, "display").into(),
            role: value.get("role").and_then(serde_json::Value::as_u64).unwrap_or(1),
            first_message: s(value, "firstMessage").into(),
            last_active: s(value, "lastActive").into(),
        }
    }
}

/// Who a record is of.
#[derive(Default, Deserialize)]
#[serde(default)]
struct Identity<'a> {
    #[serde(borrow, rename = "type")]
    platform: Cow<'a, str>,
    #[serde(borrow)]
    channel: Cow<'a, str>,
    #[serde(borrow)]
    id: Cow<'a, str>,
}

impl<'a> Identity<'a> {
    fn of(value: &'a Obj) -> Self {
        Self {
            platform: s(value, "type").into(),
            channel: s(value, "channel").into(),
            id: s(value, "id").into(),
        }
    }
}

/// A person's record as it is written to the file.
struct Record(Box<RawValue>);

impl Record {
    fn new(value: &Obj) -> Self {
        Self(serde_json::value::to_raw_value(&SavedUser(value)).expect("user JSON"))
    }

    fn row(&self) -> UserRow {
        serde_json::from_str(self.0.get()).unwrap_or_else(|_| UserRow::from_obj(&self.get()))
    }

    fn get(&self) -> Obj {
        serde_json::from_str(self.0.get()).unwrap_or_default()
    }
}

/// Whether a record in the file is written the compact way: no spaces between values (an older or a hand
/// edited file), and no escapes, which only a full read checks.
fn is_compact(text: &str) -> bool {
    !text.bytes().any(|b| matches!(b, b'\\' | b'\n')) && !text.contains("\": ")
}

/// The index's keys are hashes already.
#[derive(Default)]
struct AsIs(u64);

impl Hasher for AsIs {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, _: &[u8]) {
        unreachable!("only whole hashes");
    }
    fn write_u64(&mut self, hash: u64) {
        self.0 = hash;
    }
}

/// Packed records, and where each person's is: by the hash of who they are, as the names themselves are in
/// the records (two people out of a million sharing one: a chance in 30 million). This does not discard
/// historical users.
#[derive(Default)]
pub(super) struct Users {
    records: Vec<Record>,
    index: HashMap<u64, u32, BuildHasherDefault<AsIs>>,
    keys: RandomState,
    /// Somebody has two records (an old file): the first counts.
    twins: bool,
    /// Records changed since the last save, and whether they moved or are too many to tell.
    changed: Vec<u32>,
    rebuilt: bool,
}

impl Users {
    pub fn len(&self) -> usize {
        self.records.len()
    }

    pub fn push(&mut self, value: Obj) {
        self.place(self.key(&Identity::of(&value)), self.records.len());
        self.records.push(Record::new(&value));
        self.mark(self.records.len() - 1);
    }

    /// Adds a record as the file has it, when it can be kept that way.
    fn read(&mut self, raw: Box<RawValue>) -> Result<(), serde_json::Error> {
        let text = raw.get();
        let who = is_compact(text).then(|| serde_json::from_str::<Identity>(text));
        let Some(Ok(who)) = who else {
            self.push(serde_json::from_str(text)?);
            return Ok(());
        };
        self.place(self.key(&who), self.records.len());
        self.records.push(Record(raw));
        Ok(())
    }

    pub fn find(&self, platform: &str, id: &str, channel: &str) -> Option<usize> {
        let at = |channel: &str| {
            let key = self.key(&Identity {
                platform: platform.into(),
                channel: channel.into(),
                id: id.into(),
            });
            self.index.get(&key).map(|&index| index as usize)
        };
        let exact = at(channel);
        if channel.is_empty() {
            return exact;
        }
        exact.into_iter().chain(at("")).min()
    }

    fn key(&self, who: &Identity) -> u64 {
        self.keys.hash_one((&*who.platform, &*who.channel, &*who.id))
    }

    fn key_at(&self, index: usize) -> u64 {
        let record = &self.records[index];
        match serde_json::from_str::<Identity>(record.0.get()) {
            Ok(who) => self.key(&who),
            Err(_) => self.key(&Identity::of(&record.get())),
        }
    }

    /// The index's entry for the record at `index`; the first record of somebody with two keeps it.
    fn place(&mut self, key: u64, index: usize) {
        let index = index as u32;
        self.index
            .entry(key)
            .and_modify(|at| {
                *at = index.min(*at);
                self.twins = true;
            })
            .or_insert(index);
    }

    fn mark(&mut self, index: usize) {
        if self.rebuilt {
            return;
        }
        self.changed.push(index as u32);
        if self.changed.len() > MANY {
            self.moved();
        }
    }

    /// The records can no longer be told apart from the file's one by one.
    fn moved(&mut self) {
        self.rebuilt = true;
        self.changed = Vec::new();
    }

    pub fn rebuilt(&self) -> bool {
        self.rebuilt
    }

    pub fn changed(&self) -> bool {
        self.rebuilt || !self.changed.is_empty()
    }

    pub fn saved(&mut self) {
        self.rebuilt = false;
        self.changed.clear();
    }

    /// The records changed since the last save, as the journal's lines.
    pub fn write_changed(&mut self, out: &mut Vec<u8>) -> io::Result<()> {
        self.changed.sort_unstable();
        self.changed.dedup();
        for &index in &self.changed {
            writeln!(out, "{{\"user\":{}}}", self.records[index as usize].0.get())?;
        }
        Ok(())
    }

    pub fn get(&self, index: usize) -> Obj {
        self.records[index].get()
    }

    pub fn put(&mut self, index: usize, value: Obj) {
        let key = self.key(&Identity::of(&value));
        if self.index.get(&key) == Some(&(index as u32)) {
            self.records[index] = Record::new(&value);
        } else if self.twins {
            self.records[index] = Record::new(&value);
            self.reindex();
        } else {
            let old = self.key_at(index);
            self.index.remove(&old);
            self.records[index] = Record::new(&value);
            self.place(key, index);
        }
        self.mark(index);
    }

    pub fn rows(&self) -> impl Iterator<Item = UserRow> + '_ {
        self.records.iter().map(Record::row)
    }

    pub fn iter(&self) -> impl Iterator<Item = Obj> + '_ {
        self.records.iter().map(Record::get)
    }

    fn reindex(&mut self) {
        self.index.clear();
        self.index.reserve(self.records.len());
        self.twins = false;
        for index in 0..self.records.len() {
            self.place(self.key_at(index), index);
        }
    }

    pub fn retain(&mut self, mut keep: impl FnMut(&Obj) -> bool) {
        self.records.retain(|record| keep(&record.get()));
        self.reindex();
        self.records.shrink_to_fit();
        self.index.shrink_to_fit();
        self.moved();
    }

    pub fn edit_matching(&mut self, mut predicate: impl FnMut(&Obj) -> bool, mut edit: impl FnMut(&mut Obj)) {
        for record in &mut self.records {
            let mut value = record.get();
            if predicate(&value) {
                edit(&mut value);
                *record = Record::new(&value);
            }
        }
        self.reindex();
        self.moved();
    }
}

impl Serialize for Users {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(self.records.iter().map(|record| &record.0))
    }
}

impl<'de> Deserialize<'de> for Users {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Visitor;
        impl<'de> serde::de::Visitor<'de> for Visitor {
            type Value = Users;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("user records")
            }
            fn visit_seq<A: serde::de::SeqAccess<'de>>(self, mut seq: A) -> Result<Users, A::Error> {
                let mut users = Users::default();
                while let Some(raw) = seq.next_element::<Box<RawValue>>()? {
                    users.read(raw).map_err(serde::de::Error::custom)?;
                }
                users.records.shrink_to_fit();
                users.saved();
                Ok(users)
            }
        }
        deserializer.deserialize_seq(Visitor)
    }
}

#[cfg(test)]
impl From<Vec<Obj>> for Users {
    fn from(values: Vec<Obj>) -> Self {
        let mut users = Self::default();
        for value in values {
            users.push(value);
        }
        users
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn records_keep_unknown_fields_and_leave_defaults_out() {
        let value = json!({"type":"kick","id":"ü7","channel":"ana","role":1,
            "present":false,"messages":8,"lastActive":"2026-11-01T01:02:03.5-03:00",
            "custom":{"nested":[1,"hello",true]},"display":"Ana"});
        let mut expected = value.as_object().unwrap().clone();
        super::super::shrink(&mut expected);
        let record = Record::new(value.as_object().unwrap());
        assert_eq!(serde_json::to_value(&record.0).unwrap(), json!(expected));
        assert_eq!(record.get()["custom"], value["custom"]);
    }

    #[test]
    fn a_file_written_any_way_reads_the_same() {
        let people = json!([
            {"type":"kick","id":"1","channel":"ana","display":"Ana \"A\" \\","messages":2},
            {"type":"twitch","id":"2","display":"Bo: \n"},
            {"type":"twitch","id":"3","display":"Cy","custom":{"a":[1.5,null,true]}},
        ]);
        let compact: Users = serde_json::from_slice(&serde_json::to_vec(&people).unwrap()).unwrap();
        let pretty: Users = serde_json::from_slice(&serde_json::to_vec_pretty(&people).unwrap()).unwrap();
        for users in [&compact, &pretty] {
            assert_eq!(serde_json::to_value(users).unwrap(), people);
            assert_eq!(users.find("kick", "1", "ana"), Some(0));
            assert!(!users.changed());
        }
        assert!(!pretty.records[2].0.get().contains('\n'), "packed in memory");
        for broken in [r#"[5]"#, r#"[{"id":"\ud800"}]"#, r#"[{"id":}]"#] {
            assert!(serde_json::from_slice::<Users>(broken.as_bytes()).is_err(), "{broken}");
        }
    }

    #[test]
    fn a_person_who_gets_a_channel_is_found_there_only() {
        let people: Vec<_> = (0..50).map(|i| json!({"type":"kick","id":i.to_string()})).collect();
        let mut users: Users = serde_json::from_value(json!(people)).unwrap();
        for i in [7, 3] {
            let mut user = users.get(i);
            user.insert("channel".into(), json!("ana"));
            users.put(i, user);
            assert_eq!(users.find("kick", &i.to_string(), "ana"), Some(i));
            assert_eq!(users.find("kick", &i.to_string(), "bia"), None);
        }
        assert_eq!((users.index.len(), users.twins), (50, false));
        assert_eq!(users.find("kick", "4", "bia"), Some(4));
    }

    #[test]
    fn list_rows_read_columns_without_changing_stored_values() {
        for value in [
            serde_json::json!({"type":"twitch","id":"1","display":"Ana","custom":{"keep":true}}),
            serde_json::json!({"type":"kick","id":"2","display":null,"role":"future"}),
        ] {
            let record = Record::new(value.as_object().unwrap());
            let before = serde_json::to_value(&record.0).unwrap();
            let row = record.row();
            assert_eq!(row.id, value["id"].as_str().unwrap());
            assert_eq!(row.role, 1);
            assert_eq!(row.display, value["display"].as_str().unwrap_or(""));
            assert_eq!(serde_json::to_value(&record.0).unwrap(), before);
        }
    }

    #[test]
    fn legacy_and_exact_matches_keep_original_first_record_order() {
        let users: Users = serde_json::from_value(json!([
            {"type":"kick","id":"1","channel":"ana"},
            {"type":"kick","id":"1"},
            {"type":"kick","id":"2"},
            {"type":"kick","id":"2","channel":"ana"}
        ]))
        .unwrap();
        assert_eq!(users.find("kick", "1", "ana"), Some(0));
        assert_eq!(users.find("kick", "2", "ana"), Some(2));
        assert_eq!(users.find("kick", "1", "bia"), Some(1));
    }

    #[test]
    fn identity_legacy_unknown_fields_and_updates_round_trip() {
        let value =
            json!({"type":"twitch","id":"7","channel":"","display":"Ana","extra":{"nested":[1,2,3]},"messages":8});
        let mut users: Users = serde_json::from_value(json!([value])).unwrap();
        assert_eq!(users.find("twitch", "7", "ana"), Some(0));
        let mut user = users.get(0);
        super::super::expand(&mut user);
        assert_eq!(user["role"], 1);
        user.insert("messages".into(), json!(9));
        user.insert("channel".into(), json!("ana"));
        users.put(0, user);
        assert_eq!(users.find("twitch", "7", "ana"), Some(0));
        assert_eq!(users.find("twitch", "7", "other"), None);
        let round: Users = serde_json::from_slice(&serde_json::to_vec(&users).unwrap()).unwrap();
        assert_eq!(round.get(0)["extra"], value["extra"]);
        assert_eq!(round.get(0)["messages"], 9);
    }

    #[test]
    fn retain_and_edit_matching_keep_index_consistent() {
        let mut users: Users = serde_json::from_value(json!([
            {"type":"twitch","id":"1","channel":"ch1","display":"Ana","messages":1},
            {"type":"twitch","id":"2","channel":"ch1","display":"Bo","messages":2},
            {"type":"kick","id":"1","channel":"ch2","display":"Cy","messages":3}
        ]))
        .unwrap();
        users.edit_matching(
            |u| s(u, "type") == "twitch",
            |u| {
                u.insert("channel".into(), json!("archived"));
            },
        );
        assert_eq!(users.find("twitch", "1", "ch1"), None);
        assert_eq!(users.find("twitch", "1", "archived"), Some(0));
        assert_eq!(users.find("twitch", "2", "archived"), Some(1));
        assert_eq!(users.find("kick", "1", "ch2"), Some(2));
        users.retain(|u| s(u, "id") != "1" || s(u, "type") == "kick");
        assert_eq!(users.find("twitch", "1", "archived"), None);
        assert_eq!(users.find("twitch", "2", "archived"), Some(0));
        assert_eq!(users.find("kick", "1", "ch2"), Some(1));
    }
}

/// Insertion order on the wire, with a small sorted index for duplicate checks.
/// The index shares the stored strings rather than allocating another name per person.
#[derive(Default, Clone)]
pub(super) struct Names {
    values: Vec<String>,
    sorted: Vec<usize>,
}

impl Names {
    /// Whether it is new.
    pub fn add(&mut self, name: &str) -> bool {
        if name.is_empty() {
            return false;
        }
        let at = match self.sorted.binary_search_by(|&i| self.values[i].as_str().cmp(name)) {
            Ok(_) => return false,
            Err(at) => at,
        };
        self.sorted.insert(at, self.values.len());
        self.values.push(name.into());
        true
    }

    pub fn as_slice(&self) -> &[String] {
        &self.values
    }
}

impl Serialize for Names {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.values.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Names {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let values = Vec::<String>::deserialize(deserializer)?;
        let mut sorted: Vec<usize> = (0..values.len()).collect();
        sorted.sort_unstable_by(|&a, &b| values[a].cmp(&values[b]));
        Ok(Self { values, sorted })
    }
}

#[cfg(test)]
mod name_tests {
    use super::*;
    #[test]
    fn credits_keep_insertion_order_and_case_sensitive_names_across_restart() {
        let mut names = Names::default();
        for name in ["Zed", "Ana", "Zed", "ana", ""] {
            names.add(name);
        }
        assert_eq!(names.as_slice(), ["Zed", "Ana", "ana"]);
        let mut loaded: Names = serde_json::from_slice(&serde_json::to_vec(&names).unwrap()).unwrap();
        loaded.add("Ana");
        loaded.add("Bo");
        assert_eq!(loaded.as_slice(), ["Zed", "Ana", "ana", "Bo"]);
    }
}

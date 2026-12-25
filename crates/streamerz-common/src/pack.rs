//! Files built into the program, compressed in groups: reading one unpacks its group alone, and nothing stays in
//! memory. `build.rs` packs with this same file, so both sides always agree.
//!
//! A pack is a line per group (its size and name), an empty line, and the groups. Unpacked, a group is each of its
//! files: the lengths of its name and contents, then both.

use std::io::Read;

pub struct Pack(pub &'static [u8]);

impl Pack {
    /// Each group: its name and its compressed bytes.
    fn groups(&self) -> impl Iterator<Item = (&'static str, &'static [u8])> {
        let end = self.0.windows(2).position(|w| w == b"\n\n").unwrap_or(0);
        let (index, mut rest) = self.0.split_at(end);
        rest = rest.get(2..).unwrap_or_default();
        std::str::from_utf8(index)
            .unwrap_or_default()
            .lines()
            .filter_map(move |line| {
                let (size, name) = line.split_once(' ')?;
                let (group, after) = rest.split_at_checked(size.parse().ok()?)?;
                rest = after;
                Some((name, group))
            })
    }

    /// The contents of the file called `name`, in a pack whose files are in order and whose groups are called after
    /// their first one.
    pub fn get(&self, name: &str) -> Option<Vec<u8>> {
        let (_, group) = self.groups().take_while(|(first, _)| *first <= name).last()?;
        files(&unpacked(group))
            .find(|(n, _)| *n == name)
            .map(|(_, bytes)| bytes.to_vec())
    }

    /// The files of a group.
    pub fn group(&self, name: &str) -> Vec<(String, Vec<u8>)> {
        let Some((_, group)) = self.groups().find(|(n, _)| *n == name) else {
            return Vec::new();
        };
        files(&unpacked(group))
            .map(|(name, bytes)| (name.to_owned(), bytes.to_vec()))
            .collect()
    }

    /// The name of every file, in order.
    pub fn names(&self) -> Vec<String> {
        self.groups()
            .flat_map(|(_, group)| {
                files(&unpacked(group))
                    .map(|(name, _)| name.to_owned())
                    .collect::<Vec<_>>()
            })
            .collect()
    }
}

fn unpacked(group: &[u8]) -> Vec<u8> {
    let mut raw = Vec::new();
    // Packed by the build and read back whole by the tests: only a damaged program would fail here.
    let _ = flate2::read::DeflateDecoder::new(group).read_to_end(&mut raw);
    raw
}

/// The files of an unpacked group.
fn files(mut raw: &[u8]) -> impl Iterator<Item = (&str, &[u8])> {
    std::iter::from_fn(move || {
        let (head, rest) = raw.split_at_checked(8)?;
        let size = |at: usize| u32::from_le_bytes([head[at], head[at + 1], head[at + 2], head[at + 3]]) as usize;
        let (name, rest) = rest.split_at_checked(size(0))?;
        let (bytes, rest) = rest.split_at_checked(size(4))?;
        raw = rest;
        Some((std::str::from_utf8(name).ok()?, bytes))
    })
}

/// A group to pack: its name, and its files' names and contents.
pub type Group = (String, Vec<(String, Vec<u8>)>);

pub fn pack(groups: &[Group]) -> Vec<u8> {
    use std::io::Write;
    let mut index = String::new();
    let mut data = Vec::new();
    for (group, files) in groups {
        let mut z = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::best());
        for (name, bytes) in files {
            for part in [
                &(name.len() as u32).to_le_bytes(),
                &(bytes.len() as u32).to_le_bytes(),
                name.as_bytes(),
                bytes,
            ] {
                z.write_all(part).expect("memory takes every write");
            }
        }
        let z = z.finish().expect("memory takes every write");
        index.push_str(&format!("{} {group}\n", z.len()));
        data.extend(z);
    }
    index.push('\n');
    [index.into_bytes(), data].concat()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_file_comes_back_by_name_and_by_group() {
        let file = |name: &str, bytes: &[u8]| (name.to_owned(), bytes.to_vec());
        let groups = [
            ("a".to_owned(), vec![file("a", b"first"), file("a/b", b"")]),
            (
                "c".to_owned(),
                vec![file("c", &[0, 10, 10, 255]), file("d e", b"\n\nlast")],
            ),
        ];
        let pack = Pack(pack(&groups).leak());
        for (name, bytes) in groups.iter().flat_map(|(_, files)| files) {
            assert_eq!(pack.get(name).as_ref(), Some(bytes), "{name}");
        }
        for name in ["", "A", "a/a", "b", "cc", "d", "z"] {
            assert_eq!(pack.get(name), None, "{name}");
        }
        assert_eq!(pack.names(), ["a", "a/b", "c", "d e"]);
        assert_eq!(pack.group("c"), groups[1].1);
        assert!(pack.group("d e").is_empty());
        assert_eq!(Pack(b"").get("a"), None);
    }
}

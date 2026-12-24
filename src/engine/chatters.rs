//! Session-only Kick identities. Buckets keep the resident working set bounded.
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;

/// Bounded in-memory cache of session chatter ids already written to disk buckets.
const RECENT_CAP: usize = 512;

pub(super) struct Chatters {
    root: PathBuf,
    recent: HashSet<String>,
}

impl Chatters {
    pub fn new() -> std::io::Result<Self> {
        let root = crate::config_path().with_file_name("first-words").join(format!(
            "streamerz-chatters-{}-{}",
            std::process::id(),
            crate::engine::uuid()
        ));
        let mut builder = std::fs::DirBuilder::new();
        builder.recursive(true);
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
        builder.create(&root)?;
        Ok(Self {
            root,
            recent: HashSet::new(),
        })
    }

    pub fn insert(&mut self, id: &str, name: &str) -> std::io::Result<()> {
        if self.recent.contains(id) {
            return Ok(());
        }
        let hash = Sha256::digest(id.as_bytes());
        let path = self.root.join(format!("{:02x}{:x}", hash[0], hash[1] >> 4));
        let mut file = std::fs::OpenOptions::new()
            .read(true)
            .append(true)
            .create(true)
            .open(path)?;
        let mut reader = BufReader::new(&file);
        let mut buf = String::new();
        let mut found = false;
        loop {
            buf.clear();
            if reader.read_line(&mut buf)? == 0 {
                break;
            }
            let trimmed = buf.trim();
            if trimmed.is_empty() {
                continue;
            }
            let (saved, _): (String, String) = serde_json::from_str(trimmed).map_err(std::io::Error::other)?;
            if saved == id {
                found = true;
                break;
            }
        }
        if !found {
            let mut line = serde_json::to_string(&(id, name)).map_err(std::io::Error::other)?;
            line.push('\n');
            file.write_all(line.as_bytes())?;
        }
        if self.recent.len() >= RECENT_CAP {
            self.recent.clear();
        }
        self.recent.insert(id.to_owned());
        Ok(())
    }

    pub fn sample(&self, count: usize) -> std::io::Result<Vec<(String, String)>> {
        if count == 0 {
            return Ok(Vec::new());
        }
        let mut picked = Vec::new();
        let mut seen = 0u64;
        for entry in std::fs::read_dir(&self.root)? {
            let path = entry?.path();
            if !path.is_file() {
                continue;
            }
            let file = std::fs::File::open(path)?;
            for line in BufReader::new(file).lines() {
                let line = line?;
                if line.trim().is_empty() {
                    continue;
                }
                let (id, name): (String, String) = serde_json::from_str(&line).map_err(std::io::Error::other)?;
                seen += 1;
                let candidate = (name, id);
                if picked.len() < count {
                    picked.push(candidate);
                } else {
                    let at = crate::math::secure_u64() % seen;
                    if at < picked.len() as u64 {
                        picked[at as usize] = candidate;
                    }
                }
            }
        }
        for i in 0..picked.len() {
            let next = i + (crate::math::secure_u64() as usize % (picked.len() - i));
            picked.swap(i, next);
        }
        Ok(picked)
    }
}

impl Drop for Chatters {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn session_index_deduplicates_and_preserves_ids_without_chat_history() {
        let root = std::env::temp_dir().join(format!("streamerz-chatters-test-{}", crate::engine::uuid()));
        std::fs::create_dir(&root).unwrap();
        let mut index = Chatters {
            root: root.clone(),
            recent: HashSet::new(),
        };
        for i in 0..2000 {
            index.insert(&format!("id{i}"), &format!("name{i}")).unwrap();
        }
        index.insert("id1", "name1").unwrap();
        let all = index.sample(2001).unwrap();
        assert_eq!(all.len(), 2000);
        assert!(all.contains(&("name1".into(), "id1".into())));
        assert_eq!(index.sample(3).unwrap().len(), 3);
        drop(index);
        assert!(!root.exists());
    }

    #[test]
    fn sample_zero_and_blank_lines_and_subdirs_are_handled() {
        let root = std::env::temp_dir().join(format!("streamerz-chatters-edge-{}", crate::engine::uuid()));
        std::fs::create_dir(&root).unwrap();
        let mut index = Chatters {
            root: root.clone(),
            recent: HashSet::new(),
        };
        assert!(index.sample(0).unwrap().is_empty());
        assert!(index.sample(5).unwrap().is_empty());
        index.insert("42", "Ana").unwrap();
        std::fs::create_dir(root.join("nested")).unwrap();
        let hash = Sha256::digest(b"42");
        let bucket = root.join(format!("{:02x}{:x}", hash[0], hash[1] >> 4));
        let mut f = std::fs::OpenOptions::new().append(true).open(&bucket).unwrap();
        f.write_all(b"\n   \n").unwrap();
        drop(f);
        index.insert("42", "Ana").unwrap();
        assert_eq!(index.sample(0).unwrap(), Vec::<(String, String)>::new());
        assert_eq!(index.sample(5).unwrap(), vec![("Ana".into(), "42".into())]);
        drop(index);
        assert!(!root.exists());
    }
}

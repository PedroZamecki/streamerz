//! A JSON object kept as its text: one piece of memory instead of two for each field, for what is kept many
//! times over and seldom read.

use crate::model::Obj;
use serde::Serializer;
use serde_json::Value;

#[derive(Clone, Default)]
pub struct Packed(Box<str>);

impl Packed {
    pub fn new<'a>(fields: impl IntoIterator<Item = (&'a String, &'a Value)>) -> Self {
        let mut text = Vec::with_capacity(512);
        let _ = serde_json::Serializer::new(&mut text).collect_map(fields);
        Packed(String::from_utf8(text).unwrap_or_default().into())
    }

    /// Whether these fields are the ones kept, in the same order: told without writing them down.
    pub fn is<'a>(&self, fields: impl IntoIterator<Item = (&'a String, &'a Value)>) -> bool {
        struct Left<'a>(&'a [u8]);
        impl std::io::Write for Left<'_> {
            fn write(&mut self, part: &[u8]) -> std::io::Result<usize> {
                self.0 = self.0.strip_prefix(part).ok_or(std::io::ErrorKind::InvalidData)?;
                Ok(part.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let mut left = Left(self.0.as_bytes());
        let told = serde_json::Serializer::new(&mut left).collect_map(fields).is_ok();
        told && left.0.is_empty()
    }

    pub fn read(&self) -> Obj {
        serde_json::from_str(&self.0).unwrap_or_default()
    }

    /// One field. One that isn't there costs no more than a look at the text.
    pub fn get(&self, name: &str) -> Option<Value> {
        self.0.contains(name).then(|| self.read().swap_remove(name)).flatten()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn what_was_packed_comes_back_the_same() {
        let was = json!({"z": "a \"b\"\n\u{1}😀", "int": 1, "whole": 1.0, "big": u64::MAX, "low": i64::MIN, "f": 0.1,
            "no": null, "list": [true, {"x": []}], "a": {}});
        let was = was.as_object().unwrap();
        let kept = Packed::new(was);
        assert_eq!(&kept.read(), was);
        assert!(kept.read().keys().eq(was.keys()), "in the same order");
        assert!(kept.is(was));
        assert!(!kept.is(was.iter().skip(1)) && !kept.is(was.iter().take(3)));
        let mut other = was.clone();
        other.insert("int".into(), 2.into());
        assert!(!kept.is(&other));
        assert_eq!(kept.get("whole"), Some(json!(1.0)));
        assert_eq!(kept.get("x"), None, "a field of a field isn't one of its own");
        assert_eq!(kept.get("nope"), None);
        assert!(Packed::default().read().is_empty());
    }
}

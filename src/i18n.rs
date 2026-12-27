//! Translations: every text the user reads goes through `tr("some.key")`. The words live in
//! `assets/locales/<code>.json` (flat, key to text), built into the binary; a key a language lacks falls
//! back to `en_US`, and a key nobody has shows as itself. To add a language, make its file with
//! `dev/locale.py new <code> "<name>"`: it's found at build time (build.rs), with nothing to register.

use std::sync::atomic::{AtomicUsize, Ordering};

/// The language the keys are written in, and the fallback of all others (the first of `LOCALES`).
#[cfg_attr(not(test), allow(dead_code))]
pub const DEFAULT: &str = "en_US";

// `KEYS`, and `LOCALES`: every `assets/locales/<code>.json` as a `Catalog`, en_US first (made by build.rs).
include!(concat!(env!("OUT_DIR"), "/locales.rs"));

/// Texts laid out at build time: `text` holds them one after the other, `starts` where each begins (and, last, where
/// they end). Nothing is parsed or copied at run time: they stay in the program file, read from it only when shown.
struct Texts {
    text: &'static str,
    starts: &'static [u32],
}

/// On a start: the language lacks this text.
const MISSING: u32 = 1 << 31;

impl Texts {
    fn get(&self, i: usize) -> Option<&'static str> {
        let text: &'static str = self.text;
        let (start, end) = (self.starts[i], self.starts[i + 1] & !MISSING);
        (start & MISSING == 0).then(|| &text[start as usize..end as usize])
    }
}

/// Where a key is in `KEYS`: its text is at the same place in every language.
fn place(key: &str) -> Option<usize> {
    let (mut low, mut high) = (0, KEYS.starts.len() - 1);
    while low < high {
        let mid = (low + high) / 2;
        match KEYS.get(mid)?.cmp(key) {
            std::cmp::Ordering::Less => low = mid + 1,
            std::cmp::Ordering::Greater => high = mid,
            std::cmp::Ordering::Equal => return Some(mid),
        }
    }
    None
}

/// A language's texts, in the order of `KEYS`.
struct Catalog {
    code: &'static str,
    texts: Texts,
}

impl Catalog {
    fn get(&self, key: &str) -> Option<&'static str> {
        self.texts.get(place(key)?)
    }

    #[cfg(test)]
    fn iter(&self) -> impl Iterator<Item = (&'static str, &'static str)> + '_ {
        (0..KEYS.starts.len() - 1).filter_map(|i| Some((KEYS.get(i)?, self.texts.get(i)?)))
    }
}

/// A language's name in itself, the `locale.name` of its file.
fn name(i: usize) -> &'static str {
    catalog(i).get("locale.name").unwrap_or(LOCALES[i].code)
}

/// The language in use (an index of `LOCALES`).
#[cfg(not(test))]
static ACTIVE: AtomicUsize = AtomicUsize::new(0);
// Tests run side by side: one that changes the language must not change the words another compares.
#[cfg(test)]
thread_local!(static ACTIVE: AtomicUsize = const { AtomicUsize::new(0) });

fn in_use() -> usize {
    #[cfg(test)]
    return ACTIVE.with(|active| active.load(Ordering::Relaxed));
    #[cfg(not(test))]
    ACTIVE.load(Ordering::Relaxed)
}

fn catalog(i: usize) -> &'static Catalog {
    &LOCALES[i]
}

/// Picks the language by its code; one this build doesn't have means `en_US`.
/// An empty `code` means the system's language (`detect`).
pub fn set(code: &str) {
    let i = if code.is_empty() {
        pick(&system_languages())
    } else {
        LOCALES.iter().position(|l| l.code == code).unwrap_or(0)
    };
    #[cfg(test)]
    ACTIVE.with(|active| active.store(i, Ordering::Relaxed));
    #[cfg(not(test))]
    ACTIVE.store(i, Ordering::Relaxed);
}

/// The language the system asks for, as the one of this build (en_US when it has none).
pub fn detect() -> &'static str {
    LOCALES[pick(&system_languages())].code
}

/// The system's languages, best first, as "pt_BR" or "pt".
fn system_languages() -> Vec<String> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Globalization::GetUserDefaultLocaleName;
        let mut buf = [0u16; 85];
        // SAFETY: the buffer is 85 wide, the length LOCALE_NAME_MAX_LENGTH.
        let n = unsafe { GetUserDefaultLocaleName(buf.as_mut_ptr(), 85) };
        if n > 1 {
            return vec![String::from_utf16_lossy(&buf[..n as usize - 1]).replace('-', "_")];
        }
        Vec::new()
    }
    #[cfg(not(windows))]
    {
        // The order glibc looks in: LANGUAGE (a list), then LC_ALL, LC_MESSAGES, LANG.
        let mut out = Vec::new();
        for var in ["LANGUAGE", "LC_ALL", "LC_MESSAGES", "LANG"] {
            for l in std::env::var(var).unwrap_or_default().split(':') {
                // "pt_BR.UTF-8@euro" is pt_BR; "C" and "POSIX" say nothing.
                let l = l.split(['.', '@']).next().unwrap_or("");
                if !l.is_empty() && l != "C" && l != "POSIX" {
                    out.push(l.to_string());
                }
            }
        }
        out
    }
}

/// The index of the locale that best answers `wanted` ("pt_BR", "pt", "es_AR"...): the exact one, else one
/// of the same language, for each in turn; English when none.
fn pick(wanted: &[String]) -> usize {
    for w in wanted {
        if let Some(i) = LOCALES.iter().position(|l| l.code == w) {
            return i;
        }
        let lang = w.split('_').next().unwrap_or("");
        if let Some(i) = LOCALES.iter().position(|l| l.code.split('_').next() == Some(lang)) {
            return i;
        }
    }
    0
}

/// The languages to choose from: code and name.
pub fn all() -> impl Iterator<Item = (&'static str, &'static str)> {
    (0..LOCALES.len()).map(|i| (LOCALES[i].code, name(i)))
}

/// The code of the language in use (`en_US`, `pt_BR`).
pub fn active() -> &'static str {
    LOCALES[in_use()].code
}

/// The text of `key` in the language in use.
pub fn tr(key: &'static str) -> &'static str {
    lookup(key).unwrap_or(key)
}

/// The text of `key` in the language in use, English when that language lacks it, none when nobody has it.
/// The window reads its texts with it too.
pub fn lookup(key: &str) -> Option<&'static str> {
    let at = place(key)?;
    let texts = |i: usize| catalog(i).texts.get(at);
    texts(in_use()).or_else(|| texts(0))
}

/// All translations of a key, for reading a cached label written under a different locale.
pub fn translations(key: &str) -> impl Iterator<Item = &'static str> + '_ {
    let at = place(key);
    LOCALES.iter().filter_map(move |locale| locale.texts.get(at?))
}

/// The text of `key` with each `{name}` in it replaced by its value in `args`.
pub fn trf(key: &'static str, args: &[(&str, &str)]) -> String {
    fill(tr(key), args)
}

/// `text` with each `{name}` replaced by its value in `args`, in one pass: a value that holds a
/// `{name}` itself (a chatter's message, a title) is kept as it is. Unknown names stay.
fn fill(text: &str, args: &[(&str, &str)]) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        match after
            .find('}')
            .and_then(|close| Some((close, args.iter().find(|(n, _)| *n == &after[..close])?.1)))
        {
            Some((close, value)) => {
                out.push_str(value);
                rest = &after[close + 1..];
            }
            None => {
                out.push('{');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeSet, HashMap};
    use std::path::Path;

    fn sources(dir: &Path, out: &mut Vec<String>) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                sources(&p, out);
            } else if p.extension().is_some_and(|x| x == "rs") && !p.ends_with("i18n.rs") {
                out.push(std::fs::read_to_string(p).unwrap());
            }
        }
    }

    #[test]
    fn every_language_is_valid_and_has_every_key_of_the_english_one() {
        assert_eq!(LOCALES[0].code, DEFAULT);
        let keys = |i| catalog(i).iter().map(|(k, _)| k).collect::<BTreeSet<_>>();
        for (i, l) in LOCALES.iter().enumerate() {
            let file = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("assets/locales/{}.json", l.code));
            let parsed = serde_json::from_str::<HashMap<String, String>>(&std::fs::read_to_string(file).unwrap());
            let parsed = parsed.unwrap_or_else(|e| panic!("{}.json is not a flat key to text object: {e}", l.code));
            // The build's own reading of the file is the same as a JSON reader's.
            assert_eq!(l.iter().count(), parsed.len(), "{}.json", l.code);
            for (k, v) in &parsed {
                assert_eq!(l.get(k), Some(v.as_str()), "{}.json: {k}", l.code);
            }
            assert_eq!(keys(i), keys(0), "{}.json and en_US.json differ in keys", l.code);
            assert!(
                !name(i).is_empty() && name(i) != l.code,
                "{}.json has no locale.name",
                l.code
            );
            // The same {placeholders} as the English text, or a text fills in wrong.
            fn holes(t: &str) -> Vec<&str> {
                let mut h: Vec<&str> = t.split('{').skip(1).filter_map(|r| r.split('}').next()).collect();
                h.sort_unstable();
                h
            }
            for (k, v) in catalog(i).iter() {
                assert_eq!(
                    holes(v),
                    holes(catalog(0).get(k).unwrap()),
                    "{}.json: {k} has other {{placeholders}}",
                    l.code
                );
            }
        }
    }

    #[test]
    fn keys_used_in_the_code_exist_and_keys_in_the_files_are_used() {
        let mut files = Vec::new();
        sources(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut files);
        sources(&Path::new(env!("CARGO_MANIFEST_DIR")).join("frontend/src"), &mut files);
        let code = files.join("\n");
        // Every `tr("key")` call (not `str("`, `attr("`...) names a key the English file has.
        for (at, _) in code.match_indices("tr(\"") {
            if code[..at].ends_with(|c: char| c.is_alphanumeric() || c == '_') {
                continue;
            }
            let key = code[at + 4..].split('"').next().unwrap();
            assert!(catalog(0).get(key).is_some(), "tr(\"{key}\") is not in en_US.json");
        }
        for (key, _) in catalog(0).iter() {
            if key == "locale.name" || code.contains(&format!("\"{key}\"")) {
                continue;
            }
            // A key looked up as `format!("pear.type.{code}")` counts as used by its prefix, and one of a
            // family (`format!("ai.recipe.{id}.{part}")`) by the prefix of the family.
            let formatted = key.match_indices('.').any(|(at, _)| {
                let whole = !key[at + 1..].contains('.');
                let start = format!("\"{}.{{", &key[..at]);
                code.split(&start)
                    .skip(1)
                    .any(|rest| whole || rest.split_once('}').is_some_and(|(_, after)| after.starts_with('.')))
            });
            assert!(formatted, "\"{key}\" is in en_US.json but unused");
        }
    }

    #[test]
    fn a_text_a_language_lacks_is_told_from_an_empty_one() {
        let texts = Texts {
            text: "onethree",
            starts: &[0, 3 | MISSING, 3, 3, 8],
        };
        let all: Vec<_> = (0..4).map(|i| texts.get(i)).collect();
        assert_eq!(all, [Some("one"), None, Some(""), Some("three")]);
    }

    #[test]
    fn the_system_language_picks_a_locale_or_english() {
        let w = |l: &[&str]| pick(&l.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        let code = |i: usize| LOCALES[i].code;
        assert_eq!(code(w(&["pt_BR"])), "pt_BR");
        // Another country of a language we have: that language.
        assert_eq!(code(w(&["pt_PT"])), "pt_BR");
        assert_eq!(code(w(&["pt"])), "pt_BR");
        // The first the system asks for that we have.
        assert_eq!(code(w(&["xx_XX", "pt_BR", "en_US"])), "pt_BR");
        // Nothing we have, or nothing asked: English.
        assert_eq!(code(w(&["xx_XX"])), DEFAULT);
        assert_eq!(code(w(&[])), DEFAULT);
    }

    #[test]
    fn placeholders_are_filled() {
        // Any key works for the mechanics: a missing one shows as itself.
        assert_eq!(trf("{n} of {total}", &[("n", "2"), ("total", "5")]), "2 of 5");
    }

    #[test]
    fn a_value_with_braces_is_not_filled_again() {
        // A chatter named "{total}" stays "{total}".
        assert_eq!(
            fill("{n} of {total}", &[("n", "{total}"), ("total", "5")]),
            "{total} of 5"
        );
        assert_eq!(fill("{a}{a}", &[("a", "x")]), "xx");
        assert_eq!(fill("{unknown} {a}", &[("a", "x")]), "{unknown} x");
        assert_eq!(fill("open { and {a", &[("a", "x")]), "open { and {a");
        assert_eq!(fill("{{a}}", &[("a", "x")]), "{x}");
        assert_eq!(fill("ünï {a} 😀", &[("a", "çã")]), "ünï çã 😀");
        assert_eq!(fill("", &[("a", "x")]), "");
        assert_eq!(fill("{}", &[("", "empty")]), "empty");
    }

    #[test]
    fn unknown_things_fall_back() {
        set("pt_BR");
        assert_eq!(active(), "pt_BR");
        assert_eq!(tr("tray.quit"), "Encerrar");
        // Only in this test: the others keep theirs.
        assert_eq!(std::thread::spawn(active).join().unwrap(), DEFAULT);

        set("xx_XX");
        assert_eq!(in_use(), 0);
        assert_eq!(tr("tray.quit"), "Quit");
        assert_eq!(tr("no.such.key"), "no.such.key");
        assert_eq!(all().next(), Some((DEFAULT, "English (United States)")));
        set(DEFAULT);
    }
}

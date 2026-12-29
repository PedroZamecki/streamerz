//! Streamerz's own reference: a page for every trigger and sub-action (`docs/reference`), and the guides
//! (`docs/*.md`), built into the binary so the MCP server answers from them with nothing on disk. Each
//! entry is a `## Title` section with a `- Kind:` and a `- Code:` line under it.

// `DOCS`, the (path, text) of every page in docs/reference, where each entry is in them (`REFERENCE`), and the names
// of the guides (`GUIDES`), from build.rs.
include!(concat!(env!("OUT_DIR"), "/docs.rs"));

/// The guides, packed: they are read whole and rarely, where the reference is behind every form.
static GUIDES_PACK: streamerz_common::pack::Pack =
    streamerz_common::pack::Pack(include_bytes!(concat!(env!("OUT_DIR"), "/guides.pack")));

static PORTUGUESE: streamerz_common::pack::Pack =
    streamerz_common::pack::Pack(include_bytes!(concat!(env!("OUT_DIR"), "/pt-BR.pack")));

fn translation(path: &str) -> Option<String> {
    if crate::i18n::active() != "pt_BR" {
        return None;
    }
    String::from_utf8(PORTUGUESE.get(path)?).ok()
}

/// One trigger's or sub-action's page.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub kind: &'static str,
    pub code: u32,
    pub title: String,
    pub file: &'static str,
    pub text: String,
}

/// `- Key: value` under a section's title.
#[cfg(test)]
fn field<'a>(section: &'a str, key: &str) -> Option<&'a str> {
    section
        .lines()
        .take_while(|l| !l.starts_with("### "))
        .find_map(|l| l.strip_prefix("- ")?.strip_prefix(key)?.strip_prefix(':'))
        .map(str::trim)
}

/// The entries of one file (build.rs indexes them the same way, into `REFERENCE`).
#[cfg(test)]
fn entries_in(file: &'static str, text: &str) -> Vec<Entry> {
    text.split("\n## ")
        .skip(1)
        .filter_map(|s| {
            let kind = match field(s, "Kind")? {
                "sub-action" => "subaction",
                "trigger" => "trigger",
                _ => return None,
            };
            let code = field(s, "Code")?.trim_matches('`').parse().ok()?;
            let title = s.lines().next()?.trim().to_string();
            let body = s.split("\n# ").next().unwrap_or(s).trim_end();
            Some(Entry {
                kind,
                code,
                title,
                file,
                text: format!("## {body}\n"),
            })
        })
        .collect()
}

/// Every entry of the reference, parsed from the files (to check `REFERENCE` against).
#[cfg(test)]
pub fn entries() -> Vec<Entry> {
    DOCS.iter().flat_map(|(p, t)| entries_in(p, t)).collect()
}

/// Where the page of a `kind` and `code` is in [`REFERENCE`].
fn index(kind: &str, code: u32) -> Option<usize> {
    REFERENCE.binary_search_by(|e| (e.0, e.1).cmp(&(kind, code))).ok()
}

/// The text of the page at `at` in [`REFERENCE`].
fn english_at(at: usize) -> &'static str {
    let (_, _, file, start, end) = REFERENCE[at];
    &DOCS[file].1[start..end]
}

// Match by the stable code, so a missing section falls back independently.
fn section(page: &str, code: u32) -> Option<&str> {
    let marker = format!("\n- Código: {code}\n");
    let start = page[..page.find(&marker)?].rfind("\n## ")? + 1;
    page[start..].split("\n## ").next()
}

fn text_at(at: usize) -> std::borrow::Cow<'static, str> {
    let (_, code, file, _, _) = REFERENCE[at];
    if let Some(page) = translation(DOCS[file].0) {
        if let Some(section) = section(&page, code) {
            return section.to_owned().into();
        }
    }
    english_at(at).into()
}

/// The page at `at` in [`REFERENCE`].
fn entry_at(at: usize, text: &str) -> Entry {
    let (kind, code, file, _, _) = REFERENCE[at];
    Entry {
        kind,
        code,
        title: text.lines().next().unwrap().trim_start_matches("## ").into(),
        file: DOCS[file].0,
        text: text.to_owned(),
    }
}

/// The page of a `kind` ("subaction" or "trigger") by its code.
pub fn entry(kind: &str, code: u32) -> Option<Entry> {
    let at = index(kind, code)?;
    Some(entry_at(at, &text_at(at)))
}

/// Read only the page needed for this form.
pub fn text(kind: &str, code: u32) -> Option<std::borrow::Cow<'static, str>> {
    Some(text_at(index(kind, code)?))
}

/// A reference page split for in-app Help: title for the dialog header, leading metadata lines, and
/// the remaining Markdown body without the duplicate heading.
#[derive(Debug, Clone, PartialEq)]
pub struct HelpDoc {
    pub title: String,
    pub meta: Vec<(String, String)>,
    pub body: String,
}

/// A line under a page's title under its English name, which the window knows it by and words itself,
/// whatever language the page is in.
fn english_meta(key: &str, value: &str) -> (String, String) {
    let key = match key {
        "Classe" => "Kind",
        "Código" => "Code",
        "Tipo" => "Type",
        "Categoria" => "Category",
        "Requisitos" => "Needs",
        other => other,
    };
    let value = match (key, value) {
        ("Kind", "gatilho") => "trigger",
        ("Kind", "subação") => "sub-action",
        ("Needs", "nada") => "nothing",
        _ => value,
    };
    (key.to_owned(), value.to_owned())
}

pub fn help(kind: &str, code: u32) -> Option<HelpDoc> {
    let entry = entry(kind, code)?;
    let mut lines = entry.text.lines().peekable();
    // Skip the `## Title` line (shown in the dialog header) and leading blank lines.
    if lines.peek().is_some_and(|line| line.starts_with("## ")) {
        lines.next();
    }
    while lines.peek().is_some_and(|line| line.trim().is_empty()) {
        lines.next();
    }
    let mut meta: Vec<(String, String)> = Vec::new();
    while let Some(&line) = lines.peek() {
        if let Some(rest) = line.strip_prefix("- ") {
            if let Some((key, value)) = rest.split_once(':') {
                meta.push(english_meta(key.trim(), value.trim()));
                lines.next();
                continue;
            }
        }
        if !line.trim().is_empty() && (line.starts_with(' ') || line.starts_with('\t')) && !meta.is_empty() {
            if let Some(last) = meta.last_mut() {
                last.1.push(' ');
                last.1.push_str(line.trim());
            }
            lines.next();
            continue;
        }
        break;
    }
    while lines.peek().is_some_and(|line| line.trim().is_empty()) {
        lines.next();
    }
    let mut body = lines.collect::<Vec<_>>().join("\n");
    if let Some(limit) =
        crate::automation::requirements::Kind::parse(kind).and_then(|item| crate::automation::limits::note(item, code))
    {
        body.insert_str(0, &format!("{limit}\n\n"));
    }
    Some(HelpDoc {
        title: entry.title,
        meta,
        body,
    })
}

pub fn summary(kind: &str, code: u32) -> Option<String> {
    let t = text(kind, code)?;
    let paras = if t.contains("\r\n\r\n") {
        t.split("\r\n\r\n")
    } else {
        t.split("\n\n")
    };
    paras
        .skip(1)
        .find(|p| !p.starts_with('-') && !p.starts_with('#') && !p.trim().is_empty())
        .map(str::to_owned)
}

/// What a field holds, from the reference's table of fields (`| Label | `key` | What it holds |`).
pub fn field_tip<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    let needle = format!("| `{key}` |");
    text.lines()
        .find(|line| line.starts_with('|') && line.contains(&needle))
        .and_then(|line| line.trim_end().trim_end_matches('|').rsplit('|').next())
        .map(str::trim)
        .filter(|tip| !tip.is_empty())
}

/// The arguments a trigger gives its action, as its reference lists them (`user`, `giftId`...), in order.
pub fn arguments(kind: &str, code: u32) -> Vec<&'static str> {
    let Some(text) = index(kind, code).map(english_at) else {
        return Vec::new();
    };
    let Some(start) = text.find("### Arguments") else {
        return Vec::new();
    };
    let mut out: Vec<&'static str> = Vec::new();
    for line in text[start..].lines().skip(1) {
        let line = line.trim();
        if line.starts_with('#') {
            break;
        }
        let Some(item) = line.strip_prefix("- ") else { continue };
        // The names come before the explanation (`a`, `b` and `c`: what they hold).
        let names = item.split_once(": ").map_or(item, |(names, _)| names);
        for (at, part) in names.split('`').enumerate() {
            let name = part.trim();
            if at % 2 == 1 && !name.is_empty() && !name.contains(' ') && !out.contains(&name) {
                out.push(name);
            }
        }
    }
    out
}

/// Explicitly unavailable trigger types, kept for lossless imports.
pub fn available(kind: &str, code: u32) -> bool {
    if kind == "subaction" {
        return crate::engine::supported(code);
    }
    if crate::types::name(crate::types::TRIGGERS, code).is_none() {
        return false;
    }
    !matches!(code, 1 | 116..=117 | 123 | 143 | 168 | 170 | 172 | 497..=498 | 602 | 705 | 707
        | 801..=802 | 806 | 4013 | 4021..=4022 | 4031 | 5001 | 6001..=6004 | 9001..=9007
        | 11002..=11004 | 17001 | 17004 | 19001..=19011 | 20001..=20009 | 21001..=21020 | 21301..=21302
        | 21341..=21342 | 21351..=21390 | 21401..=21426 | 21501..=21502 | 23001..=23002
        | 27001..=27012 | 30001..=30004 | 33001..=33012 | 35026..=35027)
}

/// The public guides and the reference index, by name.
pub fn guides() -> &'static [&'static str] {
    GUIDES
}

/// A guide by name, or a file of the reference (with or without `.md`, any case).
pub fn guide(name: &str) -> Option<String> {
    // Lower case first, so "GUIDE.MD" loses its extension too.
    let want = name.trim().to_lowercase();
    let want = want.trim_end_matches(".md");
    let wanted = |path: &str| path.to_lowercase().trim_end_matches(".md") == want;
    if let Some(name) = GUIDES.iter().find(|name| wanted(name)) {
        return translation(name).or_else(|| String::from_utf8(GUIDES_PACK.get(name)?).ok());
    }
    DOCS.iter()
        .find(|(path, _)| wanted(path))
        .map(|(path, text)| translation(path).unwrap_or_else(|| (*text).to_owned()))
}

/// Entries whose title or text has every word of `query`, best first (title matches before text).
pub fn search(query: &str) -> Vec<Entry> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    if words.is_empty() {
        return Vec::new();
    }
    // From the index: only the pages found are copied out. A translated file is unpacked once for the
    // run of its entries.
    let mut page = (usize::MAX, None);
    let mut found: Vec<(usize, Entry)> = (0..REFERENCE.len())
        .filter_map(|at| {
            let (_, code, file, _, _) = REFERENCE[at];
            if page.0 != file {
                page = (file, translation(DOCS[file].0));
            }
            let found = page.1.as_deref().and_then(|page| section(page, code));
            let found = found.unwrap_or_else(|| english_at(at));
            let text = found.to_lowercase();
            if !words.iter().all(|w| text.contains(w)) {
                return None;
            }
            let e = entry_at(at, found);
            let title = e.title.to_lowercase();
            let in_title = words.iter().filter(|w| title.contains(w.as_str())).count();
            Some((words.len() - in_title, e))
        })
        .collect();
    found.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.title.cmp(&b.1.title)));
    found.into_iter().map(|f| f.1).collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_triggers_arguments_are_read_from_its_reference() {
        let args = super::arguments("trigger", 41002);
        for name in ["user", "coins", "giftId", "giftPictureUrl", "uniqueId"] {
            assert!(args.contains(&name), "{name}: {args:?}");
        }
        // Each once, and no words from the explanations.
        assert_eq!(args.iter().filter(|a| **a == "user").count(), 1);
        assert!(args.iter().all(|a| !a.contains(' ')));
        assert!(super::arguments("trigger", 999_999).is_empty());
    }

    use super::*;

    #[test]
    fn every_guide_reads_as_its_file() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        for name in guides() {
            let file = match *name {
                "README.md" | "CHAT.md" | "PLUGINS.md" | "LOCALIZATION.md" => root.join(name),
                _ => root.join("docs").join(name.trim_start_matches("docs/")),
            };
            assert_eq!(guide(name), std::fs::read_to_string(file).ok(), "{name}");
        }
        assert_eq!(guide("overlays"), guide("OVERLAYS.MD"));
        assert!(guide("reference/triggers/inputs-midi-hotkeys-mouse").is_some_and(|text| text.contains("Mouse Click")));
        assert_eq!(guide("no such guide"), None);
    }

    #[test]
    fn sections_are_read_by_kind_and_code() {
        let text = "# Sounds\n\nIntro.\n\n## Play Sound\n\n- Kind: sub-action\n- Code: 1\n\nPlays a file.\n\n### Fields\n\n- Kind: not this\n\n## Broken\n\nNo code.\n";
        let e = entries_in("reference/x.md", text);
        assert_eq!(e.len(), 1);
        assert_eq!(
            (e[0].kind, e[0].code, e[0].title.as_str()),
            ("subaction", 1, "Play Sound")
        );
        assert!(e[0].text.starts_with("## Play Sound") && e[0].text.contains("### Fields"));
    }

    /// Every trigger and sub-action Streamerz knows has its page, and no page is about one it doesn't.
    #[test]
    fn every_trigger_and_sub_action_is_documented() {
        assert!(REFERENCE
            .windows(2)
            .all(|pair| (pair[0].0, pair[0].1) < (pair[1].0, pair[1].1)));
        let all = entries();
        let mut missing = Vec::new();
        for (kind, table) in [
            ("subaction", crate::types::SUB_ACTIONS),
            ("trigger", crate::types::TRIGGERS),
        ] {
            for (code, name) in table {
                if !all.iter().any(|e| e.kind == kind && e.code == *code) {
                    missing.push(format!("{kind} {code} {name}"));
                }
            }
        }
        assert!(
            missing.is_empty(),
            "{} undocumented, e.g. {:?}",
            missing.len(),
            &missing[..missing.len().min(10)]
        );
        let mut seen = std::collections::HashSet::new();
        for e in &all {
            let table = if e.kind == "trigger" {
                crate::types::TRIGGERS
            } else {
                crate::types::SUB_ACTIONS
            };
            assert!(
                crate::types::name(table, e.code).is_some(),
                "orphan reference {} {}",
                e.kind,
                e.code
            );
            let indexed = entry(e.kind, e.code).expect("indexed reference");
            assert_eq!(indexed.text.trim(), e.text.trim());
            for heading in ["Fields", "Arguments"]
                .into_iter()
                .chain((e.kind == "trigger").then_some("When"))
            {
                let marker = format!("### {heading}");
                let section = e
                    .text
                    .split(&marker)
                    .nth(1)
                    .and_then(|s| s.strip_prefix("\r\n").or_else(|| s.strip_prefix('\n')))
                    .unwrap_or_else(|| panic!("{} {} needs {heading} ({})", e.kind, e.code, e.file))
                    .split("\n### ")
                    .next()
                    .unwrap();
                assert!(!section.trim().is_empty(), "{} {} has empty {heading}", e.kind, e.code);
            }
            assert!(
                seen.insert((e.kind, e.code)),
                "{} {} is documented twice ({})",
                e.kind,
                e.code,
                e.file
            );
        }
    }

    #[test]
    fn search_needs_every_word_and_ranks_title_matches_first() {
        assert!(search("").is_empty() && search("   ").is_empty());
        assert!(search("zzqqxx-not-a-word").is_empty());
        let found = search("TikTok GIFT");
        assert!(!found.is_empty());
        for e in &found {
            let text = e.text.to_lowercase();
            assert!(text.contains("tiktok") && text.contains("gift"), "{}", e.title);
        }
        // Title matches first: the number of words missing from the title never goes down.
        let missing = |e: &Entry| {
            let t = e.title.to_lowercase();
            ["tiktok", "gift"].iter().filter(|w| !t.contains(*w)).count()
        };
        assert!(found.windows(2).all(|p| missing(&p[0]) <= missing(&p[1])));
        assert!(found.iter().any(|e| (e.kind, e.code) == ("trigger", 41002)));
        // Non-ASCII queries are fine.
        let _ = search("ünïcödé 😀 ação");
    }

    #[test]
    fn the_public_guide_names_are_unique_and_reachable() {
        let names = guides();
        let mut seen = std::collections::HashSet::new();
        for name in names {
            let key = name.trim_end_matches(".md").to_lowercase();
            assert!(seen.insert(key.clone()), "duplicate guide {name}");
            let text = guide(name).unwrap_or_else(|| panic!("missing guide {name}"));
            assert!(!text.is_empty());
            assert_eq!(guide(&name.to_uppercase()).as_ref(), Some(&text));
            assert_eq!(guide(&key), Some(text));
        }
        assert!(names.contains(&"reference/README.md"));
        assert_eq!(guide("CHAT").as_deref(), Some(include_str!("../CHAT.md")));
        assert_eq!(guide("docs/chat").as_deref(), Some(include_str!("../docs/CHAT.md")));
        assert_eq!(
            guide("reference/README").as_deref(),
            Some(include_str!("../docs/reference/README.md"))
        );
        for internal in [
            "PLAN",
            "RECOVERY",
            "PERFORMANCE",
            "UNTESTED",
            "MODERATION-FEASIBILITY",
            "TESTING",
            "UI",
            "no such guide",
        ] {
            assert!(guide(internal).is_none(), "{internal}");
        }
    }

    #[test]
    fn the_reference_summarizes_and_knows_what_is_available() {
        assert!(summary("trigger", 41002).unwrap().contains("gift"));
        assert!(!available("subaction", 99999));
        assert!(!available("trigger", 5001));
        assert!(available("trigger", 41002));
    }

    #[test]
    fn a_field_tip_is_its_line_in_the_reference_table() {
        let page = text("subaction", 581).unwrap();
        let tip = field_tip(&page, "messageId").unwrap();
        assert!(!tip.is_empty() && !tip.contains('|'), "{tip}");
        assert_eq!(field_tip(&page, "nothing"), None);
    }

    #[test]
    fn help_splits_title_metadata_and_markdown_body_for_every_entry() {
        let toast = help("trigger", 708).expect("Toast Activation help");
        assert_eq!(toast.title, "Toast Activation");
        assert!(!toast.body.starts_with("## "));
        assert!(toast.body.contains("### Fields"));
        assert!(toast.meta.iter().any(|(k, v)| k == "Kind" && v == "trigger"));
        assert!(toast.meta.iter().any(|(k, v)| k == "Code" && v == "708"));

        // Wrapped `- Needs:` line joins cleanly onto the single metadata item.
        let stv = help("trigger", 180).expect("Seven TVEmote Added help");
        let needs = &stv.meta.iter().find(|(k, _)| k == "Needs").expect("Needs").1;
        assert!(needs.contains("connected)"), "{needs}");

        for e in entries() {
            let doc = help(e.kind, e.code).expect("help entry");
            assert_eq!(doc.title, e.title);
            assert!(
                !doc.body.starts_with("## "),
                "{} {} still starts with heading",
                e.kind,
                e.code
            );
            assert!(
                doc.meta.iter().any(|(k, _)| k == "Kind") && doc.meta.iter().any(|(k, _)| k == "Code"),
                "{} {} missing Kind/Code meta: {:?}",
                e.kind,
                e.code,
                doc.meta
            );
            assert!(!doc.body.trim().is_empty(), "{} {} has empty body", e.kind, e.code);
        }
    }

    /// The window words a page's metadata itself, by the English names.
    #[test]
    fn a_translated_page_gives_its_metadata_under_the_english_names() {
        crate::i18n::set("pt_BR");
        for entry in entries() {
            let meta = help(entry.kind, entry.code).unwrap().meta;
            for (key, value) in &meta {
                assert!(
                    ["Kind", "Code", "Type", "Category", "Needs"].contains(&key.as_str()),
                    "{}: {key}",
                    entry.title
                );
                assert!(
                    key != "Kind" || ["trigger", "sub-action"].contains(&value.as_str()),
                    "{}: {value}",
                    entry.title
                );
                assert!(value != "nada", "{}", entry.title);
            }
        }
        crate::i18n::set("en_US");
    }

    #[test]
    fn portuguese_covers_the_published_docs() {
        let link = regex_lite::Regex::new(r"\]\(([^)]+)\)").unwrap();
        let shape = |page: &str| {
            let mut fenced = false;
            let mut parts = Vec::new();
            for line in page.lines() {
                if line.trim_start().starts_with("```") {
                    fenced = !fenced;
                    parts.push(line.to_owned());
                } else if fenced {
                    parts.push(line.to_owned());
                } else if line.starts_with('#') {
                    parts.push(line.split_once(' ').unwrap().0.to_owned());
                }
                for hit in link.captures_iter(line) {
                    let target = &hit[1];
                    let target = if target.starts_with("https://") || target.starts_with("http://") {
                        target.to_owned()
                    } else {
                        target.split('#').next().unwrap().replace(".pt-BR.md", ".md")
                    };
                    parts.push(target);
                }
            }
            assert!(!fenced);
            parts
        };
        crate::i18n::set("pt_BR");
        for name in GUIDES.iter().copied().chain(DOCS.iter().map(|d| d.0)) {
            let pt = translation(name).unwrap_or_else(|| panic!("missing translation for {name}"));
            let en = DOCS
                .iter()
                .find(|d| d.0 == name)
                .map(|d| d.1.to_owned())
                .unwrap_or_else(|| String::from_utf8(GUIDES_PACK.get(name).unwrap()).unwrap());
            assert!(!pt.contains(['\u{2013}', '\u{2014}']), "{name}");
            assert_eq!(shape(&en), shape(&pt), "{name}");
            assert_eq!(guide(name).as_deref(), Some(pt.as_str()), "{name}");
        }
        for &(kind, code, ..) in REFERENCE {
            let page = text(kind, code).unwrap();
            assert!(
                page.contains("### Campos") && page.contains("### Argumentos"),
                "{kind} {code}"
            );
        }
        assert!(search("mensagem").iter().any(|e| e.text.contains("mensagem")));
        assert!(help("subaction", 581).unwrap().body.contains("### Campos"));
        crate::i18n::set("en_US");
    }

    #[test]
    fn the_docs_follow_the_writing_rules() {
        for (path, text) in DOCS {
            assert!(
                !text.contains('\u{2014}') && !text.contains('\u{2013}'),
                "{path}: an em or en dash"
            );
            // The reference is ours, as written by a person (the README does name assistants: how to set up MCP).
            if !path.starts_with("reference/") {
                continue;
            }
            let lower = text.to_lowercase();
            for word in ["claude", "chatgpt", "generated by", "as an ai", "streamer.bot docs"] {
                assert!(!lower.contains(word), "{path}: says {word:?}");
            }
        }
    }

    /// Writes `target/types.json`: every trigger and sub-action with its category and fields, what the
    /// reference is written from. `cargo test --profile fast dump_types -- --ignored`
    #[test]
    #[ignore]
    fn dump_types() {
        use crate::automation::{catalog as picker, schema as forms};
        let form_state = |f: Option<&'static [forms::F]>| match f {
            Some([]) => "no settings",
            Some(_) => "form",
            None => "JSON fallback",
        };
        let fields = |f: Option<&'static [forms::F]>| -> Vec<serde_json::Value> {
            f.unwrap_or(&[])
                .iter()
                .filter(|f| !f.0.is_empty())
                .map(|(k, l, w)| serde_json::json!({"key": k, "label": forms::field_label(l), "holds": w.about()}))
                .collect()
        };
        let subs: Vec<_> = crate::types::SUB_ACTIONS
            .iter()
            .map(|&(code, name)| {
                let info = crate::types::SUB_ACTION_INFO.iter().find(|x| x.0 == code);
                let category = info.map_or("", |i| i.2);
                serde_json::json!({
                    "code": code, "name": name, "title": info.map_or(name, |i| i.1), "category": category,
                    "about": picker::sub_action_description(code, name, category),
                    "fields": fields(forms::sub_fields(code as u64)),
                    "formState": form_state(forms::sub_fields(code as u64)),
                    "available": available("subaction", code),
                    "stored": info.map_or(&[][..], |i| i.3),
                })
            })
            .collect();
        let triggers: Vec<_> = crate::types::TRIGGERS
            .iter()
            .map(|&(code, name)| {
                let category = picker::trigger_categorize(name);
                let title = picker::trigger_clean_title(name);
                serde_json::json!({
                    "code": code, "name": name, "title": title, "category": category,
                    "about": picker::trigger_description(code, name, &title, &category),
                    "fields": fields(forms::trigger_fields(code as u64)),
                    "formState": form_state(forms::trigger_fields(code as u64)),
                    "available": available("trigger", code),
                })
            })
            .collect();
        let out = serde_json::json!({"subactions": subs, "triggers": triggers});
        std::fs::write("target/types.json", serde_json::to_string_pretty(&out).unwrap()).unwrap();
    }
}

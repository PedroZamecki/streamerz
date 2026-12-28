//! The examples that come with Streamerz: overlays made with the same tools a user has, kept as plain
//! folders in `assets/examples` (a `template.json` and its `files`, what a `.streamerz` file holds
//! when unpacked). They are there to be added, read and changed.

use crate::package::{self, Package};
use streamerz_common::pack::Pack;

pub struct Example {
    /// Its folder in `assets/examples`.
    pub slug: &'static str,
    /// Made with the kit (`assets/examples/kit`): every page is the kit's one page, which reads its own name from the
    /// address, and only the look (theme.js, theme.css and its pictures) is in the folder. These are the pages it has
    /// besides [`PAGES`].
    kit: Option<&'static [&'static str]>,
}

const fn example(slug: &'static str) -> Example {
    Example { slug, kit: None }
}

const fn set(slug: &'static str, more_pages: &'static [&'static str]) -> Example {
    Example {
        slug,
        kit: Some(more_pages),
    }
}

/// The pages of every set, each also as `<name>-vertical`.
const PAGES: &[&str] = &[
    "background",
    "starting",
    "brb",
    "ending",
    "frame",
    "corner",
    "labels",
    "alerts",
    "chat",
];

/// In the order they are listed: the simplest to read first.
pub const ALL: &[Example] = &[
    example("clock"),
    example("subathon"),
    example("viewers"),
    example("ad"),
    example("now-playing"),
    example("chat"),
    example("danmaku"),
    example("alerts"),
    example("alert-box"),
    example("emote-wall"),
    example("top-gifters"),
    example("credits"),
    example("song-queue"),
    example("tiktok-gifts"),
    example("poll"),
    example("wheel"),
    example("chat-dock"),
    example("goal"),
    example("starting-soon"),
    example("control-dock"),
    example("countdown-to"),
    example("scene-banner"),
    example("sound-board"),
    example("chat-aloud"),
    example("studio"),
    set("theme-doodles", &[]),
    set("theme-naturalist", &[]),
    set("theme-arcana", &[]),
    set("theme-tiny-town", &["townsfolk"]),
    set("theme-front-page", &[]),
    set("theme-departures", &[]),
    set("theme-porthole", &[]),
    set("theme-curtain-call", &[]),
    set("theme-liner-notes", &[]),
    set("theme-mission-control", &[]),
    set("theme-night-market", &[]),
    example("theme-matrix"),
    example("theme-afterglow"),
    example("theme-meadow"),
];

// `PICTURES`: every picture of the folders (slug, path in the folder, contents), found by build.rs.
include!(concat!(env!("OUT_DIR"), "/examples.rs"));

/// All the other files of the folders, a group for each.
static TEXTS: Pack = Pack(include_bytes!(concat!(env!("OUT_DIR"), "/examples.pack")));

impl Example {
    /// Its files, by their path in the folder.
    fn files(&self) -> Vec<(String, Vec<u8>)> {
        let mut files = TEXTS.group(self.slug);
        files.extend(
            PICTURES
                .iter()
                .filter(|(slug, ..)| *slug == self.slug)
                .map(|(_, name, bytes)| (name.to_string(), bytes.to_vec())),
        );
        // The three standalone looks share the kit's platform artwork too.
        if self.kit.is_none() && !self.slug.starts_with("theme-") {
            return files;
        }
        for (name, bytes) in TEXTS.group("kit") {
            if self.kit.is_none() && name != "marks.css" {
                continue;
            }
            if name != "page.html" {
                // A set may have its own instead: its camera stands where its scenes.json says.
                let name = format!("files/{name}");
                if !files.iter().any(|(own, _)| *own == name) {
                    files.push((name, bytes));
                }
                continue;
            }
            for page in PAGES.iter().chain(self.kit.unwrap_or_default()) {
                files.push((format!("files/{page}.html"), bytes.clone()));
                files.push((format!("files/{page}-vertical.html"), bytes.clone()));
            }
        }
        files
    }
}

/// The last bundled Chat pages shipped before package imports recorded file digests.
pub(crate) fn prior_file_digest(id: &str, version: &str, file: &str) -> Option<&'static str> {
    match (id, version, file) {
        ("streamerz.example.chat", "2.1.0", "index.html") => Some("56521e7b87461c9d090caa11"),
        ("streamerz.example.chat", "2.2.0", "index.html") => Some("c7ec6f5eeccae5cfe5ae1098"),
        _ => None,
    }
}

/// The key of an example's `name` or `about` in `assets/locales`.
fn text_key(slug: &str, part: &str) -> String {
    format!("overlays.example.{slug}.{part}")
}

/// An example's name in the language in use. What it installs keeps the package's own name.
pub fn shown_name(slug: &str) -> Option<&'static str> {
    crate::i18n::lookup(&text_key(slug, "name"))
}

/// What an example shows, in the language in use.
pub fn shown_about(slug: &str) -> Option<&'static str> {
    crate::i18n::lookup(&text_key(slug, "about"))
}

/// A group's description as shown: an example's own, still as it came, is in the language in use.
/// One the user rewrote, or anyone else's, stays as it is.
pub fn description_shown<'a>(template_id: &str, description: &'a str) -> &'a str {
    let Some(slug) = template_id.strip_prefix("streamerz.example.") else {
        return description;
    };
    let as_it_came = crate::i18n::translations(&text_key(slug, "about")).any(|text| text == description);
    shown_about(slug).filter(|_| as_it_came).unwrap_or(description)
}

/// An example as a template, ready to describe or install.
pub fn package(slug: &str) -> Result<Package, String> {
    let example = ALL
        .iter()
        .find(|e| e.slug == slug)
        .ok_or_else(|| format!("no example named {slug}"))?;
    package::unpacked(&example.files())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::groups;

    #[test]
    fn the_sonar_of_porthole_stays_on_the_screen() {
        let css = include_str!("../assets/examples/theme-porthole/files/theme.css");
        let rule = |name: &str| css.lines().find(|l| l.starts_with(name)).unwrap();
        let number = |text: &str, key: &str| -> i32 {
            let rest = text.split_once(key).unwrap().1;
            rest[..rest.find("px").unwrap()].parse().unwrap()
        };
        // The brass around it is drawn as shadows, the widest without a blur.
        let rim = rule(".big {")
            .split("0 0 0 ")
            .skip(1)
            .map(|s| number(&format!("={s}"), "="))
            .max()
            .unwrap();
        let sonar = rule(".seen {");
        assert!(rim > 0 && number(sonar, "left:") + number(sonar, "width:") + rim <= 1920);
    }

    #[test]
    fn gifters_count_without_a_page_and_keep_periods_and_users_separate() {
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let mut config = crate::Config::default();
            crate::package::install(&mut config, &package("top-gifters").unwrap()).unwrap();
            let engine = crate::engine::Engine::new(std::sync::Arc::new(tokio::sync::watch::channel(config).0), |_| {});
            let fire = |kind, id: &str, name: &str, gifts, bomb| {
                let args = serde_json::json!({"user": name, "userId": id, "gifts": gifts, "fromGiftBomb": bomb});
                engine.fire(kind, "Gift", "Twitch", "twitch", args.as_object().unwrap(), |_| true)
            };
            fire(106, "1", "Same name", 5, false);
            fire(105, "1", "Same name", 1, true);
            fire(105, "1", "Same name", 1, false);
            fire(105, "2", "Same name", 1, false);
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            let values = groups::values(&engine.config(), "Top gifters");
            assert_eq!(values["score_1_twitch_1"], 6);
            assert_eq!(values["score_1_twitch_2"], 1);
            assert_eq!(values["name_1_twitch_1"], "Same name");
            engine.change(|c| {
                let mut values = groups::values(c, "Top gifters");
                values.insert("period".into(), 2.into());
                groups::set_values(c, "Top gifters", values).unwrap();
            });
            fire(106, "1", "Renamed", 3, false);
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            let saved = serde_json::to_vec(&*engine.config()).unwrap();
            let restored: crate::Config = serde_json::from_slice(&saved).unwrap();
            let values = groups::values(&restored, "Top gifters");
            assert_eq!(values["score_1_twitch_1"], 6);
            assert_eq!(values["score_2_twitch_1"], 3);
            assert_eq!(values["name_2_twitch_1"], "Renamed");
        });
    }

    #[test]
    fn every_example_is_named_and_described_in_every_language() {
        let languages: Vec<_> = crate::i18n::all().map(|(code, _)| code).collect();
        for example in ALL {
            let p = package(example.slug).unwrap();
            for (part, english) in [("name", &p.name), ("about", &p.meta.description)] {
                let texts: Vec<_> = crate::i18n::translations(&text_key(example.slug, part)).collect();
                assert_eq!(
                    texts.len(),
                    languages.len(),
                    "{}: its {part} lacks a text",
                    example.slug
                );
                assert_eq!(
                    texts[0], english,
                    "{}: en_US.json and template.json differ",
                    example.slug
                );
                // A name may be the same in both (Matrix); a description left in English is a miss.
                if part == "about" {
                    assert!(
                        texts[1..].iter().all(|text| text != english),
                        "{}: not translated",
                        example.slug
                    );
                }
            }
        }
    }

    #[test]
    fn an_examples_description_is_translated_only_while_it_is_its_own() {
        let p = package("clock").unwrap();
        let (id, english) = (p.meta.template.id.as_str(), p.meta.description.as_str());
        crate::i18n::set("pt_BR");
        let shown = description_shown(id, english);
        assert!(shown != english && shown == shown_about("clock").unwrap());
        assert_eq!(description_shown(id, "Mine"), "Mine");
        assert_eq!(description_shown("someone.else", english), english);
        crate::i18n::set("en_US");
        assert_eq!(description_shown(id, english), english);
    }

    #[test]
    fn every_example_installs_and_passes_the_share_checks() {
        let mut ids = std::collections::HashSet::new();
        for example in ALL {
            let p = package(example.slug).unwrap_or_else(|e| panic!("{}: {e}", example.slug));
            let t = &p.meta.template;
            assert!(ids.insert(t.id.clone()), "{}: its id is taken", example.slug);
            assert_eq!(t.id, format!("streamerz.example.{}", example.slug));
            assert!(!t.version.is_empty() && !t.author.is_empty() && !p.meta.description.is_empty());
            assert!(!t.pages.is_empty(), "{}", example.slug);
            // Every setting is used by a page or an action, so none is there for nothing.
            let html: String = example
                .files()
                .iter()
                .filter(|(name, _)| name.ends_with(".html") || name.ends_with(".js") || name == "actions.json")
                .map(|(_, bytes)| String::from_utf8_lossy(bytes).into_owned())
                .collect();
            for v in &p.meta.variables {
                assert!(
                    html.contains(&format!(".{}", v.name))
                        || html.contains(&format!("\"{}\"", v.name))
                        || html.contains(&format!("%group.{}%", v.name)),
                    "{}: {} is not used",
                    example.slug,
                    v.name
                );
            }
            let mut c = crate::Config::default();
            let (group, unsupported) = package::install(&mut c, &p).unwrap();
            assert!(unsupported.is_empty());
            // The ones with actions come connected to them; the rest make no group of actions.
            let with_actions = example.files().iter().any(|f| f.0 == "actions.json");
            assert_eq!(c.actions.actions.iter().any(|a| a.group == group), with_actions);
            assert_eq!(groups::listed(&c, &group), with_actions, "{}", example.slug);
            // A command comes with the action it starts.
            let (commands, _) = groups::members(&c, &group);
            for id in &commands {
                assert!(
                    c.actions.actions.iter().any(|a| a.group == group
                        && a.triggers
                            .iter()
                            .any(|t| t.get("commandId").and_then(|v| v.as_str()) == Some(id))),
                    "{}: nothing starts with {id}",
                    example.slug
                );
            }
            // Its own settings and Extra CSS.
            assert_eq!(groups::values(&c, &group).len(), groups::settings_defs(&p.meta).len());
            // What it uses and what it asks for agree, its links lead somewhere.
            assert_eq!(package::checks(&c, &group), Vec::<String>::new(), "{}", example.slug);
            assert_eq!(package::describe(&c, &p)["installed"]["state"], "same");
            let _ = groups::set_meta(&mut c, &group, groups::Meta::default());
        }
        assert!(package("nope").is_err());
    }
}

#[cfg(test)]
mod subathon_tests {
    use super::*;
    use crate::{groups, templates::clock};
    use serde_json::json;
    const GROUP: &str = "Subathon";
    fn installed() -> (crate::Config, String) {
        let mut c = crate::Config::default();
        let package = package("subathon").unwrap();
        crate::package::install(&mut c, &package).unwrap();
        let clock_id = groups::values(&c, GROUP)["clockId"].as_str().unwrap().to_string();
        (c, clock_id)
    }

    #[test]
    fn installing_declares_the_settings_and_starts_the_clock() {
        let (c, id) = installed();
        let v = groups::values(&c, GROUP);
        assert_eq!(
            (v["start"].clone(), v["currency"].clone()),
            (json!(3_600_000), json!("USD"))
        );
        let s = clock::get(&c, &id, clock::now_ms()).unwrap();
        assert!(s.running && s.max_ms == 86_400_000 && s.remaining_ms > 3_599_000);
        let overlay = String::from_utf8(groups::read_file(&c, GROUP, "index.html").unwrap()).unwrap();
        assert!(overlay.contains("streamerz.countdown(id"));
        // Installing again keeps the clock that is already running.
        assert_eq!(c.actions.actions.len(), 4);
    }

    #[test]
    fn export_and_import_carry_settings_files_and_actions() {
        let (mut c, _) = installed();
        let mut v = groups::values(&c, GROUP);
        v.insert("max".into(), json!(7_200_000));
        groups::set_values(&mut c, GROUP, v).unwrap();
        let ids: Vec<String> = c.actions.actions.iter().map(|a| a.id.clone()).collect();
        let x = crate::edit::export(&c, &ids, ["Subathon", "", "", ""]);
        let x: crate::model::Obj = crate::model::read_export(&crate::model::write_export(&x)).unwrap();
        let mut d = crate::Config::default();
        crate::edit::import(&mut d, &x).unwrap();
        assert_eq!(groups::values(&d, GROUP)["max"], 7_200_000);
        assert_eq!(groups::meta_with_files(&d, GROUP), groups::meta_with_files(&c, GROUP));
        assert_eq!(d.actions.actions.len(), 4);
        let id = "streamerz.example.subathon";
        assert_eq!(clock::get(&d, id, clock::now_ms()).unwrap().max_ms, 7_200_000);
    }

    #[test]
    fn subscriptions_and_matching_donations_add_time() {
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let (mut config, id) = installed();
            let mut v = groups::values(&config, GROUP);
            for (k, n) in [
                ("start", 10_000),
                ("max", 20_000),
                ("subscription", 1_000),
                ("donation", 1_000),
            ] {
                v.insert(k.into(), json!(n));
            }
            groups::set_values(&mut config, GROUP, v).unwrap();
            clock::reset(&mut config, &id, 10_000, 20_000, clock::now_ms());
            let engine = crate::engine::Engine::new(std::sync::Arc::new(tokio::sync::watch::channel(config).0), |_| {});
            let args = serde_json::Map::new();
            assert_eq!(engine.fire(103, "Subscription", "Twitch", "twitch", &args, |_| true), 1);
            assert_eq!(engine.fire(105, "Gift", "Twitch", "twitch", &args, |_| true), 1);
            let donation = |currency: &str| {
                json!({"donationAmount": 2.5, "donationCurrency": currency})
                    .as_object()
                    .unwrap()
                    .clone()
            };
            assert_eq!(
                engine.fire(201, "Donation", "Streamlabs", "streamlabs", &donation("EUR"), |_| true),
                1
            );
            assert_eq!(
                engine.fire(201, "Donation", "Streamlabs", "streamlabs", &donation("USD"), |_| true),
                1
            );
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            let left = clock::get(&engine.config(), &id, clock::now_ms()).unwrap().remaining_ms;
            assert!((14_000..=14_500).contains(&left), "remaining: {left}");
            let reset = engine.config().actions.actions[0].id.clone();
            assert!(engine.queue(&reset, serde_json::Map::new()).is_some());
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            let left = clock::get(&engine.config(), &id, clock::now_ms()).unwrap().remaining_ms;
            assert!((9_800..=10_000).contains(&left), "after reset: {left}");
        });
    }
}

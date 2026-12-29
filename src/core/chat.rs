//! The Chat page: every platform's chat as one list. The core decides what a line is made of (its
//! words and pictures, badges, colours, which actions we may do to it) and a frontend only draws it.
//!
//! The list streams: a frontend keeps what it was sent and asks again with the generation and the
//! `seq` it has reached, and gets only the newer lines. A change to older lines (a deletion, a trim)
//! bumps the generation and the next answer is the whole list. `StreamerzChat` carries the operations
//! (`send`, `act`, `card`, `clear`, `show`, `images`), the same for any frontend and for MCP.

use crate::engine::badge::{self, Badge};
use crate::{
    engine::{
        chatlog::{platform_name, Line, Moderate, SourceChannel, PLATFORMS},
        Engine,
    },
    i18n::{tr, trf},
};
use serde_json::{json, Value};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

/// The most lines one answer carries (the log keeps at most `ChatLimits::MOST` anyway).
const MOST: usize = 1000;
/// The longest message a frontend may send in one go.
const LONGEST_MESSAGE: usize = 2000;
/// The most emotes one section of the picker carries.
const MOST_EMOTES: usize = 500;

/// How often `chat::read` re-checks background emote catalog loading when config has not changed.
const EMOTES_RECHECK: Duration = Duration::from_secs(60);

#[derive(PartialEq)]
struct LookStamp {
    emotes_rev: usize,
    links_rev: u64,
    locale: &'static str,
    memory_saver: bool,
    roles: [(u8, String); 4],
    tiktok_rights: (bool, bool),
    badge_changes: u64,
}

#[derive(PartialEq)]
struct PageStamp {
    peek: bool,
    connected: [bool; 4],
    has: [bool; 4],
    ended: [bool; 4],
    as_broadcaster: [bool; 4],
    viewers: [Option<u64>; 4],
    modes: [Option<crate::engine::ChatModes>; 2],
    bridge_feeds: [Option<bool>; 2],
    tiktok_ready: bool,
    tiktok_user: String,
    tiktok_avatar: String,
}

struct ReadCache {
    engine: std::rc::Weak<Engine>,
    config_rx: tokio::sync::watch::Receiver<crate::Config>,
    emotes_checked: Instant,
    cleared: u64,
    log_gen: u64,
    log_head: u64,
    log_trimmed: u64,
    has_sources: bool,
    look_stamp: LookStamp,
    page_stamp: PageStamp,
    configured: [bool; 4],
    rooms: [Value; 4],
    pictures: [String; 4],
    kept_count: usize,
    look: u64,
    words: u64,
    page_print: u64,
}

thread_local! {
    /// Lines up to this `seq` were cleared from the view (Clear): the engine keeps them for the rest.
    static CLEARED: Cell<u64> = const { Cell::new(0) };
    /// Last unchanged chat read state, so repeat reads skip rebuilding lines, modes and page JSON.
    static READ_CACHE: RefCell<Option<ReadCache>> = const { RefCell::new(None) };
}

pub fn supports(domain: &str) -> bool {
    domain == "chat"
}

/// 1200 as "1.2k": what the viewer counter shows.
pub fn compact_viewers(n: u64) -> String {
    for (unit, suffix) in [(1_000_000_000, "b"), (1_000_000, "m"), (1_000, "k")] {
        if n >= unit {
            let whole = n / unit;
            let tenth = (n % unit) * 10 / unit;
            return if whole < 100 && tenth != 0 {
                format!("{whole}.{tenth}{suffix}")
            } else {
                format!("{whole}{suffix}")
            };
        }
    }
    n.to_string()
}

/// A pin or poll's time left formatted as a clock ("2:05", "1:02:09").
pub fn left_clock(ms: u64) -> String {
    let s = ms.div_ceil(1000);
    let (h, m, s) = (s / 3600, (s % 3600) / 60, s % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// The colour of a name as "#rrggbb": the platform's own, lifted when too dark to read on a dark
/// background, or each platform's default palette for a line that came without one.
pub fn name_color(line: &Line) -> String {
    let hex = line.color.trim_start_matches('#');
    let (r, g, b) = match u32::from_str_radix(hex, 16) {
        Ok(value) if hex.len() == 6 => ((value >> 16) as u8, (value >> 8) as u8, value as u8),
        _ => match line.platform.as_str() {
            "youtube" => {
                if line.broadcaster {
                    (0xff, 0xd6, 0x00)
                } else if line.moderator {
                    (0x5e, 0x84, 0xf1)
                } else if line.subscriber {
                    (0x2b, 0xa6, 0x40)
                } else {
                    (0xaa, 0xaa, 0xaa)
                }
            }
            "tiktok" => {
                if line.broadcaster {
                    (0xfe, 0x2c, 0x55)
                } else if line.moderator {
                    (0x25, 0xf4, 0xee)
                } else if line.subscriber {
                    (0xff, 0x9f, 0x2e)
                } else {
                    (0x8e, 0xc5, 0xff)
                }
            }
            "kick" => {
                // kick.com's name colours.
                const PALETTE: [(u8, u8, u8); 16] = [
                    (0x00, 0xf1, 0xff),
                    (0x4c, 0xff, 0x75),
                    (0x55, 0xff, 0xc7),
                    (0x6f, 0x87, 0xff),
                    (0xaa, 0xa9, 0xff),
                    (0xbd, 0xff, 0x28),
                    (0xe2, 0x6e, 0xff),
                    (0xe4, 0xd8, 0x8f),
                    (0xe5, 0xff, 0xab),
                    (0xfe, 0xa0, 0xcf),
                    (0xff, 0x2c, 0x56),
                    (0xff, 0x41, 0x17),
                    (0xff, 0x55, 0xb3),
                    (0xff, 0xa6, 0x00),
                    (0xff, 0xae, 0x76),
                    (0xff, 0xff, 0xff),
                ];
                let hash = line
                    .user
                    .bytes()
                    .fold(0u32, |hash, byte| hash.wrapping_mul(31).wrapping_add(u32::from(byte)));
                PALETTE[hash as usize % PALETTE.len()]
            }
            _ => {
                let default = crate::twitch::default_user_color(if line.user.is_empty() {
                    &line.user_id
                } else {
                    &line.user
                });
                let value = u32::from_str_radix(default.trim_start_matches('#'), 16).unwrap_or(0x9acd32);
                ((value >> 16) as u8, (value >> 8) as u8, value as u8)
            }
        },
    };
    let luminance = 0.299 * f32::from(r) + 0.587 * f32::from(g) + 0.114 * f32::from(b);
    let (r, g, b) = if luminance < 75.0 {
        (r / 2 + 115, g / 2 + 115, b / 2 + 115)
    } else {
        (r, g, b)
    };
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// The name as the line shows it (YouTube handles with their `@` when that option is on).
fn shown_name(line: &Line, youtube_tag: bool) -> String {
    if line.platform != "youtube" {
        return line.user.clone();
    }
    if youtube_tag {
        if line.user.starts_with('@') || line.user.contains(' ') {
            line.user.clone()
        } else {
            format!("@{}", line.user)
        }
    } else {
        line.user.trim_start_matches('@').to_owned()
    }
}

/// Control characters never reach the page; tabs and newlines are spaces.
fn flat(text: &str) -> std::borrow::Cow<'_, str> {
    if text.bytes().all(|b| (0x20..0x7f).contains(&b)) || !text.chars().any(char::is_control) {
        return std::borrow::Cow::Borrowed(text);
    }
    std::borrow::Cow::Owned(text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect())
}

/// The emote called `word` of this message, if it has one: the platform's own for the line, a chatter's own
/// 7TV, or one of the platform's catalogs.
type Lookup<'a> = &'a dyn Fn(&str) -> Option<String>;

/// A word with brackets or parentheses around its emotes ("RainTime[PETPET]"): the runs of letters that are
/// emotes become pictures and the rest stays text. `None` when the word has no bracket or no emote in it.
fn split_around_brackets(word: &str, lookup: Lookup) -> Option<Vec<(String, Option<String>)>> {
    if word.starts_with("[emote:") && word.ends_with(']') {
        return None;
    }
    if !word.contains(['[', ']', '(', ')']) {
        return None;
    }
    let mut out: Vec<(String, Option<String>)> = Vec::new();
    let mut run = String::new();
    let mut hit = false;
    let end_run = |run: &mut String, out: &mut Vec<(String, Option<String>)>, hit: &mut bool| {
        if run.is_empty() {
            return;
        }
        let url = lookup(run).filter(|url| !url.is_empty());
        *hit |= url.is_some();
        out.push((std::mem::take(run), url));
    };
    for ch in word.chars() {
        if ch.is_alphanumeric() || ch == '_' {
            run.push(ch);
        } else {
            end_run(&mut run, &mut out, &mut hit);
            out.push((ch.to_string(), None));
        }
    }
    end_run(&mut run, &mut out, &mut hit);
    hit.then_some(out)
}

/// Invisible duplicate-bypass characters that 7TV/Chatterino append to repeated chat messages.
fn is_invisible_sep(ch: char) -> bool {
    matches!(ch, '\u{034F}' | '\u{200B}' | '\u{FEFF}' | '\u{E0000}')
}

/// Maximum zero-width overlays stacked onto a single base emote.
const MAX_OVERLAYS: usize = 6;

/// Appends `sep` and `word` onto `part["raw"]` (initialised from `part["e"]`), so Copy keeps the
/// exact original message text even when hidden modifiers or overlays past `MAX_OVERLAYS` are folded.
fn append_raw(part: &mut Value, sep: &str, word: &str) {
    let base = part["raw"].as_str().or_else(|| part["e"].as_str()).unwrap_or_default();
    let mut raw = String::with_capacity(base.len() + sep.len() + word.len());
    raw.push_str(base);
    raw.push_str(sep);
    raw.push_str(word);
    part["raw"] = raw.into();
}

fn fold_emote(out: &mut Vec<Value>, plain: &mut String, word: &str, url: String, big: bool, fold: bool) {
    let kind = crate::emotes::kind(&url);
    let can_attach = fold
        && plain.chars().all(|c| c == ' ' || is_invisible_sep(c))
        && out
            .last()
            .is_some_and(|part| part["e"].is_string() && part["bits"].is_null());
    if fold && kind & crate::emotes::MODIFIER != 0 {
        if can_attach {
            let sep = std::mem::take(plain);
            let last = out.last_mut().unwrap();
            append_raw(last, &sep, word);
            let names: Vec<&str> = crate::emotes::modifier_names(kind).collect();
            if !names.is_empty() {
                let mods = last
                    .as_object_mut()
                    .unwrap()
                    .entry("mods")
                    .or_insert_with(|| Value::Array(Vec::new()))
                    .as_array_mut()
                    .unwrap();
                for name in names {
                    if !mods.iter().any(|existing| existing == name) {
                        mods.push(name.into());
                    }
                }
            }
            if kind & crate::emotes::FFZ_HIDDEN == 0 {
                let over = last
                    .as_object_mut()
                    .unwrap()
                    .entry("over")
                    .or_insert_with(|| Value::Array(Vec::new()))
                    .as_array_mut()
                    .unwrap();
                if over.len() < MAX_OVERLAYS {
                    over.push(json!({"e": word, "u": url}));
                }
            }
        } else {
            plain.push_str(word);
        }
        return;
    }
    if kind & crate::emotes::ZERO_WIDTH != 0 && can_attach {
        let sep = std::mem::take(plain);
        let last = out.last_mut().unwrap();
        append_raw(last, &sep, word);
        let over = last
            .as_object_mut()
            .unwrap()
            .entry("over")
            .or_insert_with(|| Value::Array(Vec::new()))
            .as_array_mut()
            .unwrap();
        if over.len() < MAX_OVERLAYS {
            over.push(json!({"e": word, "u": url}));
        }
        return;
    }
    if !plain.is_empty() {
        out.push(json!({"t": std::mem::take(plain)}));
    }
    if fold && kind & crate::emotes::CHEER != 0 {
        if let Some((prefix, bits)) = crate::emotes::parse_cheer_word(word) {
            let color = crate::emotes::cheermote_color(prefix, bits);
            out.push(json!({"e": word, "u": url, "bits": bits, "color": color, "big": big}));
            return;
        }
    }
    let mut part = json!({"e": word, "u": url, "big": big});
    if let Some(width) = crate::emotes::width(kind) {
        part["w"] = width.into();
    }
    out.push(part);
}

/// What words are made of: text and pictures (emotes, emoji), in order. A part is `{"t": text}` or
/// `{"e": name, "u": picture URL}` (with optional `w`, its width for its height, `mods`, `over`, `bits`, `color`, `raw` when `fold`
/// is true); `big` marks the emote drawn large (the word at `big_word`).
fn build_parts(text: &str, lookup: Lookup, big_word: Option<usize>) -> Vec<Value> {
    build_parts_with(text, lookup, big_word, true)
}

fn build_parts_with(text: &str, lookup: Lookup, big_word: Option<usize>, fold: bool) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::new();
    let mut plain = String::new();
    let flush = |plain: &mut String, out: &mut Vec<Value>| {
        if !plain.is_empty() {
            out.push(json!({"t": std::mem::take(plain)}));
        }
    };
    for (at, word) in text.split(' ').enumerate() {
        if at > 0 {
            plain.push(' ');
        }
        if let Some(url) = lookup(word).filter(|url| !url.is_empty()) {
            fold_emote(&mut out, &mut plain, word, url, big_word == Some(at), fold);
            continue;
        }
        let no_start = word.trim_start_matches(is_invisible_sep);
        let clean = no_start.trim_end_matches(is_invisible_sep);
        if clean.len() != word.len() && !clean.is_empty() {
            if let Some(url) = lookup(clean).filter(|url| !url.is_empty()) {
                let prefix = &word[..word.len() - no_start.len()];
                let suffix = &no_start[clean.len()..];
                plain.push_str(prefix);
                fold_emote(&mut out, &mut plain, clean, url, big_word == Some(at), fold);
                plain.push_str(suffix);
                continue;
            }
        }
        if let Some(pieces) = split_around_brackets(word, lookup) {
            for (piece, url) in pieces {
                match url {
                    Some(url) => fold_emote(&mut out, &mut plain, &piece, url, false, fold),
                    None => plain.push_str(&piece),
                }
            }
            continue;
        }
        // Emoji inside the word become pictures, the rest stays text.
        for (piece, url) in crate::emotes::split(word) {
            match url {
                Some(url) => {
                    flush(&mut plain, &mut out);
                    out.push(json!({"e": piece, "u": url}));
                }
                None => plain.push_str(piece),
            }
        }
    }
    flush(&mut plain, &mut out);
    out
}

/// What a line's words are made of (see `build_parts`).
fn parts(line: &Line) -> Vec<Value> {
    let text = flat(&line.text);
    if line.deleted {
        return vec![json!({"t": text})];
    }
    crate::emotes::want_personal(&line.platform, &line.user_id);
    // A gigantified message draws its last emote big.
    let last = if line.huge {
        text.split(' ')
            .enumerate()
            .filter(|(_, word)| line.emotes.iter().any(|emote| emote.0 == *word))
            .map(|(at, _)| at)
            .last()
    } else {
        None
    };
    let lookup = |word: &str| {
        line.emotes
            .iter()
            .find(|emote| emote.0 == word)
            .map(|emote| emote.1.clone())
            .or_else(|| crate::emotes::personal(&line.platform, &line.user_id, word))
            .or_else(|| crate::emotes::third(&line.platform, word))
    };
    build_parts(&text, &lookup, last)
}

/// What a message being typed will look like: its emotes and emoji as pictures. Only the ones the user
/// can send are found: the catalogs of their accounts and channel, their favorites, their own 7TV sets
/// and Kick tags typed out. One only seen in someone else's message stays text, as it would be sent.
/// Empty when nothing in it is a picture.
pub fn preview(engine: &Rc<Engine>, platform: &str, text: &str) -> Vec<Value> {
    if text.trim().is_empty() {
        return Vec::new();
    }
    let cfg = engine.config();
    let favorites = cfg.window.favorite_emotes.clone();
    let tw_b_uid = cfg.twitch.broadcaster.as_ref().map(|b| b.user_id.clone());
    let tw_bot_uid = cfg.twitch.bot.as_ref().map(|b| b.user_id.clone());
    let kick_uid = cfg.kick.broadcaster.as_ref().map(|b| b.user_id.to_string());
    let lookup = move |word: &str| {
        crate::emotes::sendable(platform, word)
            .or_else(|| {
                favorites
                    .iter()
                    .find(|(name, _)| name == word)
                    .map(|(_, url)| url.clone())
            })
            .or_else(|| {
                if let Some(uid) = &tw_b_uid {
                    if let Some(url) = crate::emotes::personal("twitch", uid, word) {
                        return Some(url);
                    }
                }
                if let Some(uid) = &tw_bot_uid {
                    if let Some(url) = crate::emotes::personal("twitch", uid, word) {
                        return Some(url);
                    }
                }
                if let Some(uid) = &kick_uid {
                    if let Some(url) = crate::emotes::personal("kick", uid, word) {
                        return Some(url);
                    }
                }
                None
            })
            .or_else(|| {
                // A Kick tag typed out: its picture is by its number.
                let id = word.strip_prefix("[emote:")?.strip_suffix(']')?.split(':').next()?;
                (!id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()))
                    .then(|| format!("https://files.kick.com/emotes/{id}/fullsize"))
            })
    };
    let parts = build_parts_with(&flat(text), &lookup, None, false);
    if parts.iter().any(|part| part["e"].is_string()) {
        parts
    } else {
        Vec::new()
    }
}

/// The badges a chatter wears, `most` of them: key, the name to show, the picture (empty: draw an icon instead),
/// and for TikTok's labels the words in them and their colours.
fn badges(engine: &Rc<Engine>, line: &Line, most: usize) -> Vec<Value> {
    let roles;
    let wearing = if line.badges.is_empty() {
        if line.source_channel.is_some() {
            return Vec::new();
        }
        roles = [
            ("broadcaster", line.broadcaster),
            ("moderator", line.moderator && !line.broadcaster),
            ("vip", line.vip),
            ("subscriber", line.subscriber),
        ]
        .into_iter()
        .filter(|role| role.1)
        .map(|role| Badge::new(role.0, ""))
        .collect::<Vec<_>>();
        &roles
    } else {
        &line.badges
    };
    let shared = line.source_channel.is_some();
    badge::shown(wearing, most)
        .into_iter()
        .map(|badge| {
            let key = &badge.key;
            let url = if badge.url.is_empty() && line.platform == "twitch" {
                if shared {
                    let set = key.split('/').next().unwrap_or(key);
                    crate::twitch::global_badge_url(key)
                        .or_else(|| crate::twitch::global_badge_url(&format!("{set}/0")))
                        .or_else(|| crate::twitch::global_badge_url(&format!("{key}/1")))
                        .unwrap_or_default()
                } else {
                    crate::twitch::badge_url(key)
                        .or_else(|| crate::twitch::badge_url(&format!("{key}/1")))
                        .unwrap_or_default()
                }
            } else {
                badge.url.clone()
            };
            let icon = match key.split('/').next().unwrap_or_default() {
                "broadcaster" | "owner" => "video",
                "moderator" | "lead_moderator" | "mod" => "shield",
                "vip" => "gem",
                "subscriber" | "founder" | "member" | "sponsor" => "star",
                "verified" => "badge-check",
                "staff" | "admin" | "global_mod" => "shield-check",
                "premium" | "prime" => "crown",
                _ => "award",
            };
            let look = badge.look.as_deref();
            let label = match look {
                Some(look) if !look.name.is_empty() => look.name.clone(),
                _ => engine.badge_label(&line.platform, key),
            };
            let mut model = json!({"key": key, "label": label, "url": url, "icon": icon});
            if let Some(art) = badge_art(&line.platform, key) {
                model["art"] = art.into();
            }
            if let Some(look) = look {
                for (key, value) in [("text", &look.text), ("back", &look.back), ("edge", &look.edge)] {
                    if !value.is_empty() {
                        model[key] = value.as_str().into();
                    }
                }
                if !look.text.is_empty() && look.name.is_empty() && !label.eq_ignore_ascii_case(&look.text) {
                    model["label"] = format!("{label}: {}", look.text).into();
                }
                if look.after {
                    model["after"] = true.into();
                }
            }
            model
        })
        .collect()
}

/// kick.com's drawing for who gave this many subs or more.
const GIFTERS: [(u32, &str); 28] = [
    (1, "kick-gift-1"),
    (5, "kick-gift-5"),
    (10, "kick-gift-10"),
    (25, "kick-gift-25"),
    (50, "kick-gift-50"),
    (100, "kick-gift-100"),
    (150, "kick-gift-150"),
    (200, "kick-gift-200"),
    (250, "kick-gift-250"),
    (300, "kick-gift-300"),
    (350, "kick-gift-350"),
    (400, "kick-gift-400"),
    (450, "kick-gift-450"),
    (500, "kick-gift-500"),
    (550, "kick-gift-550"),
    (600, "kick-gift-600"),
    (650, "kick-gift-650"),
    (700, "kick-gift-700"),
    (750, "kick-gift-750"),
    (800, "kick-gift-800"),
    (850, "kick-gift-850"),
    (900, "kick-gift-900"),
    (950, "kick-gift-950"),
    (1000, "kick-gift-1000"),
    (2000, "kick-gift-2000"),
    (3000, "kick-gift-3000"),
    (4000, "kick-gift-4000"),
    (5000, "kick-gift-5000"),
];

/// The platform's own drawing of a badge (a file in `assets/badges`), for the ones that have no picture to fetch.
pub fn badge_art(platform: &str, key: &str) -> Option<&'static str> {
    if !matches!(platform, "kick" | "youtube" | "tiktok") {
        return None;
    }
    let raw = key.split('/').next().unwrap_or(key);
    let base: std::borrow::Cow<'_, str> = if raw.bytes().any(|b| b.is_ascii_uppercase()) || !raw.is_ascii() {
        std::borrow::Cow::Owned(raw.to_lowercase())
    } else {
        std::borrow::Cow::Borrowed(raw)
    };
    let base = base
        .strip_prefix(platform)
        .and_then(|s| s.strip_prefix(':'))
        .unwrap_or(&base);
    Some(match (platform, base) {
        ("kick", "broadcaster") => "kick-broadcaster",
        ("kick", "moderator") => "kick-moderator",
        ("kick", "vip") => "kick-vip",
        ("kick", "og") => "kick-og",
        ("kick", "founder") => "kick-founder",
        ("kick", "verified") => "kick-verified",
        ("kick", "staff") => "kick-staff",
        ("kick", "sidekick") => "kick-sidekick",
        ("kick", "subscriber") => "kick-subscriber",
        ("kick", "sub_gifter") => {
            let given = key.split('/').nth(1).and_then(|count| count.parse().ok()).unwrap_or(1);
            GIFTERS
                .iter()
                .rev()
                .find(|(from, _)| given >= *from)
                .map_or(GIFTERS[0].1, |(_, art)| art)
        }
        ("youtube", "owner" | "broadcaster") => "youtube-owner",
        ("youtube", "moderator") => "youtube-moderator",
        ("youtube", "verified") => "youtube-verified",
        ("youtube", "member" | "subscriber") => "youtube-member",
        ("tiktok", "host" | "broadcaster") => "tiktok-host",
        ("tiktok", "moderator") => "tiktok-moderator",
        ("tiktok", "subscriber") => "tiktok-subscriber",
        ("tiktok", "friend") => "tiktok-friend",
        _ => return None,
    })
}

/// What we may do to a line, by our role in that chat: ids a frontend maps to its menu.
fn actions(line: &Line, can_reply: bool) -> Vec<&'static str> {
    if line.note || line.welcome || line.deleted {
        return Vec::new();
    }
    let may = crate::roles::allowed_for(
        &line.platform,
        crate::roles::Target {
            user_id: &line.user_id,
            broadcaster: line.broadcaster,
            moderator: line.moderator,
        },
    );
    let shared = line.source_channel.is_some();
    let mut list = vec!["copy"];
    // Until the platform's copy comes there is no message there to answer, pin or delete.
    if line.local {
        return list;
    }
    if can_reply && may.reply && line.event.is_empty() {
        list.insert(0, "reply");
    }
    // Partner messages in Shared Chat belong to the source room: Helix cannot pin or delete them
    // from our channel, and our moderator token is scoped to our own channel.
    if !shared && may.pin && !line.msg_id.is_empty() {
        list.push(if line.pinned.is_some() { "unpin" } else { "pin" });
    }
    if !shared && may.delete && !line.msg_id.is_empty() {
        list.push("delete");
    }
    // TikTok grants muting and blocking to its moderators one by one.
    let (mute, block) = if line.platform == "tiktok" {
        crate::core::moderation_tiktok::chat_rights()
    } else {
        (true, true)
    };
    if may.timeout && mute {
        list.push("timeout");
    }
    if may.ban && block {
        list.push("ban");
    }
    list
}

/// The picture of a Shared Chat's channel, when it is on disk.
fn source_avatar(engine: &Rc<Engine>, platform: &str, source: &SourceChannel) -> Option<String> {
    let name = if source.login.is_empty() {
        &source.name
    } else {
        &source.login
    };
    super::accounts::cached_channel_picture(platform, name).or_else(|| {
        engine
            .chatter_cached(platform, &source.id)
            .and_then(|facts| facts.into_iter().find(|(k, _)| k == "Picture").map(|(_, v)| v))
            .and_then(|url| super::images::lookup_on_disk(&url))
            .map(|file| file.to_string_lossy().into_owned())
    })
}

/// A number for all that lines are drawn with besides themselves: the options, what our role allows, the badge
/// sets, the emotes and the names and pictures found later. A view drawn with another one starts over.
fn look_with(engine: &Rc<Engine>, config: &crate::Config, roles: &[(u8, String); 4]) -> (u64, bool) {
    let window = &config.window;
    let raw_sources = engine.chat_sources();
    let has_sources = !raw_sources.is_empty();
    let sources: Vec<_> = raw_sources
        .iter()
        .map(|(platform, source)| source_avatar(engine, platform, source))
        .collect();
    let hash = super::protocol::fingerprint(&(
        (&window.chat_hidden, window.chat_no_time, window.badges_shown()),
        (window.chat_youtube_tag, window.chat.save_history, crate::memory_saver()),
        crate::emotes::REV.load(std::sync::atomic::Ordering::Relaxed),
        (
            window.chat_links,
            &window.chat_links_off,
            super::links::revision(),
            super::links::twitch_available(config),
        ),
        crate::i18n::active(),
        (roles, crate::core::moderation_tiktok::chat_rights()),
        crate::twitch::badge_changes(),
        (engine.moderator_bridge.raid_channels(), sources),
    ));
    (hash, has_sources)
}

/// One line for a frontend.
fn line_model(engine: &Rc<Engine>, line: &Line, youtube_tag: bool, can_reply: bool, show: &Show) -> Value {
    if line.welcome {
        return json!({"seq": line.seq, "platform": line.platform, "rule": line.text});
    }
    let mut model = serde_json::Map::new();
    let mut put = |key: &str, value: Value| {
        model.insert(key.to_owned(), value);
    };
    put("seq", line.seq.into());
    put("platform", line.platform.clone().into());
    if show.time && !line.time.is_empty() {
        put("time", line.time.clone().into());
    }
    if line.note {
        put("note", true.into());
        put("text", flat(&line.text).into());
        return Value::Object(model);
    }
    put("user", shown_name(line, youtube_tag).into());
    put("userId", line.user_id.clone().into());
    put("color", name_color(line).into());
    if !line.msg_id.is_empty() {
        put("msgId", line.msg_id.clone().into());
    }
    if show.badges > 0 {
        let list = badges(engine, line, show.badges);
        if !list.is_empty() {
            put("badges", list.into());
        }
    }
    if let Some(source) = &line.raid_source {
        let key = if line.tag == tr("chat.tag.first") {
            "chat.tag.first_raider"
        } else {
            "chat.tag.raider"
        };
        put("raidTag", tr(key).into());
        put("raidSource", source.as_ref().into());
        if let Some(channel) = engine.moderator_bridge.raid_channel(source) {
            put("raidChannel", channel.into());
        }
    }
    if let Some(source) = &line.source_channel {
        let mut ch = json!({
            "id": source.id,
            "name": source.name,
            "tip": trf("chat.shared_from", &[("channel", &source.name)]),
        });
        if !source.login.is_empty() {
            ch["login"] = source.login.clone().into();
        }
        if let Some(avatar) = source_avatar(engine, &line.platform, source) {
            ch["avatar"] = avatar.into();
        }
        put("sourceChannel", ch);
    }
    put("parts", parts(line).into());
    if !line.deleted && line.event.is_empty() {
        let links = super::links::cards(engine, &line.text, line.seq, show.read_links);
        if !links.is_empty() {
            put("links", links.into());
        }
    }
    if !line.gif.is_empty() {
        put("gif", line.gif.clone().into());
    }
    if line.deleted {
        put("deleted", true.into());
        if line.text != "message deleted" {
            put("original", flat(&line.text).into());
        }
    }
    if line.action {
        put("action", true.into());
    }
    // Ours, sent and waiting for the platform's own copy: drawn dimmed until it comes.
    if line.local {
        put("pending", true.into());
    }
    if let Some(reply) = &line.reply {
        put("reply", json!({"user": reply.user, "text": flat(&reply.text)}));
    }
    if !line.event.is_empty() {
        put("event", flat(&line.event).into());
        put("icon", line.icon.clone().into());
    }
    if line.cost > 0 {
        put("cost", line.cost.into());
    }
    for (key, value) in [
        ("picture", &line.picture),
        ("accent", &line.accent),
        ("tag", &line.tag),
        ("costIcon", &line.cost_icon),
    ] {
        if !value.is_empty() {
            put(key, value.clone().into());
        }
    }
    if line.huge {
        put("huge", true.into());
    }
    let acts = actions(line, can_reply);
    if !acts.is_empty() {
        put("acts", json!(acts));
    }
    Value::Object(model)
}

/// A line as overlay pages get it: what the Chat page draws of it, so the name's colour, the badges
/// and the emotes of every provider are already found. `text` is the message in plain words, `parts`
/// the same in pieces (`{t: text}` or `{e: name, u: picture, big}`), and `avatar` the picture of who
/// wrote it when the platform sent one.
pub fn overlay_line(engine: &Rc<Engine>, line: &Line, avatar: &str) -> Value {
    let youtube_tag = engine.config().window.chat_youtube_tag;
    let show = Show {
        read_links: false,
        time: true,
        badges: engine.config().window.badges_shown(),
    };
    let mut model = line_model(engine, line, youtube_tag, false, &show);
    if let Some(model) = model.as_object_mut() {
        model.remove("seq");
        model.remove("raidTag");
        model.remove("raidSource");
        model.remove("raidChannel");
        model.remove("acts");
        if let Some(ch) = model.get_mut("sourceChannel").and_then(Value::as_object_mut) {
            ch.remove("avatar");
        }
        model.insert("text".into(), flat(&line.text).into());
        for role in [
            ("broadcaster", line.broadcaster),
            ("moderator", line.moderator),
            ("vip", line.vip),
            ("subscriber", line.subscriber),
        ] {
            if role.1 {
                model.insert(role.0.into(), true.into());
            }
        }
        if !avatar.is_empty() {
            model.insert("avatar".into(), avatar.into());
        }
    }
    model
}

/// What the page shows of each line (the chat options).
struct Show {
    read_links: bool,
    time: bool,
    /// How many of each person's (0: none).
    badges: usize,
}

fn word_start(text: &str) -> usize {
    text.len() - text.rsplit(char::is_whitespace).next().unwrap_or_default().len()
}

fn emote_suggestions(
    candidates: impl IntoIterator<Item = (String, String)>,
    config: &crate::Config,
    platform: &str,
    query: &str,
) -> Vec<Value> {
    use std::cmp::Reverse;
    let query = query.to_lowercase();
    let mut best = Vec::with_capacity(9);
    for (name, url) in candidates {
        let folded = name.to_lowercase();
        if !folded.contains(&query) || best.iter().any(|(_, shown, _)| shown == &name) {
            continue;
        }
        let favorite = config.window.favorite_emotes.iter().any(|(fav, _)| fav == &name);
        let used = config
            .window
            .emote_use
            .iter()
            .filter(|used| used.name == name && (platform == "all" || used.platform == platform))
            .map(|used| u64::from(used.count))
            .sum::<u64>();
        let rank = (!favorite, Reverse(used), !folded.starts_with(&query), folded);
        let at = best.partition_point(|(key, _, _)| key <= &rank);
        if at < 8 {
            best.insert(at, (rank, name, url));
            best.truncate(8);
        }
    }
    best.into_iter()
        .map(|(_, name, url)| json!({"fill": name, "title": name, "url": url}))
        .collect()
}

fn suggest_emotes(engine: &Rc<Engine>, platform: &str, text: &str, cursor: usize, tab: bool) -> Option<Value> {
    if platform != "all" && !PLATFORMS.contains(&platform) {
        return None;
    }
    let end = text.char_indices().nth(cursor).map_or(text.len(), |(index, _)| index);
    let before = &text[..end];
    let start = word_start(before);
    let token = &before[start..];
    let query = if tab { token } else { token.strip_prefix(':')? };
    if query.chars().count() < 2
        || !query.chars().any(char::is_alphabetic)
        || !query.chars().all(|ch| ch.is_alphanumeric() || ch == '_')
    {
        return None;
    }
    let config = engine.config();
    crate::emotes::load_local(&config);
    let platforms: &[&str] = if platform == "all" {
        &PLATFORMS
    } else {
        std::slice::from_ref(&platform)
    };
    let candidates = platforms
        .iter()
        .filter(|target| platform != "all" || engine.chat_connected(target) && crate::engine::can_send(&config, target))
        .flat_map(|platform| {
            let [broadcaster, bot] = super::accounts::account_names(&config, platform);
            let broadcaster =
                broadcaster.is_some() && !uses_bot(engine, platform, broadcaster.is_some(), bot.is_some());
            crate::emotes::completion_candidates(platform, broadcaster, query)
        });
    let rows = emote_suggestions(candidates, &config, platform, query);
    let suffix = text[end..].split(char::is_whitespace).next().unwrap_or_default();
    Some(
        json!({"emote": true, "tab": tab, "start": before[..start].chars().count(),
        "end": before.chars().count() + suffix.chars().count(), "rows": rows,
        "header": tr("chat.emote_suggestions").to_uppercase()}),
    )
}

/// The list that opens above a chat box: Twitch's and Kick's chat commands while a `/` is typed, and the
/// names of who chatted while an `@` is. `start` is where the word being typed begins (in characters), so
/// a pick replaces it; `more` means typing goes on after the pick.
pub fn suggest(users: &[String], platform: &str, text: &str, cursor: usize, commercials: bool) -> Value {
    let end = text.char_indices().nth(cursor).map_or(text.len(), |(index, _)| index);
    let before = &text[..end];
    let start = word_start(before);
    let token = &before[start..];
    let mention = token.starts_with('@');
    let rows: Vec<Value> = if let Some(prefix) = token.strip_prefix('@') {
        let prefix = prefix.to_lowercase();
        users
            .iter()
            .map(|name| name.trim_start_matches('@'))
            .filter(|name| !name.is_empty() && name.to_lowercase().starts_with(&prefix))
            .take(7)
            .map(|name| json!({"fill": format!("@{name}"), "title": format!("@{name}"), "args": "", "about": tr("chat.mention_hint"), "more": true}))
            .collect()
    } else {
        crate::slash::suggestions(text, platform, commercials)
            .into_iter()
            .take(7)
            .map(|row| json!({"fill": row.fill, "title": row.title, "args": row.args, "about": tr(row.about), "more": row.more}))
            .collect()
    };
    json!({"mention": mention, "start": before[..start].chars().count(), "rows": rows,
        "header": tr(if mention { "chat.mention_header" } else { "slash.header" }).to_uppercase()})
}

/// The names of the accounts logged in, lower case: what an `@name` is checked against to be a mention of us.
pub fn my_names(config: &crate::Config) -> Vec<String> {
    let mut names: Vec<String> = [
        config
            .twitch
            .broadcaster
            .as_ref()
            .map(|a| [a.login.clone(), a.display_name.clone()]),
        config
            .twitch
            .bot
            .as_ref()
            .map(|a| [a.login.clone(), a.display_name.clone()]),
        config
            .youtube
            .broadcaster
            .as_ref()
            .map(|a| [a.name.clone(), String::new()]),
        config.youtube.bot.as_ref().map(|a| [a.name.clone(), String::new()]),
        config
            .kick
            .broadcaster
            .as_ref()
            .map(|a| [a.username.clone(), String::new()]),
        config.kick.bot.as_ref().map(|a| [a.username.clone(), String::new()]),
    ]
    .into_iter()
    .flatten()
    .flatten()
    .map(|name| name.trim().trim_start_matches('@').to_lowercase())
    .filter(|name| !name.is_empty())
    .collect();
    names.sort();
    names.dedup();
    names
}

/// What the chat shows: "all" (every chat together), "side" (a column each) or one platform's id. The
/// saved choice may be a word an older version saved (in its language); a platform that is not there falls back to all.
fn view(config: &crate::Config, present: &[&str]) -> String {
    let saved = config.window.chat_view.as_str();
    let id = if saved.is_empty() || saved == tr("chat.view_all") {
        "all"
    } else if saved == "side" || saved == tr("chat.view_side_by_side") {
        "side"
    } else if let Some(id) = PLATFORMS.iter().find(|id| **id == saved || platform_name(id) == saved) {
        id
    } else {
        "all"
    };
    if PLATFORMS.contains(&id) && !present.contains(&id) {
        return "all".into();
    }
    id.into()
}

/// The platforms' bar: who is connected, who we can send to, their viewers. A peek (an assistant's read)
/// looks up no picture.
fn platforms(
    engine: &Rc<Engine>,
    config: &crate::Config,
    viewers: [Option<u64>; 4],
    peek: bool,
) -> (Vec<Value>, [Value; 4], [String; 4]) {
    let hidden = &config.window.chat_hidden;
    let mut rooms: [Value; 4] = std::array::from_fn(|_| Value::Null);
    let mut pictures: [String; 4] = std::array::from_fn(|_| String::new());
    let list = PLATFORMS
        .iter()
        .enumerate()
        .map(|(at, &platform)| {
            let connected = engine.chat_connected(platform);
            let sends = crate::engine::can_send(config, platform);
            let (mut sender, senders) = sender(engine, config, platform);
            if platform == "tiktok" || sender["name"].is_string() {
                let pic = super::accounts::account_picture_with(engine, platform, sender["role"] == "bot", peek);
                pictures[at] = pic.clone();
                sender["picture"] = pic.into();
            }
            let room = super::accounts::room_with(engine, platform, peek);
            rooms[at] = room.clone();
            let visible = connected && !hidden.iter().any(|shown| shown == platform);
            let mode_items = if visible {
                platform_mode_items(engine, platform)
            } else {
                Vec::new()
            };
            let (mode_text, mode_icon) = mode_summary(&mode_items).unwrap_or_default();
            let can_moderate_modes =
                visible && platform == "twitch" && crate::roles::get("twitch").0.moderates();
            let mode_state = can_moderate_modes.then(|| {
                let m = engine.chat_modes()[0].unwrap_or_default();
                json!({
                    "shield": m.shield_mode,
                    "emote": m.emote_only,
                    "slow": m.slow_seconds,
                    "follower": m.follower_minutes,
                    "subscriber": m.subscriber_only,
                    "unique": m.unique_chat,
                    "delay": m.delay_seconds,
                })
            });
            let items_json: Vec<Value> = mode_items
                .iter()
                .map(|item| {
                    let mut entry = json!({
                        "id": item.id,
                        "icon": item.icon,
                        "label": item.label,
                    });
                    if let Some(value) = item.value {
                        entry["value"] = value.into();
                    }
                    if can_moderate_modes && !matches!(item.id, "slow" | "follower" | "delay") {
                        entry["disableTip"] =
                            trf("chat.modes_disable_tip", &[("mode", &item.label)]).into();
                    }
                    entry
                })
                .collect();
            let mut plat = json!({
                "sender": sender, "senders": senders, "room": room,
                "id": platform, "name": platform_name(platform), "connected": connected, "send": sends && connected,
                "present": (connected || engine.chat_has(platform)) && !hidden.iter().any(|shown| shown == platform),
                "shown": !hidden.iter().any(|shown| shown == platform),
                "viewers": viewers[at].map(compact_viewers),
                "ended": engine.chat_stream_ended(platform),
                "asBroadcaster": engine.sends_as_broadcaster(platform),
                "modes": mode_text,
                "modeIcon": mode_icon,
                "modeItems": items_json,
                "canModerateModes": can_moderate_modes,
                "tip": if sends { String::new() } else if platform == "tiktok" { tr("chat.tiktok_read_only_tip").to_owned() } else { trf("chat.nobody_logged_in_tip", &[("platform", platform_name(platform))]) },
            });
            if let Some(state) = mode_state {
                plat["modeState"] = state;
            }
            plat
        })
        .collect();
    (list, rooms, pictures)
}

fn uses_bot(engine: &Rc<Engine>, platform: &str, broadcaster: bool, bot: bool) -> bool {
    if engine.sends_as_broadcaster(platform) {
        !broadcaster && bot
    } else {
        bot || !broadcaster
    }
}

/// Who the chat sends as on `platform`: the current account (name and role) and the ones to pick from.
/// A platform with both a broadcaster and a bot sends as the one picked in the chat; with one, as it.
/// TikTok sends as whoever is logged in to the browser, with nothing to pick.
fn sender(engine: &Rc<Engine>, config: &crate::Config, platform: &str) -> (Value, Vec<Value>) {
    if platform == "tiktok" {
        let user = engine.tiktok_bridge.user();
        let ready = engine.tiktok_bridge.ready() && !user.is_empty();
        let tip = if ready {
            trf("chat.tiktok_sending_as_tip", &[("name", &user)])
        } else {
            String::new()
        };
        return (
            json!({"name": ready.then_some(user), "role": "", "tip": tip}),
            Vec::new(),
        );
    }
    let [broadcaster, bot] = super::accounts::account_names(config, platform);
    let use_bot = uses_bot(engine, platform, broadcaster.is_some(), bot.is_some());
    let role = if use_bot { "bot" } else { "broadcaster" };
    let account = if use_bot { bot.clone() } else { broadcaster.clone() };
    let choices = [
        ("broadcaster", tr("chat.role_broadcaster"), broadcaster),
        ("bot", tr("chat.role_bot"), bot),
    ]
    .into_iter()
    .map(|(id, label, name)| json!({"role": id, "label": label, "name": name, "current": id == role && name.is_some()}))
    .collect();
    let tip = match &account {
        Some(who) => trf(
            "chat.sending_as_tip",
            &[
                ("platform", platform_name(platform)),
                ("name", who),
                (
                    "role",
                    if use_bot {
                        tr("chat.role_bot")
                    } else {
                        tr("chat.role_broadcaster")
                    },
                ),
            ],
        ),
        None => trf("chat.nobody_logged_in_tip", &[("platform", platform_name(platform))]),
    };
    (
        json!({"name": account, "role": if account.is_some() { role } else { "" }, "tip": tip}),
        choices,
    )
}

/// One active chat restriction shown on the modes strip.
struct ModeItem {
    id: &'static str,
    icon: &'static str,
    label: String,
    value: Option<u64>,
}

/// Format follower-only duration in minutes as a compact label (`10m`, `1h`, `1d`, `1w`).
fn follower_duration(minutes: u64) -> String {
    if minutes == 0 {
        return String::new();
    }
    if minutes.is_multiple_of(10_080) {
        format!("{}w", minutes / 10_080)
    } else if minutes.is_multiple_of(1_440) {
        format!("{}d", minutes / 1_440)
    } else if minutes.is_multiple_of(60) {
        format!("{}h", minutes / 60)
    } else {
        format!("{minutes}m")
    }
}

/// Structured active chat restrictions for a single platform.
fn platform_mode_items(engine: &Rc<Engine>, platform: &str) -> Vec<ModeItem> {
    let Some(modes) = (match platform {
        "twitch" => engine.chat_modes()[0],
        "kick" => engine.chat_modes()[1],
        _ => None,
    }) else {
        return Vec::new();
    };
    let mut items = Vec::new();
    if modes.shield_mode {
        items.push(ModeItem {
            id: "shield",
            icon: "shield",
            label: tr("chat.shield_mode").to_string(),
            value: None,
        });
    }
    if modes.emote_only {
        items.push(ModeItem {
            id: "emote",
            icon: "smile",
            label: tr("chat.emote_only").to_string(),
            value: None,
        });
    }
    if let Some(seconds) = modes.slow_seconds {
        items.push(ModeItem {
            id: "slow",
            icon: "timer",
            label: if seconds > 0 {
                trf("chat.slow_mode_seconds", &[("seconds", &seconds.to_string())])
            } else {
                tr("chat.slow_mode").to_string()
            },
            value: Some(seconds),
        });
    }
    if let Some(minutes) = modes.follower_minutes {
        let dur = follower_duration(minutes);
        items.push(ModeItem {
            id: "follower",
            icon: "heart",
            label: if dur.is_empty() {
                tr("chat.follower_only").to_string()
            } else {
                trf("chat.follower_only_duration", &[("duration", &dur)])
            },
            value: Some(minutes),
        });
    }
    if modes.subscriber_only {
        items.push(ModeItem {
            id: "subscriber",
            icon: "star",
            label: tr("chat.subscriber_only").to_string(),
            value: None,
        });
    }
    if modes.unique_chat {
        items.push(ModeItem {
            id: "unique",
            icon: "filter",
            label: tr("chat.unique_chat").to_string(),
            value: None,
        });
    }
    if let Some(seconds) = modes.delay_seconds {
        items.push(ModeItem {
            id: "delay",
            icon: "hourglass",
            label: if seconds > 0 {
                trf("chat.delay_seconds", &[("seconds", &seconds.to_string())])
            } else {
                tr("chat.delay").to_string()
            },
            value: Some(seconds),
        });
    }
    items
}

fn mode_summary(items: &[ModeItem]) -> Option<(String, &'static str)> {
    if items.is_empty() {
        return None;
    }
    let icon = if items.len() == 1 { items[0].icon } else { "info" };
    let label = items
        .iter()
        .map(|item| item.label.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    Some((label, icon))
}

/// The chat modes worth telling the reader about, derived from the already-built platform list.
fn modes_from(list: &[Value]) -> Vec<String> {
    list.iter()
        .filter(|platform| matches!(platform["id"].as_str(), Some("twitch" | "kick")))
        .filter_map(|platform| {
            let label = platform["modes"].as_str().filter(|s| !s.is_empty())?;
            Some(format!("{}: {label}", platform["name"].as_str().unwrap_or_default()))
        })
        .collect()
}

fn texts() -> Value {
    let mut texts = json!({
        "show": tr("chat.show"), "hint": tr("chat.hint"), "messageAll": tr("chat.message_all_btn").trim(),
        "messageAllTip": tr("chat.message_all_tooltip"), "options": tr("chat.options"), "clear": tr("btn.clear"),
        "empty": tr("chat.no_connection"), "emptyHelp": tr("chat.connect_help"), "accounts": tr("nav.page.accounts"),
        "sendPlaceholder": tr("chat.send_placeholder"), "send": tr("chat.send_btn_tooltip"),
        "sendTo": tr("chat.send_to"), "all": tr("chat.view_all"), "side": tr("chat.view_side_by_side"), "viewLabel": tr("chat.view_label"), "viewers": tr("chat.viewers"),
        "unavailable": tr("chat.viewers_unavailable"), "off": tr("chat.sending_disabled"),
        "reply": tr("chat.act_reply"), "copy": tr("chat.act_copy"), "pin": tr("chat.act_pin"), "unpin": tr("chat.act_unpin"),
        "delete": tr("chat.act_delete_message"), "timeout": tr("chat.act_timeout"), "ban": tr("chat.act_ban"),
        "userInfo": tr("chat.user_info"), "newMessages": tr("chat.new_message"), "newMany": tr("chat.new_messages"),
        "dontReply": tr("chat.dont_reply_tooltip"), "live": tr("chat.live_below"),
        "timeouts": [[60, tr("chat.timeout_1m")], [600, tr("chat.timeout_10m")], [3600, tr("chat.timeout_1h")], [86_400, tr("chat.timeout_1d")], [604_800, tr("chat.timeout_1w")]],
        "pins": [[30, tr("chat.pin_30s")], [60, tr("chat.pin_1m")], [120, tr("chat.pin_2m")], [300, tr("chat.pin_5m")], [600, tr("chat.pin_10m")], [1800, tr("chat.pin_30m")], [0, tr("chat.pin_stream_ends")]],
        "emoteTip": tr("chat.emote_btn_tooltip"), "emoteSearch": tr("chat.search_emotes"), "emotes": tr("emotes.emoji"),
        "senderTitle": tr("chat.acct_win_title"), "senderNote": tr("chat.acct_note"), "manageAccounts": tr("chat.manage_accounts"),
        "notLoggedIn": tr("accounts.not_logged_in"),
        "historyOff": tr("chat.history_disabled_title"), "historyOffAbout": tr("chat.history_disabled_desc"),
    });
    // TikTok's own words and choices for a timeout (a mute) and a ban (a block).
    texts["timeoutsTiktok"] = crate::core::moderation_tiktok::mute_choices();
    texts["mute"] = tr("chat.act_mute").into();
    texts["block"] = tr("chat.act_block").into();
    // Kept out of the macro above, which is at its size limit.
    for (key, text) in [
        ("browserModeration", tr("chat.browser_moderation")),
        ("paused", tr("chat.paused_new")),
        ("disconnected", tr("chat.disconnected")),
        ("reconnect", tr("chat.reconnect")),
        ("hideChat", tr("chat.hide_chat")),
        ("poll", tr("chat.poll")),
        ("prediction", tr("chat.prediction")),
        ("pollLocked", tr("chat.poll_locked")),
        ("pollEnded", tr("chat.poll_ended")),
        ("pinDuration", tr("chat.pin_change_duration")),
        ("checkAtLeastOne", tr("chat.check_at_least_one")),
        ("fallback", tr("chat.fallback_account")),
        ("sendAs", tr("chat.send_as")),
        ("enableHistory", tr("chat.enable_history")),
        ("historyUnavailable", tr("settings.chat.keep_history.memory_saver")),
        ("modesManage", tr("chat.modes_manage")),
        ("modesOff", tr("chat.modes_off")),
        ("modesAnyFollower", tr("chat.modes_any_follower")),
        ("modeShield", tr("chat.shield_mode")),
        ("modeEmote", tr("chat.emote_only")),
        ("modeSlow", tr("chat.slow_mode")),
        ("modeFollower", tr("chat.follower_only")),
        ("modeSubscriber", tr("chat.subscriber_only")),
        ("modeUnique", tr("chat.unique_chat")),
        ("modeDelay", tr("chat.delay")),
    ] {
        texts[key] = text.into();
    }
    texts["slowPresets"] = json!([[5, "5s"], [10, "10s"], [30, "30s"], [60, "60s"], [120, "120s"]]);
    texts["followerPresets"] = json!([
        [0, tr("chat.modes_any_follower")],
        [10, "10m"],
        [30, "30m"],
        [60, "1h"],
        [1_440, "1d"],
        [10_080, "1w"]
    ]);
    texts["delayPresets"] = json!([[2, "2s"], [4, "4s"], [6, "6s"]]);
    texts
}

fn platform_configured(config: &crate::Config, idx: usize, tiktok_user: &str, peek: bool) -> bool {
    match idx {
        0 => {
            !config.twitch.channel.trim().is_empty()
                || config.twitch.broadcaster.is_some()
                || config.twitch.bot.is_some()
        }
        1 => {
            !config.youtube.channel_id.trim().is_empty()
                || config.youtube.broadcaster.is_some()
                || config.youtube.bot.is_some()
        }
        2 => !config.kick.channel.trim().is_empty() || config.kick.broadcaster.is_some() || config.kick.bot.is_some(),
        _ => !peek || !config.tiktok.channel.trim().is_empty() || !tiktok_user.is_empty(),
    }
}

fn avatars_unchanged(engine: &Rc<Engine>, config: &crate::Config, cache: &ReadCache, peek: bool) -> bool {
    for (idx, &platform) in PLATFORMS.iter().enumerate() {
        if !cache.configured[idx] {
            continue;
        }
        if super::accounts::room_with(engine, platform, peek) != cache.rooms[idx] {
            return false;
        }
        if !peek {
            let role = if platform == "tiktok" {
                Some(false)
            } else {
                let [broadcaster, bot] = super::accounts::account_names(config, platform);
                let use_bot = uses_bot(engine, platform, broadcaster.is_some(), bot.is_some());
                (if use_bot { bot.is_some() } else { broadcaster.is_some() }).then_some(use_bot)
            };
            let pic = role
                .map(|bot| super::accounts::account_picture_with(engine, platform, bot, false))
                .unwrap_or_default();
            if pic != cache.pictures[idx] {
                return false;
            }
        }
    }
    true
}

/// The page: the platforms and the lines newer than the frontend's `seq` (or all of them).
///
/// A request carries `gen` and `seq` (where the frontend is), `have` (how many lines it holds, to
/// notice a line that left the log without a reset), `look` (what they were drawn with), and `page` and
/// `words` (the rest of the page and its texts, as it last got them: the same ones aren't sent again).
///
/// What is kept from the last read (`ReadCache`) may never change an answer: in tests each one is made again without
/// it and compared.
pub fn read(engine: &Rc<Engine>, request: &Value) -> Result<Value, String> {
    let answer = read_page(engine, request);
    // Pins and polls count down, and nothing is kept while there are any.
    #[cfg(test)]
    if engine.chat_pins().is_empty() && engine.chat_polls().is_empty() {
        let kept = READ_CACHE.take();
        assert_eq!(answer, read_page(engine, request), "an answer from what was kept");
        if kept.is_some() {
            READ_CACHE.set(kept);
        }
    }
    answer
}

fn read_page(engine: &Rc<Engine>, request: &Value) -> Result<Value, String> {
    let config = engine.config();
    let window = &config.window;
    let peek = request["peek"] == true;
    let cleared = CLEARED.get();
    let head = engine.chat_last_seq();
    let asked = request.get("seq").and_then(Value::as_u64).filter(|seq| *seq <= head);
    let client_gen = request.get("gen").and_then(Value::as_u64).unwrap_or(0);
    let req_trimmed = request.get("trimmed").and_then(Value::as_u64);
    let req_have = request.get("have").and_then(Value::as_u64).unwrap_or(0) as usize;
    let req_look = request.get("look").and_then(Value::as_u64);
    let req_words = request.get("words").and_then(Value::as_u64);
    let req_page = request.get("page").and_then(Value::as_u64);

    let locale = crate::i18n::active();
    let memory_saver = crate::memory_saver();
    let roles = PLATFORMS.map(|platform| {
        let (role, me) = crate::roles::get(platform);
        (role as u8, me)
    });
    let viewers_raw = engine.chat_viewers();
    let bridge_feeds = [
        engine.moderator_bridge.feed("twitch"),
        engine.moderator_bridge.feed("youtube"),
    ];
    let pins_raw = engine.chat_pins();
    let polls_raw = engine.chat_polls();
    let no_dynamic = pins_raw.is_empty()
        && polls_raw.is_empty()
        && engine.held().is_empty()
        && engine.moderator_bridge.held().is_empty()
        && engine.moderator_bridge.raid_channels().is_empty();
    let look_stamp = LookStamp {
        links_rev: super::links::revision(),
        emotes_rev: crate::emotes::REV.load(std::sync::atomic::Ordering::Relaxed),
        locale,
        memory_saver,
        roles,
        tiktok_rights: crate::core::moderation_tiktok::chat_rights(),
        badge_changes: crate::twitch::badge_changes(),
    };
    let page_stamp = PageStamp {
        peek,
        connected: PLATFORMS.map(|platform| engine.chat_connected(platform)),
        has: PLATFORMS.map(|platform| engine.chat_has(platform)),
        ended: PLATFORMS.map(|platform| engine.chat_stream_ended(platform)),
        as_broadcaster: PLATFORMS.map(|platform| engine.sends_as_broadcaster(platform)),
        viewers: viewers_raw,
        modes: engine.chat_modes(),
        bridge_feeds,
        tiktok_ready: engine.tiktok_bridge.ready(),
        tiktok_user: engine.tiktok_bridge.user(),
        tiktok_avatar: engine.tiktok_bridge.avatar(),
    };

    let (mut cached_look, mut cached_page, mut skip_emotes_load, mut fast_answer) = (None, None, false, None);
    READ_CACHE.with_borrow_mut(|slot| {
        let Some(cache) = slot.as_mut() else {
            return;
        };
        if cache.engine.strong_count() == 0
            || !std::ptr::eq(cache.engine.as_ptr(), Rc::as_ptr(engine))
            || cache.config_rx.has_changed().unwrap_or(true)
        {
            return;
        }
        skip_emotes_load = cache.emotes_checked.elapsed() < EMOTES_RECHECK;
        if !no_dynamic {
            return;
        }
        if !cache.has_sources && cache.look_stamp == look_stamp {
            cached_look = Some(cache.look);
        }
        if cache.look_stamp.locale == locale
            && cache.look_stamp.memory_saver == memory_saver
            && cache.look_stamp.roles[0].0 == look_stamp.roles[0].0
            && cache.page_stamp == page_stamp
            && avatars_unchanged(engine, &config, cache, peek)
        {
            cached_page = Some((cache.words, cache.page_print));
        }
        if cached_look.is_some()
            && cached_page.is_some()
            && asked == Some(head)
            && head == cache.log_head
            && client_gen == cache.log_gen
            && cleared == cache.cleared
            && req_trimmed == Some(cache.log_trimmed)
            && req_have == cache.kept_count
            && req_look == Some(cache.look)
            && req_words == Some(cache.words)
            && req_page == Some(cache.page_print)
        {
            let (generation, reset_sync, lines) = engine.chat_sync(client_gen, head.max(cleared));
            let (trimmed, gone) = engine.chat_trimmed(req_trimmed);
            if !reset_sync
                && generation == cache.log_gen
                && lines.is_empty()
                && trimmed == cache.log_trimmed
                && gone.as_ref().is_some_and(Vec::is_empty)
            {
                if !skip_emotes_load {
                    crate::emotes::load_local(&config);
                    cache.emotes_checked = Instant::now();
                }
                fast_answer = Some(json!({
                    "domain": "chat",
                    "chat": {
                        "gen": generation, "reset": false, "look": cache.look, "seq": head, "lines": [],
                        "trimmed": trimmed, "gone": [], "words": cache.words, "page": cache.page_print,
                    }
                }));
            }
        }
    });
    if let Some(answer) = fast_answer {
        return Ok(answer);
    }

    if !skip_emotes_load {
        crate::emotes::load_local(&config);
    }
    let hidden_ids: Vec<&str> = window.chat_hidden.iter().map(String::as_str).collect();
    let (generation, mut reset, mut lines) = engine.chat_sync(client_gen, asked.unwrap_or(0).max(cleared));
    let (look, has_sources) = match cached_look {
        Some(cached) if !reset && lines.iter().all(|line| line.source_channel.is_none()) => (cached, false),
        _ => look_with(engine, &config, &look_stamp.roles),
    };
    let upto = asked.unwrap_or(0);
    let (trimmed, gone) = engine.chat_trimmed(req_trimmed);
    let gone: Option<Vec<u64>> = gone.map(|gone| {
        gone.into_iter()
            .filter(|(seq, platform)| {
                *seq <= upto && *seq > cleared && platform.is_none_or(|platform| !hidden_ids.contains(&platform))
            })
            .map(|(seq, _)| seq)
            .collect()
    });
    let mut kept_count_for_cache = None;
    if !reset && asked.is_some() {
        let held = engine.chat_count(cleared, upto, &hidden_ids);
        reset = req_have.saturating_sub(gone.as_ref().map_or(0, Vec::len)) != held || req_look != Some(look);
        if !reset && upto == head {
            kept_count_for_cache = Some(held);
        }
    }
    if asked.is_none() {
        reset = true;
    }
    if reset && head > 0 {
        lines = engine.chat_sync(u64::MAX, 0).2;
    }
    let visible_count = lines
        .iter()
        .filter(|line| line.seq > cleared && !hidden_ids.contains(&line.platform.as_str()))
        .count();
    let first_kept = visible_count.saturating_sub(MOST);
    let show = Show {
        read_links: true,
        time: !window.chat_no_time,
        badges: window.badges_shown(),
    };
    let can_reply = window.chat.save_history && !memory_saver;
    let youtube_tag = window.chat_youtube_tag;
    let models: Vec<Value> = lines
        .iter()
        .filter(|line| line.seq > cleared && !hidden_ids.contains(&line.platform.as_str()))
        .skip(first_kept)
        .map(|line| line_model(engine, line, youtube_tag, can_reply, &show))
        .collect();
    let last = models
        .last()
        .and_then(|line| line["seq"].as_u64())
        .unwrap_or(asked.unwrap_or(0));
    let kept_count = kept_count_for_cache.unwrap_or_else(|| {
        if reset {
            visible_count.min(MOST)
        } else {
            engine.chat_count(cleared, head, &hidden_ids)
        }
    });

    if let Some((words, print)) = cached_page {
        if req_words == Some(words) && req_page == Some(print) {
            READ_CACHE.with_borrow_mut(|slot| {
                if let Some(cache) = slot.as_mut() {
                    cache.cleared = cleared;
                    cache.log_gen = generation;
                    cache.log_head = head;
                    cache.log_trimmed = trimmed;
                    cache.has_sources = has_sources;
                    cache.look = look;
                    cache.kept_count = kept_count;
                    if !skip_emotes_load {
                        cache.emotes_checked = Instant::now();
                    }
                }
            });
            return Ok(json!({
                "domain": "chat",
                "chat": {
                    "gen": generation, "reset": reset, "look": look, "seq": last.max(asked.unwrap_or(0)), "lines": models,
                    "trimmed": trimmed, "gone": if reset { Vec::new() } else { gone.unwrap_or_default() },
                    "words": words, "page": print,
                }
            }));
        }
    }

    let (list, rooms, pictures) = platforms(engine, &config, viewers_raw, peek);
    let connected = list
        .iter()
        .any(|platform| platform["present"] == true && platform["connected"] == true);
    let history_off = !window.chat.save_history || memory_saver;
    let words = super::protocol::fingerprint(&(locale, config.workspace.is_automation(), connected && history_off));
    let texts = (req_words != Some(words)).then(|| {
        let mut texts = texts();
        if config.workspace.is_automation() {
            texts["quickConfigure"] = tr("nav.page.quick_configure").into();
        }
        if connected && history_off {
            texts["empty"] = tr("chat.history_disabled_title").into();
        }
        texts
    });
    let now_ms = crate::fmt::now_ms();
    let twitch_mods = crate::roles::get("twitch").0.moderates();
    let pins: Vec<Value> = pins_raw
        .iter()
        .filter(|pin| pin.live(now_ms) && !hidden_ids.contains(&pin.platform.as_str()))
        .map(|pin| {
            let when = match pin.until {
                Some(u) => trf("chat.pin_left", &[("time", &left_clock(u.saturating_sub(now_ms)))]),
                None if pin.platform == "youtube" => tr("chat.pin_until_unpinned").to_string(),
                None => tr("chat.pin_until_end").to_string(),
            };
            let can_unpin = pin.platform == "twitch" && !pin.msg_id.is_empty() && twitch_mods;
            json!({
                "platform": pin.platform,
                "msgId": pin.msg_id,
                "user": pin.user,
                "text": flat(&pin.text),
                "by": if pin.by.is_empty() { tr("chat.pinned").to_string() } else { trf("chat.pinned_by", &[("user", &pin.by)]) },
                "when": when,
                "until": pin.until,
                "canUnpin": can_unpin,
            })
        })
        .collect();
    let polls: Vec<Value> = polls_raw
        .iter()
        .filter(|poll| !hidden_ids.contains(&poll.platform.as_str()))
        .map(|poll| {
            let total: u64 = poll.choices.iter().map(|c| c.1).sum();
            let best = poll.choices.iter().map(|c| c.1).max().unwrap_or(0);
            let choices: Vec<Value> = poll
                .choices
                .iter()
                .map(|(label, count)| {
                    let share = if total == 0 { 0.0 } else { *count as f64 / total as f64 };
                    json!({
                        "label": label,
                        "count": count,
                        "share": share,
                        "best": *count == best && best > 0,
                    })
                })
                .collect();
            let when = match (poll.over, poll.ends) {
                (Some(_), _) if poll.prediction => tr("chat.poll_locked").to_string(),
                (Some(_), _) => tr("chat.poll_ended").to_string(),
                (None, Some(ends)) => trf("chat.pin_left", &[("time", &left_clock(ends.saturating_sub(now_ms)))]),
                _ => String::new(),
            };
            json!({
                "platform": poll.platform,
                "id": poll.id,
                "title": poll.title,
                "prediction": poll.prediction,
                "choices": choices,
                "total": total,
                "when": when,
                "over": poll.over.is_some(),
            })
        })
        .collect();
    let mut held = if hidden_ids.contains(&"twitch") {
        Vec::new()
    } else {
        held_of(engine)
    };
    if !hidden_ids.contains(&"youtube") {
        let no_yt = config.youtube.broadcaster.is_none();
        held.extend(engine.moderator_bridge.held().into_iter().map(|mut message| {
            message["title"] = tr("chat.browser_youtube_held").into();
            message["allow"] = tr("chat.held_approve").into();
            message["deny"] = tr("chat.held_ban").into();
            message["cannotBan"] = (no_yt || message["userId"] == "").into();
            message
        }));
    }
    let any_viewers = viewers_raw.iter().any(|v| v.is_some());
    let sum_viewers: u64 = viewers_raw.iter().flatten().copied().sum();
    let total_viewers = any_viewers.then(|| compact_viewers(sum_viewers));
    let viewers_breakdown: Vec<(String, String)> = viewers_raw
        .iter()
        .enumerate()
        .filter_map(|(idx, &count)| count.map(|c| (platform_name(PLATFORMS[idx]).to_string(), compact_viewers(c))))
        .collect();
    let modes = modes_from(&list);
    let mut chat = json!({
        "gen": generation, "reset": reset, "look": look, "seq": last.max(asked.unwrap_or(0)), "lines": models,
        "trimmed": trimmed, "gone": if reset { Vec::new() } else { gone.unwrap_or_default() },
        "words": words,
    });
    if let Some(texts) = texts {
        chat["texts"] = texts;
    }
    let mut page = json!({
        "platforms": list, "connected": connected, "history": window.chat.save_history && !memory_saver,
        "historyDisabled": history_off,
        "canEnableHistory": !memory_saver,
        "browserModerationEnabled": !config.moderator_bridge_token.is_empty(),
        "browserFeeds": {"twitch": bridge_feeds[0], "youtube": bridge_feeds[1]},
        "quickActions": {"global": quick_actions(&config, QUICK_SCOPES[0]), "message": quick_actions(&config, QUICK_SCOPES[2]), "event": quick_actions(&config, QUICK_SCOPES[3])},
        "pins": pins, "polls": polls, "held": held, "totalViewers": total_viewers, "viewersBreakdown": viewers_breakdown,
        "modes": modes, "fadeIn": window.chat.fade_in, "stillEmotes": window.chat_still_emotes, "hoverPause": !window.chat_no_hover_pause, "me": my_names(&config),
        "view": view(&config, &list.iter().filter(|platform| platform["present"] == true).filter_map(|platform| platform["id"].as_str()).collect::<Vec<_>>()),
    });
    let print = super::protocol::fingerprint(&page);
    if no_dynamic {
        let configured = std::array::from_fn(|idx| platform_configured(&config, idx, &page_stamp.tiktok_user, peek));
        READ_CACHE.with_borrow_mut(|slot| {
            *slot = Some(ReadCache {
                engine: Rc::downgrade(engine),
                config_rx: engine.subscribe(),
                emotes_checked: Instant::now(),
                cleared,
                log_gen: generation,
                log_head: head,
                log_trimmed: trimmed,
                has_sources,
                look_stamp,
                page_stamp,
                configured,
                rooms,
                pictures,
                kept_count,
                look,
                words,
                page_print: print,
            });
        });
    }
    chat["page"] = print.into();
    if req_page != Some(print) {
        if let (Some(chat), Some(page)) = (chat.as_object_mut(), page.as_object_mut()) {
            chat.append(page);
        }
    }
    Ok(json!({"domain": "chat", "chat": chat}))
}

/// Which line a request means: by its `seq`.
/// The line a request is about: one in the chat (`seq`), or a person of the Community (`platform` and
/// `userId`), who stands for their latest line, or for what the Community knows of them.
fn line_of(engine: &Rc<Engine>, request: &Value) -> Result<Line, String> {
    let platform = request["platform"].as_str().filter(|p| !p.is_empty());
    if let Some(platform) = platform.filter(|p| !PLATFORMS.contains(p)) {
        return Err(format!("unknown platform {platform}"));
    }
    if let Some(seq) = request["seq"].as_u64() {
        return engine
            .chat_line(seq)
            .filter(|line| platform.is_none_or(|p| p == line.platform))
            .ok_or_else(|| "that line has left the chat".to_owned());
    }
    if let Some(msg_id) = request["msgId"].as_str().filter(|m| !m.is_empty()) {
        let platform = platform.ok_or("platform: the message's platform")?;
        return Ok(Line {
            platform: platform.to_owned(),
            msg_id: msg_id.to_owned(),
            ..Default::default()
        });
    }
    if let Some(user) = request["user"]
        .as_str()
        .filter(|u| !u.is_empty() && request["userId"].is_null())
    {
        let username = user.trim().trim_start_matches('@');
        let folded = username.to_lowercase();
        let (_, _, lines) = engine.chat_sync(u64::MAX, 0);
        if let Some(l) = lines.into_iter().rev().find(|l| {
            (platform.is_none() || platform == Some(l.platform.as_str()))
                && (l.user_id == username
                    || l.handle
                        .as_deref()
                        .is_some_and(|handle| handle.trim_start_matches('@').to_lowercase() == folded)
                    || l.user.trim_start_matches('@').to_lowercase() == folded)
        }) {
            return Ok(l);
        }
        for p in PLATFORMS {
            if platform.is_none() || platform == Some(p) {
                if let Some(comm) = engine.community_user(p, username) {
                    let user_id = comm.get("id").and_then(Value::as_str).unwrap_or(username);
                    let (_, _, lines) = engine.chatter_sync(p, user_id, u64::MAX, 0);
                    let mut line = lines.last().cloned().unwrap_or_default();
                    line.platform = (*p).to_owned();
                    line.user_id = user_id.to_owned();
                    line.user = comm
                        .get("display")
                        .and_then(Value::as_str)
                        .unwrap_or(username)
                        .to_owned();
                    line.msg_id.clear();
                    return Ok(line);
                }
            }
        }
        let plat = platform.unwrap_or("twitch");
        return Ok(Line {
            platform: plat.to_owned(),
            user_id: username.to_owned(),
            user: username.to_owned(),
            ..Default::default()
        });
    }
    let platform = request["platform"]
        .as_str()
        .filter(|platform| PLATFORMS.contains(platform))
        .ok_or("seq: the line's number, or platform and userId")?;
    let user_id = request["userId"]
        .as_str()
        .filter(|id| !id.is_empty())
        .ok_or("userId: the chatter")?;
    let found = engine.community_user(platform, user_id).ok_or("that person is gone")?;
    let text = |key: &str| found.get(key).and_then(Value::as_str).unwrap_or_default().to_owned();
    let role = found.get("role").and_then(Value::as_u64).unwrap_or(1);
    let (_, _, lines) = engine.chatter_sync(platform, user_id, u64::MAX, 0);
    let mut line = lines.last().cloned().unwrap_or_default();
    line.platform = platform.to_owned();
    line.user_id = user_id.to_owned();
    line.user = text("display");
    line.color = text("color");
    line.broadcaster = role >= 4;
    line.moderator = role == 3;
    line.vip = role == 2;
    // Nobody acts on a message from here: the card's person is the one.
    line.msg_id.clear();
    Ok(line)
}

/// The operations of the Chat page.
pub async fn request(engine: &Rc<Engine>, request: &Value) -> Result<Value, String> {
    let accepted = || Ok(json!({"accepted": true}));
    match request["op"].as_str().unwrap_or_default() {
        "send" => send(engine, request),
        "act" => act(engine, request),
        "mode" => set_mode(engine, request),
        "quick" => run_quick_action(engine, request),
        // A message AutoMod held: let it through or keep it out.
        "browser_setup" => {
            if request["shown"] == false {
                crate::moderator_bridge::disable(engine);
                return accepted();
            }
            if request["confirmed"] != true {
                let yes = crate::host::confirm(
                    tr("chat.browser_permission").into(),
                    tr("dialogs.cancel"),
                    tr("btn.set_up"),
                );
                if !yes.await.unwrap_or(false) {
                    return accepted();
                }
            }
            let setup = crate::moderator_bridge::setup(engine)?;
            let folder = setup["folder"].as_str().unwrap_or_default();
            super::prompts::notice(
                tr("chat.browser_moderation").into(),
                trf("chat.browser_instructions", &[("folder", folder)]),
            );
            crate::host::prompts_changed();
            Ok(setup)
        }
        "held" => {
            let id = request["msgId"].as_str().unwrap_or_default();
            let allow = request["allow"]
                .as_bool()
                .ok_or_else(|| tr("chat.browser_decision_required").to_owned())?;
            if request["platform"] == "youtube" {
                crate::moderator_bridge::decide(engine, id, allow, request["confirmed"] == true).await?;
                return accepted();
            }
            if !engine.held().iter().any(|h| h["msgId"] == id) {
                return Err("that message isn't held anymore".into());
            }
            engine.decide_held(id, allow);
            Ok(json!({"accepted": true}))
        }
        "card" => card(engine, request).await,
        "clear" => {
            CLEARED.set(engine.chat_last_seq());
            crate::host::chat();
            accepted()
        }
        "suggest" => {
            let platform = request["platform"].as_str().unwrap_or_default();
            let text = request["text"].as_str().unwrap_or_default();
            let cursor = request["cursor"].as_u64().unwrap_or(u64::MAX) as usize;
            let tab = request["tab"] == true;
            if let Some(found) = suggest_emotes(engine, platform, text, cursor, tab) {
                return Ok(if tab {
                    json!({"suggest": found})
                } else {
                    json!({"suggest": found, "preview": preview(engine, platform, text)})
                });
            }
            if tab {
                return Ok(json!({"suggest": {"tab": true, "rows": []}}));
            }
            let users: Vec<String> = if text.contains('@') && PLATFORMS.contains(&platform) {
                engine.chatters(platform).into_iter().map(|(name, _)| name).collect()
            } else {
                Vec::new()
            };
            Ok(
                json!({"suggest": suggest(&users, platform, text, cursor, crate::twitch::commercials_possible()),
                "preview": preview(engine, platform, text)}),
            )
        }
        "reconnect" => {
            let platform = request["platform"].as_str().unwrap_or_default().to_owned();
            if !PLATFORMS.contains(&platform.as_str()) {
                return Err(format!("unknown platform {platform}"));
            }
            super::accounts::act(engine, "accounts", &format!("{platform}.connect"), "")
        }
        "view" => {
            let view = request["view"].as_str().unwrap_or("all");
            if !matches!(view, "all" | "side") && !PLATFORMS.contains(&view) {
                return Err(format!("unknown view {view}"));
            }
            engine
                .change(|config| config.window.chat_view = if view == "all" { String::new() } else { view.to_owned() });
            crate::host::chat();
            accepted()
        }
        "show" => {
            let platform = request["platform"].as_str().unwrap_or_default().to_owned();
            if !PLATFORMS.contains(&platform.as_str()) {
                return Err(format!("unknown platform {platform}"));
            }
            let shown = request["shown"].as_bool().ok_or("shown: true or false")?;
            engine.change(|config| {
                config.window.chat_hidden.retain(|hidden| *hidden != platform);
                if !shown {
                    config.window.chat_hidden.push(platform.clone());
                }
            });
            crate::host::chat();
            accepted()
        }
        "sender" => {
            let platform = request["platform"].as_str().unwrap_or_default().to_owned();
            if !PLATFORMS.contains(&platform.as_str()) {
                return Err(format!("unknown platform {platform}"));
            }
            let broadcaster = request["broadcaster"].as_bool().ok_or("broadcaster: true or false")?;
            engine.change(|config| {
                config.window.chat_as_broadcaster.retain(|name| *name != platform);
                if broadcaster {
                    config.window.chat_as_broadcaster.push(platform.clone());
                }
            });
            accepted()
        }
        "emotes" => emotes(engine, request),
        "favorite" => {
            let name = request["name"]
                .as_str()
                .filter(|name| !name.is_empty())
                .ok_or("name: the emote")?
                .to_owned();
            let url = request["url"].as_str().unwrap_or_default().to_owned();
            engine.change(|config| {
                let list = &mut config.window.favorite_emotes;
                match list.iter().position(|(have, _)| *have == name) {
                    Some(at) => drop(list.remove(at)),
                    None => list.push((name, url)),
                }
            });
            accepted()
        }
        "emote_preview" => {
            let platform = request["platform"].as_str().unwrap_or_default();
            let name = request["name"].as_str().unwrap_or_default();
            let url = request["url"].as_str().unwrap_or_default();
            Ok(crate::emotes::picture_details(&engine.config(), platform, name, url))
        }
        "images" => {
            let urls: Vec<&str> = request["urls"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect();
            Ok(json!({"files": super::images::files(&urls)}))
        }
        other => Err(format!("chat has no operation {other}")),
    }
}

pub const QUICK_SCOPES: [&str; 4] = ["chatQuickGlobal", "chatQuickUser", "chatQuickMessage", "chatQuickEvent"];

fn quick_actions(config: &crate::Config, scope: &str) -> Vec<Value> {
    config
        .actions
        .actions
        .iter()
        .filter(|action| action.enabled && action.rest.get(scope) == Some(&Value::Bool(true)))
        .map(|action| json!({"id": action.id, "name": action.name}))
        .collect()
}

fn run_quick_action(engine: &Rc<Engine>, request: &Value) -> Result<Value, String> {
    let scope = request["scope"].as_str().unwrap_or_default();
    let action_id = request["actionId"].as_str().unwrap_or_default();
    let scope_key = match scope {
        "global" => QUICK_SCOPES[0],
        "user" => QUICK_SCOPES[1],
        "message" => QUICK_SCOPES[2],
        "event" => QUICK_SCOPES[3],
        _ => return Err(tr("chat.quick_invalid").into()),
    };
    if !engine
        .config()
        .actions
        .actions
        .iter()
        .any(|a| a.id == action_id && a.enabled && a.rest.get(scope_key) == Some(&Value::Bool(true)))
    {
        return Err(tr("chat.quick_invalid").into());
    }
    let mut args = crate::model::Obj::new();
    if scope != "global" {
        let line = if scope == "user" {
            let line = line_of(engine, request)?;
            if line.user_id.is_empty() || line.note {
                return Err(tr("chat.quick_invalid").into());
            }
            line
        } else {
            let seq = request["seq"]
                .as_u64()
                .ok_or_else(|| tr("chat.quick_invalid").to_owned())?;
            engine
                .chat_line(seq)
                .filter(|line| !line.note && !line.deleted && (line.event.is_empty() == (scope == "message")))
                .ok_or_else(|| tr("chat.quick_invalid").to_owned())?
        };
        if scope == "user" {
            if let Some(seen) = engine.chatter(&line.platform, &line.user_id) {
                args.extend(seen.args());
            }
        }
        let login = line.handle.as_deref().unwrap_or(&line.user);
        crate::commands::input_args(&line.text, &line.text, &mut args);
        args.extend(
            [
                ("platform", line.platform.into()),
                ("user", line.user.as_str().into()),
                ("displayName", line.user.as_str().into()),
                ("userName", login.into()),
                ("userId", line.user_id.into()),
                ("msgId", line.msg_id.as_str().into()),
                ("messageId", line.msg_id.into()),
                ("message", line.text.into()),
                ("event", line.event.into()),
                ("cost", line.cost.into()),
                ("isModerator", line.moderator.into()),
                ("isBroadcaster", line.broadcaster.into()),
                ("isSubscriber", line.subscriber.into()),
                ("isVip", line.vip.into()),
            ]
            .into_iter()
            .map(|(key, value)| (key.to_owned(), value)),
        );
    }
    args.insert("quickActionScope".into(), scope.into());
    engine
        .queue(action_id, args)
        .map(|args| json!({"accepted": true, "args": args}))
        .ok_or_else(|| tr("chat.quick_invalid").to_owned())
}

/// The emote picker's contents: the tabs a platform has and what the open one (or a search across
/// them) holds, as `[name, picture url]` pairs. Asking also starts loading the catalogs.
fn emotes(engine: &Rc<Engine>, request: &Value) -> Result<Value, String> {
    use crate::emotes::{providers_for, sections, EmoteSection, Provider};
    let config = engine.config();
    if crate::memory_saver() || !config.window.chat.save_history {
        return Err(tr("chat.sending_disabled").to_owned());
    }
    let platform = request["platform"].as_str().unwrap_or("all");
    if platform != "all" && !PLATFORMS.contains(&platform) {
        return Err(format!("unknown platform {platform}"));
    }
    crate::emotes::load_local(&config);
    let id = |provider: Provider| match provider {
        Provider::Favorites => "favorites",
        Provider::Platform => "platform",
        Provider::SevenTv => "7tv",
        Provider::Bttv => "bttv",
        Provider::Ffz => "ffz",
        Provider::Emoji => "emoji",
    };
    let providers = providers_for(platform);
    let wanted = request["provider"].as_str().unwrap_or_default();
    let active = providers
        .iter()
        .copied()
        .find(|provider| id(*provider) == wanted)
        .or_else(|| {
            providers
                .iter()
                .copied()
                .find(|provider| *provider == Provider::Platform)
        })
        .unwrap_or(providers[0]);
    let sender = sender(engine, &config, platform).0;
    let as_broadcaster = sender["role"] == "broadcaster";
    let favorites = &config.window.favorite_emotes;
    let query = request["query"].as_str().unwrap_or_default().trim().to_lowercase();
    let found: Vec<EmoteSection> = if query.is_empty() {
        sections(platform, active, as_broadcaster, favorites)
    } else {
        // Searching looks in every tab of the platform.
        let mut names = std::collections::HashSet::new();
        providers
            .iter()
            .filter(|provider| **provider != Provider::Favorites)
            .flat_map(|provider| {
                sections(platform, *provider, as_broadcaster, favorites)
                    .into_iter()
                    .map(move |section| (*provider, section))
            })
            .filter_map(|(provider, section)| {
                let emotes: Vec<(String, String)> = section
                    .emotes
                    .into_iter()
                    .filter(|(name, _)| name.to_lowercase().contains(&query) && names.insert(name.clone()))
                    .take(MOST_EMOTES)
                    .collect();
                (!emotes.is_empty()).then(|| EmoteSection {
                    title: format!("{}: {}", provider.label(platform), section.title),
                    note: None,
                    emotes,
                })
            })
            .collect()
    };
    let found: Vec<Value> = found
        .into_iter()
        .map(|section| {
            let count = section.emotes.len();
            let emotes: Vec<Value> = section
                .emotes
                .into_iter()
                .take(MOST_EMOTES)
                .map(|(name, url)| json!([name, url]))
                .collect();
            json!({"title": section.title, "note": section.note, "count": count, "emotes": emotes})
        })
        .collect();
    let tabs: Vec<Value> = providers
        .iter()
        .map(|provider| json!({"id": id(*provider), "label": provider.label(platform)}))
        .collect();
    let who = match sender["name"].as_str() {
        Some(name) => trf("chat.as_sender_prefix", &[("name", name)]),
        None => String::new(),
    };
    let frequent = most_used(&config, platform, |used| {
        preview(engine, &used.platform, &used.name)
            .iter()
            .any(|part| part["e"] == used.name.as_str())
    });
    Ok(json!({"emotes": {
        "platform": platform, "tabs": tabs, "active": id(active), "sections": found, "query": query,
        "favorites": favorites.iter().map(|(name, _)| name).collect::<Vec<_>>(),
        "frequent": frequent, "frequentEmpty": tr("emotes.most_used_empty"),
        "help": format!("{who}{}", tr("chat.emote_picker_help")), "empty": tr("picker.no_matches"),
        "search": tr("chat.search_emotes"), "title": tr("chat.emote_btn_tooltip"),
    }}))
}

/// The emotes counted for `platform` ("all": every platform's) that can still be sent there, most used
/// first: a row's worth.
fn most_used(config: &crate::Config, platform: &str, can_send: impl Fn(&crate::EmoteUse) -> bool) -> Vec<Value> {
    let mut used: Vec<&crate::EmoteUse> = config
        .window
        .emote_use
        .iter()
        .filter(|used| platform == "all" || used.platform == platform)
        .collect();
    used.sort_by_key(|used| std::cmp::Reverse(used.count));
    let mut names = std::collections::HashSet::new();
    used.into_iter()
        // An unavailable entry must not hide the same emote from a different platform.
        .filter(|used| !names.contains(used.name.as_str()) && can_send(used) && names.insert(used.name.as_str()))
        .take(MOST_USED_SHOWN)
        .map(|used| json!([used.name, used.url]))
        .collect()
}

/// Emotes in the row of the most used (as many as fit a picker's line), and how many are counted.
const MOST_USED_SHOWN: usize = 12;
const MOST_USED_KEPT: usize = 60;

/// Count the emotes and emoji of a message sent to `platform`.
fn count_use(list: &mut Vec<crate::EmoteUse>, platform: &str, parts: &[Value]) {
    for part in parts {
        let (Some(name), Some(url)) = (part["e"].as_str(), part["u"].as_str()) else {
            continue;
        };
        match list
            .iter_mut()
            .find(|used| used.platform == platform && used.name == name)
        {
            Some(used) => {
                used.count = used.count.saturating_add(1);
                url.clone_into(&mut used.url);
            }
            None => {
                // Full: the least used goes (a new one may be the start of a favorite).
                if list.len() >= MOST_USED_KEPT {
                    if let Some(least) = (0..list.len()).min_by_key(|at| list[*at].count) {
                        list.remove(least);
                    }
                }
                list.push(crate::EmoteUse {
                    platform: platform.to_owned(),
                    name: name.to_owned(),
                    url: url.to_owned(),
                    count: 1,
                });
            }
        }
    }
}

/// Send a message to one platform or to every connected one. `replySeq` answers a line, or `msgId` one of `platform`.
fn send(engine: &Rc<Engine>, request: &Value) -> Result<Value, String> {
    let text = request["text"].as_str().unwrap_or_default().trim().to_owned();
    if text.is_empty() {
        return Err("text: the message to send".into());
    }
    if text.chars().count() > LONGEST_MESSAGE {
        return Err(format!("text: at most {LONGEST_MESSAGE} characters"));
    }
    let text = flat(&text).into_owned();
    if !engine.config().window.chat.save_history || crate::memory_saver() {
        return Err(tr("chat.sending_disabled").to_owned());
    }
    let target = request["platform"].as_str().unwrap_or("all");
    let msg_id = request["msgId"].as_str().filter(|id| !id.is_empty());
    if msg_id.is_some() && !PLATFORMS.contains(&target) {
        return Err("platform: the platform of the message answered".into());
    }
    let answered = match (request["replySeq"].as_u64(), msg_id) {
        (Some(seq), _) => Some(engine.chat_line(seq)),
        (None, Some(id)) => Some(engine.chat_line_of(target, id)),
        (None, None) => None,
    };
    let (reply, stale_reply_notice) = match answered {
        Some(line) => match line {
            Some(line) if !line.deleted && !line.note && !line.welcome => (Some(line), None),
            Some(line) if line.deleted => (None, Some(tr("chat.reply_deleted").to_owned())),
            _ => (None, Some(tr("chat.reply_left_log").to_owned())),
        },
        None => (None, None),
    };
    let config = engine.config();
    let filter_targets: Option<Vec<String>> = request["targets"]
        .as_array()
        .map(|arr| arr.iter().filter_map(|v| v.as_str().map(str::to_owned)).collect());

    let to: Vec<&'static str> = PLATFORMS
        .into_iter()
        .filter(|platform| {
            if let Some(targets) = &filter_targets {
                targets.iter().any(|t| t == *platform) && engine.chat_writable(platform)
            } else if target == "all" {
                engine.chat_writable(platform)
            } else {
                *platform == target
            }
        })
        .collect();
    if to.is_empty() {
        return Err(if target == "all" {
            tr("chat.msg_all_nowhere").to_owned()
        } else if PLATFORMS.contains(&target) {
            return Err(unavailable(engine, target));
        } else {
            format!("unknown platform {target}")
        });
    }
    if target != "all" && filter_targets.is_none() && !engine.chat_writable(target) {
        return Err(unavailable(engine, target));
    }
    if to.contains(&"twitch") && !crate::slash::is_command(&text) {
        crate::twitch::validate_chat_message(&text)?;
    }
    if to.contains(&"tiktok") {
        let outgoing = engine.chat_reply_text("tiktok", text.clone(), reply.as_ref());
        crate::tiktok_bridge::validate_message(&outgoing)?;
    }
    let use_bot_override = request["use_bot"].as_bool();
    let fallback = request["fallback"].as_bool().unwrap_or(true);
    let note_platform = to[0];
    let mut sent = Vec::new();
    for platform in to {
        let bot = use_bot_override.unwrap_or_else(|| !engine.sends_as_broadcaster(platform));
        // The list names TikTok itself when the browser took the message.
        sent.extend(engine.send_chat_list(&[platform], &text, bot, fallback, reply.as_ref()));
    }
    drop(config);
    if let Some(notice) = &stale_reply_notice {
        engine.chat_note(note_platform, notice.clone());
    }
    let counted: Vec<(&str, Vec<Value>)> = PLATFORMS
        .into_iter()
        .filter(|platform| sent.contains(platform))
        .map(|platform| (platform, preview(engine, platform, &text)))
        .filter(|(_, parts)| !parts.is_empty())
        .collect();
    if !counted.is_empty() {
        engine.change(|config| {
            for (platform, parts) in &counted {
                count_use(&mut config.window.emote_use, platform, parts);
            }
        });
    }
    let mut out = json!({"sent": sent});
    if let Some(notice) = stale_reply_notice {
        out["notice"] = notice.into();
    }
    Ok(out)
}

/// Why nothing can be sent to `platform` now.
fn unavailable(engine: &Rc<Engine>, platform: &str) -> String {
    let config = engine.config();
    if !crate::engine::can_send(&config, platform) {
        if platform == "tiktok" {
            tr("chat.msg_all_needs_tiktok").to_owned()
        } else {
            trf("chat.msg_all_needs_login", &[("platform", platform_name(platform))])
        }
    } else {
        trf("chat.state_down_title", &[("platform", platform_name(platform))])
    }
}

/// The messages AutoMod holds, while we moderate Twitch's chat: who, what, why, and the buttons' words.
fn held_of(engine: &Rc<Engine>) -> Vec<Value> {
    if !crate::roles::get("twitch").0.moderates() {
        return Vec::new();
    }
    engine
        .held()
        .into_iter()
        .map(|mut h| {
            let why = h["reason"].as_str().unwrap_or_default().replace('_', " ");
            h["title"] = if why.is_empty() {
                tr("chat.held").to_string()
            } else {
                trf("chat.held_for", &[("reason", &why)])
            }
            .into();
            h["allow"] = tr("chat.held_allow").into();
            h["deny"] = tr("chat.held_deny").into();
            h
        })
        .collect()
}

/// What a chatter's card offers besides a line's actions: lifting a ban Streamerz made on YouTube,
/// and, for the channel's owner, making them a moderator or taking it back (Twitch, YouTube).
fn card_extras(engine: &Rc<Engine>, line: &Line) -> Vec<&'static str> {
    let (me, my_id) = crate::roles::get(&line.platform);
    let mut out = Vec::new();
    if line.user_id.is_empty() || line.broadcaster || line.user_id == my_id {
        return out;
    }
    if line.platform == "youtube"
        && me.moderates()
        && !crate::core::moderation::youtube_ban_ids(engine, &line.user_id).is_empty()
    {
        out.push("unban");
    }
    // Twitch's warning: they see the reason and must accept it before they chat again.
    if line.platform == "twitch" && me.moderates() && !line.moderator {
        out.push("warn");
    }
    // A ban made by mistake is lifted from the same card (the person's lines stay in the chat).
    if matches!(line.platform.as_str(), "twitch" | "kick") && me.moderates() && !line.moderator {
        out.push("unban");
    }
    if line.platform == "tiktok" && crate::core::moderation_tiktok::chat_rights().0 && !line.moderator {
        out.push("unmute");
    }
    if me == crate::roles::Role::Broadcaster && matches!(line.platform.as_str(), "twitch" | "youtube") {
        out.push(if line.moderator { "unmod" } else { "mod" });
    }
    out
}

/// A card's extra: the platform's own sub-action, as an action would run it (dev mode keeps it). A Twitch
/// warning takes its reason from `reason`, or asks for one.
fn card_extra(engine: &Rc<Engine>, line: &Line, act: &str, reason: Option<String>) {
    if act == "warn" {
        let Some(reason) = reason else {
            let answer = crate::host::input(
                trf("chat.warn_title", &[("user", &line.user)]),
                tr("chat.warn_prompt").to_owned(),
                String::new(),
            );
            let (engine, line) = (engine.clone(), line.clone());
            tokio::task::spawn_local(async move {
                if let Ok(Some(reason)) = answer.await {
                    if !reason.trim().is_empty() {
                        card_extra(&engine, &line, "warn", Some(reason.trim().to_owned()));
                    }
                }
            });
            return;
        };
        let what = format!("/warn {} {reason}", line.user);
        if engine.dev_out(&line.platform, &what, false) {
            engine.chat_note(&line.platform, format!("(dev, not sent) {what}"));
            return;
        }
        let settings = json!({"userLogin": line.user, "reason": reason});
        let settings = settings.as_object().cloned().unwrap_or_default();
        let (engine, platform) = (engine.clone(), line.platform.clone());
        tokio::task::spawn_local(async move {
            let (_, outcome) = engine.execute_one(565, settings).await;
            if let Some(error) = outcome.error {
                engine.chat_note(&platform, format!("{what}: {error}"));
            }
        });
        return;
    }
    let what = format!("/{act} {}", line.user);
    if engine.dev_out(&line.platform, &what, false) {
        engine.chat_note(&line.platform, format!("(dev, not sent) {what}"));
        return;
    }
    let (engine2, line2) = (engine.clone(), line.clone());
    match (line.platform.as_str(), act) {
        ("tiktok", "unmute") => {
            tokio::task::spawn_local(async move {
                use crate::core::moderation_tiktok::{chat_act, ChatAct};
                if let Err(why) = chat_act(&engine2, &line2.user_id, &line2.user, ChatAct::Unmute).await {
                    engine2.chat_note("tiktok", format!("/unmute {}: {why}", line2.user));
                }
            });
            return;
        }
        // By id: the name may have changed since they wrote.
        ("kick", "unban") => {
            tokio::task::spawn_local(async move {
                let result = match line2.user_id.parse::<u64>().ok().filter(|id| *id != 0) {
                    Some(id) => engine2.kick_start().unban_user_id(id).await,
                    None => engine2.kick_start().unban_user(&line2.user).await,
                };
                if let Err(why) = result {
                    engine2.chat_note("kick", format!("/unban {}: {why}", line2.user));
                }
            });
            return;
        }
        _ => {}
    }
    let code = match (line.platform.as_str(), act) {
        ("twitch", "mod") => 504,
        ("twitch", "unban") => 512,
        ("twitch", _) => 505,
        ("youtube", "unban") => 4015,
        ("youtube", "mod") => 4017,
        _ => 4018,
    };
    let settings = if line.platform == "youtube" {
        json!({"userId": line.user_id})
    } else {
        json!({"userLogin": line.user})
    };
    let settings = settings.as_object().cloned().unwrap_or_default();
    let (engine, platform) = (engine.clone(), line.platform.clone());
    tokio::task::spawn_local(async move {
        let (_, outcome) = engine.execute_one(code, settings).await;
        if let Some(error) = outcome.error {
            engine.chat_note(&platform, format!("{what}: {error}"));
        }
    });
}

/// Toggle or configure a Twitch chat restriction from the Chat page modes strip.
fn set_mode(engine: &Rc<Engine>, request: &Value) -> Result<Value, String> {
    let platform = request["platform"].as_str().unwrap_or_default();
    if platform != "twitch" {
        return Err("chat modes can only be changed on Twitch".into());
    }
    if !engine.chat_connected("twitch") {
        return Err(tr("moderation.twitch_disconnected").into());
    }
    if !crate::roles::get("twitch").0.moderates() {
        return Err("moderator permissions are required to change chat modes".into());
    }
    let mode = request["mode"].as_str().unwrap_or_default();
    let enabled = request["enabled"].as_bool().ok_or("enabled: true or false")?;
    let value = request["value"].as_u64();
    type ApplyMode = Box<dyn FnOnce(&Engine)>;
    let (what, is_shield, body, apply_local): (String, bool, Value, ApplyMode) = match mode {
        "shield" => (
            format!("/shield {}", if enabled { "on" } else { "off" }),
            true,
            json!({"is_active": enabled}),
            Box::new(move |e| e.set_twitch_shield_mode(enabled)),
        ),
        "emote" => (
            if enabled { "/emoteonly" } else { "/emoteonlyoff" }.into(),
            false,
            json!({"emote_mode": enabled}),
            Box::new(move |e| {
                let mut m = e.chat_modes()[0].unwrap_or_default();
                m.emote_only = enabled;
                e.set_chat_modes("twitch", Some(m));
            }),
        ),
        "subscriber" => (
            if enabled { "/subscribers" } else { "/subscribersoff" }.into(),
            false,
            json!({"subscriber_mode": enabled}),
            Box::new(move |e| {
                let mut m = e.chat_modes()[0].unwrap_or_default();
                m.subscriber_only = enabled;
                e.set_chat_modes("twitch", Some(m));
            }),
        ),
        "unique" => (
            if enabled { "/uniquechat" } else { "/uniquechatoff" }.into(),
            false,
            json!({"unique_chat_mode": enabled}),
            Box::new(move |e| {
                let mut m = e.chat_modes()[0].unwrap_or_default();
                m.unique_chat = enabled;
                e.set_chat_modes("twitch", Some(m));
            }),
        ),
        "slow" => {
            let secs = value.unwrap_or(30);
            if enabled && !(3..=120).contains(&secs) {
                return Err("value: 3 to 120 seconds".into());
            }
            let body = if enabled {
                json!({"slow_mode": true, "slow_mode_wait_time": secs})
            } else {
                json!({"slow_mode": false})
            };
            (
                if enabled {
                    format!("/slow {secs}")
                } else {
                    "/slowoff".into()
                },
                false,
                body,
                Box::new(move |e| {
                    let mut m = e.chat_modes()[0].unwrap_or_default();
                    m.slow_seconds = enabled.then_some(secs);
                    e.set_chat_modes("twitch", Some(m));
                }),
            )
        }
        "follower" => {
            let mins = value.unwrap_or(0);
            if enabled && mins > 129_600 {
                return Err("value: 0 to 129600 minutes".into());
            }
            let body = if enabled {
                json!({"follower_mode": true, "follower_mode_duration": mins})
            } else {
                json!({"follower_mode": false})
            };
            (
                if enabled {
                    format!("/followers {mins}m")
                } else {
                    "/followersoff".into()
                },
                false,
                body,
                Box::new(move |e| {
                    let mut m = e.chat_modes()[0].unwrap_or_default();
                    m.follower_minutes = enabled.then_some(mins);
                    e.set_chat_modes("twitch", Some(m));
                }),
            )
        }
        "delay" => {
            let secs = value.unwrap_or(2);
            if enabled && ![2, 4, 6].contains(&secs) {
                return Err("value: 2, 4 or 6 seconds".into());
            }
            let body = if enabled {
                json!({"non_moderator_chat_delay": true, "non_moderator_chat_delay_duration": secs})
            } else {
                json!({"non_moderator_chat_delay": false})
            };
            (
                if enabled {
                    format!("/delay {secs}s")
                } else {
                    "/delayoff".into()
                },
                false,
                body,
                Box::new(move |e| {
                    let mut m = e.chat_modes()[0].unwrap_or_default();
                    m.delay_seconds = enabled.then_some(secs);
                    e.set_chat_modes("twitch", Some(m));
                }),
            )
        }
        other => return Err(format!("unknown chat mode {other}")),
    };
    if engine.dev_out("twitch", &what, false) {
        apply_local(engine);
        engine.chat_note("twitch", format!("(dev, not sent) {what}"));
        return Ok(json!({"accepted": true}));
    }
    let Some(twitch) = engine.twitch() else {
        return Err(tr("moderation.twitch_disconnected").into());
    };
    let engine = engine.clone();
    tokio::task::spawn_local(async move {
        let query = vec![
            ("broadcaster_id", "{broadcaster_id}"),
            ("moderator_id", "{moderator_id}"),
        ];
        let res = if is_shield {
            twitch
                .helix("PUT", "moderation/shield_mode", query, Some(body), false, true)
                .await
        } else {
            twitch
                .helix("PATCH", "chat/settings", query, Some(body), false, true)
                .await
        };
        match res {
            Ok(v) => {
                if is_shield {
                    if let Some(active) = v["data"][0]["is_active"].as_bool() {
                        engine.set_twitch_shield_mode(active);
                    } else {
                        apply_local(&engine);
                    }
                } else if let Some(modes) = crate::twitch::twitch_chat_modes(&v["data"][0]) {
                    let has_delay = v["data"][0]["non_moderator_chat_delay"].as_bool().is_some();
                    engine.update_twitch_chat_settings(modes, has_delay);
                } else {
                    apply_local(&engine);
                }
            }
            Err(err) => engine.chat_note("twitch", format!("{what}: {err}")),
        }
    });
    Ok(json!({"accepted": true}))
}

/// A message's moderation. Banning asks first through a core prompt unless `confirmed`.
fn act(engine: &Rc<Engine>, request: &Value) -> Result<Value, String> {
    let line = line_of(engine, request)?;
    if request["user"].is_string() && request["seq"].is_null() && request["userId"].is_null() {
        return Err("seq or platform and userId: the chatter to moderate".into());
    }
    let act = request["act"].as_str().unwrap_or_default();
    if matches!(act, "unban" | "unmute" | "mod" | "unmod" | "warn") {
        if !card_extras(engine, &line).contains(&act) {
            return Err(format!("{act} is not possible for them"));
        }
        let reason = request["reason"]
            .as_str()
            .map(str::trim)
            .filter(|reason| !reason.is_empty());
        card_extra(engine, &line, act, reason.map(str::to_owned));
        return Ok(json!({"accepted": true}));
    }
    // A Twitch pin can be managed from the pin banner, even after its line left the log.
    let pin = matches!(act, "pin" | "unpin")
        && line.platform == "twitch"
        && line.source_channel.is_none()
        && !line.msg_id.is_empty()
        && !line.deleted
        && !line.local
        && crate::roles::get("twitch").0.moderates();
    if !pin && !actions(&line, true).contains(&act) {
        return Err(format!("{act} is not possible on that line"));
    }
    let moderation = match act {
        "delete" => Moderate::Delete,
        "unpin" => Moderate::Unpin,
        "pin" => {
            let seconds = request["secs"].as_u64().unwrap_or(0);
            if seconds != 0 && !(30..=1800).contains(&seconds) {
                return Err("secs: 30 to 1800, or 0 until the stream ends".into());
            }
            Moderate::Pin((seconds > 0).then_some(seconds))
        }
        // TikTok's mutes: 5 s to 5 min, or 0 for the whole live (others become the nearest).
        "timeout" if line.platform == "tiktok" => Moderate::Timeout(request["secs"].as_u64().unwrap_or(0)),
        "timeout" => {
            let seconds = request["secs"].as_u64().unwrap_or(0);
            let max = if line.platform == "kick" { 604_800 } else { 1_209_600 };
            if !(1..=max).contains(&seconds) {
                return Err(format!("secs: 1 to {max}"));
            }
            Moderate::Timeout(seconds)
        }
        "ban" => Moderate::Ban,
        other => return Err(format!("unknown act {other}")),
    };
    if matches!(moderation, Moderate::Ban) && request["confirmed"] != true {
        let question = trf(
            "chat.ban_confirm",
            &[("user", &line.user), ("platform", platform_name(&line.platform))],
        );
        let answer = crate::host::confirm(question, tr("dialogs.cancel"), tr("btn.ban"));
        let engine = engine.clone();
        tokio::task::spawn_local(async move {
            if answer.await == Ok(true) {
                engine.moderate(&line, Moderate::Ban);
            }
        });
        return Ok(json!({"accepted": true, "asked": true}));
    }
    engine.moderate(&line, moderation);
    Ok(json!({"accepted": true}))
}

/// What the platform has said about a chatter so far, and whether it is done.
type Run = (Vec<(String, String)>, bool);

thread_local! {
    /// Lookups of a chatter's card in flight or just done: what the platform has said so far, and whether
    /// it is done. The card asks again until it is, and shows what is there each time.
    static RUNS: std::cell::RefCell<std::collections::HashMap<(String, String), Run>> =
        std::cell::RefCell::default();
}

/// Start asking the platform about a chatter (once at a time), keeping what it says as it says it.
fn start_lookup(engine: &Rc<Engine>, platform: &str, user_id: &str) {
    let key = (platform.to_owned(), user_id.to_owned());
    if RUNS.with_borrow(|runs| runs.contains_key(&key)) {
        return;
    }
    RUNS.with_borrow_mut(|runs| runs.insert(key.clone(), (Vec::new(), false)));
    let engine = engine.clone();
    tokio::task::spawn_local(async move {
        let seen = key.clone();
        let found = engine
            .chatter_lookup(&key.0, &key.1, &move |facts| {
                RUNS.with_borrow_mut(|runs| {
                    if let Some(run) = runs.get_mut(&seen) {
                        run.0 = facts.to_vec();
                    }
                });
            })
            .await;
        RUNS.with_borrow_mut(|runs| runs.insert(key.clone(), (found, true)));
        tokio::time::sleep(std::time::Duration::from_secs(10)).await;
        RUNS.with_borrow_mut(|runs| runs.remove(&key));
    });
}

/// A chatter's card: what the chat knows at once (and what the platform said lately, if kept), then what
/// the platform says as it says it (`lookup`: asked again until `pending` is false). `prefetch` only starts
/// the asking, so a card opened a moment later has it.
async fn card(engine: &Rc<Engine>, request: &Value) -> Result<Value, String> {
    let line = line_of(engine, request)?;
    if line.note || line.user_id.is_empty() {
        return Err("that line has no chatter".into());
    }
    let platform = line.platform.clone();
    if request["prefetch"] == true {
        if engine.chatter_cached(&platform, &line.user_id).is_none() {
            start_lookup(engine, &platform, &line.user_id);
        }
        return Ok(json!({"accepted": true}));
    }
    let seen = engine.chatter(&platform, &line.user_id);
    let lookup = request["lookup"] == true;
    let key = (platform.clone(), line.user_id.clone());
    let mut pending = false;
    let facts = match (engine.chatter_cached(&platform, &line.user_id), lookup) {
        (Some(found), _) => found,
        (None, false) => Vec::new(),
        (None, true) => {
            start_lookup(engine, &platform, &line.user_id);
            // Whatever the platform has said in a moment goes out; the card asks again for the rest.
            for _ in 0..12 {
                if RUNS.with_borrow(|runs| runs.get(&key).is_none_or(|run| run.1 || !run.0.is_empty())) {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(25)).await;
            }
            let (found, done) = RUNS.with_borrow(|runs| runs.get(&key).cloned()).unwrap_or_default();
            pending = !done;
            found
        }
    };
    let mut shown: Vec<Value> = Vec::new();
    let mut picture = String::new();
    let mut banner = String::new();
    let mut created = String::new();
    for (label, value) in &facts {
        match label.as_str() {
            "Picture" => picture = value.clone(),
            "Banner" => banner = value.clone(),
            "Account created" => {
                created = Some(crate::fmt::shown_iso(value, false))
                    .filter(|shown| !shown.is_empty())
                    .unwrap_or_else(|| value.clone());
            }
            "Following since" => {
                let when = crate::fmt::shown_iso(value, false);
                shown.push(json!({"label": label, "value": if when.is_empty() { value.clone() } else { when }}));
            }
            _ => shown.push(json!({"label": label, "value": value})),
        }
    }
    let community = engine.community_user(&platform, &line.user_id);
    let text_of = |key: &str| {
        community
            .as_ref()
            .and_then(|found| found.get(key))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    let first = crate::fmt::shown_iso(&text_of("firstMessage"), false);
    let last = crate::fmt::shown_iso(&text_of("lastActive"), false);
    if !first.is_empty() {
        shown.push(json!({"label": tr("card.first_seen"), "value": first}));
    }
    if !last.is_empty() {
        shown.push(json!({"label": tr("card.last_seen"), "value": last}));
    }
    if let Some(seen) = &seen {
        shown.push(json!({"label": tr("chat.card_messages_session"), "value": seen.messages.to_string()}));
    }
    let (_, _, said) = engine.chatter_sync(&platform, &line.user_id, u64::MAX, 0);
    let skip = said.len().saturating_sub(40);
    let config = engine.config();
    let show = Show {
        read_links: true,
        time: !config.window.chat_no_time,
        badges: config.window.badges_shown(),
    };
    let messages: Vec<Value> = said
        .iter()
        .skip(skip)
        .map(|said| line_model(engine, said, true, false, &show))
        .collect();
    pending |= messages.iter().any(|m| {
        m["links"]
            .as_array()
            .is_some_and(|links| links.iter().any(|l| l["state"] == "pending"))
    });
    let role = if line.broadcaster {
        tr("chat.card_broadcaster")
    } else if line.moderator {
        tr("chat.card_moderator")
    } else if line.vip {
        tr("chat.card_vip")
    } else if line.subscriber {
        tr("chat.card_subscriber")
    } else {
        tr("chat.card_viewer")
    };
    let groups: Vec<Value> = engine
        .groups_of(&platform, &line.user_id)
        .into_iter()
        .map(|(group, name, member)| json!({"id": group, "name": name, "member": member}))
        .collect();
    let id = format!("{platform}|{}", line.user_id);
    // What the actions get for this person (%userName%...), for the curious.
    let mut details: Vec<Value> = seen
        .as_ref()
        .map(|seen| {
            seen.args()
                .iter()
                .filter(|(key, _)| key.as_str() != "user")
                .map(|(key, value)| {
                    let value = value.as_str().map_or_else(|| value.to_string(), str::to_owned);
                    json!({"key": key, "value": value.replace(['\n', '\t'], " ")})
                })
                .collect()
        })
        .unwrap_or_default();
    if !details.iter().any(|row| row["key"] == "userId") {
        details.push(json!({"key": "userId", "value": line.user_id}));
    }
    let labels = json!({"timeout": if platform == "tiktok" { tr("chat.mute_5m") } else { tr("chat.timeout_10m") },
        "ban": if platform == "tiktok" { tr("chat.act_block") } else { tr("chat.act_ban") }, "delete": tr("chat.act_delete_message"),
        "unban": tr("chat.act_unban"), "unmute": tr("chat.act_unmute"), "warn": tr("chat.act_warn"), "mod": tr("chat.act_mod"), "unmod": tr("chat.act_unmod"),
        "profile": tr("btn.open_profile"), "close": tr("dialogs.close")});
    Ok(json!({"card": {
        "details": details, "detailsLabel": tr("card.details"), "recentShort": tr("card.recent_short"), "copied": tr("chat.copied"),
        "id": id, "seq": line.seq, "loading": !lookup, "pending": pending, "user": shown_name(&line, true), "userId": line.user_id,
        "platform": platform, "platformName": platform_name(&platform), "color": name_color(&line), "role": role,
        "quickActions": quick_actions(&config, QUICK_SCOPES[1]),
        "picture": picture, "banner": banner, "created": created, "facts": shown, "messages": messages, "groups": groups,
        "badges": badges(engine, &line, usize::MAX), "acts": actions(&line, false).into_iter().filter(|act| !matches!(*act, "copy" | "pin" | "unpin")).chain(card_extras(engine, &line)).collect::<Vec<_>>(),
        "handle": handle(&line), "createdText": if created.is_empty() { String::new() } else { trf("card.created_on", &[("date", &created)]) }, "groupsLabel": tr("card.groups"), "noGroups": tr("card.no_groups"),
        "groupsTip": tr("card.groups_tip"), "recent": tr("card.recent"),
        // TikTok's card mutes for 5 minutes (its longest timed mute) and blocks instead of banning.
        "timeoutSecs": if platform == "tiktok" { 300 } else { 600 },
        "labels": labels,
        "noMessages": tr("lists.community.card_no_messages"),
        "profile": engine_profile(&platform, &line),
    }}))
}

/// The person's page on their platform (TikTok's is at their @handle, not their display name).
fn engine_profile(platform: &str, line: &Line) -> String {
    let login = line
        .handle
        .as_deref()
        .map_or(line.user.as_str(), |handle| handle.trim_start_matches('@'));
    super::pages::profile_url(platform, login, &line.user_id)
}

/// The @handle under the name on a card, when the name doesn't already say it (TikTok's nickname).
fn handle(line: &Line) -> String {
    match line.handle.as_deref().map(|handle| handle.trim_start_matches('@')) {
        Some(handle) if !handle.eq_ignore_ascii_case(&line.user) => format!("@{handle}"),
        _ => String::new(),
    }
}

// The Chat options dialog: a sections page like Notifications.

fn row(key: &str, label: &str, about: &str, control: Value) -> Value {
    json!({"key": key, "label": label, "about": about, "control": control})
}

/// The dialog's rows: which chats show, what a line shows, and what the chat keeps.
pub fn options(engine: &Rc<Engine>) -> Vec<Value> {
    let config = engine.config();
    let window = &config.window;
    let limits = window.chat;
    let saver = crate::memory_saver();
    let mut rows = vec![
        row(
            "chat_time",
            tr("chat.opt_time"),
            "",
            json!({"type": "switch", "value": !window.chat_no_time}),
        ),
        row(
            "chat_badges",
            tr("chat.opt_badges"),
            "",
            json!({"type": "switch", "value": !window.chat_no_badges}),
        ),
        row(
            "chat_badge_limit",
            tr("chat.opt_badge_limit"),
            tr("chat.opt_badge_limit.about"),
            json!({"type": "text", "value": window.chat_badge_limit.to_string()}),
        ),
        row(
            "chat_animated",
            tr("chat.opt_animated"),
            "",
            json!({"type": "switch", "value": !window.chat_still_emotes}),
        ),
        row(
            "chat_hover_pause",
            tr("chat.opt_hover_pause"),
            "",
            json!({"type": "switch", "value": !window.chat_no_hover_pause}),
        ),
        row(
            "chat_youtube_tag",
            tr("chat.opt_yt_tag"),
            "",
            json!({"type": "switch", "value": window.chat_youtube_tag}),
        ),
    ];
    for platform in PLATFORMS {
        rows.push(row(
            &format!("show_{platform}"),
            &trf("chat.opt_show_chat", &[("platform", platform_name(platform))]),
            "",
            json!({"type": "switch", "value": !window.chat_hidden.iter().any(|hidden| hidden == platform)}),
        ));
    }
    let mut keep = vec![row(
        "keep_history",
        tr("settings.chat.keep_history"),
        &if saver {
            tr("settings.chat.keep_history.memory_saver").to_owned()
        } else {
            tr("settings.chat.keep_history.about").to_owned()
        },
        json!({"type": "switch", "value": limits.save_history && !saver}),
    )];
    if !saver {
        for (key, label, about, value) in [
            (
                "per_platform",
                "settings.chat.per_platform",
                "settings.chat.per_platform.about",
                limits.per_platform as u64,
            ),
            (
                "total",
                "settings.chat.total",
                "settings.chat.total.about",
                limits.total as u64,
            ),
            (
                "lifetime",
                "settings.chat.lifetime",
                "settings.chat.lifetime.about",
                limits.lifetime,
            ),
            (
                "fade_in",
                "settings.chat.fade_in",
                "settings.chat.fade_in.about",
                u64::from(limits.fade_in),
            ),
            (
                "fade_out",
                "settings.chat.fade_out",
                "settings.chat.fade_out.about",
                u64::from(limits.fade_out),
            ),
        ] {
            keep.push(row(
                key,
                tr(label),
                tr(about),
                json!({"type": "text", "value": value.to_string()}),
            ));
        }
    }
    let mut links = vec![row(
        "chat_links",
        tr("chat.opt_links"),
        if saver {
            tr("chat.links_saver")
        } else {
            tr("chat.links_about")
        },
        json!({"type":"switch","value": window.chat_links && !saver, "enabled": !saver}),
    )];
    if window.chat_links && !saver {
        for (site, name) in super::links::SITES {
            links.push(row(
                &format!("chat_links_{site}"),
                name,
                "",
                json!({"type":"switch","value":!window.chat_links_off.iter().any(|s| s==site)}),
            ));
        }
    }
    vec![
        json!({"title": "", "icon": "message-square", "rows": rows}),
        json!({"title": tr("settings.chat"), "icon": "sliders-horizontal", "rows": keep}),
        json!({"title": tr("chat.links"), "icon": "external-link", "rows": links}),
    ]
}

/// Change one option of the dialog by its row key.
pub fn set_option(engine: &Rc<Engine>, key: &str, value: &Value) -> Result<Value, String> {
    let on = || value.as_bool().ok_or_else(|| format!("{key}: true or false"));
    let number = || {
        value
            .as_u64()
            .or_else(|| value.as_str().and_then(|text| text.trim().parse().ok()))
            .ok_or_else(|| format!("{key}: a whole number"))
    };
    match key {
        "chat_links" => {
            let on = on()?;
            if crate::memory_saver() && on {
                return Err(tr("chat.links_saver").to_owned());
            }
            engine.change(|c| c.window.chat_links = on);
        }
        "chat_links_off" => {
            let sites: Vec<String> =
                serde_json::from_value(value.clone()).map_err(|_| "Expected a list of site names")?;
            if sites
                .iter()
                .any(|s| !super::links::SITES.iter().any(|(site, _)| s == site))
            {
                return Err("Unknown link preview site".to_owned());
            }
            engine.change(|c| c.window.chat_links_off = sites);
        }
        _ if key.starts_with("chat_links_") => {
            let site = &key["chat_links_".len()..];
            if !super::links::SITES.iter().any(|(id, _)| *id == site) {
                return Err(format!("Unknown link preview site {site}"));
            }
            let on = on()?;
            engine.change(|c| {
                c.window.chat_links_off.retain(|s| s != site);
                if !on {
                    c.window.chat_links_off.push(site.to_owned());
                }
            });
        }
        "chat_time" => {
            let on = on()?;
            engine.change(|config| config.window.chat_no_time = !on);
        }
        "chat_badges" => {
            let on = on()?;
            engine.change(|config| config.window.chat_no_badges = !on);
        }
        "chat_badge_limit" => {
            let most = number()?.clamp(1, u64::from(crate::MOST_BADGES)) as u8;
            engine.change(|config| config.window.chat_badge_limit = most);
        }
        "chat_animated" => {
            let on = on()?;
            engine.change(|config| config.window.chat_still_emotes = !on);
        }
        "chat_hover_pause" => {
            let on = on()?;
            engine.change(|config| config.window.chat_no_hover_pause = !on);
        }
        "chat_youtube_tag" => {
            let on = on()?;
            engine.change(|config| config.window.chat_youtube_tag = on);
        }
        "keep_history" | "per_platform" | "total" | "lifetime" | "fade_in" | "fade_out" => {
            if crate::memory_saver() {
                return Err(tr("settings.chat.keep_history.memory_saver").to_owned());
            }
            let mut limits = engine.config().window.chat;
            match key {
                "keep_history" => limits.save_history = on()?,
                "per_platform" => limits.per_platform = number()? as usize,
                "total" => limits.total = number()? as usize,
                "lifetime" => limits.lifetime = number()?,
                "fade_in" => limits.fade_in = number()?.min(u64::from(u32::MAX)) as u32,
                _ => limits.fade_out = number()?.min(u64::from(u32::MAX)) as u32,
            }
            let limits = limits.clamped();
            engine.change(|config| config.window.chat = limits);
            engine.chat_trim();
        }
        _ => {
            let Some(platform) = key
                .strip_prefix("show_")
                .filter(|platform| PLATFORMS.contains(platform))
            else {
                return Err(format!("chat_options has no setting {key}"));
            };
            let shown = on()?;
            engine.change(|config| {
                config.window.chat_hidden.retain(|hidden| hidden != platform);
                if !shown {
                    config.window.chat_hidden.push(platform.to_owned());
                }
            });
        }
    }
    crate::host::chat();
    Ok(json!({"accepted": true}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quick_actions_use_the_selected_line_and_require_an_enabled_binding() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(json!({"actions": [
                {"id":"quick", "name":"Quick", "enabled":true, "chatQuickGlobal":true, "chatQuickMessage":true},
                {"id":"off", "name":"Off", "enabled":false, "chatQuickMessage":true}
            ]}));
            engine.chat(&crate::commands::Chat {
                platform: "twitch".into(),
                msg_id: "m1".into(),
                user: "Ana".into(),
                user_id: "42".into(),
                text: "Hello chat".into(),
                ..Default::default()
            });
            let seq = engine.chat_last_seq();
            let ask = |id, scope, seq| json!({"op":"quick", "actionId":id, "scope":scope, "seq":seq});
            let run = request(&engine, &ask("quick", "message", seq)).await.unwrap();
            assert_eq!(run["args"]["displayName"], "Ana");
            assert_eq!(run["args"]["message"], "Hello chat");
            assert_eq!(run["args"]["messageId"], "m1");
            assert_eq!(run["args"]["quickActionScope"], "message");
            assert!(request(&engine, &ask("quick", "event", seq)).await.is_err());
            assert!(request(&engine, &ask("off", "message", seq)).await.is_err());
            assert!(request(&engine, &ask("quick", "message", seq + 1)).await.is_err());
            assert_eq!(
                request(&engine, &ask("quick", "global", 0)).await.unwrap()["accepted"],
                true
            );
            assert!(
                request(&engine, &json!({"op":"held", "platform":"youtube", "msgId":"m1"}))
                    .await
                    .is_err()
            );
        });
    }

    fn line(platform: &str, user: &str, text: &str) -> Line {
        Line {
            platform: platform.into(),
            user: user.into(),
            user_id: user.into(),
            text: text.into(),
            ..Default::default()
        }
    }

    #[test]
    fn ranks_only_available_matching_emotes_and_limits_the_result() {
        let mut config = crate::Config::default();
        config.window.favorite_emotes = vec![
            ("WowCat".into(), "unused".into()),
            ("CatUnavailable".into(), "unused".into()),
        ];
        config.window.emote_use = vec![
            crate::EmoteUse {
                platform: "twitch".into(),
                name: "BigCat".into(),
                count: 5,
                ..Default::default()
            },
            crate::EmoteUse {
                platform: "kick".into(),
                name: "CatTwo".into(),
                count: 99,
                ..Default::default()
            },
        ];
        let candidates = [
            "CatOne", "CatTwo", "BigCat", "WowCat", "ZCat", "CatThree", "CatFour", "CatFive", "CatSix", "CatSeven",
            "Dog", "CatOne",
        ]
        .into_iter()
        .map(|name| (name.to_owned(), format!("https://example.test/{name}")));
        let rows = emote_suggestions(candidates, &config, "twitch", "CAT");
        let titles: Vec<_> = rows.iter().filter_map(|row| row["title"].as_str()).collect();
        assert_eq!(
            titles,
            ["WowCat", "BigCat", "CatFive", "CatFour", "CatOne", "CatSeven", "CatSix", "CatThree"]
        );
        assert_eq!(rows[4]["url"], "https://example.test/CatOne");
    }

    #[test]
    fn suggestions_follow_unicode_cursors_and_keep_one_at_sign() {
        let users = vec!["@Ágata".to_owned(), "ÁLICE".to_owned(), "Ana".to_owned()];
        let model = suggest(&users, "youtube", "🚀　@á afterward", 4, false);
        assert_eq!(model["start"], 2);
        assert_eq!(model["rows"][0]["fill"], "@Ágata");
        assert_eq!(model["rows"][1]["fill"], "@ÁLICE");
        assert_eq!(model["rows"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn a_changed_platform_filter_resets_even_when_the_line_count_matches() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(json!({"actions": []}));
            engine.dev_mode();
            engine.change(|c| {
                c.window.chat.save_history = true;
                c.window.chat_hidden = vec!["twitch".into()];
            });
            engine
                .inject_chat("kick", "bo", "12", "viewer", "first", &json!({}))
                .unwrap();
            engine
                .inject_chat("twitch", "ana", "13", "viewer", "second", &json!({}))
                .unwrap();
            let prior = &read(&engine, &json!({})).unwrap()["chat"];
            assert_eq!(prior["lines"][0]["platform"], "kick");
            engine.change(|c| c.window.chat_hidden = vec!["kick".into()]);
            let read_cursor = |seq| {
                read(
                    &engine,
                    &json!({"seq": seq, "gen": prior["gen"], "look":prior["look"], "have":1}),
                )
                .unwrap()
            };
            let current = &read_cursor(prior["seq"].clone())["chat"];
            assert_eq!(current["reset"], true);
            assert_eq!(current["lines"][0]["platform"], "twitch");
            let restarted = &read_cursor(json!(u64::MAX))["chat"];
            assert_eq!(restarted["reset"], true);
            assert_eq!(restarted["seq"], current["seq"]);
        });
    }

    #[test]
    fn kick_chat_moderation_uses_the_selected_id_and_limits_timeout_duration() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(json!({"actions": []}));
            engine.change(|c| c.window.chat.save_history = true);
            engine
                .inject_chat("kick", "OldName", "42", "viewer", "hello", &json!({}))
                .unwrap();
            let seq = engine.chat_last_seq();
            crate::roles::set("kick", crate::roles::Role::Broadcaster, "7");
            let fakes = crate::scenario::fakes::install(&engine, &json!({"kick":{}}), None);
            assert!(act(
                &engine,
                &json!({"seq":seq, "platform":"twitch", "act":"ban", "confirmed":true})
            )
            .is_err());
            assert!(act(
                &engine,
                &json!({"platform":"kick", "user":"OldName", "act":"ban", "confirmed":true})
            )
            .is_err());
            assert!(act(&engine, &json!({"seq":seq, "act":"pin"})).is_err());
            assert!(act(&engine, &json!({"seq":seq, "act":"timeout", "secs":604801})).is_err());
            act(&engine, &json!({"seq":seq, "act":"timeout", "secs":604800})).unwrap();
            for _ in 0..10 {
                tokio::task::yield_now().await;
            }
            let calls = fakes.calls.borrow();
            assert_eq!(calls.len(), 1);
            assert_eq!(calls[0]["call"], "banId");
            assert_eq!(calls[0]["userId"], 42);
            assert_eq!(calls[0]["duration"], 604800);
            crate::roles::clear("kick");
            crate::scenario::fakes::uninstall();
        });
    }

    #[test]
    fn viewer_counts_are_compact_without_rounding_up() {
        assert_eq!(compact_viewers(999), "999");
        assert_eq!(compact_viewers(1_250), "1.2k");
        assert_eq!(compact_viewers(1_999), "1.9k");
        assert_eq!(compact_viewers(120_000), "120k");
    }

    #[test]
    fn names_get_the_platforms_colour_lifted_when_dark_and_a_default_without_one() {
        let mut one = line("twitch", "ana", "hi");
        one.color = "#ff0000".into();
        assert_eq!(name_color(&one), "#ff0000");
        one.color = "#000000".into();
        assert_eq!(name_color(&one), "#737373");
        let mut bare = line("youtube", "bo", "hi");
        bare.moderator = true;
        assert_eq!(name_color(&bare), "#5e84f1");
        assert_eq!(
            name_color(&line("kick", "same", "x")),
            name_color(&line("kick", "same", "y"))
        );
        assert!(name_color(&line("twitch", "", "x")).starts_with('#'));
    }

    #[test]
    fn a_tiktok_card_shows_the_handle_and_links_to_it_not_to_the_nickname() {
        let line = Line {
            platform: "tiktok".into(),
            user: "Knight".into(),
            user_id: "7".into(),
            handle: Some("knight.rider".into()),
            ..Default::default()
        };
        assert_eq!(handle(&line), "@knight.rider");
        assert_eq!(engine_profile("tiktok", &line), "https://tiktok.com/@knight.rider");
        // The name already is the handle: nothing more to show.
        let same = Line {
            user: "knight.rider".into(),
            ..line
        };
        assert_eq!(handle(&same), "");
    }

    #[test]
    fn youtube_handles_follow_the_option_and_control_characters_never_pass() {
        let one = line("youtube", "@Ana", "hi");
        assert_eq!(shown_name(&one, false), "Ana");
        assert_eq!(shown_name(&line("youtube", "Ana", ""), true), "@Ana");
        assert_eq!(shown_name(&line("twitch", "Ana", ""), true), "Ana");
        assert_eq!(flat("a\u{7}b\nc\td"), "a b c d");
    }

    // With the history full, every line trimmed off for the limits made the next read fill the view again:
    // a busy chat sent and drew the whole log at every read.
    #[test]
    fn holding_still_under_the_mouse_is_an_option_the_window_is_told() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(json!({"actions": []}));
            assert_eq!(
                read(&engine, &json!({})).unwrap()["chat"]["hoverPause"],
                true,
                "on by default"
            );
            set_option(&engine, "chat_hover_pause", &json!(false)).unwrap();
            assert!(engine.config().window.chat_no_hover_pause);
            assert_eq!(read(&engine, &json!({})).unwrap()["chat"]["hoverPause"], false);
            let row = options(&engine)
                .iter()
                .flat_map(|section| section["rows"].as_array().cloned().unwrap_or_default())
                .find(|row| row["key"] == "chat_hover_pause")
                .unwrap();
            assert_eq!(row["control"]["value"], false);
        });
    }

    #[test]
    fn a_chat_trimmed_for_its_limits_sends_only_the_lines_that_went() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(json!({"actions": []}));
            engine.dev_mode();
            engine.change(|config| {
                config.window.chat.save_history = true;
                config.window.chat.per_platform = 3;
            });
            for n in 0..3 {
                engine
                    .inject_chat("twitch", "ana", "ana", "viewer", &format!("line {n}"), &json!({}))
                    .unwrap();
            }
            let first = read(&engine, &json!({})).unwrap();
            let page = &first["chat"];
            let lines = page["lines"].as_array().unwrap();
            let oldest = lines.iter().find(|line| line["user"] == "ana").unwrap()["seq"].clone();
            let ask = json!({"gen": page["gen"], "seq": page["seq"], "have": lines.len(), "look": page["look"],
                "trimmed": page["trimmed"]});
            engine
                .inject_chat("twitch", "ana", "ana", "viewer", "line 3", &json!({}))
                .unwrap();
            engine
                .inject_chat("kick", "bo", "bo", "viewer", "hi", &json!({}))
                .unwrap();
            let next = read(&engine, &ask).unwrap();
            assert_eq!(next["chat"]["reset"], false);
            assert_eq!(next["chat"]["gone"], json!([oldest]));
            assert_eq!(next["chat"]["lines"].as_array().unwrap().len(), 2);
            // A view that doesn't say what it saw is filled again, as before.
            let mut blind = ask.clone();
            blind.as_object_mut().unwrap().remove("trimmed");
            assert_eq!(read(&engine, &blind).unwrap()["chat"]["reset"], true);
            // One that missed more trims than are remembered too.
            for n in 0..crate::engine::chatlog::TRIMMED_FOR_TESTS + 5 {
                engine
                    .inject_chat("twitch", "ana", "ana", "viewer", &format!("more {n}"), &json!({}))
                    .unwrap();
            }
            assert_eq!(read(&engine, &ask).unwrap()["chat"]["reset"], true);
        });
    }

    #[test]
    fn chat_reads_stream_by_cursor_and_reset_on_change() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(json!({"actions": []}));
            engine.dev_mode();
            engine.change(|config| config.window.chat.save_history = true);
            engine
                .inject_chat("twitch", "ana", "ana", "viewer", "first Kappa", &json!({}))
                .unwrap();
            let first = read(&engine, &json!({})).unwrap();
            let page = &first["chat"];
            assert_eq!(page["reset"], true);
            let lines = page["lines"].as_array().unwrap();
            let mine = lines.iter().find(|line| line["user"] == "ana").unwrap();
            assert_eq!(mine["platform"], "twitch");
            assert!(mine["color"].as_str().unwrap().starts_with('#'));
            assert!(mine["parts"]
                .as_array()
                .unwrap()
                .iter()
                .any(|part| part["t"].as_str().is_some_and(|text| text.contains("first"))));
            let (gen, seq, look) = (page["gen"].clone(), page["seq"].clone(), page["look"].clone());
            let have = lines.len();
            // Nothing new: an empty delta.
            let again = read(&engine, &json!({"gen": gen, "seq": seq, "have": have, "look": look})).unwrap();
            assert_eq!(again["chat"]["reset"], false);
            assert!(again["chat"]["lines"].as_array().unwrap().is_empty());
            // A new line: only it comes.
            engine
                .inject_chat("kick", "bo", "bo", "viewer", "second", &json!({}))
                .unwrap();
            let next = read(&engine, &json!({"gen": gen, "seq": seq, "have": have, "look": look})).unwrap();
            let fresh = next["chat"]["lines"].as_array().unwrap();
            assert_eq!(fresh.len(), 1);
            assert_eq!(fresh[0]["user"], "bo");
            // A frontend that lost a line asks to be filled again.
            let behind = read(
                &engine,
                &json!({"gen": gen, "seq": seq, "have": have + 5, "look": look}),
            )
            .unwrap();
            assert_eq!(behind["chat"]["reset"], true);
            // Hiding a platform takes its lines out.
            request_sync(&engine, json!({"op": "show", "platform": "kick", "shown": false})).unwrap();
            let shown = read(&engine, &json!({})).unwrap();
            assert!(shown["chat"]["lines"]
                .as_array()
                .unwrap()
                .iter()
                .all(|line| line["platform"] != "kick"));
            assert_eq!(shown["chat"]["platforms"][2]["shown"], false);
            // Clear drops what is there; the engine keeps its log.
            request_sync(&engine, json!({"op": "clear"})).unwrap();
            assert!(read(&engine, &json!({})).unwrap()["chat"]["lines"]
                .as_array()
                .unwrap()
                .is_empty());
            assert!(engine.chat_has("twitch"));
            CLEARED.set(0);
        });
    }

    // Every action that ran made the open chat send all its lines and texts again.
    #[test]
    fn a_read_sends_only_what_changed_and_all_the_lines_when_they_look_different() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(json!({"actions": []}));
            engine.dev_mode();
            engine.change(|config| config.window.chat.save_history = true);
            engine
                .inject_chat("twitch", "ana", "ana", "viewer", "hi", &json!({}))
                .unwrap();
            let ask = |chat: &Value| {
                json!({"gen": chat["gen"], "seq": chat["seq"], "have": 1, "look": chat["look"],
                "trimmed": chat["trimmed"], "page": chat["page"], "words": chat["words"]})
            };
            let next = |held: &Value| read(&engine, &ask(held)).unwrap()["chat"].clone();
            let first = read(&engine, &json!({})).unwrap()["chat"].clone();
            assert!(first["platforms"].is_array() && first["texts"]["send"].is_string());
            let same = next(&first);
            assert_eq!(same["reset"], false);
            assert_eq!(
                same.as_object()
                    .unwrap()
                    .keys()
                    .filter(|key| first[key.as_str()].is_null())
                    .count(),
                0
            );
            assert!(same["platforms"].is_null() && same["texts"].is_null() && same["view"].is_null());
            // Something of the page: all of it, without the texts or the lines.
            engine.change(|config| config.window.chat.fade_in = 250);
            let faded = next(&first);
            assert_eq!(faded["fadeIn"], 250);
            assert!(faded["platforms"].is_array() && faded["texts"].is_null());
            assert_eq!(faded["reset"], false);
            assert!(next(&faded)["fadeIn"].is_null());
            // What the lines are drawn with: they all come again.
            crate::roles::set("twitch", crate::roles::Role::Broadcaster, "me");
            let ours = next(&faded);
            crate::roles::clear("twitch");
            assert_eq!(ours["reset"], true);
            assert!(ours["lines"][0]["acts"].as_array().unwrap().contains(&json!("ban")));
            engine.change(|config| config.window.chat_no_badges = true);
            assert_eq!(next(&faded)["reset"], true);
            engine.change(|config| config.window.chat_no_badges = false);
            engine.simulate_chat_connection("twitch", Some(true));
            let steady = read(&engine, &json!({})).unwrap()["chat"].clone();
            assert!(next(&steady)["platforms"].is_null());
            // Mode change invalidates the cached page while connected.
            engine.set_chat_modes(
                "twitch",
                Some(crate::engine::ChatModes {
                    emote_only: true,
                    ..Default::default()
                }),
            );
            let with_mode = next(&steady);
            assert!(with_mode["platforms"].is_array());
            assert!(next(&with_mode)["platforms"].is_null());
            // New line streams incrementally while keeping the cached page out of the reply.
            engine
                .inject_chat("twitch", "bob", "bob", "viewer", "yo", &json!({}))
                .unwrap();
            let with_line = next(&with_mode);
            assert_eq!(with_line["reset"], false);
            assert_eq!(with_line["lines"].as_array().unwrap().len(), 1);
            assert!(with_line["platforms"].is_null());
            // Locale change invalidates texts and page.
            crate::i18n::set("pt_BR");
            let pt = next(&with_line);
            crate::i18n::set("en_US");
            assert!(pt["texts"].is_object());
            // Clear invalidates the cached fast path.
            request_sync(&engine, json!({"op": "clear"})).unwrap();
            let cleared = read(
                &engine,
                &json!({"gen": with_line["gen"], "seq": with_line["seq"], "have": 2, "look": with_line["look"],
                    "trimmed": with_line["trimmed"], "page": with_line["page"], "words": with_line["words"]}),
            )
            .unwrap()["chat"]
                .clone();
            assert_eq!(cleared["reset"], true);
            assert!(cleared["lines"].as_array().unwrap().is_empty());
            CLEARED.set(0);
            // Another engine never reuses the cached reply.
            let other = crate::engine::tests::engine(json!({"actions": []}));
            assert!(read(&other, &ask(&with_mode)).unwrap()["chat"]["platforms"].is_array());
        });
    }

    /// Run an operation that does not wait.
    fn request_sync(engine: &Rc<Engine>, value: Value) -> Result<Value, String> {
        futures_util::FutureExt::now_or_never(request(engine, &value)).ok_or("it waited")?
    }

    #[test]
    fn badges_without_a_picture_have_their_platforms_own_art() {
        assert_eq!(badge_art("kick", "kick:broadcaster"), Some("kick-broadcaster"));
        assert_eq!(badge_art("kick", "moderator"), Some("kick-moderator"));
        assert_eq!(badge_art("kick", "sub_gifter/25"), Some("kick-gift-25"));
        assert_eq!(badge_art("youtube", "owner"), Some("youtube-owner"));
        assert_eq!(badge_art("tiktok", "tiktok:host"), Some("tiktok-host"));
        // Twitch has real pictures only; another platform's art is never used for it.
        assert_eq!(badge_art("twitch", "moderator"), None);
        assert_eq!(badge_art("kick", "tiktok:host"), None);
    }

    #[test]
    fn the_view_is_set_by_an_operation_and_a_hidden_chat_leaves_it() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(json!({"actions": []}));
            engine.dev_mode();
            engine.change(|config| config.window.chat.save_history = true);
            engine
                .inject_chat("twitch", "Ana", "ana", "viewer", "hi", &json!({}))
                .unwrap();
            let page = |engine: &Rc<Engine>| read(engine, &json!({})).unwrap()["chat"].clone();
            assert_eq!(page(&engine)["view"], "all");
            assert!(request_sync(&engine, json!({"op": "view", "view": "nope"})).is_err());
            request_sync(&engine, json!({"op": "view", "view": "twitch"})).unwrap();
            assert_eq!(page(&engine)["view"], "twitch");
            assert_eq!(page(&engine)["platforms"][0]["present"], true);
            // Hiding the chat takes it out of the choices, and the view falls back to all together.
            request_sync(&engine, json!({"op": "show", "platform": "twitch", "shown": false})).unwrap();
            assert_eq!(page(&engine)["platforms"][0]["present"], false);
            assert_eq!(page(&engine)["view"], "all");
            assert!(request_sync(&engine, json!({"op": "reconnect", "platform": "nope"})).is_err());
        });
    }

    #[test]
    fn the_box_lists_commands_after_a_slash_and_names_after_an_at() {
        let users = vec!["Pedro".to_owned(), "pam".to_owned(), "ana".to_owned()];
        let slash = suggest(&users, "twitch", "/tim", 4, true);
        assert_eq!(slash["mention"], false);
        assert_eq!(slash["rows"][0]["fill"], "/timeout");
        assert_eq!(slash["rows"][0]["more"], true);
        assert_eq!(slash["start"], 0);
        // A platform without commands lists none.
        assert!(suggest(&users, "youtube", "/tim", 4, true)["rows"]
            .as_array()
            .unwrap()
            .is_empty());
        // Names narrow by what is typed, ignoring case, from the word at the cursor.
        let at = suggest(&users, "twitch", "hi @p and", 5, true);
        assert_eq!(at["mention"], true);
        assert_eq!(at["start"], 3);
        let fills: Vec<&str> = at["rows"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|row| row["fill"].as_str())
            .collect();
        assert_eq!(fills, ["@Pedro", "@pam"]);
        assert!(suggest(&users, "twitch", "plain words", 11, true)["rows"]
            .as_array()
            .unwrap()
            .is_empty());
    }

    #[test]
    fn our_own_names_are_what_makes_a_mention() {
        let mut config = crate::Config::default();
        assert!(my_names(&config).is_empty());
        config.kick.bot = Some(crate::kick::KickAccount {
            username: "@Helper".into(),
            ..Default::default()
        });
        assert_eq!(my_names(&config), ["helper"]);
    }

    #[test]
    fn emotes_stuck_to_brackets_are_found_and_other_words_stay_text() {
        let known = |word: &str| match word {
            "RainTime" | "PETPET" | "Kappa" => Some(format!("https://e.test/{word}")),
            _ => None,
        };
        let parts = build_parts("RainTime[PETPET] hi", &known, None);
        let shown: Vec<String> = parts
            .iter()
            .map(|part| {
                part["e"].as_str().map_or_else(
                    || format!("t:{}", part["t"].as_str().unwrap_or("")),
                    |name| format!("e:{name}"),
                )
            })
            .collect();
        assert_eq!(shown, ["e:RainTime", "t:[", "e:PETPET", "t:] hi"]);
        // As on the platforms, an emote is a word of its own: punctuation after it makes it text.
        let parts = build_parts("Kappa! (hi)", &known, None);
        assert!(parts.iter().all(|part| part["e"].is_null()), "{parts:?}");
        // The big one is the word asked for.
        let parts = build_parts("a Kappa", &known, Some(1));
        assert_eq!(parts[1]["big"], true);
    }

    #[test]
    fn the_view_is_the_saved_choice_or_all_together() {
        let mut config = crate::Config::default();
        let present = ["twitch", "kick"];
        assert_eq!(view(&config, &present), "all");
        config.window.chat_view = "side".into();
        assert_eq!(view(&config, &present), "side");
        // Older versions saved the words they showed.
        config.window.chat_view = tr("chat.view_side_by_side").into();
        assert_eq!(view(&config, &present), "side");
        config.window.chat_view = "Kick".into();
        assert_eq!(view(&config, &present), "kick");
        // A chat that is not there shows all together.
        config.window.chat_view = "youtube".into();
        assert_eq!(view(&config, &present), "all");
    }

    #[test]
    fn sending_checks_the_text_and_where_it_goes_and_dev_mode_keeps_it() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(json!({"actions": []}));
            engine.dev_mode();
            engine.change(|config| config.window.chat.save_history = true);
            assert!(request_sync(&engine, json!({"op": "send", "text": "   "})).is_err());
            assert!(request_sync(&engine, json!({"op": "send", "text": "x".repeat(3000)})).is_err());
            // Nobody to send to.
            assert!(request_sync(&engine, json!({"op": "send", "text": "hi"})).is_err());
            assert!(request_sync(&engine, json!({"op": "send", "platform": "twitch", "text": "hi"})).is_err());
            engine.change(|config| {
                config.twitch.broadcaster = Some(Default::default());
            });
            engine.simulate_chat_connection("twitch", Some(true));
            let sent = request_sync(
                &engine,
                json!({"op": "send", "platform": "twitch", "text": "hello\nthere"}),
            )
            .unwrap();
            assert_eq!(sent["sent"], json!(["twitch"]));
            let out = engine.dev_take().unwrap_or_default();
            assert!(
                out.iter().any(|message| message.to_string().contains("hello there")),
                "{out:?}"
            );
            let all = request_sync(&engine, json!({"op": "send", "text": "to everyone"})).unwrap();
            assert_eq!(all["sent"], json!(["twitch"]));
            assert!(request_sync(&engine, json!({"op": "nothing"})).is_err());
        });
    }

    /// AutoMod's held messages show in the chat while we moderate, and Allow or Deny takes them off.
    #[test]
    fn held_messages_wait_for_a_moderator_and_leave_when_decided() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(json!({"actions": []}));
            engine.dev_mode();
            let held = json!({"messageId": "h1", "user": "Ana", "userId": "5", "rawInput": "rude", "category": "hostility", "level": 3});
            engine.note_held(crate::twitch::T_AUTOMOD_MESSAGE_HELD, held.as_object().unwrap());
            crate::roles::clear("twitch");
            assert!(held_of(&engine).is_empty(), "only a moderator sees what is held");
            crate::roles::set("twitch", crate::roles::Role::Moderator, "me");
            let shown = held_of(&engine);
            assert_eq!(
                (shown[0]["msgId"].clone(), shown[0]["user"].clone()),
                (json!("h1"), json!("Ana"))
            );
            assert!(shown[0]["title"].as_str().unwrap().contains("hostility"));
            assert!(request_sync(&engine, json!({"op": "held", "msgId": "nope", "allow": true})).is_err());
            request_sync(&engine, json!({"op": "held", "msgId": "h1", "allow": true})).unwrap();
            assert!(held_of(&engine).is_empty());
            // Another moderator decided first: the update takes it away too.
            engine.note_held(crate::twitch::T_AUTOMOD_MESSAGE_HELD, held.as_object().unwrap());
            engine.note_held(crate::twitch::T_AUTOMOD_MESSAGE_UPDATED, held.as_object().unwrap());
            assert!(held_of(&engine).is_empty());
            crate::roles::clear("twitch");
        });
    }

    /// A card also lifts a ban Streamerz made on YouTube, and the owner makes moderators; dev mode
    /// keeps it as a note.
    #[test]
    fn a_card_unbans_youtube_and_the_owner_makes_moderators() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(json!({"actions": []}));
            engine.dev_mode();
            engine.change(|config| {
                config.window.chat.save_history = true;
                config.youtube.broadcaster = Some(crate::youtube::YouTubeAccount {
                    channel_id: "owner".into(),
                    ..Default::default()
                });
            });
            crate::core::moderation::remember_youtube(&engine, "ban1", "UCana", "chat", None);
            engine
                .inject_chat("youtube", "Ana", "UCana", "viewer", "hi", &json!({}))
                .unwrap();
            let line = |engine: &Rc<Engine>| {
                read(engine, &json!({})).unwrap()["chat"]["lines"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|line| line["userId"] == "UCana")
                    .unwrap()
                    .clone()
            };
            let seq = line(&engine)["seq"].clone();
            crate::roles::set("youtube", crate::roles::Role::Moderator, "UCmod");
            let line = |engine: &Rc<Engine>| {
                let line = line(engine);
                let line = line_of(engine, &json!({"seq": line["seq"]})).unwrap();
                card_extras(engine, &line)
            };
            assert_eq!(
                line(&engine),
                vec!["unban"],
                "a moderator lifts the ban, but doesn't make moderators"
            );
            crate::roles::set("youtube", crate::roles::Role::Broadcaster, "UCowner");
            assert_eq!(line(&engine), vec!["unban", "mod"]);
            request_sync(&engine, json!({"op": "act", "seq": seq, "act": "mod"})).unwrap();
            assert!(
                request_sync(&engine, json!({"op": "act", "seq": seq, "act": "unmod"})).is_err(),
                "not a moderator yet"
            );
            crate::roles::clear("youtube");
        });
    }

    #[test]
    fn moderation_is_limited_to_what_our_role_allows_and_bans_ask_first() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(json!({"actions": []}));
            engine.dev_mode();
            engine.change(|config| config.window.chat.save_history = true);
            engine
                .inject_chat("twitch", "ana", "ana", "viewer", "rude", &json!({}))
                .unwrap();
            let seq = read(&engine, &json!({})).unwrap()["chat"]["lines"]
                .as_array()
                .unwrap()
                .iter()
                .find(|line| line["user"] == "ana")
                .unwrap()["seq"]
                .clone();
            // Not logged in: nothing but copy and nothing moderated.
            crate::roles::clear("twitch");
            let denied = request_sync(&engine, json!({"op": "act", "seq": seq, "act": "delete"}));
            assert!(denied.is_err());
            crate::roles::set("twitch", crate::roles::Role::Broadcaster, "owner");
            let page = read(&engine, &json!({})).unwrap();
            let acts = page["chat"]["lines"]
                .as_array()
                .unwrap()
                .iter()
                .find(|line| line["user"] == "ana")
                .unwrap()["acts"]
                .clone();
            assert!(acts.as_array().unwrap().iter().any(|act| act == "timeout"), "{acts}");
            assert!(request_sync(&engine, json!({"op": "act", "seq": seq, "act": "timeout", "secs": 0})).is_err());
            assert!(request_sync(&engine, json!({"op": "act", "seq": seq, "act": "nonsense"})).is_err());
            assert!(request_sync(&engine, json!({"op": "act", "seq": 999_999, "act": "ban"})).is_err());
            // A ban waits for the answer to its prompt.
            let asked = request_sync(&engine, json!({"op": "act", "seq": seq, "act": "ban"})).unwrap();
            assert_eq!(asked["asked"], true);
            assert!(!crate::core::prompts::list().is_empty());
            crate::roles::clear("twitch");
        });
    }

    // TikTok had no moderation in the chat; its mutes and blocks follow what TikTok grants us.
    #[test]
    fn tiktok_lines_mute_and_block_as_far_as_tiktok_lets_us() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(json!({"actions": []}));
            engine.dev_mode();
            engine
                .inject_chat("tiktok", "ana", "111", "viewer", "rude", &json!({}))
                .unwrap();
            let acts = |engine: &Rc<Engine>| {
                let page = read(engine, &json!({})).unwrap();
                let line = page["chat"]["lines"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|line| line["user"] == "ana")
                    .unwrap()
                    .clone();
                let seq = line["seq"].as_u64().unwrap();
                let extras = card_extras(engine, &line_of(engine, &json!({"seq": seq})).unwrap());
                (line["acts"].clone(), extras, seq)
            };
            crate::roles::set("tiktok", crate::roles::Role::Viewer, "me");
            let (line, extras, seq) = acts(&engine);
            assert!(
                !line
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|a| a == "timeout" || a == "ban" || a == "delete"),
                "{line}"
            );
            assert!(extras.is_empty());
            // A moderator TikTok lets mute but not block.
            crate::roles::set("tiktok", crate::roles::Role::Moderator, "me");
            crate::core::moderation_tiktok::set_test_rights(&engine, true, false);
            let (line, extras, _) = acts(&engine);
            let line: Vec<&str> = line.as_array().unwrap().iter().filter_map(Value::as_str).collect();
            assert!(
                line.contains(&"timeout") && !line.contains(&"ban") && !line.contains(&"delete"),
                "{line:?}"
            );
            assert_eq!(extras, vec!["unmute"]);
            // Any timeout is taken (it becomes one of TikTok's mutes), 0 is the whole live.
            assert!(request_sync(&engine, json!({"op": "act", "seq": seq, "act": "timeout", "secs": 0})).is_ok());
            // Dev mode keeps it, in TikTok's words.
            let page = read(&engine, &json!({})).unwrap();
            assert!(
                page["chat"]["lines"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|line| line["text"] == "(dev, not sent) /mute ana 0"),
                "{}",
                page["chat"]["lines"]
            );
            assert!(
                request_sync(&engine, json!({"op": "act", "seq": seq, "act": "ban"})).is_err(),
                "no block right"
            );
            // The host may do everything.
            crate::roles::set("tiktok", crate::roles::Role::Broadcaster, "me");
            let (line, _, _) = acts(&engine);
            assert!(line.as_array().unwrap().iter().any(|a| a == "ban"));
            let texts = texts();
            assert_eq!(texts["timeoutsTiktok"][4][0], 0, "the whole live is the last choice");
            crate::roles::clear("tiktok");
            crate::core::moderation_tiktok::set_test_rights(&engine, false, false);
        });
    }

    // A ban made by mistake on Twitch or Kick couldn't be lifted from the chat.
    #[test]
    fn a_twitch_or_kick_moderator_lifts_a_ban_from_the_card() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(json!({"actions": []}));
            engine.dev_mode();
            for platform in ["twitch", "kick"] {
                engine
                    .inject_chat(platform, "bob", "222", "viewer", "hi", &json!({}))
                    .unwrap();
                let page = read(&engine, &json!({})).unwrap();
                let seq = page["chat"]["lines"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|line| line["user"] == "bob" && line["platform"] == platform)
                    .unwrap()["seq"]
                    .as_u64()
                    .unwrap();
                let line = line_of(&engine, &json!({"seq": seq})).unwrap();
                crate::roles::set(platform, crate::roles::Role::Viewer, "me");
                assert!(!card_extras(&engine, &line).contains(&"unban"));
                crate::roles::set(platform, crate::roles::Role::Moderator, "me");
                assert!(card_extras(&engine, &line).contains(&"unban"), "{platform}");
                assert!(request_sync(&engine, json!({"op": "act", "seq": seq, "act": "unban"})).is_ok());
                // Twitch's warning, with the reason it shows them (Kick has none).
                let warn = request_sync(
                    &engine,
                    json!({"op": "act", "seq": seq, "act": "warn", "reason": " spam "}),
                );
                assert_eq!(warn.is_ok(), platform == "twitch", "{platform}: {warn:?}");
                crate::roles::clear(platform);
            }
            let page = read(&engine, &json!({})).unwrap();
            let notes: Vec<&str> = page["chat"]["lines"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|line| line["text"].as_str())
                .collect();
            assert!(notes.contains(&"(dev, not sent) /warn bob spam"), "{notes:?}");
        });
    }

    #[test]
    fn the_sender_follows_the_pick_and_the_modes_name_their_platform() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(json!({"actions": []}));
            engine.dev_mode();
            engine.change(|config| {
                config.window.chat.save_history = true;
                config.twitch.broadcaster = Some(crate::twitch::TwitchAccount {
                    display_name: "Owner".into(),
                    ..Default::default()
                });
                config.twitch.bot = Some(crate::twitch::TwitchAccount {
                    display_name: "Helper".into(),
                    ..Default::default()
                });
            });
            let twitch = |engine: &Rc<Engine>| read(engine, &json!({})).unwrap()["chat"]["platforms"][0].clone();
            // With both logged in, the chat sends as the bot until the broadcaster is picked.
            let platform = twitch(&engine);
            assert_eq!(
                (platform["sender"]["name"].as_str(), platform["sender"]["role"].as_str()),
                (Some("Helper"), Some("bot"))
            );
            assert!(platform["sender"]["tip"].as_str().unwrap().contains("Helper"));
            assert_eq!(platform["senders"][1]["current"], true);
            request_sync(
                &engine,
                json!({"op": "sender", "platform": "twitch", "broadcaster": true}),
            )
            .unwrap();
            let platform = twitch(&engine);
            assert_eq!(platform["sender"]["name"], "Owner");
            assert_eq!(platform["senders"][0]["current"], true);
            // Without the broadcaster, the bot is all there is, whatever was picked.
            engine.change(|config| config.twitch.broadcaster = None);
            assert_eq!(twitch(&engine)["sender"]["name"], "Helper");
            // Nobody logged in: no name, and the tip says so.
            engine.change(|config| config.twitch.bot = None);
            let platform = twitch(&engine);
            assert!(platform["sender"]["name"].is_null());
            assert!(platform["senders"]
                .as_array()
                .unwrap()
                .iter()
                .all(|choice| choice["name"].is_null()));
            // Modes show for a connected platform that has some.
            engine.set_chat_modes(
                "twitch",
                Some(crate::engine::ChatModes {
                    emote_only: true,
                    slow_seconds: Some(5),
                    ..Default::default()
                }),
            );
            engine.set_chat_modes(
                "kick",
                Some(crate::engine::ChatModes {
                    emote_only: false,
                    slow_seconds: None,
                    ..Default::default()
                }),
            );
            assert!(read(&engine, &json!({})).unwrap()["chat"]["modes"]
                .as_array()
                .unwrap()
                .is_empty());
            engine.simulate_chat_connection("twitch", Some(true));
            let modes = read(&engine, &json!({})).unwrap()["chat"]["modes"].clone();
            assert_eq!(modes.as_array().unwrap().len(), 1, "{modes}");
            assert_eq!(modes[0], "Twitch: Emote-only mode, Slow mode (5s)");
            request_sync(&engine, json!({"op": "show", "platform": "twitch", "shown": false})).unwrap();
            assert!(read(&engine, &json!({})).unwrap()["chat"]["modes"]
                .as_array()
                .unwrap()
                .is_empty());
        });
    }

    #[test]
    fn the_emote_picker_lists_tabs_searches_every_tab_and_keeps_favorites() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(json!({"actions": []}));
            engine.dev_mode();
            engine.change(|config| config.window.chat.save_history = false);
            // The picker is off with the chat history.
            assert!(request_sync(&engine, json!({"op": "emotes", "platform": "twitch"})).is_err());
            engine.change(|config| config.window.chat.save_history = true);
            assert!(request_sync(&engine, json!({"op": "emotes", "platform": "nowhere"})).is_err());
            let page = request_sync(
                &engine,
                json!({"op": "emotes", "platform": "tiktok", "provider": "emoji"}),
            )
            .unwrap();
            let picker = &page["emotes"];
            let tabs: Vec<&str> = picker["tabs"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|tab| tab["id"].as_str())
                .collect();
            assert_eq!(tabs, ["favorites", "platform", "emoji"]);
            assert_eq!(picker["active"], "emoji");
            let first = &picker["sections"][0]["emotes"][0];
            assert!(first[1].as_str().unwrap().starts_with("https://"), "{first}");
            assert!(picker["sections"][0]["emotes"].as_array().unwrap().len() <= 500);
            // An unknown tab falls back to the platform's own, else the first.
            let page = request_sync(
                &engine,
                json!({"op": "emotes", "platform": "twitch", "provider": "nope"}),
            )
            .unwrap();
            assert_eq!(page["emotes"]["active"], "platform");
            // A search finds by name across the tabs (an emoji's name is the emoji), once per name.
            let page = request_sync(
                &engine,
                json!({"op": "emotes", "platform": "tiktok", "query": " \u{1F600} "}),
            )
            .unwrap();
            let sections = page["emotes"]["sections"].as_array().unwrap();
            assert!(!sections.is_empty());
            assert!(sections
                .iter()
                .flat_map(|section| section["emotes"].as_array().unwrap())
                .all(|emote| emote[0].as_str().unwrap().contains('\u{1F600}')));
            // Favorites toggle by name and come back in the favorites tab.
            assert!(request_sync(&engine, json!({"op": "favorite"})).is_err());
            request_sync(
                &engine,
                json!({"op": "favorite", "name": "Kappa", "url": "https://x/k.png"}),
            )
            .unwrap();
            let page = request_sync(
                &engine,
                json!({"op": "emotes", "platform": "twitch", "provider": "favorites"}),
            )
            .unwrap();
            assert_eq!(page["emotes"]["favorites"][0], "Kappa");
            assert_eq!(page["emotes"]["sections"][0]["emotes"][0][0], "Kappa");
            request_sync(&engine, json!({"op": "favorite", "name": "Kappa"})).unwrap();
            assert!(engine.config().window.favorite_emotes.is_empty());
        });
    }

    #[test]
    fn a_community_person_gets_the_same_card_and_moderation_without_a_chat_line() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(json!({"actions": []}));
            engine.dev_mode();
            engine.change(|config| config.window.chat.save_history = true);
            engine
                .inject_chat("twitch", "Ana", "ana", "viewer", "hello", &json!({}))
                .unwrap();
            assert!(request_sync(&engine, json!({"op": "card"})).is_err());
            assert!(request_sync(&engine, json!({"op": "card", "platform": "twitch"})).is_err());
            assert!(request_sync(&engine, json!({"op": "card", "platform": "twitch", "userId": "nobody"})).is_err());
            let card = request_sync(&engine, json!({"op": "card", "platform": "twitch", "userId": "ana"})).unwrap();
            assert_eq!(card["card"]["userId"], "ana");
            assert_eq!(card["card"]["platform"], "twitch");
            // The card carries what a frontend needs to draw it as the platforms do: an id, groups, and what
            // they said as lines (words and badges), not bare text.
            assert_eq!(card["card"]["id"], "twitch|ana");
            assert!(card["card"]["groups"].is_array());
            assert!(card["card"]["details"]
                .as_array()
                .unwrap()
                .iter()
                .any(|row| row["key"] == "userId"));
            assert_eq!(card["card"]["messages"][0]["parts"][0]["t"], "hello");
            // Asking ahead only starts the platform's lookup.
            let ahead = request_sync(
                &engine,
                json!({"op": "card", "platform": "twitch", "userId": "ana", "prefetch": true}),
            )
            .unwrap();
            assert_eq!(ahead["accepted"], true);
            // A message of theirs is never offered from their card.
            crate::roles::set("twitch", crate::roles::Role::Broadcaster, "owner");
            let card = request_sync(&engine, json!({"op": "card", "platform": "twitch", "userId": "ana"})).unwrap();
            let acts: Vec<&str> = card["card"]["acts"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(Value::as_str)
                .collect();
            assert!(
                acts.contains(&"timeout") && acts.contains(&"ban") && !acts.contains(&"delete"),
                "{acts:?}"
            );
            let asked = request_sync(
                &engine,
                json!({"op": "act", "platform": "twitch", "userId": "ana", "act": "ban"}),
            )
            .unwrap();
            assert_eq!(asked["asked"], true);
            assert!(request_sync(
                &engine,
                json!({"op": "act", "platform": "twitch", "userId": "ana", "act": "delete"})
            )
            .is_err());
            crate::roles::clear("twitch");
        });
    }

    #[test]
    fn previews_are_lazy_filtered_and_shared_with_the_user_card() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(json!({"actions":[]}));
            engine.dev_mode();
            engine.change(|c| c.window.chat.save_history = true);
            let text="Watch (https://youtu.be/dQw4w9WgXcQ?si=test), https://youtu.be/dQw4w9WgXcQ https://www.twitch.tv/videos/123 https://soundcloud.com/forss/flickermood";
            let mut line = Line {
                platform: "twitch".into(),
                text: text.into(),
                ..Default::default()
            };
            let show = Show {
                read_links: true,
                time: true,
                badges: 0,
            };
            let model = |line: &Line| line_model(&engine, line, false, false, &show);
            line.deleted = true;
            assert!(model(&line)["links"].is_null());
            line.deleted = false;
            line.note = true;
            assert!(model(&line)["links"].is_null());
            line.note = false;
            line.event = "Follow".into();
            assert!(model(&line)["links"].is_null());
            line.event.clear();
            assert_eq!(overlay_line(&engine, &line, "")["links"][0]["state"], "plain");
            engine
                .inject_chat("twitch", "Sam", "23", "viewer", text, &json!({}))
                .unwrap();
            let first = read(&engine, &json!({})).unwrap()["chat"].clone();
            let links = &first["lines"][0]["links"];
            assert_eq!(links.as_array().unwrap().len(), 2);
            assert_eq!(
                links[0],
                json!({"site":"youtube","siteName":"YouTube","kind":"video",
                "url":"https://www.youtube.com/watch?v=dQw4w9WgXcQ","state":"pending","title":"","by":"","thumb":"","duration":0})
            );
            assert_eq!(links[1]["state"], "plain");
            let person = card(&engine, &json!({"seq":first["seq"]})).await.unwrap();
            assert_eq!(&person["card"]["messages"][0]["links"], links);
            let settings = options(&engine);
            assert_eq!(settings[2]["rows"].as_array().unwrap().len(), 7);
            set_option(&engine, "chat_links_youtube", &json!(false)).unwrap();
            assert_eq!(model(&line)["links"][0]["site"], "twitch");
            set_option(&engine, "chat_links", &json!(false)).unwrap();
            assert!(model(&line)["links"].is_null());
            assert!(set_option(&engine, "chat_links_fake", &json!(true)).is_err());
            assert!(set_option(&engine, "chat_links_off", &json!(["bogus"])).is_err());
            let request =
                json!({"gen":first["gen"],"seq":first["seq"],"have":1,"look":first["look"],"trimmed":first["trimmed"]});
            let refresh = read(&engine, &request).unwrap();
            assert_eq!(refresh["chat"]["reset"], true);
            assert!(refresh["chat"]["lines"][0]["links"].is_null());
            tokio::task::yield_now().await;
        });
    }

    #[test]
    fn the_options_dialog_changes_the_limits_within_range_and_the_shown_chats() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(json!({"actions": []}));
            engine.change(|config| config.window.chat.save_history = true);
            let sections = options(&engine);
            assert_eq!(sections.len(), 3);
            set_option(&engine, "per_platform", &json!("250")).unwrap();
            assert_eq!(engine.config().window.chat.per_platform, 250);
            set_option(&engine, "total", &json!(99_999)).unwrap();
            assert_eq!(engine.config().window.chat.total, crate::ChatLimits::MOST);
            set_option(&engine, "lifetime", &json!(60)).unwrap();
            set_option(&engine, "fade_out", &json!(0)).unwrap();
            assert_eq!(engine.config().window.chat.fade_out, 0);
            assert!(set_option(&engine, "per_platform", &json!("many")).is_err());
            set_option(&engine, "chat_time", &json!(false)).unwrap();
            assert!(engine.config().window.chat_no_time);
            set_option(&engine, "show_kick", &json!(false)).unwrap();
            assert_eq!(engine.config().window.chat_hidden, vec!["kick".to_owned()]);
            set_option(&engine, "show_kick", &json!(true)).unwrap();
            assert!(engine.config().window.chat_hidden.is_empty());
            assert!(set_option(&engine, "show_nowhere", &json!(true)).is_err());
            set_option(&engine, "keep_history", &json!(false)).unwrap();
            assert!(!engine.config().window.chat.save_history);
            let fresh = read(&engine, &json!({})).unwrap();
            assert_eq!(fresh["chat"]["history"], false);
            assert_eq!(fresh["chat"]["canEnableHistory"], true);
            set_option(&engine, "keep_history", &json!(true)).unwrap();
            assert!(engine.config().window.chat.save_history);
            assert_eq!(options(&engine)[1]["rows"].as_array().unwrap().len(), 6);
        });
    }

    #[test]
    fn only_the_twitch_power_up_marks_an_emote_as_big() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(json!({"actions": [], "window": {"chatSmallEmotes": false}}));
            engine.change(|config| config.window.chat.save_history = true);
            for kind in ["text", "power_ups_gigantified_emote"] {
                engine
                    .inject_chat(
                        "twitch",
                        "chatter",
                        "",
                        "",
                        "Kappa Kappa",
                        &json!({
                            "args": {"messageType": kind}, "emotes": [["Kappa", "https://example.test/kappa"]]
                        }),
                    )
                    .unwrap();
            }
            let model = read(&engine, &json!({})).unwrap();
            let sizes = |at: usize| {
                model["chat"]["lines"][at]["parts"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter(|part| part["e"] == "Kappa")
                    .map(|part| part["big"] == true)
                    .collect::<Vec<_>>()
            };
            assert_eq!(sizes(0), [false, false]);
            assert_eq!(sizes(1), [false, true]);
        });
    }

    #[test]
    fn the_picker_line_is_what_you_send_most_and_can_still_send() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(json!({"actions": []}));
            engine.dev_mode();
            engine.change(|config| {
                config.window.chat.save_history = true;
                config.twitch.broadcaster = Some(Default::default());
            });
            engine.simulate_chat_connection("twitch", Some(true));
            // Someone else's emote, seen in chat: not the user's to send.
            engine
                .inject_chat(
                    "twitch",
                    "viewer",
                    "",
                    "viewer",
                    "theirSub hi",
                    &json!({"emotes": [["theirSub", "https://x/their.png"]]}),
                )
                .unwrap();
            assert!(preview(&engine, "twitch", "theirSub ok").is_empty());
            let page = request_sync(
                &engine,
                json!({"op": "emotes", "platform": "twitch", "provider": "platform"}),
            )
            .unwrap();
            assert!(!page.to_string().contains("theirSub"), "{page}");
            assert_eq!(page["emotes"]["frequent"], json!([]));
            for text in ["\u{1F602} \u{1F602} theirSub", "\u{1F44D}", "\u{1F602}"] {
                request_sync(&engine, json!({"op": "send", "platform": "twitch", "text": text})).unwrap();
            }
            let page = request_sync(&engine, json!({"op": "emotes", "platform": "twitch"})).unwrap();
            let names: Vec<&str> = page["emotes"]["frequent"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|emote| emote[0].as_str())
                .collect();
            assert_eq!(names, ["\u{1F602}", "\u{1F44D}"]);
            // Counted for the platform it went to only.
            let kick = request_sync(&engine, json!({"op": "emotes", "platform": "kick"})).unwrap();
            assert_eq!(kick["emotes"]["frequent"], json!([]));
        });
    }

    #[test]
    fn counting_keeps_the_most_used_when_the_list_is_full() {
        let mut list = Vec::new();
        let part = |name: &str| json!({"e": name, "u": format!("https://x/{name}.png")});
        count_use(&mut list, "twitch", &[part("a"), part("a"), json!({"t": " "})]);
        count_use(&mut list, "kick", &[part("a")]);
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].count, 2);
        for at in 0..MOST_USED_KEPT {
            count_use(&mut list, "twitch", &[part(&format!("n{at}"))]);
        }
        assert_eq!(list.len(), MOST_USED_KEPT);
        assert!(list.iter().any(|used| used.name == "a" && used.count == 2));
        assert!(list.iter().any(|used| used.name == format!("n{}", MOST_USED_KEPT - 1)));
    }

    #[test]
    fn a_sent_message_is_pending_until_the_platform_copy_comes() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(json!({"actions": []}));
            engine.change(|config| {
                config.window.chat.save_history = true;
                config.kick.broadcaster = Some(crate::kick::KickAccount {
                    user_id: 9999,
                    username: "streamer".into(),
                    token: Default::default(),
                });
            });
            engine.send_chat_list(&["kick"], "on its way", false, true, None);
            let page = read(&engine, &json!({})).unwrap();
            let line = page["chat"]["lines"].as_array().unwrap().last().cloned().unwrap();
            assert_eq!(line["pending"], true);
            assert_eq!(line["acts"], json!(["copy"]));
            // Kick's own copy of it.
            engine
                .inject_chat("kick", "streamer", "9999", "broadcaster", "on its way", &json!({}))
                .unwrap();
            let page = read(&engine, &json!({})).unwrap();
            let lines = page["chat"]["lines"].as_array().unwrap();
            assert_eq!(lines.len(), 1, "the copy took the pending line's place");
            assert!(lines[0]["pending"].is_null());
        });
    }

    #[test]
    fn a_missing_frequent_emote_does_not_hide_a_sendable_copy() {
        let mut config = crate::Config::default();
        let name = "SharedEmote";
        let url = "https://example.test/emote.png";
        config.window.emote_use = vec![
            crate::EmoteUse {
                platform: "twitch".into(),
                name: name.into(),
                url: url.into(),
                count: 10,
            },
            crate::EmoteUse {
                platform: "kick".into(),
                name: name.into(),
                url: url.into(),
                count: 5,
            },
        ];
        let can_send = |used: &crate::EmoteUse| used.platform == "kick";
        assert_eq!(most_used(&config, "all", can_send), [json!([name, url])]);
        assert!(most_used(&config, "twitch", can_send).is_empty());
    }

    #[test]
    fn a_pins_time_left_reads_as_a_clock() {
        assert_eq!(left_clock(125_000), "2:05");
        assert_eq!(left_clock(1), "0:01");
        assert_eq!(left_clock(3_729_000), "1:02:09");
    }

    #[test]
    fn polls_and_pins_and_deleted_original_are_read() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(json!({"actions": []}));
            engine.change(|config| config.window.chat.save_history = true);
            let poll = crate::engine::chatlog::Poll {
                platform: "twitch".into(),
                id: "poll1".into(),
                title: "Best color?".into(),
                prediction: false,
                choices: vec![("Red".into(), 10), ("Blue".into(), 30)],
                ends: Some(crate::fmt::now_ms() + 60_000),
                over: None,
            };
            engine.chat_poll(poll);
            let data = read(&engine, &json!({})).unwrap();
            let polls = data["chat"]["polls"].as_array().unwrap();
            assert_eq!(polls.len(), 1);
            assert_eq!(polls[0]["title"], "Best color?");
            assert_eq!(polls[0]["choices"][1]["share"], 0.75);

            let _ = engine.inject_chat("twitch", "mod", "mod", "moderator", "deleted message text", &json!({}));
            let line = engine.chat_line(engine.chat_last_seq()).unwrap();
            engine.chat_remove("twitch", &line.msg_id, "");
            let read_data = read(&engine, &json!({})).unwrap();
            let lines = read_data["chat"]["lines"].as_array().unwrap();
            let deleted_line = lines.last().unwrap();
            assert_eq!(deleted_line["deleted"], true);
            assert_eq!(deleted_line["original"], "deleted message text");
        });
    }

    #[test]
    fn split_around_brackets_ignores_kick_emote_tokens() {
        let lookup = |_: &str| Some("https://example.com/emote.png".into());
        assert_eq!(split_around_brackets("[emote:4055795:GnomeDisco]", &lookup), None);
        assert!(split_around_brackets("hi[RainTime]", &lookup).is_some());
    }

    #[test]
    fn user_card_can_be_looked_up_by_username() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(json!({"actions": []}));
            engine.change(|config| config.window.chat.save_history = true);
            let _ = engine.inject_chat(
                "kick",
                "PedroZamecki",
                "12345",
                "broadcaster",
                "hello world",
                &json!({}),
            );
            let card = request_sync(
                &engine,
                json!({"op": "card", "platform": "kick", "user": "PedroZamecki"}),
            )
            .unwrap();
            assert_eq!(card["card"]["user"], "PedroZamecki");
            assert_eq!(card["card"]["userId"], "12345");
            assert_eq!(card["card"]["platform"], "kick");

            // Mention with @ prefix also works
            let card_at = request_sync(
                &engine,
                json!({"op": "card", "platform": "kick", "user": "@PedroZamecki"}),
            )
            .unwrap();
            assert_eq!(card_at["card"]["user"], "PedroZamecki");
            engine
                .inject_chat("youtube", "@Ágata", "UCaBc", "viewer", "hello", &json!({}))
                .unwrap();
            let card = request_sync(&engine, json!({"op":"card", "platform":"youtube", "user":"@ágata"})).unwrap();
            assert_eq!(card["card"]["userId"], "UCaBc");
        });
    }

    #[test]
    fn preview_supports_all_platform_feed() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(json!({"actions": []}));
            let empty = preview(&engine, "all", "plain message without emotes");
            assert!(empty.is_empty());

            // A kick emote token preview
            let kick_tag_preview = preview(&engine, "all", "[emote:4055795:GnomeDisco]");
            assert!(!kick_tag_preview.is_empty());
        });
    }

    #[test]
    fn chat_send_enforces_twitch_500_char_limit_and_allows_slash_commands() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(json!({"actions": []}));
            engine.dev_mode();
            engine.change(|config| {
                config.window.chat.save_history = true;
                config.twitch.broadcaster = Some(crate::twitch::TwitchAccount {
                    display_name: "Owner".into(),
                    ..Default::default()
                });
            });
            engine.simulate_chat_connection("twitch", Some(true));

            let ok_500 = "a".repeat(500);
            assert!(request_sync(&engine, json!({"op": "send", "platform": "twitch", "text": ok_500})).is_ok());

            let too_long = "a".repeat(501);
            let err = request_sync(&engine, json!({"op": "send", "platform": "twitch", "text": too_long})).unwrap_err();
            assert_eq!(err, tr("chat.twitch_too_long"));

            let long_emoji = "😀".repeat(501);
            assert_eq!(
                request_sync(&engine, json!({"op": "send", "platform": "twitch", "text": long_emoji})).unwrap_err(),
                tr("chat.twitch_too_long")
            );

            // /me goes out as a chat message and stays subject to the 500-char limit.
            let long_me = format!("/me {}", "a".repeat(500));
            assert_eq!(
                request_sync(&engine, json!({"op": "send", "platform": "twitch", "text": long_me})).unwrap_err(),
                tr("chat.twitch_too_long")
            );

            // Real slash commands bypass the plain chat length limit.
            let long_cmd = format!("/announce {}", "a".repeat(505));
            assert!(request_sync(&engine, json!({"op": "send", "platform": "twitch", "text": long_cmd})).is_ok());
        });
    }

    #[test]
    fn stale_or_deleted_reply_falls_back_to_plain_send_and_notifies_user() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(json!({"actions": []}));
            engine.dev_mode();
            engine.change(|config| {
                config.window.chat.save_history = true;
                config.twitch.broadcaster = Some(crate::twitch::TwitchAccount {
                    display_name: "Owner".into(),
                    ..Default::default()
                });
            });
            engine.simulate_chat_connection("twitch", Some(true));

            // 1. Reply to a seq that is no longer in the chat log.
            let res = request_sync(
                &engine,
                json!({"op": "send", "platform": "twitch", "text": "hello anyway", "replySeq": 999_999}),
            )
            .unwrap();
            assert_eq!(res["sent"], json!(["twitch"]));
            assert_eq!(res["notice"], tr("chat.reply_left_log"));
            let out = engine.dev_take().unwrap();
            assert!(out
                .iter()
                .any(|m| m["platform"] == "twitch" && m["text"] == "hello anyway"));
            let lines = read(&engine, &json!({})).unwrap()["chat"]["lines"].clone();
            assert!(lines
                .as_array()
                .unwrap()
                .iter()
                .any(|l| l["note"] == true && l["text"] == tr("chat.reply_left_log")));

            // 2. Reply to a line that was deleted while replying.
            engine
                .inject_chat("twitch", "Ana", "ana", "viewer", "gone soon", &json!({}))
                .unwrap();
            let seq = engine.chat_last_seq();
            let line = engine.chat_line(seq).unwrap();
            engine.chat_remove("twitch", &line.msg_id, "");
            let res = request_sync(
                &engine,
                json!({"op": "send", "platform": "twitch", "text": "after delete", "replySeq": seq}),
            )
            .unwrap();
            assert_eq!(res["sent"], json!(["twitch"]));
            assert_eq!(res["notice"], tr("chat.reply_deleted"));
            let out = engine.dev_take().unwrap();
            assert!(out
                .iter()
                .any(|m| m["platform"] == "twitch" && m["text"] == "after delete"));
            let lines = read(&engine, &json!({})).unwrap()["chat"]["lines"].clone();
            assert!(lines
                .as_array()
                .unwrap()
                .iter()
                .any(|l| l["note"] == true && l["text"] == tr("chat.reply_deleted")));

            // 3. By the platform's own id, as an assistant that waited for the message has it.
            engine
                .inject_chat("twitch", "Ana", "ana", "viewer", "still here", &json!({}))
                .unwrap();
            let line = engine.chat_line(engine.chat_last_seq()).unwrap();
            let reply = |platform: &str| {
                let asked = json!({"op": "send", "platform": platform, "text": "hi Ana", "msgId": line.msg_id});
                request_sync(&engine, asked)
            };
            assert_eq!(reply("twitch").unwrap(), json!({"sent": ["twitch"]}));
            let out = engine.dev_take().unwrap();
            assert!(out.iter().any(|m| m["replyTo"] == json!(line.msg_id)), "{out:?}");
            assert!(reply("all").is_err());
        });
    }

    #[test]
    fn per_platform_modes_hidden_banners_pin_countdown_and_emote_rev() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(json!({"actions": []}));
            engine.dev_mode();
            engine.change(|config| config.window.chat.save_history = true);
            engine.simulate_chat_connection("twitch", Some(true));
            engine.simulate_chat_connection("kick", Some(true));
            engine.set_chat_modes(
                "twitch",
                Some(crate::engine::ChatModes {
                    emote_only: false,
                    slow_seconds: Some(5),
                    ..Default::default()
                }),
            );
            engine.set_chat_modes(
                "kick",
                Some(crate::engine::ChatModes {
                    emote_only: true,
                    slow_seconds: Some(3),
                    ..Default::default()
                }),
            );
            let now_ms = crate::fmt::now_ms();
            engine.chat_pinned(crate::engine::chatlog::Pin {
                platform: "kick".into(),
                msg_id: "k1".into(),
                user: "Psibocotom".into(),
                text: "Pinned on Kick".into(),
                by: "Psibocotom".into(),
                until: Some(now_ms + 90_000),
            });
            engine.chat_pinned(crate::engine::chatlog::Pin {
                platform: "twitch".into(),
                msg_id: "t1".into(),
                user: "Mod".into(),
                text: "Pinned on Twitch".into(),
                by: "Mod".into(),
                until: None,
            });
            crate::roles::set("twitch", crate::roles::Role::Moderator, "");

            let res = read(&engine, &json!({"peek": true})).unwrap();
            let chat = &res["chat"];
            let platforms = chat["platforms"].as_array().unwrap();
            let tw = platforms.iter().find(|p| p["id"] == "twitch").unwrap();
            let kk = platforms.iter().find(|p| p["id"] == "kick").unwrap();
            assert_eq!(tw["modes"], trf("chat.slow_mode_seconds", &[("seconds", "5")]));
            assert_eq!(tw["modeIcon"], "timer");
            assert_eq!(
                kk["modes"],
                format!(
                    "{}, {}",
                    tr("chat.emote_only"),
                    trf("chat.slow_mode_seconds", &[("seconds", "3")])
                )
            );
            assert_eq!(kk["modeIcon"], "info");

            let pins = chat["pins"].as_array().unwrap();
            assert_eq!(pins.len(), 2);
            let kick_pin = pins.iter().find(|p| p["platform"] == "kick").unwrap();
            let kick_when = kick_pin["when"].as_str().unwrap();
            assert!(!kick_when.contains("chat.pin_left"), "untranslated key: {kick_when}");
            assert!(kick_when.contains("left") || kick_when.contains("restantes"));
            assert_eq!(kick_pin["canUnpin"], false);
            let twitch_pin = pins.iter().find(|p| p["platform"] == "twitch").unwrap();
            assert_eq!(twitch_pin["canUnpin"], true);

            // Hiding Kick hides its pin and modes everywhere.
            engine.change(|c| c.window.chat_hidden = vec!["kick".into()]);
            let hidden_res = read(&engine, &json!({"peek": true})).unwrap();
            let hidden_pins = hidden_res["chat"]["pins"].as_array().unwrap();
            assert!(hidden_pins.iter().all(|p| p["platform"] != "kick"));
            let hidden_modes = hidden_res["chat"]["modes"].as_array().unwrap();
            assert!(hidden_modes
                .iter()
                .all(|m| !m.as_str().unwrap_or_default().starts_with("Kick:")));

            // Bumping emotes::REV changes look and triggers a reset so earlier lines re-render with emotes.
            let look_before = hidden_res["chat"]["look"].as_u64().unwrap();
            let seq = hidden_res["chat"]["seq"].as_u64().unwrap();
            let gen_id = hidden_res["chat"]["gen"].as_u64().unwrap();
            crate::emotes::REV.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let after_rev = read(
                &engine,
                &json!({"peek": true, "gen": gen_id, "seq": seq, "have": 0, "look": look_before}),
            )
            .unwrap();
            assert_ne!(after_rev["chat"]["look"].as_u64().unwrap(), look_before);
            assert_eq!(after_rev["chat"]["reset"], true);
            crate::roles::clear("twitch");
        });
    }

    #[test]
    fn build_parts_matches_emotes_with_invisible_7tv_separators() {
        let lookup = |w: &str| (w == "wow").then(|| "https://cdn.7tv.app/emote/abc/2x.webp".to_owned());
        for text in ["wow\u{E0000}", "\u{034F}wow", "hi wow\u{200B} there"] {
            let parts = build_parts(text, &lookup, None);
            assert!(
                parts
                    .iter()
                    .any(|p| p["e"] == "wow" && p["u"] == "https://cdn.7tv.app/emote/abc/2x.webp"),
                "expected wow emote in {text:?}: {parts:?}"
            );
            let rebuilt: String = parts
                .iter()
                .map(|p| p["t"].as_str().or(p["e"].as_str()).unwrap_or_default())
                .collect();
            assert_eq!(rebuilt, text);
        }
    }

    #[test]
    fn super_sticker_line_model_includes_large_picture() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(json!({"actions": []}));
            let mut args = crate::model::Obj::new();
            args.insert("user".into(), "StickerFan".into());
            args.insert("userId".into(), "UCsticker123".into());
            args.insert("amount".into(), "$5.00".into());
            args.insert(
                "stickerImageUrl".into(),
                "https://lh3.googleusercontent.com/sticker=s144-rwa".into(),
            );
            engine.fire(
                crate::youtube::T_YT_SUPER_STICKER,
                "YouTubeSuperSticker",
                "YouTube",
                "youtube",
                &args,
                |_| true,
            );
            let page = read(&engine, &json!({"peek": true})).unwrap();
            let lines = page["chat"]["lines"].as_array().unwrap();
            assert_eq!(lines.len(), 1);
            assert_eq!(
                lines[0]["picture"],
                "https://lh3.googleusercontent.com/sticker=s144-rwa"
            );
            assert_eq!(lines[0]["huge"], true);
            assert_eq!(lines[0]["icon"], "sticker");
        });
    }

    #[test]
    fn shared_chat_line_model_shows_source_marker_and_restricts_unsafe_moderation() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(json!({"actions": []}));
            engine.dev_mode();
            crate::roles::set("twitch", crate::roles::Role::Broadcaster, "1000");
            // Local moderator speaking from a partner channel with empty source badges:
            // must NOT fall back to local moderator badge, and must disable delete/pin.
            engine
                .inject_chat(
                    "twitch",
                    "GuestMod",
                    "5555",
                    "moderator",
                    "hello from partner",
                    &json!({
                        "badges": [],
                        "args": {
                            "sourceBroadcasterId": "2000",
                            "sourceBroadcasterUsername": "partner_chan",
                            "sourceBroadcasterDisplayName": "PartnerChan",
                            "sourceMessageId": "src-msg-1"
                        }
                    }),
                )
                .unwrap();
            let page = read(&engine, &json!({"peek": true})).unwrap();
            let line = &page["chat"]["lines"][0];
            assert_eq!(line["sourceChannel"]["id"], "2000");
            assert_eq!(line["sourceChannel"]["name"], "PartnerChan");
            assert_eq!(line["sourceChannel"]["login"], "partner_chan");
            assert!(
                line["sourceChannel"]["tip"].as_str().unwrap().contains("PartnerChan"),
                "{line}"
            );
            assert!(
                line.get("badges").is_none(),
                "empty source badges must not fall back to local role badges: {line}"
            );
            let acts: Vec<&str> = line["acts"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(Value::as_str)
                .collect();
            assert!(!acts.contains(&"delete"), "cannot delete partner message: {acts:?}");
            assert!(!acts.contains(&"pin"), "cannot pin partner message: {acts:?}");
            assert!(acts.contains(&"copy") && acts.contains(&"timeout") && acts.contains(&"ban"));

            let seq = line["seq"].as_u64().unwrap();
            assert!(request_sync(&engine, json!({"op": "act", "seq": seq, "act": "delete"})).is_err());
            assert!(request_sync(&engine, json!({"op": "act", "seq": seq, "act": "pin", "secs": 60})).is_err());
            assert!(request_sync(&engine, json!({"op": "act", "seq": seq, "act": "timeout", "secs": 60})).is_ok());

            // Browser overlays must never receive local filesystem paths in sourceChannel.avatar.
            let (_, _, raw_lines) = engine.chat_sync(u64::MAX, 0);
            let mut raw = raw_lines[0].clone();
            let cache_dir = std::env::temp_dir().join("streamerz-test-overlay-avatar");
            let _ = std::fs::create_dir_all(&cache_dir);
            let fake_avatar = cache_dir.join("partner.png");
            let _ = std::fs::write(&fake_avatar, b"png");
            let picture_url = "https://example.test/partner-avatar.png";
            crate::core::images::cache_for_test(picture_url, fake_avatar);
            engine.chatter_cache_for_test("twitch", "2000", vec![("Picture".into(), picture_url.into())]);
            raw.msg_id = "shared-overlay-check".into();
            let ui_line = line_model(
                &engine,
                &raw,
                false,
                false,
                &Show {
                    read_links: true,
                    time: true,
                    badges: 3,
                },
            );
            assert!(
                ui_line["sourceChannel"]["avatar"].is_string(),
                "native UI line keeps cached disk avatar: {ui_line}"
            );
            let overlay = overlay_line(&engine, &raw, "");
            assert!(
                overlay["sourceChannel"].get("avatar").is_none(),
                "overlay line must strip local disk path from sourceChannel.avatar: {overlay}"
            );
            assert_eq!(overlay["sourceChannel"]["name"], "PartnerChan");
            crate::roles::clear("twitch");
        });
    }

    #[test]
    fn chat_modes_strip_reports_all_modes_and_moderator_controls() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(json!({"actions": []}));
            engine.dev_mode();
            engine.simulate_chat_connection("twitch", Some(true));
            engine.set_chat_modes(
                "twitch",
                Some(crate::engine::ChatModes {
                    emote_only: true,
                    slow_seconds: Some(10),
                    follower_minutes: Some(60),
                    subscriber_only: true,
                    unique_chat: true,
                    delay_seconds: Some(4),
                    shield_mode: true,
                }),
            );
            // Viewer cannot moderate modes.
            crate::roles::set("twitch", crate::roles::Role::Viewer, "20");
            let page = read(&engine, &json!({"peek": true})).unwrap();
            let tw = page["chat"]["platforms"]
                .as_array()
                .unwrap()
                .iter()
                .find(|p| p["id"] == "twitch")
                .unwrap();
            assert_eq!(tw["canModerateModes"], false);
            let items = tw["modeItems"].as_array().unwrap();
            let ids: Vec<&str> = items.iter().filter_map(|i| i["id"].as_str()).collect();
            assert_eq!(
                ids,
                ["shield", "emote", "slow", "follower", "subscriber", "unique", "delay"]
            );
            assert!(items[3]["label"].as_str().unwrap().contains("1h"), "{items:?}");
            assert!(items[6]["label"].as_str().unwrap().contains("4s"), "{items:?}");
            assert!(request_sync(
                &engine,
                json!({"op": "mode", "platform": "twitch", "mode": "emote", "enabled": false})
            )
            .is_err());

            // Moderator can toggle every mode and duration, and invalid durations are rejected.
            crate::roles::set("twitch", crate::roles::Role::Moderator, "20");
            let page = read(&engine, &json!({"peek": true})).unwrap();
            let tw = page["chat"]["platforms"]
                .as_array()
                .unwrap()
                .iter()
                .find(|p| p["id"] == "twitch")
                .unwrap();
            assert_eq!(tw["canModerateModes"], true);
            assert_eq!(tw["modeState"]["shield"], true);
            assert_eq!(tw["modeState"]["follower"], 60);
            assert_eq!(tw["modeState"]["delay"], 4);

            assert!(request_sync(
                &engine,
                json!({"op": "mode", "platform": "twitch", "mode": "delay", "enabled": true, "value": 5})
            )
            .is_err());
            assert!(request_sync(
                &engine,
                json!({"op": "mode", "platform": "twitch", "mode": "slow", "enabled": true, "value": 1})
            )
            .is_err());
            assert!(request_sync(
                &engine,
                json!({"op": "mode", "platform": "kick", "mode": "emote", "enabled": true})
            )
            .is_err());

            request_sync(
                &engine,
                json!({"op": "mode", "platform": "twitch", "mode": "shield", "enabled": false}),
            )
            .unwrap();
            assert!(!engine.chat_modes()[0].unwrap().shield_mode);

            request_sync(
                &engine,
                json!({"op": "mode", "platform": "twitch", "mode": "follower", "enabled": true, "value": 0}),
            )
            .unwrap();
            assert_eq!(engine.chat_modes()[0].unwrap().follower_minutes, Some(0));
            let page = read(&engine, &json!({"peek": true})).unwrap();
            let tw = page["chat"]["platforms"]
                .as_array()
                .unwrap()
                .iter()
                .find(|p| p["id"] == "twitch")
                .unwrap();
            let follower = tw["modeItems"]
                .as_array()
                .unwrap()
                .iter()
                .find(|i| i["id"] == "follower")
                .unwrap();
            assert_eq!(follower["label"], tr("chat.follower_only"));

            request_sync(
                &engine,
                json!({"op": "mode", "platform": "twitch", "mode": "delay", "enabled": false}),
            )
            .unwrap();
            assert_eq!(engine.chat_modes()[0].unwrap().delay_seconds, None);
            crate::roles::clear("twitch");
        });
    }

    #[test]
    fn build_parts_folds_modifiers_overlays_and_cheermotes() {
        let base = "https://cdn.example/base/2x.webp";
        let zw = "https://cdn.example/zw-petpet/2x.webp";
        let zw2 = "https://cdn.example/zw-hat/2x.webp";
        let mod_x = "https://cdn.example/ffz-x/1";
        let mod_w = "https://cdn.example/ffz-w/1";
        let mod_spin = "https://cdn.example/ffz-spin/1";
        let cheer = "https://d3aqoihi2n8ty8.cloudfront.net/actions/cheer/dark/animated/100/2.gif";
        crate::emotes::note_kind(zw, crate::emotes::ZERO_WIDTH);
        crate::emotes::note_kind(zw2, crate::emotes::ZERO_WIDTH);
        crate::emotes::note_kind(mod_x, crate::emotes::MODIFIER | crate::emotes::FFZ_HIDDEN | (1 << 1));
        crate::emotes::note_kind(mod_w, crate::emotes::MODIFIER | crate::emotes::FFZ_HIDDEN | (1 << 3));
        crate::emotes::note_kind(mod_spin, crate::emotes::MODIFIER | crate::emotes::FFZ_HIDDEN | (1 << 7));
        let lookup = |word: &str| match word {
            "Kappa" => Some(base.to_string()),
            "PETPET" => Some(zw.to_string()),
            "SantaHat" => Some(zw2.to_string()),
            "ffzX" => Some(mod_x.to_string()),
            "ffzW" => Some(mod_w.to_string()),
            "ffzSpin" => Some(mod_spin.to_string()),
            "Cheer100" => Some(cheer.to_string()),
            _ => None,
        };

        // Modifiers and zero-width overlays fold into the preceding emote, keeping raw text for Copy.
        let parts = build_parts("Kappa ffzX ffzW PETPET SantaHat", &lookup, None);
        assert_eq!(parts.len(), 1);
        assert_eq!(parts[0]["e"], "Kappa");
        assert_eq!(parts[0]["raw"], "Kappa ffzX ffzW PETPET SantaHat");
        assert_eq!(parts[0]["mods"], json!(["flipX", "wide"]));
        assert_eq!(
            parts[0]["over"],
            json!([{"e": "PETPET", "u": zw}, {"e": "SantaHat", "u": zw2}])
        );

        // Composer preview (`fold = false`) keeps 1:1 text/emote spans for inline tokens and usage counting.
        let flat_parts = build_parts_with("Kappa ffzX PETPET", &lookup, None, false);
        let joined: String = flat_parts
            .iter()
            .map(|p| p["t"].as_str().or_else(|| p["e"].as_str()).unwrap_or_default())
            .collect();
        assert_eq!(joined, "Kappa ffzX PETPET");
        assert_eq!(flat_parts.iter().filter(|p| p["e"].is_string()).count(), 3);

        // Moving hidden FFZ modifiers are consumed without adding a placeholder picture, keeping raw text.
        let spin = build_parts("Kappa ffzSpin", &lookup, None);
        assert_eq!(spin.len(), 1);
        assert_eq!(spin[0]["e"], "Kappa");
        assert_eq!(spin[0]["raw"], "Kappa ffzSpin");
        assert!(spin[0]["mods"].is_null());

        // A modifier with no emote before it stays plain text.
        let orphan_mod = build_parts("ffzX hello ffzW", &lookup, None);
        assert_eq!(orphan_mod, vec![json!({"t": "ffzX hello ffzW"})]);

        // A zero-width emote with no emote before it renders as a normal emote.
        let solo_zw = build_parts("PETPET", &lookup, None);
        assert_eq!(solo_zw.len(), 1);
        assert_eq!(solo_zw[0]["e"], "PETPET");
        assert!(solo_zw[0]["over"].is_null());

        // A cheermote carries its bits count and colour and leaves modifiers as text.
        let cheered = build_parts("Cheer100 ffzX hype", &lookup, None);
        assert_eq!(cheered[0]["e"], "Cheer100");
        assert_eq!(cheered[0]["bits"], 100);
        assert_eq!(cheered[0]["color"], "#9c3ee8");
        assert_eq!(cheered[1]["t"], " ffzX hype");
    }
}

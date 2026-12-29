//! Emotes and emoji for Chat:
//! - Unicode emoji (as Twemoji's pictures, CC-BY 4.0)
//! - Platform-native emotes per account & channel (Twitch Helix `chat/emotes/user`, `chat/emotes` &
//!   `chat/emotes/global`; Kick `/emotes/{slug}`; seen YouTube & TikTok custom emotes)
//! - Third-party emotes per channel & global (7TV, BTTV, FFZ for Twitch; 7TV for Kick; 7TV & BTTV for
//!   YouTube), cached on disk for fast startup and refreshed automatically when accounts change.

use crate::core::submit as tell;
use crate::i18n::{tr, trf};
use crate::Config;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::borrow::Cow;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::hash::BuildHasher;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};

/// Every fully-qualified emoji (Unicode's emoji-test.txt), one group per line: name, tab, emoji.
const TABLE: &str = include_str!("emoji.txt");
/// The longest emoji, in chars.
const LONGEST: usize = 10;

/// Bumped whenever background emote catalogs finish loading so an open picker refreshes live.
pub static REV: AtomicUsize = AtomicUsize::new(0);

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Provider {
    Favorites,
    Platform,
    SevenTv,
    Bttv,
    Ffz,
    Emoji,
}

impl Provider {
    pub fn label(self, platform: &str) -> &'static str {
        match self {
            Provider::Favorites => tr("emotes.favorites"),
            Provider::Platform => match platform {
                "twitch" => "Twitch",
                "kick" => "Kick",
                "youtube" => "YouTube",
                "tiktok" => "TikTok",
                _ => tr("emotes.platform"),
            },
            Provider::SevenTv => "7TV",
            Provider::Bttv => "BTTV",
            Provider::Ffz => "FFZ",
            Provider::Emoji => tr("emotes.emoji"),
        }
    }
}

/// Ordered provider tabs tailored to `platform`.
pub fn providers_for(platform: &str) -> &'static [Provider] {
    match platform {
        "twitch" => &[
            Provider::Favorites,
            Provider::Platform,
            Provider::SevenTv,
            Provider::Bttv,
            Provider::Ffz,
            Provider::Emoji,
        ],
        "kick" => &[
            Provider::Favorites,
            Provider::Platform,
            Provider::SevenTv,
            Provider::Emoji,
        ],
        "youtube" => &[Provider::Favorites, Provider::SevenTv, Provider::Bttv, Provider::Emoji],
        "tiktok" => &[Provider::Favorites, Provider::Platform, Provider::Emoji],
        _ => &[
            Provider::Favorites,
            Provider::SevenTv,
            Provider::Bttv,
            Provider::Ffz,
            Provider::Platform,
            Provider::Emoji,
        ],
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct EmoteSection {
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// `(name, image_url)` pairs.
    pub emotes: Vec<(String, String)>,
}

#[derive(Clone, Default, Serialize, Deserialize, PartialEq, Eq, Debug)]
#[serde(default)]
struct CheerTier {
    min_bits: u64,
    url: String,
    color: String,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Catalog {
    /// Twitch native emotes for `[broadcaster, bot]`.
    twitch_native: [Vec<EmoteSection>; 2],
    /// Twitch 7TV `[broadcaster, bot]` (includes personal/account set if different from channel, channel, global).
    twitch_7tv: [Vec<EmoteSection>; 2],
    twitch_bttv: Vec<EmoteSection>,
    twitch_ffz: Vec<EmoteSection>,
    #[serde(skip_serializing_if = "HashMap::is_empty")]
    ffz_scales: HashMap<String, u8>,
    /// Kick native channel/sub/global emotes.
    kick_native: Vec<EmoteSection>,
    /// Kick native `name -> [emote:id:name]` tags for outgoing messages.
    kick_tags: HashMap<String, String>,
    kick_7tv: Vec<EmoteSection>,
    youtube_7tv: Vec<EmoteSection>,
    youtube_bttv: Vec<EmoteSection>,
    /// What the catalog's zero-width and modifier emotes do, by picture URL (see `kind`).
    #[serde(skip_serializing_if = "HashMap::is_empty")]
    kinds: HashMap<String, u32>,
    /// Twitch's cheermotes for the channel read: prefix (lowercase) to each tier's bits, picture and colour.
    #[serde(skip_serializing_if = "HashMap::is_empty")]
    cheermotes: HashMap<String, Vec<CheerTier>>,
}

impl Catalog {
    /// Whether any set has an emote: one the network left empty isn't worth keeping as fresh.
    fn loaded(&self) -> bool {
        let Catalog {
            twitch_native,
            twitch_7tv,
            twitch_bttv,
            twitch_ffz,
            kick_native,
            kick_tags: _,
            ffz_scales: _,
            kick_7tv,
            youtube_7tv,
            youtube_bttv,
            kinds: _,
            cheermotes: _,
        } = self;
        twitch_native
            .iter()
            .chain(twitch_7tv)
            .map(Vec::as_slice)
            .chain(
                [
                    twitch_bttv,
                    twitch_ffz,
                    kick_native,
                    kick_7tv,
                    youtube_7tv,
                    youtube_bttv,
                ]
                .map(Vec::as_slice),
            )
            .flatten()
            .any(|s| !s.emotes.is_empty())
    }

    /// Twitch refused the token for the account's emotes: not worth keeping, the next login fixes it.
    fn wants_login(&self) -> bool {
        self.twitch_native
            .iter()
            .flatten()
            .any(|s| s.title == tr("emotes.missing_scope"))
    }

    /// Whether every configured platform got at least one emote source (so a partial catalog where
    /// Kick or Twitch failed transiently is not cached as fresh for 12 hours).
    fn complete_for(&self, p: &LoadParams) -> bool {
        if !p.kick_slug.is_empty()
            && self.kick_native.iter().all(|s| s.emotes.is_empty())
            && self.kick_7tv.iter().all(|s| s.emotes.is_empty())
        {
            return false;
        }
        if !p.tw_chan_id.is_empty()
            && self.twitch_7tv[0].iter().all(|s| s.emotes.is_empty())
            && self.twitch_bttv.iter().all(|s| s.emotes.is_empty())
            && self.twitch_ffz.iter().all(|s| s.emotes.is_empty())
        {
            return false;
        }
        true
    }
}

struct Store {
    /// Latest config key requested by the app.
    want_key: String,
    /// Config key currently loaded in `cat`/`lookup`.
    loaded_key: String,
    /// Config key currently being fetched in the background (aborted if superseded).
    in_flight: Option<(String, tokio::task::AbortHandle)>,
    /// When `loaded_key` was refreshed in memory (re-fetches automatically after `FRESH`).
    loaded_at: Option<std::time::Instant>,
    /// Last failed key and when it failed (retried after `FAIL_RETRY`).
    failed: Option<(String, std::time::Instant)>,
    /// Fast lookups in `cat` for chat line rendering: `[twitch, kick, youtube]`.
    lookup: [Lookup; 3],
    /// The tags of `seen_kick`.
    seen_kick_tags: HashMap<String, String>,
    /// Kick emotes seen in chat that the catalog doesn't have: drawn in the lines they came in, not
    /// offered as the user's own.
    seen_kick: HashMap<String, String>,
    cat: Catalog,
}

static STORE: OnceLock<Mutex<Store>> = OnceLock::new();
static HAS_CATALOG: AtomicBool = AtomicBool::new(false);
static HAS_SEEN_KICK: AtomicBool = AtomicBool::new(false);

fn store() -> &'static Mutex<Store> {
    STORE.get_or_init(|| {
        Mutex::new(Store {
            want_key: String::new(),
            loaded_key: String::new(),
            in_flight: None,
            loaded_at: None,
            failed: None,
            lookup: Default::default(),
            seen_kick_tags: HashMap::new(),
            seen_kick: HashMap::new(),
            cat: Catalog::default(),
        })
    })
}

fn platform_index(platform: &str) -> Option<usize> {
    match platform {
        "twitch" => Some(0),
        "kick" => Some(1),
        "youtube" => Some(2),
        _ => None,
    }
}

fn skin_tone(e: &str) -> bool {
    e.chars().any(|c| ('\u{1F3FB}'..='\u{1F3FF}').contains(&c))
}

/// The emoji groups for the picker (without the skin tone variants).
pub fn groups() -> impl Iterator<Item = (&'static str, Vec<&'static str>)> {
    TABLE
        .lines()
        .filter_map(|l| l.split_once('\t'))
        .map(|(g, es)| (g, es.split(' ').filter(|e| !skin_tone(e)).collect()))
}

/// Emoji by their text without U+FE0F (chat often leaves it out), to the fully-qualified one.
fn known() -> &'static HashMap<Cow<'static, str>, &'static str> {
    static K: OnceLock<HashMap<Cow<'static, str>, &'static str>> = OnceLock::new();
    K.get_or_init(|| {
        TABLE
            .lines()
            .filter_map(|l| l.split_once('\t'))
            .flat_map(|(_, es)| es.split(' '))
            .map(|e| {
                let key = if e.contains('\u{FE0F}') {
                    Cow::Owned(e.replace('\u{FE0F}', ""))
                } else {
                    Cow::Borrowed(e)
                };
                (key, e)
            })
            .collect()
    })
}

/// `text` cut into emoji (with their picture's URL) and the text between them.
pub fn split(text: &str) -> Vec<(&str, Option<String>)> {
    if crate::memory_saver() {
        return vec![(text, None)];
    }
    // Every emoji in TABLE contains at least one non-ASCII byte (including keycaps, which end in U+20E3).
    if text.is_ascii() {
        return if text.is_empty() {
            Vec::new()
        } else {
            vec![(text, None)]
        };
    }
    let at: Vec<usize> = text.char_indices().map(|(i, _)| i).chain([text.len()]).collect();
    let (mut out, mut plain, mut k) = (Vec::new(), 0, 0);
    let table = known();
    while k + 1 < at.len() {
        // Emoji start past ASCII, but for the keycaps (#, * and digits): most text is skipped here.
        let first = text.as_bytes()[at[k]];
        let maybe = !first.is_ascii() || matches!(first, b'#' | b'*' | b'0'..=b'9');
        let hit = (1..=LONGEST.min(at.len() - 1 - k))
            .rev()
            .filter(|_| maybe)
            .find_map(|n| {
                let piece = &text[at[k]..at[k + n]];
                let key = if piece.contains('\u{FE0F}') {
                    Cow::Owned(piece.replace('\u{FE0F}', ""))
                } else {
                    Cow::Borrowed(piece)
                };
                table.get(key.as_ref()).map(|e| (n, *e))
            });
        match hit {
            Some((n, e)) => {
                if plain < at[k] {
                    out.push((&text[plain..at[k]], None));
                }
                out.push((&text[at[k]..at[k + n]], Some(twemoji(e))));
                k += n;
                plain = at[k];
            }
            None => k += 1,
        }
    }
    if plain < text.len() {
        out.push((&text[plain..], None));
    }
    out
}

/// Twemoji's picture of an emoji: its code points in hex, U+FE0F left out unless it's a ZWJ sequence.
pub fn twemoji(e: &str) -> String {
    const PREFIX: &str = "https://cdn.jsdelivr.net/gh/jdecked/twemoji@17.0.3/assets/72x72/";
    let zwj = e.contains('\u{200D}');
    let mut url = String::with_capacity(PREFIX.len() + 32);
    url.push_str(PREFIX);
    let mut first = true;
    for c in e.chars() {
        if !zwj && c == '\u{FE0F}' {
            continue;
        }
        if !first {
            url.push('-');
        }
        first = false;
        let _ = write!(&mut url, "{:x}", c as u32);
    }
    url.push_str(".png");
    url
}

/// The third-party or catalog emote called `word` on `platform`, if loaded, or a Kick one seen in chat.
pub fn third(platform: &str, word: &str) -> Option<String> {
    let want_kick = matches!(platform, "kick" | "all");
    if !HAS_CATALOG.load(Ordering::Relaxed) && (!want_kick || !HAS_SEEN_KICK.load(Ordering::Relaxed)) {
        return None;
    }
    let s = store().lock().ok()?;
    catalog(&s, platform, word).or_else(|| want_kick.then(|| s.seen_kick.get(word).cloned()).flatten())
}

/// The emote called `word` that the user can send on `platform`: one of the catalogs loaded for the
/// accounts (their own, their channel's and the third-party sets), never one only seen in chat.
pub fn sendable(platform: &str, word: &str) -> Option<String> {
    if !HAS_CATALOG.load(Ordering::Relaxed) {
        return None;
    }
    let s = store().lock().ok()?;
    catalog(&s, platform, word)
}

fn catalog(s: &Store, platform: &str, word: &str) -> Option<String> {
    if platform == "all" {
        return (0..3).find_map(|i| s.lookup[i].get(&s.cat, i, word)).map(str::to_owned);
    }
    let i = platform_index(platform)?;
    s.lookup[i].get(&s.cat, i, word).map(str::to_owned)
}

/// A `kind` bit: the emote is drawn on top of the one before it (7TV's and BTTV's zero-width emotes).
pub const ZERO_WIDTH: u32 = 1 << 31;
/// A `kind` bit: an FFZ modifier, which changes how the emote before it is drawn. FFZ's own
/// `modifier_flags` are the low bits (see `modifier_names`).
pub const MODIFIER: u32 = 1 << 30;
/// A `kind` bit: one of Twitch's cheermotes (a cheer's picture).
pub const CHEER: u32 = 1 << 29;
/// FFZ's `Hidden` modifier bit: when set, the modifier emote hides its own picture after modifying
/// the emote before it.
pub const FFZ_HIDDEN: u32 = 1 << 0;
/// The low bits of a `kind` that isn't a modifier: how wide the emote is, in parts of `SQUARE` of its height
/// (0: as wide as it is tall).
const WIDTH: u32 = 0xFF;
const SQUARE: f64 = 32.;

/// FFZ's modifier flags (`MODIFIER_FLAGS` in its source) the window draws, and what it calls them.
/// Moving modifiers (slide, spin, shake, jam, bounce, rainbow...) leave the emote still.
const FFZ_EFFECTS: [(u32, &str); 7] = [
    (1 << 1, "flipX"),
    (1 << 2, "flipY"),
    (1 << 3, "wide"),
    (1 << 9, "grey"),
    (1 << 10, "sepia"),
    (1 << 12, "hyperRed"),
    (1 << 14, "cursed"),
];

/// BTTV's global emotes drawn on top of the one before them: BTTV's API doesn't expose a flag for
/// them (Chatterino keeps the same list).
const BTTV_ZERO_WIDTH: [&str; 8] = [
    "SoSnowy",
    "IceCold",
    "SantaHat",
    "TopHat",
    "ReinDeer",
    "CandyCane",
    "cvMask",
    "cvHazmat",
];

/// Standard Twitch global cheermote prefixes for IRC/history messages before Helix loads.
const TWITCH_GLOBAL_CHEERS: [&str; 33] = [
    "cheer",
    "biblethump",
    "cheerwhal",
    "corgo",
    "uni",
    "showlove",
    "party",
    "seemsgood",
    "pride",
    "kappa",
    "frankerz",
    "heyguys",
    "dansgame",
    "elegiggle",
    "trihard",
    "kreygasm",
    "4head",
    "swiftrage",
    "notlikethis",
    "failfish",
    "vohiyo",
    "pjsalt",
    "mrdestructoid",
    "bday",
    "ripcheer",
    "shamrock",
    "bitboss",
    "streamlabs",
    "muxy",
    "holidaycheer",
    "goal",
    "anon",
    "charity",
];

static EXTRA_KINDS: OnceLock<Mutex<HashMap<String, u32>>> = OnceLock::new();

/// Extra kinds registered by tests or dev `InjectChat`, kept separate from loaded catalogs and
/// chatters' personal 7TV sets so neither can pollute or starve the other.
fn extra_kinds() -> &'static Mutex<HashMap<String, u32>> {
    EXTRA_KINDS.get_or_init(Mutex::default)
}

const EXTRA_KINDS_MAX: usize = 1024;

pub(crate) fn note_kind(url: &str, kind: u32) {
    if kind == 0 || url.is_empty() {
        return;
    }
    if let Ok(mut known) = extra_kinds().lock() {
        if known.len() >= EXTRA_KINDS_MAX && !known.contains_key(url) {
            known.clear();
        }
        known.insert(url.to_string(), kind);
    }
}

/// Twitch's cheermote pictures, global and channel ones (`/actions/` and `/partner-actions/`).
fn is_cheermote(url: &str) -> bool {
    url.strip_prefix("https://d3aqoihi2n8ty8.cloudfront.net/")
        .is_some_and(|path| path.starts_with("actions/") || path.starts_with("partner-actions/"))
}

/// What the emote drawn from `url` does besides being a picture: `ZERO_WIDTH`, `MODIFIER` with FFZ's
/// flags, `CHEER`, or 0 for a plain emote.
pub fn kind(url: &str) -> u32 {
    if is_cheermote(url) {
        return CHEER;
    }
    if let Some(k) = STORE
        .get()
        .and_then(|s| s.lock().ok())
        .and_then(|st| st.cat.kinds.get(url).copied())
    {
        return k;
    }
    if let Some(k) = PERSONAL_STORE
        .get()
        .and_then(|s| s.lock().ok())
        .and_then(|ps| ps.kinds.get(url).copied())
    {
        return k;
    }
    EXTRA_KINDS
        .get()
        .and_then(|s| s.lock().ok())
        .and_then(|known| known.get(url).copied())
        .unwrap_or(0)
}

/// Keeps how wide an emote is, as its provider says, so its place is right before its picture comes.
fn note_width(kinds: &mut HashMap<String, u32>, url: &str, width: &Value, height: &Value) {
    if let (Some(width), Some(height)) = (width.as_f64(), height.as_f64()) {
        let part = (width / height * SQUARE).round();
        if part.is_finite() && part >= 1. && part != SQUARE {
            *kinds.entry(url.to_owned()).or_default() |= (part as u32).min(WIDTH);
        }
    }
}

/// How wide the emote of this `kind` is for its height, when it isn't square.
pub fn width(kind: u32) -> Option<f64> {
    let part = kind & WIDTH;
    (kind & (MODIFIER | CHEER) == 0 && part != 0).then(|| f64::from(part) / SQUARE)
}

/// The effects of an FFZ modifier the window draws, by the names it knows them by.
pub fn modifier_names(kind: u32) -> impl Iterator<Item = &'static str> {
    FFZ_EFFECTS
        .into_iter()
        .filter(move |(bit, _)| kind & MODIFIER != 0 && kind & bit != 0)
        .map(|(_, name)| name)
}

/// Splits a cheer token (`Cheer100`) into its prefix and bit count (`("Cheer", 100)`).
/// Rejects leading zeros (`Cheer0100`, `goal01`), matching Twitch's `[1-9][0-9]*` cheer syntax.
pub fn parse_cheer_word(word: &str) -> Option<(&str, u64)> {
    let split = word
        .char_indices()
        .rev()
        .take_while(|(_, ch)| ch.is_ascii_digit())
        .last()
        .map(|(i, _)| i)?;
    if split == 0 {
        return None;
    }
    let (prefix, digits) = word.split_at(split);
    if digits.starts_with('0') || !prefix.chars().all(|ch| ch.is_ascii_alphanumeric()) {
        return None;
    }
    let bits = digits.parse::<u64>().ok().filter(|bits| *bits > 0)?;
    Some((prefix, bits))
}

fn cheer_tier(tiers: &[CheerTier], bits: u64) -> Option<&CheerTier> {
    tiers
        .iter()
        .filter(|tier| tier.min_bits <= bits.max(1))
        .max_by_key(|tier| tier.min_bits)
        .or_else(|| tiers.iter().min_by_key(|tier| tier.min_bits))
}

/// The tier threshold (`min_bits`) for a cheer of `bits` with `prefix`.
pub fn cheermote_tier(prefix: &str, bits: u64) -> u64 {
    let lower = prefix.to_lowercase();
    store()
        .lock()
        .ok()
        .and_then(|st| {
            st.cat
                .cheermotes
                .get(&lower)
                .and_then(|tiers| cheer_tier(tiers, bits))
                .map(|tier| tier.min_bits)
        })
        .unwrap_or_else(|| {
            [10000, 5000, 1000, 100, 1]
                .into_iter()
                .find(|least| bits >= *least)
                .unwrap_or(1)
        })
}

/// The picture of a cheer: Twitch's cheermote `prefix` at the tier of `bits`, from the channel's list
/// when loaded, else Twitch's address for its global ones.
pub fn cheermote(prefix: &str, bits: u64) -> String {
    let lower = prefix.to_lowercase();
    let known = store().lock().ok().and_then(|st| {
        st.cat
            .cheermotes
            .get(&lower)
            .and_then(|tiers| cheer_tier(tiers, bits))
            .map(|tier| tier.url.clone())
    });
    known.unwrap_or_else(|| {
        let tier = [10000, 5000, 1000, 100, 1]
            .into_iter()
            .find(|least| bits >= *least)
            .unwrap_or(1);
        let scale = cheer_scale(crate::host::image_scale());
        format!("https://d3aqoihi2n8ty8.cloudfront.net/actions/{lower}/dark/animated/{tier}/{scale}.gif")
    })
}

/// The colour of a cheer tier (`#rrggbb`): from Helix when loaded, else Twitch's default tier palette.
pub fn cheermote_color(prefix: &str, bits: u64) -> String {
    let lower = prefix.to_lowercase();
    let known = store().lock().ok().and_then(|st| {
        st.cat
            .cheermotes
            .get(&lower)
            .and_then(|tiers| cheer_tier(tiers, bits))
            .filter(|tier| !tier.color.is_empty())
            .map(|tier| tier.color.clone())
    });
    known.unwrap_or_else(|| {
        if bits >= 100_000 {
            "#f3a71a"
        } else if bits >= 10_000 {
            "#f43021"
        } else if bits >= 5_000 {
            "#0099fe"
        } else if bits >= 1_000 {
            "#1db2a5"
        } else if bits >= 100 {
            "#9c3ee8"
        } else {
            "#979797"
        }
        .to_string()
    })
}

/// Recognizes a cheer word (`Cheer100`) in an IRC or history message that carried `bits > 0`.
pub fn match_cheermote(word: &str) -> Option<(String, u64, String)> {
    let (prefix, bits) = parse_cheer_word(word)?;
    let lower = prefix.to_lowercase();
    let known = store()
        .lock()
        .ok()
        .is_some_and(|st| st.cat.cheermotes.contains_key(&lower));
    if !known && !TWITCH_GLOBAL_CHEERS.contains(&lower.as_str()) {
        return None;
    }
    Some((prefix.to_string(), bits, cheermote(prefix, bits)))
}

/// The size of Twitch's cheermote pictures for the screen's scale.
fn cheer_scale(x: u8) -> &'static str {
    match x {
        0 | 1 => "1",
        2 => "2",
        _ => "3",
    }
}

/// The cheermotes of Helix `GET /bits/cheermotes`: prefix (lowercase) to each tier's least bits,
/// animated dark picture and hex colour.
fn parse_cheermotes(v: &Value, x: u8, out_kinds: &mut HashMap<String, u32>) -> HashMap<String, Vec<CheerTier>> {
    let scale = cheer_scale(x);
    v["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| {
            let prefix = c["prefix"].as_str().filter(|p| !p.is_empty())?.to_lowercase();
            let tiers: Vec<CheerTier> = c["tiers"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|t| {
                    let pics = t
                        .pointer("/images/dark/animated")
                        .or_else(|| t.pointer("/images/dark/static"))?;
                    let url = pics[scale]
                        .as_str()
                        .or_else(|| pics["2"].as_str())
                        .or_else(|| pics["1"].as_str())?;
                    out_kinds.insert(url.to_string(), CHEER);
                    Some(CheerTier {
                        min_bits: t["min_bits"].as_u64()?,
                        url: url.to_string(),
                        color: t["color"].as_str().unwrap_or_default().to_string(),
                    })
                })
                .collect();
            (!tiers.is_empty()).then_some((prefix, tiers))
        })
        .collect()
}

async fn fetch_twitch_cheermotes(
    chan_id: &str,
    acct: Option<&(String, String)>,
    x: u8,
) -> (HashMap<String, Vec<CheerTier>>, HashMap<String, u32>, bool) {
    let Some((_, token)) = acct.filter(|(_, t)| !t.is_empty()) else {
        return (HashMap::new(), HashMap::new(), true);
    };
    let headers = vec![
        ("Client-Id".to_string(), crate::twitch::client_id()),
        ("Authorization".to_string(), format!("Bearer {token}")),
    ];
    let mut url = format!("{}/bits/cheermotes", crate::twitch::HELIX_URL);
    if !chan_id.is_empty() {
        url.push_str(&format!("?broadcaster_id={}", crate::commands::url_encode(chan_id)));
    }
    let (status, body) = get_json(&url, &headers).await;
    if status != 200 {
        return (HashMap::new(), HashMap::new(), false);
    }
    let mut kinds = HashMap::new();
    let map = parse_cheermotes(&body, x, &mut kinds);
    (map, kinds, true)
}

/// What a chatter's own 7TV emotes are: ready map once confirmed, loading while in flight, or
/// failed with a retry timestamp on network/API errors (never permanently poisoned).
enum Personal {
    Loading,
    Ready(HashMap<String, String>),
    Failed(std::time::Instant),
}

#[derive(Default)]
struct PersonalStore {
    /// Indexed by `[twitch, kick, youtube]` and keyed by user id to avoid `"platform:uid"` allocations.
    users: [HashMap<String, Personal>; 3],
    kinds: HashMap<String, u32>,
}

/// Chatters looked up before the oldest are forgotten (their sets are small, but chats are long).
const PERSONAL_MAX: usize = 400;
const PERSONAL_FAIL_RETRY: std::time::Duration = std::time::Duration::from_secs(120);
/// Cap concurrent chatter 7TV lookups so busy chats cannot flood 7TV into HTTP 429 rate limits.
static PERSONAL_SEM: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);
/// Unix timestamp until which optional chatter 7TV lookups pause after an HTTP 429 response.
static SEVENTV_BACKOFF_UNTIL: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static PERSONAL_STORE: OnceLock<Mutex<PersonalStore>> = OnceLock::new();
static HAS_PERSONAL: AtomicBool = AtomicBool::new(false);

fn seventv_backed_off() -> bool {
    crate::fmt::now_secs() < SEVENTV_BACKOFF_UNTIL.load(Ordering::Relaxed)
}

fn note_seventv_rate_limit() {
    SEVENTV_BACKOFF_UNTIL.store(crate::fmt::now_secs().saturating_add(60), Ordering::Relaxed);
}

fn personal_store() -> &'static Mutex<PersonalStore> {
    PERSONAL_STORE.get_or_init(Mutex::default)
}

/// The emote called `word` in the personal 7TV set of chatter `uid` on `platform`, if it's known.
pub fn personal(platform: &str, uid: &str, word: &str) -> Option<String> {
    if !HAS_PERSONAL.load(Ordering::Relaxed) || uid.is_empty() {
        return None;
    }
    let idx = platform_index(platform)?;
    match personal_store().lock().ok()?.users[idx].get(uid)? {
        Personal::Ready(map) => map.get(word).cloned(),
        Personal::Loading | Personal::Failed(_) => None,
    }
}

/// Looks up the personal 7TV set of a chatter, once: their own emotes, which everyone with 7TV sees in
/// their messages. Draws again when it arrives.
pub fn want_personal(platform: &str, uid: &str) {
    let (idx, plat) = match platform {
        "twitch" => (0, "TWITCH"),
        "kick" => (1, "KICK"),
        "youtube" => (2, "YOUTUBE"),
        _ => return,
    };
    let Some(cmds) = crate::engine::commands() else { return };
    if uid.is_empty() || crate::memory_saver() || seventv_backed_off() {
        return;
    }
    // Let the channel's own emote catalog finish loading before spending 7TV budget on individual chatters.
    if STORE
        .get()
        .and_then(|s| s.lock().ok())
        .is_some_and(|st| st.in_flight.is_some())
    {
        return;
    }
    let Ok(permit) = PERSONAL_SEM.try_acquire() else {
        return;
    };
    {
        let Ok(mut ps) = personal_store().lock() else { return };
        match ps.users[idx].get(uid) {
            Some(Personal::Loading | Personal::Ready(_)) => return,
            Some(Personal::Failed(at)) if at.elapsed() < PERSONAL_FAIL_RETRY => return,
            _ => {}
        }
        let total: usize = ps.users.iter().map(HashMap::len).sum();
        if total >= PERSONAL_MAX {
            for map in &mut ps.users {
                map.clear();
            }
            ps.kinds.clear();
            HAS_PERSONAL.store(false, Ordering::Relaxed);
        }
        ps.users[idx].insert(uid.to_string(), Personal::Loading);
    }
    let x = crate::host::image_scale();
    let uid = uid.to_string();
    tell(cmds, move |_| {
        tokio::task::spawn_local(async move {
            let _permit = permit;
            match fetch_7tv_personal(plat, &uid, x).await {
                Some((set, kinds)) => {
                    let had = !set.is_empty();
                    if let Ok(mut ps) = personal_store().lock() {
                        ps.kinds.extend(kinds);
                        ps.users[idx].insert(uid, Personal::Ready(set.into_iter().collect()));
                        if had {
                            HAS_PERSONAL.store(true, Ordering::Relaxed);
                        }
                    }
                    if had {
                        REV.fetch_add(1, Ordering::Relaxed);
                        crate::host::images_changed();
                        crate::host::chat();
                    }
                }
                None => {
                    if let Ok(mut ps) = personal_store().lock() {
                        ps.users[idx].insert(uid, Personal::Failed(std::time::Instant::now()));
                    }
                }
            }
        });
    });
}

/// 7TV's personal and special emote sets of a chatter (only its GraphQL API has them).
/// Returns `None` on network/HTTP/GraphQL errors so transient failures can be retried.
async fn fetch_7tv_personal(platform: &str, uid: &str, x: u8) -> Option<(Vec<(String, String)>, HashMap<String, u32>)> {
    let mut out = Vec::new();
    let mut kinds = HashMap::new();
    for page in 1..=5 {
        let special = if page == 1 {
            " specialEmoteSets { emotes(perPage: 1000) { items { alias flags { zeroWidth } emote { id defaultName aspectRatio flags { defaultZeroWidth } } } } }"
        } else {
            ""
        };
        let v = gql_7tv(&format!(
            "{{ users {{ userByConnection(platform: {platform}, platformId: {}) {{ personalEmoteSet {{ emotes(page: {page}, perPage: 1000) {{ items {{ alias flags {{ zeroWidth }} emote {{ id defaultName aspectRatio flags {{ defaultZeroWidth }} }} }} pageCount }} }}{special} }} }} }}",
            json!(uid)
        ))
        .await?;
        let items = parse_7tv_personal(&v, x, &mut kinds);
        if items.is_empty() && page > 1 {
            break;
        }
        for item in items {
            if !out.iter().any(|(n, _): &(String, String)| n == &item.0) {
                out.push(item);
            }
        }
        let page_count = v
            .pointer("/data/users/userByConnection/personalEmoteSet/emotes/pageCount")
            .and_then(Value::as_u64)
            .unwrap_or(1);
        if page >= page_count {
            break;
        }
    }
    Some((out, kinds))
}

fn parse_7tv_personal(v: &Value, x: u8, kinds: &mut HashMap<String, u32>) -> Vec<(String, String)> {
    let mut out = parse_7tv_items(
        &v.pointer("/data/users/userByConnection/personalEmoteSet/emotes/items")
            .cloned()
            .unwrap_or_default(),
        x,
        kinds,
    );
    if let Some(specials) = v
        .pointer("/data/users/userByConnection/specialEmoteSets")
        .and_then(Value::as_array)
    {
        for set in specials {
            for item in parse_7tv_items(&set["emotes"]["items"], x, kinds) {
                if !out.iter().any(|(n, _)| n == &item.0) {
                    out.push(item);
                }
            }
        }
    }
    out
}

/// Kick's native `[emote:id:name]` tag for `word`, if loaded from Kick's emote catalog.
pub fn kick_tag(word: &str) -> Option<String> {
    let st = store().lock().ok()?;
    st.cat
        .kick_tags
        .get(word)
        .or_else(|| st.seen_kick_tags.get(word))
        .cloned()
}

/// Kick emotes seen in chat that are kept, before the oldest are forgotten.
const SEEN_KICK: usize = 2000;

/// Remember a Kick native emote tag seen in chat: sent as Kick's tag when typed, and drawn in chat, but
/// not the user's to pick.
pub fn remember_kick_tag(name: &str, id: &str) {
    if id.is_empty() || name.is_empty() {
        return;
    }
    if let Ok(mut st) = store().lock() {
        if st.lookup[1].get(&st.cat, 1, name).is_some() {
            return;
        }
        if st.seen_kick.len() >= SEEN_KICK {
            st.seen_kick.clear();
            st.seen_kick_tags.clear();
        }
        let tag = format!("[emote:{id}:{name}]");
        let url = format!("https://files.kick.com/emotes/{id}/fullsize");
        st.seen_kick_tags.entry(name.to_string()).or_insert(tag);
        st.seen_kick.entry(name.to_string()).or_insert(url);
        HAS_SEEN_KICK.store(true, Ordering::Relaxed);
    }
}

fn catalog_sections<'a>(cat: &'a Catalog, platform: &str, provider: Provider, broadcaster: bool) -> &'a [EmoteSection] {
    let slot = usize::from(!broadcaster);
    match (provider, platform) {
        (Provider::Platform, "twitch") => &cat.twitch_native[slot],
        (Provider::Platform, "kick") => &cat.kick_native,
        (Provider::SevenTv, "kick") => &cat.kick_7tv,
        (Provider::SevenTv, "youtube") => &cat.youtube_7tv,
        (Provider::SevenTv, _) => {
            if cat.twitch_7tv[slot].is_empty() {
                &cat.twitch_7tv[0]
            } else {
                &cat.twitch_7tv[slot]
            }
        }
        (Provider::Bttv, "youtube") => &cat.youtube_bttv,
        (Provider::Bttv, _) => &cat.twitch_bttv,
        (Provider::Ffz, _) => &cat.twitch_ffz,
        _ => &[],
    }
}

/// Every smiley TikTok lets anyone write: the same ones its own page offers. The stickers of a fan club aren't here,
/// since TikTok tells no one but its app which of them a person may send.
fn tiktok_smileys() -> impl Iterator<Item = (String, String)> {
    let all = crate::tiktok::SMILEYS.iter();
    all.map(|name| (format!("[{name}]"), crate::tiktok::smiley_url(name)))
}

fn allowed_section(
    cat: &Catalog,
    platform: &str,
    provider: Provider,
    broadcaster: bool,
    section: &EmoteSection,
) -> bool {
    if broadcaster {
        return true;
    }
    let restricted = match (platform, provider) {
        ("kick", Provider::Platform) => "emotes.kick_subscriber_emotes",
        ("kick", Provider::SevenTv) => "emotes.account_7tv",
        ("twitch", Provider::SevenTv) if cat.twitch_7tv[1].is_empty() => "emotes.account_7tv",
        _ => return true,
    };
    !crate::i18n::translations(restricted).any(|title| title == section.title)
}

pub fn completion_candidates(platform: &str, broadcaster: bool, query: &str) -> Vec<(String, String)> {
    let Ok(st) = store().lock() else { return Vec::new() };
    matching_emotes(&st.cat, platform, broadcaster, query)
}

fn matching_emotes(cat: &Catalog, platform: &str, broadcaster: bool, query: &str) -> Vec<(String, String)> {
    let query = query.to_lowercase();
    if platform == "tiktok" {
        return tiktok_smileys().filter(|(name, _)| name.contains(&query)).collect();
    }
    providers_for(platform)
        .iter()
        .copied()
        .filter(|provider| !matches!(provider, Provider::Favorites | Provider::Emoji))
        .flat_map(|provider| {
            catalog_sections(cat, platform, provider, broadcaster)
                .iter()
                .filter(move |section| allowed_section(cat, platform, provider, broadcaster, section))
        })
        .flat_map(|section| &section.emotes)
        .filter(|(name, _)| name.to_lowercase().contains(&query))
        .cloned()
        .collect()
}

/// Sections for `(platform, provider, as_broadcaster)`: what the account sending can use. Emotes only
/// seen in chat (another channel's subscriber emotes, say) are left out: the user may not have them.
pub fn sections(
    platform: &str,
    provider: Provider,
    as_broadcaster: bool,
    favorites: &[(String, String)],
) -> Vec<EmoteSection> {
    match provider {
        Provider::Favorites => vec![EmoteSection {
            title: tr("emotes.favorite_emotes").into(),
            note: favorites.is_empty().then(|| tr("emotes.favorites_hint").into()),
            emotes: favorites
                .iter()
                .filter(|(name, url)| {
                    (!matches!(platform, "youtube" | "all") || !youtube_image(url))
                        && !name.starts_with("[tiktok:")
                        // Anywhere else a smiley of TikTok's is only its word in brackets.
                        && (platform == "tiktok" || !url.starts_with("/overlays/-/emotes/tiktok/"))
                })
                .cloned()
                .collect(),
        }],
        Provider::Emoji => groups()
            .map(|(g, es)| EmoteSection {
                title: g.to_string(),
                note: None,
                emotes: es.into_iter().map(|e| (e.to_string(), twemoji(e))).collect(),
            })
            .collect(),
        Provider::Platform => {
            let Ok(st) = store().lock() else {
                return Vec::new();
            };
            let mut out = Vec::new();
            match platform {
                // The sending account's own (the bot's are not the broadcaster's).
                "twitch" => {
                    out.extend(
                        catalog_sections(&st.cat, platform, provider, as_broadcaster)
                            .iter()
                            .cloned(),
                    );
                    if out.is_empty() {
                        out.push(EmoteSection {
                            title: tr("emotes.twitch_emotes").into(),
                            note: Some(tr("emotes.twitch_loading").into()),
                            emotes: Vec::new(),
                        });
                    }
                }
                "kick" => {
                    // The channel's subscriber emotes are the broadcaster's; the bot is not known to
                    // be subscribed.
                    out.extend(
                        catalog_sections(&st.cat, platform, provider, as_broadcaster)
                            .iter()
                            .filter(|sec| allowed_section(&st.cat, platform, provider, as_broadcaster, sec))
                            .cloned(),
                    );
                    if out.is_empty() {
                        out.push(EmoteSection {
                            title: tr("emotes.kick_emotes").into(),
                            note: Some(tr("emotes.kick_none_loaded").into()),
                            emotes: Vec::new(),
                        });
                    }
                }
                "tiktok" => out.push(EmoteSection {
                    title: tr("emotes.tiktok_emotes").into(),
                    note: None,
                    emotes: tiktok_smileys().collect(),
                }),
                // YouTube's own emoji can't be sent.
                "youtube" => {}
                _ => {
                    out.extend(st.cat.twitch_native[0].iter().cloned());
                    out.extend(st.cat.kick_native.iter().cloned());
                }
            }
            out
        }
        Provider::SevenTv | Provider::Bttv | Provider::Ffz => store()
            .lock()
            .map(|st| {
                catalog_sections(&st.cat, platform, provider, as_broadcaster)
                    .iter()
                    .filter(|section| allowed_section(&st.cat, platform, provider, as_broadcaster, section))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default(),
    }
}

fn picture_provider(platform: &str, url: &str) -> &'static str {
    match url.split('/').nth(2) {
        Some("cdn.7tv.app" | "cdn.7tv.io") => "7TV",
        Some("cdn.betterttv.net") => "BTTV",
        Some("cdn.frankerfacez.com") => "FFZ",
        Some("static-cdn.jtvnw.net" | "d3aqoihi2n8ty8.cloudfront.net") => "Twitch",
        Some("files.kick.com") => "Kick",
        Some(host) if host.ends_with(".tiktokcdn.com") => "TikTok",
        _ if youtube_image(url) => "YouTube",
        _ if platform == "tiktok" && !url.contains("twemoji") => "TikTok",
        _ => "",
    }
}

fn large_picture(provider: &str, url: &str, ffz_scale: Option<u8>) -> Option<String> {
    let (base, scale) = url.rsplit_once('/')?;
    let large = match provider {
        "7TV" if matches!(scale, "1x.webp" | "2x.webp" | "3x.webp") => "4x.webp",
        "BTTV" if matches!(scale, "1x.webp" | "2x.webp") => "3x.webp",
        "Twitch" if matches!(scale, "1.0" | "2.0") => "3.0",
        "FFZ" if matches!(scale, "1" | "2" | "4") => match ffz_scale.unwrap_or(4) {
            1 => "1",
            2 => "2",
            _ => "4",
        },
        _ => return None,
    };
    (large != scale).then(|| format!("{base}/{large}"))
}

/// The catalog is inspected only when a preview opens.
pub fn picture_details(cfg: &Config, platform: &str, name: &str, url: &str) -> Value {
    let provider = picture_provider(platform, url);
    let st = store().lock().ok();
    let scale = st.as_ref().and_then(|st| st.cat.ffz_scales.get(url).copied());
    let label = st.as_ref().and_then(|st| {
        let provider_tab = match provider {
            "Twitch" | "Kick" => Provider::Platform,
            "7TV" => Provider::SevenTv,
            "BTTV" => Provider::Bttv,
            "FFZ" => Provider::Ffz,
            _ => return None,
        };
        let is_picture = |picture: &str| {
            picture == url
                || picture
                    .rsplit_once('/')
                    .zip(url.rsplit_once('/'))
                    .is_some_and(|((catalog, _), (line, _))| catalog == line)
        };
        for section in [true, false]
            .into_iter()
            .flat_map(|broadcaster| catalog_sections(&st.cat, platform, provider_tab, broadcaster))
            .filter(|section| {
                section
                    .emotes
                    .iter()
                    .any(|(emote, picture)| emote == name && is_picture(picture))
            })
        {
            if provider == "Twitch" {
                let owner = crate::i18n::translations("emotes.from_channel")
                    .filter_map(|title| title.split_once("{channel}"))
                    .find_map(|(prefix, suffix)| section.title.strip_prefix(prefix)?.strip_suffix(suffix));
                if let Some(owner) = owner {
                    return Some(owner.to_owned());
                }
            }
            if [
                "emotes.channel_emotes",
                "emotes.channel_7tv",
                "emotes.channel_ffz",
                "emotes.kick_channel_emotes",
                "emotes.kick_subscriber_emotes",
            ]
            .iter()
            .flat_map(|key| crate::i18n::translations(key))
            .any(|title| section.title == title)
            {
                return Some(match platform {
                    "twitch" if !cfg.twitch.channel.is_empty() => cfg.twitch.channel.clone(),
                    "twitch" => cfg
                        .twitch
                        .broadcaster
                        .as_ref()
                        .map(|account| account.login.clone())
                        .unwrap_or_default(),
                    "kick"
                        if provider == "7TV"
                            || cfg.kick.channel.is_empty()
                            || cfg
                                .kick
                                .broadcaster
                                .as_ref()
                                .is_none_or(|account| account.username.eq_ignore_ascii_case(&kick_slug(cfg))) =>
                    {
                        kick_slug(cfg)
                    }
                    "youtube" if cfg.youtube.channel_id.starts_with('@') => cfg.youtube.channel_id.clone(),
                    _ => String::new(),
                });
            }
        }
        None
    });
    let caption = label
        .filter(|label| !label.is_empty())
        .map_or_else(|| provider.to_owned(), |owner| format!("{provider} ({owner})"));
    json!({"caption": caption, "large": large_picture(provider, url, scale)})
}

// YouTube's native emoji cannot be sent through the text-only Data API.
fn youtube_image(url: &str) -> bool {
    url.split('/')
        .nth(2)
        .is_some_and(|host| host == "ggpht.com" || host.ends_with(".ggpht.com"))
}

/// A platform's sections (see `Store::lookup`), those whose emotes win first: the channel's and third-party
/// sets come before the globals.
fn sets(cat: &Catalog, platform: usize) -> impl Iterator<Item = &EmoteSection> {
    let none = &[][..];
    let sets = match platform {
        0 => [
            &cat.twitch_7tv[0][..],
            &cat.twitch_7tv[1],
            &cat.twitch_bttv,
            &cat.twitch_ffz,
            &cat.twitch_native[0],
            &cat.twitch_native[1],
        ],
        1 => [&cat.kick_7tv[..], &cat.kick_native, none, none, none, none],
        _ => [&cat.youtube_7tv[..], &cat.youtube_bttv, none, none, none, none],
    };
    sets.into_iter().flatten()
}

/// Where each emote is in a platform's `sets` (section, place), by its name's hash: the names and addresses,
/// thousands for some accounts, are in the catalog alone.
#[derive(Default)]
struct Lookup(HashMap<u64, (u32, u32)>);

impl Lookup {
    fn new(cat: &Catalog, platform: usize) -> Self {
        let mut places = HashMap::with_capacity(sets(cat, platform).map(|s| s.emotes.len()).sum());
        for (section, set) in sets(cat, platform).enumerate() {
            for (at, (name, _)) in set.emotes.iter().enumerate() {
                let key = places.hasher().hash_one(name.as_str());
                places.entry(key).or_insert((section as u32, at as u32));
            }
        }
        // Most names of a second set are often in the first.
        places.shrink_to_fit();
        Self(places)
    }

    /// The picture of the emote called `name`.
    fn get<'a>(&self, cat: &'a Catalog, platform: usize, name: &str) -> Option<&'a str> {
        let (section, at) = *self.0.get(&self.0.hasher().hash_one(name))?;
        let (found, url) = sets(cat, platform).nth(section as usize)?.emotes.get(at as usize)?;
        (found == name).then_some(url)
    }
}

/// The emotes the picker can show, in the order it shows them (the platforms' own first), put on disk in
/// the background while the chat keeps lines: the picker opens with them drawn. Emoji are left to the
/// picker (about 1,900 pictures, 8 in 10 of what was fetched ahead, for a tab few open).
fn warm(cat: &Catalog) {
    if crate::engine::chat_keeps_lines() {
        crate::core::images::warm(warm_urls(cat), crate::engine::chat_keeps_lines);
    }
}

fn warm_urls(cat: &Catalog) -> Vec<String> {
    let sets = [
        &cat.twitch_native[0],
        &cat.twitch_native[1],
        &cat.kick_native,
        &cat.twitch_7tv[0],
        &cat.twitch_7tv[1],
        &cat.kick_7tv,
        &cat.youtube_7tv,
        &cat.twitch_bttv,
        &cat.youtube_bttv,
        &cat.twitch_ffz,
    ];
    let mut seen = std::collections::HashSet::new();
    sets.into_iter()
        .flatten()
        .flat_map(|section| section.emotes.iter().map(|emote| emote.1.as_str()))
        .filter(|url| seen.insert(*url))
        .map(str::to_owned)
        .collect()
}

fn apply_catalog(mut cat: Catalog) {
    for tiers in cat.cheermotes.values() {
        for tier in tiers {
            cat.kinds.insert(tier.url.clone(), CHEER);
        }
    }
    warm(&cat);
    let lookup = [0, 1, 2].map(|platform| Lookup::new(&cat, platform));
    let has_catalog = lookup.iter().any(|l| !l.0.is_empty());
    if let Ok(mut st) = store().lock() {
        st.lookup = lookup;
        st.seen_kick_tags.clear();
        st.cat = cat;
        HAS_CATALOG.store(has_catalog, Ordering::Relaxed);
    }
    REV.fetch_add(1, Ordering::Relaxed);
    crate::host::images_changed();
    crate::host::chat();
}

#[derive(Clone)]
struct LoadParams {
    cache_key: String,
    file_name: String,
    x: u8,
    /// Twitch is set up and on, so the emotes only it shows are loaded.
    twitch: bool,
    tw_chan_id: String,
    tw_broadcaster: Option<(String, String)>,
    tw_bot: Option<(String, String)>,
    kick_slug: String,
    /// Watched Kick channel's user ID (what 7TV indexes Kick channels by, distinct from channel_id).
    kick_chan_uid: String,
    /// Logged-in Kick broadcaster's user ID (for their personal 7TV emote set).
    kick_acct_uid: String,
    kick_user_slug: Option<String>,
    kick_token: Option<String>,
    yt_chan_id: String,
}

/// The channel read, or when none is set, the logged-in broadcaster's own.
fn kick_slug(cfg: &Config) -> String {
    let slug = crate::kick::clean_kick_channel(&cfg.kick.channel).to_lowercase();
    if !slug.is_empty() {
        return slug;
    }
    cfg.kick
        .broadcaster
        .as_ref()
        .map(|b| b.username.to_lowercase())
        .unwrap_or_default()
}

impl LoadParams {
    /// Whether a platform is set up (a login or a channel), so there are emotes to load.
    fn wanted(&self) -> bool {
        !self.tw_chan_id.is_empty()
            || self.tw_broadcaster.is_some()
            || self.tw_bot.is_some()
            || !self.kick_slug.is_empty()
            || !self.kick_chan_uid.is_empty()
            || !self.kick_acct_uid.is_empty()
            || self.kick_token.is_some()
            || !self.yt_chan_id.is_empty()
    }

    fn from_cfg(cfg: &Config) -> Self {
        let x = crate::host::image_scale();
        Self::with_scale(cfg, x)
    }

    fn with_scale(cfg: &Config, x: u8) -> Self {
        // Nothing is loaded for a platform that is off.
        let used = |id: &str| crate::core::modules::on(cfg, id);
        let (twitch, kick, youtube) = (used("twitch"), used("kick"), used("youtube"));
        let tw_broadcaster = cfg
            .twitch
            .broadcaster
            .as_ref()
            .filter(|_| twitch)
            .map(|a| (a.user_id.clone(), a.token.access_token.clone()));
        let tw_bot = cfg
            .twitch
            .bot
            .as_ref()
            .filter(|_| twitch)
            .map(|a| (a.user_id.clone(), a.token.access_token.clone()));
        // The channel read (someone else's when one is set), not the logged-in account's: its 7TV, BTTV
        // and FFZ sets are the ones chat uses.
        let tw_chan_id = if twitch {
            crate::twitch::channel_id(cfg)
        } else {
            String::new()
        };
        let kick_slug = if kick { kick_slug(cfg) } else { String::new() };
        let kick_user_slug = cfg
            .kick
            .broadcaster
            .as_ref()
            .filter(|_| kick)
            .map(|b| b.username.to_lowercase())
            .filter(|s| !s.is_empty());
        let kick_token = cfg
            .kick
            .broadcaster
            .as_ref()
            .filter(|_| kick)
            .map(|b| b.token.access_token.clone())
            .or_else(|| {
                cfg.kick
                    .bot
                    .as_ref()
                    .filter(|_| kick)
                    .map(|b| b.token.access_token.clone())
            })
            .filter(|t| !t.is_empty());
        let kick_acct_uid = cfg
            .kick
            .broadcaster
            .as_ref()
            .filter(|_| kick)
            .filter(|a| a.user_id != 0)
            .map(|a| a.user_id.to_string())
            .unwrap_or_default();
        // 7TV indexes Kick channels by their Kick user_id (NOT channel.id). When reading our own
        // channel without a cached channel_user_id, the logged-in broadcaster's user_id matches.
        let kick_chan_uid = cfg
            .kick
            .channel_user_id
            .filter(|id| kick && *id != 0)
            .map(|id| id.to_string())
            .or_else(|| {
                let own = kick_user_slug
                    .as_deref()
                    .is_some_and(|u| kick_slug.is_empty() || u == kick_slug);
                own.then(|| kick_acct_uid.clone()).filter(|s| !s.is_empty())
            })
            .unwrap_or_default();
        let yt_chan_id = if youtube {
            crate::youtube::clean_youtube_channel(&cfg.youtube.channel_id)
        } else {
            String::new()
        };
        let twitch = twitch && (tw_broadcaster.is_some() || tw_bot.is_some() || !cfg.twitch.channel.trim().is_empty());
        let b_id = tw_broadcaster.as_ref().map_or("", |(id, _)| id.as_str());
        // The tokens themselves (this key stays in memory): a new login loads again.
        let b_tok = tw_broadcaster.as_ref().map_or("", |(_, t)| t.as_str());
        let bot_id = tw_bot.as_ref().map_or("", |(id, _)| id.as_str());
        let bot_tok = tw_bot.as_ref().map_or("", |(_, t)| t.as_str());
        let k_user = kick_user_slug.as_deref().unwrap_or("");
        let k_has_tok = kick_token.is_some();
        let cache_key = format!(
            "{tw_chan_id}:{b_id}:{b_tok}:{bot_id}:{bot_tok}:{kick_slug}:{kick_chan_uid}:{kick_acct_uid}:{k_user}:{k_has_tok}:{yt_chan_id}:{x}x"
        );
        let file_id = format!("{tw_chan_id}-{b_id}-{bot_id}-{kick_slug}-{kick_chan_uid}-{k_user}-{yt_chan_id}-{x}x")
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect::<String>();
        Self {
            cache_key,
            file_name: format!("emote-catalog-v3-{file_id}"),
            x,
            twitch,
            tw_chan_id,
            tw_broadcaster,
            tw_bot,
            kick_slug,
            kick_chan_uid,
            kick_acct_uid,
            kick_user_slug,
            kick_token,
            yt_chan_id,
        }
    }
}

/// How long saved emote catalogs are considered fresh before refreshing in the background.
const FRESH: u64 = 12 * 60 * 60;
/// Wait before retrying an emote catalog fetch that failed completely.
const CATALOG_FAIL_RETRY: std::time::Duration = std::time::Duration::from_secs(60);
/// Most emote catalog files kept on disk across channel switches.
const KEEP_CATALOG_FILES: usize = 6;

/// Like `load_for_config`, for a caller that already runs on the engine's local set (the core).
pub fn load_local(config: &Config) {
    if let Some(p) = stale_params(config) {
        let key = p.cache_key.clone();
        let task = tokio::task::spawn_local(fetch_and_keep(p));
        if let Ok(mut st) = store().lock() {
            if let Some((_, old)) = st.in_flight.replace((key, task.abort_handle())) {
                old.abort();
            }
        }
    }
}

async fn fetch_and_keep(p: LoadParams) {
    let (cat, all_ok) = fetch_all(&p).await;
    let complete = all_ok && cat.loaded() && !cat.wants_login() && cat.complete_for(&p);
    if complete {
        if let Ok(val) = serde_json::to_value(&cat) {
            crate::cache::save(&p.file_name, &val);
            crate::cache::prune_prefix("emote-catalog-", "emote-catalog-v3-", KEEP_CATALOG_FILES);
        }
    }
    let apply = {
        let Ok(mut st) = store().lock() else { return };
        if st.in_flight.as_ref().is_some_and(|(k, _)| k == &p.cache_key) {
            st.in_flight = None;
        }
        // Ignore an out-of-order fetch whose config was superseded while it ran.
        if st.want_key != p.cache_key {
            false
        } else if !cat.loaded() {
            // Network failure: retry after backoff without wiping an existing catalog.
            st.failed = Some((p.cache_key.clone(), std::time::Instant::now()));
            false
        } else {
            st.loaded_key.clone_from(&p.cache_key);
            st.loaded_at = if complete {
                Some(std::time::Instant::now())
            } else {
                None
            };
            st.failed = (!complete).then(|| (p.cache_key.clone(), std::time::Instant::now()));
            true
        }
    };
    if apply {
        apply_catalog(cat);
    }
    // The answers took megabytes that are free now; with a window open they are soon used again.
    if !crate::host::attached() {
        crate::trim_memory();
    }
}

/// What to fetch for `config`, or `None` when the catalog in use is the right one and fresh enough.
/// A catalog saved on disk is applied meanwhile.
fn stale_params(config: &Config) -> Option<LoadParams> {
    if crate::memory_saver() || !config.window.chat.save_history {
        return None;
    }
    let p = LoadParams::from_cfg(config);
    // No platform set up: nothing to ask anyone for.
    if !p.wanted() {
        return None;
    }
    let already_loaded_same = {
        let Ok(mut st) = store().lock() else { return None };
        st.want_key.clone_from(&p.cache_key);
        if st.in_flight.as_ref().is_some_and(|(k, _)| k == &p.cache_key) {
            return None;
        }
        if st.loaded_key == p.cache_key
            && st
                .loaded_at
                .is_some_and(|at| at.elapsed() < std::time::Duration::from_secs(FRESH))
        {
            return None;
        }
        if st
            .failed
            .as_ref()
            .is_some_and(|(k, at)| k == &p.cache_key && at.elapsed() < CATALOG_FAIL_RETRY)
        {
            return None;
        }
        st.loaded_key == p.cache_key
    };
    let mut fresh = false;
    if !already_loaded_same {
        if let Some((age, v)) = crate::cache::saved(&p.file_name) {
            if let Ok(cat) = serde_json::from_value::<Catalog>(v) {
                if cat.loaded() {
                    fresh = age < FRESH && !cat.wants_login() && cat.complete_for(&p);
                    if let Ok(mut st) = store().lock() {
                        st.loaded_key.clone_from(&p.cache_key);
                        st.loaded_at = fresh.then(|| {
                            std::time::Instant::now()
                                .checked_sub(std::time::Duration::from_secs(age))
                                .unwrap_or_else(std::time::Instant::now)
                        });
                    }
                    apply_catalog(cat);
                }
            }
        }
    }
    if fresh {
        return None;
    }
    Some(p)
}

async fn get_json(url: &str, headers: &[(String, String)]) -> (u16, Value) {
    match crate::http::read("GET", url, headers, b"").await {
        Ok(r) => (r.status, serde_json::from_slice(&r.body).unwrap_or_default()),
        Err(_) => (0, Value::Null),
    }
}

fn parse_bttv_vec(list: &Value, x: u8, kinds: &mut HashMap<String, u32>) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for e in list.as_array().into_iter().flatten() {
        if let (Some(code), Some(id)) = (e["code"].as_str(), e["id"].as_str()) {
            let url = format!("https://cdn.betterttv.net/emote/{id}/{x}x.webp");
            if BTTV_ZERO_WIDTH.contains(&code) {
                kinds.insert(url.clone(), ZERO_WIDTH);
            }
            note_width(kinds, &url, &e["width"], &e["height"]);
            out.push((code.into(), url));
        }
    }
    out
}

fn parse_ffz_vec(
    sets: &Value,
    x: u8,
    scales: &mut HashMap<String, u8>,
    kinds: &mut HashMap<String, u32>,
) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for set in sets.as_object().into_iter().flat_map(|o| o.values()) {
        for e in set["emoticons"].as_array().into_iter().flatten() {
            let urls = if e["animated"].is_object() {
                &e["animated"]
            } else {
                &e["urls"]
            };
            let url = urls[x.to_string()].as_str().or(urls["1"].as_str());
            if let (Some(name), Some(url)) = (e["name"].as_str(), url) {
                let full = if url.starts_with("//") {
                    format!("https:{url}")
                } else {
                    url.to_string()
                };
                if e["modifier"].as_bool() == Some(true) {
                    let flags = e["modifier_flags"].as_u64().unwrap_or(0) as u32;
                    kinds.insert(full.clone(), MODIFIER | (flags & 0x0FFF_FFFF));
                } else {
                    note_width(kinds, &full, &e["width"], &e["height"]);
                }
                if !urls["4"].is_string() {
                    let scale = if urls["2"].is_string() { 2 } else { 1 };
                    scales.insert(full.clone(), scale);
                }
                out.push((name.into(), full));
            }
        }
    }
    out
}

fn parse_7tv_vec(set: &Value, x: u8, kinds: &mut HashMap<String, u32>) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for e in set["emotes"].as_array().into_iter().flatten() {
        if let (Some(name), Some(host)) = (e["name"].as_str(), e.pointer("/data/host/url").and_then(Value::as_str)) {
            let base = if host.starts_with("http") {
                host.to_string()
            } else {
                format!("https:{host}")
            };
            let url = format!("{base}/{x}x.webp");
            let item_zw = (e["flags"].as_u64().unwrap_or(0) & 1) != 0;
            let data_zw = (e.pointer("/data/flags").and_then(Value::as_u64).unwrap_or(0) & 256) != 0;
            if item_zw || data_zw {
                kinds.insert(url.clone(), ZERO_WIDTH);
            }
            if let Some(file) = e.pointer("/data/host/files/0") {
                note_width(kinds, &url, &file["width"], &file["height"]);
            }
            out.push((name.into(), url));
        }
    }
    out
}

fn twitch_emote_url(id: &str, x: u8) -> String {
    let scale = if x >= 2 { "2.0" } else { "1.0" };
    format!("https://static-cdn.jtvnw.net/emoticons/v2/{id}/default/dark/{scale}")
}

/// Fetch Twitch Helix emotes for a specific account (`user_id` + `token`), falling back to channel +
/// global emotes when `user:read:emotes` hasn't been granted yet.
/// The display names of the channels that own emotes (Helix `users`, up to 100 a time).
async fn owner_names(
    by_owner: &std::collections::BTreeMap<String, Vec<(String, String)>>,
    headers: &[(String, String)],
) -> HashMap<String, String> {
    let ids: Vec<&String> = by_owner.keys().collect();
    let mut names = HashMap::new();
    for chunk in ids.chunks(100) {
        let q: Vec<String> = chunk
            .iter()
            .map(|id| format!("id={}", crate::commands::url_encode(id)))
            .collect();
        let url = format!("{}/users?{}", crate::twitch::HELIX_URL, q.join("&"));
        let (_, body) = get_json(&url, headers).await;
        for u in body["data"].as_array().into_iter().flatten() {
            if let (Some(id), Some(name)) = (u["id"].as_str(), u["display_name"].as_str()) {
                names.insert(id.to_string(), name.to_string());
            }
        }
    }
    names
}

async fn fetch_twitch_account_emotes(
    chan_id: &str,
    acct: Option<&(String, String)>,
    is_bot: bool,
    x: u8,
) -> Vec<EmoteSection> {
    let Some((uid, token)) = acct.filter(|(_, t)| !t.is_empty()) else {
        return if is_bot {
            vec![EmoteSection {
                title: tr("emotes.bot_emotes").into(),
                note: Some(tr("emotes.no_twitch_bot").into()),
                emotes: Vec::new(),
            }]
        } else {
            Vec::new()
        };
    };
    let headers = vec![
        ("Client-Id".to_string(), crate::twitch::client_id()),
        ("Authorization".to_string(), format!("Bearer {token}")),
    ];

    // 1. Try `GET chat/emotes/user` (all unlocked account + sub + follower + global emotes).
    let mut channel_emotes = Vec::new();
    let mut unlocked_emotes = Vec::new();
    // The unlocked ones of each channel that owns them (subscriptions, follower emotes...).
    let mut by_owner: std::collections::BTreeMap<String, Vec<(String, String)>> = Default::default();
    let mut global_emotes = Vec::new();
    let mut cursor = String::new();
    let mut user_ep_ok = false;
    let mut missing_scope = false;
    for _ in 0..6 {
        let mut url = format!(
            "{}/chat/emotes/user?user_id={}",
            crate::twitch::HELIX_URL,
            crate::commands::url_encode(uid)
        );
        if !chan_id.is_empty() {
            url.push_str(&format!("&broadcaster_id={}", crate::commands::url_encode(chan_id)));
        }
        if !cursor.is_empty() {
            url.push_str(&format!("&after={}", crate::commands::url_encode(&cursor)));
        }
        let (status, body) = get_json(&url, &headers).await;
        if status == 401 || status == 403 {
            missing_scope = true;
            break;
        }
        if status != 200 {
            break;
        }
        user_ep_ok = true;
        for e in body["data"].as_array().into_iter().flatten() {
            let (Some(id), Some(name)) = (e["id"].as_str(), e["name"].as_str()) else {
                continue;
            };
            let img = twitch_emote_url(id, x);
            let kind = e["emote_type"].as_str().unwrap_or("");
            let owner = e["owner_id"].as_str().unwrap_or("");
            let target = if !chan_id.is_empty() && owner == chan_id {
                &mut channel_emotes
            } else if kind == "globals" || owner == "0" || owner == "twitch" {
                &mut global_emotes
            } else if !owner.is_empty() {
                by_owner.entry(owner.to_string()).or_default()
            } else {
                &mut unlocked_emotes
            };
            if !target.iter().any(|(n, _): &(String, String)| n == name) {
                target.push((name.to_string(), img));
            }
        }
        match body.pointer("/pagination/cursor").and_then(Value::as_str) {
            Some(c) if !c.is_empty() => cursor = c.to_string(),
            _ => break,
        }
    }

    if user_ep_ok {
        let mut secs = Vec::new();
        if !channel_emotes.is_empty() {
            secs.push(EmoteSection {
                title: tr("emotes.channel_emotes").into(),
                note: None,
                emotes: channel_emotes,
            });
        }
        // One section per channel the emotes come from, named by the channel.
        let names = owner_names(&by_owner, &headers).await;
        let mut owners: Vec<(String, Vec<(String, String)>)> = by_owner
            .into_iter()
            .map(|(id, e)| (names.get(&id).cloned().unwrap_or(id), e))
            .collect();
        owners.sort_by_key(|o| o.0.to_lowercase());
        for (name, emotes) in owners {
            secs.push(EmoteSection {
                title: trf("emotes.from_channel", &[("channel", &name)]),
                note: None,
                emotes,
            });
        }
        if !unlocked_emotes.is_empty() {
            secs.push(EmoteSection {
                title: if is_bot {
                    tr("emotes.bot_unlocked_emotes").into()
                } else {
                    tr("emotes.user_unlocked_emotes").into()
                },
                note: None,
                emotes: unlocked_emotes,
            });
        } else if secs.is_empty() {
            secs.push(EmoteSection {
                title: tr("emotes.user_unlocked_emotes").into(),
                note: Some(tr("emotes.no_unlocked_emotes").into()),
                emotes: Vec::new(),
            });
        }
        if !global_emotes.is_empty() {
            secs.push(EmoteSection {
                title: tr("emotes.twitch_global_emotes").into(),
                note: None,
                emotes: global_emotes,
            });
        }
        return secs;
    }

    // 2. Fallback: `chat/emotes` (channel) + `chat/emotes/global` (works with any valid Twitch token).
    if !chan_id.is_empty() {
        let url = format!(
            "{}/chat/emotes?broadcaster_id={}",
            crate::twitch::HELIX_URL,
            crate::commands::url_encode(chan_id)
        );
        let (_, body) = get_json(&url, &headers).await;
        for e in body["data"].as_array().into_iter().flatten() {
            if let (Some(id), Some(name)) = (e["id"].as_str(), e["name"].as_str()) {
                channel_emotes.push((name.to_string(), twitch_emote_url(id, x)));
            }
        }
    }
    let (_, gbody) = get_json(&format!("{}/chat/emotes/global", crate::twitch::HELIX_URL), &headers).await;
    for e in gbody["data"].as_array().into_iter().flatten() {
        if let (Some(id), Some(name)) = (e["id"].as_str(), e["name"].as_str()) {
            global_emotes.push((name.to_string(), twitch_emote_url(id, x)));
        }
    }
    let mut secs = Vec::new();
    if missing_scope {
        secs.push(EmoteSection {
            title: tr("emotes.missing_scope").into(),
            note: Some(tr("emotes.missing_scope_note").into()),
            emotes: Vec::new(),
        });
    }
    if !channel_emotes.is_empty() {
        secs.push(EmoteSection {
            title: tr("emotes.channel_emotes").into(),
            note: None,
            emotes: channel_emotes,
        });
    }
    if !global_emotes.is_empty() {
        secs.push(EmoteSection {
            title: tr("emotes.twitch_global_emotes").into(),
            note: None,
            emotes: global_emotes,
        });
    }
    secs
}

/// Parse Kick `/emotes/{slug}` payload into `(sections, name -> [emote:id:name] map)`.
pub fn parse_kick_emotes_payload(v: &Value) -> (Vec<EmoteSection>, HashMap<String, String>) {
    let mut chan_free = Vec::new();
    let mut chan_sub = Vec::new();
    let mut collectibles = Vec::new();
    let mut user_unlocked = Vec::new();
    let mut globals = Vec::new();
    let mut tags = HashMap::new();
    for set in v.as_array().into_iter().flatten() {
        let id_str = set["id"].as_str().unwrap_or_default();
        let name_str = set["name"].as_str().unwrap_or_default();
        let is_global = id_str.eq_ignore_ascii_case("global")
            || id_str.eq_ignore_ascii_case("emojis")
            || name_str.eq_ignore_ascii_case("global")
            || name_str.eq_ignore_ascii_case("emojis");
        let is_collectible_set =
            id_str.to_lowercase().contains("collectible") || name_str.to_lowercase().contains("collectible");
        let is_user_set = id_str.eq_ignore_ascii_case("user")
            || id_str.eq_ignore_ascii_case("unlocked")
            || name_str.to_lowercase().contains("user");

        for e in set["emotes"].as_array().into_iter().flatten() {
            let id = e["id"]
                .as_u64()
                .map(|n| n.to_string())
                .or_else(|| e["id"].as_str().map(String::from))
                .unwrap_or_default();
            let Some(name) = e["name"].as_str().filter(|s| !s.is_empty()) else {
                continue;
            };
            if id.is_empty() {
                continue;
            }
            let url = format!("https://files.kick.com/emotes/{id}/fullsize");
            tags.entry(name.to_string())
                .or_insert_with(|| format!("[emote:{id}:{name}]"));
            let sub_only = e["subscribers_only"].as_bool().unwrap_or(false);
            let dst = if is_global {
                &mut globals
            } else if is_collectible_set || name.to_lowercase().starts_with("collectibles") {
                &mut collectibles
            } else if is_user_set {
                &mut user_unlocked
            } else if sub_only {
                &mut chan_sub
            } else {
                &mut chan_free
            };
            if !dst.iter().any(|(n, _): &(String, String)| n == name) {
                dst.push((name.to_string(), url));
            }
        }
    }
    let mut secs = Vec::new();
    if !chan_free.is_empty() {
        secs.push(EmoteSection {
            title: tr("emotes.kick_channel_emotes").into(),
            note: None,
            emotes: chan_free,
        });
    }
    if !collectibles.is_empty() {
        secs.push(EmoteSection {
            title: tr("emotes.kick_collectibles").into(),
            note: None,
            emotes: collectibles,
        });
    }
    if !chan_sub.is_empty() {
        secs.push(EmoteSection {
            title: tr("emotes.kick_subscriber_emotes").into(),
            note: None,
            emotes: chan_sub,
        });
    }
    if !user_unlocked.is_empty() {
        secs.push(EmoteSection {
            title: tr("emotes.user_unlocked_emotes").into(),
            note: None,
            emotes: user_unlocked,
        });
    }
    if !globals.is_empty() {
        secs.push(EmoteSection {
            title: tr("emotes.kick_global_emotes").into(),
            note: None,
            emotes: globals,
        });
    }
    (secs, tags)
}

async fn fetch_kick_native(
    slug: &str,
    user_slug: Option<&str>,
    token: Option<&str>,
) -> (Vec<EmoteSection>, HashMap<String, String>) {
    let mut headers = vec![
        ("Accept".to_string(), "application/json".to_string()),
        (
            "User-Agent".to_string(),
            "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 Chrome/131.0.0.0 Safari/537.36".to_string(),
        ),
    ];
    if let Some(tok) = token.filter(|t| !t.is_empty()) {
        headers.push(("Authorization".to_string(), format!("Bearer {tok}")));
    }

    let mut all_secs: Vec<EmoteSection> = Vec::new();
    let mut all_tags: HashMap<String, String> = HashMap::new();

    let mut merge = |(new_secs, new_tags): (Vec<EmoteSection>, HashMap<String, String>)| {
        all_tags.extend(new_tags);
        for s in new_secs {
            if let Some(existing) = all_secs.iter_mut().find(|e| e.title == s.title) {
                for (name, url) in s.emotes {
                    if !existing.emotes.iter().any(|(n, _)| n == &name) {
                        existing.emotes.push((name, url));
                    }
                }
            } else {
                all_secs.push(s);
            }
        }
    };

    // 1. If user is authenticated, query /emotes to get user unlocked sets / collectibles
    if token.is_some() {
        let (status, body) = get_json("https://kick.com/emotes", &headers).await;
        if status == 200 {
            merge(parse_kick_emotes_payload(&body));
        }
    }

    // 2. Fetch channel emotes for the channel slug (or user_slug if slug is empty)
    let target_slug = if !slug.is_empty() {
        slug
    } else {
        user_slug.unwrap_or_default()
    };

    if !target_slug.is_empty() {
        let url = format!("https://kick.com/emotes/{}", crate::commands::url_encode(target_slug));
        let (status, body) = get_json(&url, &headers).await;
        if status == 200 {
            merge(parse_kick_emotes_payload(&body));
        }
    }

    // 3. If broadcaster slug is different from channel slug, also fetch broadcaster's own channel emotes
    if let Some(u_slug) = user_slug {
        if !u_slug.is_empty() && u_slug != target_slug {
            let url = format!("https://kick.com/emotes/{}", crate::commands::url_encode(u_slug));
            let (status, body) = get_json(&url, &headers).await;
            if status == 200 {
                merge(parse_kick_emotes_payload(&body));
            }
        }
    }

    (all_secs, all_tags)
}

/// A 7TV GraphQL answer (its REST answers carry every emote's whole description: 2 MB for a big set,
/// where names and ids are 60 KB). Returns `None` on transport, non-200 HTTP, or GraphQL errors.
async fn gql_7tv(query: &str) -> Option<Value> {
    let headers = [("Content-Type".to_string(), "application/json".to_string())];
    let body = json!({ "query": query }).to_string();
    let r = crate::http::read("POST", "https://7tv.io/v4/gql", &headers, body.as_bytes())
        .await
        .ok()?;
    if r.status == 429 {
        note_seventv_rate_limit();
        return None;
    }
    if r.status != 200 {
        return None;
    }
    let v: Value = serde_json::from_slice(&r.body).ok()?;
    if v.get("errors").and_then(Value::as_array).is_some_and(|e| !e.is_empty())
        && v.get("data").is_none_or(Value::is_null)
    {
        return None;
    }
    Some(v)
}

/// The emotes of a 7TV set, as `(name, url)`, from its GraphQL `items`.
fn parse_7tv_items(items: &Value, x: u8, kinds: &mut HashMap<String, u32>) -> Vec<(String, String)> {
    items
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|e| {
            let id = e.pointer("/emote/id")?.as_str().filter(|s| !s.is_empty())?;
            let name = e["alias"]
                .as_str()
                .filter(|s| !s.is_empty())
                .or_else(|| e.pointer("/emote/defaultName")?.as_str().filter(|s| !s.is_empty()))?;
            let url = format!("https://cdn.7tv.app/emote/{id}/{x}x.webp");
            let set_zw = e.pointer("/flags/zeroWidth").and_then(Value::as_bool) == Some(true);
            let default_zw = e.pointer("/emote/flags/defaultZeroWidth").and_then(Value::as_bool) == Some(true);
            if set_zw || default_zw {
                kinds.insert(url.clone(), ZERO_WIDTH);
            }
            note_width(kinds, &url, &e["emote"]["aspectRatio"], &json!(1));
            Some((name.to_string(), url))
        })
        .collect()
}

/// The name, emotes, kinds, and health (`ok`) of the set a user has active on `platform` ("twitch", "kick", "youtube").
/// Falls back to 7TV v3 REST only when v4 GraphQL failed transiently, never on a valid empty 200 answer.
async fn fetch_7tv_user_set(
    platform: &str,
    uid: &str,
    x: u8,
) -> (String, Vec<(String, String)>, HashMap<String, u32>, bool) {
    if uid.is_empty() {
        return (String::new(), Vec::new(), HashMap::new(), true);
    }
    let (mut name, mut out, mut kinds, mut gql_failed) = (String::new(), Vec::new(), HashMap::new(), false);
    for page in 1..=10 {
        let Some(v) = gql_7tv(&format!(
            "{{ users {{ userByConnection(platform: {}, platformId: {}) {{ style {{ activeEmoteSet {{ name emotes(page: {page}, perPage: 1000) {{ items {{ alias flags {{ zeroWidth }} emote {{ id defaultName aspectRatio flags {{ defaultZeroWidth }} }} }} pageCount }} }} }} }} }} }}",
            platform.to_uppercase(),
            json!(uid)
        ))
        .await
        else {
            gql_failed = true;
            break;
        };
        let set = v.pointer("/data/users/userByConnection/style/activeEmoteSet");
        let Some(set) = set.filter(|s| s.is_object()) else {
            break;
        };
        name = set["name"].as_str().unwrap_or("").to_string();
        out.extend(parse_7tv_items(&set["emotes"]["items"], x, &mut kinds));
        if page >= set["emotes"]["pageCount"].as_u64().unwrap_or(1) {
            break;
        }
    }
    if gql_failed && out.is_empty() {
        let url = format!(
            "https://7tv.io/v3/users/{}/{}",
            platform.to_lowercase(),
            crate::commands::url_encode(uid)
        );
        let (status, v) = get_json(&url, &[]).await;
        if status == 429 {
            note_seventv_rate_limit();
            return (name, out, kinds, false);
        }
        if status == 200 && v["emote_set"].is_object() {
            name = v["emote_set"]["name"].as_str().unwrap_or("").to_string();
            out = parse_7tv_vec(&v["emote_set"], x, &mut kinds);
            return (name, out, kinds, true);
        }
        return (name, out, kinds, status == 404);
    }
    (name, out, kinds, !gql_failed)
}

/// The emotes a provider has on every channel, asked for only when a platform in use shows them.
async fn global(url: &str, wanted: bool) -> (u16, Value) {
    if !wanted {
        return (0, Value::Null);
    }
    get_json(url, &[]).await
}

async fn fetch_all(p: &LoadParams) -> (Catalog, bool) {
    let x = p.x;
    let tw_third_fut = async {
        if p.tw_chan_id.is_empty() {
            return (Value::Null, Value::Null, Vec::new(), HashMap::new(), true);
        }
        let ffz_url = format!("https://api.frankerfacez.com/v1/room/id/{}", p.tw_chan_id);
        let bttv_url = format!("https://api.betterttv.net/3/cached/users/twitch/{}", p.tw_chan_id);
        let ((_, ffz_room), (_, bttv_room), (_, s7_chan, s7_kinds, s7_ok)) = tokio::join!(
            get_json(&ffz_url, &[]),
            get_json(&bttv_url, &[]),
            fetch_7tv_user_set("twitch", &p.tw_chan_id, x),
        );
        (ffz_room, bttv_room, s7_chan, s7_kinds, s7_ok)
    };
    let tw_personal_fut = async {
        let broad = async {
            match p.tw_broadcaster.as_ref().map(|(id, _)| id.as_str()) {
                Some(b_id) if !b_id.is_empty() => {
                    let (set, kinds) = fetch_7tv_personal("TWITCH", b_id, x).await.unwrap_or_default();
                    ((!set.is_empty()).then_some(set), kinds)
                }
                _ => (None, HashMap::new()),
            }
        };
        let bot = async {
            match p.tw_bot.as_ref().map(|(id, _)| id.as_str()) {
                Some(bot_id) if !bot_id.is_empty() => {
                    let (mut set, mut kinds) = fetch_7tv_personal("TWITCH", bot_id, x).await.unwrap_or_default();
                    if bot_id != p.tw_chan_id {
                        let (_, user_set, user_kinds, _) = fetch_7tv_user_set("twitch", bot_id, x).await;
                        kinds.extend(user_kinds);
                        for (k, v) in user_set {
                            if !set.iter().any(|(n, _)| n == &k) {
                                set.push((k, v));
                            }
                        }
                    }
                    ((!set.is_empty()).then_some(set), kinds)
                }
                _ => (None, HashMap::new()),
            }
        };
        tokio::join!(broad, bot)
    };
    let kick_third_fut = async {
        let kick_chan_uid = if !p.kick_chan_uid.is_empty() {
            p.kick_chan_uid.clone()
        } else if !p.kick_slug.is_empty() {
            let url = format!(
                "https://kick.com/api/v2/channels/{}",
                crate::commands::url_encode(&p.kick_slug)
            );
            let headers = [("Accept".to_string(), "application/json".to_string())];
            let (status, body) = get_json(&url, &headers).await;
            if status == 200 {
                body["user_id"]
                    .as_u64()
                    .filter(|id| *id != 0)
                    .map(|id| id.to_string())
                    .unwrap_or_default()
            } else {
                String::new()
            }
        } else {
            String::new()
        };
        let personal_fut = async {
            if !p.kick_acct_uid.is_empty() {
                fetch_7tv_personal("KICK", &p.kick_acct_uid, x)
                    .await
                    .unwrap_or_default()
            } else {
                (Vec::new(), HashMap::new())
            }
        };
        let chan_fut = async {
            if !kick_chan_uid.is_empty() {
                let (_, k7, k7_kinds, ok) = fetch_7tv_user_set("kick", &kick_chan_uid, x).await;
                (Some(k7), k7_kinds, ok)
            } else {
                (None, HashMap::new(), p.kick_slug.is_empty())
            }
        };
        let ((personal, p_kinds), (k7, c_kinds, ok)) = tokio::join!(personal_fut, chan_fut);
        let mut kinds = p_kinds;
        kinds.extend(c_kinds);
        (personal, k7, kinds, ok)
    };
    let yt_third_fut = async {
        let yt_chan_id = if p.yt_chan_id.starts_with("UC") {
            p.yt_chan_id.clone()
        } else if !p.yt_chan_id.is_empty() {
            crate::youtube::resolve_channel_id(&p.yt_chan_id)
                .await
                .unwrap_or_default()
        } else {
            String::new()
        };
        if yt_chan_id.starts_with("UC") {
            let yb_url = format!("https://api.betterttv.net/3/cached/users/youtube/{yt_chan_id}");
            let ((_, y7, y7_kinds, y7_ok), (_, yb)) =
                tokio::join!(fetch_7tv_user_set("youtube", &yt_chan_id, x), get_json(&yb_url, &[]),);
            (y7, yb, y7_kinds, y7_ok)
        } else {
            (Vec::new(), Value::Null, HashMap::new(), p.yt_chan_id.is_empty())
        }
    };

    let tw_cheer_acct = p
        .tw_broadcaster
        .as_ref()
        .filter(|(_, t)| !t.is_empty())
        .or_else(|| p.tw_bot.as_ref().filter(|(_, t)| !t.is_empty()));
    let (
        (_, ffz_global_v),
        (_, bttv_global_v),
        (seven_global_status, seven_global_v),
        tw_broad_native,
        tw_bot_native,
        (cheermotes, cheer_kinds, cheer_ok),
        (kick_native, kick_tags),
        (ffz_room, bttv_room, tw_chan_7tv, tw_7tv_kinds, tw_7tv_ok),
        ((broad_7tv_personal, broad_p_kinds), (bot_7tv_extra, bot_p_kinds)),
        (kick_7tv_personal, kick_chan_7tv, kick_7tv_kinds, kick_7tv_ok),
        (yt_chan_7tv, yt_bttv_room, yt_7tv_kinds, yt_7tv_ok),
    ) = tokio::join!(
        global("https://api.frankerfacez.com/v1/set/global", p.twitch),
        global(
            "https://api.betterttv.net/3/cached/emotes/global",
            p.twitch || !p.yt_chan_id.is_empty()
        ),
        get_json("https://7tv.io/v3/emote-sets/global", &[]),
        fetch_twitch_account_emotes(&p.tw_chan_id, p.tw_broadcaster.as_ref(), false, x),
        fetch_twitch_account_emotes(&p.tw_chan_id, p.tw_bot.as_ref(), true, x),
        fetch_twitch_cheermotes(&p.tw_chan_id, tw_cheer_acct, x),
        fetch_kick_native(&p.kick_slug, p.kick_user_slug.as_deref(), p.kick_token.as_deref()),
        tw_third_fut,
        tw_personal_fut,
        kick_third_fut,
        yt_third_fut,
    );
    if seven_global_status == 429 {
        note_seventv_rate_limit();
    }
    let all_ok = seven_global_status == 200 && tw_7tv_ok && kick_7tv_ok && yt_7tv_ok && cheer_ok;

    let mut cat_kinds = cheer_kinds;
    cat_kinds.extend(tw_7tv_kinds);
    cat_kinds.extend(broad_p_kinds);
    cat_kinds.extend(bot_p_kinds);
    cat_kinds.extend(kick_7tv_kinds);
    cat_kinds.extend(yt_7tv_kinds);
    let mut ffz_scales = HashMap::new();
    let ffz_global = parse_ffz_vec(&ffz_global_v["sets"], x, &mut ffz_scales, &mut cat_kinds);
    let bttv_global = parse_bttv_vec(&bttv_global_v, x, &mut cat_kinds);
    let seven_global_title = seven_global_v["name"]
        .as_str()
        .filter(|s| !s.is_empty())
        .unwrap_or("7TV Global Emotes")
        .to_string();
    let seven_global = parse_7tv_vec(&seven_global_v, x, &mut cat_kinds);

    let mut twitch_bttv = Vec::new();
    let mut twitch_ffz = Vec::new();
    if !p.tw_chan_id.is_empty() {
        let ffz_ch = parse_ffz_vec(&ffz_room["sets"], x, &mut ffz_scales, &mut cat_kinds);
        if !ffz_ch.is_empty() {
            twitch_ffz.push(EmoteSection {
                title: tr("emotes.channel_ffz").into(),
                note: None,
                emotes: ffz_ch,
            });
        }
        let mut bttv_ch = parse_bttv_vec(&bttv_room["channelEmotes"], x, &mut cat_kinds);
        bttv_ch.extend(parse_bttv_vec(&bttv_room["sharedEmotes"], x, &mut cat_kinds));
        if !bttv_ch.is_empty() {
            twitch_bttv.push(EmoteSection {
                title: tr("emotes.channel_shared_bttv").into(),
                note: None,
                emotes: bttv_ch,
            });
        }
    }
    if !bttv_global.is_empty() {
        twitch_bttv.push(EmoteSection {
            title: tr("emotes.global_bttv").into(),
            note: None,
            emotes: bttv_global.clone(),
        });
    }
    if !ffz_global.is_empty() {
        twitch_ffz.push(EmoteSection {
            title: tr("emotes.global_ffz").into(),
            note: None,
            emotes: ffz_global,
        });
    }

    let build_tw_7tv = |personal: Option<Vec<(String, String)>>| -> Vec<EmoteSection> {
        let mut secs = Vec::new();
        if let Some(p_emotes) = personal {
            if !p_emotes.is_empty() {
                secs.push(EmoteSection {
                    title: tr("emotes.account_7tv").into(),
                    note: None,
                    emotes: p_emotes,
                });
            }
        }
        secs.push(EmoteSection {
            title: tr("emotes.channel_7tv").into(),
            note: tw_chan_7tv.is_empty().then(|| tr("emotes.no_7tv_channel_set").into()),
            emotes: tw_chan_7tv.clone(),
        });
        if !seven_global.is_empty() {
            secs.push(EmoteSection {
                title: seven_global_title.clone(),
                note: None,
                emotes: seven_global.clone(),
            });
        }
        secs
    };
    let twitch_7tv = [build_tw_7tv(broad_7tv_personal), build_tw_7tv(bot_7tv_extra)];

    let mut kick_7tv = Vec::new();
    if !kick_7tv_personal.is_empty() {
        kick_7tv.push(EmoteSection {
            title: tr("emotes.account_7tv").into(),
            note: None,
            emotes: kick_7tv_personal,
        });
    }
    if let Some(k7) = kick_chan_7tv {
        kick_7tv.push(EmoteSection {
            title: tr("emotes.channel_7tv").into(),
            note: k7.is_empty().then(|| tr("emotes.no_7tv_kick_set").into()),
            emotes: k7,
        });
    }
    if !seven_global.is_empty() {
        kick_7tv.push(EmoteSection {
            title: seven_global_title.clone(),
            note: None,
            emotes: seven_global.clone(),
        });
    }

    let mut youtube_7tv = Vec::new();
    let mut youtube_bttv = Vec::new();
    if !yt_chan_7tv.is_empty() {
        youtube_7tv.push(EmoteSection {
            title: tr("emotes.channel_7tv").into(),
            note: None,
            emotes: yt_chan_7tv,
        });
    }
    let mut yb_ch = parse_bttv_vec(&yt_bttv_room["channelEmotes"], x, &mut cat_kinds);
    yb_ch.extend(parse_bttv_vec(&yt_bttv_room["sharedEmotes"], x, &mut cat_kinds));
    if !yb_ch.is_empty() {
        youtube_bttv.push(EmoteSection {
            title: tr("emotes.channel_shared_bttv").into(),
            note: None,
            emotes: yb_ch,
        });
    }
    if !seven_global.is_empty() {
        youtube_7tv.push(EmoteSection {
            title: seven_global_title,
            note: None,
            emotes: seven_global,
        });
    }
    if !bttv_global.is_empty() {
        youtube_bttv.push(EmoteSection {
            title: tr("emotes.global_bttv").into(),
            note: None,
            emotes: bttv_global,
        });
    }

    let cat = Catalog {
        twitch_native: [tw_broad_native, tw_bot_native],
        twitch_7tv,
        twitch_bttv,
        twitch_ffz,
        ffz_scales,
        kick_native,
        kick_tags,
        kick_7tv,
        youtube_7tv,
        youtube_bttv,
        kinds: cat_kinds,
        cheermotes,
    };
    (cat, all_ok)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn completion_uses_the_senders_catalog_and_omits_unavailable_emotes() {
        let section = |title: &str, name: &str| EmoteSection {
            title: title.to_owned(),
            emotes: vec![(name.to_owned(), "https://example.test/emote".to_owned())],
            ..Default::default()
        };
        let cat = Catalog {
            twitch_native: [
                vec![section("Broadcaster", "CatBroadcaster")],
                vec![section("Bot", "CatBot")],
            ],
            twitch_bttv: vec![section("Global", "CatBttv")],
            kick_native: vec![
                section(tr("emotes.kick_subscriber_emotes"), "CatSubscriber"),
                section(tr("emotes.kick_global_emotes"), "CatKick"),
            ],
            kick_7tv: vec![
                section(tr("emotes.account_7tv"), "CatPersonal"),
                section(tr("emotes.channel_7tv"), "CatChannel"),
            ],
            ..Default::default()
        };
        let names = |platform, broadcaster| {
            matching_emotes(&cat, platform, broadcaster, "ca")
                .into_iter()
                .map(|(name, _)| name)
                .collect::<Vec<_>>()
        };
        assert_eq!(names("twitch", false), ["CatBot", "CatBttv"]);
        assert_eq!(names("twitch", true), ["CatBroadcaster", "CatBttv"]);
        assert_eq!(names("kick", false), ["CatKick", "CatChannel"]);
        assert_eq!(
            names("kick", true),
            ["CatSubscriber", "CatKick", "CatPersonal", "CatChannel"]
        );
        assert!(names("tiktok", true).is_empty());
        let laughs = matching_emotes(&cat, "tiktok", true, "laugh");
        assert_eq!(
            laughs.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>(),
            ["[laugh]", "[laughcry]"]
        );
    }

    #[test]
    fn preview_uses_the_largest_available_provider_picture() {
        for (provider, url, scale, large) in [
            (
                "7TV",
                "https://cdn.7tv.app/emote/id/1x.webp",
                None,
                Some("https://cdn.7tv.app/emote/id/4x.webp"),
            ),
            (
                "BTTV",
                "https://cdn.betterttv.net/emote/id/1x.webp",
                None,
                Some("https://cdn.betterttv.net/emote/id/3x.webp"),
            ),
            (
                "Twitch",
                "https://static-cdn.jtvnw.net/emoticons/v2/id/default/dark/1.0",
                None,
                Some("https://static-cdn.jtvnw.net/emoticons/v2/id/default/dark/3.0"),
            ),
            (
                "FFZ",
                "https://cdn.frankerfacez.com/emoticon/42/1",
                Some(4),
                Some("https://cdn.frankerfacez.com/emoticon/42/4"),
            ),
            (
                "FFZ",
                "https://cdn.frankerfacez.com/emoticon/42/animated/1",
                Some(2),
                Some("https://cdn.frankerfacez.com/emoticon/42/animated/2"),
            ),
            ("FFZ", "https://cdn.frankerfacez.com/emoticon/42/1", Some(1), None),
            ("Kick", "https://files.kick.com/emotes/id/fullsize", None, None),
            ("TikTok", "https://p16-webcast.tiktokcdn.com/emote.png", None, None),
        ] {
            assert_eq!(picture_provider("twitch", url), provider);
            assert_eq!(large_picture(provider, url, scale).as_deref(), large);
        }
    }

    #[test]
    fn tiktok_offers_its_smileys_and_only_favorites_that_can_be_sent() {
        assert!(providers_for("tiktok").contains(&Provider::Platform));
        let own = sections("tiktok", Provider::Platform, true, &[]);
        assert_eq!(own[0].emotes.len(), 24);
        assert!(own[0]
            .emotes
            .contains(&("[heart]".into(), "/overlays/-/emotes/tiktok/heart.png".into())));
        for platform in ["twitch", "all"] {
            assert!(sections(platform, Provider::Favorites, true, &own[0].emotes)[0]
                .emotes
                .is_empty());
        }
        let favorites = vec![
            ("[tiktok:123]".into(), "https://example.test/sticker.png".into()),
            ("🙂".into(), "https://example.test/emoji.png".into()),
        ];
        let sections = sections("tiktok", Provider::Favorites, true, &favorites);
        assert_eq!(sections[0].emotes.len(), 1);
        assert_eq!(sections[0].emotes[0].0, "🙂");
    }

    #[test]
    fn youtube_native_emotes_are_not_offered_for_sending() {
        assert!(!providers_for("youtube").contains(&Provider::Platform));
        let favorites = vec![
            (":yt:".into(), "https://yt3.ggpht.com/image".into()),
            ("😀".into(), twemoji("😀")),
        ];
        for platform in ["youtube", "all"] {
            let items = sections(platform, Provider::Favorites, true, &favorites);
            assert_eq!(items[0].emotes.len(), 1);
            assert_eq!(items[0].emotes[0].0, "😀");
        }
    }

    #[test]
    fn kick_emotes_are_the_logged_in_channels_when_no_other_is_set() {
        let mut cfg = Config::default();
        cfg.kick.broadcaster = Some(crate::kick::KickAccount {
            user_id: 5,
            username: "PedroZamecki".into(),
            token: Default::default(),
        });
        assert_eq!(kick_slug(&cfg), "pedrozamecki");
        cfg.kick.channel = "https://kick.com/Other".into();
        assert_eq!(kick_slug(&cfg), "other");
        assert_eq!(kick_slug(&Config::default()), "");
    }

    #[test]
    fn twitch_third_party_emotes_are_the_channel_read() {
        let mut cfg = Config::default();
        cfg.twitch.broadcaster = Some(crate::twitch::TwitchAccount {
            user_id: "10".into(),
            login: "me".into(),
            ..Default::default()
        });
        assert_eq!(LoadParams::with_scale(&cfg, 1).tw_chan_id, "10");
        cfg.twitch.channel = "other".into();
        cfg.twitch.channel_id = "20".into();
        assert_eq!(LoadParams::with_scale(&cfg, 1).tw_chan_id, "20");
    }

    #[test]
    fn reads_a_chatters_personal_7tv_set() {
        let v = json!({"data": {"users": {"userByConnection": {"personalEmoteSet": {"emotes": {"items": [
            {"alias": "mine", "emote": {"id": "A1", "defaultName": "orig"}},
            {"alias": null, "emote": {"id": "B2", "defaultName": "plain"}}
        ]}}}}}});
        assert_eq!(
            parse_7tv_personal(&v, 2, &mut HashMap::new()),
            vec![
                ("mine".into(), "https://cdn.7tv.app/emote/A1/2x.webp".into()),
                ("plain".into(), "https://cdn.7tv.app/emote/B2/2x.webp".into())
            ]
        );
        assert!(parse_7tv_personal(
            &json!({"data": {"users": {"userByConnection": null}}}),
            1,
            &mut HashMap::new()
        )
        .is_empty());
    }

    #[test]
    fn nothing_is_loaded_until_a_platform_is_set_up() {
        assert!(!LoadParams::with_scale(&Config::default(), 1).wanted());
        let mut cfg = Config::default();
        cfg.youtube.channel_id = "UCabc".into();
        assert!(LoadParams::with_scale(&cfg, 1).wanted());
        let mut cfg = Config::default();
        cfg.kick.channel = "someone".into();
        assert!(LoadParams::with_scale(&cfg, 1).wanted());
        let mut cfg = Config::default();
        cfg.twitch.broadcaster = Some(Default::default());
        assert!(LoadParams::with_scale(&cfg, 1).wanted());
    }

    #[test]
    fn a_catalog_of_any_platform_counts_as_loaded() {
        let set = |name: &str| {
            vec![EmoteSection {
                title: "x".into(),
                note: None,
                emotes: vec![(name.into(), "https://e/1".into())],
            }]
        };
        assert!(!Catalog::default().loaded());
        // Sections with only a note (nothing loaded yet) don't count.
        let noted = Catalog {
            twitch_7tv: [
                vec![EmoteSection {
                    title: "x".into(),
                    note: Some("none".into()),
                    emotes: vec![],
                }],
                vec![],
            ],
            ..Default::default()
        };
        assert!(!noted.loaded());
        // A Kick or YouTube only catalog is kept too (only Twitch's 7TV set counted before).
        let kick = Catalog {
            kick_native: set("KEKW"),
            ..Default::default()
        };
        assert!(kick.loaded());
        let youtube = Catalog {
            youtube_bttv: set("catJAM"),
            ..Default::default()
        };
        assert!(youtube.loaded());
    }

    #[test]
    fn the_emoji_table_fits_the_split() {
        let mut longest = 0;
        for (_, es) in TABLE.lines().filter_map(|l| l.split_once('\t')) {
            for e in es.split(' ').filter(|e| !e.is_empty()) {
                longest = longest.max(e.replace('\u{FE0F}', "").chars().count());
                // The ASCII fast path skips everything but keycaps.
                let first = e.as_bytes()[0];
                assert!(!first.is_ascii() || matches!(first, b'#' | b'*' | b'0'..=b'9'), "{e:?}");
                // Every emoji of the table is found as one, alone and between words.
                let line = format!("a {e} b");
                let parts = split(&line);
                assert!(
                    parts.iter().any(|(t, u)| *t == e && u.is_some()),
                    "{e:?}: {:?}",
                    parts.iter().map(|p| p.0).collect::<Vec<_>>()
                );
            }
        }
        assert!(longest <= LONGEST, "{longest}");
    }

    #[test]
    fn split_keeps_every_byte_of_any_text() {
        let samples = [
            "",
            "plain",
            "ação ünïcödé ñ",
            "日本語のテキスト",
            "#1 * 2 = 3",
            "keycap 1\u{FE0F}\u{20E3} and #\u{20E3}",
            "❤\u{FE0F}❤😀😀👍🏽👨‍👩‍👧",
            "\u{FE0F}\u{200D}\u{20E3}",
            "🏳️‍🌈🏴‍☠️ flags 🇧🇷🇺🇸",
            "a\u{0301}e\u{0301} combining",
        ];
        for text in samples {
            let parts = split(text);
            assert_eq!(parts.iter().map(|p| p.0).collect::<String>(), text, "{text:?}");
            assert!(parts.iter().all(|p| !p.0.is_empty()), "{text:?}");
            // Plain pieces never sit next to each other.
            assert!(
                parts.windows(2).all(|w| w[0].1.is_some() || w[1].1.is_some()),
                "{text:?}"
            );
        }
        let keycap = split("x 1\u{FE0F}\u{20E3}");
        assert_eq!(keycap.last().unwrap().0, "1\u{FE0F}\u{20E3}");
        assert!(keycap.last().unwrap().1.is_some());
        assert!(split("123 #hash *star").iter().all(|p| p.1.is_none()));
    }

    #[test]
    fn third_party_emote_lists_are_read() {
        let bttv = json!([{"code": "catJAM", "id": "5f1b"}, {"code": "noId"}, {"id": "noCode"}]);
        assert_eq!(
            parse_bttv_vec(&bttv, 2, &mut HashMap::new()),
            [(
                "catJAM".to_string(),
                "https://cdn.betterttv.net/emote/5f1b/2x.webp".to_string()
            )]
        );
        let ffz = json!({"3": {"emoticons": [
            {"name": "LilZ", "urls": {"1": "//cdn.frankerfacez.com/1", "2": "https://cdn.frankerfacez.com/2"}},
            {"name": "Anim", "urls": {"1": "x"}, "animated": {"1": "https://a/1"}},
            {"name": "NoUrl", "urls": {}}
        ]}});
        let mut scales = HashMap::new();
        assert_eq!(
            parse_ffz_vec(&ffz, 1, &mut scales, &mut HashMap::new()),
            [
                ("LilZ".to_string(), "https://cdn.frankerfacez.com/1".to_string()),
                ("Anim".to_string(), "https://a/1".to_string())
            ]
        );
        assert_eq!(scales["https://cdn.frankerfacez.com/1"], 2);
        assert_eq!(scales["https://a/1"], 1);
        // Asked for 4x where the requested scale is absent: the 1x picture.
        assert_eq!(
            parse_ffz_vec(&ffz, 4, &mut HashMap::new(), &mut HashMap::new())[0].1,
            "https://cdn.frankerfacez.com/1"
        );
        let seven = json!({"emotes": [
            {"name": "EZ", "data": {"host": {"url": "//cdn.7tv.app/emote/1"}}},
            {"name": "Abs", "data": {"host": {"url": "https://cdn.7tv.app/emote/2"}}},
            {"name": "NoHost", "data": {}}
        ]});
        assert_eq!(
            parse_7tv_vec(&seven, 2, &mut HashMap::new()),
            [
                ("EZ".to_string(), "https://cdn.7tv.app/emote/1/2x.webp".to_string()),
                ("Abs".to_string(), "https://cdn.7tv.app/emote/2/2x.webp".to_string())
            ]
        );
        assert!(
            parse_bttv_vec(&Value::Null, 1, &mut HashMap::new()).is_empty()
                && parse_ffz_vec(&Value::Null, 1, &mut HashMap::new(), &mut HashMap::new()).is_empty()
        );
        assert_eq!(
            twitch_emote_url("25", 1),
            "https://static-cdn.jtvnw.net/emoticons/v2/25/default/dark/1.0"
        );
        assert!(twitch_emote_url("25", 3).ends_with("/2.0"));
    }

    #[test]
    fn channel_sets_win_over_global_ones_in_chat() {
        let sec = |name: &str, url: &str| {
            vec![EmoteSection {
                title: String::new(),
                note: None,
                emotes: vec![(name.into(), url.into())],
            }]
        };
        let cat = Catalog {
            twitch_7tv: [sec("EZ", "https://7tv/channel"), vec![]],
            twitch_bttv: sec("EZ", "https://bttv/global"),
            kick_native: sec("KEKW", "https://kick/1"),
            youtube_bttv: sec("yt", "https://bttv/yt"),
            ..Default::default()
        };
        let get = |platform, name| Lookup::new(&cat, platform).get(&cat, platform, name);
        assert_eq!(get(0, "EZ"), Some("https://7tv/channel"));
        assert_eq!(get(1, "KEKW"), Some("https://kick/1"));
        assert_eq!(get(2, "yt"), Some("https://bttv/yt"));
        assert_eq!((get(0, "KEKW"), get(1, "EZ"), get(0, "")), (None, None, None));
        assert!(youtube_image("https://yt3.ggpht.com/a") && youtube_image("https://ggpht.com/a"));
        assert!(!youtube_image("https://evilggpht.com/a") && !youtube_image("ggpht.com"));
    }

    #[test]
    fn splits_emoji_out_of_text() {
        let s = split("hi😀 ❤ ok👍🏽!");
        let shown: Vec<(&str, bool)> = s.iter().map(|(t, u)| (*t, u.is_some())).collect();
        assert_eq!(
            shown,
            [
                ("hi", false),
                ("😀", true),
                (" ", false),
                ("❤", true),
                (" ok", false),
                ("👍🏽", true),
                ("!", false)
            ]
        );
        assert!(s[3].1.as_deref().unwrap().ends_with("/2764.png"));
        assert!(twemoji("👨‍👩‍👧").ends_with("/1f468-200d-1f469-200d-1f467.png"));
        assert!(split("plain text").iter().all(|x| x.1.is_none()));
        assert!(groups().any(|(g, es)| g == "Smileys & Emotion" && es.contains(&"😀")));
    }

    // The first start put about 1,900 emoji pictures on disk, hidden, for a tab few open (10% of a core
    // for minutes): only the platforms' emotes are fetched ahead, once each, in the picker's order.
    #[test]
    fn only_emotes_are_fetched_ahead_of_the_picker() {
        let section = |urls: &[&str]| EmoteSection {
            title: String::new(),
            note: None,
            emotes: urls.iter().map(|url| ("x".to_owned(), (*url).to_owned())).collect(),
        };
        let mut cat = Catalog::default();
        cat.twitch_native[0] = vec![section(&["https://a/1", "https://a/2"])];
        cat.twitch_7tv[0] = vec![section(&["https://a/2", "https://b/3"])];
        assert_eq!(warm_urls(&cat), ["https://a/1", "https://a/2", "https://b/3"]);
    }

    #[test]
    fn parses_kick_channel_and_global_emotes() {
        let payload = json!([
            {
                "id": "channel_1",
                "name": "Channel",
                "emotes": [
                    { "id": 1001, "name": "chanFree", "subscribers_only": false },
                    { "id": 1002, "name": "chanSub", "subscribers_only": true }
                ]
            },
            {
                "id": "Global",
                "name": "Global",
                "emotes": [
                    { "id": 37226, "name": "KEKW", "subscribers_only": false }
                ]
            }
        ]);
        let (secs, tags) = parse_kick_emotes_payload(&payload);
        assert_eq!(secs.len(), 3);
        assert_eq!(tags.get("KEKW").map(String::as_str), Some("[emote:37226:KEKW]"));
        assert_eq!(tags.get("chanSub").map(String::as_str), Some("[emote:1002:chanSub]"));
    }

    #[test]
    fn a_kick_emote_seen_in_chat_is_drawn_but_not_offered_as_the_users() {
        remember_kick_tag("onlySeenHere", "424242");
        assert!(third("kick", "onlySeenHere").is_some());
        assert!(third("all", "onlySeenHere").is_some());
        assert_eq!(sendable("kick", "onlySeenHere"), None);
        assert_eq!(kick_tag("onlySeenHere"), Some("[emote:424242:onlySeenHere]".into()));
    }

    #[test]
    fn the_bot_is_not_offered_the_channels_kick_subscriber_emotes() {
        let sub = EmoteSection {
            title: tr("emotes.kick_subscriber_emotes").into(),
            note: None,
            emotes: vec![("subOnly".into(), "https://files.kick.com/emotes/7/fullsize".into())],
        };
        let free = EmoteSection {
            title: tr("emotes.kick_channel_emotes").into(),
            note: None,
            emotes: vec![("free".into(), "https://files.kick.com/emotes/8/fullsize".into())],
        };
        store().lock().unwrap().cat.kick_native = vec![free, sub];
        let titles = |as_broadcaster| -> Vec<String> {
            sections("kick", Provider::Platform, as_broadcaster, &[])
                .into_iter()
                .map(|section| section.title)
                .collect()
        };
        assert_eq!(titles(true).len(), 2);
        assert_eq!(titles(false), [tr("emotes.kick_channel_emotes")]);
        store().lock().unwrap().cat.kick_native.clear();
    }

    #[test]
    fn parses_kick_collectibles_and_remembers_tags() {
        let payload = json!([
            {
                "id": "collectibles",
                "name": "Collectibles",
                "emotes": [
                    { "id": 5748016, "name": "collectiblesWIDEGIGACHAD", "subscribers_only": false }
                ]
            }
        ]);
        let (secs, tags) = parse_kick_emotes_payload(&payload);
        assert_eq!(secs.len(), 1);
        assert_eq!(secs[0].title, tr("emotes.kick_collectibles"));
        assert_eq!(secs[0].emotes[0].0, "collectiblesWIDEGIGACHAD");
        assert_eq!(
            tags.get("collectiblesWIDEGIGACHAD").map(String::as_str),
            Some("[emote:5748016:collectiblesWIDEGIGACHAD]")
        );

        remember_kick_tag("collectiblesWIDEGIGACHAD", "5748016");
        assert_eq!(
            kick_tag("collectiblesWIDEGIGACHAD"),
            Some("[emote:5748016:collectiblesWIDEGIGACHAD]".into())
        );
    }

    #[test]
    fn kick_7tv_uses_channel_user_id_and_versions_cache_filename() {
        let mut cfg = Config::default();
        cfg.kick.channel = "yoda".into();
        // channel_id (64245633) is NOT what 7TV indexes Kick channels by; user_id (65393138) is.
        cfg.kick.channel_id = Some(64_245_633);
        cfg.kick.channel_user_id = Some(65_393_138);
        cfg.kick.broadcaster = Some(crate::kick::KickAccount {
            user_id: 999,
            username: "myacct".into(),
            token: Default::default(),
        });
        let p = LoadParams::with_scale(&cfg, 2);
        assert_eq!(p.kick_chan_uid, "65393138");
        assert_eq!(p.kick_acct_uid, "999");
        assert!(p.file_name.starts_with("emote-catalog-v3-"));
        assert!(p.file_name.contains("65393138"));

        // Without channel_user_id on someone else's channel, never substitute broadcaster.user_id or channel_id.
        cfg.kick.channel_user_id = None;
        let p_unresolved = LoadParams::with_scale(&cfg, 2);
        assert_eq!(p_unresolved.kick_chan_uid, "");
        assert_ne!(p_unresolved.file_name, p.file_name);
        assert_ne!(p_unresolved.cache_key, p.cache_key);

        // When reading our own channel, broadcaster.user_id is the channel's user_id too.
        cfg.kick.channel = "myacct".into();
        let p_own = LoadParams::with_scale(&cfg, 2);
        assert_eq!(p_own.kick_chan_uid, "999");
    }

    #[test]
    fn parse_7tv_items_and_personal_skip_empty_alias_and_include_special_sets() {
        let v = json!({"data": {"users": {"userByConnection": {
            "personalEmoteSet": {"emotes": {"items": [
                {"alias": "", "emote": {"id": "A1", "defaultName": "wow"}},
                {"alias": "custom", "emote": {"id": "B2", "defaultName": "orig"}},
                {"alias": "bad", "emote": {"id": "", "defaultName": "none"}}
            ]}},
            "specialEmoteSets": [
                {"emotes": {"items": [
                    {"alias": "", "emote": {"id": "C3", "defaultName": "specialOne"}},
                    {"alias": "custom", "emote": {"id": "D4", "defaultName": "dup"}}
                ]}}
            ]
        }}}});
        assert_eq!(
            parse_7tv_personal(&v, 2, &mut HashMap::new()),
            vec![
                ("wow".into(), "https://cdn.7tv.app/emote/A1/2x.webp".into()),
                ("custom".into(), "https://cdn.7tv.app/emote/B2/2x.webp".into()),
                ("specialOne".into(), "https://cdn.7tv.app/emote/C3/2x.webp".into()),
            ]
        );
    }

    #[test]
    fn a_platform_that_is_off_loads_no_emotes() {
        let mut cfg = Config::default();
        cfg.twitch.channel = "alanzoka".into();
        cfg.twitch.channel_id = "123".into();
        cfg.kick.channel = "yoda".into();
        cfg.kick.channel_user_id = Some(65_393_138);
        let both = LoadParams::with_scale(&cfg, 2);
        assert!(both.twitch && !both.tw_chan_id.is_empty() && !both.kick_slug.is_empty());
        cfg.modules_off = vec!["twitch".into()];
        let kick = LoadParams::with_scale(&cfg, 2);
        assert!(!kick.twitch && kick.tw_chan_id.is_empty());
        assert_eq!(kick.kick_slug, "yoda");
        assert_ne!(kick.cache_key, both.cache_key, "turning one off loads the rest again");
        cfg.modules_off.push("kick".into());
        assert!(!LoadParams::with_scale(&cfg, 2).wanted());
    }

    #[test]
    fn complete_for_rejects_partial_catalogs_where_a_configured_platform_failed() {
        let mut cfg = Config::default();
        cfg.twitch.channel = "alanzoka".into();
        cfg.twitch.channel_id = "123".into();
        cfg.kick.channel = "yoda".into();
        cfg.kick.channel_user_id = Some(65_393_138);
        let p = LoadParams::with_scale(&cfg, 2);

        let sec = |name: &str| {
            vec![EmoteSection {
                title: "set".into(),
                note: None,
                emotes: vec![(name.into(), "https://e/1".into())],
            }]
        };
        // Twitch loaded, Kick completely failed -> not complete, must not cache as fresh for 12h.
        let partial = Catalog {
            twitch_7tv: [sec("Kappa"), vec![]],
            ..Default::default()
        };
        assert!(partial.loaded());
        assert!(!partial.complete_for(&p));

        // Both Twitch and Kick loaded -> complete.
        let full = Catalog {
            twitch_7tv: [sec("Kappa"), vec![]],
            kick_7tv: sec("wow"),
            ..Default::default()
        };
        assert!(full.complete_for(&p));
    }

    #[test]
    fn parses_zero_width_and_ffz_modifier_flags_from_api_payloads() {
        let mut kinds = HashMap::new();
        let s7_v3 = json!({"emotes": [
            {"name": "PETPET", "flags": 1, "data": {"flags": 256, "host": {"url": "//cdn.7tv.app/emote/zw-v3"}}},
            {"name": "Plain", "flags": 0, "data": {"flags": 0, "host": {"url": "//cdn.7tv.app/emote/plain-v3"}}}
        ]});
        let v3 = parse_7tv_vec(&s7_v3, 2, &mut kinds);
        assert_eq!(kinds.get(&v3[0].1).copied().unwrap_or(0) & ZERO_WIDTH, ZERO_WIDTH);
        assert_eq!(kinds.get(&v3[1].1).copied().unwrap_or(0), 0);
        // Parsing into a local map does not pollute global extra_kinds.
        assert_eq!(kind(&v3[0].1), 0);

        let s7_v4 = json!([
            {"alias": "SnowTime", "flags": {"zeroWidth": true}, "emote": {"id": "zw-v4-set", "defaultName": "SnowTime", "flags": {"defaultZeroWidth": false}}},
            {"alias": "", "flags": {"zeroWidth": false}, "emote": {"id": "zw-v4-def", "defaultName": "SteerR", "flags": {"defaultZeroWidth": true}}},
            {"alias": "Normal", "flags": {"zeroWidth": false}, "emote": {"id": "plain-v4", "defaultName": "Normal", "flags": {"defaultZeroWidth": false}}}
        ]);
        let v4 = parse_7tv_items(&s7_v4, 2, &mut kinds);
        assert_eq!(kinds.get(&v4[0].1).copied().unwrap_or(0) & ZERO_WIDTH, ZERO_WIDTH);
        assert_eq!(kinds.get(&v4[1].1).copied().unwrap_or(0) & ZERO_WIDTH, ZERO_WIDTH);
        assert_eq!(kinds.get(&v4[2].1).copied().unwrap_or(0), 0);

        let bttv = json!([
            {"code": "SantaHat", "id": "bttv-hat"},
            {"code": "KEKW", "id": "bttv-plain"}
        ]);
        let b = parse_bttv_vec(&bttv, 2, &mut kinds);
        assert_eq!(kinds.get(&b[0].1).copied().unwrap_or(0) & ZERO_WIDTH, ZERO_WIDTH);
        assert_eq!(kinds.get(&b[1].1).copied().unwrap_or(0), 0);

        let ffz = json!({"1539687": {"emoticons": [
            {"name": "ffzX", "modifier": true, "modifier_flags": 3, "urls": {"1": "https://cdn.frankerfacez.com/emote/mod-x/1"}},
            {"name": "ffzY", "modifier": true, "modifier_flags": 5, "urls": {"1": "https://cdn.frankerfacez.com/emote/mod-y/1"}},
            {"name": "ffzW", "modifier": true, "modifier_flags": 9, "urls": {"1": "https://cdn.frankerfacez.com/emote/mod-w/1"}},
            {"name": "ffzCursed", "modifier": true, "modifier_flags": 16385, "urls": {"1": "https://cdn.frankerfacez.com/emote/mod-c/1"}},
            {"name": "ffzHyper", "modifier": true, "modifier_flags": 12289, "urls": {"1": "https://cdn.frankerfacez.com/emote/mod-h/1"}},
            {"name": "ffzSpin", "modifier": true, "modifier_flags": 129, "urls": {"1": "https://cdn.frankerfacez.com/emote/mod-s/1"}}
        ]}});
        let parsed = parse_ffz_vec(&ffz, 1, &mut HashMap::new(), &mut kinds);
        let k_of = |i: usize| kinds.get(&parsed[i].1).copied().unwrap_or(0);
        let mods_of = |i: usize| modifier_names(k_of(i)).collect::<Vec<_>>();
        assert_eq!(mods_of(0), ["flipX"]);
        assert_eq!(mods_of(1), ["flipY"]);
        assert_eq!(mods_of(2), ["wide"]);
        assert_eq!(mods_of(3), ["cursed"]);
        assert_eq!(mods_of(4), ["hyperRed"]);
        assert!(mods_of(5).is_empty());
        assert_ne!(k_of(5) & MODIFIER, 0);
        assert_ne!(k_of(5) & FFZ_HIDDEN, 0);

        // Catalog kinds and personal kinds are both visible through kind() without sharing a global cap.
        let personal_url = "https://cdn.7tv.app/emote/personal-only-zw/2x.webp";
        personal_store()
            .lock()
            .unwrap()
            .kinds
            .insert(personal_url.into(), ZERO_WIDTH);
        assert_eq!(kind(personal_url) & ZERO_WIDTH, ZERO_WIDTH);
        personal_store().lock().unwrap().kinds.remove(personal_url);
        assert_eq!(kind(personal_url), 0);
    }

    #[test]
    fn parses_helix_cheermotes_and_matches_cheer_tokens() {
        let payload = json!({"data": [{
            "prefix": "Cheer",
            "tiers": [
                {"min_bits": 1, "color": "#979797", "images": {"dark": {"animated": {"1": "https://cdn.example/cheer/1.gif", "2": "https://cdn.example/cheer/1-2x.gif"}}}},
                {"min_bits": 100, "color": "#9c3ee8", "images": {"dark": {"animated": {"1": "https://cdn.example/cheer/100.gif", "2": "https://cdn.example/cheer/100-2x.gif"}}}}
            ]
        }]});
        let mut kinds = HashMap::new();
        let map = parse_cheermotes(&payload, 2, &mut kinds);
        assert_eq!(map["cheer"].len(), 2);
        assert_eq!(map["cheer"][1].url, "https://cdn.example/cheer/100-2x.gif");
        assert_eq!(map["cheer"][1].color, "#9c3ee8");
        assert_eq!(
            kinds.get("https://cdn.example/cheer/100-2x.gif").copied().unwrap_or(0) & CHEER,
            CHEER
        );
        assert_eq!(
            kind("https://d3aqoihi2n8ty8.cloudfront.net/actions/cheer/dark/animated/100/2.gif") & CHEER,
            CHEER
        );
        assert_eq!(
            picture_provider(
                "twitch",
                "https://d3aqoihi2n8ty8.cloudfront.net/actions/cheer/dark/animated/100/2.gif"
            ),
            "Twitch"
        );
        assert_eq!(parse_cheer_word("Cheer250"), Some(("Cheer", 250)));
        assert_eq!(parse_cheer_word("Cheer0"), None);
        assert_eq!(parse_cheer_word("Cheer0100"), None);
        assert_eq!(parse_cheer_word("goal01"), None);
        assert_eq!(parse_cheer_word("100"), None);
        assert_eq!(parse_cheer_word("Cheer"), None);
        assert_eq!(cheermote_tier("Cheer", 250), 100);
        assert_eq!(cheermote_tier("Cheer", 5000), 5000);
        let matched = match_cheermote("Cheer500").unwrap();
        assert_eq!((matched.0.as_str(), matched.1), ("Cheer", 500));
        assert!(matched.2.contains("cheer") && matched.2.contains("100"));
        assert!(match_cheermote("NotACheer100").is_none());
    }
}

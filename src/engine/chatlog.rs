//! The chat window's side of the engine: every platform's chat (through `Engine::chat`) kept in one
//! bounded log, recent history from the platform (memory only) merged before a divider,
//! the Kick emotes seen, and sending to one platform or several with each platform's emote format.

use super::Engine;
use crate::commands::Chat;
use crate::i18n::tr;
use crate::model::Obj;
use crate::packed::Packed;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;

/// Every platform, in the order they are listed.
pub const PLATFORMS: [&str; 4] = ["twitch", "youtube", "kick", "tiktok"];

/// A platform's name as people read it.
pub fn platform_name(platform: &str) -> &'static str {
    match platform {
        "twitch" => "Twitch",
        "youtube" => "YouTube",
        "kick" => "Kick",
        _ => "TikTok",
    }
}

/// Historical lines kept per platform across restarts / on room join.
const KEEP_HISTORY: usize = 100;
/// Kick emotes remembered (the most recent).
const EMOTES: usize = 300;

fn is_false(b: &bool) -> bool {
    !*b
}

fn is_zero(n: &u64) -> bool {
    *n == 0
}

/// What a chat message's actions do.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Moderate {
    Delete,
    /// Seconds.
    Timeout(u64),
    Ban,
    /// For that many seconds (30 to 1800 on Twitch), or until the stream ends.
    Pin(Option<u64>),
    Unpin,
}

/// A platform's error as the chat shows it: what it says, without the HTTP and JSON around it.
fn plain_error(err: &str) -> String {
    let said = err
        .find('{')
        .and_then(|i| serde_json::from_str::<Value>(&err[i..]).ok())
        .and_then(|v| v["message"].as_str().map(str::to_string));
    said.unwrap_or_else(|| err.to_string())
}

/// One chat line, as the window shows it: emotes by their display name.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Line {
    #[serde(skip)]
    pub seq: u64,
    pub platform: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub msg_id: String,
    pub time: String,
    /// When it was sent, in ms since the epoch (0 when the platform didn't say): history from every
    /// platform is put in this order.
    #[serde(skip)]
    pub ts: i64,
    pub user: String,
    pub user_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub handle: Option<Box<str>>,
    pub text: String,
    /// The emotes in `text`: name and picture URL.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub emotes: Vec<(String, String)>,
    /// URL of a standalone Twitch GIF message.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub gif: String,
    /// Roles, shown as badges when no explicit badge list is present.
    #[serde(skip_serializing_if = "is_false")]
    pub broadcaster: bool,
    #[serde(skip_serializing_if = "is_false")]
    pub moderator: bool,
    #[serde(skip_serializing_if = "is_false")]
    pub vip: bool,
    #[serde(skip_serializing_if = "is_false")]
    pub subscriber: bool,
    /// The badges the chatter wears, directly from the platform.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub badges: Vec<super::badge::Badge>,
    /// The name's colour ("#RRGGBB") from the platform.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub color: String,
    /// Not a chat message: a send that failed, dev-mode output, or the history divider.
    #[serde(skip_serializing_if = "is_false")]
    pub note: bool,
    /// The divider between history and live messages: rendered without timestamp.
    #[serde(skip_serializing_if = "is_false")]
    pub welcome: bool,
    /// Pre-join message (loaded from cache or platform history; never triggers commands/actions).
    #[serde(skip_serializing_if = "is_false")]
    pub historical: bool,
    /// The message this one answers: who wrote it and what it said.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reply: Option<Reply>,
    /// Deleted by a moderator (or its sender timed out or banned): shown struck through.
    #[serde(skip_serializing_if = "is_false")]
    pub deleted: bool,
    /// Pinned from here, until when (ms since the epoch; u64::MAX: until the stream ends).
    #[serde(skip)]
    pub pinned: Option<u64>,
    /// An event shown in the chat (a sub, a gift, a raid...): what happened, and its icon. `text` is
    /// what its sender wrote with it, if anything.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub event: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub icon: String,
    /// What a reward or a power-up cost (0: nothing said), and the icon of what it was paid in
    /// (empty: channel points).
    #[serde(skip_serializing_if = "is_zero")]
    pub cost: u64,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub cost_icon: String,
    /// A picture that goes with an event (a reward's icon, an emote it unlocked, a gift), as a URL, and
    /// whether it is drawn big (a gigantified emote).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub picture: String,
    #[serde(skip_serializing_if = "is_false")]
    pub huge: bool,
    /// A colour that sets the line apart ("#RRGGBB"): events, highlighted and first messages.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub accent: String,
    /// What's special about a message, said above it ("Highlighted", "First message").
    #[serde(skip_serializing_if = "String::is_empty")]
    pub tag: String,
    /// The browser's moderator feed identified the author of this exact message as a raider.
    #[serde(skip)]
    pub raid_source: Option<Box<str>>,
    /// Ours, shown the moment it was sent: the platform's own copy (with its id) replaces it when it comes.
    #[serde(skip)]
    pub local: bool,
    /// A `/me` message: shown in italics, in the sender's colour.
    #[serde(skip_serializing_if = "is_false")]
    pub action: bool,
    /// Partner channel this message came from in a Twitch Shared Chat session.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_channel: Option<Box<SourceChannel>>,
}

/// The partner channel a Twitch Shared Chat message came from.
#[derive(Clone, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SourceChannel {
    pub id: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub login: String,
    pub name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub msg_id: String,
}

/// The words of a `/me` message sent as an action (`/me waves` or IRC's `\x01ACTION waves\x01`).
pub fn action_of(text: &str) -> Option<&str> {
    text.strip_prefix("\x01ACTION ")
        .and_then(|s| s.strip_suffix('\x01'))
        .or_else(|| text.strip_prefix("/me ").filter(|s| !s.is_empty()))
}

/// An event the chat shows: its platform, icon, colour, words (an i18n key, with the trigger's
/// %variables%), and the variable holding what its sender wrote (when the chat doesn't show it already).
struct Ev {
    platform: &'static str,
    icon: &'static str,
    accent: &'static str,
    says: &'static str,
    with: Option<&'static str>,
    /// The argument holding what it cost, and what it was paid in (an icon; "" for channel points).
    cost: Option<&'static str>,
    cost_icon: &'static str,
    /// The argument holding a picture for it, and whether that picture is drawn big.
    picture: Option<&'static str>,
    huge: bool,
    /// The argument holding a colour of its own ("#RRGGBB", a reward's), over `accent`.
    color: Option<&'static str>,
}

const TWITCH: &str = "#9146FF";
const KICK: &str = "#53FC18";
const YOUTUBE: &str = "#FF0033";
const MEMBERS: &str = "#0F9D58";
const TIKTOK: &str = "#FE2C55";
const QUIET: &str = "#808080";

/// What the chat shows for trigger `kind` (none for most triggers: only what the platforms' own chats
/// show). Twitch's cheers, hype chats and power-ups are chat messages already: marked, not repeated.
fn event_of(kind: u32, a: &Obj) -> Option<Ev> {
    let yes = |k: &str| a.get(k).and_then(Value::as_bool) == Some(true);
    let ev = |platform, icon, accent, says, with| Ev {
        platform,
        icon,
        accent,
        says,
        with,
        cost: None,
        cost_icon: "",
        picture: None,
        huge: false,
        color: None,
    };
    let text = |k: &str| a.get(k).and_then(Value::as_str).unwrap_or("");
    Some(match kind {
        102 => ev("twitch", "gem", TWITCH, "chat.ev.cheer", None),
        103 => ev("twitch", "star", TWITCH, "chat.ev.sub", None),
        104 => ev("twitch", "star", TWITCH, "chat.ev.resub", Some("message")),
        // A gift of a bomb: the bomb says it once.
        105 if yes("fromGiftBomb") => return None,
        105 => ev("twitch", "gift", TWITCH, "chat.ev.gift_sub", None),
        106 => ev("twitch", "gift", TWITCH, "chat.ev.gift_bomb", None),
        107 => ev("twitch", "swords", TWITCH, "chat.ev.raid", None),
        112 => Ev {
            cost: Some("rewardCost"),
            picture: Some("rewardImage"),
            color: Some("rewardColor"),
            ..ev("twitch", "", TWITCH, "chat.ev.reward", Some("rawInput"))
        },
        // The rewards every channel has (highlight a message, unlock an emote...) and the power-ups.
        194 => {
            let (says, icon) = match text("rewardType") {
                "send_highlighted_message" => ("chat.ev.auto.highlight", "highlighter"),
                "single_message_bypass_sub_mode" => ("chat.ev.auto.bypass", "message-square"),
                "random_sub_emote_unlock" => ("chat.ev.auto.random_emote", "smile"),
                "chosen_sub_emote_unlock" => ("chat.ev.auto.chosen_emote", "smile"),
                "chosen_modified_sub_emote_unlock" => ("chat.ev.auto.modified_emote", "smile"),
                "message_effect" => ("chat.ev.auto.effect", "sparkles"),
                "gigantify_an_emote" => ("chat.ev.auto.gigantify", "maximize"),
                "celebration" => ("chat.ev.auto.celebration", "party-popper"),
                _ => ("chat.ev.reward_other", "sparkles"),
            };
            Ev {
                cost: Some("rewardCost"),
                picture: Some(if a.contains_key("gigantifiedEmoteUrl") {
                    "gigantifiedEmoteUrl"
                } else {
                    "unlockedEmoteUrl"
                }),
                huge: text("rewardType") == "gigantify_an_emote",
                ..ev("twitch", icon, TWITCH, says, None)
            }
        }
        196 | 496 => {
            let says = match text("powerUpType") {
                "message_effect" => "chat.ev.power.effect",
                "celebration" => "chat.ev.power.celebration",
                "gigantify_an_emote" => "chat.ev.power.gigantify",
                _ if kind == 496 => "chat.ev.power.custom",
                _ => "chat.ev.power.other",
            };
            Ev {
                cost: Some("bits"),
                cost_icon: "gem",
                picture: Some("emoteUrl"),
                huge: text("powerUpType") == "gigantify_an_emote",
                ..ev("twitch", "zap", TWITCH, says, None)
            }
        }
        472 => ev("twitch", "flame", TWITCH, "chat.ev.watch_streak", None),
        138 | 481 => {
            let color = match a.get("announceColor").and_then(Value::as_str).unwrap_or("PRIMARY") {
                "BLUE" => "#00D6D6",
                "GREEN" => "#00DB84",
                "ORANGE" => "#FF8200",
                "PURPLE" => TWITCH,
                _ => TWITCH,
            };
            let is_primary = a
                .get("announceColor")
                .and_then(Value::as_str)
                .is_none_or(|c| c == "PRIMARY");
            Ev {
                color: if is_primary { Some("channelColor") } else { None },
                ..ev("twitch", "megaphone", color, "chat.ev.announcement", Some("message"))
            }
        }
        136 => ev("twitch", "clock", QUIET, "chat.ev.timeout", None),
        137 => ev("twitch", "ban", QUIET, "chat.ev.ban", None),
        35014 => ev("kick", "star", KICK, "chat.ev.sub", None),
        35015 => ev("kick", "star", KICK, "chat.ev.resub_kick", None),
        35016 => ev("kick", "gift", KICK, "chat.ev.gift_sub_kick", None),
        35017 => ev("kick", "gift", KICK, "chat.ev.gift_bomb_kick", None),
        35018 => ev("kick", "clock", QUIET, "chat.ev.timeout", None),
        35019 => ev("kick", "ban", QUIET, "chat.ev.ban", None),
        35024 => Ev {
            cost: Some("rewardCost"),
            color: Some("reward.backgroundColor"),
            ..ev("kick", "sparkles", KICK, "chat.ev.reward_kick", Some("rawInput"))
        },
        35025 => ev("kick", "gem", KICK, "chat.ev.kicks", Some("rawInput")),
        4006 => ev(
            "youtube",
            "badge-dollar-sign",
            YOUTUBE,
            "chat.ev.superchat",
            Some("message"),
        ),
        4007 => Ev {
            picture: Some("stickerImageUrl"),
            huge: true,
            ..ev("youtube", "sticker", YOUTUBE, "chat.ev.supersticker", None)
        },
        4008 => ev("youtube", "star", MEMBERS, "chat.ev.member", None),
        4009 => ev("youtube", "star", MEMBERS, "chat.ev.milestone", Some("message")),
        4014 => ev("youtube", "gift", MEMBERS, "chat.ev.member_gift", None),
        41002 => Ev {
            cost: Some("coins"),
            cost_icon: "coins",
            picture: Some("giftPictureUrl"),
            ..ev("tiktok", "gift", TIKTOK, "chat.ev.tiktok_gift", None)
        },
        41004 => ev("tiktok", "user-plus", TIKTOK, "chat.ev.follow", None),
        41005 => ev("tiktok", "share-2", TIKTOK, "chat.ev.share", None),
        41006 => ev("tiktok", "star", TIKTOK, "chat.ev.sub", None),
        _ => return None,
    })
}

/// How many of the messages sent from here are known, and for how long: their copy comes back within seconds.
const SENT: usize = 32;
const SENT_FOR: std::time::Duration = std::time::Duration::from_secs(60);

thread_local! {
    static SENT_HERE: std::cell::RefCell<std::collections::VecDeque<(&'static str, String, std::time::Instant)>> =
        const { std::cell::RefCell::new(std::collections::VecDeque::new()) };
}

/// Streamerz sends this: by the Chat page, an action or an assistant, whichever the account.
pub fn sending(platform: &'static str, text: &str) {
    SENT_HERE.with_borrow_mut(|sent| {
        if sent.len() == SENT {
            sent.pop_front();
        }
        sent.push_back((platform, text.trim().to_owned(), std::time::Instant::now()));
    });
}

/// Whether this message is the platform's copy of one of those. Each has one copy.
fn sent_from_here(platform: &str, text: &str) -> bool {
    SENT_HERE.with_borrow_mut(|sent| {
        sent.retain(|(_, _, at)| at.elapsed() < SENT_FOR);
        let at = sent
            .iter()
            .position(|(on, said, _)| *on == platform && said == text.trim());
        at.is_some_and(|at| sent.remove(at).is_some())
    })
}

/// The same, only looked at: its copy is still to be told.
pub(super) fn is_ours(platform: &str, text: &str) -> bool {
    SENT_HERE.with_borrow(|sent| {
        let mut sent = sent.iter();
        sent.any(|(on, said, at)| *on == platform && said == text.trim() && at.elapsed() < SENT_FOR)
    })
}

/// A live message, shared by the chat log and the overlay feed.
fn live_line(c: &Chat) -> Line {
    let was_action = c.args.get("isAction").and_then(Value::as_bool).unwrap_or(false);
    let (plain, action) = match action_of(&c.text) {
        Some(a) => (a.to_string(), true),
        None => (c.text.clone(), was_action),
    };
    let (text, emotes) = normalize_line_emotes(&c.platform, plain, &c.emotes);
    let time = crate::fmt::shown_time(&crate::fmt::now());
    let handle = (c.platform == "tiktok")
        .then(|| {
            c.args
                .get("uniqueId")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .map(Box::<str>::from)
        })
        .flatten();
    let reply = Reply::from_args(&c.args);
    let text = match &reply {
        Some(r) => r.strip(&text),
        None => text,
    };
    let (tag, accent) = special(c.args.get("messageType").and_then(Value::as_str).unwrap_or(""))
        .map(|(t, a)| (t.to_string(), a.to_string()))
        .unwrap_or_default();
    let mut line = Line {
        platform: c.platform.clone(),
        msg_id: c.msg_id.clone(),
        time,
        ts: crate::fmt::now_ms() as i64,
        user: c.user.clone(),
        user_id: c.user_id.clone(),
        handle,
        reply,
        text,
        action,
        emotes,
        gif: c
            .args
            .get("messageGifUrl")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        broadcaster: c.broadcaster,
        moderator: c.moderator,
        vip: c.vip,
        subscriber: c.subscriber,
        color: c.args.get("color").and_then(|v| v.as_str()).unwrap_or("").to_string(),
        tag,
        accent,
        badges: super::badge::of_args(&c.args),
        ..Default::default()
    };
    // A message sent with a channel reward: the reward over it, with its picture and price.
    let arg = |k: &str| c.args.get(k).and_then(Value::as_str).unwrap_or("");
    if !arg("messageRewardId").is_empty() {
        line.tag = match arg("messageRewardTitle") {
            "" => crate::i18n::tr("chat.tag.reward_other").to_string(),
            title => crate::i18n::tr("chat.tag.reward").replace("%title%", title),
        };
        line.cost = c.args.get("messageRewardCost").and_then(Value::as_u64).unwrap_or(0);
        line.cost_icon = arg("messageRewardPoints").into();
        line.picture = arg("messageRewardImage").into();
        line.accent = Some(arg("messageRewardColor"))
            .filter(|c| c.len() == 7 && c.starts_with('#'))
            .unwrap_or(TWITCH)
            .into();
    }
    // A gigantified emote is the message's last emote, drawn big.
    line.huge = arg("messageType") == "power_ups_gigantified_emote";
    // Shared chat: keep the partner channel the message originated in.
    let source_id = arg("sourceBroadcasterId");
    let source_name = arg("sourceBroadcasterDisplayName");
    let source_login = arg("sourceBroadcasterUsername");
    if !source_id.is_empty() || !source_name.is_empty() {
        line.source_channel = Some(Box::new(SourceChannel {
            id: source_id.into(),
            login: source_login.into(),
            name: if !source_name.is_empty() {
                source_name.into()
            } else if !source_login.is_empty() {
                source_login.into()
            } else {
                source_id.into()
            },
            msg_id: arg("sourceMessageId").into(),
        }));
    }
    line
}

/// What sets a Twitch message apart (its EventSub `message_type`): the words above it and its colour.
fn special(message_type: &str) -> Option<(&'static str, &'static str)> {
    Some(match message_type {
        "channel_points_highlighted" => (crate::i18n::tr("chat.tag.highlighted"), TWITCH),
        "user_intro" => (crate::i18n::tr("chat.tag.first"), "#00C8AF"),
        "channel_points_sub_only" => (crate::i18n::tr("chat.tag.sub_only"), TWITCH),
        "power_ups_gigantified_emote" => (crate::i18n::tr("chat.tag.gigantified"), TWITCH),
        "power_ups_message_effect" => (crate::i18n::tr("chat.tag.effect"), TWITCH),
        _ => return None,
    })
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Reply {
    pub user: String,
    pub text: String,
}

impl Reply {
    /// From a chat's args: Twitch's `reply.*` or Kick's `replyTo`/`replyToMessage`.
    pub fn from_args(args: &crate::model::Obj) -> Option<Reply> {
        let s = |k: &str| args.get(k).and_then(Value::as_str).filter(|v| !v.is_empty());
        let user = s("reply.userName")
            .or_else(|| s("reply.userLogin"))
            .or_else(|| s("replyTo"))?;
        let text = s("reply.msgBody")
            .map(|t| t.replace(r"\s", " "))
            .or_else(|| s("replyToMessage").map(String::from))
            .unwrap_or_default();
        // Kick's emotes as their names.
        let text = without_tags(&text);
        Some(Reply {
            user: user.to_string(),
            text,
        })
    }

    /// Twitch starts a reply with "@parent ": shown above it instead.
    pub fn strip(&self, text: &str) -> String {
        let t = text.trim_start();
        if let Some(r) = t.strip_prefix('@') {
            if let Some((who, rest)) = r.split_once(' ') {
                if who.eq_ignore_ascii_case(&self.user) {
                    return rest.to_string();
                }
            } else if r.eq_ignore_ascii_case(&self.user) {
                return String::new();
            }
        }
        text.to_string()
    }
}

#[derive(Default)]
pub struct Log {
    lines: VecDeque<Line>,
    /// How many lines are kept, and for how long (the config's, taken in as lines come).
    limits: crate::ChatLimits,
    /// A sweep for lines past their lifetime is waiting to run.
    sweeping: bool,
    seq: u64,
    /// Monotonic counter for session chatters even when chat history lines are disabled.
    seen_seq: u64,
    /// Incremented when room history / welcome lines are spliced in so UI panes resync cleanly.
    reset_gen: u64,
    /// The Kick emotes seen, as Kick writes them ("[emote:1:KEKW]"): what a name typed here is sent as.
    kick_emotes: VecDeque<String>,
    /// What each chatter's messages said about them, indexed by platform then user id.
    users: [HashMap<String, Seen>; 4],
    /// Min-heap of `(last_seen, platform_idx, user_id)` for O(log N) exact LRU eviction of `users`.
    user_lru: std::collections::BinaryHeap<std::cmp::Reverse<(u64, u8, String)>>,
    /// What the platforms said about chatters (user cards), and when: reopened at once for a while.
    cards: HashMap<(String, String), (std::time::Instant, Facts)>,
    /// The message pinned in each platform's chat, if any (one each).
    pins: Vec<Pin>,
    /// The polls and predictions going on (and just over), per platform.
    polls: Vec<Poll>,
    /// The platforms whose stream has ended (until it starts again).
    ended: Vec<String>,
    viewers: [Option<u64>; 4],
    /// Development-only connection overrides for UI testing.
    simulated_connections: [Option<bool>; 4],
    /// When Twitch's pin was last asked for (it has no event for pins made elsewhere).
    twitch_pin_asked: Option<std::time::Instant>,
    /// A 5-second follow-up poll for an active Twitch pin is already scheduled.
    twitch_pin_polling: bool,
    /// The last lines trimmed off for the limits (seq, platform index or none), and how many ever were: a
    /// view in step drops just those instead of reading the whole log again.
    trimmed: VecDeque<(u64, Option<u8>)>,
    /// The sent lines whose platform copy came, the last few: a line can leave the chat before that.
    echoed: VecDeque<u64>,
    trimmed_total: u64,
    /// How sending goes on each platform, for the log.
    sends: std::collections::HashMap<&'static str, Sends>,
}

/// How sending goes on one platform since Streamerz started.
#[derive(Default)]
struct Sends {
    sent: u32,
    last: Option<std::time::Instant>,
    /// Failed in a row, and since when.
    failed: u32,
    since: Option<std::time::Instant>,
}

/// A stretch of time as the log says it.
pub(crate) fn span(secs: u64) -> String {
    match secs {
        0..=119 => format!("{secs} s"),
        120..=7199 => format!("{} min", secs / 60),
        _ => format!("{} h {} min", secs / 3600, secs % 3600 / 60),
    }
}

/// A line trimmed off for the limits: its seq and platform.
pub type Trimmed = (u64, Option<&'static str>);
/// Trimmed lines remembered for the views (one that missed more reads the whole log again).
const TRIMMED: usize = 2048;
/// Sent lines whose copy came that are remembered: more than can wait for one.
const ECHOED: usize = 32;
#[cfg(test)]
pub const TRIMMED_FOR_TESTS: usize = TRIMMED;

/// A poll or a prediction at the top of a chat: what is asked, and how the choices stand.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Poll {
    pub platform: String,
    pub id: String,
    pub title: String,
    /// A prediction (points on an outcome), not a poll (votes).
    pub prediction: bool,
    /// Each choice and its votes (a prediction's: the points put on it).
    pub choices: Vec<(String, u64)>,
    /// When voting closes (ms since the epoch), if said.
    pub ends: Option<u64>,
    /// When it ended or was locked (ms), if it has: the card stays a little, with the result.
    pub over: Option<u64>,
}

/// How long a finished poll's card stays.
const POLL_AFTER: u64 = 20_000;

impl Poll {
    pub fn live(&self, now_ms: u64) -> bool {
        self.over.is_none_or(|o| now_ms < o.saturating_add(POLL_AFTER))
    }
}

/// A message pinned at the top of a chat.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pin {
    pub platform: String,
    pub msg_id: String,
    /// Who wrote it, and what.
    pub user: String,
    pub text: String,
    /// Who pinned it (empty: not said).
    pub by: String,
    /// Until when (ms since the epoch); None: until it's unpinned or the stream ends.
    pub until: Option<u64>,
}

impl Pin {
    pub fn live(&self, now_ms: u64) -> bool {
        self.until.is_none_or(|u| u > now_ms)
    }
}

use crate::fmt::now_ms;

/// Label and value rows about a chatter.
type Facts = Vec<(String, String)>;

/// One thing a platform says about a chatter: what, and its value.
pub type Fact = (String, String);

/// How long a user card's lookup may take before it shows what it has.
const ASK_FOR: std::time::Duration = std::time::Duration::from_secs(20);

/// How long a user card's lookup is reused.
const CARD_FOR: std::time::Duration = std::time::Duration::from_secs(10 * 60);

/// A chatter, as seen in chat this session.
#[derive(Clone, Default)]
pub struct Seen {
    /// Their latest message's arguments about them (userName, isSubscribed, pronouns...).
    args: Packed,
    /// Display name or TikTok handle as seen in chat.
    pub name: String,
    pub messages: u32,
    /// The recency counter of their latest message.
    last: u64,
}

impl Seen {
    pub fn args(&self) -> Obj {
        self.args.read()
    }

    /// One of them, when it is a text.
    pub fn text(&self, name: &str) -> Option<String> {
        self.args.get(name)?.as_str().map(str::to_owned)
    }
}

/// Unix seconds as a chat line's time, as the user reads times.
pub fn local_hhmm(unix_secs: i64) -> String {
    crate::fmt::shown_clock(unix_secs)
}

/// Whether an argument is about the user rather than the message.
fn about_user(k: &str) -> bool {
    // By their first letter: every argument of every message is asked about.
    let about: &[&str] = match k.as_bytes().first() {
        Some(b'u') => &["user", "uniqueId"],
        Some(b'i') => &[
            "isSubscribed",
            "isModerator",
            "isVip",
            "isVerified",
            "isMember",
            "isSponsor",
            "isOwner",
            "isFollow",
        ],
        Some(b'p') => &["pronoun", "profile"],
        Some(b'f') => &["follow"],
        Some(b'g') => &["gifter"],
        Some(b'm') => &["member", "months"],
        Some(b's') => &["subscri"],
        Some(b't') => &["tier", "team"],
        _ => &[],
    };
    about.iter().any(|p| k.starts_with(p))
}

fn index(platform: &str) -> Option<usize> {
    PLATFORMS.iter().position(|p| *p == platform)
}

/// What an emote token shows as: Kick's "[emote:37226:KEKW]" is "KEKW"; the others as they are.
pub fn shown(token: &str) -> &str {
    token
        .strip_prefix("[emote:")
        .and_then(|t| t.strip_suffix(']'))
        .and_then(|t| t.split_once(':'))
        .map_or(token, |x| x.1)
}

/// `text` with every Kick tag in it as its emote's name, also the ones written against another word or tag.
pub fn without_tags(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("[emote:") {
        let (before, tag) = rest.split_at(at);
        let Some(end) = tag.find(']') else { break };
        let (tag, after) = tag.split_at(end + 1);
        let name = shown(tag);
        out.push_str(before);
        if name.is_empty() || name == tag {
            out.push_str(tag);
        } else {
            if out.chars().last().is_some_and(|c| !c.is_whitespace()) {
                out.push(' ');
            }
            out.push_str(name);
            if after.chars().next().is_some_and(|c| !c.is_whitespace()) {
                out.push(' ');
            }
        }
        rest = after;
    }
    out.push_str(rest);
    out
}

/// `text` written for `platform`: Kick emotes as Kick's tags (from `known` or Kick's loaded emote
/// catalog), Kick tags pasted for another platform as their names. Unicode emoji go as they are.
pub fn for_platform(text: &str, platform: &str, kick_known: &VecDeque<String>) -> String {
    text.split(' ')
        .map(|w| {
            if platform == "kick" {
                kick_known
                    .iter()
                    .find(|k| shown(k) == w && *k != w)
                    .cloned()
                    .or_else(|| crate::emotes::kick_tag(w))
                    .unwrap_or_else(|| w.to_string())
            } else {
                shown(w).to_string()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn same_msg(a: &Line, b: &Line) -> bool {
    if a.platform != b.platform {
        return false;
    }
    if !a.msg_id.is_empty() && !b.msg_id.is_empty() {
        return a.msg_id == b.msg_id;
    }
    a.user.eq_ignore_ascii_case(&b.user)
        && a.text == b.text
        && (a.time == b.time || a.time.is_empty() || b.time.is_empty())
}

impl Log {
    fn push_untrimmed(&mut self, mut l: Line) {
        if !self.limits.save_history {
            return;
        }
        self.seq += 1;
        l.seq = self.seq;
        self.lines.push_back(l);
    }

    fn push(&mut self, l: Line) {
        if !self.limits.save_history {
            return;
        }
        self.push_untrimmed(l);
        self.trim();
    }

    fn note_trimmed(&mut self, seq: u64, platform: Option<usize>) {
        let noted = (seq, platform.map(|p| p as u8));
        if self.trimmed.len() >= TRIMMED {
            self.trimmed.pop_front();
        }
        self.trimmed.push_back(noted);
        self.trimmed_total += 1;
    }

    fn record_seen(&mut self, i: usize, user_id: &str, name: &str, args: &Obj) {
        self.seen_seq += 1;
        let last_seen = self.seen_seq;
        let about = args
            .iter()
            .filter(|(k, v)| about_user(k) && !v.is_array() && !v.is_object());
        if let Some(seen) = self.users[i].get_mut(user_id) {
            seen.messages += 1;
            seen.last = last_seen;
            seen.name.clear();
            seen.name.push_str(name);
            // Almost always what they said before.
            if !seen.args.is(about.clone()) {
                seen.args = Packed::new(about);
            }
            return;
        }
        let user_cap = self.limits.total.max(256);
        let total_users: usize = self.users.iter().map(HashMap::len).sum();
        if total_users >= user_cap {
            while let Some(std::cmp::Reverse((seq, pi, uid))) = self.user_lru.pop() {
                match self.users[usize::from(pi)].get(&uid) {
                    Some(entry) if entry.last == seq => {
                        self.users[usize::from(pi)].remove(&uid);
                        break;
                    }
                    Some(entry) => {
                        let actual = entry.last;
                        self.user_lru.push(std::cmp::Reverse((actual, pi, uid)));
                    }
                    None => {}
                }
            }
        }
        self.users[i].insert(
            user_id.to_owned(),
            Seen {
                args: Packed::new(about),
                name: name.to_owned(),
                messages: 1,
                last: last_seen,
            },
        );
        self.user_lru
            .push(std::cmp::Reverse((last_seen, i as u8, user_id.to_owned())));
    }

    /// Lines over the limits go, the oldest first.
    fn trim(&mut self) -> usize {
        if !self.limits.save_history {
            let n = self.lines.len();
            if n > 0 || self.lines.capacity() > 0 {
                self.lines.clear();
                self.lines.shrink_to_fit();
                crate::trim_memory();
            }
            return n;
        }
        let limits = self.limits.clamped();
        if self.lines.len() <= limits.total.min(limits.per_platform) {
            return 0;
        }
        let mut each = [0usize; 4];
        for line in &self.lines {
            if let Some(p) = index(&line.platform) {
                each[p] += 1;
            }
        }
        let mut plat_excess = 0usize;
        let mut excess_plat = None;
        for (p, &count) in each.iter().enumerate() {
            if count > limits.per_platform {
                plat_excess += count - limits.per_platform;
                excess_plat = Some(p);
            }
        }
        let after_plat = self.lines.len().saturating_sub(plat_excess);
        let total_excess = plat_excess + after_plat.saturating_sub(limits.total);
        if total_excess == 0 {
            return 0;
        }
        if total_excess == 1 {
            let at = match excess_plat {
                Some(p) => self
                    .lines
                    .iter()
                    .position(|l| index(&l.platform) == Some(p))
                    .unwrap_or(0),
                None => 0,
            };
            let line = if at == 0 {
                self.lines.pop_front().unwrap()
            } else {
                self.lines.remove(at).unwrap()
            };
            self.note_trimmed(line.seq, index(&line.platform));
            if self.lines.capacity() > 2 * self.lines.len().max(16) {
                self.lines.shrink_to_fit();
                crate::trim_memory();
            }
            return 1;
        }
        let gone = limits.excess(self.lines.iter().map(|l| index(&l.platform)));
        let n = gone.len();
        for &at in &gone {
            let line = &self.lines[at];
            self.note_trimmed(line.seq, index(&line.platform));
        }
        if n == 1 && gone[0] == 0 {
            self.lines.pop_front();
        } else if n > 0 {
            let mut next = gone.into_iter().peekable();
            let mut idx = 0usize;
            self.lines.retain(|_| {
                let drop = next.peek() == Some(&idx);
                if drop {
                    next.next();
                }
                idx += 1;
                !drop
            });
        }
        if n > 0 && self.lines.capacity() > 2 * self.lines.len().max(16) {
            self.lines.shrink_to_fit();
            crate::trim_memory();
        }
        n
    }

    /// Lines older than their lifetime go (none when it's off). The age is of when each was said.
    fn age_out(&mut self, now: u64) -> usize {
        let life = self.limits.lifetime.saturating_mul(1000);
        let before = self.lines.len();
        if life > 0 {
            self.lines
                .retain(|l| l.ts <= 0 || now < (l.ts as u64).saturating_add(life));
        }
        let removed = before - self.lines.len();
        if removed > 0 && self.lines.capacity() > 2 * self.lines.len().max(16) {
            self.lines.shrink_to_fit();
            crate::trim_memory();
        }
        removed
    }

    fn remember_kick_emote(&mut self, name: &str, url: &str) {
        let token = if let Some(tag) = crate::emotes::kick_tag(name) {
            tag
        } else if let Some(id) = url
            .strip_prefix("https://files.kick.com/emotes/")
            .and_then(|s| s.strip_suffix("/fullsize"))
        {
            let name = shown(name);
            crate::emotes::remember_kick_tag(name, id);
            format!("[emote:{id}:{name}]")
        } else {
            name.to_owned()
        };
        let seen = &mut self.kick_emotes;
        if let Some(at) = seen.iter().position(|x| *x == token) {
            seen.remove(at);
        } else if seen.len() == EMOTES {
            seen.pop_front();
        }
        seen.push_back(token);
    }
}

/// Clean emote tokens inside `text` for non-Twitch platforms and convert `raw_emotes` to display names.
pub fn normalize_line_emotes(
    platform: &str,
    mut text: String,
    raw_emotes: &[(String, String)],
) -> (String, Vec<(String, String)>) {
    for e in raw_emotes {
        if platform != "twitch" {
            // Spaced, so "[emote:1:A][emote:1:A]" or ":a::b:" shows as separate emotes.
            text = text.replace(e.0.as_str(), &format!(" {} ", shown(&e.0)));
        }
    }
    if platform != "twitch" && !raw_emotes.is_empty() {
        text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    }
    let emotes = raw_emotes
        .iter()
        .map(|e| (shown(&e.0).to_string(), e.1.clone()))
        .collect();
    (text, emotes)
}

/// Twitch's Get Pinned Chat Message answer as a pin (none when nothing is pinned).
fn twitch_pin(d: &Value) -> Option<Pin> {
    let id = d["message_id"].as_str().filter(|s| !s.is_empty())?;
    let until = d["ends_at"]
        .as_str()
        .and_then(crate::fmt::parse_iso)
        .and_then(|secs| u64::try_from(secs).ok())
        .map(|secs| secs.saturating_mul(1000));
    Some(Pin {
        platform: "twitch".into(),
        msg_id: id.into(),
        user: d["sender_user_name"].as_str().unwrap_or("").into(),
        text: d["message"]["text"].as_str().unwrap_or("").into(),
        by: d["pinned_by_user_name"].as_str().unwrap_or("").into(),
        until,
    })
}

/// A Kick username as its page's address has it: "Some_Name" is "some-name".
fn kick_slug(name: &str) -> String {
    name.trim().to_lowercase().replace('_', "-")
}

/// What TikTok's badges are, by their kind.
fn tiktok_badge(key: &str) -> Option<String> {
    let name = match key.strip_prefix("tiktok:")? {
        "host" => tr("badge.tiktok.host"),
        "moderator" => tr("badge.tiktok.moderator"),
        "guardian" => tr("badge.tiktok.guardian"),
        "level" => tr("badge.tiktok.level"),
        "fans" => tr("badge.tiktok.fans"),
        "subscriber" => tr("badge.tiktok.subscriber"),
        "friend" => tr("badge.tiktok.friend"),
        "ranking" => tr("badge.tiktok.ranking"),
        "top_gifter" => tr("badge.tiktok.top_gifter"),
        "new_gifter" => tr("badge.tiktok.new_gifter"),
        _ => return None,
    };
    Some(name.to_owned())
}

/// A badge's name from its key, when the platform didn't give one: "kick:sub_gifter" is "Sub gifter",
/// "subscriber/12" is "Subscriber".
fn badge_name(key: &str) -> String {
    let k = key.rsplit(':').next().unwrap_or(key);
    let k = k.split('/').next().unwrap_or(k).replace('_', " ");
    let mut c = k.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
}

impl Engine {
    /// The chat log, with the config's limits in it, so what goes in is trimmed to them.
    fn chat_log_mut(&self) -> std::cell::RefMut<'_, Log> {
        let limits = self.config().window.chat.clamped();
        let mut log = std::cell::RefMut::map(self.st.borrow_mut(), |s| &mut s.chat_log);
        log.limits = limits;
        log
    }

    /// A line came: when lines have a lifetime and no sweep waits, one is set.
    fn chat_sweep_soon(self: &Rc<Self>) {
        if self.config().window.chat.lifetime > 0 && !self.st.borrow().chat_log.sweeping {
            self.chat_trim();
        }
    }

    /// The limits changed (or lines came): lines over them go now, and the ones that will be past their
    /// lifetime are taken out when it is up. Idle, with no lifetime, nothing is waiting.
    pub fn chat_trim(self: &Rc<Self>) {
        let (life, due) = {
            let mut guard = self.chat_log_mut();
            let log = &mut *guard;
            let trimmed = log.trim();
            let now = now_ms();
            let gone = log.age_out(now);
            let life = log.limits.lifetime.saturating_mul(1000);
            let oldest = log.lines.iter().filter(|l| l.ts > 0).map(|l| l.ts as u64).min();
            if trimmed > 0 || gone > 0 {
                log.reset_gen += 1;
            }
            // Sweeps come in batches (a tenth of the lifetime, at least a second), not for every line.
            let due = oldest.map(|t| t.saturating_add(life).saturating_sub(now).max((life / 10).max(1000)));
            (life, due.filter(|_| life > 0 && !log.sweeping))
        };
        crate::host::chat();
        if let (true, Some(wait)) = (life > 0, due) {
            self.chat_log_mut().sweeping = true;
            let me = self.clone();
            tokio::task::spawn_local(async move {
                tokio::time::sleep(std::time::Duration::from_millis(wait)).await;
                me.chat_log_mut().sweeping = false;
                me.chat_trim();
            });
        }
    }

    /// Chat history is never kept on disk: the platforms give it back when we join. This removes the file
    /// older versions wrote.
    pub fn forget_saved_chat_history() {
        crate::cache::forget_saved("chat-history");
    }

    /// Merge `fetched` recent messages for `platform` (oldest-to-newest) with any cached historical
    /// lines, then a divider right before live session messages (kept in memory only).
    /// Forget what `platform`'s chat showed (its channel changed): lines, pins, polls and who was seen.
    pub fn chat_forget(&self, platform: &str) {
        if platform == "kick" {
            let mut st = self.st.borrow_mut();
            st.kick_chatters = None;
            st.kick_chatters_failed = false;
            st.chat_log.kick_emotes.clear();
        }
        {
            let log = &mut self.st.borrow_mut().chat_log;
            log.lines.retain(|l| l.platform != platform);
            log.pins.retain(|p| p.platform != platform);
            log.polls.retain(|p| p.platform != platform);
            log.ended.retain(|p| p != platform);
            if let Some(i) = index(platform) {
                log.viewers[i] = None;
                log.users[i].clear();
                log.user_lru.retain(|e| usize::from(e.0 .1) != i);
            }
            log.cards.retain(|k, _| k.0 != platform);
            log.reset_gen += 1;
        }
        if platform == "youtube" {
            crate::youtube::clear_poll();
        }
        crate::host::polls_changed();
        crate::host::chat();
    }

    pub fn chat_welcome(self: &Rc<Self>, platform: &str, fetched: Vec<Line>) {
        if self.memory_saver {
            return;
        }
        if index(platform).is_none() {
            return;
        }
        self.role_from_history(platform, &fetched);
        {
            let mut guard = self.chat_log_mut();
            let log = &mut *guard;

            // What there is: history (of any platform) and live lines, in the order they came.
            let mut history: Vec<Line> = Vec::new();
            let mut live: Vec<Line> = Vec::new();
            let mut seen: Vec<Line> = Vec::new();
            for l in log.lines.drain(..) {
                if l.welcome {
                    // The divider is made again below.
                } else if l.historical && !l.note {
                    history.push(l);
                } else {
                    live.push(l);
                }
            }
            // The platform's history: what it says is fresher than what's kept, and what's already here,
            // as history or live, isn't added twice.
            history.retain(|h| h.platform != platform || !fetched.iter().any(|f| same_msg(h, f)));
            for mut f in fetched {
                f.platform = platform.to_string();
                f.historical = true;
                f.note = false;
                f.welcome = false;
                if platform == "kick" {
                    for (name, url) in &f.emotes {
                        log.remember_kick_emote(name, url);
                    }
                }
                if !history.iter().any(|m| same_msg(m, &f)) && !live.iter().any(|lv| same_msg(lv, &f)) {
                    seen.push(f.clone());
                    history.push(f);
                }
            }
            // One timeline: by when each was sent, not by which platform answered first.
            history.sort_by_key(|l| l.ts);
            // At most the last KEEP_HISTORY of each platform.
            let mut left = [0usize; 4];
            for l in &history {
                if let Some(i) = index(&l.platform) {
                    left[i] += 1;
                }
            }
            history.retain(|l| match index(&l.platform) {
                Some(i) if left[i] > KEEP_HISTORY => {
                    left[i] -= 1;
                    false
                }
                _ => true,
            });
            let has_history = !history.is_empty();
            for mut l in history {
                l.historical = true;
                log.push_untrimmed(l);
            }
            // One divider for all of them, where the history ends and live messages begin.
            if has_history {
                log.push_untrimmed(Line {
                    text: crate::i18n::tr("chat.live_below").into(),
                    note: true,
                    welcome: true,
                    ..Default::default()
                });
            }
            for l in live {
                log.push_untrimmed(l);
            }
            log.trim();
            log.reset_gen += 1;
            drop(guard);
            for l in &seen {
                self.seen_in_history(l);
            }
        }
        self.chat_sweep_soon();
        crate::host::chat();
    }

    /// Keep a chat message for the window (called by `chat`).
    pub(super) fn log_chat(self: &Rc<Self>, c: &Chat) {
        if self.memory_saver {
            if index(&c.platform).is_some() && self.listening("Chat", "Line") {
                self.chat_line_told(c, &live_line(c));
            }
            return;
        }
        // Our own message: its badges say our role now (modded or unmodded since we connected).
        let lead = c.args.get("badges").and_then(Value::as_array).is_some_and(|b| {
            b.iter().any(|b| {
                b["name"]
                    .as_str()
                    .or(b["key"].as_str())
                    .is_some_and(|n| n.contains("lead_moderator"))
            })
        });
        let shown = crate::roles::Role::from_flags(c.broadcaster, lead, c.moderator, c.vip);
        if crate::roles::seen_self(&c.platform, &c.user_id, shown) {
            crate::say(format!("{}: this account is now a {} here", c.platform, shown.name()));
            crate::host::changed();
        }
        // What the overlay pages are told, once the log is let go of (their copy is built from it).
        let mut told: Option<Line> = None;
        {
            let mut guard = self.chat_log_mut();
            let log = &mut *guard;
            let Some(i) = index(&c.platform) else { return };
            if c.platform == "kick" {
                for (name, url) in &c.emotes {
                    log.remember_kick_emote(name, url);
                }
            }
            let listening = self.listening("Chat", "Line");
            // With no history and no line left there is nothing below to match, confirm or keep.
            let only_seen = !log.limits.save_history && log.lines.is_empty();
            if only_seen && !listening {
                let handle = (c.platform == "tiktok")
                    .then(|| c.args.get("uniqueId").and_then(Value::as_str).filter(|s| !s.is_empty()))
                    .flatten();
                log.record_seen(i, &c.user_id, handle.unwrap_or(&c.user), &c.args);
                drop(guard);
                crate::host::chat();
                return;
            }
            let mut line = live_line(c);
            if c.platform == "twitch" {
                line.raid_source = self.moderator_bridge.take_raider(&c.msg_id).map(String::into_boxed_str);
            }
            log.record_seen(i, &c.user_id, line.handle.as_deref().unwrap_or(&c.user), &c.args);
            if only_seen {
                drop(guard);
                self.chat_line_told(c, &line);
                crate::host::chat();
                return;
            }
            // The platform's copy of what we sent from here: it takes the place of the line shown at send.
            let norm_user = |s: &str| -> String {
                s.chars()
                    .filter(|c| !c.is_whitespace() && *c != '@')
                    .collect::<String>()
                    .to_lowercase()
            };
            let line_handle = c
                .args
                .get("uniqueId")
                .or_else(|| c.args.get("userLogin"))
                .or_else(|| c.args.get("authorExternalChannelId"))
                .and_then(Value::as_str)
                .unwrap_or("");
            // Sent twice, the same text comes back in the order it was sent.
            let recent = log.lines.len().saturating_sub(200);
            if let Some(mine) = log.lines.iter_mut().skip(recent).find(|m| {
                m.local
                    && m.platform == line.platform
                    && m.text == line.text
                    && ((!m.user_id.is_empty() && m.user_id == line.user_id)
                        || (!line_handle.is_empty()
                            && (m.user.eq_ignore_ascii_case(line_handle)
                                || m.user_id.eq_ignore_ascii_case(line_handle)
                                || norm_user(&m.user) == norm_user(line_handle)))
                        || m.user.eq_ignore_ascii_case(&line.user)
                        || norm_user(&m.user) == norm_user(&line.user))
            }) {
                mine.local = false;
                let seq = mine.seq;
                mine.user = line.user;
                mine.user_id = line.user_id;
                if line.handle.is_some() {
                    mine.handle = line.handle;
                }
                mine.msg_id = line.msg_id;
                mine.badges = line.badges;
                mine.emotes = line.emotes;
                mine.color = line.color;
                mine.action = line.action;
                mine.gif = line.gif;
                mine.tag = line.tag;
                mine.accent = line.accent;
                mine.huge = line.huge;
                mine.cost = line.cost;
                mine.cost_icon = line.cost_icon;
                mine.picture = line.picture;
                if line.reply.is_some() {
                    mine.reply = line.reply;
                }
                (mine.broadcaster, mine.moderator, mine.vip, mine.subscriber) =
                    (line.broadcaster, line.moderator, line.vip, line.subscriber);
                // Ours, now as the platform has it: this is when the overlays get it.
                let told = listening.then(|| mine.clone());
                if log.echoed.len() >= ECHOED {
                    log.echoed.pop_front();
                }
                log.echoed.push_back(seq);
                log.reset_gen += 1;
                drop(guard);
                if let Some(line) = told {
                    self.chat_line_told(c, &line);
                }
                crate::host::chat();
                return;
            }
            // Deduplicate if a message arrived both in pre-join history and right as the live socket opened.
            if log
                .lines
                .iter()
                .rev()
                .take(20)
                .any(|prev| !prev.note && same_msg(prev, &line))
            {
                return;
            }
            line.historical = false;
            if listening {
                told = Some(line.clone());
            }
            log.push(line);
        }
        if let Some(line) = told {
            self.chat_line_told(c, &line);
        }
        self.chat_sweep_soon();
        crate::host::chat();
    }

    /// What a trigger shows in the chat, if anything (see `event_of`).
    pub(super) fn chat_event(self: &Rc<Self>, kind: u32, a: &Obj) {
        // A reward with text also arrives as a tagged chat message. A growing gift combo
        // updates the overlay on every tick, while the chat and Replay keep the completed gift.
        let live_only = (kind == 112 && a.get("rawInput").and_then(Value::as_str).is_some_and(|s| !s.is_empty()))
            || (kind == 41002
                && a.get("giftType").and_then(Value::as_u64) == Some(1)
                && a.get("repeatEnd").and_then(Value::as_bool) != Some(true));
        let shown = !self.memory_saver && !live_only && event_of(kind, a).is_some();
        if !shown && !self.listening("Chat", "Alert") {
            return;
        }
        let Some(line) = event_line(kind, a) else { return };
        if !self.memory_saver && (!live_only || kind == 112) {
            crate::core::overlay_test::remember(kind, a);
        }
        self.emit("Chat", "Alert", || alert_value(self, kind, a, &line, &avatar_of(a)));
        if !shown {
            return;
        }
        self.chat_log_mut().push(line);
        self.chat_sweep_soon();
        crate::host::chat();
    }

    /// A line from Streamerz itself (a failed send, a dev-mode send).
    pub(crate) fn chat_note(&self, platform: &str, text: String) {
        self.chat_log_mut().push(Line {
            platform: platform.into(),
            time: crate::fmt::shown_time(&crate::fmt::now()),
            user: "Streamerz".into(),
            text,
            note: true,
            ..Default::default()
        });
        crate::host::chat();
    }

    /// A note that a chat command (`/ban name`) failed. The log only says which: the rest is what somebody wrote.
    pub(crate) fn chat_failed(&self, platform: &str, command: &str, error: &str) {
        let first = command.split_whitespace().next().unwrap_or_default();
        crate::warn(format!("{}: {first} failed: {error}", platform_name(platform)));
        self.chat_note(platform, format!("{command}: {error}"));
    }

    /// Whether `platform`'s chat is in the log.
    pub fn chat_has(&self, platform: &str) -> bool {
        self.st
            .borrow()
            .chat_log
            .lines
            .iter()
            .any(|l| l.platform == platform && !l.note)
    }

    /// Current `(reset_gen, lines)` after `seq` (returns full log if `gen != client_gen`).
    pub fn chat_sync(&self, client_gen: u64, seq: u64) -> (u64, bool, Vec<Line>) {
        let st = self.st.borrow();
        let g = st.chat_log.reset_gen;
        if g != client_gen {
            (g, true, st.chat_log.lines.iter().cloned().collect())
        } else {
            let lines = &st.chat_log.lines;
            let start = lines.partition_point(|line| line.seq <= seq);
            (g, false, lines.range(start..).cloned().collect())
        }
    }

    /// How many lines were ever trimmed off for the limits, and the ones trimmed since a view counted
    /// `since`: None when more went than are remembered, or the view didn't count.
    pub fn chat_trimmed(&self, since: Option<u64>) -> (u64, Option<Vec<Trimmed>>) {
        let st = self.st.borrow();
        let log = &st.chat_log;
        let total = log.trimmed_total;
        let gone = since.filter(|since| *since <= total).and_then(|since| {
            let missed = (total - since) as usize;
            (missed <= log.trimmed.len()).then(|| {
                log.trimmed
                    .iter()
                    .skip(log.trimmed.len() - missed)
                    .map(|(seq, platform)| (*seq, platform.map(|p| PLATFORMS[p as usize])))
                    .collect()
            })
        });
        (total, gone)
    }

    /// The count a view should hold after clearing and excluding hidden platforms.
    pub fn chat_count(&self, cleared: u64, received: u64, hidden: &[&str]) -> usize {
        let st = self.st.borrow();
        let lines = &st.chat_log.lines;
        let end = lines.partition_point(|line| line.seq <= received);
        let start = lines.partition_point(|line| line.seq <= cleared).min(end);
        if hidden.is_empty() {
            end - start
        } else {
            lines
                .range(start..end)
                .filter(|line| !hidden.contains(&line.platform.as_str()))
                .count()
        }
    }

    pub(crate) fn chat_has_message(&self, platform: &str, msg_id: &str) -> bool {
        self.st
            .borrow()
            .chat_log
            .lines
            .iter()
            .rev()
            .any(|line| line.platform == platform && line.msg_id == msg_id)
    }

    pub(crate) fn mark_chat_raider(&self, msg_id: &str, source: &str) -> bool {
        let updated = {
            let mut st = self.st.borrow_mut();
            let log = &mut st.chat_log;
            let Some(line) = log
                .lines
                .iter_mut()
                .rev()
                .find(|line| line.platform == "twitch" && line.msg_id == msg_id)
            else {
                return false;
            };
            if line.raid_source.as_deref() != Some(source) {
                line.raid_source = Some(source.into());
                log.reset_gen += 1;
                true
            } else {
                false
            }
        };
        if updated {
            crate::host::chat();
        }
        true
    }

    /// The line of this message, if it is still in the log.
    pub fn chat_line_of(&self, platform: &str, msg_id: &str) -> Option<Line> {
        let st = self.st.borrow();
        let mut lines = st.chat_log.lines.iter().rev();
        lines
            .find(|line| line.msg_id == msg_id && line.platform == platform)
            .cloned()
    }

    /// The line with this `seq`, if it is still in the log.
    pub fn chat_line(&self, seq: u64) -> Option<Line> {
        let st = self.st.borrow();
        let lines = &st.chat_log.lines;
        lines
            .binary_search_by_key(&seq, |line| line.seq)
            .ok()
            .map(|at| lines[at].clone())
    }

    /// A new line, for the overlay pages that listen: `Chat.Line` for a message and `Chat.Alert` for
    /// an event shown in the chat (a sub, a gift, a raid), as the Chat page draws it (see
    /// `core::chat::overlay_line`). Nothing is built when none listens. Never called while the chat
    /// log is borrowed.
    fn chat_line_told(self: &Rc<Self>, c: &Chat, line: &Line) {
        if line.note {
            return;
        }
        let kind = if line.event.is_empty() { "Line" } else { "Alert" };
        self.emit("Chat", kind, || {
            let mut value = crate::core::chat::overlay_line(self, line, &avatar_of(&c.args));
            if sent_from_here(&c.platform, &c.text) {
                value["own"] = true.into();
            }
            value
        });
    }

    /// A message as an overlay gets it, without it being said anywhere.
    pub fn chat_as_shown(self: &Rc<Self>, chat: &Chat, avatar: &str) -> Value {
        crate::core::chat::overlay_line(self, &live_line(chat), avatar)
    }

    /// The newest `count` lines for an overlay that just opened: messages, events (`alerts`), or both.
    pub fn chat_recent(self: &Rc<Self>, count: usize, lines: bool, alerts: bool) -> Vec<Value> {
        let mut newest: Vec<Line> = self
            .st
            .borrow()
            .chat_log
            .lines
            .iter()
            .rev()
            .filter(|l| !l.note && !l.welcome && !l.local && if l.event.is_empty() { lines } else { alerts })
            .take(count.min(200))
            .cloned()
            .collect();
        newest.reverse();
        newest
            .iter()
            .map(|line| crate::core::chat::overlay_line(self, line, ""))
            .collect()
    }

    /// The lines of the last `ms` milliseconds, oldest first, with how old each is. For a floating chat that starts
    /// late or again, or shows something else now.
    pub fn chat_since(self: &Rc<Self>, ms: u64) -> Vec<(u64, Value)> {
        let now = crate::fmt::now_ms();
        let age = |line: &Line| now.saturating_sub(line.ts.max(0) as u64);
        let lines: Vec<Line> = {
            let state = self.st.borrow();
            let recent = state.chat_log.lines.iter().rev().take(200);
            recent
                .filter(|l| !l.note && !l.welcome && !l.local && !l.deleted && age(l) < ms)
                .cloned()
                .collect()
        };
        lines
            .iter()
            .rev()
            .map(|line| (age(line), crate::core::chat::overlay_line(self, line, "")))
            .collect()
    }

    /// The channels of a Shared Chat in the log, each once, with their platform.
    pub fn chat_sources(&self) -> Vec<(String, SourceChannel)> {
        let mut found: Vec<(String, SourceChannel)> = Vec::new();
        for line in &self.st.borrow().chat_log.lines {
            let Some(source) = line.source_channel.as_deref() else {
                continue;
            };
            if !found
                .iter()
                .any(|(platform, known)| *platform == line.platform && known.id == source.id)
            {
                found.push((line.platform.clone(), source.clone()));
            }
        }
        found
    }

    /// The `seq` of the newest line (0: none yet).
    pub fn chat_last_seq(&self) -> u64 {
        self.st.borrow().chat_log.seq
    }

    /// Re-resolve badge URLs on existing lines of `platform` (e.g. once Twitch Helix badge sets finish seeding).
    pub fn refresh_chat_badges(&self, platform: &str, mut resolve: impl FnMut(&str) -> Option<String>) {
        let mut changed = false;
        {
            let mut st = self.st.borrow_mut();
            for l in st
                .chat_log
                .lines
                .iter_mut()
                .filter(|l| l.platform == platform && !l.note && l.source_channel.is_none())
            {
                for badge in &mut l.badges {
                    if badge.url.is_empty() {
                        if let Some(url) = resolve(&badge.key) {
                            badge.url = url;
                            changed = true;
                        }
                    }
                }
            }
            if changed {
                st.chat_log.reset_gen += 1;
            }
        }
        if changed {
            crate::host::chat();
        }
    }

    /// Like `chat_sync`, for one chatter's messages (a user card's).
    pub fn chatter_sync(&self, platform: &str, user_id: &str, client_gen: u64, seq: u64) -> (u64, bool, Vec<Line>) {
        let st = self.st.borrow();
        let g = st.chat_log.reset_gen;
        let full = g != client_gen;
        let lines = st
            .chat_log
            .lines
            .iter()
            .filter(|l| (full || l.seq > seq) && l.platform == platform && l.user_id == user_id && !l.note)
            .cloned()
            .collect();
        (g, full, lines)
    }

    /// A badge's name as the user reads it ("1-Year Subscriber" where the platform says it).
    pub fn badge_label(&self, platform: &str, key: &str) -> String {
        match platform {
            "twitch" => crate::twitch::badge_title(key),
            "tiktok" => tiktok_badge(key),
            _ => None,
        }
        .unwrap_or_else(|| badge_name(key))
    }

    pub fn chatter(&self, platform: &str, user_id: &str) -> Option<Seen> {
        let i = index(platform)?;
        let st = self.st.borrow();
        st.chat_log.users[i].get(user_id).cloned()
    }

    /// What the platform says about a chatter (for the chat's user card): label and value. Twitch,
    /// Kick and YouTube are asked; TikTok tells only what its chat messages carry.
    pub async fn chatter_lookup(
        self: &Rc<Self>,
        platform: &str,
        user_id: &str,
        progress: &dyn Fn(&[Fact]),
    ) -> Vec<(String, String)> {
        let key = (platform.to_string(), user_id.to_string());
        if let Some((at, found)) = self.st.borrow().chat_log.cards.get(&key) {
            if at.elapsed() < CARD_FOR {
                return found.clone();
            }
        }
        // Whatever it got is shown, even if a service never answers.
        let out = RefCell::new(Vec::new());
        let done = tokio::time::timeout(ASK_FOR, self.chatter_ask(platform, user_id, &out, progress))
            .await
            .is_ok();
        let found = out.into_inner();
        if done && !found.is_empty() {
            let cards = &mut self.st.borrow_mut().chat_log.cards;
            if cards.len() >= 200 {
                cards.retain(|_, (at, _)| at.elapsed() < CARD_FOR);
                if cards.len() >= 200 {
                    if let Some(old) = cards.iter().min_by_key(|(_, (at, _))| *at).map(|(k, _)| k.clone()) {
                        cards.remove(&old);
                    }
                }
            }
            cards.insert(key, (std::time::Instant::now(), found.clone()));
        }
        found
    }

    /// What the platform said about a chatter lately, if it is kept (the card opens with it at once).
    pub fn chatter_cached(&self, platform: &str, user_id: &str) -> Option<Vec<(String, String)>> {
        let key = (platform.to_string(), user_id.to_string());
        let st = self.st.borrow();
        st.chat_log
            .cards
            .get(&key)
            .filter(|(at, _)| at.elapsed() < CARD_FOR)
            .map(|(_, found)| found.clone())
    }

    #[cfg(test)]
    pub(crate) fn chatter_cache_for_test(&self, platform: &str, user_id: &str, facts: Vec<(String, String)>) {
        self.st.borrow_mut().chat_log.cards.insert(
            (platform.to_string(), user_id.to_string()),
            (std::time::Instant::now(), facts),
        );
    }

    async fn chatter_ask(
        self: &Rc<Self>,
        platform: &str,
        user_id: &str,
        out: &RefCell<Vec<Fact>>,
        progress: &dyn Fn(&[Fact]),
    ) {
        let add = |k: &str, v: &Value| {
            let v = match v {
                Value::String(s) => s.clone(),
                Value::Null => return,
                v => v.to_string(),
            };
            // The first answer for a fact stands (kick.com's, then the API's).
            let mut out = out.borrow_mut();
            if !v.is_empty() && !out.iter().any(|f: &(String, String)| f.0 == k) {
                out.push((k.to_string(), v));
                progress(&out);
            }
        };
        match platform {
            "twitch" => {
                if let Some(u) = crate::twitch::public_profile(user_id).await {
                    add("Picture", &u["profileImageURL"]);
                    add("Banner", &u["bannerImageURL"]);
                    add("Account created", &u["createdAt"]);
                }
                let Some(tw) = self.twitch() else {
                    return;
                };
                let id = user_id;
                let get = |path: &'static str, q: Vec<(&'static str, String)>| {
                    let tw = tw.clone();
                    async move {
                        let q: Vec<(&str, &str)> = q.iter().map(|(k, v)| (*k, v.as_str())).collect();
                        tw.helix("GET", path, q, None, false, true)
                            .await
                            .map(|v| v["data"][0].clone())
                            .unwrap_or_default()
                    }
                };
                let me = || "{broadcaster_id}".to_string();
                let (u, f, s, c) = tokio::join!(
                    get("users", vec![("id", id.into())]),
                    get(
                        "channels/followers",
                        vec![("broadcaster_id", me()), ("user_id", id.into())]
                    ),
                    get("subscriptions", vec![("broadcaster_id", me()), ("user_id", id.into())]),
                    get("channels", vec![("broadcaster_id", id.into())]),
                );
                add("Picture", &u["profile_image_url"]);
                // Without a profile banner, the offline picture.
                add("Banner", &u["offline_image_url"]);
                add("Account created", &u["created_at"]);
                add("Type", &u["broadcaster_type"]);
                add("About", &u["description"]);
                let since = if f.is_object() {
                    f["followed_at"].clone()
                } else {
                    "not following".into()
                };
                add("Following since", &since);
                if s.is_object() {
                    let tier = s["tier"].as_str().unwrap_or("1000").trim_end_matches("000").to_string();
                    add("Subscribed", &format!("tier {tier}").into());
                    if s["is_gift"] == true {
                        add("Gifted by", &s["gifter_name"]);
                    }
                }
                add("Their last category", &c["game_name"]);
                add("Their stream title", &c["title"]);
            }
            "kick" => {
                // What kick.com's own chat shows when a name is clicked: no login needed.
                let channel = self.cfg.borrow().kick.channel.trim().to_lowercase();
                let name = {
                    let st = self.st.borrow();
                    st.chat_log
                        .lines
                        .iter()
                        .rev()
                        .find(|l| l.platform == "kick" && l.user_id == user_id)
                        .map(|l| kick_slug(&l.user))
                        .or_else(|| {
                            st.chat_log.users[index("kick")?]
                                .get(user_id)
                                .filter(|u| !u.name.is_empty())
                                .map(|u| kick_slug(&u.name))
                        })
                }
                .or_else(|| {
                    self.community_user("kick", user_id).and_then(|u| {
                        let n = u
                            .get("name")
                            .and_then(Value::as_str)
                            .filter(|s| !s.is_empty())
                            .or_else(|| u.get("display").and_then(Value::as_str).filter(|s| !s.is_empty()))?;
                        Some(kick_slug(n))
                    })
                });
                if let Some(name) = name.clone().filter(|n| !n.is_empty() && !channel.is_empty()) {
                    let url = format!(
                        "https://kick.com/api/v2/channels/{}/users/{}",
                        crate::commands::url_encode(&channel),
                        crate::commands::url_encode(&name)
                    );
                    let h = [("Accept".to_string(), "application/json".to_string())];
                    let card = crate::http::request("GET", &url, &h, b"")
                        .await
                        .ok()
                        .filter(|r| r.status == 200)
                        .and_then(|r| serde_json::from_slice::<Value>(&r.body).ok())
                        .unwrap_or_default();
                    add("Picture", &card["profile_pic"]);
                    add("Channel", &card["slug"]);
                    add("Account created", &card["created_at"]);
                    if card.is_object() {
                        let since = if card["following_since"].is_string() {
                            card["following_since"].clone()
                        } else {
                            "not following".into()
                        };
                        add("Following since", &since);
                    }
                    if let Some(m) = card["subscribed_for"].as_u64().filter(|m| *m > 0) {
                        add("Subscribed", &format!("{m} months").into());
                    }
                    if !card["banned"].is_null() && card.is_object() {
                        add("Banned", &"yes".into());
                    }
                }
                // Their own channel's page, which has the banner (the API only has it for the logged-in channel).
                if let Some(name) = name.filter(|n| !n.is_empty()) {
                    let url = format!(
                        "https://kick.com/api/v2/channels/{}",
                        crate::commands::url_encode(&name)
                    );
                    let h = [("Accept".to_string(), "application/json".to_string())];
                    let ch = crate::http::request("GET", &url, &h, b"")
                        .await
                        .ok()
                        .filter(|r| r.status == 200)
                        .and_then(|r| serde_json::from_slice::<Value>(&r.body).ok())
                        .unwrap_or_default();
                    add("Picture", &ch["user"]["profile_pic"]);
                    add("Banner", &ch["banner_image"]["url"]);
                    add("Banner", &ch["offline_banner_image"]["src"]);
                    add("About", &ch["user"]["bio"]);
                    if let Some(n) = ch["followers_count"].as_u64() {
                        add("Followers", &n.to_string().into());
                    }
                }
                let Some(k) = self.kick() else { return };
                let uid = crate::commands::url_encode(user_id);
                let (users, channels) = (
                    format!("/users?id={uid}"),
                    format!("/channels?broadcaster_user_id={uid}"),
                );
                let (u, c) = tokio::join!(k.api("GET", &users, None), k.api("GET", &channels, None));
                let (u, c) = (u.unwrap_or_default(), c.unwrap_or_default());
                add("Picture", &u["data"][0]["profile_picture"]);
                let c = &c["data"][0];
                add("Channel", &c["slug"]);
                add("Banner", &c["banner_picture"]);
                add("Their stream title", &c["stream_title"]);
                add("Their category", &c["category"]["name"]);
                if c["stream"]["is_live"] == true {
                    add("Live now", &c["stream"]["viewer_count"]);
                }
            }
            "youtube" => {
                // What youtube.com's channel card shows: no login, no quota.
                let (banner, picture) = crate::youtube::public_channel(user_id).await;
                add("Picture", &picture.into());
                add("Banner", &banner.into());
            }
            // TikTok chat messages carry a signed avatar URL; fall back to a public lookup when
            // missing (e.g. from Community or after restart) or when the signed URL expired off disk.
            "tiktok" => {
                let mut pic = self
                    .chatter(platform, user_id)
                    .and_then(|seen| seen.text("profilePictureUrl"))
                    .filter(|u| !u.is_empty());
                let now = crate::fmt::now_secs();
                let needs_refresh = match pic.as_deref() {
                    None => true,
                    Some(u) => {
                        crate::core::accounts::expiring_url(u, now) && crate::core::images::lookup_on_disk(u).is_none()
                    }
                };
                if needs_refresh {
                    let handle = {
                        let st = self.st.borrow();
                        st.chat_log.users[index("tiktok").unwrap()]
                            .get(user_id)
                            .and_then(|u| u.text("uniqueId"))
                            .filter(|s| !s.is_empty())
                            .or_else(|| {
                                st.chat_log
                                    .lines
                                    .iter()
                                    .rev()
                                    .find(|l| l.platform == "tiktok" && l.user_id == user_id)
                                    .and_then(|l| l.handle.as_deref().map(str::to_owned))
                            })
                    }
                    .or_else(|| {
                        self.community_user("tiktok", user_id)
                            .and_then(|u| u.get("name").and_then(Value::as_str).map(str::to_owned))
                            .filter(|s| !s.is_empty())
                    })
                    .or_else(|| {
                        (!user_id.is_empty() && !user_id.bytes().all(|b| b.is_ascii_digit()))
                            .then(|| user_id.to_owned())
                    });
                    if let Some(handle) = handle {
                        if let (Some(fresh), _) = crate::webcast::public_profile(&handle).await {
                            pic = Some(fresh);
                        }
                    }
                }
                if let Some(url) = pic {
                    add("Picture", &Value::String(url));
                }
            }
            _ => {}
        }
    }

    /// The people who chatted on `platform` this session (newest first): name and id.
    pub fn chatters(&self, platform: &str) -> Vec<(String, String)> {
        let st = self.st.borrow();
        let mut seen = Vec::new();
        let mut seen_ids = std::collections::HashSet::<&str>::new();
        for l in st
            .chat_log
            .lines
            .iter()
            .rev()
            .filter(|l| l.platform == platform && !l.note)
        {
            if seen_ids.insert(l.user_id.as_str()) {
                seen.push((l.handle.as_deref().unwrap_or(&l.user).to_string(), l.user_id.clone()));
            }
        }
        // When chat history is off (the default), lines are not retained, so read from session chatters.
        let mut recent: Vec<(u64, &str, &str)> = index(platform)
            .into_iter()
            .flat_map(|i| st.chat_log.users[i].iter())
            .filter(|(_, u)| !u.name.is_empty())
            .map(|(id, u)| (u.last, u.name.as_str(), id.as_str()))
            .collect();
        recent.sort_by_key(|a| std::cmp::Reverse(a.0));
        for (_, name, id) in recent {
            if seen_ids.insert(id) {
                seen.push((name.to_string(), id.to_string()));
            }
        }
        seen
    }

    /// Whether a platform is reading chat.
    pub fn chat_connected(&self, platform: &str) -> bool {
        if self.dev() {
            if let Some(i) = PLATFORMS.iter().position(|p| *p == platform) {
                if let Some(value) = self.st.borrow().chat_log.simulated_connections[i] {
                    return value;
                }
            }
        }
        match platform {
            "twitch" => self.twitch_connected(),
            "youtube" => self.youtube_connected(),
            "kick" => self.kick_connected(),
            "tiktok" => self.tiktok_connected(),
            _ => false,
        }
    }

    /// Whether a message to `platform` can be taken now. TikTok back in a moment counts: it waits for it.
    pub fn chat_writable(&self, platform: &str) -> bool {
        (self.chat_connected(platform) || (platform == "tiktok" && self.tiktok_recovering()))
            && can_send(&self.cfg.borrow(), platform)
    }

    /// Simulate a connection in dev mode; `None` restores the actual connection state.
    pub fn simulate_chat_connection(&self, platform: &str, connected: Option<bool>) {
        if self.dev() {
            if let Some(i) = PLATFORMS.iter().position(|p| *p == platform) {
                self.st.borrow_mut().chat_log.simulated_connections[i] = connected;
                crate::host::changed();
            }
        }
    }

    /// Send `text` to `platform`, or to every connected one ("all"), as the bot (falling back to the
    /// broadcaster) or the broadcaster. Failures show up in the chat log. Where it went.
    pub fn send_chat(self: &Rc<Self>, platform: &str, text: &str, bot: bool) -> Vec<&'static str> {
        let to: Vec<&'static str> = PLATFORMS
            .into_iter()
            .filter(|p| {
                if platform == "all" {
                    self.chat_writable(p)
                } else {
                    *p == platform
                }
            })
            .collect();
        self.send_chat_list(&to, text, bot, true, None)
    }

    /// Drops `platform`'s line `msg_id`, or all of `user_id`'s lines: deleted, banned or timed out.
    pub fn chat_remove(&self, platform: &str, msg_id: &str, user_id: &str) {
        if !msg_id.is_empty() || !user_id.is_empty() {
            self.remove_chat_lines(platform, msg_id, user_id, false);
        }
    }

    pub fn chat_clear(&self, platform: &str) {
        self.remove_chat_lines(platform, "", "", true);
    }

    fn remove_chat_lines(&self, platform: &str, msg_id: &str, user_id: &str, clear: bool) {
        self.unheard_chat(platform, msg_id, user_id, clear);
        self.emit(
            "Chat",
            "Removed",
            || serde_json::json!({"platform": platform, "msgId": msg_id, "userId": user_id}),
        );
        // Struck through (the words kept, to read on hover) where we moderate: our own channel, or
        // one we are a moderator in; elsewhere, like the platforms show it to viewers, the text goes.
        let own = self.own_channel(platform) || crate::roles::get(platform).0.moderates();
        let mut st = self.st.borrow_mut();
        let log = &mut st.chat_log;
        let before = log.pins.len();
        log.pins.retain(|pin| {
            pin.platform != platform
                || !(clear
                    || (!msg_id.is_empty() && pin.msg_id == msg_id)
                    || (!user_id.is_empty()
                        && log
                            .lines
                            .iter()
                            .any(|l| l.platform == platform && l.msg_id == pin.msg_id && l.user_id == user_id)))
        });
        let mut changed = before != log.pins.len();
        for l in log.lines.iter_mut().filter(|l| {
            l.platform == platform
                && !l.note
                && !l.deleted
                && (clear
                    || (!msg_id.is_empty()
                        && (l.msg_id == msg_id || l.source_channel.as_ref().is_some_and(|s| s.msg_id == msg_id)))
                    || (!user_id.is_empty() && l.user_id == user_id))
        }) {
            l.deleted = true;
            l.pinned = None;
            if !own {
                l.text = "message deleted".into();
                l.emotes.clear();
            }
            changed = true;
        }
        if changed {
            log.reset_gen += 1;
            drop(st);
            crate::host::chat();
        }
    }

    /// `msg_id` pinned from here for `secs` (none: until the stream ends); "" unpins. One pinned at a time.
    fn chat_pin(&self, platform: &str, msg_id: &str, secs: Option<u64>) {
        if msg_id.is_empty() {
            return self.chat_unpinned(platform, "");
        }
        let line = {
            let st = self.st.borrow();
            st.chat_log
                .lines
                .iter()
                .find(|l| l.platform == platform && l.msg_id == msg_id)
                .map(|l| (l.user.clone(), l.text.clone()))
                .unwrap_or_default()
        };
        self.chat_pinned(Pin {
            platform: platform.into(),
            msg_id: msg_id.into(),
            user: line.0,
            text: line.1,
            by: String::new(),
            until: secs.map(|s| now_ms().saturating_add(s.saturating_mul(1000))),
        });
    }

    /// A message got pinned in `pin.platform`'s chat (here or anywhere): it replaces the one there.
    pub fn chat_pinned(&self, pin: Pin) {
        if self.memory_saver {
            return;
        }
        let mut st = self.st.borrow_mut();
        let until = pin.until.unwrap_or(u64::MAX);
        for l in st.chat_log.lines.iter_mut().filter(|l| l.platform == pin.platform) {
            l.pinned = (l.msg_id == pin.msg_id).then_some(until);
        }
        let pins = &mut st.chat_log.pins;
        if pins.contains(&pin) {
            return;
        }
        pins.retain(|p| p.platform != pin.platform);
        pins.push(pin);
        st.chat_log.reset_gen += 1;
        drop(st);
        crate::host::chat();
    }

    /// `platform`'s pin was taken down (`msg_id`: only if it's that one; "" any).
    pub fn chat_unpinned(&self, platform: &str, msg_id: &str) {
        let mut st = self.st.borrow_mut();
        let before = st.chat_log.pins.len();
        st.chat_log
            .pins
            .retain(|p| p.platform != platform || !(msg_id.is_empty() || p.msg_id == msg_id));
        if st.chat_log.pins.len() == before {
            return;
        }
        for l in st.chat_log.lines.iter_mut().filter(|l| l.platform == platform) {
            l.pinned = None;
        }
        st.chat_log.reset_gen += 1;
        drop(st);
        crate::host::chat();
    }

    /// The messages pinned now, one per platform at most.
    /// A poll or prediction started, moved or ended (one per platform and id).
    pub fn chat_poll(&self, p: Poll) {
        if self.memory_saver {
            return;
        }
        {
            let mut st = self.st.borrow_mut();
            let polls = &mut st.chat_log.polls;
            let now = now_ms();
            polls.retain(|x| x.live(now));
            match polls.iter_mut().find(|x| x.platform == p.platform && x.id == p.id) {
                Some(x) if *x == p => return,
                Some(x) => *x = p,
                None => polls.push(p),
            }
        }
        crate::host::chat();
    }

    /// The latest live viewer count, or none when it is unavailable.
    pub fn chat_viewers(&self) -> [Option<u64>; 4] {
        let mut counts = self.st.borrow().chat_log.viewers;
        for (i, platform) in PLATFORMS.iter().enumerate() {
            if !self.chat_connected(platform) {
                counts[i] = None;
            }
        }
        counts
    }

    pub fn set_chat_viewers(&self, platform: &str, count: Option<u64>) {
        if let Some(i) = PLATFORMS.iter().position(|p| *p == platform) {
            let changed = {
                let mut st = self.st.borrow_mut();
                let slot = &mut st.chat_log.viewers[i];
                if *slot == count {
                    false
                } else {
                    *slot = count;
                    true
                }
            };
            if changed {
                crate::host::chat();
                self.emit("Overlay", "viewers", || self.viewers_value());
            }
        }
    }

    /// Track a stream starting or ending and clear its old pins and polls.
    pub fn chat_stream(&self, platform: &str, live: bool) {
        if !live {
            self.set_chat_viewers(platform, None);
        }
        crate::core::stream::live_changed(platform, live);
        let changed = {
            let mut st = self.st.borrow_mut();
            let ended = &mut st.chat_log.ended;
            let has = ended.iter().any(|p| p == platform);
            match (live, has) {
                (true, true) => {
                    ended.retain(|p| p != platform);
                    true
                }
                (false, false) => {
                    ended.push(platform.to_string());
                    true
                }
                _ => false,
            }
        };
        // A stream ended or a new one started: drop previous stream polls and pins.
        self.chat_polls_clear(platform);
        self.chat_unpinned(platform, "");
        if changed {
            crate::host::changed();
        }
    }

    /// Whether the platform has reported that its stream ended.
    pub fn chat_stream_ended(&self, platform: &str) -> bool {
        self.st.borrow().chat_log.ended.iter().any(|p| p == platform)
    }

    /// The polls and predictions to show now.
    pub fn chat_polls(&self) -> Vec<Poll> {
        let now = now_ms();
        self.st
            .borrow()
            .chat_log
            .polls
            .iter()
            .filter(|p| p.live(now))
            .cloned()
            .collect()
    }

    /// A platform's chat ended or left (a stream over): its polls go with it.
    pub fn chat_polls_clear(&self, platform: &str) {
        if platform == "youtube" {
            crate::youtube::clear_poll();
        }
        let before = {
            let mut st = self.st.borrow_mut();
            let n = st.chat_log.polls.len();
            st.chat_log.polls.retain(|p| p.platform != platform);
            if n != st.chat_log.polls.len() {
                st.chat_log.reset_gen += 1;
                true
            } else {
                false
            }
        };
        if before || platform == "youtube" {
            crate::host::polls_changed();
            crate::host::chat();
        }
    }

    pub fn chat_pins(&self) -> Vec<Pin> {
        let now = now_ms();
        self.st
            .borrow()
            .chat_log
            .pins
            .iter()
            .filter(|p| p.live(now))
            .cloned()
            .collect()
    }

    /// Asks Twitch what's pinned (it has no event for pins made on its site): on connecting, when the
    /// chat is opened, and every 5s while a pin is active and the chat is on screen, so unpinning shows
    /// promptly (pins show only in the window: hidden, nothing is asked).
    pub fn twitch_check_pin(self: &Rc<Self>) {
        if !self.twitch_connected() {
            return;
        }
        {
            let mut st = self.st.borrow_mut();
            let has_pin = st.chat_log.pins.iter().any(|p| p.platform == "twitch");
            let throttle = if has_pin {
                std::time::Duration::from_secs(5)
            } else {
                std::time::Duration::from_secs(30)
            };
            let asked = &mut st.chat_log.twitch_pin_asked;
            if asked.is_some_and(|t| t.elapsed() < throttle) {
                return;
            }
            *asked = Some(std::time::Instant::now());
        }
        let Some(tw) = self.twitch() else { return };
        let e = self.clone();
        tokio::task::spawn_local(async move {
            let who = vec![
                ("broadcaster_id", "{broadcaster_id}"),
                ("moderator_id", "{moderator_id}"),
            ];
            let Ok(v) = tw.helix("GET", "chat/pins", who, None, false, false).await else {
                return;
            };
            let had_pin = e.chat_pins().iter().any(|p| p.platform == "twitch");
            match twitch_pin(&v["data"][0]) {
                Some(p) => {
                    e.chat_pinned(p);
                    let schedule = {
                        let mut st = e.st.borrow_mut();
                        if st.chat_log.twitch_pin_polling {
                            false
                        } else {
                            st.chat_log.twitch_pin_polling = true;
                            true
                        }
                    };
                    if schedule {
                        let e2 = e.clone();
                        tokio::task::spawn_local(async move {
                            tokio::time::sleep(std::time::Duration::from_secs(5)).await;
                            e2.st.borrow_mut().chat_log.twitch_pin_polling = false;
                            if pin_poll_due(e2.twitch_connected(), crate::host::chat_visible()) {
                                e2.twitch_check_pin();
                            }
                        });
                    }
                }
                None => {
                    if had_pin {
                        e.chat_unpinned("twitch", "");
                    }
                }
            }
        });
    }

    /// Our role when `platform`'s chat connects (Twitch asks instead, twitch.rs): not logged in, the owner on
    /// our own channel, else a viewer until the badges on our messages say more (Kick and YouTube have no
    /// call that tells).
    pub fn settle_role(self: &Rc<Self>, platform: &str) {
        use crate::roles::Role;
        let me = self.my_id(platform);
        let role = if me.is_empty() {
            Role::Anonymous
        } else if self.own_channel(platform) {
            Role::Broadcaster
        } else {
            Role::Viewer
        };
        let (known, id) = crate::roles::get(platform);
        if role == Role::Viewer && id == me && known > Role::Viewer {
            return;
        }
        if crate::roles::set(platform, role, &me) {
            crate::host::changed();
        }
        // Not the owner: Kick says what we are in a channel; elsewhere our earlier messages in the history
        // do (see `chat_welcome`), and our next message.
        if role == Role::Viewer && platform == "kick" {
            let e = self.clone();
            tokio::task::spawn_local(async move { e.kick_role().await });
        }
        // TikTok says on a person's card in the live whether we moderate it, and what we may do.
        if role == Role::Viewer && platform == "tiktok" {
            let e = self.clone();
            tokio::task::spawn_local(async move { crate::core::moderation_tiktok::settle(&e).await });
        }
    }

    /// Our user id on `platform` ("" when not logged in as the broadcaster there).
    fn my_id(&self, platform: &str) -> String {
        let c = self.cfg.borrow();
        match platform {
            "kick" => c.kick.broadcaster.as_ref().map(|b| b.user_id.to_string()),
            "youtube" => c.youtube.broadcaster.as_ref().map(|b| b.channel_id.clone()),
            "tiktok" => Some(self.tiktok_bridge.uid()),
            _ => None,
        }
        .unwrap_or_default()
    }

    /// Kick's own answer to "what is this account in this channel" (what kick.com's chat uses; no login).
    async fn kick_role(self: &Rc<Self>) {
        use crate::roles::Role;
        let (channel, name, me) = {
            let c = self.cfg.borrow();
            (
                c.kick.channel.trim().to_lowercase(),
                c.kick
                    .broadcaster
                    .as_ref()
                    .map(|b| kick_slug(&b.username))
                    .unwrap_or_default(),
                self.my_id("kick"),
            )
        };
        if channel.is_empty() || name.is_empty() {
            return;
        }
        let url = format!(
            "https://kick.com/api/v2/channels/{}/users/{}",
            crate::commands::url_encode(&channel),
            crate::commands::url_encode(&name)
        );
        let h = [("Accept".to_string(), "application/json".to_string())];
        let Some(card) = crate::http::request("GET", &url, &h, b"")
            .await
            .ok()
            .filter(|r| r.status == 200)
            .and_then(|r| serde_json::from_slice::<Value>(&r.body).ok())
        else {
            return;
        };
        let role = if card["is_channel_owner"].as_bool() == Some(true) {
            Role::Broadcaster
        } else if card["is_moderator"].as_bool() == Some(true) {
            Role::Moderator
        } else {
            Role::Viewer
        };
        if crate::roles::get("kick").1 == me && crate::roles::set("kick", role, &me) {
            if role.moderates() {
                crate::say(format!("Kick: this account is a {} here", role.name()));
            }
            crate::host::changed();
        }
    }

    /// Our own earlier messages in a chat's history say what we are there: a moderator's badge on one
    /// is known now, not at our next message.
    fn role_from_history(&self, platform: &str, lines: &[Line]) {
        let me = self.my_id(platform);
        if me.is_empty() {
            return;
        }
        // The newest of ours.
        let Some(l) = lines.iter().rev().find(|l| l.user_id == me && !l.note) else {
            return;
        };
        let lead = l.badges.iter().any(|b| b.key.contains("lead_moderator"));
        let role = crate::roles::Role::from_flags(l.broadcaster, lead, l.moderator, l.vip);
        if crate::roles::seen_self(platform, &me, role) {
            crate::say(format!("{platform}: this account is a {} here", role.name()));
            crate::host::changed();
        }
    }

    /// A line for what we are sending, shown at once (before the platform has taken it, and its own copy
    /// has come back); `chat_unlocal` takes it away if the send fails. The sequence number to ask that with.
    fn chat_local(&self, platform: &str, text: &str, bot: bool, reply: Option<&Line>) -> Option<u64> {
        // TikTok sends as the browser's account.
        let browser = Some(self.tiktok_bridge.user())
            .filter(|u| platform == "tiktok" && !u.is_empty())
            .map(|u| (u, self.tiktok_bridge.uid()));
        let (name, id) = if let Some(b) = browser {
            b
        } else {
            let c = self.cfg.borrow();
            let acct = |b: bool| -> Option<(String, String)> {
                match platform {
                    "twitch" => (if b { &c.twitch.bot } else { &c.twitch.broadcaster })
                        .as_ref()
                        .map(|a| {
                            let n = if !a.display_name.is_empty() {
                                a.display_name.clone()
                            } else {
                                a.login.clone()
                            };
                            (n, a.user_id.clone())
                        }),
                    "kick" => (if b { &c.kick.bot } else { &c.kick.broadcaster })
                        .as_ref()
                        .map(|a| (a.username.clone(), a.user_id.to_string())),
                    "youtube" => (if b { &c.youtube.bot } else { &c.youtube.broadcaster })
                        .as_ref()
                        .map(|a| {
                            let name = if c.window.chat_youtube_tag && !a.handle.is_empty() {
                                a.handle.clone()
                            } else {
                                a.name.clone()
                            };
                            (name, a.channel_id.clone())
                        }),
                    "tiktok" => None,
                    _ => None,
                }
            };
            acct(bot).or_else(|| acct(!bot))?
        };
        let (role, mine) = crate::roles::get(platform);
        let own = mine == id;
        let (action, plain) = match action_of(text) {
            Some(a) => (true, a.to_string()),
            None => (false, text.to_string()),
        };
        let reply_info = reply.filter(|_| matches!(platform, "twitch" | "kick")).map(|r| Reply {
            user: r.user.clone(),
            text: r.text.clone(),
        });
        let kick_raw_emotes = if platform == "kick" {
            crate::kick::kick_emotes(&plain)
        } else {
            Vec::new()
        };
        let (plain, emotes) = normalize_line_emotes(platform, plain, &kick_raw_emotes);
        let mut guard = self.chat_log_mut();
        let log = &mut *guard;
        if !log.limits.save_history {
            return None;
        }
        // Our name's colour and badges as the chat showed them last, until the platform's own copy says.
        let previous = log
            .lines
            .iter()
            .rev()
            .find(|l| l.platform == platform && l.user_id == id && !l.note && !l.local);
        let name = if platform == "youtube" && self.cfg.borrow().window.chat_youtube_tag && !name.starts_with('@') {
            // No stored handle: the name chat showed us with, else the display name without its spaces
            // (a handle never has any), so the wait doesn't show a name the chat won't.
            previous.map_or_else(|| name.split_whitespace().collect::<String>(), |l| l.user.clone())
        } else {
            name
        };
        let (color, badges) = previous
            .map(|l| (l.color.clone(), l.badges.clone()))
            .unwrap_or_default();
        log.push(Line {
            platform: platform.into(),
            time: crate::fmt::shown_time(&crate::fmt::now()),
            ts: crate::fmt::now_ms() as i64,
            user: name,
            user_id: id,
            reply: reply_info,
            text: plain,
            emotes,
            action,
            color,
            badges,
            local: true,
            broadcaster: own && role == crate::roles::Role::Broadcaster,
            moderator: own && role.moderates(),
            ..Default::default()
        });
        let seq = log.seq;
        drop(guard);
        crate::host::chat();
        Some(seq)
    }

    /// Takes away the line `chat_local` showed, if it is still waiting for the platform's copy.
    pub(super) fn chat_unlocal(&self, seq: u64) {
        let mut st = self.st.borrow_mut();
        let log = &mut st.chat_log;
        let before = log.lines.len();
        log.lines.retain(|l| !(l.seq == seq && l.local));
        if log.lines.len() != before {
            log.reset_gen += 1;
            drop(st);
            crate::host::chat();
        }
    }

    /// Confirms a line `chat_local` showed once the send succeeded, if the platform's echo hasn't
    /// arrived yet (e.g. high-velocity chat where the platform drops or delays the socket echo).
    fn chat_confirm_local(&self, seq: u64) {
        let mut st = self.st.borrow_mut();
        let log = &mut st.chat_log;
        if let Some(mine) = log.lines.iter_mut().find(|l| l.seq == seq && l.local) {
            mine.local = false;
            log.reset_gen += 1;
            drop(st);
            crate::host::chat();
        }
    }

    /// Whether a local line is still unconfirmed by the platform's incoming message stream.
    /// The message behind line `seq` goes now: only a copy that comes after this is its own.
    pub(super) fn chat_expect_echo(&self, seq: u64) {
        self.st.borrow_mut().chat_log.echoed.retain(|echoed| *echoed != seq);
    }

    /// Whether the platform's copy of line `seq` came.
    pub(super) fn chat_echoed(&self, seq: u64) -> bool {
        self.st.borrow().chat_log.echoed.contains(&seq)
    }

    pub(super) fn is_chat_local(&self, seq: u64) -> bool {
        self.st.borrow().chat_log.lines.iter().any(|l| l.seq == seq && l.local)
    }

    /// Whether `platform`'s chat is the broadcaster's own channel (not another one set in Advanced).
    fn own_channel(&self, platform: &str) -> bool {
        let c = self.cfg.borrow();
        match platform {
            "kick" => {
                let ch = c.kick.channel.trim();
                ch.is_empty()
                    || c.kick
                        .broadcaster
                        .as_ref()
                        .is_none_or(|b| b.username.eq_ignore_ascii_case(ch))
            }
            "youtube" => {
                let ch = c.youtube.channel_id.trim();
                ch.is_empty() || c.youtube.broadcaster.as_ref().is_none_or(|b| b.channel_id == ch)
            }
            "tiktok" => {
                let ch = c.tiktok.channel.trim().trim_start_matches('@');
                ch.is_empty()
                    || self
                        .tiktok_bridge
                        .user()
                        .trim()
                        .trim_start_matches('@')
                        .eq_ignore_ascii_case(ch)
            }
            "twitch" => !crate::twitch::other_channel(&c),
            _ => true,
        }
    }

    /// Deletes `l`, or times out or bans its sender, as the broadcaster; what failed goes in the chat.
    pub fn moderate(self: &Rc<Self>, l: &Line, act: Moderate) {
        self.moderate_with(l, act, |_| {});
    }

    /// The result distinguishes a platform response from a local development simulation.
    pub fn moderate_with(self: &Rc<Self>, l: &Line, act: Moderate, done: impl FnOnce(Result<bool, String>) + 'static) {
        let what = match act {
            Moderate::Delete => format!("/delete {}", l.msg_id),
            // TikTok's words: a timeout is a mute (0 until the live ends), a ban blocks from the live.
            Moderate::Timeout(s) if l.platform == "tiktok" => format!("/mute {} {s}", l.user),
            Moderate::Ban if l.platform == "tiktok" => format!("/block {}", l.user),
            Moderate::Timeout(s) => format!("/timeout {} {s}", l.user),
            Moderate::Ban => format!("/ban {}", l.user),
            Moderate::Pin(_) => format!("/pin {}", l.msg_id),
            Moderate::Unpin => format!("/unpin {}", l.msg_id),
        };
        if self.dev_out(&l.platform, &what, false) {
            self.chat_note(&l.platform, format!("(dev, not sent) {what}"));
            match act {
                Moderate::Delete => self.chat_remove(&l.platform, &l.msg_id, ""),
                Moderate::Pin(s) => self.chat_pin(&l.platform, &l.msg_id, s),
                Moderate::Unpin => self.chat_pin(&l.platform, "", None),
                _ => {}
            }
            done(Ok(false));
            return;
        }
        let (e, l) = (self.clone(), l.clone());
        tokio::task::spawn_local(async move {
            let ban = |secs: Option<u64>| {
                let mut b = serde_json::json!({"user_id": l.user_id});
                if let Some(s) = secs {
                    b["duration"] = s.into();
                }
                serde_json::json!({ "data": b })
            };
            let twitch = |method, path, q: Vec<(&'static str, String)>, body| {
                let t = e.twitch();
                async move {
                    let Some(t) = t else {
                        return Err("Twitch isn't connected".to_string());
                    };
                    let mut query = vec![
                        ("broadcaster_id", "{broadcaster_id}"),
                        ("moderator_id", "{moderator_id}"),
                    ];
                    query.extend(q.iter().map(|(k, v)| (*k, v.as_str())));
                    t.helix(method, path, query, body, false, true).await.map(drop)
                }
            };
            let id = || vec![("message_id", l.msg_id.clone())];
            let pin = |secs: Option<u64>| {
                let mut q = id();
                q.extend(secs.map(|s| ("duration_seconds", s.to_string())));
                q
            };
            let r = match (l.platform.as_str(), act) {
                ("twitch", Moderate::Delete) => twitch("DELETE", "moderation/chat", id(), None).await,
                ("twitch", Moderate::Timeout(s)) => twitch("POST", "moderation/bans", vec![], Some(ban(Some(s)))).await,
                ("twitch", Moderate::Ban) => twitch("POST", "moderation/bans", vec![], Some(ban(None))).await,
                ("twitch", Moderate::Pin(secs)) => match twitch("PUT", "chat/pins", pin(secs), None).await {
                    // Already pinned: its time changes instead.
                    Err(err) if err.contains("409") => twitch("PATCH", "chat/pins", pin(secs), None).await,
                    r => r,
                },
                ("twitch", Moderate::Unpin) => twitch("DELETE", "chat/pins", id(), None).await,
                ("kick", Moderate::Delete) => crate::kick::delete_message(&e, &e.cfg, &l.msg_id).await,
                ("kick", Moderate::Timeout(_) | Moderate::Ban) => {
                    let duration = match act {
                        Moderate::Timeout(seconds) => Some(seconds),
                        _ => None,
                    };
                    // By ID: the name may have changed since the line was sent.
                    match (l.user_id.parse::<u64>().ok().filter(|id| *id != 0), duration) {
                        (Some(id), _) => e.kick_start().ban_user_id(id, duration, "").await,
                        (None, Some(seconds)) => e.kick_start().timeout_user(&l.user, seconds, "").await,
                        (None, None) => e.kick_start().ban_user(&l.user, "").await,
                    }
                }
                ("youtube", Moderate::Delete) => e
                    .youtube_start()
                    .data(
                        "DELETE",
                        "",
                        &format!("liveChat/messages?id={}", crate::commands::url_encode(&l.msg_id)),
                        None,
                    )
                    .await
                    .map(drop),
                ("youtube", Moderate::Timeout(s)) => e.youtube_start().timeout_user("", &l.user_id, s).await,
                ("youtube", Moderate::Ban) => e.youtube_start().ban_user("", &l.user_id).await,
                // TikTok: a timeout is one of its mutes, a ban blocks them from the live.
                ("tiktok", Moderate::Timeout(s)) => {
                    use crate::core::moderation_tiktok::{chat_act, ChatAct};
                    chat_act(&e, &l.user_id, &l.user, ChatAct::Mute(s)).await
                }
                ("tiktok", Moderate::Ban) => {
                    use crate::core::moderation_tiktok::{chat_act, ChatAct};
                    chat_act(&e, &l.user_id, &l.user, ChatAct::Block).await
                }
                _ => Err("not possible on this platform".into()),
            };
            match &r {
                Ok(()) => match act {
                    Moderate::Delete => e.chat_remove(&l.platform, &l.msg_id, ""),
                    Moderate::Pin(s) => e.chat_pin(&l.platform, &l.msg_id, s),
                    Moderate::Unpin => e.chat_pin(&l.platform, "", None),
                    // A TikTok mute keeps what they said; they only can't say more for a while.
                    Moderate::Timeout(_) if l.platform == "tiktok" => {}
                    _ => e.chat_remove(&l.platform, "", &l.user_id),
                },
                Err(err) => e.chat_failed(&l.platform, &what, &plain_error(err)),
            }
            done(r.map(|_| true));
        });
    }

    /// Whether the chat sends on `platform` as the broadcaster (else as the bot), as picked in the chat.
    pub fn sends_as_broadcaster(&self, platform: &str) -> bool {
        if platform == "tiktok" {
            return true;
        }
        self.cfg
            .borrow()
            .window
            .chat_as_broadcaster
            .iter()
            .any(|p| p == platform)
    }

    /// The outgoing mention, using TikTok's handle even when the display name differs.
    pub(crate) fn chat_reply_text(&self, platform: &str, text: String, reply: Option<&Line>) -> String {
        let Some(line) =
            reply.filter(|l| l.platform == platform && (l.msg_id.is_empty() || !matches!(platform, "twitch" | "kick")))
        else {
            return text;
        };
        let remembered = (platform == "tiktok" && line.handle.is_none())
            .then(|| self.chatter(platform, &line.user_id))
            .flatten()
            .and_then(|s| s.text("uniqueId"));
        format!(
            "@{} {text}",
            line.handle
                .as_deref()
                .or(remembered.as_deref())
                .unwrap_or(&line.user)
                .trim_start_matches('@')
        )
    }

    /// Send `text` to an explicit list of platforms with configurable account fallback.
    pub fn send_chat_list(
        self: &Rc<Self>,
        to: &[&'static str],
        text: &str,
        bot: bool,
        fallback: bool,
        reply: Option<&Line>,
    ) -> Vec<&'static str> {
        if to.is_empty() {
            self.chat_note("twitch", "nothing connected to send to".into());
            return Vec::new();
        }
        let mut queued = Vec::with_capacity(to.len());
        for &p in to {
            let bot = bot && p != "tiktok";
            let text = for_platform(text, p, &self.st.borrow().chat_log.kick_emotes);
            // A reply where the platform has them; a mention elsewhere.
            let reply_target = reply.filter(|l| l.platform == p);
            let reply_id = reply_target.filter(|l| !l.msg_id.is_empty() && matches!(p, "twitch" | "kick"));
            let text = self.chat_reply_text(p, text, reply_target);
            if p == "tiktok" {
                if let Err(error) = crate::tiktok_bridge::validate_message(&text) {
                    self.chat_note(p, error);
                    continue;
                }
            }
            if p == "twitch" && !crate::slash::is_command(&text) {
                if let Err(error) = crate::twitch::validate_chat_message(&text) {
                    self.chat_note(p, error);
                    continue;
                }
            }
            let to = reply_id.map(|l| format!(", reply to @{}", l.user)).unwrap_or_default();
            let reply_id = reply_id.map(|l| l.msg_id.clone());
            queued.push(p);
            if self.dev_reply(p, &text, bot, reply_id.as_deref()) {
                self.chat_note(p, format!("(dev, not sent{to}) {text}"));
                continue;
            }
            let e = self.clone();
            // Elsewhere than Twitch (whose copy comes back at once) the line shows as it is sent.
            let command = crate::slash::is_command(&text);
            let local = (!command)
                .then(|| self.chat_local(p, &text, bot, reply_target))
                .flatten();
            let started = std::time::Instant::now();
            let about = {
                let reply = match reply_target.filter(|_| reply_id.is_some()) {
                    Some(l) if l.ts > 0 => {
                        let ago = (crate::fmt::now_ms() as i64 - l.ts).max(0) as u64 / 1000;
                        format!(", a reply to a message from {} before", span(ago))
                    }
                    Some(_) => ", a reply".into(),
                    None => String::new(),
                };
                let who = if bot { "bot" } else { "broadcaster" };
                format!("{} characters as the {who}{reply}", text.chars().count())
            };
            // Twitch's chat commands (/commercial, /timeout...) are calls, not text.
            if p == "twitch" && crate::slash::is_command(&text) {
                tokio::task::spawn_local(async move {
                    match crate::slash::run(&e, &text, bot, fallback).await {
                        Ok(done) if !done.is_empty() => e.chat_note(p, done),
                        Ok(_) => {}
                        Err(err) => e.chat_failed(p, &text, &plain_error(&err)),
                    }
                });
                continue;
            }
            if p == "kick" && crate::slash::is_command(&text) {
                tokio::task::spawn_local(async move {
                    match crate::slash::run_kick(&e, &text).await {
                        Ok(done) => e.chat_note(p, done),
                        Err(err) => e.chat_failed(p, &text, &plain_error(&err)),
                    }
                });
                continue;
            }
            // TikTok's are sent one at a time, with the wait set in Accounts between them.
            if p == "tiktok" {
                self.tiktok_queue(text, local);
                continue;
            }
            tokio::task::spawn_local(async move {
                let r = match p {
                    "twitch" => match e.twitch() {
                        Some(t) => t.send_message(text, reply_id.clone(), bot, fallback).await,
                        None => Err("Twitch isn't connected".into()),
                    },
                    "youtube" => e.youtube_start().send_message("", &text, bot, fallback).await,
                    "kick" => match &reply_id {
                        Some(r) => e.kick_start().reply_message(&text, r, bot, fallback).await,
                        None => e.kick_start().send_message(&text, bot, fallback).await,
                    },
                    _ => Err(format!("{p}: can't send there")),
                };
                e.chat_sent(p, local, started, r, about);
            });
        }
        queued
    }

    /// A message nobody can say was sent or not: its line goes, and the person is told to look.
    pub(super) fn chat_unsure(&self, p: &'static str, local: Option<u64>, about: &str) {
        if let Some(seq) = local {
            self.chat_unlocal(seq);
        }
        let before = self.note_send(p, false);
        crate::error(format!(
            "{}: a message was not confirmed ({about}; {before})",
            platform_name(p)
        ));
        self.chat_note(p, tr("chat.tiktok_unsure").to_string());
    }

    /// Counts a message that went or failed. What to add to the log about the ones before a failed one.
    fn note_send(&self, p: &'static str, went: bool) -> String {
        let mut log = self.chat_log_mut();
        let sends = log.sends.entry(p).or_default();
        let now = std::time::Instant::now();
        let ago = |at: std::time::Instant| span(at.elapsed().as_secs());
        if went {
            let (failed, since) = (std::mem::take(&mut sends.failed), sends.since.take());
            sends.sent = sends.sent.saturating_add(1);
            sends.last = Some(now);
            drop(log);
            if let Some(since) = since {
                crate::say(format!(
                    "{}: messages go through again, {failed} failed in {}",
                    platform_name(p),
                    ago(since)
                ));
            }
            return String::new();
        }
        sends.failed = sends.failed.saturating_add(1);
        sends.since.get_or_insert(now);
        let last = sends.last.map(|at| format!(", the last one {} ago", ago(at)));
        format!(
            "{} in a row, {} went before{}",
            sends.failed,
            sends.sent,
            last.unwrap_or_default()
        )
    }

    /// What became of a message sent from here: the line shown for it waits for the platform's copy
    /// (gone after 8 s: the platform dropped it), or goes with a note saying why it wasn't sent.
    pub(super) fn chat_sent(
        self: &Rc<Self>,
        p: &'static str,
        local: Option<u64>,
        started: std::time::Instant,
        r: Result<(), String>,
        about: String,
    ) {
        match r {
            Ok(()) => {
                self.note_send(p, true);
                crate::debug(format!(
                    "{}: message sent in {} ms",
                    platform_name(p),
                    started.elapsed().as_millis()
                ));
                if let Some(seq) = local {
                    let e = self.clone();
                    tokio::task::spawn_local(async move {
                        tokio::time::sleep(std::time::Duration::from_secs(8)).await;
                        // The chat went away meanwhile: its copy may just not have been seen.
                        if p == "tiktok" && !e.tiktok_connected() {
                            let since = std::time::Instant::now();
                            while !e.tiktok_connected() && since.elapsed() < super::outbox::KEEP {
                                tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                            }
                            // TikTok took it. A live that is back shows its last comments first.
                            tokio::time::sleep(std::time::Duration::from_secs(8)).await;
                            e.chat_confirm_local(seq);
                            return;
                        }
                        if e.is_chat_local(seq) {
                            e.chat_unlocal(seq);
                            let note = if p == "tiktok" {
                                tr("chat.tiktok_hidden").to_string()
                            } else {
                                format!("not sent: {p} dropped this comment (filtered by spam defense)")
                            };
                            crate::warn(format!(
                                "{}: took a message but never showed it in the chat",
                                platform_name(p)
                            ));
                            e.chat_note(p, note);
                        }
                    });
                }
            }
            Err(err) => {
                if let Some(seq) = local {
                    self.chat_unlocal(seq);
                }
                let before = self.note_send(p, false);
                crate::error(format!(
                    "{}: a message was not sent: {err} ({about}; {before})",
                    platform_name(p)
                ));
                self.chat_note(p, format!("not sent: {err}"));
            }
        }
    }
}

/// Whether `platform` has an account logged in to send with (a chat read without one is read only).
pub fn can_send(c: &crate::Config, platform: &str) -> bool {
    match platform {
        "twitch" => c.twitch.broadcaster.is_some() || c.twitch.bot.is_some(),
        "youtube" => c.youtube.broadcaster.is_some() || c.youtube.bot.is_some(),
        "kick" => c.kick.broadcaster.is_some() || c.kick.bot.is_some(),
        "tiktok" => crate::tiktok_bridge::set_up(c),
        _ => false,
    }
}

/// Alert-only donation and shop events. Keep purchase and pledge activity separate from tips.
struct Support {
    platform: &'static str,
    kind: &'static str,
    user: &'static str,
    message: &'static str,
}

fn support_event(code: u32) -> Option<Support> {
    use crate::donations::*;
    let (platform, kind, user, message) = match code {
        crate::twitch::T_CHARITY_DONATION => ("twitch", "donation", "user", ""),
        T_SL_DONATION => ("streamlabs", "donation", "donationFrom", "donationMessage"),
        T_SL_CHARITY_DONATION => (
            "streamlabs",
            "donation",
            "charityDonationFrom",
            "charityDonationMessage",
        ),
        T_SL_MERCHANDISE => ("streamlabs", "purchase", "merchandiseFrom", "merchandiseMessage"),
        T_SE_TIP => ("streamelements", "donation", "tipUsername", "tipMessage"),
        T_SE_MERCH => ("streamelements", "purchase", "merchUsername", "merchMessage"),
        T_KOFI_DONATION => ("kofi", "donation", "user", "message"),
        T_KOFI_SUBSCRIPTION => ("kofi", "sub", "user", "message"),
        T_KOFI_RESUBSCRIPTION => ("kofi", "resub", "user", "message"),
        T_KOFI_SHOP_ORDER | T_KOFI_COMMISSION => ("kofi", "purchase", "user", "message"),
        T_PATREON_PLEDGE_CREATED | T_PATREON_PLEDGE_UPDATED => ("patreon", "pledge", "user", ""),
        T_PATREON_PLEDGE_DELETED => ("patreon", "pledge_ended", "user", ""),
        T_DONORDRIVE_DONATION => ("donordrive", "donation", "donorName", "donorMessage"),
        T_TIPEEESTREAM_DONATION => ("tipeeestream", "donation", "user", "message"),
        T_TREATSTREAM_TREAT => ("treatstream", "gift", "user", "message"),
        T_SHOPIFY_ORDER_CREATED | T_SHOPIFY_ORDER_PAID => ("shopify", "purchase", "shopify.customer.first_name", ""),
        T_FW_GIFT_PURCHASE => ("fourthwall", "gift", "fw.username", "fw.message"),
        T_FW_ORDER_PLACED | T_FW_ORDER_UPDATED => ("fourthwall", "purchase", "fw.username", "fw.message"),
        T_FW_DONATION => ("fourthwall", "donation", "fw.username", "fw.message"),
        T_FW_SUBSCRIPTION_PURCHASED => ("fourthwall", "sub", "fw.username", "fw.message"),
        T_PALLYGG_CAMPAIGN_TIP => ("pallygg", "donation", "tipDisplayName", "tipMessage"),
        T_STREAMLOOTS_PACK_PURCHASED => ("streamloots", "purchase", "username", "message"),
        T_STREAMLOOTS_PACK_GIFTED => ("streamloots", "gift", "username", "message"),
        T_STREAMLOOTS_CARD_REDEEMED => ("streamloots", "reward", "username", "message"),
        T_STREAMLOOTS_REACTION => ("streamloots", "reaction", "username", "message"),
        T_THRONE_GIFT_PURCHASED | T_THRONE_GIFT_CROWDFUNDED => ("throne", "gift", "throne.gifterLogin", ""),
        T_THRONE_CONTRIBUTION_PURCHASED => ("throne", "donation", "throne.gifterLogin", ""),
        _ => return None,
    };
    Some(Support {
        platform,
        kind,
        user,
        message,
    })
}

impl Support {
    fn event(&self) -> Ev {
        let (icon, says) = match self.kind {
            "donation" => ("heart", "chat.ev.donation"),
            "purchase" => ("shopping-bag", "chat.ev.purchase"),
            "sub" => ("star", "chat.ev.sub"),
            "resub" => ("star", "chat.ev.resub_simple"),
            "pledge" => ("heart", "chat.ev.pledge"),
            "pledge_ended" => ("heart", "chat.ev.pledge_ended"),
            "gift" => ("gift", "chat.ev.gift"),
            "reaction" => ("smile", "chat.ev.reaction"),
            _ => ("sparkles", "chat.ev.reward_other"),
        };
        Ev {
            platform: self.platform,
            icon,
            accent: if self.platform == "twitch" { TWITCH } else { QUIET },
            says,
            with: (!self.message.is_empty()).then_some(self.message),
            cost: None,
            cost_icon: "",
            picture: None,
            huge: false,
            color: None,
        }
    }
}

/// Follows are shown by alert overlays only.
fn overlay_event(kind: u32) -> Option<Ev> {
    let ev = |platform, accent, says| Ev {
        platform,
        icon: "user-plus",
        accent,
        says,
        with: None,
        cost: None,
        cost_icon: "",
        picture: None,
        huge: false,
        color: None,
    };
    Some(match kind {
        101 => ev("twitch", TWITCH, "chat.ev.follow"),
        35011 => ev("kick", KICK, "chat.ev.follow"),
        4018 => ev("youtube", YOUTUBE, "chat.ev.sub"),
        _ => return None,
    })
}

/// A trigger as the line the chat (or an alert overlay) shows for it: who, what happened in words,
/// what they wrote with it, its icon, colour, cost and picture. None: it is not an event to show.
pub fn event_line(kind: u32, a: &Obj) -> Option<Line> {
    let support = support_event(kind);
    let ev = event_of(kind, a)
        .or_else(|| overlay_event(kind))
        .or_else(|| support.as_ref().map(Support::event))?;
    let get = |k: &str| a.get(k).map(crate::vars::text).unwrap_or_default();
    let says = crate::vars::simple(crate::i18n::tr(ev.says), a, &Obj::new());
    let said = ev.with.map(get).unwrap_or_default();
    let raw_emotes: Vec<(String, String)> = a
        .get("chatEmotes")
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .unwrap_or_default();
    let (text, emotes) = normalize_line_emotes(ev.platform, said, &raw_emotes);
    let user = support
        .as_ref()
        .into_iter()
        .map(|event| event.user)
        .chain(["user", "userName"])
        .map(get)
        .find(|name| !name.is_empty())
        .unwrap_or_default();
    let cost_icon = if !ev.cost_icon.is_empty() {
        ev.cost_icon.to_string()
    } else {
        get("rewardPoints")
    };
    let line = Line {
        platform: ev.platform.into(),
        time: crate::fmt::shown_time(&crate::fmt::now()),
        ts: crate::fmt::now_ms() as i64,
        user,
        user_id: get("userId"),
        text,
        emotes,
        event: says,
        badges: super::badge::of_args(a),
        cost: ev.cost.and_then(|k| a.get(k)).and_then(Value::as_u64).unwrap_or(0),
        cost_icon,
        picture: ev.picture.map(get).unwrap_or_default(),
        huge: ev.huge,
        icon: ev.icon.into(),
        accent: ev
            .color
            .map(get)
            .filter(|c| c.len() == 7 && c.starts_with('#'))
            .unwrap_or_else(|| ev.accent.into()),
        ..Default::default()
    };
    Some(line)
}

/// What kind of thing an event is, in one word a page can count by, whatever the platform:
/// `follow`, `sub`, `resub`, `giftsub`, `giftbomb`, `cheer`, `raid`, `superchat`, `supersticker`,
/// `member`, `gift`, `share`, `reward`, `powerup`, `streak`, `announcement`, `timeout`, `ban`,
/// `donation`, `purchase`, `pledge`, `pledge_ended`, `reaction`.
pub fn alert_kind(kind: u32) -> &'static str {
    match kind {
        101 | 35011 | 4018 | 41004 => "follow",
        103 | 35014 | 41006 => "sub",
        104 | 35015 | 4009 => "resub",
        105 | 35016 => "giftsub",
        106 | 35017 | 4014 => "giftbomb",
        102 | 35025 => "cheer",
        107 => "raid",
        4006 => "superchat",
        4007 => "supersticker",
        4008 => "member",
        41002 => "gift",
        41005 => "share",
        112 | 194 | 35024 => "reward",
        196 | 496 => "powerup",
        472 => "streak",
        138 | 481 => "announcement",
        136 | 35018 => "timeout",
        137 | 35019 => "ban",
        _ => support_event(kind).map_or("other", |event| event.kind),
    }
}

/// An event as an overlay page gets it (`Chat.Alert`): the line the chat draws, plus what a page
/// counts with: `kind` (see `alert_kind`), `trigger` (the trigger's name, as in the reference) and
/// `args`, the trigger's own arguments (`bits`, `viewers`, `coins`, `repeatCount`...), the simple ones.
pub fn alert_value(engine: &Rc<Engine>, kind: u32, args: &Obj, line: &Line, avatar: &str) -> Value {
    let mut value = crate::core::chat::overlay_line(engine, line, avatar);
    value["kind"] = alert_kind(kind).into();
    value["trigger"] = crate::types::name(crate::types::TRIGGERS, kind)
        .unwrap_or_default()
        .into();
    let simple: serde_json::Map<String, Value> = args
        .iter()
        .filter(|(_, v)| match v {
            Value::String(s) => s.len() <= 500,
            Value::Number(_) | Value::Bool(_) => true,
            _ => false,
        })
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    value["args"] = Value::Object(simple);
    value
}

/// The picture of who wrote a message or caused an event, when the platform sent it along
/// (YouTube and TikTok do; Twitch and Kick are asked only when a page wants one).
fn avatar_of(args: &Obj) -> String {
    [
        "userProfileUrl",
        "profilePictureUrl",
        "userProfileImageUrl",
        "profileImageUrl",
    ]
    .iter()
    .find_map(|key| {
        args.get(*key)
            .and_then(Value::as_str)
            .filter(|url| url.starts_with("http"))
    })
    .unwrap_or_default()
    .to_string()
}

/// Whether a pin seen on Twitch is asked about again (see `twitch_check_pin`).
fn pin_poll_due(connected: bool, chat_shown: bool) -> bool {
    connected && chat_shown
}

#[cfg(test)]
mod tests {
    use super::*;

    // A pin on Twitch was asked about every 5 seconds for as long as it stayed, with the window hidden.
    #[test]
    fn a_twitch_pin_is_asked_about_again_only_while_the_chat_shows() {
        assert!(pin_poll_due(true, true));
        assert!(!pin_poll_due(true, false));
        assert!(!pin_poll_due(false, true));
    }

    #[test]
    fn a_copy_of_what_was_sent_from_here_is_known_once_and_on_its_platform() {
        sending("twitch", "hello all ");
        assert!(!sent_from_here("kick", "hello all"));
        assert!(!sent_from_here("twitch", "hello"));
        assert!(sent_from_here("twitch", "hello all"));
        // Someone who says the same afterwards said it themselves.
        assert!(!sent_from_here("twitch", "hello all"));
        for n in 0..SENT + 1 {
            sending("twitch", &n.to_string());
        }
        assert!(!sent_from_here("twitch", "0") && sent_from_here("twitch", "1"));
    }

    #[test]
    fn same_msg_never_deduplicates_across_platforms() {
        let yt = Line {
            platform: "youtube".into(),
            msg_id: "same-id".into(),
            ..Default::default()
        };
        let tw = Line {
            platform: "twitch".into(),
            msg_id: "same-id".into(),
            ..Default::default()
        };
        assert!(!same_msg(&yt, &tw));
        assert!(same_msg(&tw, &tw));
    }

    /// What an overlay page hears: every event sent to a listener of the chat, as (type, data).
    fn heard(rx: &mut tokio::sync::mpsc::UnboundedReceiver<std::sync::Arc<str>>) -> Vec<(String, Value)> {
        std::iter::from_fn(|| rx.try_recv().ok())
            .map(|m| {
                let m: Value = serde_json::from_str(&m).unwrap();
                (m["event"]["type"].as_str().unwrap().to_string(), m["data"].clone())
            })
            .collect()
    }

    #[test]
    fn failed_sends_stay_in_chat_and_the_log_even_when_overlays_are_listening() {
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let e = crate::engine::tests::engine(serde_json::json!({"actions":[]}));
            let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
            let mut subs = crate::engine::events::Subs::new();
            subs.entry("Chat".into())
                .or_default()
                .extend(["Line".into(), "Alert".into()]);
            e.listen(1, &subs, &tx);
            crate::capture(true);
            e.chat_sent(
                "kick",
                None,
                std::time::Instant::now(),
                Err("refused".into()),
                "diagnostic detail".into(),
            );
            e.chat_unsure("tiktok", None, "diagnostic detail");
            let log = crate::capture(false);
            assert_eq!(log.iter().filter(|l| l.contains("diagnostic detail")).count(), 2);
            let notes = e.chat_sync(u64::MAX, 0).2;
            assert_eq!(notes.len(), 2);
            assert!(notes.iter().all(|l| l.note && !l.text.contains("diagnostic detail")));
            assert!(heard(&mut rx).is_empty(), "live overlays and floating chat");
            assert!(e.chat_recent(200, true, true).is_empty(), "overlay history");
            assert!(e.chat_since(u64::MAX).is_empty(), "floating chat history");
        });
    }

    #[test]
    fn overlays_get_what_we_send_from_here_and_follows_too() {
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let mut c = crate::Config::default();
            c.kick.broadcaster = Some(crate::kick::KickAccount {
                user_id: 7,
                username: "Umanana".into(),
                ..Default::default()
            });
            let e = crate::engine::Engine::new(std::sync::Arc::new(tokio::sync::watch::channel(c).0), |_| {});
            let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
            let mut subs = crate::engine::events::Subs::new();
            subs.entry("Chat".into())
                .or_default()
                .extend(["Line".to_string(), "Alert".to_string()]);
            e.listen(1, &subs, &tx);
            // A message typed in the app: nothing yet (it may still fail), then the platform's copy
            // of it reaches the overlays like anyone's message.
            e.chat_local("kick", "hello there", false, None).unwrap();
            assert!(heard(&mut rx).is_empty());
            e.log_chat(&crate::commands::Chat {
                platform: "kick".into(),
                user_id: "7".into(),
                user: "umanana".into(),
                msg_id: "k-1".into(),
                text: "hello there".into(),
                args: [(
                    "profilePictureUrl".to_string(),
                    serde_json::json!("https://example.com/me.png"),
                )]
                .into_iter()
                .collect(),
                ..Default::default()
            });
            let got = heard(&mut rx);
            assert_eq!(got.len(), 1, "{got:?}");
            let (kind, line) = &got[0];
            assert_eq!(
                (kind.as_str(), line["text"].as_str(), line["msgId"].as_str()),
                ("Line", Some("hello there"), Some("k-1"))
            );
            // As the Chat page draws it: the words in pieces, a colour for the name, who wrote it.
            assert_eq!(line["parts"][0]["t"], "hello there");
            assert!(line["color"].as_str().is_some_and(|c| c.starts_with('#')), "{line}");
            assert_eq!(line["avatar"], "https://example.com/me.png");
            assert!(line.get("pending").is_none() && line.get("seq").is_none(), "{line}");
            // A follow: the chat doesn't show it, an alert overlay gets it.
            let args: Obj = [("user".to_string(), serde_json::json!("ana"))].into_iter().collect();
            e.chat_event(101, &args);
            let got = heard(&mut rx);
            assert_eq!(got.len(), 1, "{got:?}");
            assert_eq!(
                (got[0].0.as_str(), got[0].1["user"].as_str(), got[0].1["icon"].as_str()),
                ("Alert", Some("ana"), Some("user-plus"))
            );
            assert_eq!(e.chat_sync(999, 0).2.len(), 1, "the follow is not a line of the chat");
            // A sub is both.
            e.chat_event(103, &args);
            assert_eq!(heard(&mut rx).len(), 1);
            assert_eq!(e.chat_sync(999, 0).2.len(), 2);
            // What a page asks for when it opens leaves out a line still waiting for its copy.
            e.chat_local("kick", "not confirmed", false, None).unwrap();
            let recent = e.chat_recent(10, true, true);
            assert_eq!(recent.len(), 2, "{recent:?}");
        });
    }

    #[test]
    fn what_we_send_shows_at_once_and_its_copy_takes_its_place() {
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let mut c = crate::Config::default();
            c.kick.broadcaster = Some(crate::kick::KickAccount {
                user_id: 7,
                username: "Umanana".into(),
                ..Default::default()
            });
            let e = crate::engine::Engine::new(std::sync::Arc::new(tokio::sync::watch::channel(c).0), |_| {});
            let seq = e.chat_local("kick", "hello there", false, None).unwrap();
            let (_, _, lines) = e.chat_sync(999, 0);
            assert_eq!(
                (lines.len(), lines[0].local, lines[0].user.as_str()),
                (1, true, "Umanana")
            );
            // Kick's copy: same words, its id.
            e.log_chat(&crate::commands::Chat {
                platform: "kick".into(),
                user_id: "7".into(),
                user: "umanana".into(),
                msg_id: "k-1".into(),
                text: "hello there".into(),
                args: [("color".to_string(), serde_json::json!("#B27CFF"))]
                    .into_iter()
                    .collect(),
                ..Default::default()
            });
            let (_, _, lines) = e.chat_sync(999, 0);
            assert_eq!(lines.len(), 1, "no second line");
            assert_eq!((lines[0].local, lines[0].msg_id.as_str()), (false, "k-1"));
            assert_eq!(lines[0].color, "#B27CFF", "Kick's colour, not a guess");
            // A failed send takes its line away.
            let seq2 = e.chat_local("kick", "never arrives", false, None).unwrap();
            e.chat_unlocal(seq2);
            assert_eq!(e.chat_sync(999, 0).2.len(), 1);
            let _ = seq;

            // Optimistic local reply
            let target = Line {
                platform: "kick".into(),
                msg_id: "orig-1".into(),
                user: "TargetUser".into(),
                text: "question?".into(),
                ..Default::default()
            };
            let seq_reply = e
                .chat_local("kick", "answering question", false, Some(&target))
                .unwrap();
            let (_, _, lines) = e.chat_sync(999, 0);
            let reply_local = lines.iter().find(|l| l.seq == seq_reply).expect("local reply");
            assert!(reply_local.local);
            assert_eq!(reply_local.reply.as_ref().map(|r| r.user.as_str()), Some("TargetUser"));
            assert_eq!(reply_local.reply.as_ref().map(|r| r.text.as_str()), Some("question?"));

            // Real confirmation arrives from Kick Pusher:
            let mut reply_args = Obj::new();
            reply_args.insert("reply.userName".into(), "TargetUser".into());
            reply_args.insert("reply.msgBody".into(), "question?".into());
            e.log_chat(&crate::commands::Chat {
                platform: "kick".into(),
                user_id: "7".into(),
                user: "umanana".into(),
                msg_id: "k-reply-1".into(),
                text: "answering question".into(),
                args: reply_args,
                ..Default::default()
            });
            let (_, _, lines) = e.chat_sync(999, 0);
            let confirmed = lines.iter().find(|l| l.msg_id == "k-reply-1").expect("confirmed reply");
            assert!(!confirmed.local);
            assert_eq!(confirmed.reply.as_ref().map(|r| r.user.as_str()), Some("TargetUser"));
            assert_eq!(confirmed.reply.as_ref().map(|r| r.text.as_str()), Some("question?"));
        });
    }

    #[test]
    fn youtube_and_twitch_local_echo_matches_and_line_limits_trim_instantly() {
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let mut c = crate::Config::default();
            c.youtube.broadcaster = Some(crate::youtube::YouTubeAccount {
                channel_id: "UC123".into(),
                name: "Zamecki Code".into(),
                handle: "@ZameckiCode".into(),
                ..Default::default()
            });
            c.twitch.broadcaster = Some(crate::twitch::TwitchAccount {
                user_id: "T999".into(),
                login: "pedrozamecki".into(),
                display_name: "PedroZamecki".into(),
                ..Default::default()
            });
            c.window.chat.total = 100;
            let (tx, _rx) = tokio::sync::watch::channel(c);
            let cfg = std::sync::Arc::new(tx);
            let e = crate::engine::Engine::new(cfg.clone(), |_| {});

            // YouTube optimistic local message
            let target = Line {
                user: "Alice".into(),
                text: "Hi".into(),
                ..Default::default()
            };
            let _ = e
                .chat_local("youtube", "@Alice Como vamos?", false, Some(&target))
                .unwrap();
            let (_, _, lines) = e.chat_sync(999, 0);
            assert_eq!(lines.len(), 1);
            assert!(lines[0].local);
            assert_eq!(lines[0].user, "@ZameckiCode");
            assert!(lines[0].reply.is_none());
            assert_eq!(lines[0].text, "@Alice Como vamos?");

            // YouTube sends confirmed message back with @handle or no spaces
            e.log_chat(&crate::commands::Chat {
                platform: "youtube".into(),
                user_id: "UC123".into(),
                user: "@ZameckiCode".into(),
                msg_id: "yt-1".into(),
                text: "@Alice Como vamos?".into(),
                ..Default::default()
            });
            let (_, _, lines) = e.chat_sync(0, 0);
            assert_eq!(lines.len(), 1, "optimistic echo was replaced without duplicate");
            assert!(!lines[0].local);
            assert_eq!(lines[0].msg_id, "yt-1");

            cfg.send_modify(|c| c.window.chat_youtube_tag = false);
            let seq = e.chat_local("youtube", "display name", false, None).unwrap();
            let (_, _, lines) = e.chat_sync(999, 0);
            assert_eq!(lines.iter().find(|l| l.seq == seq).unwrap().user, "Zamecki Code");
            e.chat_unlocal(seq);

            // No stored handle and nothing said yet: still not the display name, with the tag on.
            cfg.send_modify(|c| {
                c.window.chat_youtube_tag = true;
                c.youtube.broadcaster.as_mut().unwrap().handle.clear();
            });
            let seq = e.chat_local("youtube", "no handle", false, None).unwrap();
            let (_, _, lines) = e.chat_sync(999, 0);
            assert_eq!(
                lines
                    .iter()
                    .find(|l| l.seq == seq)
                    .unwrap()
                    .user
                    .trim_start_matches('@'),
                "ZameckiCode"
            );
            e.chat_unlocal(seq);

            // Twitch optimistic local message
            let _ = e.chat_local("twitch", "oi?", false, None).unwrap();
            let (_, _, lines) = e.chat_sync(999, 0);
            assert_eq!(lines.len(), 2);
            assert!(lines[1].local);
            assert_eq!(lines[1].user, "PedroZamecki");

            // Populate more messages to test instant trimming
            for i in 0..15 {
                e.log_chat(&crate::commands::Chat {
                    platform: "twitch".into(),
                    user_id: format!("U{i}"),
                    user: format!("Viewer{i}"),
                    msg_id: format!("m{i}"),
                    text: format!("msg {i}"),
                    ..Default::default()
                });
            }
            let (gen1, _, lines) = e.chat_sync(0, 0);
            assert!(lines.len() > 10);

            // Change limit to 5: trims immediately down to 5 and bumps reset_gen
            cfg.send_if_modified(|c| {
                c.window.chat.total = 5;
                true
            });
            e.chat_trim();

            let (gen2, full2, lines2) = e.chat_sync(gen1, 0);
            assert_eq!(lines2.len(), 5, "instant trim kept only last 5 lines");
            assert!(gen2 > gen1, "reset_gen was bumped");
            assert!(full2, "full sync indicated to UI");
        });
    }

    /// TikTok's messages go out one at a time, the wait set in Accounts apart, and no more than ten
    /// wait: an eleventh is said not to be sent instead of being answered long after.
    #[test]
    fn tiktok_messages_wait_their_turn() {
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let mut c = crate::Config::default();
            c.window.chat.total = 100;
            c.tiktok.send_gap_ms = Some(500);
            let (tx, _rx) = tokio::sync::watch::channel(c);
            let e = crate::engine::Engine::new(std::sync::Arc::new(tx), |_| {});
            e.tiktok_bridge.test_account("pedrozamecki", "7034185239447077894");
            for i in 0..11 {
                e.send_chat_list(&["tiktok"], &format!("reply {i}"), false, false, None);
            }
            assert_eq!(e.st.borrow().tiktok_out.len(), 10);
            let notes = |e: &Rc<Engine>| {
                let (_, _, lines) = e.chat_sync(0, 0);
                lines
                    .iter()
                    .filter(|l| l.note)
                    .map(|l| l.text.to_string())
                    .collect::<Vec<_>>()
            };
            let full = notes(&e);
            assert_eq!(full.len(), 1, "{full:?}");
            assert!(full[0].contains("10"), "{full:?}");
            // Not live here, so each one fails at once: but only when its turn comes.
            tokio::time::sleep(std::time::Duration::from_millis(250)).await;
            assert_eq!(notes(&e).len(), 2, "the first goes at once");
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
            assert_eq!(notes(&e).len(), 3, "the next one half a second later");
            assert_eq!(
                e.st.borrow().tiktok_out.len(),
                7,
                "the third waits its half second out of the line"
            );
            let said = notes(&e);
            assert!(said[1].starts_with("not sent: TikTok isn't connected"), "{said:?}");
            let (_, _, lines) = e.chat_sync(0, 0);
            let shown: Vec<String> = lines.iter().filter(|l| !l.note).map(|l| l.text.to_string()).collect();
            assert!(
                !shown.contains(&"reply 0".to_owned()),
                "a message not sent leaves the chat"
            );
            assert!(!shown.contains(&"reply 10".to_owned()), "nor one that never waited");
            assert!(shown.contains(&"reply 2".to_owned()), "one that waits is shown");
        });
    }

    #[test]
    fn tiktok_local_echo_matches_with_different_nickname_and_high_traffic() {
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let mut c = crate::Config::default();
            c.window.chat.total = 100;
            let (tx, _rx) = tokio::sync::watch::channel(c);
            let cfg = std::sync::Arc::new(tx);
            let e = crate::engine::Engine::new(cfg, |_| {});

            e.tiktok_bridge.test_account("pedrozamecki", "7034185239447077894");
            // Optimistic TikTok local message
            let seq = e.chat_local("tiktok", "tap tap", false, None).unwrap();
            let (_, _, lines) = e.chat_sync(999, 0);
            assert_eq!(lines.len(), 1);
            assert!(lines[0].local);

            // Simulate high chat volume: 40 messages from other viewers arrive before echo
            for i in 0..40 {
                e.log_chat(&crate::commands::Chat {
                    platform: "tiktok".into(),
                    user_id: format!("viewer_{i}"),
                    user: format!("Viewer {i}"),
                    msg_id: format!("tt-view-{i}"),
                    text: format!("cheer {i}"),
                    ..Default::default()
                });
            }

            // TikTok delivers message via WebCast: nickname differs from uniqueId, numeric userId
            let mut args = crate::model::Obj::new();
            args.insert("uniqueId".into(), "pedrozamecki".into());
            e.log_chat(&crate::commands::Chat {
                platform: "tiktok".into(),
                user_id: "7034185239447077894".into(),
                user: "Pedro Zamecki".into(),
                msg_id: "tt-msg-1".into(),
                text: "tap tap".into(),
                args,
                ..Default::default()
            });

            let (_, _, lines) = e.chat_sync(0, 0);
            let confirmed = lines.iter().find(|l| l.seq == seq).expect("found local message");
            assert!(!confirmed.local, "local message was confirmed and is no longer dimmed");
            assert_eq!(confirmed.msg_id, "tt-msg-1");
            assert_eq!(confirmed.user, "Pedro Zamecki");

            // Test fallback confirm when platform echo never arrives
            let seq2 = e.chat_local("tiktok", "dropped echo", false, None).unwrap();
            let (_, _, lines2) = e.chat_sync(0, 0);
            let unconfirmed = lines2.iter().find(|l| l.seq == seq2).expect("found second local");
            assert!(unconfirmed.local);
            e.chat_confirm_local(seq2);
            let (_, _, lines3) = e.chat_sync(0, 0);
            let fallback_confirmed = lines3.iter().find(|l| l.seq == seq2).expect("found second local");
            assert!(!fallback_confirmed.local, "fallback confirmation cleared local flag");
        });
    }

    #[test]
    fn rewards_and_power_ups_show_in_the_chat() {
        let a = |v: Value| v.as_object().cloned().unwrap();
        let line = |kind: u32, args: Value| {
            let args = a(args);
            let ev = event_of(kind, &args)?;
            Some((
                crate::i18n::tr(ev.says),
                ev.cost.and_then(|k| args.get(k)).and_then(Value::as_u64),
                ev.huge,
            ))
        };
        // The rewards every channel has, by what they do.
        let (says, cost, huge) = line(
            194,
            serde_json::json!({"rewardType": "send_highlighted_message", "rewardCost": 40000}),
        )
        .unwrap();
        assert_eq!(
            (says, cost, huge),
            ("redeemed Highlight My Message", Some(40000), false)
        );
        let (says, _, huge) = line(
            194,
            serde_json::json!({"rewardType": "gigantify_an_emote", "gigantifiedEmoteUrl": "u"}),
        )
        .unwrap();
        assert!(says.contains("Gigantify") && huge);
        assert!(line(194, serde_json::json!({"rewardType": "chosen_sub_emote_unlock"}))
            .unwrap()
            .0
            .contains("Unlock"));
        // A power-up is paid in Bits.
        let ev = event_of(196, &a(serde_json::json!({"powerUpType": "celebration", "bits": 50}))).unwrap();
        assert_eq!((ev.cost, ev.cost_icon), (Some("bits"), "gem"));
        assert!(crate::i18n::tr(ev.says).contains("Celebration"));
        // A gift's coins too: a bare number beside "x5" says nothing.
        let ev = event_of(41002, &a(serde_json::json!({"giftName": "Rose", "coins": 5}))).unwrap();
        assert_eq!((ev.cost, ev.cost_icon), (Some("coins"), "coins"));
        let ev = event_of(496, &a(serde_json::json!({"powerUpTitle": "Dance"}))).unwrap();
        assert!(crate::i18n::tr(ev.says).contains("%powerUpTitle%"));
        assert!(event_of(472, &a(serde_json::json!({"streak": 3}))).is_some());
        // The alert carries the words even when the same redemption arrives as a chat message.
        let reward = event_line(112, &a(serde_json::json!({"rawInput": "drink!"}))).unwrap();
        assert_eq!(reward.text, "drink!");
        let ev = event_of(112, &a(serde_json::json!({"rawInput": "", "rewardImage": "i"}))).unwrap();
        assert_eq!((ev.picture, ev.color), (Some("rewardImage"), Some("rewardColor")));
        let sticker = event_line(
            4007,
            &a(serde_json::json!({
                "user": "Mia",
                "amount": "$5.00",
                "stickerImageUrl": "https://lh3.googleusercontent.com/sticker=s144-rwa"
            })),
        )
        .unwrap();
        assert_eq!(sticker.picture, "https://lh3.googleusercontent.com/sticker=s144-rwa");
        assert!(sticker.huge);
        assert!(sticker.event.contains("$5.00"));
    }

    #[test]
    fn a_reward_redemption_without_text_shows_in_chat() {
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let e = crate::engine::tests::engine(serde_json::json!({"actions": []}));
            let mut args = crate::model::Obj::new();
            args.insert("user".into(), "PedroZamecki".into());
            args.insert("userName".into(), "pedrozamecki".into());
            args.insert("userId".into(), "123".into());
            args.insert("rewardTitle".into(), "Alongameeeeeento".into());
            args.insert("rewardName".into(), "Alongameeeeeento".into());
            args.insert("rewardCost".into(), 350.into());
            args.insert("rewardPoints".into(), "https://x/coin.png".into());
            args.insert("rewardColor".into(), "#00E5FF".into());
            args.insert("rawInput".into(), "".into());
            e.fire(
                crate::twitch::T_REWARD_REDEMPTION,
                "Reward Redemption",
                "Twitch/Channel Points",
                "twitch",
                &args,
                |_| true,
            );
            let (_, _, lines) = e.chat_sync(u64::MAX, 0);
            assert_eq!(lines.len(), 1);
            let l = &lines[0];
            assert_eq!(l.user, "PedroZamecki");
            assert_eq!(l.event, "redeemed Alongameeeeeento");
            assert_eq!(l.cost, 350);
            assert_eq!(l.cost_icon, "https://x/coin.png");
            assert_eq!(l.accent, "#00E5FF");
            assert_eq!(l.icon, "");
            assert_eq!(l.picture, "");
        });
    }

    #[test]
    fn chat_with_save_history_disabled_does_not_keep_lines() {
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let e = crate::engine::tests::engine(serde_json::json!({"actions": []}));
            e.change(|c| c.window.chat.save_history = false);
            e.chat(&crate::commands::Chat {
                platform: "twitch".into(),
                user: "Viewer".into(),
                user_id: "1".into(),
                text: "hello".into(),
                msg_id: "m-1".into(),
                ..Default::default()
            });
            let (_, _, lines) = e.chat_sync(u64::MAX, 0);
            assert_eq!(lines.len(), 0);
            assert_eq!(e.chatters("twitch"), vec![("Viewer".to_string(), "1".to_string())]);
        });
    }

    #[test]
    fn announcement_colors_follow_channel_and_palette() {
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let e = crate::engine::tests::engine(serde_json::json!({"actions": []}));
            let fire = |color: &str, chan_color: &str| {
                let mut args = crate::model::Obj::new();
                args.insert("user".into(), "Mod".into());
                args.insert("message".into(), "attention".into());
                if !color.is_empty() {
                    args.insert("announceColor".into(), color.into());
                }
                if !chan_color.is_empty() {
                    args.insert("channelColor".into(), chan_color.into());
                }
                e.fire(138, "Announcement", "Twitch/General", "twitch", &args, |_| true);
            };
            fire("PRIMARY", "#FFB4CB");
            fire("PURPLE", "#FFB4CB");
            fire("BLUE", "");
            fire("GREEN", "");
            fire("ORANGE", "");
            fire("", "");
            let (_, _, lines) = e.chat_sync(u64::MAX, 0);
            assert_eq!(lines.len(), 6);
            assert_eq!(lines[0].accent, "#FFB4CB");
            assert_eq!(lines[1].accent, TWITCH);
            assert_eq!(lines[2].accent, "#00D6D6");
            assert_eq!(lines[3].accent, "#00DB84");
            assert_eq!(lines[4].accent, "#FF8200");
            assert_eq!(lines[5].accent, TWITCH);
        });
    }

    #[test]
    #[ignore]
    fn bench_chat_performance() {
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            fn get_rss_kb() -> usize {
                std::fs::read_to_string("/proc/self/statm")
                    .ok()
                    .and_then(|s| {
                        let pages: usize = s.split_whitespace().nth(1)?.parse().ok()?;
                        Some(pages * 4)
                    })
                    .unwrap_or(0)
            }

            println!("\n=================== CHAT PERFORMANCE BENCHMARK ===================");
            {
                println!("\n>>> Raw In-Memory Chat Retention (100, 1,000, 10,000 lines stored without clamp)");
                for &count in &[100, 1_000, 10_000] {
                    let rss_before = get_rss_kb();
                    let t0 = std::time::Instant::now();
                    let mut lines: std::collections::VecDeque<Line> = std::collections::VecDeque::with_capacity(count);

                    for i in 0..count {
                        lines.push_back(Line {
                            platform: "twitch".into(),
                            time: "12:34:56".into(),
                            ts: 1730000000000 + (i as i64),
                            user: format!("ChatterUser{}", i % 200),
                            user_id: format!("id_{}", i % 200),
                            text: format!(
                                "Hello world! This is chat message number {} testing heap usage PogChamp Kappa",
                                i
                            ),
                            emotes: vec![
                                (
                                    "PogChamp".into(),
                                    "https://static-cdn.jtvnw.net/emotes/v1/305954156/1.0".into(),
                                ),
                                ("Kappa".into(), "https://static-cdn.jtvnw.net/emotes/v1/25/1.0".into()),
                            ],
                            badges: vec![
                                crate::engine::badge::Badge::new(
                                    "subscriber",
                                    "https://static-cdn.jtvnw.net/badges/v1/sub.png",
                                ),
                                crate::engine::badge::Badge::new(
                                    "vip",
                                    "https://static-cdn.jtvnw.net/badges/v1/vip.png",
                                ),
                            ],
                            msg_id: format!("msg_id_{}", i),
                            color: "#1E90FF".into(),
                            ..Default::default()
                        });
                    }

                    let elapsed = t0.elapsed();
                    let rss_after = get_rss_kb();
                    let rss_diff = (rss_after as isize) - (rss_before as isize);
                    let bytes_est = lines.len() * std::mem::size_of::<Line>();

                    println!(
                        "Stored: {:>5} lines | Time: {:>7.2?} | Stack size: {:>6.2} KB | RSS delta: {:>+6.2} MB ({:.1} KB/msg)",
                        count,
                        elapsed,
                        (bytes_est as f64) / 1024.0,
                        (rss_diff as f64) / 1024.0,
                        (rss_diff as f64) / (count as f64)
                    );
                }
            }
            for &save_history in &[true, false] {
                println!("\n>>> Mode: save_history = {}", save_history);
                for &count in &[100, 1_000, 10_000] {
                    let e = crate::engine::tests::engine(serde_json::json!({"actions": []}));
                    e.change(|c| {
                        c.window.chat.save_history = save_history;
                    });

                    let rss_before = get_rss_kb();
                    let t0 = std::time::Instant::now();

                    for i in 0..count {
                        let user_id = format!("user_{}", i % 50);
                        let msg_id = format!("msg_{}_{}", count, i);
                        let mut args = crate::model::Obj::new();
                        args.insert("color".into(), "#1E90FF".into());
                        args.insert(
                            "badges".into(),
                            serde_json::json!([{"name": "subscriber", "imageUrl": "https://static-cdn.jtvnw.net/badges/v1/sub.png"}]),
                        );
                        e.chat(&crate::commands::Chat {
                            platform: "twitch".into(),
                            user: format!("User{}", i % 50),
                            user_id,
                            text: format!("Message #{} PogChamp Kappa testing chat throughput!", i),
                            msg_id,
                            emotes: vec![
                                (
                                    "PogChamp".into(),
                                    "https://static-cdn.jtvnw.net/emotes/v1/305954156/1.0".into(),
                                ),
                                ("Kappa".into(), "https://static-cdn.jtvnw.net/emotes/v1/25/1.0".into()),
                            ],
                            args,
                            ..Default::default()
                        });
                    }

                    let elapsed = t0.elapsed();
                    let rss_after = get_rss_kb();
                    let rss_diff = (rss_after as isize) - (rss_before as isize);
                    let msgs_per_sec = (count as f64) / elapsed.as_secs_f64();
                    let (_, _, lines) = e.chat_sync(u64::MAX, 0);

                    println!(
                        "Count: {:>5} | Time: {:>7.2?} | Speed: {:>8.1} msg/s | RSS: {:>6.2} MB ({:>+6.2} MB) | Retained lines: {}",
                        count,
                        elapsed,
                        msgs_per_sec,
                        (rss_after as f64) / 1024.0,
                        (rss_diff as f64) / 1024.0,
                        lines.len()
                    );
                }
            }
            println!("==================================================================\n");
        });
    }

    #[test]
    fn a_message_sent_with_a_reward_has_it_over_it() {
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let e = crate::engine::tests::engine(serde_json::json!({"actions": []}));
            let args = |v: Value| v.as_object().cloned().unwrap();
            let chat = |id: &str, extra: Value| {
                let mut a = args(serde_json::json!({"messageRewardId": id, "messageType": "text"}));
                a.extend(args(extra));
                crate::commands::Chat {
                    platform: "twitch".into(),
                    user: "Ana".into(),
                    user_id: "9".into(),
                    text: "drink water".into(),
                    msg_id: id.into(),
                    args: a,
                    ..Default::default()
                }
            };
            e.chat(&chat(
                "m1",
                serde_json::json!({"messageRewardTitle": "Hydrate", "messageRewardCost": 500,
                    "messageRewardImage": "https://x/i.png", "messageRewardColor": "#112233",
                    "messageRewardPoints": "https://x/p.png"}),
            ));
            // The reward is not known (not read yet): still marked as one.
            e.chat(&chat("m2", serde_json::json!({})));
            let mut big = chat("m3", serde_json::json!({"messageType": "power_ups_gigantified_emote"}));
            big.args.remove("messageRewardId");
            e.chat(&big);
            let (_, _, lines) = e.chat_sync(u64::MAX, 0);
            let by = |id: &str| lines.iter().find(|l| l.msg_id == id).unwrap();
            let (one, two, three) = (by("m1"), by("m2"), by("m3"));
            assert_eq!(one.tag, "Redeemed Hydrate");
            assert_eq!(
                (one.cost, one.picture.as_str(), one.accent.as_str()),
                (500, "https://x/i.png", "#112233")
            );
            assert_eq!(one.cost_icon, "https://x/p.png");
            assert_eq!((two.tag.as_str(), two.cost), ("Redeemed a reward", 0));
            assert!(three.huge && three.tag.contains("Gigantified"));
        });
    }

    #[test]
    fn a_me_message_is_an_action() {
        assert_eq!(action_of("/me waves"), Some("waves"));
        assert_eq!(action_of("\x01ACTION waves\x01"), Some("waves"));
        assert_eq!(action_of("hello /me"), None);
        assert_eq!(action_of("/me "), None);
        assert_eq!(action_of("/mention"), None);
    }

    #[test]
    fn a_chat_without_a_login_is_read_only() {
        let mut c = crate::Config::default();
        c.kick.channel = "someone".into();
        assert!(!can_send(&c, "kick"));
        c.kick.bot = Some(Default::default());
        assert!(can_send(&c, "kick"));
        assert!(!can_send(&c, "twitch"));
        assert!(!can_send(&c, "tiktok"));
        // Sending needs the browser extension, not a separate account login.
        c.tiktok.bridge_token = "t".into();
        assert!(can_send(&c, "tiktok"));
    }

    #[test]
    fn injected_tiktok_stickers_use_the_real_emote_parser() {
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let e = crate::engine::tests::engine(serde_json::json!({"actions": []}));
            e.dev_mode();
            e.change(|c| c.window.chat.save_history = true);
            e.inject_chat(
                "tiktok",
                "Viewer",
                "42",
                "viewer",
                "[tiktok:123]",
                &serde_json::json!({"args": {"emotes": [
                    {"token": "[tiktok:123]", "url": "https://example.test/emote.png"},
                    {"token": "bad", "url": "file:///private"}
                ]}}),
            )
            .unwrap();
            let (_, _, lines) = e.chat_sync(999, 0);
            assert_eq!(
                lines[0].emotes,
                vec![("[tiktok:123]".to_string(), "https://example.test/emote.png".to_string())]
            );
        });
    }

    #[test]
    fn tiktok_replies_and_suggestions_use_the_handle_and_never_a_bot() {
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let e = crate::engine::tests::engine(serde_json::json!({"actions": []}));
            e.dev_mode();
            e.change(|c| c.window.chat.save_history = true);
            e.log_chat(&crate::commands::Chat {
                platform: "tiktok".into(),
                user: "Display Name".into(),
                user_id: "42".into(),
                text: "hello".into(),
                args: serde_json::json!({"uniqueId": "actual.handle"})
                    .as_object()
                    .unwrap()
                    .clone(),
                ..Default::default()
            });
            let (_, _, lines) = e.chat_sync(999, 0);
            let line = lines.iter().find(|l| l.user_id == "42").unwrap();
            assert_eq!(line.handle.as_deref(), Some("actual.handle"));
            assert_eq!(e.chatters("tiktok")[0].0, "actual.handle");
            assert!(e.sends_as_broadcaster("tiktok"));
            e.send_chat_list(&["tiktok"], ":)", true, true, Some(line));
            let mut old = line.clone();
            old.handle = None;
            e.send_chat_list(&["tiktok"], ":)", true, true, Some(&old));
            let messages = e.dev_take().unwrap();
            assert_eq!(messages.len(), 2);
            for message in messages {
                assert_eq!(message["text"], "@actual.handle :)");
                assert_eq!(message["bot"], false);
            }
            e.send_chat_list(&["tiktok"], &"a".repeat(140), false, true, Some(line));
            assert!(
                e.dev_take().unwrap().is_empty(),
                "the mention must count towards the limit"
            );
            e.send_chat_list(&["tiktok"], &"a".repeat(135), false, true, Some(line));
            assert_eq!(e.dev_take().unwrap()[0]["text"].as_str().unwrap().chars().count(), 150);
        });
    }

    #[test]
    fn youtube_reply_is_sent_as_a_mention() {
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let e = crate::engine::tests::engine(serde_json::json!({"actions": []}));
            e.dev_mode();
            let line = Line {
                platform: "youtube".into(),
                user: "Alice".into(),
                msg_id: "message-id".into(),
                ..Default::default()
            };
            e.send_chat_list(&["youtube"], "Hello", false, false, Some(&line));
            let out = e.dev_take().unwrap();
            assert_eq!(out[0]["text"], "@Alice Hello");
        });
    }

    #[test]
    fn tiktok_is_kept_in_development_mode() {
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let mut c = crate::Config::default();
            c.tiktok.bridge_token = "t".into();
            let e = crate::engine::Engine::new(std::sync::Arc::new(tokio::sync::watch::channel(c).0), |_| {});
            e.st.borrow_mut().dev_out = Some(Vec::new());
            e.send_chat_list(&["tiktok"], "hello", false, false, None);
            let out = e.dev_take().unwrap();
            assert_eq!(out.len(), 1);
            assert_eq!(out[0]["platform"], "tiktok");
            assert_eq!(out[0]["text"], "hello");
            assert!(e.tiktok().is_none());
        });
    }

    #[test]
    fn donation_handlers_send_named_overlay_alerts() {
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let cfg = std::sync::Arc::new(tokio::sync::watch::channel(crate::Config::default()).0);
            let e = Engine::new(cfg.clone(), |_| {});
            let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
            e.listen(
                1,
                &std::collections::HashMap::from([("Chat".into(), ["Alert".into()].into())]),
                &tx,
            );
            crate::donations::handle_streamlabs(
                &e,
                "donation",
                &serde_json::json!({
                    "from": "Ana", "amount": 10, "formatted_amount": "$10.00", "currency": "USD", "message": "Hi"
                }),
            );
            crate::donations::handle_streamelements(
                &e,
                "tip",
                &serde_json::json!({
                    "username": "Bo", "amount": 2, "currency": "USD"
                }),
            );
            crate::twitch::handle_notification(
                &e,
                &Default::default(),
                &cfg,
                "channel.charity_campaign.donate",
                &serde_json::json!({"user_id": "13", "user_name": "Cy", "amount": {"value": 700, "decimal_places": 2, "currency": "USD"}}),
            );
            let got = heard(&mut rx);
            assert_eq!(got.len(), 3);
            for ((event, alert), (platform, user)) in
                got.iter()
                    .zip([("streamlabs", "Ana"), ("streamelements", "Bo"), ("twitch", "Cy")])
            {
                assert_eq!(event, "Alert");
                assert_eq!(alert["kind"], "donation");
                assert_eq!(alert["platform"], platform);
                assert_eq!(alert["user"], user);
            }
            assert_eq!(got[0].1["text"], "Hi");
            assert_eq!(got[2].1["args"]["charity.amount.value"], 7.0);
        });
    }

    #[test]
    fn twitch_text_rewards_reach_live_alerts_and_play_rule() {
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let e = crate::engine::tests::engine(serde_json::json!({"actions": []}));
            let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
            e.listen(
                1,
                &std::collections::HashMap::from([("Chat".into(), ["Alert".into()].into())]),
                &tx,
            );
            let args = crate::core::overlay_test::made_up(112, 0);
            e.chat_event(112, &args);
            let got = heard(&mut rx);
            assert_eq!(got.len(), 1);
            assert_eq!(got[0].1["kind"], "reward");
            assert_eq!(got[0].1["text"], args["rawInput"]);
            assert!(e.chat_sync(u64::MAX, 0).2.is_empty());
            let mut preview_rx = crate::overlay_preview::test_preview("Reward Box:index.html");
            crate::core::overlay_test::play(&e, "Reward Box", 112, &args).unwrap();
            assert!(preview_rx.try_recv().is_ok());
            crate::overlay_preview::stop();
        });
    }

    #[test]
    fn tiktok_combo_updates_reach_overlays_and_only_completion_is_logged() {
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let e = crate::engine::tests::engine(serde_json::json!({"actions": []}));
            let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
            e.listen(
                1,
                &std::collections::HashMap::from([("Chat".into(), ["Alert".into()].into())]),
                &tx,
            );
            for (repeat, ended) in [(1, false), (3, true)] {
                crate::tiktok::handle_tiktok_event(
                    &e,
                    "host",
                    "gift",
                    &serde_json::json!({
                        "nickname": "Ana", "userId": "1", "giftId": 2, "giftName": "Rose",
                        "diamondCount": 1, "giftType": 1, "repeatCount": repeat, "repeatEnd": ended
                    }),
                );
                let got = heard(&mut rx);
                assert_eq!(got.len(), 1);
                assert_eq!(got[0].1["userId"], "1");
                assert_eq!(got[0].1["args"]["giftId"], 2);
                assert_eq!(got[0].1["args"]["repeatCount"], repeat);
                assert_eq!(got[0].1["args"]["repeatEnd"], ended);
                assert_eq!(e.chat_sync(u64::MAX, 0).2.len(), usize::from(ended));
            }
        });
    }

    #[test]
    fn floating_chat_shows_again_what_is_still_worth_its_seconds() {
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let e = crate::engine::tests::engine(serde_json::json!({"actions":[]}));
            let now = crate::fmt::now_ms() as i64;
            for (n, (ago, note, deleted)) in [
                (90_000, false, false),
                (20_000, false, false),
                (9_000, true, false),
                (8_000, false, true),
                (5_000, false, false),
            ]
            .into_iter()
            .enumerate()
            {
                e.chat_log_mut().lines.push_back(Line {
                    platform: "twitch".into(),
                    user: "Sam".into(),
                    text: format!("line {n}"),
                    ts: now - ago,
                    note,
                    deleted,
                    ..Default::default()
                });
            }
            let lines = e.chat_since(30_000);
            let said: Vec<_> = lines.iter().map(|(_, line)| line["text"].as_str().unwrap()).collect();
            assert_eq!(said, ["line 1", "line 4"]);
            assert!((20_000..21_000).contains(&lines[0].0), "{}", lines[0].0);
        });
    }

    #[test]
    fn memory_saver_forwards_chat_without_keeping_history() {
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let config = crate::Config {
                memory_saver: true,
                ..Default::default()
            };
            let e = Engine::new(std::sync::Arc::new(tokio::sync::watch::channel(config).0), |_| {});
            let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
            e.listen(
                1,
                &std::collections::HashMap::from([("Chat".into(), ["Line".into(), "Alert".into()].into())]),
                &tx,
            );
            e.chat(&Chat {
                platform: "twitch".into(),
                user: "Ana".into(),
                user_id: "42".into(),
                text: "hi".into(),
                ..Default::default()
            });
            let args = Obj::from_iter([("user".into(), "Ana".into())]);
            e.chat_event(101, &args);
            e.chat_event(103, &args);
            let got = heard(&mut rx);
            assert_eq!(got.len(), 3);
            assert_eq!(got[0].0, "Line");
            assert_eq!(got[0].1["text"], "hi");
            assert_eq!(got[1].1["kind"], "follow");
            assert_eq!(got[2].1["kind"], "sub");
            assert!(e.chat_sync(u64::MAX, 0).2.is_empty());
            assert!(e.chatter("twitch", "42").is_none());
        });
    }

    #[test]
    fn twitch_clear_removes_twitch_chat_only_and_notifies_overlays() {
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let cfg = std::sync::Arc::new(tokio::sync::watch::channel(crate::Config::default()).0);
            let e = Engine::new(cfg.clone(), |_| {});
            // Lines are only kept with chat history on.
            e.change(|c| c.window.chat.save_history = true);
            let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
            e.listen(
                1,
                &std::collections::HashMap::from([("Chat".into(), ["Removed".into()].into())]),
                &tx,
            );
            for (platform, msg_id) in [("twitch", "42"), ("kick", "43")] {
                e.log_chat(&Chat {
                    platform: platform.into(),
                    user: "Ana".into(),
                    msg_id: msg_id.into(),
                    text: "hi".into(),
                    ..Default::default()
                });
            }
            crate::twitch::handle_notification(
                &e,
                &Default::default(),
                &cfg,
                "channel.chat.clear",
                &serde_json::json!({}),
            );
            assert_eq!(
                heard(&mut rx),
                vec![(
                    "Removed".into(),
                    serde_json::json!({"platform": "twitch", "msgId": "", "userId": ""})
                )]
            );
            let lines = e.chat_sync(u64::MAX, 0).2;
            assert!(lines.iter().find(|l| l.platform == "twitch").unwrap().deleted);
            assert!(!lines.iter().find(|l| l.platform == "kick").unwrap().deleted);
        });
    }

    #[test]
    fn youtube_free_subscriber_alert_counts_as_a_follow() {
        assert_eq!(alert_kind(4018), "follow");
        assert_eq!(event_line(4018, &Obj::new()).unwrap().platform, "youtube");
    }

    #[test]
    fn events_show_in_the_chat_once_and_in_words() {
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let e = crate::engine::tests::engine(serde_json::json!({"actions": []}));
            let a = |v: Value| v.as_object().cloned().unwrap();
            e.fire(
                104,
                "ReSub",
                "",
                "twitch",
                &a(serde_json::json!({"user": "Caio", "cumulative": 14, "message": "hi"})),
                |_| true,
            );
            // One gift of a bomb, and a combo gift still growing: the chat says neither.
            e.fire(
                105,
                "GiftSub",
                "",
                "twitch",
                &a(serde_json::json!({"user": "D", "fromGiftBomb": true})),
                |_| true,
            );
            e.fire(
                41002,
                "Gift",
                "",
                "tiktok",
                &a(serde_json::json!({"user": "T", "giftType": 1, "repeatEnd": false})),
                |_| true,
            );
            // Not an event the chat shows.
            e.fire(
                101,
                "Follow",
                "",
                "twitch",
                &a(serde_json::json!({"user": "F"})),
                |_| true,
            );
            let (_, _, lines) = e.chat_sync(u64::MAX, 0);
            let events: Vec<&Line> = lines.iter().filter(|l| !l.event.is_empty()).collect();
            assert_eq!(events.len(), 1);
            assert_eq!((events[0].user.as_str(), events[0].text.as_str()), ("Caio", "hi"));
            assert!(events[0].event.contains("14"), "{}", events[0].event);
        });
    }

    #[test]
    fn set_apart_twitch_messages_are_named() {
        assert!(special("channel_points_highlighted").is_some());
        assert!(special("user_intro").is_some());
        assert!(special("text").is_none());
    }

    #[test]
    fn twitch_pins_read_from_helix() {
        let d = serde_json::json!({"message_id": "m1", "sender_user_name": "Ana", "message": {"text": "hi"},
            "pinned_by_user_name": "Mod", "ends_at": "2026-01-01T00:00:00Z"});
        let p = twitch_pin(&d).unwrap();
        assert_eq!((p.user.as_str(), p.text.as_str(), p.by.as_str()), ("Ana", "hi", "Mod"));
        assert_eq!(p.until, Some(1_767_225_600_000));
        let forever = twitch_pin(&serde_json::json!({"message_id": "m2", "ends_at": null})).unwrap();
        assert!(forever.until.is_none() && forever.live(u64::MAX - 1));
        assert!(twitch_pin(&serde_json::json!({})).is_none());
    }

    #[test]
    fn kick_names_as_their_page_has_them() {
        assert_eq!(kick_slug("AlphaWujuu"), "alphawujuu");
        assert_eq!(kick_slug("Some_Name"), "some-name");
    }

    #[test]
    fn emote_tags_written_together_are_named() {
        assert_eq!(
            without_tags("oi[emote:4586288:absi18][emote:37226:KEKW] [emote:1:A]!"),
            "oi absi18 KEKW A !"
        );
        assert_eq!(without_tags("[emote:9] [emote:2:"), "[emote:9] [emote:2:");
    }

    #[test]
    fn badges_without_a_title_get_a_name() {
        assert_eq!(badge_name("kick:sub_gifter"), "Sub gifter");
        assert_eq!(badge_name("subscriber/12"), "Subscriber");
        assert_eq!(badge_name("tiktok:moderator"), "Moderator");
    }

    #[test]
    fn emotes_per_platform() {
        let known = VecDeque::from(["[emote:37226:KEKW]".to_string()]);
        assert_eq!(shown("[emote:37226:KEKW]"), "KEKW");
        assert_eq!(shown(":yt:"), ":yt:");
        assert_eq!(for_platform("hi KEKW 😀", "kick", &known), "hi [emote:37226:KEKW] 😀");
        assert_eq!(for_platform("hi [emote:37226:KEKW] 😀", "twitch", &known), "hi KEKW 😀");
    }

    #[test]
    fn strikes_deleted_and_banned_lines() {
        let cfg = std::sync::Arc::new(tokio::sync::watch::channel(crate::Config::default()).0);
        let e = Engine::new(cfg, |_| {});
        let line = |p: &str, id: &str, user: &str| Line {
            platform: p.into(),
            msg_id: id.into(),
            user_id: user.into(),
            text: id.into(),
            ..Default::default()
        };
        let lines = [
            line("twitch", "a", "1"),
            line("twitch", "b", "2"),
            line("twitch", "c", "2"),
            line("kick", "d", "2"),
        ];
        e.chat_welcome("twitch", lines[..3].to_vec());
        e.chat_welcome("kick", lines[3..].to_vec());
        let (g, _, _) = e.chat_sync(999, 0);
        e.chat_remove("twitch", "a", "");
        e.chat_remove("twitch", "", "2");
        let (g2, _, left) = e.chat_sync(g, 0);
        assert_ne!(g, g2);
        let deleted: Vec<(&str, bool)> = left
            .iter()
            .filter(|l| !l.note)
            .map(|l| (l.text.as_str(), l.deleted))
            .collect();
        assert_eq!(deleted, [("a", true), ("b", true), ("c", true), ("d", false)]);
    }

    #[test]
    fn replies_from_args() {
        let mut a = Obj::new();
        a.insert("reply.userName".into(), "Ana".into());
        a.insert("reply.msgBody".into(), r"hi\sthere".into());
        let r = Reply::from_args(&a).expect("a reply");
        assert_eq!((r.user.as_str(), r.text.as_str()), ("Ana", "hi there"));
        assert_eq!(r.strip("@ana yes"), "yes");
        assert_eq!(r.strip("@Ana yes"), "yes");
        assert_eq!(r.strip("@ana"), "");
        assert_eq!(r.strip("@bob yes"), "@bob yes");
        let mut k = Obj::new();
        k.insert("replyTo".into(), "bob".into());
        k.insert("replyToMessage".into(), "[emote:1:KEKW] lol".into());
        assert_eq!(Reply::from_args(&k).expect("a reply").text, "KEKW lol");
        let mut kick_args = Obj::new();
        kick_args.insert("reply.userName".into(), "bob".into());
        kick_args.insert("replyToMessage".into(), "hello".into());
        assert_eq!(Reply::from_args(&kick_args).expect("a reply").text, "hello");
        assert!(Reply::from_args(&Obj::new()).is_none());
    }

    #[test]
    fn history_of_every_platform_is_one_timeline_with_one_divider() {
        let cfg = std::sync::Arc::new(tokio::sync::watch::channel(crate::Config::default()).0);
        let e = Engine::new(cfg, |_| {});
        let line = |platform: &str, id: &str, ts: i64, text: &str| Line {
            platform: platform.into(),
            msg_id: id.into(),
            user: "u".into(),
            text: text.into(),
            ts,
            ..Default::default()
        };
        // Twitch answers first, Kick a moment later, with messages from between Twitch's.
        e.chat_welcome(
            "twitch",
            vec![line("twitch", "t1", 1000, "a"), line("twitch", "t2", 3000, "c")],
        );
        e.chat_welcome(
            "kick",
            vec![line("kick", "k1", 2000, "b"), line("kick", "k2", 4000, "d")],
        );
        let (_, _, lines) = e.chat_sync(999, 0);
        let texts: Vec<&str> = lines.iter().map(|l| l.text.as_str()).collect();
        assert_eq!(texts, ["a", "b", "c", "d", "Live messages below"]);
        assert_eq!(lines.iter().filter(|l| l.welcome).count(), 1);
        // A reconnect makes no second divider and no duplicates.
        e.chat_welcome(
            "kick",
            vec![line("kick", "k2", 4000, "d"), line("kick", "k3", 5000, "e")],
        );
        let (_, _, lines) = e.chat_sync(999, 0);
        let texts: Vec<&str> = lines.iter().map(|l| l.text.as_str()).collect();
        assert_eq!(texts, ["a", "b", "c", "d", "e", "Live messages below"]);
    }

    #[test]
    fn nothing_to_catch_up_on_means_no_divider() {
        let cfg = std::sync::Arc::new(tokio::sync::watch::channel(crate::Config::default()).0);
        let e = Engine::new(cfg, |_| {});
        e.chat_welcome("twitch", Vec::new());
        assert!(e.chat_sync(999, 0).2.is_empty());
    }

    #[test]
    fn people_in_the_history_are_in_the_community_once() {
        let cfg = std::sync::Arc::new(tokio::sync::watch::channel(crate::Config::default()).0);
        let e = Engine::new(cfg, |_| {});
        let line = |id: &str, user: &str| Line {
            platform: "kick".into(),
            msg_id: id.into(),
            user: user.into(),
            user_id: format!("id-{user}"),
            text: "hi".into(),
            ..Default::default()
        };
        e.chat_welcome("kick", vec![line("1", "Ana"), line("2", "Ana"), line("3", "Bo")]);
        let names: Vec<String> = e
            .users()
            .iter()
            .map(|u| u["display"].as_str().unwrap().to_string())
            .collect();
        assert_eq!(names, ["Ana", "Bo"]);
    }

    fn said(e: &Rc<Engine>, platform: &str, text: &str) {
        e.log_chat(&crate::commands::Chat {
            platform: platform.into(),
            user_id: "1".into(),
            user: "Ana".into(),
            msg_id: format!("{platform}-{text}"),
            text: text.into(),
            ..Default::default()
        });
    }

    fn engine_with(limits: crate::ChatLimits) -> Rc<Engine> {
        let mut c = crate::Config::default();
        c.window.chat = limits;
        Engine::new(std::sync::Arc::new(tokio::sync::watch::channel(c).0), |_| {})
    }

    #[test]
    fn the_oldest_lines_go_past_each_platforms_limit_and_the_total() {
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let e = engine_with(crate::ChatLimits {
                per_platform: 10,
                total: 15,
                ..Default::default()
            });
            for n in 0..12 {
                said(&e, "kick", &format!("k{n}"));
            }
            let texts = |p: &str| {
                e.chat_sync(999, 0)
                    .2
                    .into_iter()
                    .filter(|l| l.platform == p)
                    .map(|l| l.text)
                    .collect::<Vec<_>>()
            };
            assert_eq!(texts("kick").len(), 10, "a platform keeps its limit");
            assert_eq!(texts("kick")[0], "k2", "the oldest went");
            for n in 0..12 {
                said(&e, "twitch", &format!("t{n}"));
            }
            // 10 and 10 are 20: 5 over the total go, the oldest of all (Kick's).
            assert_eq!((texts("kick").len(), texts("twitch").len()), (5, 10));
            assert_eq!(texts("kick")[0], "k7");
            assert_eq!(texts("twitch")[0], "t2");
        });
    }

    /// Taking one line out without looking at the whole log twice keeps the same lines as the rule in
    /// `ChatLimits::excess`.
    #[test]
    fn trimming_one_line_keeps_what_the_limits_say() {
        let names = ["twitch", "kick", "youtube", "tiktok"];
        for (per_platform, total) in [(7, 20), (20, 9), (5, 5), (0, 3), (3, 0)] {
            let mut log = Log {
                limits: crate::ChatLimits {
                    save_history: true,
                    per_platform,
                    total,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut kept: Vec<(usize, usize)> = Vec::new();
            let mut roll = 7u32;
            for n in 0..400 {
                roll = roll.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                let platform = ((roll >> 16) % 7).min(3) as usize;
                log.push(Line {
                    platform: names[platform].into(),
                    text: n.to_string(),
                    ..Default::default()
                });
                kept.push((platform, n));
                let gone = log.limits.excess(kept.iter().map(|k| Some(k.0)));
                let mut at = 0;
                kept.retain(|_| {
                    at += 1;
                    !gone.contains(&(at - 1))
                });
                let texts: Vec<_> = log.lines.iter().map(|l| l.text.clone()).collect();
                let want: Vec<_> = kept.iter().map(|k| k.1.to_string()).collect();
                assert_eq!(texts, want, "limits {per_platform}/{total}, line {n}");
            }
            assert_eq!(log.trimmed_total as usize, 400 - kept.len());
        }
    }

    #[test]
    fn the_chatter_silent_the_longest_is_forgotten_first() {
        let mut log = Log::default();
        log.limits.total = 256;
        let args = Obj::new();
        let mut order: Vec<(usize, String)> = Vec::new();
        let mut roll = 3u32;
        for _ in 0..5000 {
            roll = roll.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            let who = ((roll >> 16) as usize % 4, format!("u{}", (roll >> 18) % 150));
            log.record_seen(who.0, &who.1, "n", &args);
            order.retain(|o| *o != who);
            order.push(who);
            if order.len() > 256 {
                order.remove(0);
            }
        }
        assert_eq!(log.users.iter().map(HashMap::len).sum::<usize>(), 256);
        assert!(order.iter().all(|(p, id)| log.users[*p].contains_key(id)));
        assert_eq!(log.user_lru.len(), 256, "one entry for each chatter kept");
    }

    #[test]
    fn turning_history_off_and_on_keeps_its_limits() {
        let off = crate::ChatLimits {
            save_history: false,
            per_platform: 250,
            total: 600,
            ..Default::default()
        }
        .clamped();
        assert_eq!((off.per_platform, off.total), (250, 600));
        let on = crate::ChatLimits {
            save_history: true,
            ..off
        }
        .clamped();
        assert_eq!((on.per_platform, on.total), (250, 600));
        // While it's off nothing is kept, whatever the limits say.
        assert_eq!(off.excess([Some(0), Some(1)].into_iter()), vec![0, 1]);
    }

    #[test]
    fn limits_in_a_file_out_of_range_are_brought_in() {
        let l = crate::ChatLimits {
            save_history: true,
            per_platform: 0,
            total: 5000,
            lifetime: u64::MAX,
            fade_in: u32::MAX,
            fade_out: 0,
        }
        .clamped();
        assert_eq!(
            (l.per_platform, l.total),
            (crate::ChatLimits::LEAST, crate::ChatLimits::MOST)
        );
        assert!(l.lifetime < u64::MAX && l.fade_in <= 3000);
        // Only what differs from the defaults is saved.
        let json = serde_json::to_value(crate::WindowState::default()).unwrap();
        assert!(json.get("chat").is_none());
    }

    #[test]
    fn lines_past_their_lifetime_leave_the_memory() {
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let e = engine_with(crate::ChatLimits {
                lifetime: 300,
                ..Default::default()
            });
            said(&e, "kick", "old");
            let at = e.chat_sync(999, 0).2[0].ts as u64;
            // Not yet, then past it.
            assert_eq!(e.chat_log_mut().age_out(at + 299_000), 0);
            said(&e, "kick", "new");
            assert_eq!(
                e.chat_log_mut().age_out(at + 301_000),
                2,
                "both are older than five minutes by now"
            );
            assert!(e.chat_sync(999, 0).2.is_empty());
            // The sweep itself, when a line is old by the clock.
            let e = engine_with(crate::ChatLimits {
                lifetime: 300,
                ..Default::default()
            });
            said(&e, "kick", "old");
            said(&e, "kick", "fresh");
            e.chat_log_mut().lines[0].ts -= 301_000;
            e.chat_trim();
            let left: Vec<String> = e.chat_sync(999, 0).2.into_iter().map(|l| l.text).collect();
            assert_eq!(left, ["fresh"]);
            // With no lifetime, nothing ages out.
            let e = engine_with(crate::ChatLimits {
                save_history: true,
                ..Default::default()
            });
            said(&e, "kick", "stays");
            assert_eq!(e.chat_log_mut().age_out(u64::MAX / 2), 0);
        });
    }

    #[test]
    fn stream_end_and_chat_connection_are_independent() {
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let e = engine_with(crate::ChatLimits {
                save_history: true,
                ..Default::default()
            });
            e.st.borrow_mut().dev_out = Some(Vec::new());
            for (i, platform) in PLATFORMS.iter().copied().enumerate() {
                said(&e, platform, "hello");
                e.simulate_chat_connection(platform, Some(true));
                e.set_chat_viewers(platform, Some(1234));
                assert_eq!(e.chat_viewers()[i], Some(1234));
                e.chat_stream(platform, false);
                assert_eq!(e.chat_viewers()[i], None);
                assert!(e.chat_stream_ended(platform));
                assert!(e.chat_connected(platform));
                e.simulate_chat_connection(platform, Some(false));
                assert!(!e.chat_connected(platform));
                assert!(e
                    .chat_sync(u64::MAX, 0)
                    .2
                    .iter()
                    .any(|line| line.platform == platform && line.text == "hello"));
                e.chat_stream(platform, true);
                assert!(!e.chat_stream_ended(platform));
                assert!(!e.chat_connected(platform));
                e.chat_stream(platform, false);
                e.chat_forget(platform);
                assert!(!e.chat_stream_ended(platform));
            }
        });
    }

    #[test]
    fn polls_and_pins_clear_on_channel_change_and_stream_end() {
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let e = engine_with(crate::ChatLimits {
                save_history: true,
                ..Default::default()
            });
            e.chat_poll(Poll {
                platform: "youtube".into(),
                id: "yt1".into(),
                title: "YouTube Poll".into(),
                prediction: false,
                choices: vec![("A".into(), 1)],
                ends: None,
                over: None,
            });
            e.chat_poll(Poll {
                platform: "twitch".into(),
                id: "tw1".into(),
                title: "Twitch Poll".into(),
                prediction: false,
                choices: vec![("B".into(), 2)],
                ends: None,
                over: None,
            });
            e.chat_pinned(Pin {
                platform: "youtube".into(),
                msg_id: "m1".into(),
                user: "alice".into(),
                text: "hello".into(),
                by: "".into(),
                until: None,
            });
            e.chat_pinned(Pin {
                platform: "twitch".into(),
                msg_id: "m2".into(),
                user: "bob".into(),
                text: "pinned".into(),
                by: "".into(),
                until: None,
            });

            assert_eq!(e.chat_polls().len(), 2);
            assert_eq!(e.chat_pins().len(), 2);

            // Channel changed for YouTube: forget drops its poll and pin, twitch stays
            e.chat_forget("youtube");
            assert_eq!(e.chat_polls().len(), 1);
            assert_eq!(e.chat_polls()[0].platform, "twitch");
            assert_eq!(e.chat_pins().len(), 1);
            assert_eq!(e.chat_pins()[0].platform, "twitch");

            // Stream ended for Twitch: drops its poll and pin
            e.chat_stream("twitch", false);
            assert!(e.chat_polls().is_empty());
            assert!(e.chat_pins().is_empty());
        });
    }

    #[test]
    fn chat_local_normalizes_kick_native_emotes() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let e = crate::engine::tests::engine(serde_json::json!({"actions": []}));
            e.change(|config| {
                config.window.chat.save_history = true;
                config.kick.broadcaster = Some(crate::kick::KickAccount {
                    user_id: 9999,
                    username: "streamer".into(),
                    token: Default::default(),
                });
            });
            let seq = e.chat_local("kick", "[emote:4055795:GnomeDisco]", false, None).unwrap();
            let line = e.chat_line(seq).unwrap();
            assert_eq!(line.text, "GnomeDisco");
            assert_eq!(line.emotes.len(), 1);
            assert_eq!(line.emotes[0].0, "GnomeDisco");
            assert_eq!(line.emotes[0].1, "https://files.kick.com/emotes/4055795/fullsize");
        });
    }

    #[test]
    fn own_channel_treats_empty_channel_override_as_own() {
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut c = crate::Config::default();
        c.kick.broadcaster = Some(crate::kick::KickAccount {
            user_id: 1,
            username: "Host".into(),
            ..Default::default()
        });
        c.youtube.broadcaster = Some(crate::youtube::YouTubeAccount {
            channel_id: "UCabc".into(),
            name: "Host".into(),
            ..Default::default()
        });
        let (tx, _rx) = tokio::sync::watch::channel(c);
        let cfg = std::sync::Arc::new(tx);
        let e = Engine::new(cfg.clone(), |_| {});
        e.tiktok_bridge.test_account("host_tt", "99");

        // Empty channel fields mean reading our own channel on every platform.
        assert!(e.own_channel("kick"));
        assert!(e.own_channel("youtube"));
        assert!(e.own_channel("tiktok"));
        assert!(e.own_channel("twitch"));

        // Explicit matching override (including @ prefix on TikTok) is still own channel.
        cfg.send_modify(|c| {
            c.kick.channel = " host ".into();
            c.youtube.channel_id = "UCabc".into();
            c.tiktok.channel = "@HOST_TT".into();
        });
        assert!(e.own_channel("kick"));
        assert!(e.own_channel("youtube"));
        assert!(e.own_channel("tiktok"));

        // Different channel override is not own channel.
        cfg.send_modify(|c| {
            c.kick.channel = "other".into();
            c.youtube.channel_id = "UCother".into();
            c.tiktok.channel = "@other".into();
        });
        assert!(!e.own_channel("kick"));
        assert!(!e.own_channel("youtube"));
        assert!(!e.own_channel("tiktok"));
    }

    #[test]
    fn twitch_pin_and_poll_and_age_out_avoid_overflows() {
        // Pre-epoch ends_at must not underflow/panic on cast to u64.
        let pre_epoch = twitch_pin(&serde_json::json!({
            "message_id": "m1",
            "ends_at": "1960-01-01T00:00:00Z"
        }))
        .unwrap();
        assert_eq!(pre_epoch.until, None);

        // Poll::live with over near u64::MAX must not overflow.
        let p = Poll {
            over: Some(u64::MAX - 10),
            ..Default::default()
        };
        assert!(p.live(u64::MAX - 1));

        // age_out with huge lifetime or ts near i64::MAX must not overflow.
        let mut log = Log {
            limits: crate::ChatLimits {
                save_history: true,
                lifetime: u64::MAX,
                ..Default::default()
            },
            ..Default::default()
        };
        log.push(Line {
            platform: "twitch".into(),
            ts: i64::MAX,
            text: "hi".into(),
            ..Default::default()
        });
        assert_eq!(log.age_out(u64::MAX - 1), 0);
    }

    #[test]
    fn kick_emotes_are_kept_once_and_forgotten_with_the_channel_and_local_needs_history() {
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let mut c = crate::Config::default();
            c.kick.broadcaster = Some(crate::kick::KickAccount {
                user_id: 7,
                username: "Host".into(),
                ..Default::default()
            });
            let (tx, _rx) = tokio::sync::watch::channel(c);
            let cfg = std::sync::Arc::new(tx);
            let e = Engine::new(cfg.clone(), |_| {});

            // Said again, an emote is the most recent, not a second one.
            for (name, id) in [("ZKEKW", "1"), ("ZLUL", "2"), ("ZKEKW", "1")] {
                let url = format!("https://files.kick.com/emotes/{id}/fullsize");
                e.chat_log_mut().remember_kick_emote(name, &url);
            }
            assert_eq!(
                e.st.borrow().chat_log.kick_emotes,
                ["[emote:2:ZLUL]", "[emote:1:ZKEKW]"]
            );
            e.chat_forget("kick");
            assert!(e.st.borrow().chat_log.kick_emotes.is_empty());

            // chat_local returns None when save_history is disabled.
            cfg.send_modify(|c| c.window.chat.save_history = false);
            assert_eq!(e.chat_local("kick", "hi", false, None), None);
        });
    }
}

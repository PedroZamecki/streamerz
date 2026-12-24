//! What a trigger or sub-action type depends on, independent of any running service.
//!
//! A type that needs a service (Twitch, OBS, Spotify...) is never disabled for lacking it: the Actions
//! page and MCP show a warning instead. This file only says what each type *needs*; `core::requirements`
//! checks that against the live state.

use crate::types::{name, SUB_ACTION_INFO, TRIGGERS};
use serde_json::{json, Value};

/// A service an automation type can depend on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Service {
    Twitch,
    Kick,
    YouTube,
    TikTok,
    Obs,
    Slobs,
    Spotify,
    Pear,
    StreamElements,
    Streamlabs,
    Kofi,
    Patreon,
    DonorDrive,
    /// An AI agent on this computer that can answer for an action.
    Agent,
}

impl Service {
    /// The id used in MCP output and warning codes.
    pub fn id(self) -> &'static str {
        match self {
            Self::Twitch => "twitch",
            Self::Kick => "kick",
            Self::YouTube => "youtube",
            Self::TikTok => "tiktok",
            Self::Obs => "obs",
            Self::Slobs => "slobs",
            Self::Spotify => "spotify",
            Self::Pear => "pear",
            Self::StreamElements => "streamelements",
            Self::Streamlabs => "streamlabs",
            Self::Kofi => "kofi",
            Self::Patreon => "patreon",
            Self::DonorDrive => "donordrive",
            Self::Agent => "agent",
        }
    }

    /// The name a person knows it by.
    pub fn title(self) -> &'static str {
        match self {
            Self::Twitch => "Twitch",
            Self::Kick => "Kick",
            Self::YouTube => "YouTube",
            Self::TikTok => "TikTok",
            Self::Obs => "OBS Studio",
            Self::Slobs => "Streamlabs Desktop",
            Self::Spotify => "Spotify",
            Self::Pear => "Pear Desktop",
            Self::StreamElements => "StreamElements",
            Self::Streamlabs => "Streamlabs",
            Self::Kofi => "Ko-fi",
            Self::Patreon => "Patreon",
            Self::DonorDrive => "DonorDrive",
            Self::Agent => "Claude Code or Codex",
        }
    }

    /// A chat platform (it has a broadcaster login, a channel and a chat).
    pub fn platform(self) -> bool {
        matches!(self, Self::Twitch | Self::Kick | Self::YouTube | Self::TikTok)
    }
}

/// How much of a service is needed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    /// Only that it is set up: connection events fire as it connects and disconnects.
    Configured,
    /// Up and receiving. A read-only connection is enough (a channel's chat with no login).
    Connected,
    /// Up and logged in with any account: chatting and moderating, which a moderator's or a bot's
    /// account does as well as the channel's own.
    Account,
    /// Up and logged in: it calls the service's API or listens to events that need the account.
    Login,
}

impl Level {
    pub fn id(self) -> &'static str {
        match self {
            Self::Configured => "configured",
            Self::Connected => "connected",
            Self::Account => "account",
            Self::Login => "login",
        }
    }
}

/// Something Twitch only gives an Affiliate or Partner channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Feature {
    Ads,
    Rewards,
    Subscriptions,
    Bits,
    Predictions,
    Charity,
    Polls,
    /// Partner only: an Affiliate can't either.
    StreamDelay,
}

impl Feature {
    pub fn id(self) -> &'static str {
        match self {
            Self::Ads => "ads",
            Self::Rewards => "rewards",
            Self::Subscriptions => "subscriptions",
            Self::Bits => "bits",
            Self::Predictions => "predictions",
            Self::Charity => "charity",
            Self::Polls => "polls",
            Self::StreamDelay => "stream_delay",
        }
    }

    /// Twitch gives it to Partners only, not to Affiliates.
    pub fn partner_only(self) -> bool {
        matches!(self, Self::StreamDelay)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Need {
    /// A service, at a level.
    Service(Service, Level),
    /// Twitch only allows it on an Affiliate or Partner channel.
    TwitchPlan(Feature),
}

/// Whether the stored item is a trigger or a sub-action.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Trigger,
    SubAction,
}

impl Kind {
    pub fn parse(kind: &str) -> Option<Self> {
        match kind {
            "trigger" => Some(Self::Trigger),
            "subaction" => Some(Self::SubAction),
            _ => None,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::Trigger => "trigger",
            Self::SubAction => "subaction",
        }
    }
}

/// Twitch triggers an anonymous chat reader (a channel set, no login) still gets: they come from chat lines.
const TWITCH_CHAT_TRIGGERS: &[u32] = &[120, 124, 133, 135, 157, 472];

/// Twitch triggers only an Affiliate or Partner channel has.
fn twitch_trigger_feature(code: u32) -> Option<Feature> {
    Some(match code {
        // Power-ups are bought with Bits.
        102 | 143 | 480 | 196 | 496 => Feature::Bits,
        103..=106 | 477..=479 => Feature::Subscriptions,
        // Automatic rewards are paid in channel points.
        112..=115 | 171 | 194 => Feature::Rewards,
        128..=132 => Feature::Predictions,
        139 | 186 => Feature::Ads,
        125..=127 | 161 | 473 => Feature::Polls,
        141 | 142 | 146 | 147 => Feature::Charity,
        _ => return None,
    })
}

/// Twitch sub-action categories only an Affiliate or Partner channel has.
fn twitch_category_feature(category: &str) -> Option<Feature> {
    Some(match category {
        "Twitch/Ads" => Feature::Ads,
        "Twitch/Rewards" => Feature::Rewards,
        "Twitch/Subscribers" => Feature::Subscriptions,
        "Twitch/Predictions" => Feature::Predictions,
        "Twitch/Charity" => Feature::Charity,
        "Twitch/Polls" => Feature::Polls,
        _ => return None,
    })
}

/// Events about a connection itself ("Connected", "Authenticated"): they need it set up, not up.
fn connection_event(name: &str) -> bool {
    ["Connected", "Disconnected", "Authenticated"]
        .iter()
        .any(|end| name.ends_with(end))
}

fn platform_service(top: &str) -> Option<Service> {
    Some(match top {
        "Twitch" => Service::Twitch,
        "Kick" => Service::Kick,
        "YouTube" => Service::YouTube,
        "TikTok" => Service::TikTok,
        _ => return None,
    })
}

/// What a sub-action type needs. Types the app can't run (not supported) need nothing: they say so already.
pub fn sub_action(code: u32) -> Vec<Need> {
    if !crate::engine::supported(code) {
        return Vec::new();
    }
    let Ok(at) = SUB_ACTION_INFO.binary_search_by_key(&code, |entry| entry.0) else {
        return Vec::new();
    };
    let category = SUB_ACTION_INFO[at].2;
    let top = category.split('/').next().unwrap_or_default();
    if let Some(service) = platform_service(top) {
        // Groups of users and the sub counter are kept here, not asked of the platform.
        let local = category.ends_with("/User Groups") || category == "Twitch/Sub Counter" || code == 550;
        if local || matches!(code, 35109 | 35110) {
            return Vec::new();
        }
        // The poll on the live is read from the chat, which needs no login; so are TikTok's top
        // gifters, its live's facts and the viewers seen in its chat.
        if matches!(code, 35012 | 99665 | 43002 | 43003 | 99453 | 99454) {
            return vec![Need::Service(service, Level::Connected)];
        }
        // Chatting and moderating need an account, not the channel's own.
        let area = category.split('/').nth(1).unwrap_or_default();
        let level = if matches!(area, "Chat" | "Moderation") {
            Level::Account
        } else {
            Level::Login
        };
        let mut needs = vec![Need::Service(service, level)];
        let feature = match code {
            // The Bits leaderboard and the stream delay sit under Channel.
            99518 => Some(Feature::Bits),
            99521 => Some(Feature::StreamDelay),
            _ => twitch_category_feature(category),
        };
        if let Some(feature) = feature {
            needs.push(Need::TwitchPlan(feature));
        }
        return needs;
    }
    match top {
        "OBS Studio" => vec![Need::Service(Service::Obs, Level::Connected)],
        "Streamlabs Desktop" => vec![Need::Service(Service::Slobs, Level::Connected)],
        _ if (99930..=99932).contains(&code) => vec![],
        _ if code == 99341 => vec![Need::Service(Service::Agent, Level::Configured)],
        _ if category.starts_with("Integrations/Pear Desktop") => vec![Need::Service(Service::Pear, Level::Connected)],
        _ if category.starts_with("Integrations/Spotify") => vec![Need::Service(Service::Spotify, Level::Login)],
        _ => Vec::new(),
    }
}

/// What a trigger type needs. Types that never fire (unavailable) need nothing.
pub fn trigger(code: u32) -> Vec<Need> {
    if !crate::docs::available("trigger", code) {
        return Vec::new();
    }
    let Some(raw) = name(TRIGGERS, code) else {
        return Vec::new();
    };
    let at = |service: Service| {
        let level = if connection_event(raw) {
            Level::Configured
        } else {
            Level::Connected
        };
        vec![Need::Service(service, level)]
    };
    if raw.starts_with("Twitch") {
        let level = if connection_event(raw) {
            Level::Configured
        } else if TWITCH_CHAT_TRIGGERS.contains(&code) || raw.contains("SevenTV") || raw.contains("BetterTTV") {
            Level::Connected
        } else {
            Level::Login
        };
        let mut needs = vec![Need::Service(Service::Twitch, level)];
        if let Some(feature) = twitch_trigger_feature(code) {
            needs.push(Need::TwitchPlan(feature));
        }
        return needs;
    }
    if raw.starts_with("Kick") {
        if code == 35001 {
            return vec![Need::Service(Service::Kick, Level::Account)];
        }
        return at(Service::Kick);
    }
    if raw.starts_with("YouTube") || raw.starts_with("Youtube") {
        // Statistics and new subscribers are asked of YouTube's API, which needs the login.
        if matches!(code, 4012 | 4018) {
            return vec![Need::Service(Service::YouTube, Level::Login)];
        }
        return at(Service::YouTube);
    }
    if raw.starts_with("TikTok") {
        return at(Service::TikTok);
    }
    if raw.starts_with("StreamlabsDesktop") {
        return at(Service::Slobs);
    }
    if raw.starts_with("Obs") {
        return at(Service::Obs);
    }
    if raw.starts_with("Streamlabs") {
        return at(Service::Streamlabs);
    }
    if raw.starts_with("StreamElements") {
        return at(Service::StreamElements);
    }
    if raw.starts_with("Kofi") {
        return vec![Need::Service(Service::Kofi, Level::Configured)];
    }
    if raw.starts_with("Patreon") {
        return vec![Need::Service(Service::Patreon, Level::Configured)];
    }
    if raw.starts_with("DonorDrive") {
        return vec![Need::Service(Service::DonorDrive, Level::Configured)];
    }
    if raw.starts_with("Pear") {
        return at(Service::Pear);
    }
    if raw.starts_with("Spotify") {
        return at(Service::Spotify);
    }
    Vec::new()
}

/// The needs of a stored type.
pub fn of(kind: Kind, code: u32) -> Vec<Need> {
    match kind {
        Kind::Trigger => trigger(code),
        Kind::SubAction => sub_action(code),
    }
}

/// `needs` as `describe` and MCP show it: what service, how much of it, in plain words.
pub fn needs_json(needs: &[Need]) -> Vec<Value> {
    needs
        .iter()
        .map(|need| match need {
            Need::Service(service, level) => {
                json!({"service": service.id(), "name": service.title(), "level": level.id()})
            }
            Need::TwitchPlan(feature) => {
                let level = if feature.partner_only() {
                    "partner"
                } else {
                    "affiliate_or_partner"
                };
                json!({"service": "twitch", "name": "Twitch", "level": level, "feature": feature.id()})
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn service(needs: &[Need], wanted: Service) -> Option<Level> {
        needs.iter().find_map(|need| match need {
            Need::Service(service, level) if *service == wanted => Some(*level),
            _ => None,
        })
    }

    #[test]
    fn asking_an_ai_needs_an_agent_and_reading_chat_nothing() {
        assert_eq!(service(&sub_action(99341), Service::Agent), Some(Level::Configured));
        assert!(sub_action(99340).is_empty() && sub_action(99342).is_empty());
    }

    #[test]
    fn running_ads_needs_a_working_twitch_login_and_an_ad_capable_channel() {
        let needs = sub_action(19);
        assert_eq!(service(&needs, Service::Twitch), Some(Level::Login));
        assert!(needs.contains(&Need::TwitchPlan(Feature::Ads)));
    }

    /// Sending to TikTok's chat as a viewer or a moderator works: only the owner's things say otherwise.
    #[test]
    fn chatting_and_moderating_need_an_account_not_the_owners() {
        assert_eq!(service(&sub_action(43001), Service::TikTok), Some(Level::Account));
        assert_eq!(service(&sub_action(43011), Service::TikTok), Some(Level::Account));
        assert_eq!(service(&sub_action(35001), Service::Kick), Some(Level::Account));
        assert_eq!(service(&sub_action(43010), Service::TikTok), Some(Level::Login));
        // What Streamerz counts from the chat it reads needs no account at all.
        for code in [43002, 43003, 99453, 99454] {
            assert_eq!(
                service(&sub_action(code), Service::TikTok),
                Some(Level::Connected),
                "{code}"
            );
        }
        assert_eq!(service(&sub_action(19), Service::Twitch), Some(Level::Login));
    }

    #[test]
    fn a_plain_twitch_api_call_needs_a_login_but_no_plan() {
        let needs = sub_action(15);
        assert_eq!(service(&needs, Service::Twitch), Some(Level::Login));
        assert!(!needs.iter().any(|need| matches!(need, Need::TwitchPlan(_))));
        assert_eq!(service(&sub_action(22), Service::Twitch), Some(Level::Login));
    }

    #[test]
    fn what_twitch_gives_only_monetized_channels_is_marked() {
        for (code, feature) in [
            (200, Feature::Rewards),
            (508, Feature::Subscriptions),
            (568, Feature::Predictions),
            (25, Feature::Charity),
            (555, Feature::Ads),
            (561, Feature::Polls),
            (99518, Feature::Bits),
            (99521, Feature::StreamDelay),
        ] {
            assert!(
                sub_action(code).contains(&Need::TwitchPlan(feature)),
                "sub-action {code}"
            );
        }
        for (code, feature) in [
            (102, Feature::Bits),
            (103, Feature::Subscriptions),
            (112, Feature::Rewards),
            (194, Feature::Rewards),
            (196, Feature::Bits),
            (496, Feature::Bits),
            (128, Feature::Predictions),
            (139, Feature::Ads),
            (141, Feature::Charity),
            (125, Feature::Polls),
            (473, Feature::Polls),
        ] {
            assert!(trigger(code).contains(&Need::TwitchPlan(feature)), "trigger {code}");
        }
        // Following, raiding and chatting are for every channel.
        for code in [101, 107, 133] {
            assert!(
                !trigger(code).iter().any(|need| matches!(need, Need::TwitchPlan(_))),
                "trigger {code}"
            );
        }
    }

    #[test]
    fn chat_triggers_work_with_a_read_only_connection_and_events_need_the_login() {
        assert_eq!(service(&trigger(133), Service::Twitch), Some(Level::Connected));
        assert_eq!(service(&trigger(101), Service::Twitch), Some(Level::Login));
        assert_eq!(service(&trigger(35010), Service::Kick), Some(Level::Connected));
        assert_eq!(service(&trigger(4003), Service::YouTube), Some(Level::Connected));
        // Statistics and new subscribers are read through YouTube's API.
        assert_eq!(service(&trigger(4012), Service::YouTube), Some(Level::Login));
        assert_eq!(service(&trigger(4018), Service::YouTube), Some(Level::Login));
        assert_eq!(service(&trigger(41001), Service::TikTok), Some(Level::Connected));
    }

    #[test]
    fn connection_events_only_need_the_service_set_up() {
        assert_eq!(service(&trigger(14001), Service::Obs), Some(Level::Configured));
        assert_eq!(service(&trigger(14004), Service::Obs), Some(Level::Connected));
        assert_eq!(service(&trigger(22002), Service::Slobs), Some(Level::Configured));
        assert_eq!(service(&trigger(41008), Service::TikTok), Some(Level::Configured));
        assert_eq!(
            service(&trigger(1203), Service::StreamElements),
            Some(Level::Configured)
        );
    }

    #[test]
    fn stream_apps_donations_and_spotify_are_mapped() {
        assert_eq!(service(&sub_action(30), Service::Obs), Some(Level::Connected));
        assert_eq!(service(&sub_action(401), Service::Slobs), Some(Level::Connected));
        assert_eq!(service(&sub_action(99840), Service::Spotify), Some(Level::Login));
        assert_eq!(service(&trigger(201), Service::Streamlabs), Some(Level::Connected));
        assert_eq!(service(&trigger(1201), Service::StreamElements), Some(Level::Connected));
        assert_eq!(service(&trigger(7001), Service::Kofi), Some(Level::Configured));
        assert_eq!(service(&trigger(8003), Service::Patreon), Some(Level::Configured));
        assert_eq!(service(&trigger(3001), Service::DonorDrive), Some(Level::Configured));
        assert_eq!(service(&trigger(99809), Service::Spotify), Some(Level::Connected));
    }

    #[test]
    fn nothing_that_runs_here_alone_needs_a_service() {
        // Logic, files, globals, groups of users and the sub counter are local.
        for code in [10001, 120, 121, 1001, 1009, 99901, 553, 551, 550] {
            assert!(sub_action(code).is_empty(), "sub-action {code}");
        }
        for code in [401, 701, 709] {
            assert!(trigger(code).is_empty(), "trigger {code}");
        }
    }

    #[test]
    fn types_that_never_run_need_nothing() {
        // Speaker.bot's sub-actions aren't supported, so a missing service isn't why they don't work.
        assert!(!crate::engine::supported(601));
        assert!(sub_action(601).is_empty());
        assert!(sub_action(u32::MAX).is_empty());
        assert!(trigger(u32::MAX).is_empty());
    }

    #[test]
    fn every_supported_service_sub_action_needs_its_service() {
        for &(code, _, category, _) in SUB_ACTION_INFO {
            if !crate::engine::supported(code) {
                continue;
            }
            let top = category.split('/').next().unwrap_or_default();
            // The Pear Desktop requests' switches change the template's group, not Pear Desktop.
            let local = category.ends_with("/User Groups")
                || category == "Twitch/Sub Counter"
                || matches!(code, 550 | 35109 | 35110)
                || (99930..=99932).contains(&code);
            let wanted = matches!(
                top,
                "Twitch" | "Kick" | "YouTube" | "TikTok" | "OBS Studio" | "Streamlabs Desktop"
            ) || category.starts_with("Integrations/Spotify")
                || category.starts_with("Integrations/Pear Desktop")
                || code == 99341;
            assert_eq!(!sub_action(code).is_empty(), wanted && !local, "{code} {category}");
        }
    }

    #[test]
    fn needs_read_as_json() {
        let json = needs_json(&sub_action(19));
        assert_eq!(json[0]["service"], "twitch");
        assert_eq!(json[0]["level"], "login");
        assert_eq!(json[1]["level"], "affiliate_or_partner");
        assert_eq!(json[1]["feature"], "ads");
    }
}

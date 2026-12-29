//! Automation names and descriptions, independent of the frontend toolkit.

use crate::types::{SUB_ACTION_INFO, TRIGGERS};

#[derive(Clone, Debug)]
pub struct PickItem {
    pub id: usize,
    pub title: String,
    pub category: String,
    pub description: String,
}

/// Split PascalCase into words.
pub fn split_pascal(s: &str) -> String {
    let mut out = String::new();
    let mut prev_is_lower = false;
    for c in s.chars() {
        if c.is_uppercase() && prev_is_lower {
            out.push(' ');
        }
        out.push(c);
        prev_is_lower = c.is_lowercase();
    }
    out
}

/// Clean human-readable title for a trigger.
pub fn trigger_clean_title(name: &str) -> String {
    match name {
        "StreamerbotStarted" => return "Streamerz Started".to_string(),
        "StreamerbotExiting" => return "Streamerz Exiting".to_string(),
        _ => {}
    }
    let stripped = name
        .strip_prefix("ElgatoCameraHubWebcam")
        .or_else(|| name.strip_prefix("ElgatoCameraHubPrompter"))
        .or_else(|| name.strip_prefix("ElgatoCameraHub"))
        .or_else(|| name.strip_prefix("ElgatoWaveLink"))
        .or_else(|| name.strip_prefix("ElgatoStreamDeck"))
        .or_else(|| name.strip_prefix("StreamDeck"))
        .or_else(|| name.strip_prefix("Spotify"))
        .or_else(|| name.strip_prefix("MeldStudio"))
        .or_else(|| name.strip_prefix("VoiceMod"))
        .or_else(|| name.strip_prefix("SpeakerBot"))
        .or_else(|| name.strip_prefix("TwitchSharedChat"))
        .or_else(|| name.strip_prefix("Twitch"))
        .or_else(|| name.strip_prefix("YouTube"))
        .or_else(|| name.strip_prefix("Youtube"))
        .or_else(|| name.strip_prefix("Kick"))
        .or_else(|| name.strip_prefix("TikTok"))
        .or_else(|| name.strip_prefix("Obs"))
        .or_else(|| name.strip_prefix("Slobs"))
        .or_else(|| name.strip_prefix("StreamlabsDesktop"))
        .or_else(|| name.strip_prefix("Streamlabs"))
        .or_else(|| name.strip_prefix("StreamElements"))
        .or_else(|| name.strip_prefix("StreamerBotRemoteInstance"))
        .or_else(|| name.strip_prefix("RemoteInstance"))
        .or_else(|| name.strip_prefix("CrossPlatform"))
        .or_else(|| name.strip_prefix("VTubeStudio"))
        .or_else(|| name.strip_prefix("CrowdControl"))
        .or_else(|| name.strip_prefix("Throwing"))
        .or_else(|| name.strip_prefix("Pulsoid"))
        .or_else(|| name.strip_prefix("HypeRate"))
        .or_else(|| name.strip_prefix("FileWatcher"))
        .or_else(|| name.strip_prefix("FileTail"))
        .or_else(|| name.strip_prefix("Process"))
        .or_else(|| name.strip_prefix("WebsocketClient"))
        .or_else(|| name.strip_prefix("WebsocketCustom"))
        .or_else(|| name.strip_prefix("System"))
        .unwrap_or(name);

    let clean = split_pascal(if stripped.is_empty() { name } else { stripped });
    if clean.is_empty() {
        split_pascal(name)
    } else {
        clean
    }
}

/// Categorize triggers into Category / Submenu / Group hierarchy.
pub fn trigger_categorize(name: &str) -> String {
    // Elgato
    if let Some(rest) = name
        .strip_prefix("ElgatoCameraHub")
        .or_else(|| name.strip_prefix("CameraHub"))
    {
        if rest.contains("Prompter") {
            if rest.contains("Bright")
                || rest.contains("Font")
                || rest.contains("Color")
                || rest.contains("Margin")
                || rest.contains("LineSpacing")
                || rest.contains("Opacity")
                || rest.contains("Background")
            {
                "Elgato/Camera Hub/Prompter - Display".into()
            } else {
                "Elgato/Camera Hub/Prompter - Script & Controls".into()
            }
        } else if rest.contains("Exposure")
            || rest.contains("Shutter")
            || rest.contains("ISO")
            || rest.contains("Focus")
        {
            "Elgato/Camera Hub/Webcam - Exposure & Focus".into()
        } else if rest.contains("Zoom")
            || rest.contains("White")
            || rest.contains("Bright")
            || rest.contains("Contrast")
            || rest.contains("Saturation")
            || rest.contains("Sharpness")
            || rest.contains("Noise")
            || rest.contains("AntiFlicker")
        {
            "Elgato/Camera Hub/Webcam - Image & Color".into()
        } else if rest.contains("Webcam")
            || rest.contains("Tilt")
            || rest.contains("Lens")
            || rest.contains("Pan")
            || rest.contains("Flash")
            || rest.contains("Mirror")
            || rest.contains("Flip")
            || rest.contains("Orientation")
        {
            "Elgato/Camera Hub/Webcam - Device & Lens".into()
        } else {
            "Elgato/Camera Hub/Connection & Status".into()
        }
    } else if let Some(rest) = name
        .strip_prefix("ElgatoWaveLink")
        .or_else(|| name.strip_prefix("WaveLink"))
    {
        if rest.contains("Microphone") {
            "Elgato/Wave Link/Microphone".into()
        } else if rest.contains("Filter") {
            "Elgato/Wave Link/Filters".into()
        } else if rest.contains("Output") {
            "Elgato/Wave Link/Outputs".into()
        } else if rest.contains("Input") {
            "Elgato/Wave Link/Inputs".into()
        } else {
            "Elgato/Wave Link/Connection".into()
        }
    } else if name.starts_with("StreamDeck") || name.starts_with("ElgatoStreamDeck") {
        "Elgato/Stream Deck".into()
    }
    // Twitch
    else if let Some(rest) = name.strip_prefix("Twitch") {
        twitch_category(rest).into()
    }
    // OBS Studio
    else if let Some(rest) = name.strip_prefix("Obs") {
        if crate::core::face::TRIGGERS.iter().any(|t| t.3 == name) {
            "OBS Studio/Face Filters".into()
        } else if rest.contains("Scene") {
            "OBS Studio/Scenes & Sources".into()
        } else if rest.contains("Streaming") || rest.contains("Recording") {
            "OBS Studio/Streaming & Recording".into()
        } else if rest.contains("Connected") || rest.contains("Disconnected") {
            "OBS Studio/Connection".into()
        } else {
            "OBS Studio/Events".into()
        }
    }
    // Streamlabs Desktop
    else if let Some(rest) = name
        .strip_prefix("Slobs")
        .or_else(|| name.strip_prefix("StreamlabsDesktop"))
    {
        if rest.contains("Scene") {
            "Streamlabs Desktop/Scenes & Sources".into()
        } else if rest.contains("Streaming") || rest.contains("Recording") {
            "Streamlabs Desktop/Streaming & Recording".into()
        } else {
            "Streamlabs Desktop/Connection".into()
        }
    }
    // Kick
    else if let Some(rest) = name.strip_prefix("Kick") {
        if rest.contains("Chat") || rest.contains("FirstWord") || rest.contains("Mode") || rest.contains("inned") {
            "Kick/Chat".into()
        } else if rest.contains("Sub") || rest.contains("Resub") {
            "Kick/Subscriptions".into()
        } else if rest.contains("Ban") || rest.contains("TimedOut") || rest.contains("Deleted") {
            "Kick/Moderation".into()
        } else if rest.contains("Reward") {
            "Kick/Rewards".into()
        } else if rest.contains("Emote") {
            "Kick/Emotes".into()
        } else {
            "Kick/Channel & Stream".into()
        }
    }
    // TikTok
    else if let Some(rest) = name.strip_prefix("TikTok") {
        if rest.contains("Chat") || rest.contains("Pin") || rest.contains("inned") || rest.contains("Deleted") {
            "TikTok/Chat".into()
        } else if rest.contains("Gift") {
            "TikTok/Gifts & Coins".into()
        } else if rest.contains("Connected") || rest.contains("Disconnected") {
            "TikTok/Connection".into()
        } else if rest.contains("Stream") || rest.contains("Viewer") {
            "TikTok/Stream".into()
        } else {
            "TikTok/Community".into()
        }
    }
    // YouTube
    else if let Some(rest) = name.strip_prefix("YouTube").or_else(|| name.strip_prefix("Youtube")) {
        if rest.contains("Message") || rest.contains("Super") || rest.contains("Jewel") || rest.contains("FirstWord") {
            "YouTube/Chat & Super Chats".into()
        } else if rest.contains("Broadcast") {
            "YouTube/Broadcast".into()
        } else if rest.contains("Member") || rest.contains("Sponsor") {
            "YouTube/Memberships".into()
        } else if rest.contains("Ban") || rest.contains("Timedout") {
            "YouTube/Moderation".into()
        } else if rest.contains("Emote") || rest.contains("Poll") {
            "YouTube/Community".into()
        } else {
            "YouTube/Channel & Statistics".into()
        }
    }
    // File & Process
    else if name.starts_with("FileWatcher") {
        "File & Process/File Watcher".into()
    } else if name.starts_with("FileTail") {
        "File & Process/File Tail".into()
    } else if name.starts_with("Process") {
        "File & Process/Process Monitor".into()
    }
    // Inputs & MIDI
    else if name.starts_with("Midi") {
        "Inputs & MIDI/MIDI Controller".into()
    } else if name.starts_with("Key") || name.starts_with("Mouse") || name.starts_with("Input") {
        "Inputs & MIDI/Hotkeys & Mouse".into()
    }
    // Integrations
    else if name.starts_with("Pear") {
        "Integrations/Pear Desktop".into()
    } else if let Some(rest) = name.strip_prefix("Spotify") {
        if rest.contains("Connected")
            || rest.contains("Disconnected")
            || rest.contains("Error")
            || rest == "LoginExpired"
        {
            "Integrations/Spotify/Connection".into()
        } else if rest == "SongLiked" || rest == "PlaylistChanged" {
            "Integrations/Spotify/Library".into()
        } else if rest.starts_with("Song") || rest.starts_with("Vote") {
            "Integrations/Spotify/Song Requests".into()
        } else {
            "Integrations/Spotify/Playback".into()
        }
    } else if name.starts_with("VoiceMod") {
        "Integrations/VoiceMod".into()
    } else if name.starts_with("SpeakerBot") {
        "Integrations/Speaker.bot".into()
    } else if let Some(rest) = name.strip_prefix("MeldStudio") {
        if rest.contains("Stream") || rest.contains("Record") {
            "Integrations/Meld Studio/Streaming & Recording".into()
        } else {
            "Integrations/Meld Studio/Scenes & Audio".into()
        }
    } else if name.starts_with("Pulsoid") {
        "Integrations/Pulsoid".into()
    } else if name.starts_with("HypeRate") {
        "Integrations/HypeRate".into()
    } else if name.starts_with("VTubeStudio") {
        "Integrations/VTube Studio".into()
    } else if name.starts_with("CrowdControl") {
        "Integrations/Crowd Control".into()
    } else if name.starts_with("Throwing") {
        "Integrations/Throwing System".into()
    }
    // Donations & Shops
    else if name.starts_with("Kofi") || name.starts_with("KoFi") {
        "Donations & Shops/Ko-fi".into()
    } else if name.starts_with("StreamElements") {
        "Donations & Shops/StreamElements".into()
    } else if name.starts_with("Streamlabs") {
        "Donations & Shops/Streamlabs".into()
    } else if name.starts_with("Patreon") {
        "Donations & Shops/Patreon".into()
    } else if name.starts_with("Fourthwall") {
        "Donations & Shops/Fourthwall".into()
    } else if name.starts_with("Throne") {
        "Donations & Shops/Throne".into()
    } else if name.starts_with("Shopify") {
        "Donations & Shops/Shopify".into()
    } else if name.starts_with("StreamLoots") || name.starts_with("Streamloots") {
        "Donations & Shops/Streamloots".into()
    } else if name.starts_with("Tipeee")
        || name.starts_with("Treat")
        || name.starts_with("Donor")
        || name.starts_with("Pally")
    {
        "Donations & Shops/Other Services".into()
    }
    // Servers & Remote
    else if name.starts_with("WebsocketClient") {
        "Servers & Remote/WebSocket Client".into()
    } else if name.starts_with("WebsocketCustom") {
        "Servers & Remote/Custom WebSocket Server".into()
    } else if name.starts_with("RemoteInstance") || name.starts_with("StreamerBotRemoteInstance") {
        "Servers & Remote/Remote Instances".into()
    } else if name.contains("Webook") || name.contains("Webhook") {
        "Servers & Remote/Custom Webhooks".into()
    }
    // Core & System
    else if name.starts_with("CrossPlatform") {
        "Core/Moderation".into()
    } else if name.starts_with("ChatWindow") {
        "Core/Chat Window".into()
    } else if name.starts_with("Command") {
        "Core/Commands".into()
    } else if name.starts_with("Timed") || name.contains("Timer") {
        "Core/Timers".into()
    } else if name.starts_with("Global") || name.starts_with("UserGlobal") {
        "Core/Globals".into()
    } else if name.starts_with("Group") {
        "Core/User Groups".into()
    } else if name.starts_with("Quote") {
        "Core/Quotes".into()
    } else if name == "SoundStarted" || name == "SoundEnded" || name == "SoundDeviceChanged" {
        "Core/Sounds".into()
    } else if name == "SpeechStarted" || name == "SpeechEnded" {
        "Core/Voices".into()
    } else if name == "ChatGathered" {
        "Core/AI".into()
    } else if matches!(name, "OverlayControlChanged" | "FloatingChatChanged") {
        "Core/Overlays".into()
    } else if name.contains("Custom")
        || name.starts_with("RawAction")
        || name.starts_with("RawSubAction")
        || name == "Test"
    {
        "Core/Custom & Scripting".into()
    } else if name.contains("Clipboard") {
        "Core/System & Clipboard".into()
    } else if name.starts_with("Application") || name.starts_with("Streamerbot") || name.contains("Toast") {
        "Core/Application Lifecycle".into()
    } else {
        "Core/Other".into()
    }
}

/// Where a Twitch trigger goes, from its name without "Twitch" (the groups of Streamer.bot's docs).
/// The order matters: "ChatEmoteModeOn" is a chat mode, not an emote; "SevenTVEmoteAdded" is not an ad.
fn twitch_category(rest: &str) -> &'static str {
    let has = |words: &[&str]| words.iter().any(|w| rest.contains(w));
    if let Some(shared) = rest.strip_prefix("SharedChat").or_else(|| rest.strip_prefix("Shared")) {
        let has = |words: &[&str]| words.iter().any(|w| shared.contains(w));
        return if has(&["Session"]) {
            "Twitch/Shared Chat/Sessions"
        } else if has(&["Sub", "Resub", "PayItForward", "Upgrade"]) {
            "Twitch/Shared Chat/Subscriptions"
        } else if has(&["Banned", "Unbanned", "Timedout", "Untimedout", "Deleted"]) {
            "Twitch/Shared Chat/Moderation"
        } else {
            "Twitch/Shared Chat/Messages & Announcements"
        };
    }
    if has(&["Connected", "Disconnected", "Authenticated"]) {
        "Twitch/Connections"
    } else if rest.starts_with("Chat") && rest.contains("Mode") {
        "Twitch/Chat/Messages & Modes"
    } else if has(&["Emote"]) {
        "Twitch/Channel/Emotes & Badges"
    } else if has(&["Reward", "PowerUp", "Point"]) {
        "Twitch/Rewards & Points"
    } else if has(&["Cheer", "Bits", "Coin", "HypeChat"]) {
        "Twitch/Chat/Bits & Cheers"
    } else if has(&["Whisper", "Announcement", "FirstWord", "Modiversary"]) {
        "Twitch/Chat/Special Messages"
    } else if matches!(rest, "ChatMessageDeleted" | "ChatCleared") {
        "Twitch/Moderation/Chat Messages"
    } else if rest == "ChatMessage" {
        "Twitch/Chat/Messages & Modes"
    } else if has(&["Gift", "PayItForward", "PrimePaidUpgrade"]) {
        "Twitch/Subscriptions/Gift Subscriptions"
    } else if has(&["Sub"]) {
        "Twitch/Subscriptions/Channel Subscriptions"
    } else if has(&["Banned", "Unban", "TimedOut", "UntimedOut"]) {
        "Twitch/Moderation/Bans & Timeouts"
    } else if has(&["AutoMod", "Shield", "Warn", "Suspicious", "Terms"]) {
        "Twitch/Moderation/Automod & Safety"
    } else if has(&["Moderator", "Vip", "Shoutout"]) {
        "Twitch/Moderation/Roles & Shoutouts"
    } else if has(&["HypeTrain", "Raid"]) {
        "Twitch/Community/Hype Train & Raids"
    } else if has(&["Charity", "Goal"]) {
        "Twitch/Community/Charity & Goals"
    } else if rest.starts_with("Ad") || rest.ends_with("Ad") || has(&["Pyramid", "Streak"]) {
        "Twitch/Community/Ads & Milestones"
    } else if has(&["Poll", "Prediction"]) {
        "Twitch/Polls & Predictions"
    } else if has(&["GuestStar"]) {
        "Twitch/Guest Star"
    } else {
        "Twitch/Channel/Follow & Stream"
    }
}

/// Helpful description of what a trigger does and when it fires.
pub fn trigger_description(code: u32, _raw_name: &str, title: &str, category: &str) -> String {
    let mut text = trigger_summary(code, _raw_name, title, category);
    if let Some(limit) = super::limits::note(super::requirements::Kind::Trigger, code) {
        if !text.is_empty() {
            text.push(' ');
        }
        text.push_str(limit);
    }
    text
}

fn trigger_summary(code: u32, _raw_name: &str, title: &str, category: &str) -> String {
    if matches!(code, 35026 | 35027) {
        return String::new();
    }
    if code == crate::kick::T_KICK_FOLLOW {
        return crate::i18n::tr("automation.kick_follow_description").into();
    }
    if let Some(text) = crate::docs::summary("trigger", code) {
        return text;
    }
    match code {
        1 => "Fires when triggered programmatically via ExecuteCodeTrigger or external API calls.".into(),
        101 => "Fires when a new viewer follows the channel on Twitch.".into(),
        102 => "Fires when Bits are cheered in Twitch chat.".into(),
        103 => "Fires when a user purchases a new channel subscription on Twitch.".into(),
        104 => "Fires when a user renews their subscription (resubscribes) on Twitch.".into(),
        105 => "Fires when a subscription is gifted to another viewer on Twitch.".into(),
        106 => "Fires when multiple gift subscriptions (a gift bomb) are given at once on Twitch.".into(),
        107 => "Fires when the channel receives an incoming Twitch raid.".into(),
        108 => "Fires when a Twitch Hype Train begins.".into(),
        109 => "Fires when a Twitch Hype Train progresses with new contributions.".into(),
        110 => "Fires when a Twitch Hype Train reaches a new level.".into(),
        111 => "Fires when a Twitch Hype Train concludes.".into(),
        112 => "Fires when a viewer redeems a custom Channel Points reward on Twitch.".into(),
        118 => "Fires when channel title, game category, or stream details are updated on Twitch.".into(),
        119 => "Fires when a private whisper message is received on Twitch.".into(),
        120 => "Fires the very first time a user chats in the current stream session.".into(),
        125 => "Fires when a new Twitch poll is created.".into(),
        127 => "Fires when a Twitch poll completes and final results are calculated.".into(),
        128 => "Fires when a new Twitch prediction is created.".into(),
        130 => "Fires when a Twitch prediction completes and payouts are determined.".into(),
        133 => "Fires on every standard chat message posted in Twitch chat.".into(),
        136 => "Fires when a user is timed out in Twitch chat.".into(),
        137 => "Fires when a user is permanently banned from Twitch chat.".into(),
        138 => "Fires when a chat announcement is sent in Twitch chat.".into(),
        139 => "Fires when an ad break runs on Twitch.".into(),
        144 => "Fires when a shoutout is created for another streamer on Twitch.".into(),
        154 => "Fires when the Twitch channel broadcast goes live.".into(),
        155 => "Fires when the Twitch channel broadcast ends.".into(),
        164 => "Fires periodically when Twitch live viewer count is updated.".into(),
        170 => "Fires when a viewer sends a highlighted Hype Chat message.".into(),
        401 => "Fires when a configured chat command is triggered by a user.".into(),
        402 => "Fires when a command execution is prevented due to an active cooldown.".into(),
        501 => "Fires when a watched file on disk is modified.".into(),
        502 => "Fires when a new file is created in a watched directory folder.".into(),
        503 => "Fires when an existing file is deleted from a watched directory folder.".into(),
        504 => "Fires when a file in a watched directory folder is renamed.".into(),
        511 => "Fires when new lines are appended to a monitored tail log file.".into(),
        601 => "Fires when a new quote is added to the channel quote database.".into(),
        602 => "Fires when an existing quote is retrieved or displayed.".into(),
        701 => "Fires periodically based on an interval configured in the Timers tab.".into(),
        703 => "Fires when an external application or process starts running.".into(),
        704 => "Fires when an external application or process terminates.".into(),
        705 => "Fires on multi-platform chat window actions.".into(),
        706 => "Fires when Streamerz starts up and completes initialization.".into(),
        707 => "Fires when Streamerz is shutting down.".into(),
        5001 => "Fires on each new heart rate reading from Pulsoid. Set heartRate for the BPM.".into(),
        6001 => "Fires on each new heart rate reading from HypeRate (about once a second while it broadcasts). \
Set heartRate for the BPM."
            .into(),
        6002 => "Fires when HypeRate creates a clip on your Twitch channel by itself (its own clip feature, \
not one you made). clipUrl holds the clip's address."
            .into(),
        14001 => "Fires when obs-websocket connection to OBS Studio is established.".into(),
        14002 => "Fires when obs-websocket connection to OBS Studio is disconnected.".into(),
        14004 => "Fires when the active program scene in OBS Studio changes.".into(),
        14005 => "Fires when OBS Studio begins live streaming.".into(),
        14006 => "Fires when OBS Studio stops live streaming.".into(),
        14007 => "Fires when OBS Studio begins video recording.".into(),
        14008 => "Fires when OBS Studio stops video recording.".into(),
        15001 => "Fires when an incoming MIDI message (note or CC) is received from a device.".into(),
        16001 => "Fires when its key combination is pressed, whichever program has focus. Record the shortcut \
            or pick it from the list. On Wayland the desktop may ask you to allow it."
            .into(),
        16002 => "Fires on a mouse click anywhere (mouse.button: 1 left, 2 right, 3 middle, 4 back, \
            5 forward). On Wayland, allow mouse access once in the trigger."
            .into(),
        17001 => "Fires when a Stream Deck key or dial action is triggered.".into(),
        21001..=21020 => format!("Fires on Elgato Wave Link audio event: {title}."),
        21301..=21390 => format!("Fires on Elgato Camera Hub webcam event: {title}."),
        21401..=21426 => format!("Fires on Elgato Camera Hub prompter event: {title}."),
        21501..=21502 => "Fires when Stream Deck MCP server connects or disconnects.".into(),
        23001..=23002 => "Fires on Speaker.bot text-to-speech connection status changes.".into(),
        29001..=29004 => format!("Fires on Streamer.bot remote instance event: {title}."),
        30001..=30004 => format!("Fires on VoiceMod voice changer event: {title}."),
        33001..=33012 => format!("Fires on Meld Studio streaming and broadcast event: {title}."),
        35010 => "Fires on every chat message in the Kick chat.".into(),
        35014 => "Fires when someone subscribes on Kick.".into(),
        4003 => "Fires on every message in the YouTube live chat.".into(),
        4006 => "Fires when a Super Chat comes in on YouTube.".into(),
        4007 => "Fires when a Super Sticker comes in on YouTube.".into(),
        41001 => "Fires on every standard chat message posted in TikTok Live chat.".into(),
        41002 => "Fires when a gift (or gift combo streak) is received on TikTok Live.".into(),
        41003 => "Fires when likes / screen taps are received on TikTok Live.".into(),
        41004 => "Fires when a viewer follows the streamer on TikTok.".into(),
        41005 => "Fires when a viewer shares the TikTok live stream.".into(),
        41006 => "Fires when a viewer subscribes to the TikTok channel.".into(),
        41007 => "Fires when a viewer joins the TikTok live stream.".into(),
        41008 => "Fires when connected to the TikTok channel's live.".into(),
        41009 => "Fires when the TikTok live ends or the connection drops.".into(),
        41010 => "Fires when the TikTok live's viewer count changes (with the top viewers by coins).".into(),
        41011 => "Fires when a new TikTok live is found (the first connection to its room).".into(),
        41012 => "Fires when the TikTok live ends, with its viewers, likes and coins.".into(),
        41013 => "Fires when a chat comment is pinned or unpinned on TikTok Live.".into(),
        42001 => "Fires when the system clipboard content changes.".into(),
        _ => {
            // The service: "HypeRate" in "Integrations/HypeRate", "Twitch" in "Twitch/Channel/Emotes".
            let parts: Vec<&str> = category.split('/').collect();
            let service = match parts[0] {
                "Integrations" | "Donations & Shops" | "Servers & Remote" => parts.get(1).copied().unwrap_or(parts[0]),
                top => top,
            };
            let path = category.replace('/', " > ");
            match title {
                "Connected" => format!("Fires when Streamerz connects to {service}."),
                "Disconnected" => format!("Fires when the connection to {service} is closed or lost."),
                _ => format!("Fires when {service} reports \"{title}\" ({path})."),
            }
        }
    }
}

/// Description of what a sub-action does.
pub fn sub_action_description(code: u32, name: &str, category: &str) -> String {
    let mut text = sub_action_summary(code, name, category);
    if let Some(limit) = super::limits::note(super::requirements::Kind::SubAction, code) {
        if !text.is_empty() {
            text.push(' ');
        }
        text.push_str(limit);
    }
    text
}

fn sub_action_summary(code: u32, name: &str, category: &str) -> String {
    if let Some(text) = crate::docs::summary("subaction", code) {
        return text;
    }
    let said = match code {
        1 => "Plays a sound file.",
        3 => "Writes or appends text to a file.",
        5 => "Puts a random line of a text file in a variable.",
        6 => "Runs a program with arguments.",
        7 => "Plays a random sound from a folder.",
        8 => "Turns a timer on, off, or toggles it.",
        10 | 35001 => "Sends a message to the chat, as the bot or the broadcaster.",
        43001 => "Sends a message to the TikTok LIVE chat, as the account logged in to the browser with the Streamerz for TikTok extension. Messages wait their turn: one every 2 seconds at most, unless Accounts, TikTok, Settings says otherwise.",
        15 => "Changes the stream title.",
        18 => "Makes a clip of the stream.",
        20 => "Times a user out for some seconds.",
        120 => "Runs one branch or the other depending on a comparison.",
        122 => "Sets a global variable.",
        127 => "Runs the case that matches a value.",
        99903 => "One case of a Switch.",
        1002 => "Waits some milliseconds before the next sub-action.",
        1004 => "Turns an action on, off, or toggles it.",
        43002 => "Sets topGifterCount and topGifter0.. (name, UserId, Coins): who sent the most coins this live.",
        43003 => "Sets isLive, roomId, viewerCount, totalLikes and totalCoins for the TikTok live.",
        _ => "",
    };
    let at = category.replace('/', " > ");
    let fields = SUB_ACTION_INFO
        .binary_search_by_key(&code, |entry| entry.0)
        .ok()
        .map(|index| {
            SUB_ACTION_INFO[index]
                .3
                .iter()
                .filter(|f| **f != "?")
                .copied()
                .collect::<Vec<_>>()
                .join(", ")
        })
        .unwrap_or_default();
    let mut out = if said.is_empty() {
        format!("{name}, in {at}.")
    } else {
        said.to_string()
    };
    if !fields.is_empty() {
        out += &format!(" Settings: {fields}.");
    }
    out
}

pub(crate) fn trigger_item_title(code: u32, raw_name: &str) -> String {
    if code == 99886 {
        return crate::i18n::tr("windows.changed").into();
    }
    if code == 99882 {
        return crate::i18n::tr("floating.changed").into();
    }
    match code {
        99940..=99955 => crate::i18n::lookup(&format!("pear.type.{code}"))
            .unwrap_or(raw_name)
            .into(),
        99804 => crate::i18n::tr("spotify.trigger_connected").to_string(),
        99805 => crate::i18n::tr("spotify.trigger_disconnected").to_string(),
        99806 => crate::i18n::tr("spotify.trigger_error").to_string(),
        99807 => crate::i18n::tr("spotify.trigger_local_connected").to_string(),
        99808 => crate::i18n::tr("spotify.trigger_local_disconnected").to_string(),
        99809 => crate::i18n::tr("spotify.trigger_track_changed").to_string(),
        99825 => crate::i18n::tr("spotify.trigger_playback_started").to_string(),
        99826 => crate::i18n::tr("spotify.trigger_playback_paused").to_string(),
        99836 => crate::i18n::tr("spotify.trigger_volume_changed").to_string(),
        99837 => crate::i18n::tr("spotify.trigger_shuffle_changed").to_string(),
        99838 => crate::i18n::tr("spotify.trigger_repeat_changed").to_string(),
        99839 => crate::i18n::tr("spotify.trigger_device_changed").to_string(),
        99840 => crate::i18n::tr("spotify.trigger_login_expired").to_string(),
        99841 => crate::i18n::tr("spotify.trigger_song_liked").to_string(),
        99842 => crate::i18n::tr("spotify.trigger_playlist_changed").to_string(),
        _ => trigger_clean_title(raw_name),
    }
}

/// Generate structured PickItem list for all triggers.
pub fn trigger_pick_items() -> Vec<PickItem> {
    TRIGGERS
        .iter()
        .filter(|(code, _)| crate::docs::available("trigger", *code))
        .map(|&(code, raw_name)| {
            let cat = trigger_categorize(raw_name);
            let title = trigger_item_title(code, raw_name);
            let desc = trigger_description(code, raw_name, &title, &cat);
            PickItem {
                id: code as usize,
                title,
                category: cat,
                description: desc,
            }
        })
        .collect()
}

pub(crate) fn player_title(code: u32) -> Option<&'static str> {
    if (99910..=99932).contains(&code) {
        return crate::i18n::lookup(&format!("pear.type.{code}"));
    }
    Some(match code {
        99810 => crate::i18n::tr("spotify.player_current"),
        99811 => crate::i18n::tr("spotify.player_devices"),
        99812 => crate::i18n::tr("spotify.player_queue"),
        99813 => crate::i18n::tr("spotify.player_play"),
        99814 => crate::i18n::tr("spotify.player_pause"),
        99815 => crate::i18n::tr("spotify.player_next"),
        99816 => crate::i18n::tr("spotify.player_previous"),
        99817 => crate::i18n::tr("spotify.player_seek"),
        99818 => crate::i18n::tr("spotify.player_volume"),
        99819 => crate::i18n::tr("spotify.player_add"),
        99820 => crate::i18n::tr("spotify.player_transfer"),
        99821 => crate::i18n::tr("spotify.player_shuffle"),
        99822 => crate::i18n::tr("spotify.player_repeat"),
        99823 => crate::i18n::tr("spotify.player_state"),
        99824 => crate::i18n::tr("spotify.player_recent"),
        _ => return None,
    })
}

/// Generate structured PickItem list for all sub-actions.
/// Other words people search with for what a title does ("remove" finds Delete Message), for the pickers.
pub fn keywords(title: &str) -> String {
    const SAME: &[(&str, &str)] = &[
        ("delete", "remove erase purge"),
        ("purge", "delete remove clear"),
        ("timeout", "mute silence"),
        ("untimeout", "unmute"),
        ("remove timeout", "unmute"),
        ("ban", "kick block remove"),
        ("unban", "unblock pardon"),
        ("send message", "say chat post write"),
        ("reply", "answer respond"),
        ("pin", "stick highlight"),
        ("shoutout", "so promote"),
        ("whisper", "dm direct private"),
        ("clip", "video highlight"),
        ("reward", "points redemption channel points"),
        ("redemption", "reward points refund"),
        ("title", "name rename"),
        ("category", "game"),
        ("game", "category"),
        ("raid", "host"),
        ("commercial", "ad break advert"),
        ("poll", "vote"),
        ("prediction", "bet"),
        ("moderator", "mod"),
        ("random users", "giveaway raffle winner"),
        ("stream info", "live uptime viewers online"),
        ("blocked term", "banned word filter"),
        ("automod", "filter"),
        ("schedule", "calendar"),
        ("leaderboard", "top"),
    ];
    let lower = title.to_lowercase();
    SAME.iter()
        .filter(|(word, _)| lower.contains(word))
        .map(|(_, more)| *more)
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn sub_action_pick_items() -> Vec<PickItem> {
    SUB_ACTION_INFO
        .iter()
        .filter(|x| crate::docs::available("subaction", x.0))
        .filter(|x| !(99901..=99904).contains(&x.0) || x.0 == 99903)
        .map(|&(code, name, category, _)| {
            let cat = if category.is_empty() {
                "Core/General".to_string()
            } else {
                category.to_string()
            };
            let desc = if (99810..=99824).contains(&code) {
                crate::i18n::tr("spotify.player_about").to_string()
            } else if (99840..=99875).contains(&code) {
                crate::i18n::tr("spotify.api_about").to_string()
            } else if code == 99802 {
                crate::i18n::tr("spotify.action_about").to_string()
            } else if code == 99803 {
                crate::i18n::tr("countdown.action_about").to_string()
            } else if code == 99880 {
                crate::i18n::tr("overlay.action_about").to_string()
            } else {
                sub_action_description(code, name, &cat)
            };
            PickItem {
                id: code as usize,
                title: if (99882..=99886).contains(&code) {
                    super::labels::sub_title(code.into())
                } else if let Some(title) = player_title(code) {
                    title.to_string()
                } else if code == 99802 {
                    crate::i18n::tr("spotify.action_name").to_string()
                } else if code == 99803 {
                    crate::i18n::tr("countdown.action_name").to_string()
                } else if code == 99880 {
                    crate::i18n::tr("overlay.action_name").to_string()
                } else {
                    name.to_string()
                },
                category: cat,
                description: desc,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn platform_triggers_land_in_their_docs_groups() {
        for (name, want) in [
            ("TwitchChatEmoteModeOn", "Twitch/Chat/Messages & Modes"),
            ("TwitchChatFollowerModeChanged", "Twitch/Chat/Messages & Modes"),
            ("TwitchChatSubscriberModeOff", "Twitch/Chat/Messages & Modes"),
            ("TwitchChatUniqueModeOn", "Twitch/Chat/Messages & Modes"),
            ("TwitchChatSlowModeOn", "Twitch/Chat/Messages & Modes"),
            ("TwitchChatMessage", "Twitch/Chat/Messages & Modes"),
            ("TwitchChatMessageDeleted", "Twitch/Moderation/Chat Messages"),
            ("TwitchChatCleared", "Twitch/Moderation/Chat Messages"),
            ("TwitchRewardDeleted", "Twitch/Rewards & Points"),
            ("TwitchCustomPowerUpRedemption", "Twitch/Rewards & Points"),
            ("TwitchCommunityGoalContribution", "Twitch/Community/Charity & Goals"),
            ("TwitchBroadcasterEventSubConnected", "Twitch/Connections"),
            ("TwitchBotEventSubDisconnected", "Twitch/Connections"),
            ("TwitchBroadcasterAuthenticated", "Twitch/Connections"),
            ("TwitchSevenTVEmoteAdded", "Twitch/Channel/Emotes & Badges"),
            ("TwitchBetterTTVEmoteAdded", "Twitch/Channel/Emotes & Badges"),
            ("TwitchBlockedTermsAdded", "Twitch/Moderation/Automod & Safety"),
            ("TwitchPermittedTermsDeleted", "Twitch/Moderation/Automod & Safety"),
            ("TwitchWarningAcknowledged", "Twitch/Moderation/Automod & Safety"),
            ("TwitchUserUntimedOut", "Twitch/Moderation/Bans & Timeouts"),
            ("TwitchUnbanRequestCreated", "Twitch/Moderation/Bans & Timeouts"),
            ("TwitchModeratorAdded", "Twitch/Moderation/Roles & Shoutouts"),
            ("TwitchModiversary", "Twitch/Chat/Special Messages"),
            ("TwitchAdRun", "Twitch/Community/Ads & Milestones"),
            ("TwitchUpcomingAd", "Twitch/Community/Ads & Milestones"),
            ("TwitchGiftPaidUpgrade", "Twitch/Subscriptions/Gift Subscriptions"),
            ("TwitchSubCounterRollover", "Twitch/Subscriptions/Channel Subscriptions"),
            ("TwitchSharedChatResub", "Twitch/Shared Chat/Subscriptions"),
            ("TwitchSharedChatUserUnbanned", "Twitch/Shared Chat/Moderation"),
            ("TwitchSharedChatUserUntimedout", "Twitch/Shared Chat/Moderation"),
            ("TwitchSharedChatSessionBegin", "Twitch/Shared Chat/Sessions"),
            ("KickResubscription", "Kick/Subscriptions"),
            ("KickUserTimedOut", "Kick/Moderation"),
            ("YouTubeFirstWords", "YouTube/Chat & Super Chats"),
            ("YouTubeUserTimedout", "YouTube/Moderation"),
        ] {
            assert_eq!(trigger_categorize(name), want, "{name}");
        }
    }

    #[test]
    fn every_twitch_trigger_is_filed_under_twitch() {
        for &(code, name) in TRIGGERS {
            if name.starts_with("Twitch") {
                assert!(trigger_categorize(name).starts_with("Twitch/"), "{code} {name}");
            }
        }
    }

    #[test]
    fn trigger_categorize_and_descriptions() {
        assert_eq!(trigger_categorize("KickAdBreakBegin"), "Kick/Channel & Stream");
        assert_eq!(trigger_categorize("KickAdBreakEnd"), "Kick/Channel & Stream");
        assert_eq!(trigger_categorize("TikTokRoomPin"), "TikTok/Chat");

        let desc35026 = trigger_description(35026, "KickAdBreakBegin", "Ad Break Begin", "Kick/Channel & Stream");
        assert_eq!(desc35026, crate::i18n::tr("limits.ads"));
        assert!(!crate::docs::available("trigger", 35026));
        let desc35027 = trigger_description(35027, "KickAdBreakEnd", "Ad Break End", "Kick/Channel & Stream");
        assert_eq!(desc35027, crate::i18n::tr("limits.ads"));
        assert!(!crate::docs::available("trigger", 35027));
        // TreatStream only sends its treats here: nothing says it connected.
        assert!(crate::docs::available("trigger", 11001));
        assert!((11002..=11004).all(|code| !crate::docs::available("trigger", code)));
        let desc41013 = trigger_description(41013, "TikTokRoomPin", "Room Pin", "TikTok/Chat");
        assert!(desc41013.contains("pinned or unpinned"));

        assert_eq!(trigger_categorize("KickMessageDeleted"), "Kick/Moderation");
        assert_eq!(trigger_categorize("KickChatModeChanged"), "Kick/Chat");
        assert_eq!(trigger_categorize("KickMessagePinned"), "Kick/Chat");
        assert_eq!(trigger_categorize("KickMessageUnpinned"), "Kick/Chat");
        assert_eq!(trigger_categorize("TikTokMessageDeleted"), "TikTok/Chat");
        assert_eq!(trigger_categorize("TikTokMessagePinned"), "TikTok/Chat");
        assert_eq!(trigger_categorize("TikTokMessageUnpinned"), "TikTok/Chat");
        for name in [
            "CrossPlatformModerationApplied",
            "CrossPlatformLinkedUserBanned",
            "CrossPlatformLinkedUserTimedOut",
            "CrossPlatformLinkedUserUnbanned",
        ] {
            assert_eq!(trigger_categorize(name), "Core/Moderation");
            assert_eq!(
                trigger_clean_title(name),
                name.strip_prefix("CrossPlatform")
                    .map(|r| {
                        let mut out = String::new();
                        for (i, ch) in r.chars().enumerate() {
                            if i > 0 && ch.is_uppercase() {
                                out.push(' ');
                            }
                            out.push(ch);
                        }
                        out
                    })
                    .unwrap()
            );
        }
    }
}

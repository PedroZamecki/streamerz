//! Streamerz: actions, triggers and the servers that tools already use, for Twitch, Kick, YouTube,
//! OBS and Streamlabs Desktop, running on ~nothing.

#![windows_subsystem = "windows"]

// Leaf crates (crates/), named as before so `crate::fmt` and the rest keep working.
pub use streamerz_common::{fileio, fmt, math, zip};
pub use streamerz_schema::{model, types};
mod addons;
mod agents;
mod automation;
mod backup;
mod brand;
mod browsers;
mod cache;
mod catalog;
mod cloud;
#[cfg(windows)]
mod com;
mod comeback;
mod commands;
pub mod core;
mod crash;
#[cfg(target_os = "linux")]
mod desktop;
#[cfg(not(windows))]
mod devinput;
mod docs;
pub mod donations;
mod edit;
mod emote_events;
mod emotes;
pub mod engine;
pub mod error;
mod examples;
mod film;
mod fswatch;
mod group_icons;
mod groups;
mod host;
pub mod hotkeys;
pub mod http;
mod i18n;
pub mod inputs;
mod instance;
mod irc;
pub mod kick;
mod listen;
mod logs;
mod mcp;
mod midi;
mod moderator_bridge;
mod mp4;
mod notify;
mod oauth;
pub mod obs;
mod obs_setup;
mod overlay_preview;
mod overlay_shot;
mod overlays;
mod package;
mod packed;
mod pear;
mod platform_args;
pub mod ports;
pub mod remote;
mod rewards;
pub mod roles;
mod runner;
mod sandbox;
mod saver;
mod scenario;
mod search;
mod secrets;
pub mod servers;
mod slash;
mod slobs;
mod songrequests;
mod sound;
mod spotify;
mod stinger;
mod storage;
mod streamdeck;
mod templates;
pub mod tiktok;
pub mod tiktok_bridge;
mod tray;
pub mod twitch;
mod update;
mod usergroups;
mod vars;
mod voice;
mod webcast;
mod webm;
#[cfg(not(windows))]
mod x11input;
pub mod youtube;

/// Trims heap memory and returns unused virtual memory pages back to the operating system.
#[cfg(all(target_os = "linux", not(target_env = "musl")))]
pub fn trim_memory() {
    unsafe {
        extern "C" {
            fn malloc_trim(pad: usize) -> std::ffi::c_int;
        }
        malloc_trim(0);
    }
}

#[cfg(not(all(target_os = "linux", not(target_env = "musl"))))]
pub fn trim_memory() {}

/// Asks the kernel to reclaim the read-only mapped code and data while Streamerz idles hidden: its own
/// and its libraries' (OpenSSL alone is about 5 MB). They are file backed and come back from the page
/// cache when touched, so only the resident size drops; the kernel leaves the pages another program also
/// uses. Writable mappings are left alone (their pages may hold changes).
#[cfg(target_os = "linux")]
pub fn release_code_pages() {
    const MADV_PAGEOUT: libc::c_int = 21;
    let Ok(maps) = std::fs::read_to_string("/proc/self/maps") else {
        return;
    };
    for (start, end) in idle_ranges(&maps) {
        // SAFETY: a range the kernel listed as mapped; the advice only changes how its read-only file
        // pages are cached, never their contents. Random first: a page needed again later comes back
        // alone instead of with its neighbours (about 46 KB a page instead of 150 KB measured).
        unsafe {
            libc::madvise(start as *mut libc::c_void, end - start, libc::MADV_RANDOM);
            libc::madvise(start as *mut libc::c_void, end - start, MADV_PAGEOUT);
        }
    }
}

/// Undoes the one-page-at-a-time reading `release_code_pages` asked for, when the window opens: what
/// the window's pages need comes back in whole blocks again instead of a disk read per page.
#[cfg(target_os = "linux")]
pub fn wake_code_pages() {
    let Ok(maps) = std::fs::read_to_string("/proc/self/maps") else {
        return;
    };
    for (start, end) in idle_ranges(&maps) {
        // SAFETY: a range the kernel listed as mapped; the advice only changes how it is read ahead.
        unsafe {
            libc::madvise(start as *mut libc::c_void, end - start, libc::MADV_NORMAL);
        }
    }
}

/// The read-only file mappings in `/proc/self/maps` (code, constants): what `release_code_pages` gives
/// back. Anonymous and shared memory, the stack and the kernel's own pages ([vdso]) are never listed.
#[cfg(any(target_os = "linux", test))]
fn idle_ranges(maps: &str) -> Vec<(usize, usize)> {
    maps.lines()
        .filter_map(|line| {
            let mut parts = line.split_whitespace();
            let (range, perms) = (parts.next()?, parts.next()?);
            let path = parts.nth(3)?;
            // Shared mappings ('s', such as an X server's image memory) would go to swap: left alone.
            if perms.contains('w') || !perms.ends_with('p') || !path.starts_with('/') {
                return None;
            }
            let (start, end) = range.split_once('-')?;
            Some((
                usize::from_str_radix(start, 16).ok()?,
                usize::from_str_radix(end, 16).ok()?,
            ))
        })
        .collect()
}

/// The same on Windows, for everything it is in memory with: what is touched again comes back from memory
/// Windows holds as free, not from the disk.
#[cfg(windows)]
pub fn release_code_pages() {
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, SetProcessWorkingSetSize};
    // SAFETY: our own process; both limits at their largest mean "give back what you can".
    unsafe { SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX) };
}

#[cfg(not(target_os = "linux"))]
pub fn wake_code_pages() {}

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::VecDeque;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use tokio::sync::watch;

/// Startup policy shared with presentation code. Changing the saved setting requires restart.
static MEMORY_SAVER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Session-only speaker files can also be left by an interrupted process. The config directory is
/// protected by the existing instance lock before startup reaches this cleanup.
pub(crate) fn cleanup_first_words() {
    let path = config_path().with_file_name("first-words");
    if let Err(e) = std::fs::remove_dir_all(path) {
        if e.kind() != std::io::ErrorKind::NotFound {
            error(format!("Can't clear session data: {e}"));
        }
    }
}

pub fn memory_saver() -> bool {
    MEMORY_SAVER.load(std::sync::atomic::Ordering::Relaxed)
}

#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Whether the window is dark now (kept for GetInfo); `theme` says how that's decided.
    dark: bool,
    /// Follow the system, or always dark or light. None: an older file, which only has `dark`.
    #[serde(default)]
    theme: Option<host::Theme>,
    /// The language of the app (a code from `i18n`); empty follows the system's.
    locale: String,
    start_hidden: bool,
    /// Quick Configure was finished or skipped. A new profile starts without it; a profile saved
    /// before it existed reads as done, so an upgrade never opens the setup by itself.
    pub(crate) setup_completed: bool,
    /// Aggressive background mode, applied on restart. Existing Community files stay untouched.
    memory_saver: bool,
    /// Dialogs, menus and floating panels move as they come and go (Settings, Appearance).
    animations: bool,
    /// Draw the window on the processor instead of the GPU (Settings, Appearance).
    software_render: bool,
    /// Paint with the desktop's accent and, when it has one (Omarchy, KDE), its palette (Settings, Appearance).
    desktop_colors: bool,
    /// How the face filters follow a face, when it isn't `automatic`.
    face_quality: String,
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    camera_timing: std::collections::BTreeMap<String, std::collections::BTreeMap<String, core::face::timing::Options>>,
    autostart: bool,
    /// Actions, groups and queues, in Streamer.bot's actions.json shape.
    actions: model::ActionsFile,
    /// Persisted globals, and persisted user globals by user ("platform:id", then name).
    globals: model::Obj,
    /// Persistent variables scoped to action group names.
    action_group_variables: model::Obj,
    /// Embedded icons keyed by action group name.
    action_group_icons: model::Obj,
    /// What each action group declares besides its values: settings, files, commands and timers.
    action_groups: model::Obj,
    /// Installed templates switched off (by group): their own actions, commands and timers stay as
    /// they were set, but nothing of theirs starts until the template is switched on again.
    #[serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")]
    template_off: std::collections::BTreeSet<String>,
    /// The Output settings of the Sounds page: the default and monitor devices, the master volume.
    #[serde(default)]
    sounds: sound::Settings,
    /// How the voices speak by default (the Voices of the Sounds page).
    #[serde(default)]
    voices: voice::Settings,
    /// My look: what overlays follow until one is changed there (`core::look`).
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    look: model::Obj,
    /// The live controls of each overlay as they are now (`meta.template.controls`), by group then
    /// control. Kept apart from its settings, so sharing an overlay never carries them.
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    overlay_controls: model::Obj,
    /// This installation's secret behind the tokens overlay pages call back with (`overlays::token`).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    overlay_key: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    moderator_bridge_token: String,
    user_globals: model::Obj,
    /// When each persisted global was last written (ISO 8601).
    global_writes: model::Obj,
    /// Streamer.bot's server settings (its settings.json websockets/http/udp), and this instance.
    websockets: servers::WsSettings,
    http: servers::HttpSettings,
    udp: servers::UdpSettings,
    instance_id: String,
    instance_name: String,
    /// Where Back up to folder writes portable snapshots (empty until the user picks one).
    #[serde(skip_serializing_if = "String::is_empty")]
    backup_folder: String,
    /// Commands, in Streamer.bot's commands.json shape.
    commands: Vec<model::Obj>,
    /// Timed actions (Streamer.bot's settings.json timedActions.timers) and user groups (its
    /// users.dat groups: id, name, bots, userIds).
    timers: Vec<model::Obj>,
    groups: Vec<model::Obj>,
    /// File and folder watchers (Streamer.bot's settings.json fileWatcherSettings.watchers: id, name,
    /// enabled, folderPath, filter, includeSubdirectories, addChangedData, asJson) and file tails (its
    /// fileTails.fileTails: id, name, enabled, filePath).
    file_watchers: Vec<model::Obj>,
    /// The server for the Stream Deck plugin (Streamer.bot's streamDeckSettings): off unless turned on.
    stream_deck: streamdeck::Settings,
    file_tails: Vec<model::Obj>,
    /// Quotes, in Streamer.bot's quotes.dat shape (id, timestamp, userId, user, platform, gameId,
    /// gameName, quote).
    quotes: Vec<model::Obj>,
    /// Persisted command counters: by command id, and by "command id:user id".
    counters: model::Obj,
    /// Reward counters and groups (Twitch and Kick), as Streamer.bot keeps them.
    #[serde(skip_serializing_if = "rewards::Book::is_empty")]
    pub rewards: rewards::Book,
    /// Twitch configuration (broadcaster, bot, auto-connect, settings).
    #[serde(default)]
    pub twitch: twitch::TwitchConfig,
    /// OBS Studio configuration.
    #[serde(default)]
    pub obs: obs::ObsConfig,
    /// Streamlabs Desktop connections (Streamer.bot's slobsSettings).
    pub slobs: slobs::Settings,
    /// Kick configuration.
    #[serde(default)]
    pub kick: kick::KickConfig,
    /// YouTube configuration.
    #[serde(default)]
    pub youtube: youtube::YouTubeConfig,
    /// YouTube does not offer a ban-list API; these are bans created by this installation.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub youtube_moderation_bans: Vec<core::moderation::YouTubeBan>,
    /// Accounts explicitly linked by the user for cross-platform moderation.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub moderation_links: Vec<core::moderation::LinkedPerson>,
    /// Phrases that delete, time out or ban by themselves, and whether that's off, previewed or done.
    #[serde(default, skip_serializing_if = "core::moderation_rules::Rules::is_empty")]
    pub moderation_rules: core::moderation_rules::Rules,
    /// Spotify is opt-in and makes requests only when used.
    #[serde(default)]
    pub spotify: spotify::SpotifyConfig,
    /// Pear Desktop is opt-in: nothing connects until the streamer presses Connect.
    #[serde(default)]
    pub pear: pear::PearConfig,
    /// TikTok configuration.
    #[serde(default)]
    pub tiktok: tiktok::TikTokConfig,
    /// Donations and shops configuration.
    #[serde(default)]
    pub donations: donations::DonationsConfig,
    /// The built-in chat commands were added (once: deleting one keeps it deleted).
    #[serde(default)]
    builtins: bool,
    /// The window as it was left.
    #[serde(default)]
    pub window: WindowState,
    /// The platforms, stream apps and services turned off (`core::modules`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub modules_off: Vec<String>,
    /// The pages the window shows: all of them, or only the ones for moderating.
    #[serde(default, skip_serializing_if = "core::navigation::Workspace::is_automation")]
    pub workspace: core::navigation::Workspace,
    /// The assistant drawer: off until the user turns it on, then which agent and how it asks.
    #[serde(
        default,
        rename = "aiAssistant",
        skip_serializing_if = "core::ai_assistant::Settings::is_default"
    )]
    pub ai_assistant: core::ai_assistant::Settings,
    /// AI services asked with the streamer's own key, by id.
    #[serde(
        default,
        rename = "aiServices",
        skip_serializing_if = "std::collections::BTreeMap::is_empty"
    )]
    pub ai_services: core::ai_service::Services,
    /// What a new release does: ask first, install in the background, or nothing.
    pub updates: update::Updates,
    pub notifications: notify::Settings,
    /// Plugins by id (their file's name): on or off, and their settings.
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub plugins: std::collections::BTreeMap<String, engine::plugins::PluginConfig>,
    /// Per-output platform override and preflight requirement for discovered OBS streaming outputs.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub obs_output_prefs: Vec<core::outputs::ObsOutputPref>,
    /// How the window shows dates and times (.NET patterns); empty follows the system.
    #[serde(skip_serializing_if = "String::is_empty")]
    date_format: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    time_format: String,
    /// Fields this build doesn't know (e.g. written by a newer one): kept, so a save loses nothing.
    #[serde(flatten)]
    rest: Map<String, Value>,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            dark: true,
            theme: Some(host::Theme::System),
            locale: String::new(),
            start_hidden: true,
            setup_completed: false,
            memory_saver: false,
            animations: true,
            software_render: false,
            desktop_colors: true,
            face_quality: String::new(),
            camera_timing: Default::default(),
            autostart: false,
            actions: model::ActionsFile::default(),
            globals: Map::new(),
            action_group_variables: Map::new(),
            look: Map::new(),
            action_group_icons: Map::new(),
            template_off: Default::default(),
            action_groups: Map::new(),
            sounds: sound::Settings::default(),
            voices: voice::Settings::default(),
            overlay_controls: Map::new(),
            overlay_key: String::new(),
            moderator_bridge_token: String::new(),
            user_globals: Map::new(),
            global_writes: Map::new(),
            websockets: servers::WsSettings::default(),
            http: servers::HttpSettings::default(),
            udp: servers::UdpSettings::default(),
            instance_id: String::new(),
            instance_name: "Streamerz".into(),
            backup_folder: String::new(),
            commands: Vec::new(),
            timers: Vec::new(),
            groups: Vec::new(),
            file_watchers: Vec::new(),
            stream_deck: Default::default(),
            file_tails: Vec::new(),
            counters: Map::new(),
            rewards: rewards::Book::default(),
            quotes: Vec::new(),
            twitch: twitch::TwitchConfig::default(),
            obs: obs::ObsConfig::default(),
            slobs: slobs::Settings::default(),
            kick: kick::KickConfig::default(),
            youtube: youtube::YouTubeConfig::default(),
            youtube_moderation_bans: Vec::new(),
            moderation_links: Vec::new(),
            moderation_rules: Default::default(),
            modules_off: Vec::new(),
            workspace: Default::default(),
            ai_assistant: Default::default(),
            ai_services: Default::default(),
            spotify: spotify::SpotifyConfig::default(),
            pear: pear::PearConfig::default(),
            tiktok: tiktok::TikTokConfig::default(),
            donations: donations::DonationsConfig::default(),
            builtins: false,
            window: WindowState::default(),
            updates: update::Updates::default(),
            notifications: notify::Settings::default(),
            plugins: Default::default(),
            obs_output_prefs: Vec::new(),
            date_format: String::new(),
            time_format: String::new(),
            rest: Map::new(),
        }
    }
}

/// The window as it was left: its tab, the chat's view and its size (0: the default).
#[derive(Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct WindowState {
    pub tab: String,
    pub chat_view: String,
    pub w: i32,
    pub h: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y: Option<i32>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub maximized: bool,
    /// Chat: hide the time, hide the badges.
    pub chat_no_time: bool,
    pub chat_no_badges: bool,
    /// The most badges drawn beside a name (all of them are in the person's card).
    #[serde(default = "badge_limit_default")]
    pub chat_badge_limit: u8,
    /// Emotes keep still (their first frame) in the chat and the user card.
    pub chat_still_emotes: bool,
    /// The chat doesn't hold still under the mouse (it does by default, as on Twitch).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub chat_no_hover_pause: bool,
    /// YouTube chat: show user tag (@handle) instead of plain display name.
    #[serde(default = "chat_youtube_tag_default")]
    pub chat_youtube_tag: bool,
    /// Link previews in Chat and in the user card, except for sites the reader turned off.
    pub chat_links: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub chat_links_off: Vec<String>,
    /// Platforms where the individual chat box sends as broadcaster instead of bot-with-fallback.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub chat_as_broadcaster: Vec<String>,
    /// Platforms whose chat is taken out of the Chat page's views (put back from Options).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub chat_hidden: Vec<String>,
    #[serde(
        default,
        alias = "floatingChat",
        deserialize_with = "core::floating::windows",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub floating_windows: Vec<core::floating::Settings>,
    /// Selected target platform in "All together" chat view's input bar.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub chat_all_platform: String,
    /// Starred favorite emotes and emoji in the picker: (name, image URL).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub favorite_emotes: Vec<(String, String)>,
    /// The emotes and emoji the user sends, counted: the picker's row of the most used.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub emote_use: Vec<EmoteUse>,
    /// The sidebar shows only its icons.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub nav_collapsed: bool,
    /// How many chat lines are kept, for how long, and how they come and go.
    #[serde(skip_serializing_if = "ChatLimits::is_default")]
    pub chat: ChatLimits,
    /// How each table is laid out, by its core table id (`commands.command`): grouped or flat, the
    /// folded groups and the column order. Only what differs from the defaults is kept.
    #[serde(
        default,
        rename = "tableLayouts",
        skip_serializing_if = "std::collections::BTreeMap::is_empty"
    )]
    pub table_layouts: std::collections::BTreeMap<String, TableLayout>,
    /// The command palette's latest picks, newest first (ids of its entries).
    #[serde(default, rename = "recentCommands", skip_serializing_if = "Vec::is_empty")]
    pub recent_commands: Vec<String>,
    /// How the Stream page shows OBS's canvases.
    #[serde(default, rename = "studioView", skip_serializing_if = "StudioView::is_default")]
    pub studio_view: StudioView,
}

/// One OBS still, a translucent placeholder (0), or a paced feed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LayerRate {
    Still,
    #[serde(untagged)]
    Fps(u8),
}

/// The Stream page's preview: OBS's own picture, shared by the Streamerz module or else as a few screenshots
/// a second. Streamerz can also draw it from the layout and the sources' own files.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct StudioView {
    /// Connection and main scene UUID to Aitum canvas and scene UUIDs.
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub scene_links: std::collections::BTreeMap<String, (String, String)>,
    /// The drawn view, picked over OBS's own picture.
    pub drawn: bool,
    /// Pictures a second read from OBS's shared picture.
    pub feed_fps: u8,
    /// Screenshots a second, without the module. Named apart from the `fps` of before 1.16, whose default
    /// was saved with everything else and cost OBS too much.
    #[serde(rename = "screenshotFps")]
    pub fps: u8,
    /// Raw feed: 0 low, 1 normal, 2 high (size and JPEG quality).
    pub quality: u8,
    /// Drawn view: pictures a second of a layer Streamerz can't draw itself (0: none).
    pub layer_fps: LayerRate,
    /// Allow a second copy of third-party websites in the muted preview browser.
    pub web_pages: bool,
    /// Drawn view: play videos and overlays in a hidden browser. Costly, so only when asked for (and named
    /// apart from the `localMedia` of before 1.16, which was on by itself).
    #[serde(rename = "playMedia")]
    pub local_media: bool,
    /// The note about the OBS module the user closed: what it was about.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub module_note: Option<String>,
    /// The vertical canvas keeps its own transitions, apart from the main one's.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub vertical_alone: bool,
    /// Private image paths, never sent in a public studio model.
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub placeholders: std::collections::BTreeMap<String, String>,
    /// The same, for one source by its name.
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub layers: std::collections::BTreeMap<String, LayerRate>,
}

impl Default for StudioView {
    fn default() -> Self {
        Self {
            scene_links: Default::default(),
            drawn: false,
            feed_fps: 30,
            fps: 5,
            quality: 1,
            layer_fps: LayerRate::Still,
            web_pages: false,
            local_media: false,
            module_note: None,
            vertical_alone: false,
            placeholders: Default::default(),
            layers: Default::default(),
        }
    }
}

impl StudioView {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

/// A table's layout as the user left it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct TableLayout {
    /// `grouped` or `flat`, when the user picked one; else the table's default.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
    /// The folded groups, by their stable ids.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub collapsed: Vec<String>,
    /// Every column key in the order the user put them (empty: the table's own order).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub order: Vec<String>,
}

impl TableLayout {
    /// Nothing differs from the table's defaults.
    pub fn is_default(&self) -> bool {
        self.mode.is_none() && self.collapsed.is_empty() && self.order.is_empty()
    }
}

/// An emote (or emoji) the user sent on a platform, and how many times.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EmoteUse {
    pub platform: String,
    pub name: String,
    pub url: String,
    pub count: u32,
}

/// The most badges the Chat options take.
const MOST_BADGES: u8 = 10;

fn badge_limit_default() -> u8 {
    3
}

impl WindowState {
    /// How many badges a chat line has at most (0: they are off).
    fn badges_shown(&self) -> usize {
        if self.chat_no_badges {
            0
        } else {
            usize::from(self.chat_badge_limit.clamp(1, MOST_BADGES))
        }
    }
}

fn chat_youtube_tag_default() -> bool {
    true
}

impl Default for WindowState {
    fn default() -> Self {
        Self {
            tab: String::new(),
            chat_view: String::new(),
            w: 0,
            h: 0,
            x: None,
            y: None,
            maximized: false,
            chat_no_time: false,
            chat_no_badges: false,
            chat_badge_limit: badge_limit_default(),
            chat_still_emotes: false,
            chat_no_hover_pause: false,
            chat_youtube_tag: true,
            chat_links: true,
            chat_links_off: Vec::new(),
            chat_as_broadcaster: Vec::new(),
            chat_hidden: Vec::new(),
            floating_windows: Vec::new(),
            chat_all_platform: String::new(),
            favorite_emotes: Vec::new(),
            emote_use: Vec::new(),
            nav_collapsed: false,
            chat: ChatLimits::default(),
            table_layouts: Default::default(),
            recent_commands: Vec::new(),
            studio_view: StudioView::default(),
        }
    }
}

/// What the chat keeps in memory: the oldest lines go first, and a line can go by its age. Applies to
/// the engine's log and to every pane that shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ChatLimits {
    /// Keep chat messages in memory. When off, messages are read and processed (commands, triggers,
    /// facts) but not saved in memory.
    pub save_history: bool,
    /// Lines kept of each platform's chat.
    pub per_platform: usize,
    /// Lines kept of all of them together.
    pub total: usize,
    /// A line is taken out of the chat, and the memory, after this many seconds (0: it stays).
    pub lifetime: u64,
    /// How long a new line takes to appear, and an old one to go, in ms (0: at once).
    pub fade_in: u32,
    pub fade_out: u32,
}

impl Default for ChatLimits {
    fn default() -> Self {
        Self {
            // Off unless the user turns it on: Streamerz reads chat to run actions, not to keep it.
            // (Tests read what the chat said, so they keep it.)
            save_history: cfg!(test),
            per_platform: 400,
            total: 1000,
            lifetime: 0,
            fade_in: 0,
            fade_out: 400,
        }
    }
}

impl ChatLimits {
    /// The most lines a chat can keep.
    pub const MOST: usize = 1000;
    pub const LEAST: usize = 0;

    fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// The limits as they apply: in range, whatever the file says.
    pub fn clamped(self) -> Self {
        Self {
            save_history: self.save_history,
            // Kept while history is off (nothing is stored then), so turning it on again keeps them.
            per_platform: self.per_platform.clamp(Self::LEAST, Self::MOST),
            total: self.total.clamp(Self::LEAST, Self::MOST),
            lifetime: self.lifetime.min(30 * 24 * 3600),
            fade_in: self.fade_in.min(3000),
            fade_out: self.fade_out.min(10_000),
        }
    }

    /// Which of the lines, oldest first (each is its platform's index, none for a line of no platform),
    /// are over the limits and go: the oldest of a platform past its own, then the oldest of all past the
    /// total. The positions, in order.
    pub fn excess(&self, lines: impl Iterator<Item = Option<usize>>) -> Vec<usize> {
        let l = self.clamped();
        let lines: Vec<Option<usize>> = lines.collect();
        if !l.save_history {
            return (0..lines.len()).collect();
        }
        let mut each = [0usize; 4];
        let mut all = lines.len();
        for p in lines.iter().flatten() {
            each[*p] += 1;
        }
        let mut gone = vec![false; lines.len()];
        // Each platform's own limit first, then the total over what is left.
        for (i, p) in lines.iter().enumerate() {
            if let Some(p) = p.filter(|p| each[*p] > l.per_platform) {
                gone[i] = true;
                each[p] -= 1;
                all -= 1;
            }
        }
        for g in gone.iter_mut().filter(|g| !**g) {
            if all > l.total {
                *g = true;
                all -= 1;
            }
        }
        (0..lines.len()).filter(|i| gone[*i]).collect()
    }
}

impl Config {
    /// Each platform reads the broadcaster's own channel unless another is set (in Advanced).
    pub fn own_channels(&mut self) {
        if self.youtube.channel_id.trim().is_empty() {
            if let Some(b) = &self.youtube.broadcaster {
                self.youtube.channel_id.clone_from(&b.channel_id);
            }
        }
        if self.kick.channel.trim().is_empty() {
            if let Some(b) = &self.kick.broadcaster {
                self.kick.channel = b.username.to_lowercase();
            }
        }
    }
}

/// How bad a log line is. Each has its tag in the log file and its colour on the Log page.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Level {
    Debug,
    Info,
    Warn,
    Error,
    Fatal,
}

impl Level {
    pub const ALL: [Level; 5] = [Level::Debug, Level::Info, Level::Warn, Level::Error, Level::Fatal];

    pub fn tag(self) -> &'static str {
        match self {
            Level::Debug => "DEBUG",
            Level::Info => "INFO",
            Level::Warn => "WARN",
            Level::Error => "ERROR",
            Level::Fatal => "FATAL",
        }
    }
}

/// Whether captured lines (`capture`) have the details too.
static CAPTURE_DEBUG: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Log lines aren't printed (the scenario runner prints its own results).
static QUIET: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

thread_local! {
    /// A scenario's own copy of the log lines logged on its thread (scenario.rs), so tests running
    /// side by side don't mix their lines.
    static CAPTURE: std::cell::RefCell<Option<Vec<String>>> = const { std::cell::RefCell::new(None) };
}

/// Starts (true) or ends this thread's capture of log lines; what was caught.
fn capture(on: bool) -> Vec<String> {
    CAPTURE.with_borrow_mut(|c| std::mem::replace(c, on.then(Vec::new)).unwrap_or_default())
}

fn capture_debug(on: bool) {
    CAPTURE_DEBUG.store(on, std::sync::atomic::Ordering::Relaxed);
}

fn set_quiet(on: bool) {
    QUIET.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// What the window and tray show. Shared by the tasks.
struct Status {
    /// The last LOG_LINES log lines (level, when in unix seconds, text), and how many were ever logged
    /// (so the window knows what's new).
    log: VecDeque<(Level, i64, String)>,
    logged: u64,
}

const LOG_LINES: usize = 200;

/// The log's last `n` lines with their levels: "[WARN] text" (the dev WebSocket's GetLog).
pub fn log_tail_tagged(n: usize) -> Vec<String> {
    let mut out = Vec::new();
    status(|s| {
        out = s
            .log
            .iter()
            .rev()
            .take(n)
            .rev()
            .map(|(lv, _, l)| format!("[{}] {l}", lv.tag()))
            .collect()
    });
    out
}

/// The last `n` log lines at `level` or above, logged at or after `since` (unix seconds), oldest first.
pub fn log_lines(n: usize, level: Level, since: i64) -> Vec<serde_json::Value> {
    let rank = |lv: Level| Level::ALL.iter().position(|l| *l == lv).unwrap_or(0);
    let mut out = Vec::new();
    status(|s| {
        out = s
            .log
            .iter()
            .rev()
            .filter(|(lv, at, _)| rank(*lv) >= rank(level) && *at >= since)
            .take(n)
            .map(|(lv, at, line)| serde_json::json!({"level": lv.tag(), "at": at, "text": line}))
            .collect();
    });
    out.reverse();
    out
}

static STATUS: Mutex<Status> = Mutex::new(Status {
    log: VecDeque::new(),
    logged: 0,
});

fn status(f: impl FnOnce(&mut Status)) {
    if let Ok(mut s) = STATUS.lock() {
        f(&mut s);
    }
}

/// The log's last `n` lines for a crash report: never waits (the panic may have come with the lock).
fn log_tail_try(n: usize) -> Vec<String> {
    STATUS
        .try_lock()
        .map(|s| {
            s.log
                .iter()
                .rev()
                .take(n)
                .rev()
                .map(|(lv, _, l)| format!("[{}] {l}", lv.tag()))
                .collect()
        })
        .unwrap_or_default()
}

/// Print and keep for the window's log.
/// Hide credentials a log line may carry (error bodies, URLs): the value after each marker.
fn redact(line: &str) -> String {
    error::redact(line)
}

/// Logs `line` at `level`: printed, written to the log file, and kept for the Log page.
fn log(level: Level, line: String) {
    let line = redact(&line);
    if matches!(level, Level::Error | Level::Fatal) {
        engine::record_error(&line);
    } else if level == Level::Warn {
        engine::record_warning(&line);
    }
    if !QUIET.load(std::sync::atomic::Ordering::Relaxed) {
        let _ = writeln!(std::io::stdout(), "[{}] {line}", level.tag());
    }
    logs::line(level, &line);
    core::status::note(level);
    CAPTURE.with_borrow_mut(|c| {
        if let Some(c) = c
            .as_mut()
            .filter(|_| level != Level::Debug || CAPTURE_DEBUG.load(std::sync::atomic::Ordering::Relaxed))
        {
            c.push(line.clone());
        }
    });
    status(|s| {
        if s.log.len() == LOG_LINES {
            s.log.pop_front();
        }
        s.log.push_back((level, fmt::now_secs() as i64, line));
        s.logged += 1;
    });
    host::logged();
}

/// Log a message sent by the UI process under a distinct `[UI]` prefix.
pub fn log_ui(level: Level, line: String) {
    log(level, format!("[UI] {line}"));
}

/// Log a fatal UI crash event under `[FATAL] [UI]`.
pub fn fatal_ui(line: String) {
    log(Level::Fatal, format!("[UI] {line}"));
}

/// Something that happened, worth knowing.
fn say(line: String) {
    log(Level::Info, line);
}

/// Detail for finding a problem. Always in the file; the Log page shows it when asked for everything.
fn debug(line: String) {
    log(Level::Debug, line);
}

/// Something went wrong but Streamerz carries on (it retries, or uses a fallback).
fn warn(line: String) {
    log(Level::Warn, line);
}

/// Something failed: what was asked wasn't done.
fn error(line: String) {
    log(Level::Error, line);
}

/// Log a structured `StreamerzError` using the shared error pattern.
pub fn report_error(err: &error::StreamerzError) {
    log(Level::Error, err.format_log());
}

/// Asked to end (logout, shutdown, `kill`, Ctrl+C): saves and quits like Quit does, so the next start
/// doesn't take it for a crash.
#[cfg(unix)]
async fn ended(e: std::rc::Rc<engine::Engine>) {
    use tokio::signal::unix::{signal, SignalKind};
    let (Ok(mut term), Ok(mut hup), Ok(mut int)) = (
        signal(SignalKind::terminate()),
        signal(SignalKind::hangup()),
        signal(SignalKind::interrupt()),
    ) else {
        return;
    };
    tokio::select! {
        _ = term.recv() => {}
        _ = hup.recv() => {}
        _ = int.recv() => {}
    }
    say("Asked to close: saving and quitting".into());
    e.save_shutdown();
    crash::quit(0)
}

fn version() -> String {
    if brand::IS_DEV {
        "Streamerz (dev)".to_string()
    } else {
        format!("Streamerz {}", brand::VERSION)
    }
}

fn default_config_path() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            return PathBuf::from(appdata).join("streamerz").join("streamerz.json");
        }
        if let Some(userprofile) = std::env::var_os("USERPROFILE") {
            return PathBuf::from(userprofile)
                .join("AppData")
                .join("Roaming")
                .join("streamerz")
                .join("streamerz.json");
        }
    }
    #[cfg(target_os = "macos")]
    {
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join("streamerz")
                .join("streamerz.json");
        }
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME").filter(|s| !s.is_empty()) {
            return PathBuf::from(xdg).join("streamerz").join("streamerz.json");
        }
        if let Some(home) = std::env::var_os("HOME").filter(|s| !s.is_empty()) {
            return PathBuf::from(home)
                .join(".config")
                .join("streamerz")
                .join("streamerz.json");
        }
    }
    PathBuf::from("streamerz.json")
}

fn resolve_config_path(raw: PathBuf) -> PathBuf {
    if let Ok(canon) = std::fs::canonicalize(&raw) {
        return canon;
    }
    let abs = if raw.is_absolute() {
        raw
    } else {
        std::env::current_dir().unwrap_or_default().join(raw)
    };
    if let (Some(parent), Some(name)) = (abs.parent(), abs.file_name()) {
        if let Ok(p) = std::fs::canonicalize(parent) {
            return p.join(name);
        }
    }
    abs
}

/// A settings file named on the command line (`--config`) or in `STREAMERZ_CONFIG`.
fn explicit_config() -> Option<PathBuf> {
    let mut args = std::env::args_os().skip(1);
    while let Some(a) = args.next() {
        if a == "--config" {
            if let Some(p) = args.next() {
                return Some(resolve_config_path(PathBuf::from(p)));
            }
        } else if let Some(s) = a.to_str().and_then(|s| s.strip_prefix("--config=")) {
            return Some(resolve_config_path(PathBuf::from(s)));
        }
    }
    std::env::var_os("STREAMERZ_CONFIG")
        .filter(|p| !p.is_empty())
        .map(|p| resolve_config_path(PathBuf::from(p)))
}

/// The file in the usual folder that says where the settings are, when the user put them elsewhere.
fn location_file() -> PathBuf {
    default_config_path().with_file_name("location")
}

/// A `streamerz.json` next to the program (a portable copy), unless it runs from an AppImage or a
/// system folder.
fn portable_config() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    if update::appimage().is_some() || exe.starts_with("/tmp") || exe.starts_with("/usr") {
        return None;
    }
    Some(exe.parent()?.join("streamerz.json")).filter(|p| p.is_file())
}

/// Deletes what the tests of the days before left: some keep files open until they end.
#[cfg(test)]
fn sweep_test_folders(temp: &Path) {
    const OURS: [&str; 5] = [
        "streamerz-test-",
        "streamerz-sound-",
        "streamerz-engine-sound-",
        "streamerz-chats-",
        "streamerz-made-",
    ];
    for old in std::fs::read_dir(temp).into_iter().flatten().flatten() {
        let ours = old
            .file_name()
            .to_str()
            .is_some_and(|name| OURS.iter().any(|start| name.starts_with(start)));
        let age = old.metadata().and_then(|about| about.modified()).ok();
        if ours
            && age
                .and_then(|at| at.elapsed().ok())
                .is_some_and(|age| age.as_secs() > 86_400)
        {
            let _ = std::fs::remove_dir_all(old.path());
        }
    }
}

pub(crate) fn config_path() -> PathBuf {
    if let Some(dir) = DEV_DIR.get() {
        return dir.join("streamerz.json");
    }
    // Tests never touch the person's settings folder: what they write beside the settings (the
    // extension's pairing file, the cache, backups) goes to a folder of this test run.
    #[cfg(test)]
    {
        static TEST_PATH: OnceLock<PathBuf> = OnceLock::new();
        return TEST_PATH
            .get_or_init(|| {
                let temp = std::env::temp_dir();
                sweep_test_folders(&temp);
                temp.join(format!("streamerz-test-{}", std::process::id()))
                    .join("streamerz.json")
            })
            .clone();
    }
    #[allow(unreachable_code)]
    if !brand::IS_DEV && !std::env::args_os().any(|a| a == "--scenario") {
        return resolve_config_path(default_config_path());
    }
    static CFG_PATH: OnceLock<PathBuf> = OnceLock::new();
    CFG_PATH
        .get_or_init(|| {
            let chosen = std::fs::read_to_string(location_file())
                .ok()
                .map(|t| PathBuf::from(t.trim()))
                .filter(|p| !p.as_os_str().is_empty());
            let path = explicit_config()
                .or(chosen)
                .or_else(portable_config)
                .unwrap_or_else(default_config_path);
            resolve_config_path(path)
        })
        .clone()
}

/// `path` with `ext` added: streamerz.json -> streamerz.json.bak.
fn with(path: &Path, ext: &str) -> PathBuf {
    let mut p = path.as_os_str().to_owned();
    p.push(ext);
    p.into()
}

/// Written to a temp file and renamed over the old one, so a crash never leaves half a file; the
/// previous version is kept as `.bak`.
fn save_to(path: &Path, c: &Config) -> std::io::Result<()> {
    write_value(path, &mut serde_json::to_value(c).unwrap_or_default())
}

fn display_config_path(path: &Path) -> String {
    let text = path.to_string_lossy();
    display_path_text(&text, cfg!(windows))
}

fn display_path_text(text: &str, windows: bool) -> String {
    if windows {
        if let Some(unc) = text.strip_prefix(r"\\?\UNC\") {
            return format!(r"\\{unc}");
        }
        return text.strip_prefix(r"\\?\").unwrap_or(text).to_owned();
    }
    text.to_owned()
}

#[test]
fn windows_config_path_display_omits_extended_prefix() {
    assert_eq!(
        display_path_text(r"\\?\C:\Streamerz\streamerz.json", true),
        r"C:\Streamerz\streamerz.json"
    );
    assert_eq!(
        display_path_text(r"\\?\C:\Streamerz\streamerz.json", false),
        r"\\?\C:\Streamerz\streamerz.json"
    );
    assert_eq!(display_path_text(r"\\?\UNC\server\share", true), r"\\server\share");
}

/// Held while settings are written: the window and the engine both save, one at a time. It lists the
/// files that failed to load, which are copied aside before anything is written over them.
static SAVING: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

/// Only the owner can read settings and their copies: they may hold logins (see secrets.rs).
fn private_file() -> Option<std::fs::Permissions> {
    #[cfg(unix)]
    {
        Some(std::os::unix::fs::PermissionsExt::from_mode(0o600))
    }
    #[cfg(not(unix))]
    {
        None
    }
}

/// Copies settings that failed to load to `.damaged` (else `.damaged-1`, ...), never over a different
/// copy. A file that is gone has nothing to keep.
fn keep_damaged(path: &Path) -> std::io::Result<()> {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    for n in 0..1000 {
        let copy = match n {
            0 => with(path, ".damaged"),
            n => with(path, &format!(".damaged-{n}")),
        };
        match std::fs::read(&copy) {
            Ok(kept) if kept == bytes => return Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return fileio::replace(&copy, private_file(), |f| f.write_all(&bytes));
            }
            _ => {}
        }
    }
    Err(std::io::ErrorKind::AlreadyExists.into())
}

/// `save_to`, from the config already as JSON (sealing its secrets happens here).
fn write_value(path: &Path, v: &mut serde_json::Value) -> std::io::Result<()> {
    let _dev_guard = dev_write_guard()?;
    let mut failed = SAVING.lock().unwrap_or_else(|e| e.into_inner());
    // Development cleanup removes the directory while shutdown saves may still be queued.
    // Never recreate it from a background save.
    if DEV_DIR.get().is_none() {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
    }
    // What is sealed already stays as it is: a save that failed can be tried again.
    secrets::seal(v);
    let damaged = failed.iter().position(|p| p == path);
    // The new file is written before anything is touched: on a full disk both good copies stay.
    let staged = fileio::stage(path, private_file(), |f| {
        let mut w = std::io::BufWriter::new(f);
        serde_json::to_writer_pretty(&mut w, v)?;
        w.flush()
    })?;
    // Its bytes are kept first when it failed to load, and the .bak stays: it is the last good version.
    let kept = match damaged {
        Some(_) => keep_damaged(path),
        None => match std::fs::copy(path, with(path, ".bak")) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        },
    };
    if let Err(e) = kept {
        let _ = std::fs::remove_file(&staged);
        return Err(e);
    }
    fileio::commit(&staged, path)?;
    if let Some(i) = damaged {
        failed.swap_remove(i);
    }
    Ok(())
}

fn save(c: &Config) -> std::io::Result<()> {
    save_value(&mut serde_json::to_value(c).unwrap_or_default())
}

fn save_value(v: &mut serde_json::Value) -> std::io::Result<()> {
    let path = config_path();
    let r = write_value(&path, v);
    if let Err(e) = &r {
        let err = error::StreamerzError::config_save(&display_config_path(&path), &e.to_string());
        error::record_active("config.save", err);
    } else {
        error::clear_active("config.save");
    }
    r
}

/// Saves without making the caller wait: the window's thread must never sit on the disk, the keyring
/// or the save lock (the engine may hold it).
static SAVES: saver::Saver<serde_json::Value> = saver::Saver::new(save_value);

fn save_later(c: &Config) {
    SAVES.put(serde_json::to_value(c).unwrap_or_default());
}

/// Wait for the last requested saves before deleting development storage or exiting, up to `most` for each
/// kind: a disk that doesn't answer can't keep the program open.
fn wait_for_saves_within(most: std::time::Duration) {
    SAVES.finish(most);
    core::ai_assistant::wait_for_saves(most);
    core::ai_service::wait_for_saves(most);
    songrequests::wait_for_saves(most);
}

fn wait_for_saves() {
    wait_for_saves_within(std::time::Duration::from_secs(20));
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct CorruptedConfig {
    path: String,
    detail: String,
    recovered_backup: bool,
}

/// The settings read at start are written as they were: the file stays, its `.bak` becomes a copy of it, as
/// saving it again would do. False when only a save does what is left: the file is readable by others.
fn keep_as_saved(path: &Path) -> std::io::Result<bool> {
    #[cfg(unix)]
    if std::os::unix::fs::PermissionsExt::mode(&std::fs::metadata(path)?.permissions()) & 0o077 != 0 {
        return Ok(false);
    }
    let backup = with(path, ".bak");
    if std::fs::read(path)? != std::fs::read(&backup).unwrap_or_default() {
        std::fs::copy(path, backup)?;
    }
    Ok(true)
}

/// The config, else its `.bak`, else the defaults. Written back when it isn't what the file says, so new
/// settings show up in it; an invalid or unreadable file is left alone, copied aside by the next save, and reported as a
/// `StreamerzError`.
fn load_from_with_report(path: &Path) -> (Config, Option<CorruptedConfig>) {
    enum ReadConfigError {
        Io(std::io::Error),
        Parse(serde_json::Error),
    }
    // The config, and what the file says when a save would only write that again.
    let read = |p: &Path| -> Result<(Config, Option<serde_json::Value>), ReadConfigError> {
        let text = std::fs::read_to_string(p).map_err(ReadConfigError::Io)?;
        let mut value = serde_json::from_str::<serde_json::Value>(&text).map_err(ReadConfigError::Parse)?;
        drop(text);
        let whole = !mark_setup_done(&mut value) && !secrets::any_plain(&mut value);
        secrets::open(&mut value);
        // A copy: reading from a borrowed value would be all of the settings' reading code once more (180 KB).
        let saved = whole.then(|| value.clone());
        let config = serde_json::from_value(value).map_err(ReadConfigError::Parse)?;
        Ok((config, saved))
    };
    let recover = |detail: String| -> (Config, Option<CorruptedConfig>) {
        SAVING
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(path.to_path_buf());
        let report = |recovered_backup| CorruptedConfig {
            path: display_config_path(path),
            detail: detail.clone(),
            recovered_backup,
        };
        match read(&with(path, ".bak")) {
            Ok((mut backup, _)) => {
                backup.own_channels();
                usergroups::migrate(&mut backup.groups);
                warn("using its .bak, the previous version".into());
                (backup, Some(report(true)))
            }
            Err(_) => {
                warn("using the defaults".into());
                // A profile was there: its owner isn't new, so Quick Configure doesn't open by itself.
                let defaults = Config {
                    setup_completed: true,
                    ..Config::default()
                };
                (defaults, Some(report(false)))
            }
        }
    };
    let (mut c, saved) = match read(path) {
        Ok(found) => found,
        // A new profile says what it uses in the first step of Quick Configure.
        Err(ReadConfigError::Io(e)) if e.kind() == std::io::ErrorKind::NotFound => {
            let new = Config {
                modules_off: core::modules::ASKED.map(|service| service.id().to_owned()).to_vec(),
                ..Config::default()
            };
            (new, None)
        }
        Err(ReadConfigError::Io(e)) => return recover(e.to_string()),
        Err(ReadConfigError::Parse(e)) => return recover(e.to_string()),
    };
    c.own_channels();
    usergroups::migrate(&mut c.groups);
    // Group files older versions kept inside the settings go to the folder beside them.
    if path == config_path() {
        groups::files_to_disk(&mut c);
        if c.overlay_key.is_empty() {
            c.overlay_key = format!("{:016x}{:016x}", math::secure_u64(), math::secure_u64());
        }
    }
    let mut now = serde_json::to_value(&c).unwrap_or_default();
    if saved.is_none_or(|saved| saved != now) || !keep_as_saved(path).unwrap_or(false) {
        let _ = write_value(path, &mut now);
    }
    (c, None)
}

/// A profile saved before Quick Configure existed was set up already: it reads as done. Whether it was one.
fn mark_setup_done(value: &mut serde_json::Value) -> bool {
    let Some(object) = value.as_object_mut().filter(|o| !o.contains_key("setup_completed")) else {
        return false;
    };
    object.insert("setup_completed".into(), true.into());
    true
}

#[cfg(test)]
fn load_from(path: &Path) -> Config {
    let (config, corrupt) = load_from_with_report(path);
    if let Some(corrupt) = corrupt {
        let err = error::StreamerzError::corrupted_config(&corrupt.path, &corrupt.detail, corrupt.recovered_backup);
        error::record_active("config.corrupted", err);
    }
    config
}

/// Start with Windows: a value under the user's Run registry key.
#[cfg(windows)]
fn autostart(on: bool) -> std::io::Result<()> {
    if DEV_DIR.get().is_some() {
        return Err(std::io::Error::other("Autostart is unavailable in development"));
    }
    let exe = format!("\"{}\"", update::exe().ok_or(std::io::ErrorKind::NotFound)?.display());
    run_at_login("streamerz", on.then_some(exe.as_str()))
}

/// Sets (or, with None, removes) the value `name` of the user's Run key: what Windows starts at login.
#[cfg(windows)]
fn run_at_login(name: &str, command: Option<&str>) -> std::io::Result<()> {
    use windows_sys::Win32::System::Registry::{RegDeleteKeyValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ};
    let w = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (key, name) = (w(RUN_KEY), w(name));
    // SAFETY: NUL-terminated UTF-16 strings that outlive the calls; size is in bytes.
    let err = unsafe {
        match command.map(w) {
            Some(exe) => RegSetKeyValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ptr(),
                REG_SZ,
                exe.as_ptr().cast(),
                (exe.len() * 2) as u32,
            ),
            None => RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr()),
        }
    };
    // 2 = not found: already off.
    match err {
        0 | 2 => Ok(()),
        e => Err(std::io::Error::from_raw_os_error(e as i32)),
    }
}

#[cfg(windows)]
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

/// Start at login: an XDG autostart entry.
#[cfg(not(windows))]
fn autostart(on: bool) -> std::io::Result<()> {
    if DEV_DIR.get().is_some() {
        return Err(std::io::Error::other("Autostart is unavailable in development"));
    }
    use std::io::ErrorKind::NotFound;
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .ok_or(NotFound)?;
    let file = config.join("autostart/streamerz.desktop");
    if !on {
        return match std::fs::remove_file(file) {
            Err(e) if e.kind() == NotFound => Ok(()),
            r => r,
        };
    }
    std::fs::create_dir_all(config.join("autostart"))?;
    let exec = update::launch_line().ok_or(NotFound)?;
    std::fs::write(
        file,
        format!("[Desktop Entry]\nType=Application\nName=Streamerz\nExec={exec}\n"),
    )
}

static DEV_DIR: OnceLock<PathBuf> = OnceLock::new();
static DEV_SOURCE: OnceLock<PathBuf> = OnceLock::new();

/// Where the TikTok extension's files go: next to streamerz.json. A browser keeps loading them after a
/// development process (and its disposable settings) is gone, so a development build's go to the user's
/// cache instead, one folder per settings it cloned: stable across its restarts, apart from a test's
/// scratch settings, and never next to the production settings.
pub(crate) fn extension_folder() -> PathBuf {
    lasting_folder("tiktok-extension")
}

/// Where files another program keeps the path of go, as OBS does with a stinger: next to the settings,
/// or in the cache for a development build (see `extension_folder`).
pub(crate) fn lasting_folder(name: &str) -> PathBuf {
    lasting_folder_for(
        name,
        &config_path(),
        DEV_SOURCE.get().map(PathBuf::as_path),
        dev_cache_dir().as_deref(),
    )
}

fn lasting_folder_for(name: &str, config: &Path, source: Option<&Path>, cache: Option<&Path>) -> PathBuf {
    match (source, cache) {
        (Some(source), Some(cache)) => {
            use sha2::Digest;
            let id = sha2::Sha256::digest(source.to_string_lossy().as_bytes());
            cache.join(fmt::hex(&id[..6])).join(name)
        }
        _ => config.with_file_name(name),
    }
}

/// The cache folder development builds keep across runs.
fn dev_cache_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    #[cfg(not(windows))]
    let base = std::env::var_os("XDG_CACHE_HOME")
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")));
    base.map(|b| b.join("streamerz-dev"))
}
static DEV_LOCK: Mutex<Option<std::fs::File>> = Mutex::new(None);
static DEV_LISTENER: Mutex<Option<std::net::TcpListener>> = Mutex::new(None);

pub(crate) fn take_dev_listener(port: u16) -> Option<std::net::TcpListener> {
    let mut listener = DEV_LISTENER.lock().ok()?;
    if listener.as_ref()?.local_addr().ok()?.port() == port {
        listener.take()
    } else {
        None
    }
}
// Serializes development writes against deleting the temporary directory on shutdown.
pub(crate) static DEV_CACHE_CLOSED: Mutex<bool> = Mutex::new(false);

pub(crate) fn dev_write_guard() -> std::io::Result<Option<std::sync::MutexGuard<'static, bool>>> {
    if DEV_DIR.get().is_none() {
        return Ok(None);
    }
    let guard = DEV_CACHE_CLOSED
        .lock()
        .map_err(|_| std::io::Error::other("development storage lock poisoned"))?;
    if *guard {
        return Err(std::io::Error::other("development storage is closing"));
    }
    Ok(Some(guard))
}

/// Reclaim old abandoned directories only after acquiring their lock.
fn cleanup_stale_dev(base: &Path) {
    let Ok(entries) = std::fs::read_dir(base) else { return };
    for entry in entries.flatten() {
        let name = entry.file_name();
        if !name.to_string_lossy().starts_with("streamerz-dev-") {
            continue;
        }
        let Ok(kind) = entry.file_type() else { continue };
        if !kind.is_dir() {
            continue;
        }
        let Ok(meta) = entry.metadata() else { continue };
        let old = meta
            .modified()
            .ok()
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|age| age.as_secs() > 24 * 60 * 60);
        if !old {
            continue;
        }
        // Only directories with an existing lock are ours. Never create files in a foreign directory.
        let Ok(lock) = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(entry.path().join("instance.lock"))
        else {
            continue;
        };
        if lock.try_lock().is_ok() {
            // Windows cannot remove an open lock file. The directory is already stale and no
            // instance can reuse its unique name while its owner is alive.
            #[cfg(windows)]
            drop(lock);
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

/// Give each development process a private copy before any settings are loaded or saved.
fn prepare_dev(source: &Path) -> std::io::Result<PathBuf> {
    let base = std::env::temp_dir();
    cleanup_stale_dev(&base);
    for n in 0..1000 {
        let dir = base.join(format!("streamerz-dev-{}-{n}", std::process::id()));
        #[cfg_attr(not(unix), allow(unused_mut))]
        let mut builder = std::fs::DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
        match builder.create(&dir) {
            Ok(()) => {
                for name in [
                    "streamerz.json",
                    "streamerz.json.bak",
                    "community.json",
                    "community.changes",
                ] {
                    let from = if name == "streamerz.json" {
                        source.to_path_buf()
                    } else {
                        source.with_file_name(name)
                    };
                    match std::fs::copy(from, dir.join(name)) {
                        Ok(_) => {}
                        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                        Err(e) => {
                            let _ = std::fs::remove_dir_all(&dir);
                            return Err(e);
                        }
                    }
                }
                for name in ["plugins", "groups"] {
                    let from = source.with_file_name(name);
                    if from.exists() {
                        if let Err(e) = storage::copy_tree(&from, &dir.join(name)) {
                            let _ = std::fs::remove_dir_all(&dir);
                            return Err(e);
                        }
                    }
                }
                return Ok(dir);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(std::io::Error::new(
        std::io::ErrorKind::AlreadyExists,
        "no temporary directory available",
    ))
}

pub(crate) fn cleanup_dev() {
    if let Some(dir) = DEV_DIR.get() {
        let Ok(mut closed) = DEV_CACHE_CLOSED.lock() else {
            return;
        };
        *closed = true;
        if let Ok(mut lock) = DEV_LOCK.lock() {
            drop(lock.take());
        }
        if let Some(source) = DEV_SOURCE.get() {
            let stamp = fmt::now_secs().to_string();
            match keep_dev_work(dir, source, &stamp) {
                Ok(Some(kept)) => eprintln!("Kept what this development run made: {}", kept.display()),
                Ok(None) => {}
                // Better a folder left in the temporary directory than work lost.
                Err(e) => {
                    eprintln!(
                        "Could not keep what this development run made ({e}): it stays in {}",
                        dir.display()
                    );
                    return;
                }
            }
        }
        let _ = std::fs::remove_dir_all(dir);
    }
}

/// How many development runs' work is kept.
const DEV_KEPT: usize = 5;

/// A development run works on a copy that goes when it ends. The overlays and files it made or changed
/// are kept beside the settings it came from (`dev-kept/<time>/groups`), so nothing made in one is lost.
fn keep_dev_work(dir: &Path, source: &Path, stamp: &str) -> std::io::Result<Option<PathBuf>> {
    fn changed(now: &Path, before: &Path, out: &Path) -> std::io::Result<bool> {
        if !now.symlink_metadata().is_ok_and(|meta| meta.is_dir()) {
            return Ok(false);
        }
        let mut any = false;
        for entry in std::fs::read_dir(now)? {
            let entry = entry?;
            let (name, kind) = (entry.file_name(), entry.file_type()?);
            let (path, old, to) = (entry.path(), before.join(&name), out.join(&name));
            if kind.is_dir() {
                any |= changed(&path, &old, &to)?;
            } else if kind.is_file() {
                let same = std::fs::metadata(&old)
                    .is_ok_and(|meta| meta.len() == entry.metadata().map_or(0, |m| m.len()))
                    && std::fs::read(&old)? == std::fs::read(&path)?;
                if !same {
                    std::fs::create_dir_all(out)?;
                    std::fs::copy(&path, &to)?;
                    any = true;
                }
            }
        }
        Ok(any)
    }
    let all = source.with_file_name("dev-kept");
    let kept = all.join(stamp);
    if !changed(
        &dir.join("groups"),
        &source.with_file_name("groups"),
        &kept.join("groups"),
    )? {
        return Ok(None);
    }
    let mut runs: Vec<PathBuf> = std::fs::read_dir(&all)?.flatten().map(|entry| entry.path()).collect();
    runs.sort();
    for old in runs.iter().rev().skip(DEV_KEPT) {
        let _ = std::fs::remove_dir_all(old);
    }
    Ok(Some(kept))
}

#[cfg(windows)]
fn attach_parent_console() {
    unsafe {
        extern "system" {
            fn AttachConsole(dw_process_id: u32) -> i32;
        }
        AttachConsole(u32::MAX);
    }
}

fn main() {
    #[cfg(feature = "dev-ui")]
    if std::env::args_os().nth(1).is_some_and(|a| a == "--floating-proof") {
        return streamerz_frontend::floating::proof::run();
    }
    if std::env::args_os().nth(1).is_some_and(|a| a == "--floating-chat") {
        if let Err(error) = streamerz_floating::run(streamerz_frontend::asset) {
            eprintln!("Streamerz: {error}");
            std::process::exit(1);
        }
        return;
    }
    // The audio process (sound.rs): plays what Streamerz pipes to it, nothing else is started.
    let mut args = std::env::args_os();
    if args.nth(1).is_some_and(|a| a == "--sound-output") {
        let device = args.next().and_then(|d| d.into_string().ok()).unwrap_or_default();
        std::process::exit(sound::output_main(&device));
    }
    // In Flatpak, settings and caches stay in the host's folders, shared with every other copy.
    sandbox::use_host_folders();
    if std::env::args_os().any(|arg| arg == "--frontend") {
        let texts = streamerz_frontend::Texts {
            choose: i18n::set,
            lookup: i18n::lookup,
        };
        if let Err(error) = streamerz_frontend::run(texts) {
            eprintln!("Streamerz frontend: {error}");
            std::process::exit(1);
        }
        return;
    }

    #[cfg(windows)]
    if std::env::args_os().len() > 1 {
        attach_parent_console();
    }
    // An MCP server for AI assistants, driving the running instance (mcp.rs); no window.
    if std::env::args_os().any(|a| a == "--mcp") {
        mcp::run();
        return;
    }
    // Scenarios (scenario.rs): the engine alone, on settings of their own in a scratch folder.
    let args: Vec<String> = std::env::args().collect();
    if let Some(i) = args.iter().position(|a| a == "--scenario") {
        let scratch = std::env::temp_dir().join(format!("streamerz-scenario-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&scratch);
        std::env::set_var("STREAMERZ_CONFIG", scratch.join("streamerz.json"));
        let code = scenario::cli(&args[i + 1..]);
        let _ = std::fs::remove_dir_all(&scratch);
        std::process::exit(code);
    }
    // Fast and debug builds can run side by side. Release builds share one OS lock.
    let _instance = if brand::IS_DEV {
        None
    } else {
        let path = default_config_path();
        let dir = path.parent().unwrap_or(Path::new("."));
        let lock = if args.iter().any(|a| a == "--restart-handover") {
            instance::acquire_after_restart(dir)
        } else {
            instance::acquire(dir)
        };
        match lock {
            Ok(lock) => Some(lock),
            // Already running (in the tray, most likely): bring its window up unless started with --hidden.
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                if args.iter().any(|a| a == "--hidden") {
                    return;
                }
                // The tray thread's window answers even when the WebSocket server is off.
                #[cfg(windows)]
                if tray::show_existing() {
                    return;
                }
                if !instance::show_running(&resolve_config_path(path)) {
                    eprintln!("Streamerz could not acquire its instance lock: {e}");
                }
                return;
            }
            Err(e) => {
                eprintln!("Streamerz could not acquire its instance lock: {e}");
                return;
            }
        }
    };
    if !brand::IS_DEV {
        let target = resolve_config_path(default_config_path());
        let chosen = std::fs::read_to_string(location_file())
            .ok()
            .map(|s| resolve_config_path(PathBuf::from(s.trim())))
            .filter(|p| p.is_file());
        if let Some(source) = chosen {
            if let Err(e) = storage::migrate_selected(&source, &target) {
                eprintln!("Streamerz could not migrate settings: {e}");
                return;
            }
        } else if let Some(source) = portable_config() {
            if let Err(e) = storage::migrate(&source, &target) {
                eprintln!("Streamerz could not migrate settings: {e}");
                return;
            }
        }
    }
    if brand::IS_DEV {
        // Resolve the source before selecting the private path. The source is only read.
        let source = explicit_config().unwrap_or_else(default_config_path);
        let _ = DEV_SOURCE.set(source.clone());
        let dir = match prepare_dev(&source) {
            Ok(dir) => dir,
            Err(e) => {
                eprintln!("Streamerz could not create development settings: {e}");
                return;
            }
        };
        let lock = match instance::acquire(&dir) {
            Ok(lock) => lock,
            Err(e) => {
                let _ = std::fs::remove_dir_all(&dir);
                eprintln!("Streamerz could not lock development settings: {e}");
                return;
            }
        };
        if let Ok(mut held) = DEV_LOCK.lock() {
            *held = Some(lock);
        } else {
            eprintln!("Streamerz could not hold development settings lock");
            return;
        }
        secrets::init(&storage::key_source(&source));
        std::env::set_var("STREAMERZ_CONFIG", dir.join("streamerz.json"));
        let _ = DEV_DIR.set(dir);
    }
    if !brand::IS_DEV {
        update::tidy();
    }
    secrets::init(&storage::key_source(&config_path()));
    crash::start();
    say(version());
    // To try the crash report by hand (see DEVELOPING).
    if std::env::var_os("STREAMERZ_CRASH_TEST").is_some() {
        panic!("crash test");
    }
    // The pictures overlay pages may use are the window's own: handed over here, where both meet.
    overlays::pictures(streamerz_frontend::asset);
    backup::on_start();
    let (mut cfg, corrupt_config) = load_from_with_report(&config_path());
    tiktok_bridge::restore_pairing(&mut cfg);
    sound::configure(&cfg.sounds);
    MEMORY_SAVER.store(cfg.memory_saver, std::sync::atomic::Ordering::Relaxed);
    cleanup_first_words();
    if brand::IS_DEV {
        // A local server gives each development instance its own endpoint for the MCP tools.
        let requested = std::env::var("STREAMERZ_DEV_PORT")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(8090);
        let listener = match std::net::TcpListener::bind(("127.0.0.1", requested))
            .or_else(|_| std::net::TcpListener::bind(("127.0.0.1", 0)))
        {
            Ok(listener) => listener,
            Err(e) => {
                eprintln!("Streamerz could not choose a development port: {e}");
                cleanup_dev();
                return;
            }
        };
        cfg.websockets.port = match listener.local_addr() {
            Ok(addr) => addr.port(),
            Err(e) => {
                eprintln!("Streamerz could not read its development port: {e}");
                cleanup_dev();
                return;
            }
        };
        if let Err(e) = listener.set_nonblocking(true) {
            eprintln!("Streamerz could not prepare the development server: {e}");
            cleanup_dev();
            return;
        }
        if let Ok(mut reserved) = DEV_LISTENER.lock() {
            *reserved = Some(listener);
        } else {
            eprintln!("Streamerz could not reserve the development port");
            cleanup_dev();
            return;
        }
        cfg.websockets.address = "127.0.0.1".into();
        cfg.websockets.auto_start = true;
        cfg.spotify.enabled = false;
        cfg.spotify.local_monitor = false;
        cfg.start_hidden = false;
        cfg.http.auto_start = false;
        cfg.udp.auto_start = false;
        for connection in &mut cfg.websockets.connections {
            connection.insert("autoConnect".into(), false.into());
        }
        for server in &mut cfg.websockets.servers {
            server.insert("autoStart".into(), false.into());
        }
        cfg.instance_id.clear();
        if let Err(e) = save_to(&config_path(), &cfg) {
            eprintln!("Streamerz could not save development settings: {e}");
            cleanup_dev();
            return;
        }
    }
    notify::configure(cfg.notifications);
    i18n::set(&cfg.locale);
    if let Some(corrupt) = corrupt_config {
        let err = error::StreamerzError::corrupted_config(&corrupt.path, &corrupt.detail, corrupt.recovered_backup);
        error::record_active("config.corrupted", err);
    }
    fmt::set_shown_as(&cfg.date_format, &cfg.time_format);
    say(format!("config: {}", display_config_path(&config_path())));
    // ponytail: one runtime thread is plenty for a few sockets, and lighter than one per core.
    let rt = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
        Ok(rt) => rt,
        Err(e) => {
            let err = error::StreamerzError::unexpected(format!("Could not start async runtime: {e}"));
            report_error(&err);
            eprintln!("Streamerz: {err}");
            cleanup_dev();
            return;
        }
    };
    let (shell_tx, mut shell_rx) = tokio::sync::mpsc::unbounded_channel();
    let tray_sender = {
        let sender = shell_tx.clone();
        host::Sender::new(move |message| {
            let _ = sender.send(message);
        })
    };
    tray::show_software(cfg.software_render);
    // The desktop's look (dark or light, accent, contrast, motion, palette), followed for the window.
    #[cfg(target_os = "linux")]
    rt.spawn(desktop::follow());
    rt.spawn(tray::run(tray_sender));
    let cfg = Arc::new(watch::channel(cfg).0);
    let engine_cfg = cfg.clone();
    let (cmd_tx, mut cmd_rx) = tokio::sync::mpsc::unbounded_channel::<engine::UiCmd>();
    let crash_tx = cmd_tx.clone();
    // The engine isn't Send (one thread, no locks): it lives in a LocalSet on the runtime thread.
    let backend = move || {
        // Keep the Tokio runtime entered while LocalSet drops so tasks holding zbus streams clean up safely.
        let _enter = rt.enter();
        let local = tokio::task::LocalSet::new();
        local.block_on(&rt, async move {
            let e = engine::Engine::new(engine_cfg.clone(), |c| {
                save_later(c);
            });
            engine::set_current(&e, crash_tx);
            core::status::start(&e);
            e.floating_allowed.set(true);
            core::floating::sync(&e);
            engine::Engine::forget_saved_chat_history();
            e.load_community();
            e.add_builtins();
            crate::emotes::load_local(&e.config());
            if !brand::IS_DEV {
                e.plugins_start();
                e.auto_connect();
                core::cloud::resume_at_start(&e);
                core::ai_assistant::resume_at_start(&e);
            }
            // A login that needs redoing is asked about now, not when something first uses it.
            core::accounts::check_logins(&e, !brand::IS_DEV);
            if !brand::IS_DEV && secrets::is_locked() {
                engine::spawn_secret_recovery(e.clone());
            }
            tokio::task::spawn_local(servers::run(e.clone()));
            if !brand::IS_DEV {
                e.started();
            }
            tokio::task::spawn_local(crash::offer());
            comeback::tell();
            e.watchers();
            if !brand::IS_DEV {
                tokio::task::spawn_local(update::watch(e.clone()));
                e.timers();
            } else {
                tokio::task::spawn_local(core::addons::follow_builds(e.clone()));
            }
            #[cfg(unix)]
            tokio::task::spawn_local(ended(e.clone()));
            core::parent::run(e.clone(), &mut cmd_rx, &mut shell_rx, shell_tx).await;
        });
        drop(local);
        drop(_enter);
    };
    backend();
    cleanup_dev();
}

/// Tests that use the shared log run one at a time.
#[cfg(test)]
static TEST_LOCK: Mutex<()> = Mutex::new(());

/// Whether the tests run under Wine (its ntdll has `wine_get_version`), for the few things Wine does
/// differently from Windows.
#[cfg(all(test, windows))]
fn under_wine() -> bool {
    use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
    let ntdll: Vec<u16> = "ntdll.dll".encode_utf16().chain([0]).collect();
    // SAFETY: a NUL-terminated module name, and a name looked up in a module that is always loaded.
    unsafe { GetProcAddress(GetModuleHandleW(ntdll.as_ptr()), c"wine_get_version".as_ptr().cast()).is_some() }
}

#[cfg(test)]
mod tests {
    /// The window ran out of its 1 MB on Windows and closed, or stayed open and froze.
    #[cfg(windows)]
    #[test]
    fn the_main_thread_has_as_much_stack_as_on_linux() {
        let exe = std::fs::read(std::env::current_exe().unwrap()).unwrap();
        let header = u32::from_le_bytes(exe[0x3c..0x40].try_into().unwrap()) as usize;
        assert_eq!(exe[header..header + 4], *b"PE\0\0");
        let reserved = u64::from_le_bytes(exe[header + 96..header + 104].try_into().unwrap());
        assert_eq!(reserved, 8 << 20);
    }

    /// The leaf crate's `fmt` is a dependency here, where its own `cfg!(test)` is off: its
    /// `test-support` feature keeps these tests in en-US on a machine with a decimal comma too.
    #[test]
    fn tests_format_numbers_in_en_us_whatever_the_machine() {
        assert_eq!(
            crate::fmt::number(crate::fmt::Num::Float(0.5), "0.0").as_deref(),
            Some("0.5")
        );
        assert_eq!(crate::fmt::parse_number("0,5"), None);
    }

    #[test]
    fn tests_write_beside_their_own_settings_never_the_persons() {
        let path = super::config_path();
        assert!(path.starts_with(std::env::temp_dir()), "{}", path.display());
        if let Some(home) = std::env::var_os("HOME") {
            assert!(!path.starts_with(std::path::Path::new(&home).join(".config")));
        }
        // The extension's pairing file goes beside them too.
        assert!(super::extension_folder().starts_with(std::env::temp_dir()));
    }

    #[test]
    fn development_extensions_outlive_disposable_settings_and_keep_release_separate() {
        use std::path::Path;
        let (source, cache) = (
            Path::new("/settings/streamerz.json"),
            Some(Path::new("/cache/streamerz-dev")),
        );
        let a = super::lasting_folder_for(
            "tiktok-extension",
            Path::new("/scratch/run-a/streamerz.json"),
            Some(source),
            cache,
        );
        let b = super::lasting_folder_for(
            "tiktok-extension",
            Path::new("/scratch/run-b/streamerz.json"),
            Some(source),
            cache,
        );
        // Every run of the same settings: one folder, in the cache, never beside the production settings.
        assert_eq!(a, b);
        assert!(a.starts_with("/cache/streamerz-dev") && a.ends_with("tiktok-extension"));
        assert!(!a.starts_with("/settings"));
        // A test's scratch settings get another.
        let scratch = Path::new("/tmp/scratch/streamerz.json");
        assert_ne!(
            a,
            super::lasting_folder_for("tiktok-extension", scratch, Some(scratch), cache)
        );
        // A release build: beside its settings.
        assert_eq!(
            super::lasting_folder_for("tiktok-extension", source, None, cache),
            Path::new("/settings/tiktok-extension")
        );
    }

    #[test]
    fn hidden_streamerz_gives_back_read_only_file_pages_only() {
        let maps = "\
55d0a0000000-55d0a0100000 r--p 00000000 00:1f 123 /opt/Streamerz
55d0a0100000-55d0a0200000 r-xp 00100000 00:1f 123 /opt/Streamerz
55d0a0200000-55d0a0210000 rw-p 00200000 00:1f 123 /opt/Streamerz
55d0a1000000-55d0a2000000 rw-p 00000000 00:00 0 [heap]
7f0000000000-7f0000100000 r-xp 00000000 00:1f 456 /usr/lib/libcrypto.so.3
7f0000100000-7f0000200000 rw-p 00000000 00:00 0
7f0000200000-7f0000201000 r--s 00000000 00:05 789 /SYSV00000000 (deleted)
7ffd00000000-7ffd00002000 r-xp 00000000 00:00 0 [vdso]
";
        assert_eq!(
            super::idle_ranges(maps),
            vec![
                (0x55d0a0000000, 0x55d0a0100000),
                (0x55d0a0100000, 0x55d0a0200000),
                (0x7f0000000000, 0x7f0000100000),
            ]
        );
    }

    use super::*;

    /// Start with Windows writes the Run value Windows reads, and turning it off removes it (twice is fine).
    #[cfg(windows)]
    #[test]
    fn run_at_login_sets_and_removes_the_value() {
        use windows_sys::Win32::System::Registry::HKEY_CURRENT_USER;
        let read = || tray::reg_text(HKEY_CURRENT_USER, RUN_KEY, "streamerz-test");
        run_at_login("streamerz-test", Some(r#""C:\Program Files\Streamerz\Streamerz.exe""#)).unwrap();
        assert_eq!(read().as_deref(), Some(r#""C:\Program Files\Streamerz\Streamerz.exe""#));
        run_at_login("streamerz-test", None).unwrap();
        assert_eq!(read(), None);
        run_at_login("streamerz-test", None).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn stale_cleanup_keeps_locked_and_foreign_directories() {
        let root = std::env::temp_dir().join(format!("streamerz-clean-test-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let active = root.join("streamerz-dev-active");
        let stale = root.join("streamerz-dev-stale");
        let foreign = root.join("streamerz-dev-foreign");
        std::fs::create_dir_all(&foreign).unwrap();
        let held = instance::acquire(&active).unwrap();
        drop(instance::acquire(&stale).unwrap());
        let old = std::time::SystemTime::now() - std::time::Duration::from_secs(2 * 24 * 60 * 60);
        for dir in [&active, &stale, &foreign] {
            std::fs::File::open(dir)
                .unwrap()
                .set_times(std::fs::FileTimes::new().set_modified(old))
                .unwrap();
        }
        cleanup_stale_dev(&root);
        assert!(active.is_dir());
        assert!(!stale.exists());
        assert!(foreign.is_dir());
        drop(held);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn development_copy_is_independent() {
        let root = std::env::temp_dir().join(format!("streamerz-copy-test-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let source = root.join("streamerz.json");
        std::fs::write(&source, b"original").unwrap();
        std::fs::write(root.join("community.json"), b"community").unwrap();
        let first = prepare_dev(&source).unwrap();
        let second = prepare_dev(&source).unwrap();
        assert_ne!(first, second);
        std::fs::write(first.join("streamerz.json"), b"changed").unwrap();
        assert_eq!(std::fs::read(&source).unwrap(), b"original");
        assert_eq!(std::fs::read(second.join("streamerz.json")).unwrap(), b"original");
        assert_eq!(std::fs::read(first.join("community.json")).unwrap(), b"community");
        std::fs::remove_dir_all(first).unwrap();
        std::fs::remove_dir_all(second).unwrap();
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn what_a_development_run_made_is_kept_and_nothing_else() {
        let root = std::env::temp_dir().join(format!("streamerz-kept-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (home, run) = (root.join("home"), root.join("run"));
        for dir in [&home, &run] {
            std::fs::create_dir_all(dir.join("groups/Look")).unwrap();
            std::fs::write(dir.join("groups/Look/old.html"), b"same").unwrap();
        }
        let source = home.join("streamerz.json");
        assert!(
            keep_dev_work(&run, &source, "1").unwrap().is_none(),
            "nothing new, nothing written"
        );
        assert!(!home.join("dev-kept").exists());
        std::fs::create_dir_all(run.join("groups/Mare Alta")).unwrap();
        std::fs::write(run.join("groups/Mare Alta/brb.html"), b"waves").unwrap();
        std::fs::write(run.join("streamerz.json"), b"{}").unwrap();
        for stamp in ["1", "2", "3", "4", "5", "6", "7"] {
            let kept = keep_dev_work(&run, &source, stamp).unwrap().unwrap();
            assert_eq!(std::fs::read(kept.join("groups/Mare Alta/brb.html")).unwrap(), b"waves");
            assert!(!kept.join("groups/Look").exists() && !kept.join("streamerz.json").exists());
        }
        assert_eq!(std::fs::read_dir(home.join("dev-kept")).unwrap().count(), DEV_KEPT);
        assert!(!home.join("dev-kept/1").exists() && home.join("dev-kept/7").exists());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn redacts_credentials() {
        assert_eq!(
            redact(r#"token request failed (HTTP 400): {"access_token":"abc.DEF-1","refresh_token": "x/y=", "ok":1}"#),
            r#"token request failed (HTTP 400): {"access_token":"***","refresh_token": "***", "ok":1}"#
        );
        assert_eq!(
            redact("GET /revoke?client_id=c&token=t%2B1&x=2"),
            "GET /revoke?client_id=c&token=***&x=2"
        );
        assert_eq!(redact("Authorization: Bearer abc123"), "Authorization: Bearer ***");
        assert_eq!(
            redact(r#"{"accessToken":"private","refreshToken":"secret"}"#),
            r#"{"accessToken":"***","refreshToken":"***"}"#
        );
        assert_eq!(
            redact("Twitch: refreshed the bot token"),
            "Twitch: refreshed the bot token"
        );
        assert_eq!(redact("cookie sessionid=zz; tt=1"), "cookie sessionid=***; tt=1");
    }

    #[test]
    fn save_keeps_bak_and_unknown_fields() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::error::clear_all_active_for_test();
        let dir = std::env::temp_dir().join(format!("streamerz-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("streamerz.json");
        // Missing: defaults, written out.
        assert!(load_from(&path).dark);
        assert!(path.exists() && !with(&path, ".bak").exists());
        // Unknown fields survive a save; the previous version becomes the .bak.
        std::fs::write(&path, r#"{"dark":false,"future":[1,2]}"#).unwrap();
        let c = load_from(&path);
        assert!(!c.dark && c.rest["future"] == serde_json::json!([1, 2]));
        assert!(std::fs::read_to_string(with(&path, ".bak")).unwrap().contains("future"));
        assert!(std::fs::read_to_string(&path).unwrap().contains("future"));
        // No temp file left beside it.
        let temp = |e: std::fs::DirEntry| e.file_name().to_string_lossy().starts_with(".streamerz.json.");
        assert!(!std::fs::read_dir(&dir).unwrap().flatten().any(temp));
        // Broken: the .bak is used and the broken file left alone.
        std::fs::write(&path, "{broken").unwrap();
        assert!(!load_from(&path).dark);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{broken");
        crate::error::clear_all_active_for_test();
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A start that changes nothing writes nothing: only the copy a save would have made, once.
    #[test]
    fn settings_are_written_at_start_only_when_they_changed() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (dir, path) = damaged_dir("unchanged");
        load_from(&path);
        let write = |value: &serde_json::Value| {
            // Not as a save lays it out, so a save shows.
            std::fs::write(&path, value.to_string()).unwrap();
            value.to_string()
        };
        let read = |path: &Path| std::fs::read_to_string(path).unwrap();
        let mut value: serde_json::Value = serde_json::from_str(&read(&path)).unwrap();
        value["dark"] = false.into();
        let same = write(&value);
        for _ in 0..2 {
            assert!(!load_from(&path).dark);
            assert_eq!((read(&path), read(&with(&path, ".bak"))), (same.clone(), same.clone()));
        }
        // A setting this version adds, and one the file has as plain text: written back.
        value.as_object_mut().unwrap().remove("dark");
        let older = write(&value);
        load_from(&path);
        assert!(read(&path) != older && read(&path).contains("\"dark\": true"));
        assert_eq!(read(&with(&path, ".bak")), older);
        value = serde_json::from_str(&read(&path)).unwrap();
        value["kick"]["clientSecret"] = "s".into();
        let plain = write(&value);
        load_from(&path);
        assert_ne!(read(&path), plain);
        // Readable by others: a save makes it private again.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            write(&serde_json::to_value(load_from(&path)).unwrap());
            std::fs::set_permissions(&path, PermissionsExt::from_mode(0o644)).unwrap();
            load_from(&path);
            assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_new_profile_starts_setup_and_an_upgraded_one_reads_as_done() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::error::clear_all_active_for_test();
        let (dir, path) = damaged_dir("setup-completed");
        // No file: a new profile, saved with the setup still to do.
        let new = load_from(&path);
        assert!(!new.setup_completed);
        assert_eq!(new.modules_off, ["twitch", "youtube", "kick", "tiktok", "obs"]);
        let saved: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(saved["setup_completed"], false);
        assert!(
            !load_from(&path).setup_completed,
            "a new profile stays unfinished until setup ends"
        );
        // A profile from before Quick Configure: done, and saved so.
        std::fs::write(&path, r#"{"dark":false}"#).unwrap();
        let upgraded = load_from(&path);
        assert!(upgraded.setup_completed);
        assert!(upgraded.modules_off.is_empty(), "everything stays on");
        assert!(std::fs::read_to_string(&path)
            .unwrap()
            .contains("\"setup_completed\": true"));
        // A finished one stays finished.
        std::fs::write(&path, r#"{"setup_completed":true}"#).unwrap();
        assert!(load_from(&path).setup_completed);
        // A damaged profile with no backup is recovered as an existing user's: never ambushed.
        std::fs::write(&path, "{broken").unwrap();
        let _ = std::fs::remove_file(with(&path, ".bak"));
        let (config, report) = load_from_with_report(&path);
        assert!(report.is_some() && config.setup_completed);
        crate::error::clear_all_active_for_test();
        std::fs::remove_dir_all(&dir).unwrap();
    }

    fn damaged_dir(name: &str) -> (PathBuf, PathBuf) {
        let dir = std::env::temp_dir().join(format!("streamerz-{name}-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("streamerz.json");
        (dir, path)
    }

    #[test]
    fn saves_after_recovery_keep_the_damaged_file_and_the_good_bak() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (dir, path) = damaged_dir("damaged-bak");
        let good = br#"{"dark":false,"future":"good"}"#;
        std::fs::write(&path, "{broken").unwrap();
        std::fs::write(with(&path, ".bak"), good).unwrap();
        // An older copy is never written over.
        std::fs::write(with(&path, ".damaged"), "older").unwrap();
        let (mut config, report) = load_from_with_report(&path);
        assert!(report.unwrap().recovered_backup);

        save_to(&path, &config).unwrap();
        assert_eq!(std::fs::read(with(&path, ".damaged")).unwrap(), b"older");
        assert_eq!(std::fs::read(with(&path, ".damaged-1")).unwrap(), b"{broken");
        assert_eq!(std::fs::read(with(&path, ".bak")).unwrap(), good);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let copy = std::fs::metadata(with(&path, ".damaged-1")).unwrap();
            assert_eq!(copy.permissions().mode() & 0o777, 0o600);
        }

        // From then on saves are ordinary ones: the .bak is the previous version again.
        let first = std::fs::read(&path).unwrap();
        config.dark = true;
        save_to(&path, &config).unwrap();
        assert_eq!(std::fs::read(with(&path, ".bak")).unwrap(), first);
        assert_ne!(std::fs::read(&path).unwrap(), first);
        assert_eq!(std::fs::read(with(&path, ".damaged-1")).unwrap(), b"{broken");
        assert!(!with(&path, ".damaged-2").exists());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn saves_after_invalid_utf8_without_a_bak_keep_its_bytes() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (dir, path) = damaged_dir("damaged-utf8");
        std::fs::write(&path, b"\xff\xfe\xfd").unwrap();
        let (config, report) = load_from_with_report(&path);
        assert!(!report.unwrap().recovered_backup);

        save_to(&path, &config).unwrap();
        assert_eq!(std::fs::read(with(&path, ".damaged")).unwrap(), b"\xff\xfe\xfd");
        assert!(!with(&path, ".bak").exists());

        let first = std::fs::read(&path).unwrap();
        save_to(&path, &config).unwrap();
        assert_eq!(std::fs::read(with(&path, ".bak")).unwrap(), first);
        assert_eq!(std::fs::read(with(&path, ".damaged")).unwrap(), b"\xff\xfe\xfd");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn nothing_is_written_while_the_damaged_file_cannot_be_copied() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (dir, path) = damaged_dir("damaged-unreadable");
        let good = br#"{"dark":false}"#;
        // A folder in the file's place can't be read.
        std::fs::create_dir(&path).unwrap();
        std::fs::write(with(&path, ".bak"), good).unwrap();
        let (config, report) = load_from_with_report(&path);
        assert!(report.unwrap().recovered_backup);
        for _ in 0..2 {
            assert!(save_to(&path, &config).is_err());
            assert_eq!(std::fs::read(with(&path, ".bak")).unwrap(), good);
        }
        // Readable again: the next save keeps it and goes through.
        std::fs::remove_dir(&path).unwrap();
        std::fs::write(&path, "{broken").unwrap();
        save_to(&path, &config).unwrap();
        assert_eq!(std::fs::read(with(&path, ".damaged")).unwrap(), b"{broken");
        assert_eq!(std::fs::read(with(&path, ".bak")).unwrap(), good);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn corrupted_config_sets_structured_error_with_bak_and_io_error_recovery() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::error::clear_all_active_for_test();
        let dir = std::env::temp_dir().join(format!("streamerz-corrupt-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("streamerz.json");

        // 1. JSON parse corruption with a valid .bak recovers backup and records active error.
        std::fs::write(&path, r#"{"dark":false}"#).unwrap();
        let _ = load_from(&path);
        std::fs::write(&path, "{broken json").unwrap();
        let recovered = load_from(&path);
        assert!(!recovered.dark);
        let active = crate::error::active_list();
        let entry = active
            .iter()
            .find(|item| item.key == "config.corrupted")
            .expect("config.corrupted recorded");
        assert_eq!(entry.error.code, "config.corrupted");
        assert!(entry.error.description.contains(".bak"));
        assert!(!entry.error.recommendation.is_empty());
        assert_eq!(entry.error.action.as_ref().unwrap().target, "Backups");

        // 2. Non-UTF8 IO read error without .bak falls back to defaults and preserves damaged bytes.
        let io_dir = dir.join("no-bak");
        std::fs::create_dir_all(&io_dir).unwrap();
        let io_path = io_dir.join("streamerz.json");
        std::fs::write(&io_path, b"\xff\xfe\xfd").unwrap();
        let (cfg, report) = load_from_with_report(&io_path);
        assert!(cfg.dark);
        let report = report.expect("corrupted report");
        assert!(!report.recovered_backup);
        assert!(!report.detail.is_empty());
        assert_eq!(std::fs::read(&io_path).unwrap(), b"\xff\xfe\xfd");

        crate::error::clear_all_active_for_test();
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

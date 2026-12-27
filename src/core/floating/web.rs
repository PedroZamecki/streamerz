//! What a web page's window is told. The window itself opens the engine of the system, in a process that knows nothing
//! else: no account, no variable of ours, no way back.
use super::*;

/// The page to show, as options for the window.
pub(super) fn page(e: &Engine, s: &Settings) -> Result<Value, Trouble> {
    if !s.web() {
        return Ok(Value::Null);
    }
    let (url, chat) = if s.content == "overlay" {
        let c = e.config();
        let file = crate::overlays::first_page_of(&c, &s.overlay).ok_or(Trouble::Overlay)?;
        if !c.http.auto_start {
            return Err(Trouble::Overlay);
        }
        (crate::overlays::url(&c, &s.overlay, &file), "")
    } else {
        address(s)
    };
    Ok(
        json!({"id":s.id,"url":url,"zoom":s.zoom,"transparent":s.transparent,"muted":s.muted,"opacity":s.opacity,
        "overlay":s.content=="overlay","chat":chat,"onlyMessages":s.only_messages,"reloadSeconds":s.reload_seconds,"css":s.css,"script":s.script}),
    )
}

/// Only what a program needs to be on this desktop: whatever else Streamerz was started with stays here.
#[cfg(target_os = "linux")]
pub(super) fn alone(command: &mut tokio::process::Command) {
    command.env_clear();
    for key in [
        "DISPLAY",
        "WAYLAND_DISPLAY",
        "XDG_RUNTIME_DIR",
        "XAUTHORITY",
        "HOME",
        "LANG",
        "PATH",
        "PULSE_SERVER",
        "LD_LIBRARY_PATH",
        "LIBGL_ALWAYS_SOFTWARE",
    ] {
        if let Some(v) = std::env::var_os(key) {
            command.env(key, v);
        }
    }
    // WebKit's sandbox interposes xdg-dbus-proxy on the desktop bus. Never
    // copy an autolaunch command or a remote address into the helper.
    if let Ok(bus) = std::env::var("DBUS_SESSION_BUS_ADDRESS") {
        if bus.starts_with("unix:path=/") && !bus.contains(';') && !std::path::Path::new("/.flatpak-info").exists() {
            command.env("DBUS_SESSION_BUS_ADDRESS", bus);
        }
    }
    command.env("GSETTINGS_BACKEND", "memory").env("NO_AT_BRIDGE", "1");
}

/// Recognize exact hosts and routes only. A channel link stays a normal page
/// until the person asks for chat. Never forward its query to another URL.
fn address(s: &Settings) -> (String, &'static str) {
    let plain = || (s.url.clone(), "");
    let Ok((_, host, _, path)) = crate::http::parse(&s.url) else {
        return plain();
    };
    let host = host.to_ascii_lowercase();
    let host = host.strip_prefix("www.").or(host.strip_prefix("m.")).unwrap_or(&host);
    let (route, query) = path.split_once('?').unwrap_or((&path, ""));
    let parts: Vec<_> = route.trim_matches('/').split('/').collect();
    let valid = |id: &str| {
        !id.is_empty()
            && id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
    };
    let param = |name: &str| {
        query
            .split('&')
            .find_map(|p| p.split_once('=').filter(|(key, _)| *key == name).map(|(_, v)| v))
    };
    match (host, parts.as_slice()) {
        ("twitch.tv", ["popout", _, "chat"] | ["embed", _, "chat"]) => {
            let mut url = s.url.clone();
            if s.transparent && !query.split('&').any(|arg| arg.split('=').next() == Some("darkpopout")) {
                let end = url.find('#').unwrap_or(url.len());
                let flag = if url[..end].contains('?') {
                    "&darkpopout"
                } else {
                    "?darkpopout"
                };
                url.insert_str(end, flag);
            }
            (url, "twitch")
        }
        ("twitch.tv", [name])
            if s.channel_chat
                && valid(name)
                && !["directory", "settings", "downloads", "search", "videos"].contains(name) =>
        {
            (
                format!(
                    "https://www.twitch.tv/popout/{name}/chat?popout={}",
                    if s.transparent { "&darkpopout" } else { "" }
                ),
                "twitch",
            )
        }
        ("kick.com", ["popout", _, "chat"] | [_, "chatroom"]) => (s.url.clone(), "kick"),
        ("kick.com", [name])
            if s.channel_chat && valid(name) && !["browse", "following", "category", "search"].contains(name) =>
        {
            (format!("https://kick.com/popout/{name}/chat"), "kick")
        }
        ("youtube.com", ["live_chat" | "live_chat_replay"]) => (s.url.clone(), "youtube"),
        ("youtube.com" | "youtu.be", _) if s.channel_chat => {
            let id = match (host, parts.as_slice()) {
                ("youtu.be", [id]) | (_, ["live" | "embed", id]) => Some(*id),
                (_, ["watch"]) => param("v"),
                _ => None,
            };
            id.filter(|id| valid(id))
                .map(|id| {
                    (
                        format!("https://www.youtube.com/live_chat?v={id}&is_popout=1"),
                        "youtube",
                    )
                })
                .unwrap_or_else(plain)
        }
        _ => plain(),
    }
}

/// A muted window should never ask someone to install audio support.
pub(super) fn plays(s: &Settings) -> bool {
    s.web() && !s.muted
}

/// WebKit plays through this package, and nothing else can take its place.
#[cfg(target_os = "linux")]
pub(super) fn player() -> &'static str {
    match crate::voice::distribution() {
        "arch" => "gst-plugins-good",
        "fedora" => "gstreamer1-plugins-good",
        "suse" => "gstreamer-plugins-good",
        _ => "gstreamer1.0-plugins-good",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_unmuted_pages_ask_for_a_player() {
        for (content, url) in [
            ("web", "https://example.com"),
            ("web", "https://twitch.tv/popout/name/chat"),
            ("overlay", ""),
            ("text", ""),
        ] {
            let mut s = Settings {
                content: content.into(),
                url: url.into(),
                ..Default::default()
            };
            assert!(!plays(&s));
            s.muted = false;
            assert_eq!(plays(&s), content != "text");
        }
    }

    #[test]
    fn channels_are_opt_in_and_popouts_keep_queries_and_fragments() {
        let mut s = Settings {
            url: "https://twitch.tv/name".into(),
            ..Default::default()
        };
        assert_eq!(address(&s).0, s.url);
        s.channel_chat = true;
        assert_eq!(
            address(&s).0,
            "https://www.twitch.tv/popout/name/chat?popout=&darkpopout"
        );
        s.url = "https://www.twitch.tv/popout/name/chat?popout=#end".into();
        assert!(address(&s).0.ends_with("popout=&darkpopout#end"));
        s.transparent = false;
        assert_eq!(address(&s).0, s.url);
        for (url, kind) in [
            ("twitch.tv.example/name", ""),
            ("kick.com/kim", "kick"),
            ("www.youtube.com/watch?v=abc-12", "youtube"),
            ("youtu.be/id", "youtube"),
            ("m.youtube.com/live/abc", "youtube"),
            ("kick.com/browse", ""),
            ("twitch.tv/directory", ""),
            ("www.tiktok.com/@name/live", ""),
            ("youtube.com/watch?v=%23", ""),
        ] {
            s.url = format!("https://{url}");
            assert_eq!(address(&s).1, kind);
        }
    }
}

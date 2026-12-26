//! What a web page's window is told. The window itself opens the engine of the system, in a process that knows nothing
//! else: no account, no variable of ours, no way back.
use super::*;

/// The page to show, as options for the window.
pub(super) fn page(e: &Engine, s: &Settings) -> Result<Value, Trouble> {
    if !s.web() {
        return Ok(Value::Null);
    }
    let url = if s.content == "overlay" {
        let c = e.config();
        let file = crate::overlays::first_page_of(&c, &s.overlay).ok_or(Trouble::Overlay)?;
        if !c.http.auto_start {
            return Err(Trouble::Overlay);
        }
        crate::overlays::url(&c, &s.overlay, &file)
    } else {
        s.url.clone()
    };
    Ok(
        json!({"url":url,"zoom":s.zoom,"transparent":s.transparent,"muted":s.muted,"opacity":s.opacity,
        "reloadSeconds":s.reload_seconds,"css":s.css,"script":s.script}),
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
    command.env("GSETTINGS_BACKEND", "memory").env("NO_AT_BRIDGE", "1");
}

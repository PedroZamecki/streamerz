//! Connection and resource health: the theme's state colours (`theme::health`) and Lucide icons.
use gpui_kit::{App, Hsla};

pub fn appearance(state: &str, cx: &App) -> (&'static str, Hsla) {
    let icon = match state {
        "up" => "circle-check",
        "down" | "attention" => "circle-alert",
        "busy" => "loader-circle",
        "unset" => "circle-dashed",
        "locked" => "lock",
        "standby" => "moon",
        _ => "circle-off",
    };
    (icon, crate::theme::health(state, cx))
}

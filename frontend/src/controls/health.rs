//! Connection and resource health: the theme's state colours (`theme::health`) and Lucide icons.
use gpui_kit::component::ActiveTheme;
use gpui_kit::{div, px, relative, App, Hsla, IntoElement, ParentElement, Styled};

/// How far something under way is, `percent` of its width.
pub fn bar(percent: f32, cx: &App) -> impl IntoElement {
    div()
        .w_full()
        .h(px(6.))
        .rounded(px(3.))
        .bg(cx.theme().muted)
        .overflow_hidden()
        .child(
            div()
                .h_full()
                .w(relative(percent.clamp(0., 100.) / 100.))
                .rounded(px(3.))
                .bg(cx.theme().primary),
        )
}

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

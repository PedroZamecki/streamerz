//! Streamerz's shared zinc palette, applied to the component family once. A window that follows the
//! desktop takes its accent and, when the desktop has one (an Omarchy theme, a KDE colour scheme), its
//! palette instead, deriving the tones the palette doesn't name and keeping every text and icon colour
//! readable on what it is drawn on (WCAG contrast). High contrast makes quiet text and lines stronger.
use gpui_kit::component::{input::CursorBlink, Theme, ThemeMode};
use gpui_kit::{px, rgb, App, Global, Hsla, Rgba};
use streamerz_common::color::{fix_contrast, mix, parse_hex, Rgb, Tones};

pub use streamerz_common::color::Look;

/// The caret of a text box, and how long after the last key it stops blinking.
const BLINK: std::time::Duration = std::time::Duration::from_millis(500);
const BLINKS: std::time::Duration = std::time::Duration::from_secs(5);

fn hsla(c: Rgb) -> Hsla {
    Rgba {
        r: c[0],
        g: c[1],
        b: c[2],
        a: 1.,
    }
    .into()
}

/// The tones in use, kept by the app.
struct Applied(Tones);

impl Global for Applied {}

/// The look in use: the zinc colours for this mode until a look is applied.
fn tones(cx: &App) -> Tones {
    use gpui_kit::component::ActiveTheme;
    cx.try_global::<Applied>()
        .map(|applied| applied.0)
        .unwrap_or_else(|| Tones::of(&Look::zinc(cx.theme().is_dark())))
}

/// Applies Streamerz's zinc colours, dark or light (tests).
#[cfg(all(test, feature = "test-support"))]
pub fn apply(dark: bool, cx: &mut App) {
    apply_look(&Look::zinc(dark), cx);
}

/// Applies the backend's `appearance` (and its motion) when it differs from the look in use.
pub fn follow(appearance: &serde_json::Value, cx: &mut App) {
    cx.set_reduce_motion(appearance["animations"] == false);
    let look = Look::from_appearance(appearance);
    if cx.try_global::<Applied>().map(|applied| applied.0.look) != Some(look) {
        apply_look(&look, cx);
    }
}

pub fn apply_look(look: &Look, cx: &mut App) {
    let t = Tones::of(look);
    let dark = look.dark;
    let desktop = look.palette.is_some();
    Theme::change(if dark { ThemeMode::Dark } else { ThemeMode::Light }, None, cx);
    Theme::update(cx, |theme| {
        theme.scrollbar_mode = gpui_kit::component::scroll::ScrollbarMode::Always;
        // Every blink draws the window: it stops when nothing is typed for a while, and the caret stays.
        theme.cursor_blink = CursorBlink::blinking(BLINK).with_idle_timeout(BLINKS);
        theme.font_size = px(13.);
        theme.font_family = "Streamerz Sans".into();
        let colors = &mut theme.colors;
        colors.background = hsla(t.background);
        colors.foreground = hsla(t.foreground);
        colors.border = hsla(t.border);
        colors.muted = hsla(t.muted);
        colors.muted_foreground = hsla(t.muted_foreground);
        // The window behind a dialog is dimmed.
        colors.overlay = gpui_kit::hsla(0., 0., 0., if dark { 0.5 } else { 0.3 });
        colors.accent = colors.muted;
        colors.accent_foreground = colors.foreground;
        colors.sidebar = hsla(t.sidebar);
        colors.table = hsla(t.table);
        colors.table_head = colors.background;
        colors.table_head_foreground = colors.muted_foreground;
        colors.table_row_border = colors.table;
        colors.table_even = colors.table;
        colors.table_active = colors.muted;
        colors.table_hover = colors.muted;
        colors.list_active = colors.muted;
        colors.list_active_border = colors.muted;
        colors.list_hover = colors.muted;
        colors.primary = hsla(t.primary);
        colors.primary_foreground = hsla(t.primary_foreground);
        colors.switch = hsla(t.switch);
        colors.switch_thumb = rgb(0xffffff).into();
        colors.button = hsla(t.button);
        colors.input = hsla(t.input);
        colors.button_foreground = colors.foreground;
        if look.accent.is_some() || desktop {
            let primary = t.primary;
            colors.primary_hover = hsla(mix(primary, t.foreground, 0.12));
            colors.primary_active = hsla(mix(primary, t.background, 0.15));
            colors.button_primary = colors.primary;
            colors.button_primary_hover = colors.primary_hover;
            colors.button_primary_active = colors.primary_active;
            colors.button_primary_foreground = colors.primary_foreground;
            colors.ring = colors.primary;
            colors.link = hsla(t.link);
            colors.link_hover = colors.link;
            colors.link_active = colors.link;
            colors.selection = colors.primary.opacity(0.35);
        }
        // A desktop palette replaces the toolkit's own greys too, so menus and lists match.
        if desktop {
            colors.popover = hsla(mix(t.background, t.foreground, if dark { 0.04 } else { 0. }));
            colors.popover_foreground = colors.foreground;
            colors.secondary = colors.muted;
            colors.secondary_hover = hsla(mix(t.muted, t.foreground, 0.06));
            colors.secondary_active = hsla(mix(t.muted, t.foreground, 0.1));
            colors.secondary_foreground = colors.foreground;
            colors.list = colors.table;
            colors.list_even = colors.table;
            colors.list_head = colors.background;
            colors.caret = colors.foreground;
            colors.scrollbar = gpui_kit::hsla(0., 0., 0., 0.);
            colors.scrollbar_thumb = hsla(mix(t.background, t.foreground, 0.3));
            colors.scrollbar_thumb_hover = hsla(mix(t.background, t.foreground, 0.45));
            colors.sidebar_foreground = hsla(t.nav_foreground);
            colors.sidebar_accent = hsla(t.nav_selected);
            colors.sidebar_accent_foreground = colors.foreground;
            colors.sidebar_border = hsla(t.sidebar_border);
            colors.danger = hsla(t.down);
            colors.success = hsla(t.up);
            colors.warning = hsla(t.busy);
            colors.info = hsla(t.standby);
        }
    });
    cx.set_global(Applied(t));
    cx.refresh_windows();
}

/// Page title (H1) size and line height.
pub const FONT_PAGE_TITLE: f32 = 18.;
pub const LINE_PAGE_TITLE: f32 = 24.;
/// Section heading (H2) size and line height.
pub const FONT_SECTION_TITLE: f32 = 15.;
pub const LINE_SECTION_TITLE: f32 = 20.;
/// Primary body, label, and subtitle size and line height.
pub const FONT_BODY: f32 = 13.;
pub const LINE_BODY: f32 = 18.;
/// Caption, table header, and helper description size and line height.
pub const FONT_CAPTION: f32 = 12.;
pub const LINE_CAPTION: f32 = 16.;
/// Micro badge and sidebar group label size and line height.
pub const FONT_MICRO: f32 = 11.;
pub const LINE_MICRO: f32 = 14.;
/// Standard spacing rhythm tokens.
pub const SPACE_XS: f32 = 4.;
pub const SPACE_SM: f32 = 8.;
pub const SPACE_MD: f32 = 12.;
pub const SPACE_LG: f32 = 16.;
/// Outer horizontal and vertical gutters for the page content frame.
pub const PAGE_PAD_X: f32 = SPACE_LG;
pub const PAGE_PAD_TOP: f32 = SPACE_LG;
pub const PAGE_PAD_BOTTOM: f32 = SPACE_MD;
/// Vertical rhythm between major sections on a page.
pub const SECTION_GAP: f32 = SPACE_LG;
/// Height of a button, an input and a table row.
pub const CONTROL_HEIGHT: f32 = 28.;
/// Height of a button in a dense row (a bordered 28px row has 26px inside).
pub const DENSE_CONTROL_HEIGHT: f32 = 26.;
/// Height of a sidebar item (the list has 25 pages, so it is tighter than a button).
pub const NAV_ITEM_HEIGHT: f32 = 24.;
/// The sidebar's width, open and folded to icons.
pub const SIDEBAR_WIDTH: f32 = 176.;
pub const SIDEBAR_FOLDED_WIDTH: f32 = 52.;

/// The bright text of headings: near white on dark, near black on light.
pub fn strong(cx: &App) -> gpui_kit::Hsla {
    hsla(tones(cx).strong)
}

/// The quiet text of descriptions and table headers.
pub fn quiet(cx: &App) -> gpui_kit::Hsla {
    hsla(tones(cx).quiet)
}

/// A colour somebody else picked (a viewer's name, a cheer), as text: the same hue, moved just enough to read on
/// every row of a list. None when it isn't a colour.
pub fn text_from(hex: &str, cx: &App) -> Option<gpui_kit::Hsla> {
    name_tone(hex, &tones(cx)).map(hsla)
}

/// The pointed-at row is the hardest one: the darkest of the light rows and the lightest of the dark ones.
fn name_tone(hex: &str, tones: &Tones) -> Option<Rgb> {
    let ratio = if tones.look.contrast { 7. } else { 4.5 };
    parse_hex(&format!("#{}", hex.trim_start_matches('#'))).map(|colour| fix_contrast(colour, tones.row_hover, ratio))
}

/// Muted icon tone inside buttons and headers.
pub fn icon_tone(cx: &App) -> gpui_kit::Hsla {
    hsla(tones(cx).icon)
}

/// Inactive navigation item foreground.
pub fn nav_foreground(cx: &App) -> gpui_kit::Hsla {
    hsla(tones(cx).nav_foreground)
}

/// Active navigation item background.
pub fn nav_selected_bg(cx: &App) -> gpui_kit::Hsla {
    hsla(tones(cx).nav_selected)
}

/// Subtle divider inside the sidebar (between folded groups and above the footer).
pub fn nav_divider(cx: &App) -> gpui_kit::Hsla {
    hsla(tones(cx).nav_divider)
}

/// Right edge border of the sidebar.
pub fn sidebar_border(cx: &App) -> gpui_kit::Hsla {
    hsla(tones(cx).sidebar_border)
}

/// Two quiet shades of the current palette behind transparent preview pixels.
pub fn preview_checker(cx: &App) -> (Hsla, Hsla) {
    let tones = tones(cx);
    (
        hsla(mix(tones.background, tones.foreground, 0.08)),
        hsla(mix(tones.background, tones.foreground, 0.16)),
    )
}

/// Surface fill for standalone list/setting/connection rows.
pub fn row_surface(cx: &App) -> gpui_kit::Hsla {
    hsla(tones(cx).row)
}

/// Hover fill for standalone list/setting/connection rows.
pub fn row_surface_hover(cx: &App) -> gpui_kit::Hsla {
    hsla(tones(cx).row_hover)
}

/// Border color for standalone list/setting/connection rows.
pub fn row_border(cx: &App) -> gpui_kit::Hsla {
    hsla(tones(cx).row_border)
}

/// Pill and micro badge background.
pub fn badge_bg(cx: &App) -> gpui_kit::Hsla {
    hsla(tones(cx).badge)
}

/// Accent foreground for locations, endpoints, and detail links.
pub fn link_color(cx: &App) -> gpui_kit::Hsla {
    hsla(tones(cx).link)
}

/// Height of a header row inside a page: a table head, a chat column head, a short bar.
pub const HEADER_ROW_HEIGHT: f32 = 24.;

/// A health state's colour (see `controls/health.rs`).
pub fn health(state: &str, cx: &App) -> Hsla {
    let t = tones(cx);
    hsla(match state {
        "up" => t.up,
        "down" => t.down,
        "busy" | "attention" | "locked" => t.busy,
        "standby" => t.standby,
        _ => t.unset,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use streamerz_common::color::{contrast, from_hex, luminance, readable};

    #[test]
    fn without_the_desktop_the_zinc_colours_stay_as_they_were_and_quiet_text_reads() {
        let dark = Tones::of(&Look::zinc(true));
        assert_eq!(dark.background, from_hex(0x18181b));
        for tones in [Tones::of(&Look::zinc(true)), Tones::of(&Look::zinc(false))] {
            assert!(contrast(tones.quiet, tones.background) >= 4.5);
            assert!(contrast(tones.muted_foreground, tones.background) >= 4.5);
            // Only just: the zinc greys stay as close as they can.
            assert!(contrast(tones.quiet, tones.background) < 5.2);
        }
        assert_eq!(dark.primary, from_hex(0x3b82f6));
        assert_eq!(dark.primary_foreground, [1.; 3]);
        let light = Tones::of(&Look::zinc(false));
        assert_eq!(light.table, from_hex(0xffffff));
        assert_eq!(light.link, from_hex(0x1d4ed8));
        let look = Look::from_appearance(
            &json!({"dark": true, "animations": true, "contrast": false, "accent": null, "palette": null}),
        );
        assert_eq!(look, Look::zinc(true));
    }

    // Lavender and mint names were nearly white on white in the light window.
    #[test]
    fn a_viewers_colour_reads_in_both_windows_and_a_good_one_stays() {
        for dark in [true, false] {
            let tones = Tones::of(&Look::zinc(dark));
            for hex in [
                "#e6e6fa", "#98ff98", "#ffff00", "#00ffff", "#ffffff", "#0000ff", "#000000", "5f9ea0",
            ] {
                let name = name_tone(hex, &tones).unwrap();
                for on in [tones.table, tones.background, tones.row_hover] {
                    assert!(contrast(name, on) >= 4.5, "{hex} on {on:?}");
                }
            }
        }
        assert_eq!(
            name_tone("#b22222", &Tones::of(&Look::zinc(false))),
            Some(from_hex(0xb22222))
        );
        assert_eq!(name_tone("", &Tones::of(&Look::zinc(true))), None);
    }

    #[test]
    fn the_desktop_accent_colours_buttons_and_links_and_stays_readable() {
        // A pale yellow accent: dark text on its buttons, and darkened for links on a light window.
        let look = Look::from_appearance(&json!({"dark": false, "accent": "#f9e2af"}));
        let tones = Tones::of(&look);
        assert_eq!(tones.primary, from_hex(0xf9e2af));
        assert_eq!(tones.primary_foreground, [0.; 3]);
        assert!(contrast(tones.link, tones.background) >= 4.5);
        // A deep blue accent on a dark window: white text, and lightened for links.
        let tones = Tones::of(&Look::from_appearance(&json!({"dark": true, "accent": "#1e3a8a"})));
        assert_eq!(tones.primary_foreground, [1.; 3]);
        assert!(contrast(tones.link, tones.background) >= 4.5);
    }

    fn catppuccin(contrast: bool) -> Tones {
        Tones::of(&Look::from_appearance(&json!({
            "dark": true, "contrast": contrast, "accent": "#89b4fa",
            "palette": {"background": "#1e1e2e", "foreground": "#cdd6f4", "sidebar": "#161622", "table": "#101019",
                        "raised": "#313244", "red": "#f38ba8", "green": "#a6e3a1"}
        })))
    }

    #[test]
    fn a_desktop_palette_paints_the_window_and_every_text_stays_readable() {
        let tones = catppuccin(false);
        assert_eq!(tones.background, from_hex(0x1e1e2e));
        assert_eq!(tones.sidebar, from_hex(0x161622));
        assert_eq!(tones.muted, from_hex(0x313244));
        assert_eq!(tones.down, from_hex(0xf38ba8), "the theme's own red, readable already");
        assert_eq!(tones.primary, from_hex(0x89b4fa));
        for (name, colour, ratio) in [
            ("quiet", tones.quiet, 4.5),
            ("muted text", tones.muted_foreground, 4.5),
            ("navigation", tones.nav_foreground, 4.5),
            ("icons", tones.icon, 4.5),
            ("links", tones.link, 4.5),
            ("up", tones.up, 3.),
            ("busy", tones.busy, 3.),
            ("standby", tones.standby, 3.),
        ] {
            assert!(
                contrast(colour, tones.background) >= ratio,
                "{name}: {}",
                contrast(colour, tones.background)
            );
        }
        // A light palette with no surfaces named: they're derived, lighter than the window.
        let light = Tones::of(&Look::from_appearance(
            &json!({"dark": false, "palette": {"background": "#eff1f5", "foreground": "#4c4f69"}}),
        ));
        assert!(luminance(light.table) > luminance(light.background));
        assert!(contrast(light.quiet, light.background) >= 4.5);
    }

    #[test]
    fn high_contrast_makes_quiet_text_and_lines_stronger() {
        let (normal, strong) = (catppuccin(false), catppuccin(true));
        assert!(contrast(strong.quiet, strong.background) >= 7.);
        assert!(contrast(strong.border, strong.background) > contrast(normal.border, normal.background));
        assert!(contrast(strong.link, strong.background) >= 7.);
        let zinc = Tones::of(&Look {
            contrast: true,
            ..Look::zinc(true)
        });
        assert!(contrast(zinc.quiet, zinc.background) >= 7.);
        assert!(contrast(zinc.link, zinc.background) >= 7.);
    }

    #[test]
    fn readable_never_makes_a_colour_less_readable() {
        for on in [[0.; 3], [1.; 3], from_hex(0x1e1e2e), from_hex(0xeff1f5)] {
            for colour in [[0.5; 3], from_hex(0xf9e2af), from_hex(0x1e3a8a), on] {
                let out = readable(colour, on, 4.5);
                assert!(contrast(out, on) >= 4.5 || out == [0.; 3] || out == [1.; 3]);
                assert!(contrast(out, on) >= contrast(colour, on) - 1e-4);
            }
        }
    }
}

//! Streamerz's shared zinc palette, applied to the component family once. A window that follows the
//! desktop takes its accent and, when the desktop has one (an Omarchy theme, a KDE colour scheme), its
//! palette instead, deriving the tones the palette doesn't name and keeping every text and icon colour
//! readable on what it is drawn on (WCAG contrast). High contrast makes quiet text and lines stronger.
use gpui_kit::component::{Theme, ThemeMode};
use gpui_kit::{px, rgb, App, Global, Hsla, Rgba};

/// A colour as red, green and blue from 0 to 1 (sRGB).
type Rgb = [f32; 3];

fn from_hex(n: u32) -> Rgb {
    [
        ((n >> 16) & 255) as f32 / 255.,
        ((n >> 8) & 255) as f32 / 255.,
        (n & 255) as f32 / 255.,
    ]
}

fn parse(text: &serde_json::Value) -> Option<Rgb> {
    let hex = text.as_str()?.strip_prefix('#')?;
    (hex.len() == 6)
        .then(|| u32::from_str_radix(hex, 16).ok())
        .flatten()
        .map(from_hex)
}

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t)
}

fn luminance(c: Rgb) -> f32 {
    let channel = |c: f32| {
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(c[0]) + 0.7152 * channel(c[1]) + 0.0722 * channel(c[2])
}

/// WCAG contrast ratio, from 1 to 21.
fn contrast(a: Rgb, b: Rgb) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// `colour`, moved toward white or black (away from `on`) just enough to reach `ratio` against `on`.
fn readable(colour: Rgb, on: Rgb, ratio: f32) -> Rgb {
    let target = if luminance(on) < 0.5 { [1.; 3] } else { [0.; 3] };
    (0..=20)
        .map(|step| mix(colour, target, step as f32 / 20.))
        .find(|candidate| contrast(*candidate, on) >= ratio)
        .unwrap_or(target)
}

fn hsla(c: Rgb) -> Hsla {
    Rgba {
        r: c[0],
        g: c[1],
        b: c[2],
        a: 1.,
    }
    .into()
}

/// A desktop palette, as `host::appearance` sends it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    background: Rgb,
    foreground: Rgb,
    sidebar: Option<Rgb>,
    table: Option<Rgb>,
    raised: Option<Rgb>,
    red: Option<Rgb>,
    green: Option<Rgb>,
    yellow: Option<Rgb>,
    blue: Option<Rgb>,
}

/// How the window should look: the backend's `appearance`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub dark: bool,
    pub contrast: bool,
    accent: Option<Rgb>,
    palette: Option<Palette>,
}

impl Look {
    /// Streamerz's own zinc colours.
    pub fn zinc(dark: bool) -> Self {
        Self {
            dark,
            contrast: false,
            accent: None,
            palette: None,
        }
    }

    pub fn from_appearance(value: &serde_json::Value) -> Self {
        let p = &value["palette"];
        let palette = parse(&p["background"])
            .zip(parse(&p["foreground"]))
            .map(|(background, foreground)| Palette {
                background,
                foreground,
                sidebar: parse(&p["sidebar"]),
                table: parse(&p["table"]),
                raised: parse(&p["raised"]),
                red: parse(&p["red"]),
                green: parse(&p["green"]),
                yellow: parse(&p["yellow"]),
                blue: parse(&p["blue"]),
            });
        Self {
            dark: value["dark"].as_bool().unwrap_or(true),
            contrast: value["contrast"].as_bool().unwrap_or(false),
            accent: parse(&value["accent"]),
            palette,
        }
    }
}

/// Every colour the window paints with, worked out once per look.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tones {
    look: Look,
    background: Rgb,
    foreground: Rgb,
    border: Rgb,
    muted: Rgb,
    muted_foreground: Rgb,
    sidebar: Rgb,
    table: Rgb,
    primary: Rgb,
    primary_foreground: Rgb,
    switch: Rgb,
    button: Rgb,
    input: Rgb,
    strong: Rgb,
    quiet: Rgb,
    icon: Rgb,
    nav_foreground: Rgb,
    nav_selected: Rgb,
    nav_divider: Rgb,
    sidebar_border: Rgb,
    row: Rgb,
    row_hover: Rgb,
    row_border: Rgb,
    badge: Rgb,
    link: Rgb,
    /// Health: up, down, busy (and attention, locked), unset (and off), standby.
    up: Rgb,
    down: Rgb,
    busy: Rgb,
    unset: Rgb,
    standby: Rgb,
}

impl Global for Tones {}

impl Tones {
    pub fn of(look: &Look) -> Self {
        let mut tones = match &look.palette {
            Some(palette) => Self::desktop(look, palette),
            None => Self::zinc(look),
        };
        if let Some(accent) = look.accent {
            tones.primary = accent;
            tones.link = readable(accent, tones.background, 4.5);
        }
        if look.contrast {
            tones.link = readable(tones.link, tones.background, 7.);
        }
        // Text on a primary button: white, unless the colour is too pale for it (WCAG 3:1 for UI text).
        tones.primary_foreground = if contrast([1.; 3], tones.primary) >= 3. {
            [1.; 3]
        } else {
            [0.; 3]
        };
        tones
    }

    /// The zinc palette (its values unchanged when nothing else is asked for).
    fn zinc(look: &Look) -> Self {
        let pick = |dark: u32, light: u32| from_hex(if look.dark { dark } else { light });
        let mut tones = Self {
            look: *look,
            background: pick(0x18181b, 0xf4f4f5),
            foreground: pick(0xf4f4f5, 0x09090b),
            border: pick(0x3f3f46, 0xd4d4d8),
            muted: pick(0x27272a, 0xe4e4e7),
            muted_foreground: pick(0x919196, 0x71717a),
            sidebar: pick(0x101013, 0xf9f9fa),
            table: pick(0x09090b, 0xffffff),
            primary: pick(0x3b82f6, 0x2563eb),
            primary_foreground: [1.; 3],
            switch: pick(0x4f4f51, 0xb9b9ba),
            button: pick(0x2e2e30, 0xdcdcdd),
            input: pick(0x4f4f51, 0xb5b5b5),
            strong: pick(0xf4f4f5, 0x09090b),
            quiet: pick(0x7e7e80, 0x848485),
            icon: pick(0xbdbdbe, 0x434345),
            nav_foreground: pick(0xb4b4b5, 0x4c4c4d),
            nav_selected: pick(0x2b2b2e, 0xdcdcdd),
            nav_divider: pick(0x2b2b2e, 0xdcdcdd),
            sidebar_border: pick(0x2b2b2e, 0xd4d4d8),
            row: pick(0x18181b, 0xf4f4f5),
            row_hover: pick(0x222226, 0xebebee),
            row_border: pick(0x27272a, 0xe4e4e7),
            badge: pick(0x27272a, 0xe4e4e7),
            link: pick(0x93c5fd, 0x1d4ed8),
            up: pick(0x3cb371, 0x166534),
            down: pick(0xe06050, 0xb91c1c),
            busy: pick(0xe0a830, 0x92400e),
            unset: pick(0x999999, 0x52525b),
            standby: pick(0x64b5f6, 0x1d4ed8),
        };
        // Quiet text reads at WCAG AA (4.5:1) on the window: the original greys fell just short of it.
        tones.quiet = readable(tones.quiet, tones.background, 4.5);
        tones.muted_foreground = readable(tones.muted_foreground, tones.background, 4.5);
        if look.contrast {
            tones.quiet = readable(tones.quiet, tones.background, 7.);
            tones.muted_foreground = readable(tones.muted_foreground, tones.background, 7.);
            tones.border = mix(tones.border, tones.foreground, 0.35);
            tones.row_border = mix(tones.row_border, tones.foreground, 0.35);
            tones.sidebar_border = mix(tones.sidebar_border, tones.foreground, 0.35);
        }
        tones
    }

    /// A desktop palette: its own surfaces where it names them, mixes of its background and text
    /// elsewhere, and text and icon colours checked against the background.
    fn desktop(look: &Look, p: &Palette) -> Self {
        let (bg, fg) = (p.background, p.foreground);
        // Recessed surfaces go toward black on dark themes and toward white on light ones.
        let deep = if look.dark { [0.; 3] } else { [1.; 3] };
        let line = |t: f32| mix(bg, fg, if look.contrast { t * 2.2 } else { t });
        let text = |t: f32, ratio: f32| readable(mix(fg, bg, t), bg, if look.contrast { 7. } else { ratio });
        let state = |colour: Option<Rgb>, zinc: Rgb| readable(colour.unwrap_or(zinc), bg, 3.);
        let zinc = Self::zinc(&Look { palette: None, ..*look });
        Self {
            look: *look,
            background: bg,
            foreground: fg,
            border: line(0.18),
            muted: p.raised.unwrap_or(mix(bg, fg, 0.08)),
            muted_foreground: text(0.4, 4.5),
            sidebar: p.sidebar.unwrap_or(mix(bg, deep, 0.3)),
            table: p.table.unwrap_or(mix(bg, deep, 0.55)),
            primary: zinc.primary,
            primary_foreground: [1.; 3],
            switch: mix(bg, fg, 0.28),
            button: mix(bg, fg, 0.1),
            input: mix(bg, fg, 0.28),
            strong: fg,
            quiet: text(0.45, 4.5),
            icon: text(0.2, 4.5),
            nav_foreground: text(0.25, 4.5),
            nav_selected: mix(bg, fg, 0.1),
            nav_divider: line(0.1),
            sidebar_border: line(0.1),
            row: bg,
            row_hover: mix(bg, fg, 0.05),
            row_border: line(0.09),
            badge: mix(bg, fg, 0.09),
            link: readable(p.blue.unwrap_or(zinc.link), bg, 4.5),
            up: state(p.green, zinc.up),
            down: state(p.red, zinc.down),
            busy: state(p.yellow, zinc.busy),
            unset: text(0.45, 3.),
            standby: state(p.blue, zinc.standby),
        }
    }
}

/// The look in use: the zinc colours for this mode until a look is applied.
fn tones(cx: &App) -> Tones {
    use gpui_kit::component::ActiveTheme;
    cx.try_global::<Tones>()
        .copied()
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
    if cx.try_global::<Tones>().map(|tones| tones.look) != Some(look) {
        apply_look(&look, cx);
    }
}

pub fn apply_look(look: &Look, cx: &mut App) {
    let t = Tones::of(look);
    let dark = look.dark;
    let desktop = look.palette.is_some();
    Theme::change(if dark { ThemeMode::Dark } else { ThemeMode::Light }, None, cx);
    Theme::update(cx, |theme| {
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
    cx.set_global(t);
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

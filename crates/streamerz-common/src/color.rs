//! The colours Streamerz paints with, worked out from the desktop's appearance, without a toolkit: the
//! window draws them and the application rules read the same ones (the overlay generator's palette).

/// A colour as red, green and blue from 0 to 1 (sRGB).
pub type Rgb = [f32; 3];

pub fn from_hex(n: u32) -> Rgb {
    [
        ((n >> 16) & 255) as f32 / 255.,
        ((n >> 8) & 255) as f32 / 255.,
        (n & 255) as f32 / 255.,
    ]
}

pub fn parse(text: &serde_json::Value) -> Option<Rgb> {
    parse_hex(text.as_str()?)
}

/// Parses `#rrggbb` into sRGB `[0..=1; 3]`.
pub fn parse_hex(text: &str) -> Option<Rgb> {
    let hex = text.trim().strip_prefix('#')?;
    (hex.len() == 6)
        .then(|| u32::from_str_radix(hex, 16).ok())
        .flatten()
        .map(from_hex)
}

/// Parses `#rrggbb` or `#rrggbbaa` into sRGB plus alpha in `0..=1`.
pub fn parse_hex_rgba(text: &str) -> Option<(Rgb, f32)> {
    let hex = text.trim().strip_prefix('#')?;
    match hex.len() {
        6 => parse_hex(text).map(|rgb| (rgb, 1.0)),
        8 => {
            let v = u32::from_str_radix(hex, 16).ok()?;
            let rgb = from_hex(v >> 8);
            let alpha = (v & 0xff) as f32 / 255.0;
            Some((rgb, alpha))
        }
        _ => None,
    }
}

/// Formats an sRGB colour as lowercase `#rrggbb`.
pub fn to_hex(c: Rgb) -> String {
    let ch = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!("#{:02x}{:02x}{:02x}", ch(c[0]), ch(c[1]), ch(c[2]))
}

/// Alpha-composites `fg` (with `alpha` in `0..=1`) over opaque `bg` in sRGB.
pub fn composite_over(fg: Rgb, alpha: f32, bg: Rgb) -> Rgb {
    let a = alpha.clamp(0.0, 1.0);
    [0, 1, 2].map(|i| fg[i] * a + bg[i] * (1.0 - a))
}

pub fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t)
}

/// Unrounded WCAG 2.2 relative luminance in `f64` from `[0..=1]` sRGB channels.
pub fn luminance_f64(c: Rgb) -> f64 {
    let channel = |v: f32| {
        let v = f64::from(v).clamp(0.0, 1.0);
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(c[0]) + 0.7152 * channel(c[1]) + 0.0722 * channel(c[2])
}

/// Unrounded WCAG 2.2 contrast ratio `(lighter + 0.05) / (darker + 0.05)` in `1.0..=21.0`.
pub fn contrast_f64(a: Rgb, b: Rgb) -> f64 {
    let (la, lb) = (luminance_f64(a), luminance_f64(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

pub fn luminance(c: Rgb) -> f32 {
    luminance_f64(c) as f32
}

/// WCAG contrast ratio, from 1 to 21.
pub fn contrast(a: Rgb, b: Rgb) -> f32 {
    contrast_f64(a, b) as f32
}

/// Moves `colour` toward the more readable endpoint (white or black) by the smallest amount so the
/// quantized 8-bit `#rrggbb` colour reaches `min_ratio` against `on`.
pub fn fix_contrast(colour: Rgb, on: Rgb, min_ratio: f64) -> Rgb {
    let quantize = |c: Rgb| -> Rgb { [0, 1, 2].map(|i| (c[i].clamp(0.0, 1.0) * 255.0).round() / 255.0) };
    let start = quantize(colour);
    if contrast_f64(start, on) >= min_ratio {
        return start;
    }
    let white_ratio = contrast_f64([1.0; 3], on);
    let black_ratio = contrast_f64([0.0; 3], on);
    let target = if white_ratio >= black_ratio { [1.0; 3] } else { [0.0; 3] };
    // Binary search in [0, 1] and confirm on quantized 8-bit sRGB bytes.
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    let mut best = target;
    for _ in 0..24 {
        let mid = (lo + hi) * 0.5;
        let candidate = quantize(mix(start, target, mid));
        if contrast_f64(candidate, on) >= min_ratio {
            best = candidate;
            hi = mid;
        } else {
            lo = mid;
        }
    }
    if contrast_f64(best, on) >= min_ratio {
        best
    } else {
        target
    }
}

/// `colour`, moved toward white or black (away from `on`) just enough to reach `ratio` against `on`.
pub fn readable(colour: Rgb, on: Rgb, ratio: f32) -> Rgb {
    let target = if luminance(on) < 0.5 { [1.; 3] } else { [0.; 3] };
    (0..=20)
        .map(|step| mix(colour, target, step as f32 / 20.))
        .find(|candidate| contrast(*candidate, on) >= ratio)
        .unwrap_or(target)
}

/// A desktop palette, as `host::appearance` sends it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub background: Rgb,
    pub foreground: Rgb,
    pub sidebar: Option<Rgb>,
    pub table: Option<Rgb>,
    pub raised: Option<Rgb>,
    pub red: Option<Rgb>,
    pub green: Option<Rgb>,
    pub yellow: Option<Rgb>,
    pub blue: Option<Rgb>,
}

/// How the window should look: the backend's `appearance`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub dark: bool,
    pub contrast: bool,
    pub accent: Option<Rgb>,
    pub palette: Option<Palette>,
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
    pub look: Look,
    pub background: Rgb,
    pub foreground: Rgb,
    pub border: Rgb,
    pub muted: Rgb,
    pub muted_foreground: Rgb,
    pub sidebar: Rgb,
    pub table: Rgb,
    pub primary: Rgb,
    pub primary_foreground: Rgb,
    pub switch: Rgb,
    pub button: Rgb,
    pub input: Rgb,
    pub strong: Rgb,
    pub quiet: Rgb,
    pub icon: Rgb,
    pub nav_foreground: Rgb,
    pub nav_selected: Rgb,
    pub nav_divider: Rgb,
    pub sidebar_border: Rgb,
    pub row: Rgb,
    pub row_hover: Rgb,
    pub row_border: Rgb,
    pub badge: Rgb,
    pub link: Rgb,
    /// Health: up, down, busy (and attention, locked), unset (and off), standby.
    pub up: Rgb,
    pub down: Rgb,
    pub busy: Rgb,
    pub unset: Rgb,
    pub standby: Rgb,
}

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
    pub fn zinc(look: &Look) -> Self {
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

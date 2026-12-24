//! The desktop's look on Linux, for a window that follows the system: dark or light, the accent colour,
//! high contrast, reduced motion and, when the desktop has a palette of its own (an Omarchy theme, a KDE
//! colour scheme), its colours. Read from the settings portal and the theme's files at start, then
//! followed as they change through the portal's signal and inotify, with no polling.

use crate::host::{Look, Palette, Rgb};
use std::path::{Path, PathBuf};

/// A setting's value, as the portal gives it.
#[derive(Clone, Debug, PartialEq)]
enum Setting {
    Number(u32),
    Flag(bool),
    Text(String),
    Colour([f64; 3]),
}

/// The settings read: the portal's own, then the GNOME ones its GTK and GNOME backends also give.
const KEYS: [(&str, &str); 8] = [
    ("org.freedesktop.appearance", "color-scheme"),
    ("org.freedesktop.appearance", "accent-color"),
    ("org.freedesktop.appearance", "contrast"),
    ("org.freedesktop.appearance", "reduced-motion"),
    ("org.gnome.desktop.interface", "accent-color"),
    ("org.gnome.desktop.interface", "enable-animations"),
    ("org.gnome.desktop.a11y.interface", "high-contrast"),
    ("org.gnome.desktop.a11y.interface", "reduced-motion"),
];

/// The look these settings describe (the palette comes from the theme's files).
fn look_of(get: impl Fn(&str, &str) -> Option<Setting>) -> Look {
    let appearance = |key| get("org.freedesktop.appearance", key);
    // 1 dark, 2 light, 0 no preference.
    let dark = match appearance("color-scheme") {
        Some(Setting::Number(1)) => Some(true),
        Some(Setting::Number(2)) => Some(false),
        _ => None,
    };
    // Three numbers from 0 to 1; out of that range means the desktop has none.
    let accent = match appearance("accent-color") {
        Some(Setting::Colour(c)) if c.iter().all(|v| (0.0..=1.0).contains(v)) => {
            Some(c.map(|v| (v * 255.0).round() as u8))
        }
        _ => None,
    }
    .or_else(|| match get("org.gnome.desktop.interface", "accent-color") {
        Some(Setting::Text(name)) => gnome_accent(&name),
        _ => None,
    });
    let high_contrast = appearance("contrast") == Some(Setting::Number(1))
        || get("org.gnome.desktop.a11y.interface", "high-contrast") == Some(Setting::Flag(true));
    let reduce_motion = appearance("reduced-motion") == Some(Setting::Number(1))
        || get("org.gnome.desktop.a11y.interface", "reduced-motion") == Some(Setting::Text("reduce".into()))
        || get("org.gnome.desktop.interface", "enable-animations") == Some(Setting::Flag(false));
    Look {
        dark,
        accent,
        high_contrast,
        reduce_motion,
        palette: None,
    }
}

/// GNOME's named accents.
fn gnome_accent(name: &str) -> Option<Rgb> {
    Some(match name {
        "blue" => [0x35, 0x84, 0xe4],
        "teal" => [0x21, 0x90, 0xa4],
        "green" => [0x3a, 0x94, 0x4a],
        "yellow" => [0xc8, 0x88, 0x00],
        "orange" => [0xed, 0x5b, 0x00],
        "red" => [0xe6, 0x2d, 0x42],
        "pink" => [0xd5, 0x61, 0x99],
        "purple" => [0x91, 0x41, 0xac],
        "slate" => [0x6f, 0x83, 0x96],
        _ => return None,
    })
}

/// `#rrggbb`, `rrggbb` or KDE's `r,g,b` (an alpha after it is ignored).
fn colour(text: &str) -> Option<Rgb> {
    let text = text.trim();
    let bare = text.len() == 6 && text.chars().all(|c| c.is_ascii_hexdigit());
    if let Some(hex) = text.strip_prefix('#').or(bare.then_some(text)) {
        let n = u32::from_str_radix(hex.get(..6)?, 16).ok()?;
        return (hex.len() == 6).then_some([(n >> 16) as u8, (n >> 8) as u8, n as u8]);
    }
    let mut parts = text.split(',').map(|part| part.trim().parse::<u8>().ok());
    match (parts.next(), parts.next(), parts.next()) {
        (Some(Some(r)), Some(Some(g)), Some(Some(b))) => Some([r, g, b]),
        _ => None,
    }
}

/// Relative luminance (WCAG), from 0 (black) to 1 (white).
fn luminance(rgb: Rgb) -> f64 {
    let channel = |c: u8| {
        let c = f64::from(c) / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(rgb[0]) + 0.7152 * channel(rgb[1]) + 0.0722 * channel(rgb[2])
}

/// An Omarchy theme's `colors.toml`: `key = "#rrggbb"` lines, and `mode` when the theme says.
fn omarchy_palette(text: &str) -> Option<Palette> {
    let mut values = std::collections::HashMap::new();
    for line in text.lines().map(str::trim) {
        if line.starts_with('#') || line.starts_with('[') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let Some(value) = value
            .trim()
            .strip_prefix('"')
            .and_then(|v| v.split_once('"'))
            .map(|(v, _)| v)
        else {
            continue;
        };
        values.insert(key.trim(), value);
    }
    let get = |key: &str| values.get(key).and_then(|value| colour(value));
    let (background, foreground) = (get("background")?, get("foreground")?);
    let dark = match values.get("mode").copied() {
        Some("light") => false,
        Some("dark") => true,
        _ => luminance(background) < 0.5,
    };
    Some(Palette {
        dark,
        background,
        foreground,
        sidebar: get("dark_background"),
        table: get("darker_background"),
        raised: get("lighter_background"),
        accent: get("accent"),
        red: get("red"),
        green: get("green"),
        yellow: get("yellow"),
        blue: get("blue"),
    })
}

/// KDE's colour scheme, from `kdeglobals`: the window's colours, the views' (lists) and the buttons'.
fn kde_palette(text: &str) -> Option<Palette> {
    let mut group = "";
    let mut values = std::collections::HashMap::new();
    for line in text.lines().map(str::trim) {
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            group = name;
        } else if let Some((key, value)) = line.split_once('=') {
            values.insert((group, key.trim()), value.trim());
        }
    }
    let get = |group: &str, key: &str| values.get(&(group, key)).and_then(|value| colour(value));
    let window = |key| get("Colors:Window", key);
    let background = window("BackgroundNormal")?;
    Some(Palette {
        dark: luminance(background) < 0.5,
        background,
        foreground: window("ForegroundNormal")?,
        sidebar: None,
        table: get("Colors:View", "BackgroundNormal"),
        raised: get("Colors:Button", "BackgroundNormal"),
        accent: get("General", "AccentColor").or_else(|| get("Colors:Selection", "BackgroundNormal")),
        red: window("ForegroundNegative"),
        green: window("ForegroundPositive"),
        yellow: window("ForegroundNeutral"),
        blue: window("ForegroundLink"),
    })
}

/// A folder from the XDG variable, or this one under the home folder.
fn xdg(variable: &str, fallback: &str) -> Option<PathBuf> {
    std::env::var_os(variable)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(fallback)))
}

/// Omarchy's current theme folder: under the state folder (Omarchy 3.2 and later), else the config one.
fn omarchy_current() -> Option<PathBuf> {
    [xdg("XDG_STATE_HOME", ".local/state"), xdg("XDG_CONFIG_HOME", ".config")]
        .into_iter()
        .flatten()
        .map(|dir| dir.join("omarchy/current"))
        .find(|dir| dir.join("theme/colors.toml").is_file())
}

/// Where the desktop's palette comes from, if it has one.
#[derive(Clone)]
enum Source {
    Omarchy(PathBuf),
    Kde(PathBuf),
}

impl Source {
    fn find() -> Option<Self> {
        if let Some(current) = omarchy_current() {
            return Some(Self::Omarchy(current));
        }
        let kde = std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|desktop| desktop.split(':').any(|d| d == "KDE"));
        kde.then(|| xdg("XDG_CONFIG_HOME", ".config").map(|dir| Self::Kde(dir.join("kdeglobals"))))
            .flatten()
    }

    fn palette(&self) -> Option<Palette> {
        match self {
            Self::Omarchy(current) => {
                omarchy_palette(&std::fs::read_to_string(current.join("theme/colors.toml")).ok()?)
            }
            Self::Kde(file) => kde_palette(&std::fs::read_to_string(file).ok()?),
        }
    }

    /// The folder whose changes mean a new palette (KDE's arrive as portal signals instead).
    fn folder(&self) -> Option<&Path> {
        match self {
            Self::Omarchy(current) => Some(current),
            Self::Kde(_) => None,
        }
    }
}

async fn read(settings: &zbus::Proxy<'_>, namespace: &str, key: &str) -> Option<Setting> {
    use zbus::zvariant::{OwnedValue, Value};
    fn setting(value: &Value) -> Option<Setting> {
        match value {
            Value::Value(inner) => setting(inner),
            Value::U32(n) => Some(Setting::Number(*n)),
            Value::Bool(b) => Some(Setting::Flag(*b)),
            Value::Str(s) => Some(Setting::Text(s.to_string())),
            Value::Structure(s) => {
                let c: Vec<f64> = s.fields().iter().filter_map(|f| f64::try_from(f).ok()).collect();
                match c[..] {
                    [r, g, b] => Some(Setting::Colour([r, g, b])),
                    _ => None,
                }
            }
            _ => None,
        }
    }
    // `ReadOne` since version 2 of the portal; `Read` (a variant in a variant) before it.
    let message = match settings.call_method("ReadOne", &(namespace, key)).await {
        Ok(message) => message,
        Err(_) => settings.call_method("Read", &(namespace, key)).await.ok()?,
    };
    let value: OwnedValue = message.body().deserialize().ok()?;
    setting(&value)
}

/// The look the portal's settings describe now.
async fn portal_look(settings: &zbus::Proxy<'_>) -> Look {
    let mut found = Vec::new();
    for (namespace, key) in KEYS {
        if let Some(value) = read(settings, namespace, key).await {
            found.push(((namespace, key), value));
        }
    }
    look_of(|namespace, key| {
        found
            .iter()
            .find(|((n, k), _)| *n == namespace && *k == key)
            .map(|(_, value)| value.clone())
    })
}

fn apply_portal(portal: Look) {
    crate::host::set_look(|look| {
        look.dark = portal.dark;
        look.accent = portal.accent;
        look.high_contrast = portal.high_contrast;
        look.reduce_motion = portal.reduce_motion;
    });
}

fn apply_palette(source: Option<&Source>) {
    let palette = source.and_then(Source::palette);
    crate::host::set_look(|look| look.palette = palette);
}

/// Reads the desktop's look and follows it for as long as Streamerz runs.
pub async fn follow() {
    use futures_util::StreamExt;
    let source = Source::find();
    apply_palette(source.as_ref());

    let connection = zbus::Connection::session().await.ok();
    let settings = match &connection {
        Some(connection) => zbus::Proxy::new(
            connection,
            "org.freedesktop.portal.Desktop",
            "/org/freedesktop/portal/desktop",
            "org.freedesktop.portal.Settings",
        )
        .await
        .ok(),
        None => None,
    };
    let mut changes = match &settings {
        Some(settings) => {
            apply_portal(portal_look(settings).await);
            settings.receive_signal("SettingChanged").await.ok()
        }
        None => None,
    };

    let (files_tx, mut files) = tokio::sync::mpsc::unbounded_channel();
    let watch = async {
        match source.as_ref().and_then(Source::folder) {
            Some(folder) => {
                let what = crate::fswatch::Follow::Folder { recursive: false };
                crate::fswatch::follow(folder.to_path_buf(), what, files_tx, |why| {
                    crate::warn(format!("can't follow the desktop theme for now ({why})"));
                })
                .await;
            }
            None => drop(files_tx),
        }
        std::future::pending::<()>().await;
    };
    tokio::pin!(watch);
    loop {
        let signal = async {
            match changes.as_mut() {
                Some(changes) => changes.next().await,
                None => std::future::pending().await,
            }
        };
        tokio::select! {
            () = &mut watch => {}
            message = signal => {
                let Some(message) = message else {
                    changes = None;
                    continue;
                };
                let Ok((namespace, _, _)) = message.body().deserialize::<(String, String, zbus::zvariant::OwnedValue)>() else {
                    continue;
                };
                let portal_changed = KEYS.iter().any(|(n, _)| *n == namespace);
                if portal_changed {
                    if let Some(settings) = &settings {
                        apply_portal(portal_look(settings).await);
                    }
                }
                // KDE says a new colour scheme is in through its own settings, or at least the scheme's.
                let kde = matches!(source, Some(Source::Kde(_)));
                if namespace.starts_with("org.kde.kdeglobals") || kde && portal_changed {
                    apply_palette(source.as_ref());
                }
            }
            Some(_) = files.recv() => {
                // A theme switch writes several files: read once they settle.
                while tokio::time::timeout(std::time::Duration::from_millis(150), files.recv()).await.is_ok_and(|change| change.is_some()) {}
                apply_palette(source.as_ref());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_portal_and_gnome_settings_make_the_look() {
        let settings = [
            (("org.freedesktop.appearance", "color-scheme"), Setting::Number(2)),
            (
                ("org.freedesktop.appearance", "accent-color"),
                Setting::Colour([1.0, 0.5, 0.0]),
            ),
            (("org.freedesktop.appearance", "contrast"), Setting::Number(1)),
        ];
        let get = |n: &str, k: &str| {
            settings
                .iter()
                .find(|((a, b), _)| *a == n && *b == k)
                .map(|(_, v)| v.clone())
        };
        let look = look_of(get);
        assert_eq!(look.dark, Some(false));
        assert_eq!(look.accent, Some([255, 128, 0]));
        assert!(look.high_contrast && !look.reduce_motion);

        // No portal accent (or one out of range): GNOME's named one. Animations off there: less motion.
        let gnome = [
            (("org.freedesktop.appearance", "color-scheme"), Setting::Number(0)),
            (
                ("org.freedesktop.appearance", "accent-color"),
                Setting::Colour([-1.0, -1.0, -1.0]),
            ),
            (
                ("org.gnome.desktop.interface", "accent-color"),
                Setting::Text("purple".into()),
            ),
            (
                ("org.gnome.desktop.interface", "enable-animations"),
                Setting::Flag(false),
            ),
        ];
        let get = |n: &str, k: &str| {
            gnome
                .iter()
                .find(|((a, b), _)| *a == n && *b == k)
                .map(|(_, v)| v.clone())
        };
        let look = look_of(get);
        assert_eq!(look.dark, None);
        assert_eq!(look.accent, Some([0x91, 0x41, 0xac]));
        assert!(look.reduce_motion && !look.high_contrast);

        let reduce = [(
            ("org.gnome.desktop.a11y.interface", "reduced-motion"),
            Setting::Text("reduce".into()),
        )];
        let get = |n: &str, k: &str| {
            reduce
                .iter()
                .find(|((a, b), _)| *a == n && *b == k)
                .map(|(_, v)| v.clone())
        };
        assert!(look_of(get).reduce_motion);
        assert_eq!(look_of(|_, _| None), Look::default());
        assert_eq!(gnome_accent("blue"), Some([0x35, 0x84, 0xe4]));
        assert_eq!(gnome_accent("nope"), None);
    }

    #[test]
    fn an_omarchy_theme_gives_its_palette() {
        let text = "# Catppuccin\nmode = \"dark\"\n\naccent = \"#89b4fa\" # links\nbackground = \"#1e1e2e\"\n\
            dark_background = \"#161622\"\ndarker_background = \"#101019\"\nlighter_background = \"#313244\"\n\
            foreground = \"#cdd6f4\"\nred = \"#f38ba8\"\ngreen = \"#a6e3a1\"\nhyprland_active_border = \"rgb(000000) 25deg\"\n";
        let palette = omarchy_palette(text).unwrap();
        assert!(palette.dark);
        assert_eq!(palette.background, [0x1e, 0x1e, 0x2e]);
        assert_eq!(palette.foreground, [0xcd, 0xd6, 0xf4]);
        assert_eq!(
            (palette.sidebar, palette.table, palette.raised),
            (
                Some([0x16, 0x16, 0x22]),
                Some([0x10, 0x10, 0x19]),
                Some([0x31, 0x32, 0x44])
            )
        );
        assert_eq!(
            (palette.accent, palette.red, palette.yellow),
            (Some([0x89, 0xb4, 0xfa]), Some([0xf3, 0x8b, 0xa8]), None)
        );

        // No mode: the background says. No background or foreground: no palette.
        assert!(
            !omarchy_palette("background = \"#eff1f5\"\nforeground = \"#4c4f69\"")
                .unwrap()
                .dark
        );
        assert_eq!(omarchy_palette("background = \"#eff1f5\""), None);
        assert_eq!(omarchy_palette("background = \"#zzz\"\nforeground = \"#000000\""), None);
    }

    #[test]
    fn a_kde_colour_scheme_gives_its_palette() {
        let text = "[General]\nAccentColor=61,174,233\n\n[Colors:Window]\nBackgroundNormal=32,35,38\n\
            ForegroundNormal=252,252,252\nForegroundNegative=218,68,83\n\n[Colors:View]\nBackgroundNormal=20,22,24\n\
            [Colors:Button]\nBackgroundNormal=41,44,48,255\n";
        let palette = kde_palette(text).unwrap();
        assert!(palette.dark);
        assert_eq!(palette.background, [32, 35, 38]);
        assert_eq!(
            (palette.table, palette.raised),
            (Some([20, 22, 24]), Some([41, 44, 48]))
        );
        assert_eq!(
            (palette.accent, palette.red, palette.green),
            (Some([61, 174, 233]), Some([218, 68, 83]), None)
        );
        // A scheme that doesn't write its colours (some fresh installs): no palette.
        assert_eq!(kde_palette("[General]\nColorScheme=BreezeLight\n"), None);
    }

    #[test]
    fn colours_read_in_every_form_the_desktops_write() {
        assert_eq!(colour("#1E1e2e"), Some([0x1e, 0x1e, 0x2e]));
        assert_eq!(colour("1e1e2e"), Some([0x1e, 0x1e, 0x2e]));
        assert_eq!(colour(" 61, 174,233 "), Some([61, 174, 233]));
        assert_eq!(colour("1,2,30"), Some([1, 2, 30]));
        assert_eq!(colour("61,174,233,128"), Some([61, 174, 233]));
        for bad in ["#1e1e2", "#1e1e2e00", "300,0,0", "1,2", "red", ""] {
            assert_eq!(colour(bad), None, "{bad}");
        }
        assert!(luminance([255, 255, 255]) > 0.99 && luminance([0, 0, 0]) < 0.01);
    }
}

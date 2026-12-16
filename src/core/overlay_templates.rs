//! Local HTML, CSS, JavaScript, settings, live controls and test data for the eight overlay
//! generator types (one of them a full page holding several of the others) and six style presets. Every generated page is self-contained, works offline
//! with zero network fetches, and uses `textContent` for untrusted viewer text.

use crate::groups::{self, Control, Def, Kind, Page, Template};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;

/// The five brand palette roles.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Role {
    Primary,
    Accent,
    Background,
    Surface,
    Text,
}

impl Role {
    pub const ALL: [Role; 5] = [Role::Primary, Role::Accent, Role::Background, Role::Surface, Role::Text];

    pub fn id(self) -> &'static str {
        match self {
            Role::Primary => "primary",
            Role::Accent => "accent",
            Role::Background => "background",
            Role::Surface => "surface",
            Role::Text => "text",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text.trim().to_ascii_lowercase().as_str() {
            "primary" => Some(Role::Primary),
            "accent" | "accent_2" | "accent2" => Some(Role::Accent),
            "background" | "bg" => Some(Role::Background),
            "surface" | "panel" | "card" => Some(Role::Surface),
            "text" | "foreground" | "fg" | "ink" => Some(Role::Text),
            _ => None,
        }
    }
}

/// Five hex `#rrggbb` colors for an overlay design.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Colors {
    pub primary: String,
    pub accent: String,
    pub background: String,
    pub surface: String,
    pub text: String,
}

impl Colors {
    pub fn get(&self, role: Role) -> &str {
        match role {
            Role::Primary => &self.primary,
            Role::Accent => &self.accent,
            Role::Background => &self.background,
            Role::Surface => &self.surface,
            Role::Text => &self.text,
        }
    }

    pub fn set(&mut self, role: Role, hex: String) {
        match role {
            Role::Primary => self.primary = hex,
            Role::Accent => self.accent = hex,
            Role::Background => self.background = hex,
            Role::Surface => self.surface = hex,
            Role::Text => self.text = hex,
        }
    }
}

/// The six curated visual style presets.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Preset {
    Glass,
    Broadcast,
    Neon,
    Cozy,
    Minimal,
    Game,
}

impl Preset {
    pub const ALL: [Preset; 6] = [
        Preset::Glass,
        Preset::Broadcast,
        Preset::Neon,
        Preset::Cozy,
        Preset::Minimal,
        Preset::Game,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Preset::Glass => "glass",
            Preset::Broadcast => "broadcast",
            Preset::Neon => "neon",
            Preset::Cozy => "cozy",
            Preset::Minimal => "minimal",
            Preset::Game => "game",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text.trim().to_ascii_lowercase().replace([' ', '-', '_'], "").as_str() {
            "glass" | "liquidglass" => Some(Preset::Glass),
            "broadcast" | "broadcastclean" => Some(Preset::Broadcast),
            "neon" | "cyberneon" => Some(Preset::Neon),
            "cozy" | "cozynight" => Some(Preset::Cozy),
            "minimal" | "minimalpro" => Some(Preset::Minimal),
            "game" | "gamematched" => Some(Preset::Game),
            _ => None,
        }
    }

    pub fn label_key(self) -> &'static str {
        match self {
            Preset::Glass => "overlays.generate.preset.glass",
            Preset::Broadcast => "overlays.generate.preset.broadcast",
            Preset::Neon => "overlays.generate.preset.neon",
            Preset::Cozy => "overlays.generate.preset.cozy",
            Preset::Minimal => "overlays.generate.preset.minimal",
            Preset::Game => "overlays.generate.preset.game",
        }
    }

    /// Default panel opacity in `0.0..=1.0`.
    pub fn default_opacity(self) -> f32 {
        match self {
            Preset::Glass => 0.78,
            Preset::Broadcast => 1.0,
            Preset::Neon => 0.92,
            Preset::Cozy => 0.90,
            Preset::Minimal => 0.96,
            Preset::Game => 0.88,
        }
    }

    /// Whether the preset puts text on a Primary band (so Text-on-Primary contrast is checked).
    pub fn has_primary_band(self) -> bool {
        matches!(self, Preset::Broadcast | Preset::Game)
    }

    /// Whether the preset renders a translucent panel over the scene by default.
    pub fn is_translucent(self) -> bool {
        self.default_opacity() < 0.995
    }

    /// WCAG AA verified 5-role palette tuned for this style preset.
    pub fn verified_palette(self) -> Colors {
        match self {
            Preset::Glass => Colors {
                primary: "#3b82f6".into(),
                accent: "#7dd3fc".into(),
                background: "#0b0f19".into(),
                surface: "#182032".into(),
                text: "#f8fafc".into(),
            },
            Preset::Broadcast => Colors {
                primary: "#2563eb".into(),
                accent: "#facc15".into(),
                background: "#090d16".into(),
                surface: "#141b2d".into(),
                text: "#f8fafc".into(),
            },
            Preset::Neon => Colors {
                primary: "#c026d3".into(),
                accent: "#22d3ee".into(),
                background: "#09090b".into(),
                surface: "#18181b".into(),
                text: "#fafafa".into(),
            },
            Preset::Cozy => Colors {
                primary: "#d97706".into(),
                accent: "#fcd34d".into(),
                background: "#1c1412".into(),
                surface: "#2a1f1c".into(),
                text: "#fef3c7".into(),
            },
            Preset::Minimal => Colors {
                primary: "#60a5fa".into(),
                accent: "#93c5fd".into(),
                background: "#111113".into(),
                surface: "#1e1e22".into(),
                text: "#f4f4f5".into(),
            },
            Preset::Game => Colors {
                primary: "#059669".into(),
                accent: "#34d399".into(),
                background: "#090f0d".into(),
                surface: "#12201b".into(),
                text: "#ecfdf5".into(),
            },
        }
    }
}

/// The generated overlay types. `Page` is one full-canvas page holding several of the others
/// (its widgets), each placed, sized and shown or hidden on its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum OverlayType {
    Page,
    Alerts,
    Chat,
    Camera,
    Goal,
    Music,
    Poll,
    Starting,
}

impl OverlayType {
    pub const ALL: [OverlayType; 8] = [
        OverlayType::Page,
        OverlayType::Alerts,
        OverlayType::Chat,
        OverlayType::Camera,
        OverlayType::Goal,
        OverlayType::Music,
        OverlayType::Poll,
        OverlayType::Starting,
    ];

    pub fn id(self) -> &'static str {
        match self {
            OverlayType::Alerts => "alerts",
            OverlayType::Chat => "chat",
            OverlayType::Camera => "camera",
            OverlayType::Goal => "goal",
            OverlayType::Music => "music",
            OverlayType::Poll => "poll",
            OverlayType::Starting => "starting",
            OverlayType::Page => "page",
        }
    }

    /// Accepts both schema IDs (`alerts`, `chat`, ...) and descriptive names (`alert_box`,
    /// `multi_chat`, `vertical_cam_frame`, `goal_bar`, `now_playing`, `chat_poll_game`, `starting_soon`).
    pub fn parse(text: &str) -> Option<Self> {
        match text.trim().to_ascii_lowercase().replace(['-', ' '], "_").as_str() {
            "alerts" | "alert" | "alert_box" => Some(OverlayType::Alerts),
            "chat" | "multi_chat" | "chat_overlay" | "multi_platform_chat" => Some(OverlayType::Chat),
            "camera" | "cam" | "vertical_cam_frame" | "cam_frame" => Some(OverlayType::Camera),
            "goal" | "goal_bar" | "subathon" | "subathon_goal_bar" => Some(OverlayType::Goal),
            "music" | "now_playing" | "song" => Some(OverlayType::Music),
            "poll" | "chat_poll_game" | "interactive_chat_poll" => Some(OverlayType::Poll),
            "starting" | "starting_soon" => Some(OverlayType::Starting),
            "page" | "full_page" | "scene" | "layout" | "stream_layout" | "multi" => Some(OverlayType::Page),
            _ => None,
        }
    }

    pub fn label_key(self) -> &'static str {
        match self {
            OverlayType::Alerts => "overlays.generate.type.alerts",
            OverlayType::Chat => "overlays.generate.type.chat",
            OverlayType::Camera => "overlays.generate.type.camera",
            OverlayType::Goal => "overlays.generate.type.goal",
            OverlayType::Music => "overlays.generate.type.music",
            OverlayType::Poll => "overlays.generate.type.poll",
            OverlayType::Starting => "overlays.generate.type.starting",
            OverlayType::Page => "overlays.generate.type.page",
        }
    }

    pub fn default_name(self) -> &'static str {
        match self {
            OverlayType::Alerts => "Alert Box",
            OverlayType::Chat => "Multi-Platform Chat",
            OverlayType::Camera => "Vertical Cam Frame",
            OverlayType::Goal => "Goal Bar",
            OverlayType::Music => "Now Playing",
            OverlayType::Poll => "Chat Poll",
            OverlayType::Starting => "Starting Soon",
            OverlayType::Page => "Stream Layout",
        }
    }

    pub fn template_id(self) -> &'static str {
        match self {
            OverlayType::Alerts => "streamerz:gen-alerts",
            OverlayType::Chat => "streamerz:gen-chat",
            OverlayType::Camera => "streamerz:gen-camera",
            OverlayType::Goal => "streamerz:gen-goal",
            OverlayType::Music => "streamerz:gen-music",
            OverlayType::Poll => "streamerz:gen-poll",
            OverlayType::Starting => "streamerz:gen-starting",
            OverlayType::Page => "streamerz:gen-page",
        }
    }

    /// Minimal Streamerz permissions required by this overlay type.
    pub fn permissions(self) -> &'static [&'static str] {
        match self {
            OverlayType::Alerts => &["alerts.read"],
            OverlayType::Chat => &["chat.read", "alerts.read"],
            OverlayType::Camera => &[],
            OverlayType::Goal => &["alerts.read", "values.write"],
            OverlayType::Music => &[],
            OverlayType::Poll => &["chat.read"],
            OverlayType::Starting => &[],
            OverlayType::Page => &["chat.read", "alerts.read", "values.write"],
        }
    }

    /// Capabilities declared in `template.requires`.
    pub fn requires(self) -> &'static [&'static str] {
        match self {
            OverlayType::Alerts => &["twitch"],
            OverlayType::Chat => &["twitch"],
            OverlayType::Camera => &["obs"],
            OverlayType::Goal => &["twitch"],
            OverlayType::Music => &["spotify"],
            OverlayType::Poll => &["twitch"],
            OverlayType::Starting => &[],
            OverlayType::Page => &["obs", "twitch"],
        }
    }

    pub fn default_dimensions(self) -> (u32, u32) {
        match self {
            OverlayType::Camera => (1080, 1920),
            OverlayType::Starting | OverlayType::Page => (1920, 1080),
            OverlayType::Chat => (520, 760),
            OverlayType::Alerts => (760, 320),
            OverlayType::Goal => (720, 160),
            OverlayType::Music => (540, 180),
            OverlayType::Poll => (640, 420),
        }
    }

    /// Dimensions tuned for 16:9 landscape or 9:16 vertical layouts.
    pub fn aspect_dimensions(self, vertical: bool) -> (u32, u32) {
        if vertical {
            match self {
                OverlayType::Camera | OverlayType::Starting | OverlayType::Page => (1080, 1920),
                OverlayType::Chat => (540, 960),
                OverlayType::Alerts => (960, 320),
                OverlayType::Goal => (920, 180),
                OverlayType::Music => (860, 200),
                OverlayType::Poll => (920, 520),
            }
        } else {
            match self {
                OverlayType::Camera => (1920, 1080),
                other => other.default_dimensions(),
            }
        }
    }

    pub fn default_anchor(self) -> &'static str {
        match self {
            OverlayType::Alerts => "top",
            OverlayType::Chat => "bottomLeft",
            OverlayType::Camera => "center",
            OverlayType::Goal => "bottom",
            OverlayType::Music => "bottomLeft",
            OverlayType::Poll => "right",
            OverlayType::Starting | OverlayType::Page => "center",
        }
    }

    /// The types a full page can hold, in the order they are offered.
    pub const WIDGETS: [OverlayType; 6] = [
        OverlayType::Camera,
        OverlayType::Chat,
        OverlayType::Alerts,
        OverlayType::Goal,
        OverlayType::Music,
        OverlayType::Poll,
    ];

    /// Where a widget sits on a full page by default, `(x, y, width, height)` in canvas pixels.
    pub fn widget_box(self, vertical: bool) -> (u32, u32, u32, u32) {
        if vertical {
            match self {
                OverlayType::Camera => (40, 40, 1000, 562),
                OverlayType::Alerts => (60, 640, 960, 240),
                OverlayType::Poll => (80, 900, 920, 420),
                OverlayType::Goal => (80, 1340, 920, 130),
                OverlayType::Chat => (40, 1490, 600, 390),
                _ => (660, 1740, 380, 140),
            }
        } else {
            match self {
                OverlayType::Camera => (1400, 40, 480, 270),
                OverlayType::Alerts => (580, 40, 760, 200),
                OverlayType::Poll => (1340, 340, 540, 380),
                OverlayType::Goal => (600, 940, 720, 110),
                OverlayType::Chat => (40, 440, 460, 600),
                _ => (1340, 920, 540, 130),
            }
        }
    }
}

/// The widgets a full page holds: `extras.widgets` (ids or names, unknown ones and repeats left
/// out), else camera, chat, alerts and goal.
pub fn page_widgets(extras: &BTreeMap<String, Value>) -> Vec<OverlayType> {
    let Some(list) = extras.get("widgets").and_then(Value::as_array) else {
        return OverlayType::WIDGETS[..4].to_vec();
    };
    let mut out = Vec::new();
    for kind in list.iter().filter_map(Value::as_str).filter_map(OverlayType::parse) {
        if OverlayType::WIDGETS.contains(&kind) && !out.contains(&kind) {
            out.push(kind);
        }
    }
    out
}

/// Layout geometry for a generated overlay.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Layout {
    pub width: u32,
    pub height: u32,
    pub font: String,
    pub font_size: u32,
    pub anchor: String,
    pub x: i32,
    pub y: i32,
    pub margin: u32,
    pub align: String,
}

impl Layout {
    pub fn for_type(kind: OverlayType, canvas: Option<(u32, u32)>) -> Self {
        let (width, height) = match kind {
            OverlayType::Camera => (1080, 1920),
            OverlayType::Starting | OverlayType::Page => canvas.unwrap_or((1920, 1080)),
            other => other.default_dimensions(),
        };
        Self {
            width,
            height,
            font: "Inter, system-ui, sans-serif".into(),
            font_size: match kind {
                OverlayType::Starting => 52,
                OverlayType::Alerts => 22,
                _ => 18,
            },
            anchor: kind.default_anchor().into(),
            x: 0,
            y: 0,
            margin: 24,
            align: if matches!(kind, OverlayType::Starting | OverlayType::Alerts | OverlayType::Camera) {
                "center".into()
            } else {
                "left".into()
            },
        }
    }
}

/// Configuration passed into the template generator.
#[derive(Clone, Debug)]
pub struct BuildSpec {
    pub name: String,
    pub kind: OverlayType,
    pub preset: Preset,
    pub colors: Colors,
    pub layout: Layout,
    pub solid_background: bool,
    pub surface_opacity: f32,
    pub extras: BTreeMap<String, Value>,
}

/// Complete generated overlay artifact ready to write atomically into `groups::Meta` + values.
pub struct GeneratedOverlay {
    pub meta: groups::Meta,
    pub values: BTreeMap<String, Value>,
}

fn def(name: &str, label: &str, kind: Kind, default: Value, section: &str) -> Def {
    Def {
        name: name.into(),
        label: label.into(),
        kind,
        default,
        section: section.into(),
        ..Default::default()
    }
}

fn slider_def(name: &str, label: &str, default: f64, min: f64, max: f64, step: f64, section: &str) -> Def {
    Def {
        name: name.into(),
        label: label.into(),
        kind: Kind::Slider,
        default: json!(default),
        min: Some(min),
        max: Some(max),
        step: Some(step),
        section: section.into(),
        ..Default::default()
    }
}

fn choice_def(name: &str, label: &str, default: &str, options: &[&str], section: &str) -> Def {
    Def {
        name: name.into(),
        label: label.into(),
        kind: Kind::Choice,
        default: json!(default),
        options: options.iter().map(|s| (*s).into()).collect(),
        section: section.into(),
        ..Default::default()
    }
}

/// Builds all files (`index.html`, `style.css`, `overlay.js`, `streamerz.d.ts`), declared typed
/// settings, live controls, test data and exact permissions for the overlay.
pub fn build(spec: &BuildSpec) -> GeneratedOverlay {
    let opacity_pct = (spec.surface_opacity.clamp(0.15, 1.0) * 100.0).round();
    let mut variables = vec![
        def(
            "primaryColor",
            "Primary color",
            Kind::Color,
            json!(spec.colors.primary),
            "Palette",
        ),
        def(
            "accentColor",
            "Accent color",
            Kind::Color,
            json!(spec.colors.accent),
            "",
        ),
        def(
            "backgroundColor",
            "Background color",
            Kind::Color,
            json!(spec.colors.background),
            "",
        ),
        def(
            "surfaceColor",
            "Surface color",
            Kind::Color,
            json!(spec.colors.surface),
            "",
        ),
        def("textColor", "Text color", Kind::Color, json!(spec.colors.text), ""),
        choice_def(
            "preset",
            "Style preset",
            spec.preset.id(),
            &["glass", "broadcast", "neon", "cozy", "minimal", "game"],
            "Style",
        ),
        slider_def(
            "surfaceOpacity",
            "Surface opacity",
            f64::from(opacity_pct),
            15.0,
            100.0,
            1.0,
            "",
        ),
        def(
            "solidBackground",
            "Solid background",
            Kind::Boolean,
            json!(spec.solid_background),
            "",
        ),
        def("fontFamily", "Font", Kind::Font, json!(spec.layout.font), "Layout"),
        slider_def(
            "fontSize",
            "Font size",
            f64::from(spec.layout.font_size),
            12.0,
            96.0,
            1.0,
            "",
        ),
        slider_def(
            "safeMargin",
            "Safe margin",
            f64::from(spec.layout.margin),
            0.0,
            120.0,
            2.0,
            "",
        ),
        choice_def(
            "align",
            "Text alignment",
            &spec.layout.align,
            &["left", "center", "right"],
            "",
        ),
    ];

    let mut controls = vec![Control {
        name: "visible".into(),
        label: "Visible".into(),
        kind: "toggle".into(),
        default: json!(true),
        ..Default::default()
    }];

    if spec.kind == OverlayType::Page {
        let (cw, ch) = (spec.layout.width.max(1), spec.layout.height.max(1));
        for kind in page_widgets(&spec.extras) {
            let (x, y, w, h) = widget_place(kind, cw, ch);
            let id = kind.id();
            controls.push(Control {
                name: show_control(kind),
                label: kind.default_name().into(),
                kind: "toggle".into(),
                default: json!(true),
                ..Default::default()
            });
            widget_defs(kind, spec, &mut variables, &mut controls);
            let most = |v: u32| f64::from(v);
            variables.push(slider_def(&format!("{id}X"), "Left", most(x), 0.0, most(cw), 1.0, ""));
            variables.push(slider_def(&format!("{id}Y"), "Top", most(y), 0.0, most(ch), 1.0, ""));
            variables.push(slider_def(&format!("{id}W"), "Width", most(w), 40.0, most(cw), 1.0, ""));
            variables.push(slider_def(
                &format!("{id}H"),
                "Height",
                most(h),
                40.0,
                most(ch),
                1.0,
                "",
            ));
        }
    } else {
        widget_defs(spec.kind, spec, &mut variables, &mut controls);
    }

    let mut values = BTreeMap::new();
    for v in &variables {
        values.insert(v.name.clone(), v.default.clone());
    }

    let html = render_html(spec);
    let css = render_css(spec);
    let widgets = if spec.kind == OverlayType::Page {
        page_widgets(&spec.extras)
    } else {
        vec![spec.kind]
    };
    let js = render_js(spec.kind, &widgets);
    let test = merged_test_data(&widgets);
    // A page asks for what its widgets need, no more.
    let mut permissions: Vec<String> = Vec::new();
    let mut requires: Vec<String> = Vec::new();
    for widget in &widgets {
        for p in widget.permissions() {
            if !permissions.iter().any(|have| have == p) {
                permissions.push((*p).into());
            }
        }
        for r in widget.requires() {
            if !requires.iter().any(|have| have == r) {
                requires.push((*r).into());
            }
        }
    }

    let meta = groups::Meta {
        description: if spec.kind == OverlayType::Page {
            let names: Vec<&str> = widgets.iter().map(|w| w.default_name()).collect();
            format!(
                "{}: {} ({})",
                spec.kind.default_name(),
                names.join(", "),
                spec.preset.id()
            )
        } else {
            format!("{} ({})", spec.kind.default_name(), spec.preset.id())
        },
        variables,
        files: vec![
            groups::text_file("index.html", &html),
            groups::text_file("style.css", &css),
            groups::text_file("overlay.js", &js),
            groups::text_file(crate::overlays::TYPES_FILE, crate::overlays::TYPES),
        ],
        permissions,
        template: Template {
            id: spec.kind.template_id().into(),
            version: "1.0.0".into(),
            author: "Streamerz".into(),
            pages: vec![Page {
                file: "index.html".into(),
                title: spec.name.clone(),
                width: spec.layout.width,
                height: spec.layout.height,
                dock: false,
            }],
            requires,
            test,
            controls,
            icon: "lucide:sparkles".into(),
            category: "generated".into(),
            ..Default::default()
        },
        ..Default::default()
    };

    GeneratedOverlay { meta, values }
}

/// The settings and live controls a type adds to the shared style ones, alone or as a widget of a
/// full page (their names never clash, so a page holds them all side by side).
fn widget_defs(kind: OverlayType, spec: &BuildSpec, variables: &mut Vec<Def>, controls: &mut Vec<Control>) {
    let extra_str = |key: &str, fallback: &str| -> String {
        spec.extras
            .get(key)
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .unwrap_or(fallback)
            .to_owned()
    };
    let extra_i64 =
        |key: &str, fallback: i64| -> i64 { spec.extras.get(key).and_then(Value::as_i64).unwrap_or(fallback) };
    let extra_bool =
        |key: &str, fallback: bool| -> bool { spec.extras.get(key).and_then(Value::as_bool).unwrap_or(fallback) };

    match kind {
        OverlayType::Alerts => {
            variables.push(def(
                "headline",
                "Default headline",
                Kind::Text,
                json!(extra_str("headline", "New Stream Event")),
                "Alerts",
            ));
            variables.push(slider_def(
                "durationSecs",
                "Display seconds",
                extra_i64("durationSecs", 5).clamp(2, 20) as f64,
                2.0,
                20.0,
                1.0,
                "",
            ));
            variables.push(def(
                "showAvatar",
                "Show avatar",
                Kind::Boolean,
                json!(extra_bool("showAvatar", true)),
                "",
            ));
            controls.push(Control {
                name: "skip".into(),
                label: "Skip alert".into(),
                kind: "button".into(),
                icon: "skip-forward".into(),
                ..Default::default()
            });
            controls.push(Control {
                name: "paused".into(),
                label: "Pause queue".into(),
                kind: "toggle".into(),
                default: json!(false),
                ..Default::default()
            });
        }
        OverlayType::Chat => {
            variables.push(slider_def(
                "maxMessages",
                "Max visible lines",
                extra_i64("maxMessages", 12).clamp(3, 40) as f64,
                3.0,
                40.0,
                1.0,
                "Chat",
            ));
            variables.push(def(
                "showPlatform",
                "Show platform badges",
                Kind::Boolean,
                json!(extra_bool("showPlatform", true)),
                "",
            ));
            variables.push(def(
                "showAvatars",
                "Show avatars",
                Kind::Boolean,
                json!(extra_bool("showAvatars", true)),
                "",
            ));
            controls.push(Control {
                name: "clear".into(),
                label: "Clear chat".into(),
                kind: "button".into(),
                icon: "trash-2".into(),
                ..Default::default()
            });
        }
        OverlayType::Camera => {
            variables.push(def(
                "frameLabel",
                "Camera label",
                Kind::Text,
                json!(extra_str("frameLabel", "LIVE CAM")),
                "Camera Frame",
            ));
            variables.push(slider_def(
                "borderWidth",
                "Border width",
                extra_i64("borderWidth", 4).clamp(1, 24) as f64,
                1.0,
                24.0,
                1.0,
                "",
            ));
            variables.push(slider_def(
                "cornerRadius",
                "Corner radius",
                extra_i64("cornerRadius", 20).clamp(0, 64) as f64,
                0.0,
                64.0,
                2.0,
                "",
            ));
            variables.push(def(
                "showBadge",
                "Show live badge",
                Kind::Boolean,
                json!(extra_bool("showBadge", true)),
                "",
            ));
        }
        OverlayType::Goal => {
            variables.push(def(
                "goalTitle",
                "Goal title",
                Kind::Text,
                json!(extra_str("goalTitle", "Follower Goal")),
                "Goal",
            ));
            variables.push(def(
                "goalCurrent",
                "Current value",
                Kind::Integer,
                json!(extra_i64("goalCurrent", 35).max(0)),
                "",
            ));
            variables.push(def(
                "goalTarget",
                "Target value",
                Kind::Integer,
                json!(extra_i64("goalTarget", 100).max(1)),
                "",
            ));
            variables.push(choice_def(
                "goalKind",
                "Count events",
                &extra_str("goalKind", "follow"),
                &["follow", "sub", "cheer", "gift"],
                "",
            ));
            controls.push(Control {
                name: "addOne".into(),
                label: "+1 Goal".into(),
                kind: "button".into(),
                icon: "plus".into(),
                ..Default::default()
            });
            controls.push(Control {
                name: "resetGoal".into(),
                label: "Reset goal".into(),
                kind: "button".into(),
                icon: "rotate-ccw".into(),
                ..Default::default()
            });
        }
        OverlayType::Music => {
            variables.push(def(
                "idleText",
                "Idle text",
                Kind::Text,
                json!(extra_str("idleText", "Waiting for music")),
                "Music",
            ));
            variables.push(def(
                "showProgress",
                "Show progress bar",
                Kind::Boolean,
                json!(extra_bool("showProgress", true)),
                "",
            ));
            variables.push(def(
                "hideWhenPaused",
                "Hide when paused",
                Kind::Boolean,
                json!(extra_bool("hideWhenPaused", false)),
                "",
            ));
        }
        OverlayType::Poll => {
            variables.push(def(
                "pollQuestion",
                "Poll question",
                Kind::Text,
                json!(extra_str("pollQuestion", "What should we play next?")),
                "Poll",
            ));
            variables.push(def(
                "optionOne",
                "Option 1",
                Kind::Text,
                json!(extra_str("optionOne", "Ranked match")),
                "",
            ));
            variables.push(def(
                "optionTwo",
                "Option 2",
                Kind::Text,
                json!(extra_str("optionTwo", "Viewer games")),
                "",
            ));
            variables.push(def(
                "optionThree",
                "Option 3",
                Kind::Text,
                json!(extra_str("optionThree", "Just chatting")),
                "",
            ));
            controls.push(Control {
                name: "resetPoll".into(),
                label: "Reset votes".into(),
                kind: "button".into(),
                icon: "rotate-ccw".into(),
                ..Default::default()
            });
        }
        OverlayType::Starting => {
            variables.push(def(
                "heading",
                "Title",
                Kind::Text,
                json!(extra_str("heading", "Starting Soon")),
                "Starting Soon",
            ));
            variables.push(def(
                "subtitle",
                "Subtitle",
                Kind::Text,
                json!(extra_str("subtitle", "Grab a drink, we are going live shortly.")),
                "",
            ));
            variables.push(slider_def(
                "countdownMinutes",
                "Countdown minutes",
                extra_i64("countdownMinutes", 5).clamp(0, 60) as f64,
                0.0,
                60.0,
                1.0,
                "",
            ));
            controls.push(Control {
                name: "restartTimer".into(),
                label: "Restart countdown".into(),
                kind: "button".into(),
                icon: "rotate-ccw".into(),
                ..Default::default()
            });
        }
        OverlayType::Page => {}
    }
}

/// The live control that shows or hides a widget of a full page: `showChat`, `showCamera`...
pub fn show_control(kind: OverlayType) -> String {
    let id = kind.id();
    format!("show{}{}", id[..1].to_ascii_uppercase(), &id[1..])
}

/// A widget's default box on a page of `width` x `height`, scaled from the 1920 x 1080 (or
/// 1080 x 1920) layout and kept inside the page.
pub fn widget_place(kind: OverlayType, width: u32, height: u32) -> (u32, u32, u32, u32) {
    let vertical = height > width;
    let (bw, bh) = if vertical { (1080.0, 1920.0) } else { (1920.0, 1080.0) };
    let (x, y, w, h) = kind.widget_box(vertical);
    let (fx, fy) = (f64::from(width) / bw, f64::from(height) / bh);
    let scale = |v: u32, f: f64| (f64::from(v) * f).round() as u32;
    let w = scale(w, fx).clamp(40.min(width), width);
    let h = scale(h, fy).clamp(40.min(height), height);
    let x = scale(x, fx).min(width - w);
    let y = scale(y, fy).min(height - h);
    (x, y, w, h)
}

/// The test data of every widget of a page, events one after the other and topics side by side.
fn merged_test_data(widgets: &[OverlayType]) -> Value {
    if let [one] = widgets {
        return sample_test_data(*one);
    }
    let mut events = Vec::new();
    let mut topics = serde_json::Map::new();
    for widget in widgets {
        let data = sample_test_data(*widget);
        events.extend(data["events"].as_array().cloned().unwrap_or_default());
        if let Some(t) = data["topics"].as_object() {
            topics.extend(t.clone());
        }
    }
    let mut out = serde_json::Map::new();
    if !events.is_empty() {
        out.insert("events".into(), Value::Array(events));
    }
    if !topics.is_empty() {
        out.insert("topics".into(), Value::Object(topics));
    }
    Value::Object(out)
}

fn sample_test_data(kind: OverlayType) -> Value {
    match kind {
        OverlayType::Alerts => json!({
            "events": [
                ["Chat.Alert", {"platform": "twitch", "user": "ana_plays", "event": "followed the channel", "kind": "follow", "icon": "user-plus", "text": "Thanks for the follow!"}]
            ]
        }),
        OverlayType::Chat => json!({
            "events": [
                ["Chat.Line", {"platform": "twitch", "user": "ana_plays", "color": "#ff7ab8", "text": "Ready for the stream!"}],
                ["Chat.Line", {"platform": "youtube", "user": "Leo Martins", "color": "#5ad1ff", "text": "Audio and overlay look crisp."}]
            ]
        }),
        OverlayType::Goal => json!({
            "topics": {"goal.preview": {"current": 42, "target": 100}}
        }),
        OverlayType::Music => json!({
            "topics": {
                "song": {
                    "title": "Midnight Broadcast",
                    "artist": "Streamerz FM",
                    "album": "Live Sessions",
                    "playing": true,
                    "durationMs": 210000,
                    "positionMs": 64000,
                    "at": 0
                }
            }
        }),
        OverlayType::Poll => json!({
            "topics": {"poll.sample": {"votes": [18, 27, 9]}}
        }),
        OverlayType::Camera | OverlayType::Starting | OverlayType::Page => json!({}),
    }
}

fn escape_html(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// A type's own markup, the same alone and inside a full page.
fn widget_html(kind: OverlayType) -> &'static str {
    match kind {
        OverlayType::Alerts => {
            r#"  <section id="alert-card" class="panel alert-card hidden" role="status" aria-live="polite">
    <div class="band"></div>
    <div class="alert-row">
      <img id="alert-avatar" class="avatar hidden" alt="">
      <div class="alert-body">
        <div id="alert-badge" class="kicker">ALERT</div>
        <h1 id="alert-user" class="headline"></h1>
        <p id="alert-text" class="subline"></p>
      </div>
    </div>
  </section>"#
        }
        OverlayType::Chat => {
            r#"  <section class="panel chat-shell">
    <div class="band"></div>
    <div id="chat-list" class="chat-list" role="log" aria-live="polite"></div>
  </section>"#
        }
        OverlayType::Camera => {
            r#"  <section id="cam-frame" class="cam-frame">
    <div class="cam-inner"></div>
    <div id="cam-badge" class="panel cam-badge">
      <span class="dot"></span>
      <span id="cam-label">LIVE CAM</span>
    </div>
  </section>"#
        }
        OverlayType::Goal => {
            r#"  <section class="panel goal-card">
    <div class="band"></div>
    <div class="goal-head">
      <span id="goal-title" class="headline">Follower Goal</span>
      <span id="goal-count" class="goal-count">35 / 100</span>
    </div>
    <div class="goal-track">
      <div id="goal-fill" class="goal-fill"></div>
    </div>
  </section>"#
        }
        OverlayType::Music => {
            r#"  <section id="music-card" class="panel music-card">
    <div class="band"></div>
    <div class="music-row">
      <img id="music-cover" class="cover hidden" alt="">
      <div id="music-disc" class="disc"></div>
      <div class="music-meta">
        <div class="kicker">NOW PLAYING</div>
        <div id="music-title" class="headline">Waiting for music</div>
        <div id="music-artist" class="subline"></div>
        <div id="music-track" class="goal-track"><div id="music-fill" class="goal-fill"></div></div>
      </div>
    </div>
  </section>"#
        }
        OverlayType::Poll => {
            r#"  <section class="panel poll-card">
    <div class="band"></div>
    <div class="kicker">CHAT POLL (TYPE 1, 2 OR 3)</div>
    <h1 id="poll-question" class="headline">What should we play next?</h1>
    <div id="poll-options" class="poll-options"></div>
  </section>"#
        }
        OverlayType::Starting => {
            r#"  <section class="panel starting-card">
    <div class="band"></div>
    <div class="kicker">STREAMERZ</div>
    <h1 id="start-heading" class="headline">Starting Soon</h1>
    <p id="start-subtitle" class="subline">Grab a drink, we are going live shortly.</p>
    <div id="start-clock" class="clock">05:00</div>
  </section>"#
        }
        OverlayType::Page => "",
    }
}

fn render_html(spec: &BuildSpec) -> String {
    let title = escape_html(&spec.name);
    let kind_id = spec.kind.id();
    let preset_id = spec.preset.id();
    let body = if spec.kind == OverlayType::Page {
        let (cw, ch) = (spec.layout.width.max(1), spec.layout.height.max(1));
        let mut page = String::from("  <main id=\"root\" class=\"page\" data-kind=\"page\">\n");
        for kind in page_widgets(&spec.extras) {
            let (x, y, w, h) = widget_place(kind, cw, ch);
            let id = kind.id();
            page.push_str(&format!(
                "    <div id=\"w-{id}\" class=\"widget\" data-widget=\"{id}\" style=\"left:{x}px;top:{y}px;width:{w}px;height:{h}px\">\n"
            ));
            for line in widget_html(kind).lines() {
                page.push_str("    ");
                page.push_str(line);
                page.push('\n');
            }
            page.push_str("    </div>\n");
        }
        page.push_str("  </main>");
        page
    } else {
        let mut stage = format!("  <main id=\"root\" class=\"stage\" data-kind=\"{kind_id}\">\n");
        for line in widget_html(spec.kind).lines() {
            stage.push_str("  ");
            stage.push_str(line);
            stage.push('\n');
        }
        stage.push_str("  </main>");
        stage
    };
    format!(
        r#"<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <title>{title}</title>
  <link rel="stylesheet" href="style.css">
</head>
<body class="preset-{preset_id}" data-overlay-type="{kind_id}">
{body}
  <script src="overlay.js"></script>
</body>
</html>
"#
    )
}

fn render_css(spec: &BuildSpec) -> String {
    let opacity = spec.surface_opacity.clamp(0.15, 1.0);
    format!(
        r#":root {{
  --sz-primary: {primary};
  --sz-accent: {accent};
  --sz-bg: {bg};
  --sz-surface: {surface};
  --sz-text: {text};
  --sz-opacity: {opacity:.2};
  --sz-font: {font};
  --sz-size: {size}px;
  --sz-margin: {margin}px;
  --sz-align: {align};
}}

* {{ box-sizing: border-box; }}

html, body {{
  margin: 0;
  padding: 0;
  width: 100%;
  height: 100%;
  overflow: hidden;
  background: transparent;
  color: var(--sz-text);
  font-family: var(--sz-font), sans-serif;
  font-size: var(--sz-size);
  line-height: 1.35;
  -webkit-font-smoothing: antialiased;
}}

body.solid-bg {{
  background: var(--sz-bg);
}}

.stage {{
  width: 100%;
  height: 100%;
  padding: var(--sz-margin);
  display: flex;
  align-items: center;
  justify-content: center;
  text-align: var(--sz-align);
  transition: opacity 220ms ease;
}}

.stage.is-hidden {{
  opacity: 0;
  pointer-events: none;
}}

.hidden {{
  display: none !important;
}}

/* Full page: each widget sits in its own box, in canvas pixels */
.page {{
  position: relative;
  width: 100%;
  height: 100%;
  text-align: var(--sz-align);
  transition: opacity 220ms ease;
}}
.page.is-hidden {{
  opacity: 0;
}}
.widget {{
  position: absolute;
  display: flex;
  flex-direction: column;
  justify-content: center;
  transition: opacity 220ms ease;
}}
.widget.is-off {{
  opacity: 0;
  pointer-events: none;
}}
.widget > .chat-shell,
.widget > .cam-frame {{
  flex: 1;
  min-height: 0;
}}

.panel {{
  position: relative;
  width: 100%;
  color: var(--sz-text);
  background: color-mix(in srgb, var(--sz-surface) calc(var(--sz-opacity) * 100%), transparent);
  border: 1px solid color-mix(in srgb, var(--sz-text) 16%, transparent);
  border-radius: 16px;
  padding: 18px 22px;
  overflow: hidden;
  transition: transform 240ms ease, opacity 240ms ease;
}}

.band {{
  position: absolute;
  inset: 0 auto 0 0;
  width: 4px;
  background: var(--sz-primary);
}}

.kicker {{
  font-size: 0.68em;
  font-weight: 700;
  letter-spacing: 0.08em;
  text-transform: uppercase;
  color: var(--sz-accent);
  margin-bottom: 4px;
}}

.headline {{
  margin: 0;
  font-size: 1.25em;
  font-weight: 700;
  color: var(--sz-text);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}}

.subline {{
  margin: 4px 0 0;
  font-size: 0.9em;
  color: color-mix(in srgb, var(--sz-text) 84%, var(--sz-surface));
  overflow-wrap: anywhere;
}}

/* Preset: Liquid Glass */
body.preset-glass .panel {{
  backdrop-filter: blur(16px) saturate(140%);
  -webkit-backdrop-filter: blur(16px) saturate(140%);
  border: 1px solid color-mix(in srgb, var(--sz-text) 24%, transparent);
  box-shadow: 0 12px 32px rgba(0, 0, 0, 0.28);
}}

/* Preset: Broadcast Clean */
body.preset-broadcast .panel {{
  border-radius: 6px;
  background: var(--sz-surface);
  border: 1px solid color-mix(in srgb, var(--sz-primary) 55%, var(--sz-surface));
  padding-left: 26px;
}}
body.preset-broadcast .band {{
  width: 8px;
}}

/* Preset: Cyber Neon */
body.preset-neon .panel {{
  border-radius: 10px;
  border: 1.5px solid var(--sz-accent);
  box-shadow: 0 0 18px color-mix(in srgb, var(--sz-accent) 42%, transparent);
}}
body.preset-neon .band {{
  background: var(--sz-accent);
}}

/* Preset: Cozy Night */
body.preset-cozy .panel {{
  border-radius: 24px;
  background: color-mix(in srgb, var(--sz-surface) 90%, var(--sz-primary) 10%);
  border: 1px solid color-mix(in srgb, var(--sz-accent) 28%, transparent);
}}

/* Preset: Minimal Pro */
body.preset-minimal .panel {{
  border-radius: 8px;
  box-shadow: none;
  border: 1px solid color-mix(in srgb, var(--sz-text) 14%, transparent);
  padding: 14px 18px;
}}
body.preset-minimal .band {{
  width: 3px;
  background: var(--sz-accent);
}}

/* Preset: Game Matched */
body.preset-game .panel {{
  border-radius: 12px;
  border: 2px solid var(--sz-primary);
  box-shadow: 0 10px 24px rgba(0, 0, 0, 0.34);
}}
body.preset-game .band {{
  width: 6px;
  background: linear-gradient(180deg, var(--sz-primary), var(--sz-accent));
}}

/* Alert Box */
.alert-row {{
  display: flex;
  align-items: center;
  gap: 16px;
}}
.avatar {{
  width: 56px;
  height: 56px;
  border-radius: 50%;
  object-fit: cover;
  border: 2px solid var(--sz-primary);
  flex: none;
}}
.alert-body {{ min-width: 0; flex: 1; }}

/* Multi-Platform Chat */
.chat-shell {{
  height: 100%;
  display: flex;
  flex-direction: column;
  justify-content: flex-end;
}}
.chat-shell:has(.chat-list:empty) {{ visibility: hidden; }}
.chat-list {{
  display: flex;
  flex-direction: column;
  gap: 8px;
  overflow: hidden;
}}
.chat-item {{
  display: block;
  padding: 6px 10px;
  border-radius: 8px;
  background: color-mix(in srgb, var(--sz-bg) 52%, transparent);
  text-align: left;
  overflow-wrap: anywhere;
}}
.chat-tag, .chat-user {{ margin-right: 8px; }}
.chat-tag {{
  font-size: 0.7em;
  font-weight: 700;
  text-transform: uppercase;
  padding: 2px 6px;
  border-radius: 4px;
  background: var(--sz-primary);
  color: var(--sz-text);
  flex: none;
}}
.chat-user {{
  font-weight: 700;
  color: var(--sz-accent);
  flex: none;
}}

/* Vertical Cam Frame */
.cam-frame {{
  position: relative;
  width: 100%;
  height: 100%;
  border: 4px solid var(--sz-primary);
  border-radius: 20px;
  box-shadow: inset 0 0 0 2px color-mix(in srgb, var(--sz-accent) 45%, transparent);
}}
.cam-inner {{
  width: 100%;
  height: 100%;
}}
.cam-badge {{
  position: absolute;
  left: 16px;
  bottom: 16px;
  width: auto;
  display: inline-flex;
  align-items: center;
  gap: 8px;
  padding: 8px 14px;
  font-size: 0.85em;
  font-weight: 700;
}}
.dot {{
  width: 10px;
  height: 10px;
  border-radius: 50%;
  background: var(--sz-accent);
}}

/* Goal Bar */
.goal-head {{
  display: flex;
  justify-content: space-between;
  align-items: baseline;
  gap: 12px;
  margin-bottom: 10px;
}}
.goal-count {{
  font-weight: 700;
  color: var(--sz-accent);
  flex: none;
}}
.goal-track {{
  width: 100%;
  height: 14px;
  border-radius: 999px;
  background: color-mix(in srgb, var(--sz-bg) 75%, transparent);
  overflow: hidden;
}}
.goal-fill {{
  height: 100%;
  width: 35%;
  border-radius: 999px;
  background: linear-gradient(90deg, var(--sz-primary), var(--sz-accent));
  transition: width 320ms ease;
}}

/* Now Playing */
.music-row {{
  display: flex;
  align-items: center;
  gap: 14px;
  text-align: left;
}}
.cover, .disc {{
  width: 68px;
  height: 68px;
  border-radius: 10px;
  flex: none;
  object-fit: cover;
  background: linear-gradient(135deg, var(--sz-primary), var(--sz-accent));
}}
.music-meta {{ min-width: 0; flex: 1; }}
.music-meta .goal-track {{ margin-top: 8px; height: 8px; }}

/* Chat Poll */
.poll-options {{
  display: flex;
  flex-direction: column;
  gap: 10px;
  margin-top: 12px;
}}
.poll-row {{
  display: flex;
  flex-direction: column;
  gap: 4px;
  text-align: left;
}}
.poll-row-head {{
  display: flex;
  justify-content: space-between;
  gap: 8px;
  font-size: 0.9em;
}}

/* Starting Soon */
.starting-card {{
  max-width: 960px;
  padding: 40px 48px;
}}
.clock {{
  margin-top: 18px;
  font-size: 2.1em;
  font-weight: 700;
  font-variant-numeric: tabular-nums;
  color: var(--sz-accent);
}}

@media (prefers-reduced-motion: reduce) {{
  *, *::before, *::after {{ transition: none !important; animation: none !important; }}
}}
"#,
        primary = spec.colors.primary,
        accent = spec.colors.accent,
        bg = spec.colors.background,
        surface = spec.colors.surface,
        text = spec.colors.text,
        opacity = opacity,
        font = spec.layout.font,
        size = spec.layout.font_size,
        margin = spec.layout.margin,
        align = spec.layout.align,
    )
}

fn render_js(kind: OverlayType, widgets: &[OverlayType]) -> String {
    let common = r#"(function () {
  "use strict";
  const sz = window.streamerz;
  const root = document.getElementById("root");
  let settings = (sz && sz.settings) || {};

  function applyBase(s) {
    settings = s || {};
    const style = document.documentElement.style;
    if (s.primaryColor) style.setProperty("--sz-primary", s.primaryColor);
    if (s.accentColor) style.setProperty("--sz-accent", s.accentColor);
    if (s.backgroundColor) style.setProperty("--sz-bg", s.backgroundColor);
    if (s.surfaceColor) style.setProperty("--sz-surface", s.surfaceColor);
    if (s.textColor) style.setProperty("--sz-text", s.textColor);
    if (typeof s.surfaceOpacity === "number") {
      style.setProperty("--sz-opacity", String(Math.max(0.15, Math.min(1, s.surfaceOpacity / 100))));
    }
    if (s.fontFamily) style.setProperty("--sz-font", s.fontFamily);
    if (typeof s.fontSize === "number") style.setProperty("--sz-size", s.fontSize + "px");
    if (typeof s.safeMargin === "number") style.setProperty("--sz-margin", s.safeMargin + "px");
    if (s.align) style.setProperty("--sz-align", s.align);
    document.body.classList.toggle("solid-bg", Boolean(s.solidBackground));
    const presets = ["glass", "broadcast", "neon", "cozy", "minimal", "game"];
    for (const p of presets) document.body.classList.remove("preset-" + p);
    if (s.preset && presets.includes(s.preset)) document.body.classList.add("preset-" + s.preset);
  }

  if (sz && typeof sz.control === "function") {
    sz.control("visible", (val) => {
      if (root) root.classList.toggle("is-hidden", val === false);
    });
  }
"#;

    if kind != OverlayType::Page {
        let specific = widget_js(kind);
        return format!("{common}{specific}}})();\n");
    }
    // A full page runs each widget's script in its own block (their names stay apart), then
    // places the widgets from their settings and shows or hides each with its live control.
    let mut page = String::from(common);
    for widget in widgets {
        page.push_str("\n  {");
        page.push_str(widget_js(*widget));
        page.push_str("  }\n");
    }
    let ids: Vec<String> = widgets.iter().map(|w| format!("\"{}\"", w.id())).collect();
    page.push_str(&format!(
        r#"
  const widgets = [{ids}];
  const sides = [["X", "left"], ["Y", "top"], ["W", "width"], ["H", "height"]];
  function place(s) {{
    for (const id of widgets) {{
      const box = document.getElementById("w-" + id);
      if (!box) continue;
      for (const [key, side] of sides) {{
        const v = s && s[id + key];
        if (typeof v === "number") box.style[side] = Math.max(0, v) + "px";
      }}
    }}
  }}
  if (sz && typeof sz.onSettings === "function") sz.onSettings(place);
  else place(settings);
  if (sz && typeof sz.control === "function") {{
    for (const id of widgets) {{
      const box = document.getElementById("w-" + id);
      sz.control("show" + id[0].toUpperCase() + id.slice(1), (v) => {{
        if (box) box.classList.toggle("is-off", v === false);
      }});
    }}
  }}
}})();
"#,
        ids = ids.join(", ")
    ));
    page
}

/// A type's own script, run after the shared one (`sz`, `root`, `settings`, `applyBase`).
fn widget_js(kind: OverlayType) -> &'static str {
    match kind {
        OverlayType::Alerts => {
            r#"
  const card = document.getElementById("alert-card");
  const avatar = document.getElementById("alert-avatar");
  const badge = document.getElementById("alert-badge");
  const userEl = document.getElementById("alert-user");
  const textEl = document.getElementById("alert-text");
  const queue = [];
  let active = null;
  let paused = false;
  let timer = null;

  function showNext() {
    if (paused || active || queue.length === 0) return;
    active = queue.shift();
    if (badge) badge.textContent = String(active.kind || "alert").toUpperCase();
    if (userEl) userEl.textContent = active.user || settings.headline || "New Alert";
    if (textEl) textEl.textContent = active.event || active.text || "";
    if (avatar) {
      if (settings.showAvatar !== false && active.avatar) {
        avatar.src = active.avatar;
        avatar.classList.remove("hidden");
      } else {
        avatar.classList.add("hidden");
      }
    }
    if (card) card.classList.remove("hidden");
    const secs = Math.max(2, Number(settings.durationSecs || 5));
    clearTimeout(timer);
    timer = setTimeout(() => {
      active = null;
      if (queue.length === 0 && card) card.classList.add("hidden");
      showNext();
    }, secs * 1000);
  }

  function enqueue(item) {
    queue.push(item || {});
    showNext();
  }

  if (sz && typeof sz.onSettings === "function") {
    sz.onSettings((s) => {
      applyBase(s);
      if (!active && sz.preview) {
        enqueue({ user: "ana_plays", kind: "follow", event: s.headline || "Followed the channel" });
      }
    });
  } else {
    applyBase(settings);
    enqueue({ user: "ana_plays", kind: "follow", event: "Followed the channel" });
  }
  if (sz && typeof sz.alerts === "function") window.streamerz.alerts(enqueue);
  if (sz && typeof sz.control === "function") {
    sz.control("paused", (v) => { paused = Boolean(v); if (!paused) showNext(); });
    sz.control("skip", () => { clearTimeout(timer); active = null; if (card) card.classList.add("hidden"); showNext(); });
  }
"#
        }
        OverlayType::Chat => {
            r#"
  const list = document.getElementById("chat-list");
  function pushLine(line) {
    if (!list || !line) return;
    const row = document.createElement("div");
    row.className = "chat-item";
    if (settings.showPlatform !== false && line.platform) {
      const tag = document.createElement("span");
      tag.className = "chat-tag";
      tag.textContent = String(line.platform);
      row.appendChild(tag);
    }
    const name = document.createElement("span");
    name.className = "chat-user";
    name.textContent = String(line.user || "Viewer");
    row.appendChild(name);
    const body = document.createElement("span");
    body.textContent = String(line.text || "");
    row.appendChild(body);
    list.appendChild(row);
    const limit = Math.max(3, Number(settings.maxMessages || 12));
    while (list.children.length > limit) list.removeChild(list.firstChild);
  }
  if (sz && typeof sz.onSettings === "function") {
    sz.onSettings((s) => applyBase(s));
  } else {
    applyBase(settings);
  }
  if (sz && typeof sz.chat === "function") {
    window.streamerz.chat(pushLine, { history: 6 });
  }
  if (sz && typeof sz.control === "function") {
    sz.control("clear", () => { if (list) list.replaceChildren(); });
  }
  if (sz && sz.preview && list && list.children.length === 0) {
    pushLine({ platform: "twitch", user: "ana_plays", text: "Chat overlay connected." });
    pushLine({ platform: "youtube", user: "Leo Martins", text: "Multi-platform messages appear here." });
  }
"#
        }
        OverlayType::Camera => {
            r#"
  const frame = document.getElementById("cam-frame");
  const badge = document.getElementById("cam-badge");
  const label = document.getElementById("cam-label");
  function applyCam(s) {
    applyBase(s);
    if (frame) {
      if (typeof s.borderWidth === "number") frame.style.borderWidth = s.borderWidth + "px";
      if (typeof s.cornerRadius === "number") frame.style.borderRadius = s.cornerRadius + "px";
    }
    if (label) label.textContent = String(s.frameLabel || "LIVE CAM");
    if (badge) badge.classList.toggle("hidden", s.showBadge === false);
  }
  if (sz && typeof sz.onSettings === "function") sz.onSettings(applyCam);
  else applyCam(settings);
"#
        }
        OverlayType::Goal => {
            r#"
  const titleEl = document.getElementById("goal-title");
  const countEl = document.getElementById("goal-count");
  const fillEl = document.getElementById("goal-fill");
  let current = 35;
  let target = 100;

  function draw() {
    const safeTarget = Math.max(1, target);
    const pct = Math.max(0, Math.min(100, (current / safeTarget) * 100));
    if (titleEl) titleEl.textContent = String(settings.goalTitle || "Follower Goal");
    if (countEl) countEl.textContent = current + " / " + safeTarget;
    if (fillEl) fillEl.style.width = pct.toFixed(1) + "%";
  }

  function applyGoal(s) {
    applyBase(s);
    current = Math.max(0, Number(s.goalCurrent ?? current));
    target = Math.max(1, Number(s.goalTarget ?? target));
    draw();
  }
  if (sz && typeof sz.onSettings === "function") sz.onSettings(applyGoal);
  else applyGoal(settings);
  if (sz && typeof sz.alerts === "function") {
    window.streamerz.alerts((ev) => {
      if (!ev) return;
      const wanted = String(settings.goalKind || "follow");
      if (ev.kind === wanted || wanted === "any") {
        current += 1;
        draw();
        if (!sz.testing && typeof sz.set === "function") window.streamerz.set("goalCurrent", current);
      }
    });
  }
  if (sz && typeof sz.control === "function") {
    sz.control("addOne", () => { current += 1; draw(); });
    sz.control("resetGoal", () => { current = 0; draw(); });
  }
"#
        }
        OverlayType::Music => {
            r#"
  const card = document.getElementById("music-card");
  const cover = document.getElementById("music-cover");
  const disc = document.getElementById("music-disc");
  const titleEl = document.getElementById("music-title");
  const artistEl = document.getElementById("music-artist");
  const trackEl = document.getElementById("music-track");
  const fillEl = document.getElementById("music-fill");
  let song = null;

  function drawSong() {
    const playing = Boolean(song && song.title);
    if (card) card.classList.toggle("hidden", Boolean(settings.hideWhenPaused && (!song || !song.playing)));
    if (titleEl) titleEl.textContent = playing ? String(song.title) : String(settings.idleText || "Waiting for music");
    if (artistEl) artistEl.textContent = playing ? String(song.artist || "") : "";
    if (cover && disc) {
      if (playing && song.cover) {
        cover.src = song.cover;
        cover.classList.remove("hidden");
        disc.classList.add("hidden");
      } else {
        cover.classList.add("hidden");
        disc.classList.remove("hidden");
      }
    }
    if (trackEl) trackEl.classList.toggle("hidden", settings.showProgress === false);
    if (fillEl) {
      const dur = Number(song && song.durationMs || 0);
      const pos = sz && typeof sz.position === "function" && song ? sz.position(song) : Number(song && song.positionMs || 0);
      const pct = dur > 0 ? Math.max(0, Math.min(100, (pos / dur) * 100)) : 0;
      fillEl.style.width = pct.toFixed(1) + "%";
    }
  }

  if (sz && typeof sz.onSettings === "function") sz.onSettings((s) => { applyBase(s); drawSong(); });
  else { applyBase(settings); drawSong(); }
  if (sz && typeof sz.song === "function") sz.song((next) => { song = next; drawSong(); });
  setInterval(() => { if (song && song.playing) drawSong(); }, 1000);
"#
        }
        OverlayType::Poll => {
            r#"
  const questionEl = document.getElementById("poll-question");
  const optionsEl = document.getElementById("poll-options");
  let votes = [12, 19, 7];

  function drawPoll() {
    if (questionEl) questionEl.textContent = String(settings.pollQuestion || "What should we play next?");
    const labels = [
      String(settings.optionOne || "Option 1"),
      String(settings.optionTwo || "Option 2"),
      String(settings.optionThree || "Option 3")
    ];
    const total = votes.reduce((a, b) => a + b, 0);
    if (!optionsEl) return;
    optionsEl.replaceChildren();
    labels.forEach((label, idx) => {
      const count = votes[idx] || 0;
      const pct = total > 0 ? Math.round((count / total) * 100) : 0;
      const row = document.createElement("div");
      row.className = "poll-row";
      const head = document.createElement("div");
      head.className = "poll-row-head";
      const left = document.createElement("span");
      left.textContent = (idx + 1) + ". " + label;
      const right = document.createElement("span");
      right.textContent = pct + "% (" + count + ")";
      head.appendChild(left);
      head.appendChild(right);
      const track = document.createElement("div");
      track.className = "goal-track";
      const fill = document.createElement("div");
      fill.className = "goal-fill";
      fill.style.width = pct + "%";
      track.appendChild(fill);
      row.appendChild(head);
      row.appendChild(track);
      optionsEl.appendChild(row);
    });
  }

  if (sz && typeof sz.onSettings === "function") sz.onSettings((s) => { applyBase(s); drawPoll(); });
  else { applyBase(settings); drawPoll(); }
  if (sz && typeof sz.chat === "function") {
    window.streamerz.chat((line) => {
      const m = String(line && line.text || "").trim();
      if (m === "1" || m === "2" || m === "3") {
        votes[Number(m) - 1] += 1;
        drawPoll();
      }
    });
  }
  if (sz && typeof sz.on === "function") {
    sz.on("poll.sample", (v) => {
      if (v && Array.isArray(v.votes) && v.votes.length === 3) {
        votes = v.votes.map((n) => Math.max(0, Number(n) || 0));
        drawPoll();
      }
    });
  }
  if (sz && typeof sz.control === "function") {
    sz.control("resetPoll", () => { votes = [0, 0, 0]; drawPoll(); });
  }
"#
        }
        OverlayType::Starting => {
            r#"
  const headingEl = document.getElementById("start-heading");
  const subtitleEl = document.getElementById("start-subtitle");
  const clockEl = document.getElementById("start-clock");
  let remaining = 300;

  function drawClock() {
    if (headingEl) headingEl.textContent = String(settings.heading || "Starting Soon");
    if (subtitleEl) subtitleEl.textContent = String(settings.subtitle || "");
    if (!clockEl) return;
    if (Number(settings.countdownMinutes || 0) <= 0) {
      clockEl.classList.add("hidden");
      return;
    }
    clockEl.classList.remove("hidden");
    const mins = Math.floor(remaining / 60);
    const secs = remaining % 60;
    clockEl.textContent = String(mins).padStart(2, "0") + ":" + String(secs).padStart(2, "0");
  }

  if (sz && typeof sz.onSettings === "function") {
    sz.onSettings((s) => {
      applyBase(s);
      remaining = Math.max(0, Math.round(Number(s.countdownMinutes ?? 5) * 60));
      drawClock();
    });
  } else {
    applyBase(settings);
    drawClock();
  }
  setInterval(() => {
    if (remaining > 0) { remaining -= 1; drawClock(); }
  }, 1000);
  if (sz && typeof sz.control === "function") {
    sz.control("restartTimer", () => {
      remaining = Math.max(0, Math.round(Number(settings.countdownMinutes ?? 5) * 60));
      drawClock();
    });
  }
"#
        }
        OverlayType::Page => "",
    }
}

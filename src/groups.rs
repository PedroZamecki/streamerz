//! Reusable action groups: a name that holds actions, and with them typed variables (the group's
//! settings), the commands and timers it uses, and files such as an overlay. Values live in
//! `Config.action_group_variables` (read by actions as `%group.name%`); everything else about a group
//! is its [`Meta`] in `Config.action_groups`. Both travel in an export, so a group is shared whole.
use crate::engine::PLATFORMS;
use crate::model::Obj;
use crate::Config;
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

pub mod kinds;

/// What a variable holds. A duration is whole milliseconds, shown and typed as `h:mm:ss`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    #[default]
    Text,
    Integer,
    Number,
    Boolean,
    Duration,
    /// One of a list of words the creator gives.
    Choice,
    /// A colour as `#rrggbb`, or `#rrggbbaa` when it is see-through: picked, not typed.
    Color,
    /// A number between the setting's `min` and `max`, set by dragging.
    Slider,
    /// Text of several lines: a list with one item per line.
    Lines,
    /// The name of a font, picked from the ones installed on this computer (empty: the system's).
    Font,
    /// One of the group's own files (a picture, a sound, a video), or a web address; empty for none.
    /// A page gets it as an address it can load.
    File,
    /// Some of the platforms: a list of `twitch`, `youtube`, `kick`, `tiktok`.
    Platforms,
    /// One of the actions connected to the overlay, by its id (empty: none).
    Action,
    /// Rows of the columns the setting declares: a list of objects.
    List,
    /// A day as `YYYY-MM-DD` (empty: none).
    Date,
    /// A time of day as `HH:MM` (empty: none).
    Time,
    /// A moment, in milliseconds since 1970 (0: none).
    #[serde(rename = "datetime")]
    DateTime,
    /// Two numbers between `min` and `max`: `[from, to]`.
    Range,
    /// A number from 0 to 100.
    Percent,
    /// Where on the page: `{anchor, x, y}` (an anchor of [`kinds::ANCHORS`], and pixels from it).
    Position,
    /// `{width, height}` in pixels.
    Size,
    /// `{name, durationMs, delayMs, easing}`: one of [`kinds::ANIMATIONS`].
    Animation,
    /// A CSS easing (`ease-out`, `cubic-bezier(...)`).
    Easing,
    /// A CSS `linear-gradient(...)`.
    Gradient,
    /// `{font, size, weight, color, outline, outlineColor, shadow}`.
    TextStyle,
    /// `{file, volume}`: one of the group's sounds and how loud, 0 to 100.
    Sound,
    /// Some kinds of events (`follow`, `sub`, `raid`...): a list.
    Event,
    /// A channel reward: `{platform, id, title}` (empty: none).
    Reward,
    /// A TikTok gift: `{id, name, coins, picture}` (empty: none).
    Gift,
    /// The name of a user group.
    #[serde(rename = "usergroup")]
    UserGroup,
    /// The name of an OBS scene.
    Scene,
    /// The name of an OBS source.
    Source,
    /// CSS, HTML or JavaScript.
    Code,
    /// Any value, typed as JSON.
    Json,
    /// No value: pressing it publishes the topic `<group>.<name>`.
    Button,
    /// Any value, kept and shared but not shown in the form.
    Hidden,
}

impl Kind {
    /// Every kind, in the order the guide lists them (the guide's test goes through them, and the
    /// template editor takes each by its name).
    pub const ALL: [Kind; 36] = [
        Kind::Text,
        Kind::Lines,
        Kind::Integer,
        Kind::Number,
        Kind::Slider,
        Kind::Boolean,
        Kind::Choice,
        Kind::Color,
        Kind::Font,
        Kind::Duration,
        Kind::File,
        Kind::Platforms,
        Kind::Action,
        Kind::List,
        Kind::Date,
        Kind::Time,
        Kind::DateTime,
        Kind::Range,
        Kind::Percent,
        Kind::Position,
        Kind::Size,
        Kind::Animation,
        Kind::Easing,
        Kind::Gradient,
        Kind::TextStyle,
        Kind::Sound,
        Kind::Event,
        Kind::Reward,
        Kind::Gift,
        Kind::UserGroup,
        Kind::Scene,
        Kind::Source,
        Kind::Code,
        Kind::Json,
        Kind::Button,
        Kind::Hidden,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Kind::Text => "text",
            Kind::Integer => "integer",
            Kind::Number => "number",
            Kind::Boolean => "boolean",
            Kind::Duration => "duration",
            Kind::Choice => "choice",
            Kind::Color => "color",
            Kind::Slider => "slider",
            Kind::Lines => "lines",
            Kind::Font => "font",
            Kind::File => "file",
            Kind::Platforms => "platforms",
            Kind::Action => "action",
            Kind::List => "list",
            Kind::Date => "date",
            Kind::Time => "time",
            Kind::DateTime => "datetime",
            Kind::Range => "range",
            Kind::Percent => "percent",
            Kind::Position => "position",
            Kind::Size => "size",
            Kind::Animation => "animation",
            Kind::Easing => "easing",
            Kind::Gradient => "gradient",
            Kind::TextStyle => "textStyle",
            Kind::Sound => "sound",
            Kind::Event => "event",
            Kind::Reward => "reward",
            Kind::Gift => "gift",
            Kind::UserGroup => "usergroup",
            Kind::Scene => "scene",
            Kind::Source => "source",
            Kind::Code => "code",
            Kind::Json => "json",
            Kind::Button => "button",
            Kind::Hidden => "hidden",
        }
    }

    pub fn accepts(self, v: &Value) -> bool {
        match self {
            Kind::Text | Kind::Choice | Kind::Lines | Kind::Font | Kind::File | Kind::Action => v.is_string(),
            Kind::Platforms => v
                .as_array()
                .is_some_and(|list| list.iter().all(|p| p.as_str().is_some_and(|p| PLATFORMS.contains(&p)))),
            // The rows are checked against the columns by the setting (`Def::accepts`).
            Kind::List => v.as_array().is_some_and(|rows| rows.iter().all(Value::is_object)),
            Kind::Color => v.as_str().is_some_and(is_color),
            Kind::Integer => v.as_i64().is_some(),
            Kind::Number | Kind::Slider => v.is_number(),
            Kind::Boolean => v.is_boolean(),
            Kind::Duration | Kind::DateTime => v.as_u64().is_some(),
            Kind::Date => v.as_str().is_some_and(|s| s.is_empty() || kinds::date(s).is_some()),
            Kind::Time => v.as_str().is_some_and(|s| s.is_empty() || kinds::time(s).is_some()),
            Kind::Easing | Kind::Gradient | Kind::UserGroup | Kind::Scene | Kind::Source | Kind::Code => v.is_string(),
            Kind::Percent => v.as_f64().is_some_and(|n| (0.0..=100.0).contains(&n)),
            Kind::Range => v.as_array().is_some_and(|pair| {
                pair.len() == 2
                    && match (pair[0].as_f64(), pair[1].as_f64()) {
                        (Some(a), Some(b)) => a <= b,
                        _ => false,
                    }
            }),
            Kind::Event => v
                .as_array()
                .is_some_and(|list| list.iter().all(|k| k.as_str().is_some_and(kinds::is_event))),
            Kind::Position | Kind::Size | Kind::Animation | Kind::TextStyle | Kind::Sound => {
                kinds::object_fits(self, v)
            }
            Kind::Reward | Kind::Gift => v.is_object(),
            Kind::Json | Kind::Button | Kind::Hidden => true,
        }
    }

    /// A value typed as text (in a form), as this kind.
    pub fn parse(self, text: &str) -> Result<Value, String> {
        let t = text.trim();
        if let Some(value) = kinds::parse(self, t) {
            return value;
        }
        match self {
            Kind::Text | Kind::Choice | Kind::Lines | Kind::Font | Kind::Code => Ok(Value::String(text.to_string())),
            Kind::File | Kind::Action => Ok(Value::String(t.to_string())),
            Kind::Platforms => {
                let named: Vec<String> = t
                    .split(|c: char| c == ',' || c.is_whitespace())
                    .filter(|p| !p.is_empty())
                    .map(str::to_ascii_lowercase)
                    .collect();
                match named.iter().find(|p| !PLATFORMS.contains(&p.as_str())) {
                    Some(unknown) => Err(format!("{unknown} is not one of {}", PLATFORMS.join(", "))),
                    None => Ok(json!(named)),
                }
            }
            // Rows need the setting's columns: `Def::parse` reads them.
            Kind::List => Err("a list is read by its setting".into()),
            Kind::Color => Some(t.to_ascii_lowercase())
                .filter(|c| is_color(c))
                .map(Value::String)
                .ok_or_else(|| "not a colour (#rrggbb)".into()),
            Kind::Integer => t
                .parse::<i64>()
                .map(Value::from)
                .map_err(|_| "not a whole number".into()),
            Kind::Number | Kind::Slider => t
                .parse::<f64>()
                .ok()
                .filter(|n| n.is_finite())
                .map(|n| {
                    if n.fract() == 0.0 && n.abs() < 1e15 {
                        json!(n as i64)
                    } else {
                        json!(n)
                    }
                })
                .ok_or_else(|| "not a number".into()),
            Kind::Boolean => match t.to_ascii_lowercase().as_str() {
                "true" | "yes" | "on" | "1" => Ok(json!(true)),
                "false" | "no" | "off" | "0" => Ok(json!(false)),
                _ => Err("not true or false".into()),
            },
            Kind::Duration => parse_duration(t).map(Value::from).ok_or_else(|| "not a time".into()),
            // Read by `kinds::parse` above.
            _ => Ok(Value::String(t.to_string())),
        }
    }

    /// A value as the text a form shows.
    pub fn show(self, v: &Value) -> String {
        match (self, v) {
            (Kind::Json | Kind::Hidden, v) => serde_json::to_string(v).unwrap_or_default(),
            (_, Value::String(s)) => s.clone(),
            (Kind::Duration, v) => format_duration(v.as_u64().unwrap_or(0)),
            (Kind::DateTime, v) => kinds::show_moment(v.as_u64().unwrap_or(0)),
            (Kind::Range, Value::Array(pair)) => pair.iter().map(Value::to_string).collect::<Vec<_>>().join(" - "),
            (Kind::Event, Value::Array(list)) => list.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", "),
            (Kind::Platforms, Value::Array(list)) => {
                list.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", ")
            }
            (_, v) => v.to_string(),
        }
    }
}

/// `#rrggbb` or `#rrggbbaa`.
pub fn is_color(text: &str) -> bool {
    text.strip_prefix('#')
        .is_some_and(|hex| matches!(hex.len(), 6 | 8) && hex.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// `h:mm:ss`, with `.mmm` when there are milliseconds.
pub fn format_duration(ms: u64) -> String {
    let base = format!("{}:{:02}:{:02}", ms / 3_600_000, ms / 60_000 % 60, ms / 1_000 % 60);
    if ms.is_multiple_of(1_000) {
        base
    } else {
        format!("{base}.{:03}", ms % 1_000)
    }
}

/// A time as `h:mm:ss[.mmm]`, `m:ss`, a plain number of seconds, or units such as `1h 30m 5s 200ms`.
pub fn parse_duration(s: &str) -> Option<u64> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    if s.contains(':') {
        let (clock, frac) = match s.split_once('.') {
            Some((clock, frac)) if !frac.is_empty() => (clock, frac),
            Some(_) => return None,
            None => (s, ""),
        };
        if frac.len() > 3 || !frac.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let parts: Vec<u64> = clock
            .split(':')
            .map(|p| {
                let p = p.trim();
                (!p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
                    .then(|| p.parse().ok())
                    .flatten()
            })
            .collect::<Option<_>>()?;
        let (h, m, sec) = match parts[..] {
            [m, s] => (0, m, s),
            [h, m, s] => (h, m, s),
            _ => return None,
        };
        if (parts.len() == 3 && m >= 60) || sec >= 60 {
            return None;
        }
        let frac = if frac.is_empty() {
            0
        } else {
            frac.parse::<u64>().ok()? * 10u64.pow(3 - frac.len() as u32)
        };
        return h
            .checked_mul(3_600_000)?
            .checked_add(m.checked_mul(60_000)?)?
            .checked_add(sec * 1_000 + frac);
    }
    if let Ok(seconds) = s.parse::<f64>() {
        return (seconds.is_finite() && (0.0..1e12).contains(&seconds)).then(|| (seconds * 1000.0).round() as u64);
    }
    let (mut total, mut number, mut seen) = (0u64, String::new(), false);
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c.is_ascii_digit() || c == '.' {
            number.push(c);
        } else if c.is_whitespace() {
            continue;
        } else {
            let mut unit = c.to_string();
            while let Some(n) = chars.peek().filter(|n| n.is_ascii_alphabetic()) {
                unit.push(*n);
                chars.next();
            }
            let per = match unit.to_ascii_lowercase().as_str() {
                "h" => 3_600_000.0,
                "m" => 60_000.0,
                "s" => 1_000.0,
                "ms" => 1.0,
                _ => return None,
            };
            let n: f64 = number.parse().ok()?;
            number.clear();
            let ms = n * per;
            if !ms.is_finite() || !(0.0..1e15).contains(&ms) {
                return None;
            }
            total = total.checked_add(ms.round() as u64)?;
            seen = true;
        }
    }
    (number.is_empty() && seen).then_some(total)
}

/// A setting of a group, as its creator declared it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Def {
    /// The name actions use: `%group.name%`.
    pub name: String,
    pub label: String,
    pub kind: Kind,
    pub default: Value,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// What a choice can be.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<String>,
    /// The ends of a slider and how far one step moves it (0 to 100 by 1 when not given).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<f64>,
    /// A heading drawn above this setting in the form: the settings from here on belong to it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub section: String,
    /// Shown in the form only while another setting (a choice or a check box) has this value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub show_if: Option<ShowIf>,
    /// What a `file` may be: `image`, `sound`, `video` or `font` (empty: any file). On a `text`, the list it is
    /// picked from: `ai.agents` or `ai.models`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub accept: String,
    /// The columns of a `list`: each a setting of a simple kind (its `default` fills a new row).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub columns: Vec<Def>,
    /// Values one click away under a `time`, `duration` or `datetime` box, as they are typed (`5m`,
    /// `20:00`, `+15m`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub presets: Vec<String>,
    /// What of My look it follows until it is changed: one of `core::look::KEYS` (empty: nothing).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub look: String,
}

/// The kinds a column of a `list` can be: what fits in one cell of a line.
pub const COLUMN_KINDS: [Kind; 8] = [
    Kind::Text,
    Kind::Integer,
    Kind::Number,
    Kind::Slider,
    Kind::Boolean,
    Kind::Choice,
    Kind::Color,
    Kind::Duration,
];

/// What separates the cells of a row typed as a line: `Pizza | 2 | #ff0000`.
pub const CELLS: &str = "|";

/// The file extensions each `accept` of a `file` setting stands for.
pub fn accepted(accept: &str) -> &'static [&'static str] {
    match accept {
        "image" => &["png", "jpg", "jpeg", "gif", "webp", "svg", "avif", "apng"],
        "sound" => &["mp3", "ogg", "wav", "m4a", "flac", "opus", "aac"],
        "video" => &["mp4", "webm", "mov", "mkv", "m4v"],
        "font" => &["ttf", "otf", "woff", "woff2"],
        _ => &[],
    }
}

/// Whether a file's name is one a `file` setting with this `accept` takes.
pub fn accepts_file(accept: &str, name: &str) -> bool {
    let wanted = accepted(accept);
    if wanted.is_empty() {
        return true;
    }
    let extension = name
        .rsplit_once('.')
        .map(|(_, ext)| ext.to_ascii_lowercase())
        .unwrap_or_default();
    wanted.contains(&extension.as_str())
}

/// When a setting is worth showing: `{"setting": "look", "is": "Custom color"}`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ShowIf {
    pub setting: String,
    pub is: Value,
}

impl Def {
    /// Whether `v` is a value of this setting: of its kind, and for a choice one of its options.
    pub fn accepts(&self, v: &Value) -> bool {
        self.kind.accepts(v)
            && (self.kind != Kind::Choice || v.as_str().is_some_and(|s| self.options.iter().any(|o| o == s)))
            && (self.kind != Kind::Slider
                || v.as_f64()
                    .is_some_and(|n| (self.range().0..=self.range().1).contains(&n)))
            && (self.kind != Kind::Range
                || v.as_array().is_some_and(|pair| {
                    let (min, max, _) = self.range();
                    let (a, b) = (
                        pair[0].as_f64().unwrap_or(f64::NAN),
                        pair[1].as_f64().unwrap_or(f64::NAN),
                    );
                    min <= a && a <= b && b <= max
                }))
            // A row made before a column was added has no cell for it: it takes the column's default.
            && (self.kind != Kind::List
                || v.as_array().into_iter().flatten().all(|row| {
                    self.columns
                        .iter()
                        .all(|column| row.get(&column.name).is_none_or(|cell| column.accepts(cell)))
                }))
    }

    /// A slider's ends and step.
    pub fn range(&self) -> (f64, f64, f64) {
        let min = self.min.filter(|v| v.is_finite()).unwrap_or(0.0);
        let max = self.max.filter(|v| v.is_finite()).unwrap_or(100.0);
        let step = self.step.filter(|s| s.is_finite() && *s > 0.0).unwrap_or(1.0);
        (min, max.max(min), step)
    }

    /// A value typed as text (in a form), as this setting's. A choice is matched to its option, and a
    /// list is read a row a line, its cells between bars (a cell left out takes the column's default).
    pub fn parse(&self, text: &str) -> Result<Value, String> {
        if self.kind == Kind::Choice {
            return self
                .options
                .iter()
                .find(|o| o.eq_ignore_ascii_case(text.trim()))
                .map(|o| Value::String(o.clone()))
                .ok_or_else(|| format!("one of: {}", self.options.join(", ")));
        }
        if self.kind == Kind::List {
            let mut rows = Vec::new();
            for (at, line) in text.lines().enumerate().filter(|(_, line)| !line.trim().is_empty()) {
                let cells: Vec<&str> = line.split(CELLS).map(str::trim).collect();
                if cells.len() > self.columns.len() {
                    return Err(format!("line {}: more than {} columns", at + 1, self.columns.len()));
                }
                let mut row = serde_json::Map::new();
                for (column, cell) in self
                    .columns
                    .iter()
                    .zip(cells.iter().map(Some).chain(std::iter::repeat(None)))
                {
                    let value = match cell.filter(|cell| !cell.is_empty()) {
                        Some(cell) => column
                            .parse(cell)
                            .map_err(|error| format!("line {}, {}: {error}", at + 1, column.label))?,
                        None => column.default.clone(),
                    };
                    row.insert(column.name.clone(), value);
                }
                rows.push(Value::Object(row));
            }
            return Ok(Value::Array(rows));
        }
        let value = self.kind.parse(text)?;
        if matches!(self.kind, Kind::Slider | Kind::Range) && !self.accepts(&value) {
            return Err(format!("a number from {} to {}", self.range().0, self.range().1));
        }
        Ok(value)
    }

    /// A value as the text a form shows: a list as its rows, a line each.
    pub fn show(&self, v: &Value) -> String {
        if self.kind != Kind::List {
            return self.kind.show(v);
        }
        v.as_array()
            .into_iter()
            .flatten()
            .map(|row| {
                self.columns
                    .iter()
                    .map(|column| {
                        row.get(&column.name)
                            .map(|cell| column.kind.show(cell))
                            .unwrap_or_default()
                    })
                    .collect::<Vec<_>>()
                    .join(&format!(" {CELLS} "))
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
}

/// Reason a slider definition's bounds or step are invalid, if any.
pub fn slider_problem(d: &Def) -> Option<&'static str> {
    if d.min.is_some_and(|v| !v.is_finite()) || d.max.is_some_and(|v| !v.is_finite()) {
        return Some("slider bounds must be finite numbers");
    }
    let min = d.min.unwrap_or(0.0);
    let max = d.max.unwrap_or(100.0);
    if min > max {
        return Some("slider minimum is greater than maximum");
    }
    if d.step.is_some_and(|s| !s.is_finite() || s <= 0.0) {
        return Some("slider step must be above zero");
    }
    None
}

/// A file that belongs to a group (an overlay, say). It lives on disk, in the group's folder (see
/// [`folder`]); `name` may have folders (`img/wheel.png`). `content` (base64, so any file round-trips)
/// is only filled on the way in and out: in an export, in a template, in a request that adds the file.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct File {
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub content: String,
    /// Bytes on disk.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub size: u64,
}

fn is_default<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}

fn is_zero(n: &u64) -> bool {
    *n == 0
}

/// A page of a group that is meant to be shown: what the Overlays page lists and adds to OBS.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Page {
    /// One of the group's files.
    pub file: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub title: String,
    /// The size of the browser source, in pixels (0: OBS's own).
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub width: u32,
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub height: u32,
    /// Made for a dock of OBS (a panel with buttons), not for a source in a scene.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub dock: bool,
}

fn is_zero_u32(n: &u32) -> bool {
    *n == 0
}

/// What a group says about itself when it is shared as a template or an overlay (`package.rs`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Template {
    /// Setting keys to carry forward from an exact installed version.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub migrations: std::collections::BTreeMap<String, std::collections::BTreeMap<String, String>>,
    /// The same in every version of the template, so a newer file updates the one installed.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub version: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub author: String,
    /// Where it comes from: its page, its repository.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub link: String,
    /// One of the group's files: a picture of it, shown before it is imported.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub picture: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pages: Vec<Page>,
    /// What has to be set up for it to work: twitch, youtube, kick, tiktok, obs, spotify, pear.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub requires: Vec<String>,
    /// What Test on the Overlays page sends its pages besides the usual made-up chat, events and
    /// song: `{"topics": {name: value}, "events": [[name, data]]}`.
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub test: Value,
    /// What is changed while live (the Live tab, a dock, actions): shared with the overlay with their
    /// defaults, never with the values they have now.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub controls: Vec<Control>,
    /// Each file as the template last put it here (its digest, `package::digest`): a file that no
    /// longer matches was changed here, and an update keeps it. Never shared in a package.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub installed: std::collections::BTreeMap<String, String>,
    /// Shown as its settings, with its actions out of the way (they are still there to open).
    #[serde(default, skip_serializing_if = "is_default")]
    pub hide_actions: bool,
    /// The creator protects its actions. Only a verified origin can set it (see `validate`).
    #[serde(default, skip_serializing_if = "is_default")]
    pub locked: bool,
    /// `lucide:<name>`, `brand:<asset id>` or `file:<one of its files>`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub icon: String,
    /// Unknown categories are kept as supplied.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub category: String,
}

/// A live control of an overlay: `{"name": "show", "label": "Show", "kind": "toggle", "default": true}`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Control {
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
    /// One of [`CONTROL_KINDS`].
    pub kind: String,
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub default: Value,
    /// A slider's or a number's ends and step.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<f64>,
    /// What a choice can be.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<String>,
    /// A Lucide icon for a button.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub icon: String,
}

/// The kinds a live control can be.
pub const CONTROL_KINDS: [&str; 7] = ["button", "toggle", "slider", "choice", "number", "text", "color"];

impl Control {
    pub fn shown_label(&self) -> &str {
        if self.label.trim().is_empty() {
            &self.name
        } else {
            &self.label
        }
    }

    /// A slider's ends and step (0 to 100 by 1 when not given).
    pub fn range(&self) -> (f64, f64, f64) {
        let min = self.min.filter(|v| v.is_finite()).unwrap_or(0.0);
        let max = self.max.filter(|v| v.is_finite()).unwrap_or(100.0).max(min);
        let step = self.step.filter(|s| s.is_finite() && *s > 0.0).unwrap_or(1.0);
        (min, max, step)
    }

    /// What it holds when nothing set it yet.
    pub fn initial(&self) -> Value {
        if !self.default.is_null() || self.kind == "button" {
            return self.default.clone();
        }
        match self.kind.as_str() {
            "toggle" => json!(false),
            "slider" | "number" => json!(self.range().0),
            "choice" => self.options.first().cloned().map(Value::from).unwrap_or(Value::Null),
            "color" => json!("#ffffff"),
            _ => json!(""),
        }
    }

    /// The value as the control keeps it, or why it can't be one. A button takes anything (a press).
    pub fn check(&self, v: &Value) -> Result<Value, String> {
        let bad = || format!("{} takes a {} value", self.shown_label(), self.kind);
        match self.kind.as_str() {
            "button" => Ok(v.clone()),
            "toggle" => match v {
                Value::Bool(b) => Ok(json!(b)),
                Value::String(s) => Kind::Boolean.parse(s).map_err(|_| bad()),
                _ => Err(bad()),
            },
            "slider" | "number" => {
                let n = match v {
                    Value::String(s) => crate::fmt::parse_number(s.trim()),
                    v => v.as_f64(),
                }
                .filter(|n| n.is_finite())
                .ok_or_else(bad)?;
                let n = if self.kind == "slider" {
                    let (min, max, _) = self.range();
                    n.clamp(min, max)
                } else {
                    n
                };
                Ok(kinds::tidy(n))
            }
            "choice" => v
                .as_str()
                .and_then(|s| self.options.iter().find(|o| o.eq_ignore_ascii_case(s.trim())))
                .map(|o| json!(o))
                .ok_or_else(|| format!("{} is one of: {}", self.shown_label(), self.options.join(", "))),
            "color" => v
                .as_str()
                .map(|s| s.trim().to_ascii_lowercase())
                .filter(|s| is_color(s))
                .map(Value::from)
                .ok_or_else(bad),
            _ => Ok(match v {
                Value::String(s) => json!(s),
                v => json!(v.to_string()),
            }),
        }
    }
}

/// The controls of a group and their values now (a control never set has its default).
pub fn controls(c: &Config, group: &str) -> Vec<(Control, Value)> {
    let stored = c.overlay_controls.get(group).and_then(Value::as_object);
    meta(c, group)
        .template
        .controls
        .into_iter()
        .map(|control| {
            let now = stored
                .and_then(|s| s.get(&control.name))
                .filter(|_| control.kind != "button")
                .and_then(|v| control.check(v).ok())
                .unwrap_or_else(|| control.initial());
            (control, now)
        })
        .collect()
}

/// The controls' values by name, as a page gets them (a button has none).
pub fn control_values(c: &Config, group: &str) -> Value {
    Value::Object(
        controls(c, group)
            .into_iter()
            .filter(|(control, _)| control.kind != "button")
            .map(|(control, v)| (control.name, v))
            .collect(),
    )
}

pub const REQUIRES: &[&str] = &["twitch", "youtube", "kick", "tiktok", "obs", "spotify", "pear", "ai"];

/// The categories the Templates page sorts by. Another one is kept as given and shown as Other.
pub const CATEGORIES: &[&str] = &["chat", "music", "alerts", "overlays", "tools", "other"];

/// A template's category as the Templates page files it: one of [`CATEGORIES`].
pub fn category_of(meta: &Meta) -> &'static str {
    let category = meta.template.category.as_str();
    CATEGORIES.iter().copied().find(|c| *c == category).unwrap_or("other")
}

/// What is wrong with a template's icon: `lucide:<name>`, `brand:<asset id>` or `file:<a PNG or
/// JPEG among its files>`. Never an address, a path or SVG text.
pub fn icon_problem(meta: &Meta) -> Option<String> {
    let icon = meta.template.icon.as_str();
    if icon.is_empty() {
        return None;
    }
    let simple = |name: &str| {
        !name.is_empty()
            && name.len() <= 48
            && name
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    };
    let bad = || {
        Some(format!(
            "invalid template icon: {icon} (lucide:<name>, brand:<id> or file:<picture>)"
        ))
    };
    match icon.split_once(':') {
        Some(("lucide" | "brand", name)) if simple(name) => None,
        Some(("file", name)) => {
            let lower = name.to_ascii_lowercase();
            let picture = [".png", ".jpg", ".jpeg"].iter().any(|x| lower.ends_with(x));
            let Some(file) = meta.files.iter().find(|f| f.name == name) else {
                return Some(format!("the icon {name} is not one of the files"));
            };
            if !valid_file_name(name) || !picture {
                return bad();
            }
            // A file whose contents travel with it must really be a picture.
            if !file.content.is_empty() {
                let bytes = base64::engine::general_purpose::STANDARD
                    .decode(&file.content)
                    .unwrap_or_default();
                if crate::group_icons::encode(&bytes).is_err() {
                    return Some(format!("the icon {name} is not a PNG or JPEG picture"));
                }
            }
            None
        }
        _ => bad(),
    }
}

/// Whether the creator protects the group's actions: only a pack verified by the Streamerz library
/// is, whatever its metadata says (`locked` alone grants nothing).
pub fn is_protected(meta: &Meta) -> bool {
    crate::package::is_marketplace(meta)
}

/// Why a change to a group's metadata can't be saved here: only a verified pack can protect its
/// actions, and a protected template keeps its identity.
pub fn claim_problem(was: &Meta, new: &Meta) -> Option<String> {
    if is_protected(was) && (new.template.id != was.template.id || new.template.locked != was.template.locked) {
        return Some(crate::i18n::tr("templates.locked_identity").into());
    }
    let claims = |m: &Meta| m.template.locked || crate::package::is_marketplace(m);
    if claims(new) && !is_protected(was) {
        return Some(crate::i18n::tr("templates.lock_claim").into());
    }
    None
}

/// Whether the group an item belongs to protects it (an action, a command or a timer by its group).
pub fn group_protected(c: &Config, group: &str) -> bool {
    !group.is_empty() && is_protected(&meta(c, group))
}

/// What anyone may read of a protected action: that it is there, its name and whether it is on.
pub fn public_action(a: &crate::model::Action) -> Value {
    json!({"id": a.id, "name": a.name, "group": a.group, "enabled": a.enabled, "protected": true})
}

/// [`claim_problem`] for every group an import brings.
pub fn import_claims(c: &Config, groups: &Obj) -> Result<(), String> {
    for (group, new) in parse_import_meta(groups)? {
        if let Some(problem) = claim_problem(&meta(c, &group), &new) {
            return Err(problem);
        }
    }
    Ok(())
}

/// Whether the group is an installed template: it says which template it is.
pub fn is_template(meta: &Meta) -> bool {
    !meta.template.id.is_empty()
}

/// Whether the Actions page keeps the group out of the way: its template hides its actions, or its
/// creator protects them.
pub fn hides_actions(meta: &Meta) -> bool {
    is_template(meta) && (meta.template.hide_actions || is_protected(meta))
}

/// Whether the template of this group is switched off (its own actions, commands and timers wait).
pub fn template_off(c: &Config, group: &str) -> bool {
    !c.template_off.is_empty() && c.template_off.contains(group)
}

/// Switch a template on or off. The members keep their own on and off.
pub fn set_template_on(c: &mut Config, group: &str, on: bool) -> bool {
    if on {
        c.template_off.remove(group)
    } else {
        c.template_off.insert(group.to_owned())
    }
}

/// Whether a command or timer is held back by its template being off: only the ones it owns (that
/// name it as their group), never the shared ones it merely lists.
pub fn member_off(c: &Config, item: &Obj) -> bool {
    !c.template_off.is_empty()
        && item
            .get("group")
            .and_then(Value::as_str)
            .is_some_and(|g| c.template_off.contains(g))
}

/// What a group owns, by id: its actions, and the commands and timers that name it as their group.
/// Commands and timers it only lists are shared with others and are not its own.
pub fn owned(c: &Config, group: &str) -> (Vec<String>, Vec<String>, Vec<String>) {
    let id = |o: &Obj| o.get("id").and_then(Value::as_str).unwrap_or("").to_string();
    let mine = |o: &&Obj| o.get("group").and_then(Value::as_str) == Some(group);
    (
        c.actions
            .actions
            .iter()
            .filter(|a| a.group == group)
            .map(|a| a.id.clone())
            .collect(),
        c.commands.iter().filter(mine).map(id).collect(),
        c.timers.iter().filter(mine).map(id).collect(),
    )
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Meta {
    /// The name of the group's folder on disk, given here when it gets its first file. It stays through
    /// a rename and never travels in an export.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub store: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub variables: Vec<Def>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<File>,
    /// What the group's pages may ask Streamerz to do (`overlays::PERMISSIONS`). Nothing by default.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub permissions: Vec<String>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub template: Template,
    /// Commands and timers (by id) the group uses besides those that name it as their group.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub commands: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub timers: Vec<String>,
}

/// Portable file names only: no path, no traversal, no Windows device names.
pub fn valid_file_name(name: &str) -> bool {
    if name.is_empty()
        || name.len() > 255
        || name.ends_with('.')
        || name.contains("..")
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
    {
        return false;
    }
    let stem = name.split('.').next().unwrap_or("").to_ascii_uppercase();
    if matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL") {
        return false;
    }
    !["COM", "LPT"].iter().any(|p| {
        stem.strip_prefix(p)
            .is_some_and(|n| n.len() == 1 && matches!(n.as_bytes()[0], b'1'..=b'9'))
    })
}

/// A file of a group: portable names, in up to eight folders (`img/wheel.png`).
pub fn valid_file_path(name: &str) -> bool {
    name.len() <= 255 && name.split('/').count() <= 8 && name.split('/').all(valid_file_name)
}

pub fn valid_variable_name(name: &str) -> bool {
    !name.is_empty() && name.len() <= 64 && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

impl Meta {
    pub fn validate(&self) -> Result<(), String> {
        let mut controls = HashSet::new();
        for control in &self.template.controls {
            if !valid_variable_name(&control.name) || !controls.insert(control.name.as_str()) {
                return Err(format!("invalid or duplicate control: {}", control.name));
            }
            if !CONTROL_KINDS.contains(&control.kind.as_str()) {
                return Err(format!(
                    "the control {} is a {}: one of {}",
                    control.name,
                    control.kind,
                    CONTROL_KINDS.join(", ")
                ));
            }
            if control.kind == "choice" && control.options.is_empty() {
                return Err(format!("the control {} has no options", control.name));
            }
            if !control.default.is_null() && control.kind != "button" && control.check(&control.default).is_err() {
                return Err(format!(
                    "the default of the control {} is not a {}",
                    control.name, control.kind
                ));
            }
        }
        for (version, renames) in &self.template.migrations {
            if version.is_empty() || version == &self.template.version {
                return Err(format!("invalid template migration version: {version}"));
            }
            let mut targets = HashSet::new();
            for (from, to) in renames {
                if !valid_variable_name(from)
                    || from == to
                    || renames.contains_key(to)
                    || !self.variables.iter().any(|def| def.name == *to)
                    || !targets.insert(to)
                {
                    return Err(format!("invalid template migration {version}: {from} to {to}"));
                }
            }
        }
        let mut names = HashSet::new();
        for d in &self.variables {
            if !valid_variable_name(&d.name) {
                return Err(format!("invalid variable name: {}", d.name));
            }
            if !names.insert(d.name.as_str()) {
                return Err(format!("duplicate variable: {}", d.name));
            }
            if d.label.trim().is_empty() {
                return Err(format!("variable has no label: {}", d.name));
            }
            if d.kind == Kind::Choice && d.options.is_empty() {
                return Err(format!("{} has no options to choose from", d.name));
            }
            if matches!(d.kind, Kind::Slider | Kind::Range) {
                if let Some(reason) = slider_problem(d) {
                    return Err(format!("{}: {reason}", d.name));
                }
            }
            if let Some(bad) = d.presets.iter().find(|p| {
                !matches!(d.kind, Kind::Duration | Kind::Time | Kind::DateTime | Kind::Date) || d.kind.parse(p).is_err()
            }) {
                return Err(format!("{}: the preset {bad} is not a {}", d.name, d.kind.name()));
            }
            if d.kind == Kind::List {
                if d.columns.is_empty() {
                    return Err(format!("{} is a list with no columns", d.name));
                }
                let mut columns = HashSet::new();
                for column in &d.columns {
                    if !valid_variable_name(&column.name) || !columns.insert(column.name.as_str()) {
                        return Err(format!("{}: invalid or duplicate column {}", d.name, column.name));
                    }
                    if column.label.trim().is_empty() || column.label.contains(CELLS) {
                        return Err(format!(
                            "{}: the column {} needs a label without a bar",
                            d.name, column.name
                        ));
                    }
                    if !COLUMN_KINDS.contains(&column.kind) {
                        return Err(format!(
                            "{}: a column can't be a {} ({})",
                            d.name,
                            column.kind.name(),
                            column.name
                        ));
                    }
                    if column.kind == Kind::Choice && column.options.is_empty() {
                        return Err(format!("{}: the column {} has no options", d.name, column.name));
                    }
                    if column.kind == Kind::Slider {
                        if let Some(reason) = slider_problem(column) {
                            return Err(format!("{}: the column {} {reason}", d.name, column.name));
                        }
                    }
                    if !column.accepts(&column.default) {
                        return Err(format!(
                            "{}: the default of the column {} is not a {}",
                            d.name,
                            column.name,
                            column.kind.name()
                        ));
                    }
                }
            } else if !d.columns.is_empty() {
                return Err(format!("{} has columns but is not a list", d.name));
            }
            let code = d.kind == Kind::Code && matches!(d.accept.as_str(), "css" | "html" | "js");
            let listed = d.kind == Kind::Text && matches!(d.accept.as_str(), "ai.agents" | "ai.models");
            if !d.accept.is_empty() && !code && !listed && (d.kind != Kind::File || accepted(&d.accept).is_empty()) {
                return Err(format!(
                    "{}: accept is image, sound, video or font on a file, css, html or js on code, ai.agents or ai.models on text",
                    d.name
                ));
            }
            if !d.accepts(&d.default) {
                return Err(format!("default of {} is not a {}", d.name, d.kind.name()));
            }
            if let Some(when) = &d.show_if {
                let known = self
                    .variables
                    .iter()
                    .any(|other| other.name == when.setting && other.name != d.name && other.accepts(&when.is));
                if !known {
                    return Err(format!(
                        "{} is shown by {}, which is not a setting with that value",
                        d.name, when.setting
                    ));
                }
            }
        }
        if let Some(p) = self
            .permissions
            .iter()
            .find(|p| !crate::overlays::PERMISSIONS.iter().any(|(k, _)| k == p))
        {
            return Err(format!("unknown permission: {p}"));
        }
        let mut files = HashSet::new();
        for f in &self.files {
            if !valid_file_path(&f.name) || !files.insert(f.name.to_ascii_lowercase()) {
                return Err(format!("invalid or duplicate file name: {}", f.name));
            }
            if base64::engine::general_purpose::STANDARD.decode(&f.content).is_err() {
                return Err(format!("invalid file content: {}", f.name));
            }
        }
        let t = &self.template;
        let listed = |name: &str| self.files.iter().any(|f| f.name == name);
        if let Some(p) = t.pages.iter().find(|p| !listed(&p.file)) {
            return Err(format!("the page {} is not one of the files", p.file));
        }
        if !t.picture.is_empty() && !listed(&t.picture) {
            return Err(format!("the picture {} is not one of the files", t.picture));
        }
        if let Some(r) = t.requires.iter().find(|r| !REQUIRES.contains(&r.as_str())) {
            return Err(format!("unknown requirement: {r}"));
        }
        if !t.link.is_empty() && !t.link.starts_with("https://") && !t.link.starts_with("http://") {
            return Err("the link must be a web address".into());
        }
        if [&t.id, &t.version, &t.author, &t.link].iter().any(|s| s.len() > 300) {
            return Err("a template's id, version, author and link are short texts".into());
        }
        if t.category.len() > 40 {
            return Err("a template's category is a short word".into());
        }
        if let Some(problem) = icon_problem(self) {
            return Err(problem);
        }
        if t.installed.len() > self.files.len()
            || t.installed
                .iter()
                .any(|(file, digest)| !valid_file_path(file) || digest.len() > 64)
        {
            return Err("the template's record of installed files is damaged".into());
        }
        Ok(())
    }

    pub fn is_empty(&self) -> bool {
        *self == Meta::default()
    }
}

/// Reads a group's metadata, salvaging valid parts and reporting warnings for malformed options
/// instead of silently dropping the entire group definition.
pub fn inspect_meta(c: &Config, group: &str) -> (Meta, Vec<String>) {
    let Some(raw) = c.action_groups.get(group) else {
        return (Meta::default(), Vec::new());
    };
    let err = match serde_json::from_value::<Meta>(raw.clone()) {
        Ok(meta) => return (meta, Vec::new()),
        Err(err) => err,
    };
    let Some(obj) = raw.as_object() else {
        return (
            Meta::default(),
            vec![crate::i18n::trf(
                "group.warn_meta_unreadable",
                &[("group", group), ("error", &err.to_string())],
            )],
        );
    };
    let mut salvaged = Meta::default();
    let mut warnings = Vec::new();
    fn field<T: serde::de::DeserializeOwned + Default>(
        obj: &serde_json::Map<String, Value>,
        key: &str,
        group: &str,
        warnings: &mut Vec<String>,
    ) -> T {
        let Some(v) = obj.get(key) else {
            return T::default();
        };
        if v.is_null() {
            return T::default();
        }
        match serde_json::from_value::<T>(v.clone()) {
            Ok(parsed) => parsed,
            Err(e) => {
                warnings.push(crate::i18n::trf(
                    "group.warn_meta_unreadable",
                    &[("group", group), ("error", &format!("{key}: {e}"))],
                ));
                T::default()
            }
        }
    }
    salvaged.store = field(obj, "store", group, &mut warnings);
    salvaged.description = field(obj, "description", group, &mut warnings);
    salvaged.files = field(obj, "files", group, &mut warnings);
    salvaged.permissions = field(obj, "permissions", group, &mut warnings);
    salvaged.template = field(obj, "template", group, &mut warnings);
    salvaged.commands = field(obj, "commands", group, &mut warnings);
    salvaged.timers = field(obj, "timers", group, &mut warnings);
    if let Some(raw_vars) = obj.get("variables") {
        if let Some(items) = raw_vars.as_array() {
            for (idx, item) in items.iter().enumerate() {
                match serde_json::from_value::<Def>(item.clone()) {
                    Ok(def) => salvaged.variables.push(def),
                    Err(e) => {
                        let name = item
                            .get("label")
                            .and_then(Value::as_str)
                            .filter(|s| !s.is_empty())
                            .or_else(|| item.get("name").and_then(Value::as_str).filter(|s| !s.is_empty()))
                            .map(str::to_owned)
                            .unwrap_or_else(|| format!("#{}", idx + 1));
                        let unknown_kind = item
                            .get("kind")
                            .and_then(Value::as_str)
                            .filter(|k| serde_json::from_value::<Kind>(Value::String((*k).to_owned())).is_err());
                        if let Some(kind) = unknown_kind {
                            warnings.push(crate::i18n::trf(
                                "group.warn_unknown_kind",
                                &[("name", &name), ("kind", kind)],
                            ));
                        } else {
                            warnings.push(crate::i18n::trf(
                                "group.warn_bad_option",
                                &[("name", &name), ("error", &e.to_string())],
                            ));
                        }
                    }
                }
            }
        } else if !raw_vars.is_null() {
            warnings.push(crate::i18n::trf(
                "group.warn_meta_unreadable",
                &[("group", group), ("error", "variables must be an array")],
            ));
        }
    }
    if warnings.is_empty() {
        warnings.push(crate::i18n::trf(
            "group.warn_meta_unreadable",
            &[("group", group), ("error", &err.to_string())],
        ));
    }
    (salvaged, warnings)
}

pub fn meta(c: &Config, group: &str) -> Meta {
    inspect_meta(c, group).0
}

/// The setting every overlay has besides its own: CSS that `streamerz.js` puts on its pages.
pub const EXTRA_CSS: &str = "extraCss";

/// A group's settings as the form shows them: its own, then Extra CSS when it has a page (and does
/// not declare a setting of that name itself).
pub fn settings_defs(meta: &Meta) -> Vec<Def> {
    let mut defs = meta.variables.clone();
    if meta.files.iter().any(|f| is_page(&f.name)) && !defs.iter().any(|d| d.name == EXTRA_CSS) {
        defs.push(Def {
            name: EXTRA_CSS.into(),
            label: crate::i18n::tr("overlays.extra_css").into(),
            kind: Kind::Code,
            default: json!(""),
            description: crate::i18n::tr("overlays.extra_css_tip").into(),
            section: crate::i18n::tr("overlays.code_section").into(),
            accept: "css".into(),
            ..Def::default()
        });
    }
    defs
}

/// Where the files of every group are: `groups/<store>/` beside the settings.
#[cfg(not(test))]
pub fn root() -> PathBuf {
    crate::config_path().with_file_name("groups")
}

/// In tests the settings' place can change while they run (a test starts a development copy): the
/// files of every test stay in one folder of this run.
#[cfg(test)]
pub fn root() -> PathBuf {
    static ROOT: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    ROOT.get_or_init(|| std::env::temp_dir().join(format!("streamerz-test-groups-{}", std::process::id())))
        .clone()
}

/// The folder of a group's files, when it has any.
pub fn folder(c: &Config, group: &str) -> Option<PathBuf> {
    Some(meta(c, group).store)
        .filter(|s| valid_file_name(s))
        .map(|s| root().join(s))
}

/// Where a file of a group is on disk.
pub fn file_path(c: &Config, group: &str, name: &str) -> Option<PathBuf> {
    let m = meta(c, group);
    if !valid_file_name(&m.store) || !valid_file_path(name) {
        return None;
    }
    let path = root().join(m.store).join(name);
    // One of its files, or one put in its folder by hand that the list has not caught up with
    // (`sync_files`): a portable name can't leave the folder.
    let listed = m.files.iter().any(|f| f.name == name);
    (listed || path.is_file()).then_some(path)
}

/// A file's bytes: from disk, or from `content` when it has not been written yet.
pub fn read_file(c: &Config, group: &str, name: &str) -> Option<Vec<u8>> {
    if !valid_file_path(name) {
        return None;
    }
    let m = meta(c, group);
    let Some(f) = m.files.iter().find(|f| f.name == name) else {
        // Put in the folder by hand, and not yet in the list.
        return std::fs::read(file_path(c, group, name)?).ok();
    };
    if !f.content.is_empty() {
        return base64::engine::general_purpose::STANDARD.decode(&f.content).ok();
    }
    if !valid_file_name(&m.store) {
        return Some(Vec::new());
    }
    std::fs::read(root().join(&m.store).join(name)).ok()
}

/// The group's meta with every file's content inside, as an export or a client that asks carries it.
pub fn meta_with_files(c: &Config, group: &str) -> Meta {
    let mut m = meta(c, group);
    let dir = Some(&m.store).filter(|s| valid_file_name(s)).map(|s| root().join(s));
    for f in &mut m.files {
        if f.content.is_empty() && valid_file_path(&f.name) {
            if let Some(bytes) = dir.as_ref().and_then(|d| std::fs::read(d.join(&f.name)).ok()) {
                f.content = base64::engine::general_purpose::STANDARD.encode(bytes);
            }
        }
    }
    m.store.clear();
    m
}

/// The files in a folder and the folders under it, as names with `/` between: only the ones a group
/// can hold (portable names), not an editor's scratch files.
fn files_under(dir: &Path, prefix: &str, depth: usize, out: &mut Vec<(String, u64)>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') || name.ends_with('~') || name.ends_with(".streamerz-writing") {
            continue;
        }
        let path = format!("{prefix}{name}");
        match entry.metadata() {
            Ok(m) if m.is_dir() && depth < 7 => files_under(&entry.path(), &format!("{path}/"), depth + 1, out),
            Ok(m) if m.is_file() && valid_file_path(&path) => out.push((path, m.len())),
            _ => {}
        }
    }
}

/// The group's meta as its folder says it should be, when the list of files differs from what is
/// there: a file put there by hand (a picture dropped in, a page written in an editor) is one of the
/// group's, and one deleted there is forgotten. None when they agree.
pub fn synced(c: &Config, group: &str) -> Option<Meta> {
    let mut m = meta(c, group);
    let dir = folder(c, group).filter(|dir| dir.is_dir())?;
    let mut found = Vec::new();
    files_under(&dir, "", 0, &mut found);
    found.sort();
    let before: Vec<(String, u64)> = m.files.iter().map(|f| (f.name.clone(), f.size)).collect();
    // The order the files have stays; new ones go at the end.
    m.files.retain(|f| found.iter().any(|(name, _)| *name == f.name));
    for (name, size) in &found {
        match m.files.iter_mut().find(|f| f.name == *name) {
            Some(f) => f.size = *size,
            None => m.files.push(File {
                name: name.clone(),
                content: String::new(),
                size: *size,
            }),
        }
    }
    let after: Vec<(String, u64)> = m.files.iter().map(|f| (f.name.clone(), f.size)).collect();
    if before == after {
        return None;
    }
    // A page that is gone is listed no longer; what the list still names is as it was.
    let have = |name: &str| m.files.iter().any(|f| f.name == name);
    let pages: Vec<Page> = m.template.pages.iter().filter(|p| have(&p.file)).cloned().collect();
    m.template.pages = pages;
    if !have(&m.template.picture) {
        m.template.picture.clear();
    }
    Some(m)
}

/// Bring the group's list of files in step with its folder (see `synced`). True when it changed.
pub fn sync_files(c: &mut Config, group: &str) -> bool {
    let Some(m) = synced(c, group) else { return false };
    match serde_json::to_value(&m) {
        Ok(v) => {
            c.action_groups.insert(group.into(), v);
            true
        }
        Err(_) => false,
    }
}

/// Write the files that came with content to the group's folder, and take away the ones it listed
/// before (`was`) and no longer does. A file named without content is one already there (an empty one
/// when it isn't). What someone put in the folder by hand is never deleted here: it was not listed.
fn store_files(meta: &mut Meta, was: &[File]) -> Result<(), String> {
    if meta.files.is_empty() {
        if valid_file_name(&meta.store) {
            let _ = std::fs::remove_dir_all(root().join(&meta.store));
        }
        meta.store.clear();
        return Ok(());
    }
    if !valid_file_name(&meta.store) {
        meta.store = crate::engine::uuid();
    }
    let dir = root().join(&meta.store);
    for f in &mut meta.files {
        let path = dir.join(&f.name);
        let failed = |e: std::io::Error| format!("cannot write {}: {e}", f.name);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(failed)?;
        }
        if !f.content.is_empty() {
            let bytes = base64::engine::general_purpose::STANDARD
                .decode(&f.content)
                .map_err(|_| format!("invalid file content: {}", f.name))?;
            // Whole or not at all: a page being served is never read half written.
            crate::fileio::write_atomic(&path, &bytes).map_err(failed)?;
            f.size = bytes.len() as u64;
            f.content = String::new();
        } else if let Ok(m) = std::fs::metadata(&path) {
            f.size = m.len();
        } else {
            crate::fileio::write_atomic(&path, b"").map_err(failed)?;
            f.size = 0;
        }
    }
    for f in was {
        if valid_file_path(&f.name) && !meta.files.iter().any(|kept| kept.name == f.name) {
            let _ = std::fs::remove_file(dir.join(&f.name));
        }
    }
    prune(&dir);
    Ok(())
}

/// Delete the folders under `dir` that are left empty.
fn prune(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        if entry.file_type().is_ok_and(|t| t.is_dir()) {
            prune(&entry.path());
            let _ = std::fs::remove_dir(entry.path());
        }
    }
}

/// Files kept inside the settings by older versions go to disk. True when something moved.
pub fn files_to_disk(c: &mut Config) -> bool {
    let mut moved = false;
    for group in c.action_groups.keys().cloned().collect::<Vec<_>>() {
        let m = meta(c, &group);
        if m.files.iter().any(|f| !f.content.is_empty()) {
            match set_meta(c, &group, m) {
                Ok(()) => moved = true,
                Err(e) => crate::warn(format!("Files of group {group} stay in the settings: {e}")),
            }
        }
    }
    moved
}

pub fn set_meta(c: &mut Config, group: &str, mut meta: Meta) -> Result<(), String> {
    meta.validate()?;
    // The folder is this installation's: whatever came in, the group keeps its own.
    let was = self::meta(c, group);
    meta.store = was.store;
    store_files(&mut meta, &was.files)?;
    if meta.is_empty() {
        c.action_groups.remove(group);
    } else {
        c.action_groups
            .insert(group.into(), serde_json::to_value(&meta).map_err(|e| e.to_string())?);
    }
    Ok(())
}

/// Every setting of the group: the declared ones (their default until set), then the extra
/// variables actions have stored in it.
pub fn values(c: &Config, group: &str) -> Obj {
    let stored = c.action_group_variables.get(group).and_then(Value::as_object);
    let mut out = Obj::new();
    for d in settings_defs(&meta(c, group)) {
        let v = stored.and_then(|s| s.get(&d.name)).filter(|v| d.accepts(v));
        let mut v = v
            .or_else(|| crate::core::look::value(c, &d))
            .unwrap_or(&d.default)
            .clone();
        // Rows get the cells of columns added since they were made.
        if d.kind == Kind::List {
            for row in v.as_array_mut().into_iter().flatten().filter_map(Value::as_object_mut) {
                for column in &d.columns {
                    row.entry(column.name.clone()).or_insert_with(|| column.default.clone());
                }
            }
        }
        out.insert(d.name.clone(), v);
    }
    for (k, v) in stored.into_iter().flatten() {
        out.entry(k.clone()).or_insert_with(|| v.clone());
    }
    out
}

/// Replace a group's stored values. A declared variable must keep its type. One that follows My look and
/// comes back as it was shown is not stored, so it goes on following.
pub fn set_values(c: &mut Config, group: &str, mut values: Obj) -> Result<(), String> {
    let shown = self::values(c, group);
    for d in settings_defs(&meta(c, group)) {
        if let Some(v) = values.get(&d.name).filter(|v| !d.accepts(v)) {
            return Err(format!(
                "{} must be a {}, not {}",
                d.name,
                d.kind.name(),
                shown_value(v)
            ));
        }
        let stored = c.action_group_variables.get(group).and_then(|s| s.get(&d.name));
        if stored.is_none() && !d.look.is_empty() && values.get(&d.name) == shown.get(&d.name) {
            values.remove(&d.name);
        }
    }
    c.action_group_variables.insert(group.into(), Value::Object(values));
    Ok(())
}

/// A value for an error message: short ones as they are, a long one or a list by what it is, so the
/// message stays one line.
fn shown_value(v: &Value) -> String {
    let text = v.to_string();
    match v {
        Value::Array(items) => format!("a list of {}", items.len()),
        Value::Object(_) => "an object".into(),
        _ if text.chars().count() > 40 => format!("{}...", text.chars().take(40).collect::<String>()),
        _ => text,
    }
}

/// Ids of the group's commands and timers: those it lists, and commands whose group it is.
pub fn members(c: &Config, group: &str) -> (Vec<String>, Vec<String>) {
    let m = meta(c, group);
    let id = |o: &Obj| o.get("id").and_then(Value::as_str).unwrap_or("").to_string();
    let mut commands = m.commands;
    commands.extend(
        c.commands
            .iter()
            .filter(|o| o.get("group").and_then(Value::as_str) == Some(group))
            .map(id),
    );
    let mut timers = m.timers;
    timers.extend(
        c.timers
            .iter()
            .filter(|o| o.get("group").and_then(Value::as_str) == Some(group))
            .map(id),
    );
    for list in [&mut commands, &mut timers] {
        let mut seen = HashSet::new();
        list.retain(|i| !i.is_empty() && seen.insert(i.clone()));
    }
    (commands, timers)
}

/// A new, empty group of actions. False if the name is empty or a group of actions has it. An overlay
/// of that name becomes connected to the new group.
pub fn create(c: &mut Config, group: &str) -> bool {
    if group.trim().is_empty() || listed(c, group) {
        return false;
    }
    c.actions.groups.push(group.into());
    true
}

/// Whether the name is a group of actions: what the Actions page lists.
pub fn listed(c: &Config, group: &str) -> bool {
    !group.is_empty()
        && (c.actions.groups.iter().any(|v| v.as_str() == Some(group))
            || c.actions.actions.iter().any(|a| a.group == group))
}

/// Whether the name is taken: by a group of actions, or by an overlay that has none.
pub fn exists(c: &Config, group: &str) -> bool {
    !group.is_empty() && (listed(c, group) || c.action_groups.contains_key(group))
}

/// Whether the group has a page: it is an overlay, with or without actions.
pub fn has_overlay(c: &Config, group: &str) -> bool {
    meta(c, group).files.iter().any(|f| is_page(&f.name))
}

/// A file that is shown as a page.
pub fn is_page(file: &str) -> bool {
    file.to_ascii_lowercase().ends_with(".html")
}

/// The overlay and the group of actions of the same name are one thing in two places: the pages run
/// those actions and both read the same settings. This says so for a name.
pub fn connected(c: &Config, group: &str) -> bool {
    listed(c, group) && has_overlay(c, group)
}

/// How many actions, commands and timers a group holds.
pub fn counts(c: &Config, group: &str) -> (usize, usize, usize) {
    let (commands, timers) = members(c, group);
    (
        c.actions.actions.iter().filter(|a| a.group == group).count(),
        commands.len(),
        timers.len(),
    )
}

/// Every group of actions, by name.
pub fn names(c: &Config) -> Vec<String> {
    let mut all: Vec<String> = c
        .actions
        .groups
        .iter()
        .filter_map(|v| v.as_str().map(str::to_owned))
        .collect();
    all.extend(
        c.actions
            .actions
            .iter()
            .map(|a| a.group.clone())
            .filter(|g| !g.is_empty()),
    );
    all.sort();
    all.dedup();
    all
}

/// Every name in use: the groups of actions, and the overlays that have none.
pub fn all(c: &Config) -> Vec<String> {
    let mut all = names(c);
    all.extend(c.action_groups.keys().cloned());
    all.sort();
    all.dedup();
    all
}

/// Rename a group everywhere it is named. False if `old` is unknown or `new` is empty or taken.
pub fn rename(c: &mut Config, old: &str, new: &str) -> bool {
    if new.trim().is_empty() || old == new || !exists(c, old) || exists(c, new) {
        return false;
    }
    let was_listed = listed(c, old);
    for a in &mut c.actions.actions {
        if a.group == old {
            a.group = new.into();
        }
    }
    for o in c.commands.iter_mut().chain(c.timers.iter_mut()) {
        if o.get("group").and_then(Value::as_str) == Some(old) {
            o.insert("group".into(), new.into());
        }
    }
    c.actions.groups.retain(|g| g.as_str() != Some(old));
    if was_listed {
        c.actions.groups.push(new.into());
    }
    for map in [
        &mut c.action_group_variables,
        &mut c.action_group_icons,
        &mut c.action_groups,
        &mut c.overlay_controls,
    ] {
        if let Some(v) = map.remove(old) {
            map.insert(new.into(), v);
        }
    }
    if c.template_off.remove(old) {
        c.template_off.insert(new.into());
    }
    if let Some(pages) = c
        .action_groups
        .get_mut(new)
        .and_then(|meta| meta.get_mut("template"))
        .and_then(|t| t.get_mut("pages"))
        .and_then(Value::as_array_mut)
    {
        for page in pages {
            if page.get("title").and_then(Value::as_str) == Some(old) {
                if let Some(obj) = page.as_object_mut() {
                    obj.insert("title".into(), new.into());
                }
            }
        }
    }
    true
}

/// Take a name off the groups of actions: its actions, commands and timers stay, without a group.
fn unlist(c: &mut Config, group: &str) {
    for a in &mut c.actions.actions {
        if a.group == group {
            a.group.clear();
        }
    }
    for o in c.commands.iter_mut().chain(c.timers.iter_mut()) {
        if o.get("group").and_then(Value::as_str) == Some(group) {
            o.insert("group".into(), "".into());
        }
    }
    c.actions.groups.retain(|g| g.as_str() != Some(group));
    c.action_group_icons.remove(group);
    c.template_off.remove(group);
}

/// Delete a group and all that is its own: its actions, commands and timers stay, without a group;
/// its settings, files (an overlay's pages too) and icon go.
pub fn remove(c: &mut Config, group: &str) {
    unlist(c, group);
    c.action_group_variables.remove(group);
    c.overlay_controls.remove(group);
    if let Some(dir) = folder(c, group) {
        let _ = std::fs::remove_dir_all(dir);
    }
    c.action_groups.remove(group);
}

/// Delete a group of actions, as the Actions page does. A connected overlay is not the group's to
/// delete: it stays, with its pages and settings, as an overlay with no actions (true is returned).
pub fn ungroup(c: &mut Config, group: &str) -> bool {
    if has_overlay(c, group) {
        unlist(c, group);
        let mut m = meta(c, group);
        m.commands.clear();
        m.timers.clear();
        // What is left was valid before and still is.
        let _ = set_meta(c, group, m);
        true
    } else {
        remove(c, group);
        false
    }
}

/// Connect an overlay to a group of actions. With no `group` (or the overlay's own name) the overlay
/// gets an empty group of its name. Else that group's actions, commands and timers move under the
/// overlay's name (a page's address has the name in it, so the overlay keeps it), with the settings
/// the overlay doesn't already have.
pub fn connect(c: &mut Config, overlay: &str, group: &str) -> Result<(), String> {
    if !has_overlay(c, overlay) {
        return Err(format!("no overlay named {overlay}"));
    }
    if group.is_empty() || group == overlay {
        if !listed(c, overlay) {
            c.actions.groups.push(overlay.into());
        }
        return Ok(());
    }
    if !listed(c, group) {
        return Err(format!("no group named {group}"));
    }
    if has_overlay(c, group) {
        return Err(format!("{group} is connected to an overlay of its own"));
    }
    let (from, mut into) = (meta(c, group), meta(c, overlay));
    for d in from.variables {
        if !into.variables.iter().any(|have| have.name == d.name) {
            into.variables.push(d);
        }
    }
    for (list, more) in [(&mut into.commands, from.commands), (&mut into.timers, from.timers)] {
        for id in more {
            if !list.contains(&id) {
                list.push(id);
            }
        }
    }
    if into.description.is_empty() {
        into.description = from.description;
    }
    // The group's values come along where the overlay has none of its own (a setting both declare
    // keeps the overlay's kind, so a value of another kind is left behind).
    let defs = settings_defs(&into);
    let mut merged = values(c, group);
    if let Some(own) = c.action_group_variables.get(overlay).and_then(Value::as_object) {
        merged.extend(own.clone());
    }
    merged.retain(|name, v| defs.iter().find(|d| d.name == *name).is_none_or(|d| d.accepts(v)));
    set_meta(c, overlay, into)?;
    set_values(c, overlay, merged)?;
    for a in &mut c.actions.actions {
        if a.group == group {
            a.group = overlay.into();
        }
    }
    for o in c.commands.iter_mut().chain(c.timers.iter_mut()) {
        if o.get("group").and_then(Value::as_str) == Some(group) {
            o.insert("group".into(), overlay.into());
        }
    }
    if let Some(icon) = c.action_group_icons.remove(group) {
        c.action_group_icons.entry(overlay).or_insert(icon);
    }
    c.actions
        .groups
        .retain(|g| g.as_str() != Some(group) && g.as_str() != Some(overlay));
    c.actions.groups.push(overlay.into());
    c.action_group_variables.remove(group);
    c.action_groups.remove(group);
    Ok(())
}

/// Write a group's files into an existing folder. A file that is already there is never replaced.
pub fn save_files(c: &Config, group: &str, folder: &Path) -> Result<Vec<PathBuf>, String> {
    use std::io::Write;
    let mut written = Vec::new();
    for f in &meta(c, group).files {
        if !valid_file_path(&f.name) {
            return Err(format!("invalid file name: {}", f.name));
        }
        let bytes = read_file(c, group, &f.name).ok_or_else(|| format!("cannot read {}", f.name))?;
        let path = folder.join(&f.name);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("cannot create {}: {e}", f.name))?;
        }
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .map_err(|e| format!("cannot create {}: {e}", f.name))?;
        file.write_all(&bytes)
            .map_err(|e| format!("cannot write {}: {e}", f.name))?;
        written.push(path);
    }
    Ok(written)
}

/// A file made from text.
pub fn text_file(name: &str, text: &str) -> File {
    File {
        name: name.into(),
        content: base64::engine::general_purpose::STANDARD.encode(text),
        size: 0,
    }
}

/// `%group.name%` replaced by the group's values in a single pass, nothing else expanded.
pub fn resolve(c: &Config, group: &str, text: &str) -> String {
    const PREFIX: &str = "%group.";
    if !text.contains(PREFIX) {
        return text.to_string();
    }
    let vals = values(c, group);
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(pos) = rest.find(PREFIX) {
        out.push_str(&rest[..pos]);
        let after = &rest[pos + PREFIX.len()..];
        if let Some(end) = after.find('%') {
            let key = &after[..end];
            if let Some(v) = vals.get(key) {
                match v {
                    Value::String(s) => out.push_str(s),
                    v => out.push_str(&v.to_string()),
                }
                rest = &after[end + 1..];
                continue;
            }
        }
        out.push_str(PREFIX);
        rest = after;
    }
    out.push_str(rest);
    out
}

/// What an export carries about the groups its actions are in (see `edit::export`).
pub fn export_meta(c: &Config, groups: &[String]) -> Obj {
    groups
        .iter()
        .filter(|g| c.action_groups.contains_key(*g))
        .filter_map(|g| Some((g.clone(), serde_json::to_value(meta_with_files(c, g)).ok()?)))
        .collect()
}

fn parse_import_meta(groups: &Obj) -> Result<Vec<(String, Meta)>, String> {
    let mut parsed = Vec::with_capacity(groups.len());
    for (g, v) in groups {
        let m: Meta = serde_json::from_value(v.clone()).map_err(|e| format!("invalid group {g}: {e}"))?;
        m.validate().map_err(|e| format!("group {g}: {e}"))?;
        parsed.push((g.clone(), m));
    }
    Ok(parsed)
}

/// Check that every group entry in an export is valid without writing any files to disk.
pub fn validate_import_meta(groups: &Obj) -> Result<(), String> {
    parse_import_meta(groups).map(|_| ())
}

/// Take in what an export carries: each imported group's description, settings, files and
/// members replace the ones here; the values already set stay unless the import has the same name.
pub fn import_meta(c: &mut Config, groups: &Obj) -> Result<(), String> {
    let parsed = parse_import_meta(groups)?;
    for (g, m) in parsed {
        // An overlay is listed among the groups of actions only once something is in it (`edit::import`
        // lists the group of every action, command and timer it brings).
        let overlay = m.files.iter().any(|f| is_page(&f.name));
        if !overlay && !c.actions.groups.iter().any(|v| v.as_str() == Some(&g)) {
            c.actions.groups.push(g.clone().into());
        }
        let was = self::meta(c, &g).variables;
        let stored = c.action_group_variables.entry(g.clone()).or_insert_with(|| json!({}));
        if let Some(stored) = stored.as_object_mut() {
            for d in &m.variables {
                if !d.look.is_empty() {
                    // It follows My look from now on, unless it was given a value of its own.
                    let followed = was.iter().any(|w| w.name == d.name && !w.look.is_empty());
                    if !followed && stored.get(&d.name) == Some(&d.default) {
                        stored.remove(&d.name);
                    }
                } else if !stored.get(&d.name).is_some_and(|v| d.accepts(v)) {
                    stored.insert(d.name.clone(), d.default.clone());
                }
            }
        }
        set_meta(c, &g, m)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn template_icons_categories_and_lock_claims_are_checked() {
        let with_icon = |icon: &str| {
            let mut m = Meta::default();
            m.template.icon = icon.into();
            m
        };
        for good in ["", "lucide:music", "brand:peardesktop", "lucide:volume-2"] {
            assert!(with_icon(good).validate().is_ok(), "{good}");
        }
        for bad in [
            "https://example.com/a.png",
            "lucide:<svg>",
            "brand:../x",
            "file:../x.png",
            "music",
            "svg:<path/>",
            "file:missing.png",
        ] {
            assert!(with_icon(bad).validate().is_err(), "{bad}");
        }
        // A file icon is one of the group's pictures, and really a picture.
        let mut m = with_icon("file:icon.png");
        m.files.push(File {
            name: "icon.png".into(),
            content: base64::engine::general_purpose::STANDARD.encode(b"not a picture"),
            ..Default::default()
        });
        assert!(m.validate().is_err());
        m.files[0].content = String::new();
        assert!(m.validate().is_ok(), "a file kept on disk is checked by name");
        m.template.icon = "file:page.html".into();
        m.files.push(text_file("page.html", "<p>"));
        assert!(m.validate().is_err());
        // Categories: unknown ones are kept and filed as Other.
        let mut m = Meta::default();
        m.template.category = "games".into();
        assert!(m.validate().is_ok());
        assert_eq!(category_of(&m), "other");
        m.template.category = "music".into();
        assert_eq!(category_of(&m), "music");
        // Only a verified pack protects: locked alone grants nothing, and nobody can claim it.
        let mut claim = Meta::default();
        claim.template.locked = true;
        assert!(!is_protected(&claim));
        assert!(claim_problem(&Meta::default(), &claim).is_some());
        let mut market = Meta::default();
        market.template.id = format!("{}abc", crate::package::MARKETPLACE_ID_PREFIX);
        assert!(claim_problem(&Meta::default(), &market).is_some());
        assert!(is_protected(&market));
        let mut changed = market.clone();
        changed.template.id = "mine".into();
        assert!(claim_problem(&market, &changed).is_some(), "a protected identity stays");
        assert!(claim_problem(&market, &market).is_none());
        // Hidden actions: a template that says so, or one its creator protects.
        let mut hidden = Meta::default();
        hidden.template.hide_actions = true;
        assert!(!hides_actions(&hidden), "a plain group is never hidden");
        hidden.template.id = "x".into();
        assert!(hides_actions(&hidden) && hides_actions(&market));
        // The fields round-trip under camelCase and stay out when unset.
        let json = serde_json::to_value(&hidden).unwrap();
        assert_eq!(json["template"]["hideActions"], true);
        assert!(json["template"].get("locked").is_none());
    }

    #[test]
    fn a_template_switch_follows_its_group_and_never_touches_members() {
        let mut c = Config::default();
        create(&mut c, "T");
        c.commands
            .push(json!({"id": "own", "group": "T"}).as_object().cloned().unwrap());
        c.commands
            .push(json!({"id": "shared", "group": ""}).as_object().cloned().unwrap());
        set_template_on(&mut c, "T", false);
        assert!(template_off(&c, "T"));
        assert!(member_off(&c, &c.commands[0].clone()));
        assert!(!member_off(&c, &c.commands[1].clone()), "shared items stay available");
        assert!(rename(&mut c, "T", "U"));
        assert!(template_off(&c, "U") && !template_off(&c, "T"));
        ungroup(&mut c, "U");
        assert!(!template_off(&c, "U"));
    }

    #[test]
    fn a_wrong_value_is_named_in_one_short_line() {
        assert_eq!(shown_value(&json!([1, 2, 3])), "a list of 3");
        assert_eq!(shown_value(&json!({"a": 1})), "an object");
        assert_eq!(shown_value(&json!(12)), "12");
        let long = shown_value(&json!("x".repeat(100)));
        assert!(long.ends_with("...") && long.chars().count() == 43, "{long}");
    }

    use super::*;

    #[test]
    fn rows_made_before_a_column_was_added_keep_their_values() {
        let mut c = Config::default();
        create(&mut c, "Box");
        let column = |name: &str, default: Value| Def {
            name: name.into(),
            label: name.into(),
            kind: Kind::Text,
            default,
            ..Def::default()
        };
        let rules = Def {
            name: "rules".into(),
            label: "Rules".into(),
            kind: Kind::List,
            default: json!([]),
            columns: vec![column("text", json!("")), column("say", json!(""))],
            ..Def::default()
        };
        set_meta(
            &mut c,
            "Box",
            Meta {
                variables: vec![rules],
                ..Meta::default()
            },
        )
        .unwrap();
        // Saved when the rows had no Say aloud.
        c.action_group_variables
            .insert("Box".into(), json!({"rules": [{"text": "mine"}]}));
        let rows = &values(&c, "Box")["rules"];
        assert_eq!(rows, &json!([{"text": "mine", "say": ""}]));
    }

    fn def(name: &str, kind: Kind, default: Value) -> Def {
        Def {
            name: name.into(),
            label: name.into(),
            kind,
            default,
            ..Default::default()
        }
    }

    fn config() -> Config {
        let mut c = Config::default();
        assert!(create(&mut c, "Timer"));
        let m = Meta {
            variables: vec![
                def("start", Kind::Duration, json!(60_000)),
                def("label", Kind::Text, json!("hi")),
            ],
            files: vec![text_file("a.html", "<p>x</p>")],
            ..Default::default()
        };
        set_meta(&mut c, "Timer", m).unwrap();
        c
    }

    #[test]
    fn colours_sliders_and_lines_are_kinds_of_setting() {
        assert!(is_color("#ffffff") && is_color("#18181be6"));
        assert!(!is_color("ffffff") && !is_color("#fff") && !is_color("#gggggg") && !is_color("red"));
        assert_eq!(Kind::Color.parse(" #FFAA00 "), Ok(json!("#ffaa00")));
        assert!(Kind::Color.parse("blue").is_err());
        assert!(Kind::Color.accepts(&json!("#ffaa0080")) && !Kind::Color.accepts(&json!("orange")));
        assert!(Kind::Lines.accepts(&json!("a\nb")));
        let slider = Def {
            name: "size".into(),
            label: "Size".into(),
            kind: Kind::Slider,
            default: json!(24),
            min: Some(12.0),
            max: Some(64.0),
            ..Default::default()
        };
        assert_eq!(slider.range(), (12.0, 64.0, 1.0));
        assert!(slider.accepts(&json!(12)) && slider.accepts(&json!(40.5)) && !slider.accepts(&json!(65)));
        assert_eq!(slider.parse("30"), Ok(json!(30)));
        assert!(slider.parse("300").is_err() && slider.parse("big").is_err());
        // A setting keeps its ends, step and heading through a template file.
        let text = serde_json::to_value(Def {
            step: Some(2.0),
            section: "Look".into(),
            ..slider.clone()
        })
        .unwrap();
        assert_eq!(text["kind"], "slider");
        assert_eq!(
            (&text["min"], &text["step"], &text["section"]),
            (&json!(12.0), &json!(2.0), &json!("Look"))
        );
        let plain = serde_json::to_value(Def::default()).unwrap();
        assert!(plain.get("min").is_none() && plain.get("section").is_none() && plain.get("showIf").is_none());
        // A font is a name; a setting may show only while another one has a value it can have.
        assert!(Kind::Font.accepts(&json!("Inter")) && Kind::Font.accepts(&json!("")));
        let look = Def {
            name: "look".into(),
            label: "Look".into(),
            kind: Kind::Choice,
            default: json!("Dark"),
            options: vec!["Dark".into(), "Custom".into()],
            ..Default::default()
        };
        let tint = |setting: &str, is: Value| Def {
            name: "tint".into(),
            label: "Tint".into(),
            kind: Kind::Color,
            default: json!("#000000"),
            show_if: Some(ShowIf {
                setting: setting.into(),
                is,
            }),
            ..Default::default()
        };
        let meta = |tint: Def| Meta {
            variables: vec![look.clone(), tint],
            ..Default::default()
        };
        assert_eq!(meta(tint("look", json!("Custom"))).validate(), Ok(()));
        assert!(
            meta(tint("look", json!("Pink"))).validate().is_err(),
            "not one of its options"
        );
        assert!(meta(tint("nope", json!("Custom"))).validate().is_err(), "not a setting");
        assert!(meta(tint("tint", json!("#000000"))).validate().is_err(), "not itself");
        let text = serde_json::to_value(tint("look", json!("Custom"))).unwrap();
        assert_eq!(text["showIf"], json!({"setting": "look", "is": "Custom"}));
    }

    #[test]
    fn durations_parse_and_show() {
        for (text, ms) in [
            ("1:30:00", 5_400_000),
            ("2:05", 125_000),
            ("90", 90_000),
            ("1h 30m", 5_400_000),
            ("5s 200ms", 5_200),
            ("0:00:01.5", 1_500),
            ("1.5s", 1_500),
        ] {
            assert_eq!(parse_duration(text), Some(ms), "{text}");
        }
        for bad in ["", "abc", "1:75:00", "1:2:3:4", "-5", "1x", "1h30"] {
            assert_eq!(parse_duration(bad), None, "{bad}");
        }
        assert_eq!(format_duration(5_400_000), "1:30:00");
        assert_eq!(format_duration(1_500), "0:00:01.500");
        assert_eq!(parse_duration(&format_duration(123_456)), Some(123_456));
    }

    #[test]
    fn kinds_parse_typed_text() {
        assert_eq!(Kind::Integer.parse(" 7 "), Ok(json!(7)));
        assert!(Kind::Integer.parse("1.5").is_err());
        assert_eq!(Kind::Number.parse("2.5"), Ok(json!(2.5)));
        assert_eq!(Kind::Boolean.parse("Yes"), Ok(json!(true)));
        assert_eq!(Kind::Duration.parse("1:00"), Ok(json!(60_000)));
        assert!(Kind::Duration.parse("x").is_err());
        assert_eq!(Kind::Duration.show(&json!(61_000)), "0:01:01");
    }

    #[test]
    fn values_default_until_set_and_keep_types() {
        let mut c = config();
        assert_eq!(values(&c, "Timer")["start"], 60_000);
        let mut v = Obj::new();
        v.insert("start".into(), json!(5_000));
        v.insert("extra".into(), json!(1));
        set_values(&mut c, "Timer", v).unwrap();
        let got = values(&c, "Timer");
        assert_eq!(
            (got["start"].clone(), got["label"].clone(), got["extra"].clone()),
            (json!(5_000), json!("hi"), json!(1))
        );
        let mut bad = Obj::new();
        bad.insert("start".into(), json!("soon"));
        assert!(set_values(&mut c, "Timer", bad).is_err());
        // A stored value of the wrong type falls back to the default.
        c.action_group_variables
            .insert("Timer".into(), json!({"start": "soon"}));
        assert_eq!(values(&c, "Timer")["start"], 60_000);
        assert_eq!(
            resolve(&c, "Timer", "%group.start%/%group.label%/%group.none%"),
            "60000/hi/%group.none%"
        );
    }

    #[test]
    fn validation_refuses_bad_names_defaults_and_files() {
        let mut m = config().action_groups["Timer"].clone();
        let ok: Meta = serde_json::from_value(m.take()).unwrap();
        ok.validate().unwrap();
        let mut bad = ok.clone();
        bad.variables.push(def("start", Kind::Text, json!("")));
        assert!(bad.validate().is_err());
        let mut bad = ok.clone();
        bad.variables[0].default = json!("x");
        assert!(bad.validate().is_err());
        let mut bad = ok.clone();
        bad.variables[0].name = "a b".into();
        assert!(bad.validate().is_err());
        for name in [
            "../x",
            "/x",
            "C:x",
            "a\\b",
            "a//b",
            "a/../b",
            "a/NUL.html",
            "NUL.html",
            "COM1.txt",
            "x.",
            "..",
            "",
            "1/2/3/4/5/6/7/8/9.txt",
        ] {
            let mut bad = ok.clone();
            bad.files[0].name = name.into();
            assert!(bad.validate().is_err(), "{name}");
        }
        let mut deep = ok.clone();
        deep.files[0].name = "img/wheel-1.png".into();
        deep.validate().unwrap();
        let mut bad = ok.clone();
        bad.files.push(text_file("A.HTML", ""));
        assert!(bad.validate().is_err());
        let mut bad = ok;
        bad.files[0].content = "not base64!".into();
        assert!(bad.validate().is_err());
    }

    #[test]
    fn rename_and_remove_move_everything() {
        let mut c = config();
        c.commands.push(
            json!({"id": "c1", "name": "n", "group": "Timer"})
                .as_object()
                .unwrap()
                .clone(),
        );
        c.timers
            .push(json!({"id": "t1", "name": "n"}).as_object().unwrap().clone());
        let mut m = meta(&c, "Timer");
        m.timers = vec!["t1".into()];
        set_meta(&mut c, "Timer", m).unwrap();
        assert_eq!(members(&c, "Timer"), (vec!["c1".to_string()], vec!["t1".to_string()]));
        c.action_group_variables.insert("Timer".into(), json!({"start": 1}));
        assert!(!rename(&mut c, "Timer", "Timer"));
        assert!(rename(&mut c, "Timer", "Clock"));
        assert!(!exists(&c, "Timer"));
        assert_eq!(values(&c, "Clock")["start"], 1);
        assert_eq!(meta(&c, "Clock").files.len(), 1);
        assert_eq!(c.commands[0]["group"], "Clock");
        remove(&mut c, "Clock");
        assert!(!exists(&c, "Clock") && c.action_groups.is_empty() && c.action_group_variables.is_empty());
        assert_eq!(c.commands[0]["group"], "");
        assert_eq!(c.timers.len(), 1);
    }

    #[test]
    fn an_overlay_is_not_a_group_of_actions_until_it_is_connected() {
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut c = Config::default();
        let page = |name: &str| Meta {
            variables: vec![def("label", Kind::Text, json!("hi"))],
            files: vec![text_file(name, "<p>x</p>")],
            ..Default::default()
        };
        // An overlay alone: the name is taken, and Actions has no group for it.
        set_meta(&mut c, "Clock", page("index.html")).unwrap();
        assert!(exists(&c, "Clock") && has_overlay(&c, "Clock"));
        assert!(!listed(&c, "Clock") && !connected(&c, "Clock"));
        assert_eq!((names(&c), all(&c)), (vec![], vec!["Clock".to_string()]));
        // A rename keeps it an overlay only.
        assert!(rename(&mut c, "Clock", "Watch") && !listed(&c, "Watch") && has_overlay(&c, "Watch"));
        assert!(rename(&mut c, "Watch", "Clock"));
        // Connected to a group of its own name: listed, nothing else changes.
        assert!(connect(&mut c, "Nope", "").is_err());
        connect(&mut c, "Clock", "").unwrap();
        assert!(connected(&c, "Clock") && names(&c) == ["Clock"]);
        assert_eq!(counts(&c, "Clock"), (0, 0, 0));
        // Deleting the group of actions leaves the overlay, its files and its settings.
        c.action_group_variables
            .insert("Clock".into(), json!({"label": "mine"}));
        assert!(ungroup(&mut c, "Clock"));
        assert!(!listed(&c, "Clock") && has_overlay(&c, "Clock"));
        assert_eq!(values(&c, "Clock")["label"], "mine");
        assert!(read_file(&c, "Clock", "index.html").is_some());
        // Creating a group of the overlay's name connects them again.
        assert!(create(&mut c, "Clock") && connected(&c, "Clock") && !create(&mut c, "Clock"));
        ungroup(&mut c, "Clock");

        // Connected to a group that is there: its actions, commands, timers, settings and icon move
        // under the overlay's name, so the page's address stays.
        assert!(create(&mut c, "Votes"));
        c.actions.actions.push(crate::model::Action {
            id: "a1".into(),
            group: "Votes".into(),
            ..Default::default()
        });
        let item = |v: Value| v.as_object().unwrap().clone();
        c.commands.push(item(json!({"id": "c1", "group": "Votes"})));
        c.timers.push(item(json!({"id": "t1"})));
        let m = Meta {
            variables: vec![
                def("label", Kind::Text, json!("theirs")),
                def("limit", Kind::Integer, json!(3)),
            ],
            timers: vec!["t1".into()],
            ..Default::default()
        };
        set_meta(&mut c, "Votes", m).unwrap();
        c.action_group_variables
            .insert("Votes".into(), json!({"limit": 9, "label": "x"}));
        c.action_group_icons.insert("Votes".into(), json!("icon"));
        connect(&mut c, "Clock", "Votes").unwrap();
        assert!(!exists(&c, "Votes") && connected(&c, "Clock"));
        assert_eq!(counts(&c, "Clock"), (1, 1, 1));
        assert_eq!(c.actions.actions[0].group, "Clock");
        assert_eq!(c.commands[0]["group"], "Clock");
        let have = values(&c, "Clock");
        assert_eq!(
            (&have["label"], &have["limit"]),
            (&json!("mine"), &json!(9)),
            "the overlay's own values win"
        );
        assert_eq!(c.action_group_icons["Clock"], "icon");
        // A group with an overlay of its own, or no such group, can't be connected to.
        set_meta(&mut c, "Other", page("index.html")).unwrap();
        connect(&mut c, "Other", "").unwrap();
        assert!(connect(&mut c, "Clock", "Other").is_err());
        assert!(connect(&mut c, "Clock", "Nope").is_err());
        // A group with no overlay is deleted as before: settings and all.
        assert!(create(&mut c, "Plain"));
        c.action_group_variables.insert("Plain".into(), json!({"a": 1}));
        assert!(!ungroup(&mut c, "Plain"));
        assert!(!exists(&c, "Plain") && !c.action_group_variables.contains_key("Plain"));
        // Deleted whole, an overlay takes its files along; its actions stay, without a group.
        ungroup(&mut c, "Clock");
        assert_eq!(
            (c.actions.actions[0].group.as_str(), c.commands[0]["group"].as_str()),
            ("", Some(""))
        );
        assert!(meta(&c, "Clock").timers.is_empty());
        remove(&mut c, "Clock");
        remove(&mut c, "Other");
        assert!(all(&c).is_empty());
    }

    #[test]
    fn import_keeps_set_values_and_fills_the_rest() {
        let src = config();
        let exported = export_meta(&src, &["Timer".to_string()]);
        let mut dst = Config::default();
        dst.action_group_variables
            .insert("Timer".into(), json!({"start": 9_000}));
        import_meta(&mut dst, &exported).unwrap();
        let v = values(&dst, "Timer");
        assert_eq!((v["start"].clone(), v["label"].clone()), (json!(9_000), json!("hi")));
        assert!(exists(&dst, "Timer"));
        assert_eq!(meta_with_files(&dst, "Timer"), meta_with_files(&src, "Timer"));
        assert_ne!(
            meta(&dst, "Timer").store,
            meta(&src, "Timer").store,
            "each has its own folder"
        );
        let mut bad = exported;
        bad["Timer"]["variables"][0]["default"] = json!("x");
        assert!(import_meta(&mut dst, &bad).is_err());
    }

    #[test]
    fn files_are_saved_once_inside_the_folder() {
        let dir = std::env::temp_dir().join(format!("streamerz-groups-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let c = config();
        assert_eq!(save_files(&c, "Timer", &dir).unwrap(), vec![dir.join("a.html")]);
        assert_eq!(std::fs::read(dir.join("a.html")).unwrap(), b"<p>x</p>");
        assert!(save_files(&c, "Timer", &dir).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn files_platforms_actions_and_lists_are_kinds_of_setting() {
        // A file is a name (or a web address), filtered by what the setting accepts.
        assert!(Kind::File.accepts(&json!("img/a.png")) && Kind::File.accepts(&json!("")));
        assert!(accepts_file("image", "A.PNG") && !accepts_file("image", "a.mp3") && accepts_file("", "a.xyz"));
        assert!(
            accepts_file("sound", "ding.ogg") && accepts_file("video", "x.webm") && accepts_file("font", "f.woff2")
        );
        // Platforms are a list of the four.
        assert!(Kind::Platforms.accepts(&json!(["twitch", "kick"])) && Kind::Platforms.accepts(&json!([])));
        assert!(!Kind::Platforms.accepts(&json!(["facebook"])) && !Kind::Platforms.accepts(&json!("twitch")));
        assert_eq!(
            Kind::Platforms.parse("Twitch, tiktok").unwrap(),
            json!(["twitch", "tiktok"])
        );
        assert!(Kind::Platforms.parse("twitch, mixer").is_err());
        assert_eq!(Kind::Platforms.show(&json!(["twitch", "kick"])), "twitch, kick");
        // A list is rows of its columns: typed a line each, a cell left out takes the default.
        let mut color = def("color", Kind::Color, json!("#ffffff"));
        color.label = "Color".into();
        let mut list = def("slices", Kind::List, json!([]));
        list.columns = vec![
            def("label", Kind::Text, json!("")),
            def("weight", Kind::Integer, json!(1)),
            color,
        ];
        let rows = list
            .parse("Pizza | 3 | #ff0000\n\n  Nothing  \nWater||#00f0f0")
            .unwrap();
        assert_eq!(
            rows,
            json!([{"label": "Pizza", "weight": 3, "color": "#ff0000"},
                {"label": "Nothing", "weight": 1, "color": "#ffffff"},
                {"label": "Water", "weight": 1, "color": "#00f0f0"}])
        );
        assert!(list.accepts(&rows));
        assert_eq!(
            list.show(&rows),
            "Pizza | 3 | #ff0000\nNothing | 1 | #ffffff\nWater | 1 | #00f0f0"
        );
        assert_eq!(
            list.parse(&list.show(&rows)).unwrap(),
            rows,
            "what is shown reads back the same"
        );
        let error = list.parse("a | two").unwrap_err();
        assert!(error.contains("line 1") && error.contains("weight"), "{error}");
        assert!(list
            .parse("a | 1 | #fff000 | more")
            .unwrap_err()
            .contains("more than 3"));
        // A row may lack a column (one added since): it takes the column's default.
        assert!(
            list.accepts(&json!([{"label": "x"}])),
            "a cell left out takes its default"
        );
        assert!(!list.accepts(&json!([{"label": "x", "weight": "many", "color": "#ffffff"}])));
        // What can't be a setting is refused when the group is saved.
        let with = |d: Def| Meta {
            variables: vec![d],
            ..Default::default()
        };
        assert!(with(list.clone()).validate().is_ok());
        let mut empty = list.clone();
        empty.columns.clear();
        assert!(with(empty).validate().unwrap_err().contains("no columns"));
        let mut nested = list.clone();
        nested.columns[0].kind = Kind::List;
        nested.columns[0].default = json!([]);
        assert!(with(nested).validate().unwrap_err().contains("can't be a list"));
        let mut twice = list.clone();
        twice.columns[1].name = "label".into();
        assert!(with(twice).validate().unwrap_err().contains("duplicate column"));
        let mut barred = list.clone();
        barred.columns[0].label = "a|b".into();
        assert!(with(barred).validate().is_err());
        let mut stray = def("x", Kind::Text, json!(""));
        stray.columns = list.columns.clone();
        assert!(with(stray).validate().unwrap_err().contains("not a list"));
        let mut picture = def("picture", Kind::File, json!(""));
        picture.accept = "image".into();
        assert!(with(picture.clone()).validate().is_ok());
        picture.accept = "anything".into();
        assert!(with(picture).validate().is_err());
        let mut wrong = def("n", Kind::Integer, json!(1));
        wrong.accept = "image".into();
        assert!(with(wrong).validate().is_err());
        assert!(with(def(
            "who",
            Kind::Platforms,
            json!(["twitch", "youtube", "kick", "tiktok"])
        ))
        .validate()
        .is_ok());
        assert!(with(def("who", Kind::Platforms, json!(["nope"]))).validate().is_err());
        assert!(with(def("run", Kind::Action, json!(""))).validate().is_ok());
    }

    #[test]
    fn a_file_put_in_the_folder_by_hand_is_one_of_the_groups() {
        let mut c = config();
        let dir = folder(&c, "Timer").unwrap();
        assert!(synced(&c, "Timer").is_none(), "nothing changed yet");
        // Dropped in with a file manager, written by an editor: served at once, listed after a sync.
        std::fs::create_dir_all(dir.join("img")).unwrap();
        std::fs::write(dir.join("img/logo.png"), b"png!").unwrap();
        std::fs::write(dir.join("second.html"), b"<p>two</p>").unwrap();
        std::fs::write(dir.join(".second.html.swp"), b"scratch").unwrap();
        std::fs::write(dir.join("bad name.txt"), b"no").unwrap();
        assert_eq!(read_file(&c, "Timer", "img/logo.png").unwrap(), b"png!");
        assert_eq!(file_path(&c, "Timer", "second.html"), Some(dir.join("second.html")));
        assert_eq!(file_path(&c, "Timer", "../second.html"), None);
        assert!(sync_files(&mut c, "Timer") && !sync_files(&mut c, "Timer"));
        let names: Vec<String> = meta(&c, "Timer").files.iter().map(|f| f.name.clone()).collect();
        assert_eq!(names, ["a.html", "img/logo.png", "second.html"]);
        assert_eq!(meta(&c, "Timer").files[1].size, 4);
        // Saving the settings as they were read never deletes what the list did not know of.
        std::fs::write(dir.join("later.css"), b"p{}").unwrap();
        let m = meta(&c, "Timer");
        set_meta(&mut c, "Timer", m).unwrap();
        assert!(dir.join("later.css").is_file() && dir.join(".second.html.swp").is_file());
        // Deleted by hand: forgotten, with the page it was listed as.
        let mut m = meta(&c, "Timer");
        m.template.pages = vec![Page {
            file: "second.html".into(),
            ..Default::default()
        }];
        set_meta(&mut c, "Timer", m).unwrap();
        std::fs::remove_file(dir.join("second.html")).unwrap();
        assert!(sync_files(&mut c, "Timer"));
        let m = meta(&c, "Timer");
        assert!(m.template.pages.is_empty() && m.files.iter().all(|f| f.name != "second.html"));
        assert!(m.files.iter().any(|f| f.name == "later.css"));
        remove(&mut c, "Timer");
    }

    #[test]
    fn files_live_on_disk_not_in_the_settings() {
        let mut c = config();
        let m = meta(&c, "Timer");
        assert!(m.files[0].content.is_empty() && m.files[0].size == 8, "{m:?}");
        assert!(!c.action_groups["Timer"].to_string().contains("content"));
        let dir = folder(&c, "Timer").unwrap();
        assert_eq!(std::fs::read(dir.join("a.html")).unwrap(), b"<p>x</p>");
        assert_eq!(file_path(&c, "Timer", "a.html"), Some(dir.join("a.html")));
        assert_eq!(file_path(&c, "Timer", "nope.html"), None);
        // Saving the meta as it was read keeps the file; a new one in a folder is added beside it.
        let mut more = m.clone();
        more.files.push(text_file("img/dot.svg", "<svg/>"));
        more.store = "../elsewhere".into();
        set_meta(&mut c, "Timer", more).unwrap();
        assert_eq!(
            folder(&c, "Timer").unwrap(),
            dir,
            "the folder is never taken from outside"
        );
        assert_eq!(read_file(&c, "Timer", "a.html").unwrap(), b"<p>x</p>");
        assert_eq!(read_file(&c, "Timer", "img/dot.svg").unwrap(), b"<svg/>");
        // A rename keeps the folder; a file taken off the list leaves the disk, with its folder.
        let mut with_pages = meta(&c, "Timer");
        with_pages.files.push(text_file("custom.html", "<p>y</p>"));
        with_pages.template.pages = vec![
            Page {
                file: "a.html".into(),
                title: "Timer".into(),
                ..Default::default()
            },
            Page {
                file: "custom.html".into(),
                title: "Custom Title".into(),
                ..Default::default()
            },
        ];
        set_meta(&mut c, "Timer", with_pages).unwrap();
        assert!(rename(&mut c, "Timer", "Clock"));
        assert_eq!(folder(&c, "Clock").unwrap(), dir);
        let renamed_pages = meta(&c, "Clock").template.pages;
        assert_eq!(renamed_pages[0].title, "Clock");
        assert_eq!(renamed_pages[1].title, "Custom Title");
        let mut less = meta(&c, "Clock");
        less.files.truncate(1);
        less.template.pages.truncate(1);
        set_meta(&mut c, "Clock", less).unwrap();
        assert!(dir.join("a.html").is_file() && !dir.join("img").exists());
        remove(&mut c, "Clock");
        assert!(!dir.exists());
    }

    #[test]
    fn files_inside_older_settings_move_to_disk_once() {
        let mut c = Config::default();
        c.action_groups.insert(
            "Old".into(),
            json!({"files": [{"name": "o.html", "content": "PGI+"}], "description": "d"}),
        );
        assert!(files_to_disk(&mut c));
        assert!(!files_to_disk(&mut c), "nothing left to move");
        let m = meta(&c, "Old");
        assert_eq!((m.description.as_str(), m.files[0].size), ("d", 3));
        assert_eq!(read_file(&c, "Old", "o.html").unwrap(), b"<b>");
        remove(&mut c, "Old");
    }

    #[test]
    fn inspect_meta_salvages_valid_options_when_one_has_an_unknown_kind_or_bad_shape() {
        let mut c = Config::default();
        c.action_groups.insert(
            "BrokenOverlay".into(),
            json!({
                "description": "overlay description",
                "variables": [
                    {"name": "volume", "label": "Volume", "kind": "slider", "default": 250, "min": 200, "max": 400},
                    {"name": "mystery", "label": "Mystery option", "kind": "non_existent_widget", "default": "x"},
                    {"name": "bad_min", "label": "Bad Min", "kind": "slider", "default": "not-a-number", "min": "oops"},
                    {"name": "title", "label": "Title", "kind": "text", "default": "hello"}
                ]
            }),
        );
        let (salvaged, warnings) = inspect_meta(&c, "BrokenOverlay");
        assert_eq!(salvaged.description, "overlay description");
        assert_eq!(salvaged.variables.len(), 2);
        assert_eq!(salvaged.variables[0].name, "volume");
        assert_eq!(salvaged.variables[1].name, "title");
        assert_eq!(warnings.len(), 2, "{warnings:?}");
        assert!(warnings[0].contains("Mystery option") && warnings[0].contains("non_existent_widget"));
        assert!(warnings[1].contains("Bad Min"));

        c.action_groups.insert("NotAnObject".into(), json!("broken"));
        let (fallback, obj_warnings) = inspect_meta(&c, "NotAnObject");
        assert!(fallback.is_empty());
        assert_eq!(obj_warnings.len(), 1);
    }

    #[test]
    fn slider_problem_and_range_handle_invalid_bounds_and_min_above_hundred() {
        let mut high = def("speed", Kind::Slider, json!(250));
        high.min = Some(200.0);
        high.max = Some(400.0);
        assert_eq!(slider_problem(&high), None);
        assert_eq!(high.range(), (200.0, 400.0, 1.0));

        let mut inverted = def("bad", Kind::Slider, json!(10));
        inverted.min = Some(80.0);
        inverted.max = Some(20.0);
        assert!(slider_problem(&inverted).is_some());
        assert_eq!(inverted.range(), (80.0, 80.0, 1.0));

        let mut non_pos_step = def("step0", Kind::Slider, json!(10));
        non_pos_step.step = Some(0.0);
        assert!(slider_problem(&non_pos_step).is_some());
        assert_eq!(non_pos_step.range(), (0.0, 100.0, 1.0));

        let mut nan = def("nan", Kind::Slider, json!(0));
        nan.min = Some(f64::NAN);
        assert!(slider_problem(&nan).is_some());
        assert_eq!(nan.range(), (0.0, 100.0, 1.0));
    }

    #[test]
    fn path_traversal_empty_group_and_resolve_edge_cases_are_safe() {
        // Traversal names in stored metadata are never served by file_path or read_file.
        let mut c = config();
        let store = meta(&c, "Timer").store;
        c.action_groups.insert(
            "Evil".into(),
            json!({"store": store, "files": [{"name": "../../streamerz.json"}]}),
        );
        assert_eq!(file_path(&c, "Evil", "../../streamerz.json"), None);
        assert_eq!(read_file(&c, "Evil", "../../streamerz.json"), None);

        // Empty group name is never listed or renamed even when ungrouped actions exist.
        c.actions.actions.push(crate::model::Action {
            id: "ungrouped".into(),
            name: "Loose".into(),
            group: String::new(),
            ..Default::default()
        });
        assert!(!listed(&c, ""));
        assert!(!exists(&c, ""));
        assert!(!rename(&mut c, "", "Hijacked"));
        assert_eq!(c.actions.actions[0].group, "");

        // accepts_file requires a real extension dot.
        assert!(!accepts_file("image", "png"));
        assert!(accepts_file("image", "pic.png"));

        // parse_duration rejects trailing dot, signed clock parts, and huge unit overflows.
        assert_eq!(parse_duration("1:02."), None);
        assert_eq!(parse_duration("+1:02"), None);
        assert_eq!(parse_duration("999999999999999999999h"), None);

        // Kind::Range rejects reversed bounds.
        assert!(!Kind::Range.accepts(&json!([20, 10])));
        assert!(Kind::Range.accepts(&json!([10, 20])));

        // resolve is single-pass (no double expansion) and handles stray %group. prefixes.
        let mut v = Obj::new();
        v.insert("a".into(), json!("%group.b%"));
        v.insert("b".into(), json!("secret"));
        set_values(&mut c, "Timer", v).unwrap();
        assert_eq!(resolve(&c, "Timer", "%group.a%"), "%group.b%");
        assert_eq!(resolve(&c, "Timer", "%group.bad %group.b%"), "%group.bad secret");

        // validate_import_meta checks validity without creating files on disk.
        let exported = export_meta(&c, &["Timer".to_string()]);
        // Only writing a group's files gives it a folder (`store`); a check must not get that far. Other
        // tests share the groups folder, so counting its entries would race with them.
        validate_import_meta(&exported).unwrap();
        let parsed = parse_import_meta(&exported).unwrap();
        assert!(parsed.iter().all(|(_, m)| m.store.is_empty()));
        remove(&mut c, "Timer");
    }
}

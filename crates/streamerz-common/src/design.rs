//! How the messages of a floating window are laid out. A look is a whole design, and what the user changes in the
//! window goes over it: only the changes are saved. The core checks them here and the window draws from them.
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// Every look, the first one unless another is picked.
pub const LOOKS: [&str; 10] = [
    "default", "compact", "bubble", "columns", "stacked", "cards", "retro", "desk", "terminal", "outline",
];
/// A colour that is the one of who wrote.
pub const PERSON: &str = "user";
/// The best font of even letters this computer has.
pub const EVEN: &str = "mono";
/// What can stand between a name and its message, as the window offers it.
pub const MARKS: [&str; 7] = ["", ":", ">", "|", "-", "~", "="];

/// Where the name is.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Arrange {
    /// Before its message, on the same line.
    Line,
    /// In a column of its own.
    Columns,
    /// Over its message.
    Stacked,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Align {
    Left,
    Center,
    Right,
}
/// The window drawn around each message.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Frame {
    None,
    /// Of the nineties: grey, raised, its three buttons on the right.
    Retro,
    /// Three dots on the left.
    Desk,
}
/// What a point of a message belongs to.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Part {
    Time,
    Platform,
    Avatar,
    Badges,
    Name,
    Message,
    Event,
    Reply,
    Emotes,
    /// The box around it.
    Row,
    /// The strip with the name, when it is over the message.
    Title,
}
impl Part {
    pub fn key(self) -> &'static str {
        match self {
            Self::Time => "time",
            Self::Platform => "platform",
            Self::Avatar => "avatar",
            Self::Badges => "badges",
            Self::Name => "name",
            Self::Message => "message",
            Self::Event => "event",
            Self::Reply => "reply",
            Self::Emotes => "emotes",
            Self::Row => "row",
            Self::Title => "title",
        }
    }
}

/// How words are written. A size of 0 follows the window's own.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct Words {
    pub hide: bool,
    pub font: String,
    pub size: u32,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub caps: bool,
    /// Empty: the window picks it, readable on what is behind. `user`: the person's.
    pub color: String,
    /// Behind the words, as a marker would do it. Empty: nothing.
    pub back: String,
    pub align: Align,
    /// An edge around the letters, in pixels.
    pub outline: u32,
    pub outline_color: String,
    /// Written right after a name.
    pub after: String,
}
impl Default for Words {
    fn default() -> Self {
        Self {
            hide: false,
            font: String::new(),
            size: 0,
            bold: false,
            italic: false,
            underline: false,
            caps: false,
            color: String::new(),
            back: String::new(),
            align: Align::Left,
            outline: 0,
            outline_color: String::new(),
            after: String::new(),
        }
    }
}
#[derive(Clone, Default, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct Pictures {
    pub hide: bool,
    pub size: u32,
    /// An avatar that isn't a circle.
    pub square: bool,
    /// An avatar beside both the name and the message.
    pub aside: bool,
}
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct Row {
    pub fill: String,
    pub border: u32,
    pub border_color: String,
    pub round: u32,
    pub pad_x: u32,
    pub pad_y: u32,
    /// Between a message and the next one.
    pub gap: u32,
    /// Only as wide as what is in it.
    pub fit: bool,
    pub align: Align,
    pub frame: Frame,
}
impl Default for Row {
    fn default() -> Self {
        Self {
            fill: String::new(),
            border: 0,
            border_color: String::new(),
            round: 0,
            pad_x: 10,
            pad_y: 5,
            gap: 0,
            fit: false,
            align: Align::Left,
            frame: Frame::None,
        }
    }
}
#[derive(Clone, Default, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct Title {
    pub back: String,
}
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct Design {
    pub arrange: Arrange,
    /// The name's column, in percent of the message.
    pub name_width: u32,
    /// The time and the platform stand left of every line of the words.
    pub hang: bool,
    /// Nothing between the messages, and no emote taller than its line.
    pub tight: bool,
    /// What comes before the message, in order.
    pub order: Vec<Part>,
    pub time: Words,
    pub name: Words,
    pub message: Words,
    pub event: Words,
    pub reply: Words,
    pub platform: Pictures,
    pub avatar: Pictures,
    pub badges: Pictures,
    pub emotes: Pictures,
    pub row: Row,
    pub title: Title,
}
pub const ORDER: [Part; 5] = [Part::Time, Part::Platform, Part::Avatar, Part::Badges, Part::Name];
impl Default for Design {
    fn default() -> Self {
        Self {
            arrange: Arrange::Line,
            name_width: 30,
            hang: true,
            tight: false,
            order: ORDER.to_vec(),
            time: Words::default(),
            name: Words {
                bold: true,
                after: ":".into(),
                ..Default::default()
            },
            message: Words::default(),
            event: Words::default(),
            reply: Words::default(),
            platform: Pictures::default(),
            avatar: Pictures::default(),
            badges: Pictures::default(),
            emotes: Pictures::default(),
            row: Row::default(),
            title: Title::default(),
        }
    }
}

/// What a look says besides the usual.
pub fn preset(look: &str) -> Value {
    let words = |more: Value| {
        let mut all = json!({"font": EVEN});
        merge(&mut all, &more);
        all
    };
    let edge = |more: Value| {
        let mut all = json!({"outline": 2, "outlineColor": "#000000"});
        merge(&mut all, &more);
        all
    };
    match look {
        "compact" => json!({"hang": false, "tight": true, "row": {"padY": 1}}),
        "bubble" => json!({"row": {"padX": 12, "padY": 6, "gap": 5, "round": 10}}),
        "columns" => json!({"arrange": "columns", "hang": false, "name": {"align": "right", "after": ""}}),
        "stacked" => json!({"arrange": "stacked", "hang": false, "name": {"after": ""}, "avatar": {"aside": true},
            "row": {"padY": 6}}),
        "cards" => json!({"arrange": "stacked", "hang": false, "name": {"after": ""}, "title": {"back": PERSON},
            "row": {"padX": 12, "padY": 8, "gap": 8, "round": 10, "border": 1, "borderColor": PERSON}}),
        "retro" => json!({"arrange": "stacked", "hang": false, "name": {"after": "", "color": "#ffffff"},
            "message": {"color": "#000000"}, "title": {"back": "#000080"},
            "row": {"frame": "retro", "fill": "#c0c0c0", "padX": 10, "padY": 8, "gap": 6}}),
        "desk" => json!({"arrange": "stacked", "hang": false, "name": {"after": "", "align": "center"},
            "row": {"frame": "desk", "padX": 12, "padY": 8, "gap": 8, "round": 10, "border": 1}}),
        "terminal" => json!({"hang": false, "name": words(json!({"after": ">"})), "time": words(json!({})),
            "message": words(json!({"color": "#4af626"})), "event": words(json!({"color": "#ffb000"})),
            "reply": words(json!({})), "row": {"fill": "#0c0c0c", "padY": 2}}),
        "outline" => json!({"hang": false, "name": edge(json!({})), "event": edge(json!({"bold": true})),
            "message": edge(json!({"color": "#ffffff", "bold": true})), "time": edge(json!({"color": "#ffffff"})),
            "reply": edge(json!({"color": "#ffffff"})), "row": {"padY": 3}}),
        _ => json!({}),
    }
}

/// The settings of a window that are its look too: picking one in the window sets them with it.
pub fn along(look: &str) -> Value {
    let opacity = match look {
        "outline" => 0,
        "retro" | "desk" => 100,
        "cards" | "terminal" => 90,
        _ => 78,
    };
    json!({"look": look, "design": {}, "opacity": opacity, "avatars": look == "stacked", "spacing": 0,
        "font": "", "foreground": "", "background": ""})
}

/// `more` over `all`: what it doesn't say stays.
pub fn merge(all: &mut Value, more: &Value) {
    match (all, more) {
        (Value::Object(all), Value::Object(more)) => {
            for (key, value) in more {
                merge(all.entry(key.clone()).or_insert(Value::Null), value);
            }
        }
        (all, more) => *all = more.clone(),
    }
}

/// Takes the changes that say nothing (null) out of a design, and the parts left without any.
pub fn tidy(design: &mut Value) {
    fn clean(value: &mut Value) {
        if let Some(all) = value.as_object_mut() {
            all.values_mut().for_each(clean);
            all.retain(|_, value| !value.is_null() && value.as_object().is_none_or(|all| !all.is_empty()));
        }
    }
    clean(design);
    if !design.is_object() {
        *design = json!({});
    }
}

impl Design {
    /// A look with the user's changes over it. Changes that make no sense are left out.
    pub fn of(look: &str, changes: &Value) -> Self {
        // What a name is when only something else of it is said.
        let mut all = json!({"name": {"bold": true, "after": ":"}});
        merge(&mut all, &preset(look));
        let plain = all.clone();
        merge(&mut all, changes);
        serde_json::from_value(all)
            .or_else(|_| serde_json::from_value(plain))
            .unwrap_or_default()
    }
}

/// Whether text is a colour that can be saved.
pub fn is_color(text: &str) -> bool {
    text.is_empty()
        || text == PERSON
        || (text.len() == 7 && text.starts_with('#') && text[1..].bytes().all(|c| c.is_ascii_hexdigit()))
}

/// The changes of a design, or what in them can't be.
pub fn check(changes: &Value) -> Result<(), String> {
    if !changes.is_object() {
        return Err("{}".into());
    }
    let d: Design = serde_json::from_value(changes.clone()).map_err(|error| error.to_string())?;
    let within = |name: &str, value: u32, least: u32, most: u32| {
        if (least..=most).contains(&value) {
            Ok(())
        } else {
            Err(format!("{name}: {least} - {most}"))
        }
    };
    let color = |name: &str, value: &str| {
        if is_color(value) {
            Ok(())
        } else {
            Err(format!("{name}: #rrggbb, {PERSON}"))
        }
    };
    within("nameWidth", d.name_width, 10, 80)?;
    if d.order.len() != ORDER.len() || ORDER.iter().any(|part| !d.order.contains(part)) {
        return Err(format!("order: {}", ORDER.map(Part::key).join(", ")));
    }
    for (name, words) in [
        ("time", &d.time),
        ("name", &d.name),
        ("message", &d.message),
        ("event", &d.event),
        ("reply", &d.reply),
    ] {
        if words.size != 0 {
            within(&format!("{name}.size"), words.size, 6, 96)?;
        }
        within(&format!("{name}.outline"), words.outline, 0, 6)?;
        for (key, value) in [
            ("color", &words.color),
            ("back", &words.back),
            ("outlineColor", &words.outline_color),
        ] {
            color(&format!("{name}.{key}"), value)?;
        }
        if words.font.len() > 128 || words.font.chars().any(char::is_control) {
            return Err(format!("{name}.font"));
        }
        if words.after.chars().count() > 16 || words.after.chars().any(char::is_control) {
            return Err(format!("{name}.after"));
        }
    }
    for (name, pictures) in [
        ("platform", &d.platform),
        ("avatar", &d.avatar),
        ("badges", &d.badges),
        ("emotes", &d.emotes),
    ] {
        if pictures.size != 0 {
            within(&format!("{name}.size"), pictures.size, 8, 160)?;
        }
    }
    let row = &d.row;
    for (name, value, most) in [
        ("row.border", row.border, 12),
        ("row.round", row.round, 48),
        ("row.padX", row.pad_x, 64),
        ("row.padY", row.pad_y, 64),
        ("row.gap", row.gap, 64),
    ] {
        within(name, value, 0, most)?;
    }
    color("row.fill", &row.fill)?;
    color("row.borderColor", &row.border_color)?;
    color("title.back", &d.title.back)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_look_is_a_design_of_its_own_that_could_be_saved() {
        let all = LOOKS.map(|look| {
            check(&preset(look)).unwrap_or_else(|error| panic!("{look}: {error}"));
            assert_eq!(along(look)["look"], look);
            Design::of(look, &json!({}))
        });
        for (n, design) in all.iter().enumerate() {
            assert!(!all[..n].contains(design), "{} is another one again", LOOKS[n]);
        }
        assert_eq!(Design::of("no such look", &json!({})), Design::default());
    }

    #[test]
    fn a_change_leaves_the_rest_of_its_look() {
        let d = Design::of("cards", &json!({"name": {"size": 20}, "row": {"round": 0}}));
        assert_eq!((d.name.size, d.name.bold, d.name.after.as_str()), (20, true, ""));
        assert_eq!((d.row.round, d.row.border, d.arrange), (0, 1, Arrange::Stacked));
        // One that can't be read doesn't take the look away.
        assert_eq!(
            Design::of("cards", &json!({"name": 4})),
            Design::of("cards", &json!({}))
        );
    }

    #[test]
    fn what_cannot_be_drawn_is_refused_by_its_name() {
        for (changes, name) in [
            (json!([]), "{}"),
            (json!({"nameWidth": 5}), "nameWidth"),
            (json!({"name": {"size": 500}}), "name.size"),
            (json!({"name": {"color": "red"}}), "name.color"),
            (json!({"title": {"back": "#12345"}}), "title.back"),
            (json!({"order": ["name"]}), "order"),
            (json!({"order": ["name", "name", "time", "badges", "avatar"]}), "order"),
            (json!({"row": {"border": 13}}), "row.border"),
            (json!({"emotes": {"size": 2}}), "emotes.size"),
            (json!({"name": {"after": "a\nb"}}), "name.after"),
            (json!({"typo": 1}), "typo"),
            (json!({"arrange": "round"}), "round"),
        ] {
            let error = check(&changes).unwrap_err();
            assert!(error.contains(name), "{changes}: {error}");
        }
        check(
            &json!({"name": {"color": "user", "size": 0}, "order": ["name", "badges", "avatar", "platform", "time"]}),
        )
        .unwrap();
    }
}

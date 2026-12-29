//! A badge a chatter wears, as its platform sends it: a picture, or a small coloured label (TikTok's levels
//! and fan clubs).

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// One badge. History saved by older versions has it as `[key, url]`: both are read.
#[derive(Clone, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "Saved")]
pub struct Badge {
    /// What it is: Twitch's `set/version`, or `platform:kind`.
    pub key: String,
    /// The platform's picture of it (empty: none is known).
    pub url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub look: Option<Box<Look>>,
}

/// What a badge says or looks like besides its picture, for the ones that have more.
#[derive(Clone, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    /// Its name for a person, when the key doesn't tell it.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// The words drawn in it, beside its picture.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub text: String,
    /// The colour behind it and the one around it ("#RRGGBB", empty: none).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub back: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub edge: String,
    /// It goes after the name, not before it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub after: bool,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Saved {
    Pair(String, String),
    Whole {
        #[serde(default)]
        key: String,
        #[serde(default)]
        url: String,
        #[serde(default)]
        look: Option<Box<Look>>,
    },
}

impl From<Saved> for Badge {
    fn from(saved: Saved) -> Self {
        match saved {
            Saved::Pair(key, url) => Self { key, url, look: None },
            Saved::Whole { key, url, look } => Self { key, url, look },
        }
    }
}

impl Badge {
    pub fn new(key: impl Into<String>, url: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            url: url.into(),
            look: None,
        }
    }

    pub fn named(mut self, name: impl Into<String>) -> Self {
        self.look.get_or_insert_default().name = name.into();
        self
    }

    /// As a trigger's `badges` argument has it.
    pub fn arg(&self) -> Value {
        let mut out = json!({"key": self.key, "name": self.key, "imageUrl": self.url});
        if let Some(look) = &self.look {
            for (key, value) in [
                ("label", &look.name),
                ("text", &look.text),
                ("background", &look.back),
                ("border", &look.edge),
            ] {
                if !value.is_empty() {
                    out[key] = value.as_str().into();
                }
            }
            if look.after {
                out["after"] = true.into();
            }
        }
        out
    }

    /// From a trigger's `badges` argument.
    pub fn from_arg(arg: &Value) -> Option<Self> {
        let text = |key: &str| arg[key].as_str().unwrap_or_default().to_owned();
        let key = arg["key"].as_str().or_else(|| arg["name"].as_str())?.to_owned();
        let look = Look {
            name: text("label"),
            text: text("text"),
            back: text("background"),
            edge: text("border"),
            after: arg["after"] == true,
        };
        Some(Self {
            key,
            url: text("imageUrl"),
            look: (look != Look::default()).then(|| Box::new(look)),
        })
    }

    /// How much it says about who is speaking, the most first: with only a few shown, the streamer's own
    /// people stay recognizable. Those that say the same keep the platform's order.
    pub fn rank(&self) -> u8 {
        let kind = self.key.rsplit(':').next().unwrap_or(&self.key);
        match kind.split('/').next().unwrap_or(kind) {
            "broadcaster" | "owner" | "host" => 0,
            "staff" | "admin" | "global_mod" => 1,
            "moderator" | "lead_moderator" | "mod" => 2,
            "vip" | "guardian" => 3,
            "subscriber" | "founder" | "member" | "sponsor" | "fans" | "og" => 4,
            _ => 5,
        }
    }
}

/// The badges in a trigger's arguments.
pub fn of_args(args: &crate::model::Obj) -> Vec<Badge> {
    let list = args.get("badges").and_then(Value::as_array);
    list.into_iter().flatten().filter_map(Badge::from_arg).collect()
}

/// The badges to show of `all`, `most` of them, in the order the platform gives.
pub fn shown(all: &[Badge], most: usize) -> Vec<&Badge> {
    if all.len() <= most {
        return all.iter().collect();
    }
    let mut order: Vec<usize> = (0..all.len()).collect();
    order.sort_by_key(|at| all[*at].rank());
    order.truncate(most);
    order.sort_unstable();
    order.into_iter().map(|at| &all[at]).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_badge_saved_as_a_pair_is_still_read() {
        let old: Badge = serde_json::from_value(json!(["kick:vip", ""])).unwrap();
        assert_eq!(old, Badge::new("kick:vip", ""));
        let mut new = Badge::new("tiktok:level", "https://p16-webcast.tiktokcdn.com/level.png").named("Level 22");
        new.look.as_mut().unwrap().text = "22".into();
        let saved = serde_json::to_value(&new).unwrap();
        assert_eq!(serde_json::from_value::<Badge>(saved).unwrap(), new);
        assert_eq!(Badge::from_arg(&new.arg()), Some(new));
    }

    #[test]
    fn the_few_shown_keep_the_roles_and_the_order() {
        let keys = |list: Vec<&Badge>| list.iter().map(|b| b.key.clone()).collect::<Vec<_>>();
        let all: Vec<Badge> = [
            "tiktok:level",
            "tiktok:ranking",
            "tiktok:fans",
            "tiktok:guardian",
            "tiktok:moderator",
        ]
        .map(|key| Badge::new(key, ""))
        .into();
        assert_eq!(
            keys(shown(&all, 3)),
            ["tiktok:fans", "tiktok:guardian", "tiktok:moderator"]
        );
        assert_eq!(shown(&all, 9).len(), 5);
        assert!(shown(&all, 0).is_empty());
    }
}

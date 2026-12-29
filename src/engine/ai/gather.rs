//! Chat Gathered (99343): messages worth an answer, a few at a time. The first one that fits starts a wait, and what
//! came meanwhile goes to the action together, so an AI is asked once and not at every message.
//!
//! Nothing runs while nobody says anything that fits: the only timer is the wait of messages already held.
use super::{b, told, Engine, Obj, Said, KEEP};
use crate::vars;
use serde_json::Value;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;
use tokio::time::Instant;

pub const GATHERED: u32 = 99343;
const NAME: &str = "Chat Gathered";
/// The longest wait of any of these, in seconds.
const LONGEST: f64 = 86_400.0;

/// What a trigger asks for, with its variables filled in.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Wanted {
    trigger: String,
    words: Vec<String>,
    questions: bool,
    mentions: bool,
    platforms: Vec<String>,
    skip: Vec<String>,
    commands: bool,
    streamer: bool,
    /// After the first message, between two runs, and before the same viewer counts again.
    wait: Duration,
    pause: Duration,
    viewer: Duration,
    most: usize,
    /// The streamer and the bot, by every name.
    me: Vec<String>,
}

pub(super) struct Gather {
    wanted: Wanted,
    pub(super) held: Vec<Said>,
    ran: Option<Instant>,
    resting: HashMap<(String, String), Instant>,
    waits: Option<(Instant, crate::emote_events::Abort)>,
}

#[cfg(test)]
impl Gather {
    pub(super) fn idle(&self) -> bool {
        self.waits.is_none()
    }
}

fn plain(name: &str) -> String {
    name.trim().trim_start_matches('@').to_lowercase()
}

impl Wanted {
    fn takes(&self, said: &Said, to: &str) -> bool {
        let named = |list: &[String]| list.contains(&plain(&said.login)) || list.contains(&plain(&said.name));
        if !(self.platforms.is_empty() || self.platforms.contains(&said.platform))
            || (said.streamer && !self.streamer)
            || named(&self.skip)
        {
            return false;
        }
        let text = said.text.to_lowercase();
        let says = |word: &String| crate::core::wait::says(&text, word);
        // A command that is one of the words was asked for by its name.
        if self.words.iter().any(says) {
            return true;
        }
        if self.commands && text.starts_with('!') {
            return false;
        }
        (self.words.is_empty() && !self.questions && !self.mentions)
            || (self.questions && text.contains(['?', '\u{ff1f}', '\u{61f}']))
            || (self.mentions && (self.me.contains(&plain(to)) || self.me.iter().any(says)))
    }
}

/// Those that are the same go on with what they hold.
pub(super) fn follow(gathers: &mut Vec<Gather>, wanted: Vec<Wanted>) {
    if gathers.iter().map(|gather| &gather.wanted).eq(wanted.iter()) {
        return;
    }
    let mut had = std::mem::take(gathers);
    for wanted in wanted {
        let same = had.iter().position(|gather| gather.wanted == wanted);
        gathers.push(match same {
            Some(at) => had.swap_remove(at),
            None => Gather {
                wanted,
                held: Vec::new(),
                ran: None,
                resting: HashMap::new(),
                waits: None,
            },
        });
    }
}

pub(super) fn hear(engine: &Rc<Engine>, gathers: &mut [Gather], said: &Said, to: &str) {
    let now = Instant::now();
    for gather in gathers.iter_mut().filter(|gather| gather.wanted.takes(said, to)) {
        let who = (said.platform.clone(), said.id.clone());
        if gather.resting.get(&who).is_some_and(|until| *until > now) {
            continue;
        }
        let most = gather.wanted.most;
        // While it rests the newest stay: an old question answered late helps nobody.
        if gather.held.len() >= most {
            gather.held.remove(0);
        }
        gather.held.push(said.clone());
        let ready = if gather.held.len() >= most {
            now
        } else {
            now + gather.wanted.wait
        };
        let rested = gather.ran.map_or(now, |ran| ran + gather.wanted.pause);
        let at = ready.max(rested);
        if gather.waits.as_ref().is_some_and(|(due, _)| *due <= at) {
            continue;
        }
        let (engine, trigger) = (Rc::downgrade(engine), gather.wanted.trigger.clone());
        let task = tokio::task::spawn_local(async move {
            tokio::time::sleep_until(at).await;
            if let Some(engine) = engine.upgrade() {
                engine.gathered(&trigger);
            }
        });
        gather.waits = Some((at, crate::emote_events::Abort(task)));
    }
}

impl Engine {
    /// Every trigger of the kind that is on, with an action that is.
    pub(super) fn gathers_wanted(&self) -> Vec<Wanted> {
        let config = self.cfg.borrow();
        let mut out = Vec::new();
        for action in config.actions.actions.iter().filter(|action| action.enabled) {
            let ours =
                |trigger: &&Obj| crate::edit::kind(trigger) == u64::from(GATHERED) && b(trigger, "enabled", true);
            if !action.triggers.iter().any(|trigger| ours(&trigger))
                || crate::groups::template_off(&config, &action.group)
            {
                continue;
            }
            let group = self.group_settings(&config, &action.group);
            let names = super::super::Grouped {
                args: &Obj::new(),
                group: &group,
                globals: &config.globals,
            };
            let text = |value: &Value| vars::expand(&vars::text(value), &names, &config.globals);
            for trigger in action.triggers.iter().filter(ours) {
                let of = |key: &str| trigger.get(key).map(&text).unwrap_or_default();
                let lines = |key: &str| -> Vec<String> {
                    let all = match trigger.get(key) {
                        Some(Value::Array(list)) => list.iter().map(&text).collect::<Vec<_>>().join("\n"),
                        _ => of(key),
                    };
                    all.lines().map(plain).filter(|line| !line.is_empty()).collect()
                };
                let on = |key: &str, other: bool| match of(key).trim() {
                    "" => other,
                    said => said.eq_ignore_ascii_case("true") || said == "1",
                };
                let number = |key: &str, other: f64| {
                    let number = crate::fmt::parse_number(of(key).trim()).filter(|n| n.is_finite());
                    number.filter(|n| *n > 0.0).unwrap_or(other).min(LONGEST)
                };
                out.push(Wanted {
                    trigger: super::s(trigger, "id").to_owned(),
                    words: lines("words"),
                    questions: on("questions", false),
                    mentions: on("mentions", false),
                    platforms: lines("platforms"),
                    skip: lines("skipUsers"),
                    commands: on("skipCommands", true),
                    streamer: on("streamer", false),
                    wait: Duration::from_secs_f64(number("wait", 0.0)),
                    pause: Duration::from_secs_f64(number("pause", 0.0)),
                    viewer: Duration::from_secs_f64(number("viewerPause", 0.0)),
                    most: (number("most", 20.0) as usize).clamp(1, KEEP),
                    me: crate::core::chat::my_names(&config)
                        .iter()
                        .map(|name| plain(name))
                        .filter(|name| !name.is_empty())
                        .collect(),
                });
            }
        }
        out
    }

    /// The wait is over: the action gets what is held.
    fn gathered(self: &Rc<Self>, trigger: &str) {
        let args = {
            let mut st = self.st.borrow_mut();
            let mut gathers = st.recent_chat.gathers.iter_mut();
            let Some(gather) = gathers.find(|gather| gather.wanted.trigger == trigger) else {
                return;
            };
            gather.waits = None;
            let held = std::mem::take(&mut gather.held);
            if held.is_empty() {
                return;
            }
            let now = Instant::now();
            gather.ran = Some(now);
            gather.resting.retain(|_, until| *until > now);
            if !gather.wanted.viewer.is_zero() {
                let who = held.iter().map(|said| (said.platform.clone(), said.id.clone()));
                gather.resting.extend(who.map(|who| (who, now + gather.wanted.viewer)));
            }
            told(&held.iter().collect::<Vec<_>>())
        };
        self.fire(GATHERED, NAME, "Core/AI", "streamerbot", &args, |found| {
            super::s(found, "id") == trigger
        });
    }
}

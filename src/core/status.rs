//! The connections that are set up, and how many are up: the status line every frontend shows.

use super::recover::Outlook;
use crate::{
    engine::Engine,
    i18n::{tr, trf},
};
use serde_json::{json, Value};
use std::rc::Rc;

/// Connection failures carry a fixed, translated reason rather than a raw transport error, which
/// may contain credentials or remote user data. At most 64 configured connections are retained.
#[derive(Clone, Copy)]
pub enum Failure {
    Connect,
    Handshake,
    Closed,
    Bind,
    /// The channel doesn't exist: trying again won't find it.
    NotFound,
}

thread_local! {
    static FAILURES: std::cell::RefCell<std::collections::VecDeque<(String, Failure, i64)>> = const { std::cell::RefCell::new(std::collections::VecDeque::new()) };
}

pub fn record_failure(key: &str, reason: Failure) {
    if key.is_empty() || key.len() > 256 {
        return;
    }
    FAILURES.with_borrow_mut(|items| {
        items.retain(|(id, _, _)| id != key);
        if items.len() == 64 {
            items.pop_front();
        }
        items.push_back((key.to_owned(), reason, crate::fmt::now_secs() as i64));
    });
    crate::host::changed();
}

/// Forget a connection's failure; the window is told only when there was one.
pub fn clear_failure(key: &str) {
    let cleared = FAILURES.with_borrow_mut(|items| {
        let before = items.len();
        items.retain(|(id, _, _)| id != key);
        items.len() != before
    });
    if cleared {
        crate::host::changed();
    }
}

/// What a connection that isn't up needs, when it failed.
fn outlook(config: &crate::Config, connection: &Connection) -> Option<Outlook> {
    if connection.up || connection.standby {
        return None;
    }
    let reason = FAILURES.with_borrow(|items| {
        let found = items.iter().find(|(id, _, _)| *id == connection.key);
        found.map(|(_, reason, _)| *reason)
    })?;
    Some(super::recover::outlook(config, &connection.key, reason))
}

/// Whether the connection `key`, which isn't up, is being tried again and needs nobody.
pub(super) fn passing(config: &crate::Config, key: &str) -> bool {
    FAILURES
        .with_borrow(|items| items.iter().find(|(id, _, _)| id == key).map(|(_, reason, _)| *reason))
        .is_some_and(|reason| super::recover::outlook(config, key, reason) == Outlook::Passing)
}

pub fn failure(key: &str) -> Option<Value> {
    FAILURES.with_borrow(|items| {
        items.iter().find(|(id, _, _)| id == key).map(|(_, reason, when)| {
            let kind = match reason {
                Failure::Connect => "connect",
                Failure::Handshake => "handshake",
                Failure::Closed => "closed",
                Failure::Bind => "bind",
                Failure::NotFound => "not_found",
            };
            let reason = tr(match reason {
                Failure::Connect => "conns.failure.connect",
                Failure::Handshake => "conns.failure.handshake",
                Failure::Closed => "conns.failure.closed",
                Failure::Bind => "conns.failure.bind",
                Failure::NotFound => "conns.failure.not_found",
            });
            let time = crate::fmt::shown_clock(*when);
            json!({"kind": kind, "reason": reason, "at": when, "text": trf("conns.failure.at", &[("reason", reason), ("time", &time)])})
        })
    })
}

struct Connection {
    name: String,
    brand: &'static str,
    up: bool,
    standby: bool,
    /// The page with its settings.
    page: &'static str,
    /// What `connections` `retry` takes to try it again.
    key: String,
}

/// Every connection that is set up, with whether it is up or standing by.
fn list(engine: &Rc<Engine>) -> Vec<Connection> {
    let config = engine.config();
    let mut out = Vec::new();
    let platforms = [
        (
            "Twitch",
            "twitch",
            config.twitch.broadcaster.is_some() || !config.twitch.channel.trim().is_empty(),
            engine.twitch_connected(),
            false,
        ),
        (
            "YouTube",
            "youtube",
            config.youtube.broadcaster.is_some()
                || !config.youtube.channel_id.trim().is_empty()
                || !config.youtube.video_id.trim().is_empty(),
            engine.youtube_connected(),
            engine.youtube_standby(),
        ),
        (
            "Kick",
            "kick",
            config.kick.broadcaster.is_some() || !config.kick.channel.trim().is_empty(),
            engine.kick_connected(),
            false,
        ),
        (
            "TikTok",
            "tiktok",
            crate::tiktok_bridge::set_up(&config) || !config.tiktok.channel.trim().is_empty(),
            engine.tiktok_connected(),
            engine.tiktok_standby(),
        ),
    ];
    for (name, brand, set_up, up, standby) in platforms {
        if set_up {
            out.push(Connection {
                name: name.into(),
                brand,
                up,
                standby,
                page: "Accounts",
                key: brand.into(),
            });
        }
    }
    if config.pear.set_up() {
        out.push(Connection {
            name: "Pear Desktop".into(),
            brand: "peardesktop",
            up: engine.pear.connected(),
            standby: false,
            page: "Integrations",
            key: "pear".into(),
        });
    }
    let named =
        |item: &crate::model::Obj, key: &str| item.get(key).and_then(Value::as_str).unwrap_or_default().to_owned();
    for item in &config.obs.connections {
        let id = named(item, "id");
        out.push(Connection {
            name: format!("OBS: {}", named(item, "name")),
            brand: "obsstudio",
            up: engine.obs_connected(Some(&id)),
            standby: false,
            page: "Stream Apps",
            key: format!("obs:{id}"),
        });
    }
    for item in &config.slobs.connections {
        let id = named(item, "id");
        out.push(Connection {
            name: format!("Streamlabs Desktop: {}", named(item, "name")),
            brand: "streamlabs",
            up: engine.slobs_up(&id),
            standby: false,
            page: "Stream Apps",
            key: format!("slobs:{id}"),
        });
    }
    let donations = &config.donations;
    let live = engine.donations.borrow();
    for (provider, up) in [
        (
            crate::donations::auth::Provider::StreamElements,
            live.streamelements.get(),
        ),
        (crate::donations::auth::Provider::Streamlabs, live.streamlabs.get()),
    ] {
        // A provider disconnected by hand isn't one that should be connected.
        if donations.wants(provider) {
            out.push(Connection {
                name: provider.name().into(),
                brand: provider.slug(),
                up,
                standby: false,
                page: "Integrations",
                key: provider.slug().into(),
            });
        }
    }
    out.retain(|connection| {
        let id = connection.key.split(':').next().unwrap_or_default();
        super::modules::on(&config, id)
    });
    out
}

/// "3 of 5 connected" (plus the standby count, or a locked keyring) with the health it deserves.
pub fn summary(engine: &Rc<Engine>) -> Value {
    let active_errors = crate::error::active_list();
    if crate::secrets::is_locked() {
        return json!({"health": "locked", "text": tr("conns.keyring_locked"), "up": 0, "total": 0, "connections": [], "activeErrors": active_errors});
    }
    let connections = list(engine);
    let up = connections.iter().filter(|connection| connection.up).count();
    let standby = connections
        .iter()
        .filter(|connection| !connection.up && connection.standby)
        .count();
    let total = connections.len();
    let config = engine.config();
    let outlooks: Vec<Option<Outlook>> = connections.iter().map(|c| outlook(&config, c)).collect();
    drop(config);
    let with = |wanted: Outlook| {
        let mut names = connections
            .iter()
            .zip(&outlooks)
            .filter(|(_, found)| **found == Some(wanted));
        (names.next().map(|(c, _)| c.name.as_str()), names.count() + 1)
    };
    // One that needs a person comes first, by name. Then the ones being tried again. Then the count.
    let (needs, passing) = (with(Outlook::NeedsYou), with(Outlook::Passing));
    let said = |one: &'static str, many: &'static str, (name, count): (Option<&str>, usize)| {
        name.map(|name| match count {
            1 => trf(one, &[("name", name)]),
            _ => trf(many, &[("count", &count.to_string())]),
        })
    };
    let needs = said("conns.needs_you", "conns.need_you", needs).map(|text| ("attention", text));
    let passing = said("conns.reconnecting_one", "conns.reconnecting_many", passing).map(|text| ("busy", text));
    let (health, text) = if total == 0 {
        ("unset", tr("conns.nothing_set_up").to_owned())
    } else if let Some(said) = needs.or(passing) {
        said
    } else {
        let health = match (up, standby) {
            (0, 0) => "off",
            (up, standby) if up + standby == total && up > 0 => "up",
            (0, standby) if standby == total => "standby",
            _ => "attention",
        };
        let numbers = [
            ("up", up.to_string()),
            ("total", total.to_string()),
            ("standby", standby.to_string()),
        ];
        let numbers: Vec<(&str, &str)> = numbers.iter().map(|(key, value)| (*key, value.as_str())).collect();
        (
            health,
            trf(
                if standby > 0 {
                    "conns.summary_standby"
                } else {
                    "conns.summary"
                },
                &numbers,
            ),
        )
    };
    json!({"health": health, "text": text, "up": up, "total": total, "activeErrors": active_errors,
        "connections": connections.iter().zip(&outlooks).map(|(connection, outlook)| {
            // What it is doing, its health (the icon and colour), what hovering it explains, and what
            // its button does: a standby is connected and only waiting, so it checks; off connects.
            let (health, state, tip, button) = if connection.up {
                ("up", tr("conns.connected"), tr("conns.connected_tip"), "")
            } else if connection.standby {
                ("standby", tr("conns.standby"), tr("conns.standby_tip"), tr("conns.check"))
            } else {
                ("off", tr("conns.off"), tr("conns.off_tip"), tr("btn.connect"))
            };
            let failure = (!connection.up && !connection.standby).then(|| failure(&connection.key)).flatten();
            let passing = *outlook == Some(Outlook::Passing);
            let health = match (failure.is_some(), passing) {
                (true, true) => "busy",
                (true, false) => "attention",
                _ => health,
            };
            let reason = failure.as_ref().and_then(|f| f["text"].as_str()).unwrap_or(tip);
            // What went wrong stays one hover away while it is being tried again.
            let state = match failure.as_ref().and_then(|f| f["text"].as_str()) {
                Some(_) if passing => tr("conns.reconnecting"),
                Some(text) => text,
                None => state,
            };
            json!({"name": connection.name, "brand": connection.brand, "up": connection.up,
                "standby": connection.standby, "page": connection.page, "key": connection.key,
                "health": health, "state": state, "tip": reason, "failure": failure, "button": button})
        }).collect::<Vec<_>>()})
}

/// How things stand, in a line for the log: how long it has run, its memory, each connection and why one is down.
pub fn state(engine: &Rc<Engine>) -> String {
    let mut parts = vec![format!(
        "running for {}",
        crate::engine::chatlog::span(crate::crash::running_for())
    )];
    parts.extend(crate::crash::memory_mb().map(|mb| format!("{mb} MB")));
    let connections = if crate::secrets::is_locked() {
        parts.push("the keyring is locked".into());
        Vec::new()
    } else {
        list(engine)
    };
    parts.extend(connections.iter().map(|connection| {
        let state = if connection.up {
            "connected".to_owned()
        } else if connection.standby {
            "waiting".to_owned()
        } else {
            let failed = failure(&connection.key).map(|f| {
                let ago = crate::fmt::now_secs().saturating_sub(f["at"].as_u64().unwrap_or(0));
                let kind = f["kind"].as_str().unwrap_or_default();
                format!(" ({kind}, {} ago)", crate::engine::chatlog::span(ago))
            });
            format!("not connected{}", failed.unwrap_or_default())
        };
        format!("{} {state}", connection.name)
    }));
    parts.join(", ")
}

/// Puts how things stand in the log: soon after something failed, and now and then while there is anything to log.
/// Asked for by the lines themselves, so an idle Streamerz does nothing for it.
pub fn note(level: crate::Level) {
    use std::sync::atomic::{AtomicU64, Ordering};
    const AFTER_FAILURE: u64 = 60;
    const OTHERWISE: u64 = 600;
    static LAST: AtomicU64 = AtomicU64::new(0);
    let now = crate::crash::running_for();
    let last = LAST.load(Ordering::Relaxed);
    let every = if level >= crate::Level::Error {
        AFTER_FAILURE
    } else {
        OTHERWISE
    };
    // The first minute is still connecting: its failures are told after it.
    if now < last + every || now < AFTER_FAILURE || LAST.swap(now, Ordering::Relaxed) != last {
        return;
    }
    if let Some(engine) = crate::engine::commands() {
        let _ = engine.send(Box::new(|engine| {
            crate::debug(format!("How things stand: {}", state(engine)));
        }));
    }
}

/// What this run starts with, for the log: enough to try the same elsewhere.
pub fn start(engine: &Rc<Engine>) {
    let config = engine.config();
    let on = config.actions.actions.iter().filter(|action| action.enabled).count();
    let parts = [
        format!("Streamerz {}", crate::brand::VERSION),
        crate::crash::system(),
        format!("language {}", crate::i18n::active()),
        format!("{on} of {} actions on", config.actions.actions.len()),
        format!("{} commands", config.commands.len()),
    ];
    crate::say(format!("Started: {}", parts.join(", ")));
}

/// Write the settings now instead of when the debounce fires.
pub fn save(engine: &Rc<Engine>) -> Result<Value, String> {
    crate::save(&engine.config()).map_err(|error| trf("ui.cant_save", &[("error", &error.to_string())]))?;
    Ok(json!({"saved": true, "text": tr("ui.saved")}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failure_history_is_bounded_and_contains_only_fixed_reasons() {
        FAILURES.with_borrow_mut(|items| items.clear());
        for n in 0..70 {
            record_failure(&format!("test:{n}"), Failure::Connect);
        }
        assert!(failure("test:0").is_none());
        let last = failure("test:69").unwrap();
        assert_eq!(last["reason"], tr("conns.failure.connect"));
        assert!(last["at"].is_i64());
        assert_eq!(FAILURES.with_borrow(|items| items.len()), 64);
        clear_failure("test:69");
        assert!(failure("test:69").is_none());
        FAILURES.with_borrow_mut(|items| items.clear());
    }

    #[test]
    fn clearing_a_failure_tells_the_window_only_when_there_was_one() {
        FAILURES.with_borrow_mut(|items| items.clear());
        record_failure("obs:a", Failure::Closed);
        let before = crate::host::CHANGES.get();
        clear_failure("obs:a");
        assert!(failure("obs:a").is_none());
        assert_eq!(crate::host::CHANGES.get(), before + 1);
        clear_failure("obs:a");
        clear_failure("obs:never");
        assert_eq!(crate::host::CHANGES.get(), before + 1);
    }

    #[test]
    fn nothing_set_up_says_so_and_saving_succeeds() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(json!({"actions": []}));
            let status = summary(&engine);
            assert_eq!(status["total"], 0);
            assert_eq!(status["health"], "unset");
            assert_eq!(status["text"], tr("conns.nothing_set_up"));
            engine.change(|config| config.twitch.channel = "channel".into());
            assert_eq!(summary(&engine)["total"], 1);
            engine.change(|config| config.twitch.channel.clear());
            engine.change(|config| {
                config
                    .obs
                    .connections
                    .push(json!({"id":"o","name":"Main"}).as_object().unwrap().clone());
            });
            let status = summary(&engine);
            assert_eq!(status["total"], 1);
            assert_eq!(status["up"], 0);
            assert_eq!(status["connections"][0]["name"], "OBS: Main");
        });
    }

    #[test]
    fn a_passing_loss_is_reconnecting_and_only_a_lasting_one_needs_the_person() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            FAILURES.with_borrow_mut(|items| items.clear());
            let engine = crate::engine::tests::engine(json!({"actions": []}));
            engine.change(|config| {
                config.twitch.channel = "channel".into();
                config.kick.channel = "channel".into();
            });
            record_failure("twitch", Failure::Closed);
            let status = summary(&engine);
            assert_eq!(status["health"], "busy");
            assert_eq!(status["text"], trf("conns.reconnecting_one", &[("name", "Twitch")]));
            assert_eq!(status["connections"][0]["state"], tr("conns.reconnecting"));
            assert_eq!(status["connections"][0]["health"], "busy");
            record_failure("kick", Failure::Connect);
            assert_eq!(
                summary(&engine)["text"],
                trf("conns.reconnecting_many", &[("count", "2")])
            );
            // One that trying again can't fix is named first.
            record_failure("kick", Failure::Handshake);
            let status = summary(&engine);
            assert_eq!(status["health"], "attention");
            assert_eq!(status["text"], trf("conns.needs_you", &[("name", "Kick")]));
            assert_eq!(status["connections"][1]["health"], "attention");
            FAILURES.with_borrow_mut(|items| items.clear());
        });
    }

    #[test]
    fn youtube_video_only_reader_appears_in_status_summary() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(json!({"actions": []}));
            engine.change(|config| config.youtube.video_id = "dQw4w9WgXcQ".into());
            let off = summary(&engine);
            assert_eq!(off["total"], 1);
            assert_eq!(off["up"], 0);
            assert_eq!(off["health"], "off");
            assert_eq!(off["connections"][0]["key"], "youtube");

            let (handle, _rx) = crate::youtube::YouTubeHandle::detached();
            engine.set_youtube(handle);
            let live = summary(&engine);
            assert_eq!(live["total"], 1);
            assert_eq!(live["up"], 1);
            assert_eq!(live["health"], "up");
            assert_eq!(live["connections"][0]["key"], "youtube");
            assert_eq!(live["connections"][0]["up"], true);
        });
    }
}

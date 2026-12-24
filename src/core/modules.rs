//! What this person uses: each platform, stream app and service can be off. One that is off opens
//! nothing, runs nothing and is out of the way in the window. Its settings and the actions that use it
//! stay as they are for when it is on again.
//!
//! `Config::modules_off` holds the ones turned off, so a profile from before this keeps everything on.

use crate::{
    automation::requirements::{of, Kind, Need, Service},
    engine::Engine,
    i18n::{tr, trf},
    Config,
};
use serde_json::{json, Value};
use std::rc::Rc;

/// The services as Settings lists them, under the page each is set up on.
const GROUPS: &[(&str, &[Service])] = &[
    (
        "nav.page.accounts",
        &[Service::Twitch, Service::YouTube, Service::Kick, Service::TikTok],
    ),
    ("nav.page.stream_apps", &[Service::Obs, Service::Slobs]),
    (
        "nav.page.integrations",
        &[
            Service::Spotify,
            Service::Pear,
            Service::Streamlabs,
            Service::StreamElements,
            Service::DonorDrive,
            Service::Kofi,
            Service::Patreon,
        ],
    ),
];

/// The ones Quick Configure asks about first. They are off in a new profile until then.
pub const ASKED: [Service; 5] = [
    Service::Twitch,
    Service::YouTube,
    Service::Kick,
    Service::TikTok,
    Service::Obs,
];

pub fn all() -> impl Iterator<Item = Service> {
    GROUPS.iter().flat_map(|(_, services)| services.iter().copied())
}

fn find(id: &str) -> Option<Service> {
    all().find(|service| service.id() == id)
}

/// Whether the service `id` is on. An id that isn't one (a page of its own) always is.
pub fn on(config: &Config, id: &str) -> bool {
    !config.modules_off.iter().any(|off| off == id)
}

/// Refuses, saying why, while the service `id` is off: asked before anything is sent for it.
pub fn require(engine: &Engine, id: &str) -> Result<(), String> {
    if engine.uses(id) {
        return Ok(());
    }
    let name = find(id).map_or("This service", Service::title);
    Err(trf("modules.is_off", &[("name", name)]))
}

/// The chat platforms that are on, in the usual order.
pub fn platforms(config: &Config) -> Vec<&'static str> {
    crate::engine::chatlog::PLATFORMS
        .into_iter()
        .filter(|platform| on(config, platform))
        .collect()
}

/// The service that is off and that a trigger or sub-action can't work without.
pub fn missing(config: &Config, kind: Kind, code: u32) -> Option<Service> {
    if config.modules_off.is_empty() {
        return None;
    }
    of(kind, code).into_iter().find_map(|need| {
        let service = match need {
            Need::Service(service, _) => service,
            _ => Service::Twitch,
        };
        (!on(config, service.id())).then_some(service)
    })
}

/// Why a step or trigger does nothing while its service is off.
pub fn why(service: Service, kind: Kind) -> String {
    let key = match kind {
        Kind::Trigger => "modules.trigger_off",
        Kind::SubAction => "modules.step_off",
    };
    trf(key, &[("name", service.title())])
}

/// The enabled actions with a trigger or a step that needs `service`.
pub fn used_by(config: &Config, service: Service) -> Vec<String> {
    fn needs(kind: Kind, item: &crate::model::Obj, service: Service) -> bool {
        let code = item.get("type").and_then(Value::as_u64).unwrap_or(0) as u32;
        let direct = of(kind, code)
            .iter()
            .any(|need| matches!(need, Need::Service(needed, _) if *needed == service));
        direct
            || item
                .get("subActions")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_object)
                .any(|step| needs(Kind::SubAction, step, service))
    }
    config
        .actions
        .actions
        .iter()
        .filter(|action| action.enabled)
        .filter(|action| {
            action.triggers.iter().any(|item| needs(Kind::Trigger, item, service))
                || action
                    .sub_actions
                    .iter()
                    .any(|item| needs(Kind::SubAction, item, service))
        })
        .map(|action| action.name.clone())
        .collect()
}

fn active(engine: &Rc<Engine>, service: Service) -> bool {
    match service {
        Service::Twitch => engine.twitch_connected(),
        Service::YouTube => engine.youtube_connected() || engine.youtube_standby(),
        Service::Kick => engine.kick_connected(),
        Service::TikTok => engine.tiktok_connected() || engine.tiktok_standby(),
        Service::Obs => engine.obs_connected(None),
        Service::Slobs => {
            let config = engine.config();
            let mut ids = config
                .slobs
                .connections
                .iter()
                .filter_map(|item| item.get("id")?.as_str());
            ids.any(|id| engine.slobs_up(id))
        }
        Service::Spotify => engine.spotify_local_running(),
        Service::Pear => engine.pear.connected(),
        Service::StreamElements => engine.donations.borrow().streamelements.get(),
        Service::Streamlabs => engine.donations.borrow().streamlabs.get(),
        // These send to Streamerz: nothing is kept open for them.
        Service::Kofi | Service::Patreon | Service::DonorDrive | Service::Agent => false,
    }
}

/// Turns a service on or off. Off, it is disconnected at once. On, what connects by itself at start does.
pub fn set(engine: &Rc<Engine>, id: &str, turn_on: bool) -> Result<(), String> {
    let service = find(id).ok_or_else(|| format!("there is no module {id}"))?;
    if on(&engine.config(), id) == turn_on {
        return Ok(());
    }
    let save = || {
        engine.change(|config| {
            config.modules_off.retain(|off| off != id);
            if !turn_on {
                config.modules_off.push(id.to_owned());
            }
        });
    };
    if turn_on {
        save();
        engine.auto_connect();
    } else {
        // Its connection is told to end while it can still be reached. Off, nothing reaches it.
        stop(engine, service);
        save();
        engine.donations_sync();
        engine.slobs_sync(false);
    }
    crate::host::changed();
    Ok(())
}

fn stop(engine: &Rc<Engine>, service: Service) {
    match service {
        Service::Twitch | Service::YouTube | Service::Kick | Service::TikTok => {
            super::accounts::leave(engine, service.id());
            if service == Service::TikTok {
                engine.tiktok_bridge.restart();
            }
        }
        Service::Obs => {
            if let Some(obs) = engine.obs() {
                obs.disconnect(None);
            }
        }
        Service::Spotify => engine.spotify_local_stop(),
        Service::Pear => crate::pear::turn_off(engine),
        Service::Streamlabs | Service::StreamElements => super::integrations::leave(service.id()),
        // Followed from the settings (`set`), or nothing is kept open for them.
        Service::Slobs | Service::Kofi | Service::Patreon | Service::DonorDrive | Service::Agent => {}
    }
}

/// Each module: on or off, connected or not, and the actions that use it.
pub fn model(engine: &Rc<Engine>) -> Vec<Value> {
    let config = engine.config();
    all()
        .map(|service| {
            json!({"id": service.id(), "name": service.title(), "on": on(&config, service.id()),
                "connected": active(engine, service), "actions": used_by(&config, service)})
        })
        .collect()
}

/// Settings' switches: one section, a row for each service.
pub fn section(engine: &Rc<Engine>) -> Value {
    let config = engine.config();
    let mut rows = vec![json!({"key": "modules", "label": "", "about": tr("modules.about")})];
    for (page, services) in GROUPS {
        for service in *services {
            rows.push(
                json!({"key": format!("module.{}", service.id()), "label": service.title(),
                "about": tr(page), "control": {"type": "switch", "value": on(&config, service.id())}}),
            );
        }
    }
    json!({"title": tr("modules.title"), "icon": "sliders-horizontal", "rows": rows})
}

/// What turning a service off does, asked first when it is connected or something uses it.
async fn confirm_off(engine: &Rc<Engine>, service: Service) -> bool {
    let actions = used_by(&engine.config(), service);
    let connected = active(engine, service);
    if actions.is_empty() && !connected {
        return true;
    }
    let name = service.title();
    let mut text = trf(
        if connected {
            "modules.off.active"
        } else {
            "modules.off.idle"
        },
        &[("name", name)],
    );
    let mut groups = Vec::new();
    if !actions.is_empty() {
        text = format!("{text} {}", trf("modules.off.steps", &[("name", name)]));
        let rows: Vec<Value> = actions
            .iter()
            .map(|action| json!({"label": action, "health": "off"}))
            .collect();
        groups.push(json!({"title": tr("modules.off.actions"), "rows": rows}));
    }
    let (_, answer) = super::prompts::report_private(super::prompts::Report {
        title: trf("modules.off.title", &[("name", name)]),
        text,
        groups,
        yes: tr("modules.off.yes").into(),
        blocked: false,
    });
    answer.await.unwrap_or(false)
}

/// The switch in Settings (`module.<id>`).
pub fn switch(engine: &Rc<Engine>, key: &str, turn_on: bool) -> Result<(), String> {
    let id = key.strip_prefix("module.").unwrap_or(key);
    let service = find(id).ok_or_else(|| format!("there is no module {id}"))?;
    if turn_on {
        return set(engine, id, true);
    }
    let engine = engine.clone();
    super::prompts::spawn(async move {
        if confirm_off(&engine, service).await {
            let _ = set(&engine, service.id(), false);
        } else {
            // The switch goes back to how it is.
            crate::host::changed();
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::tests::{action, engine, log, run};

    /// The Twitch step the tests use (it needs the broadcaster's login).
    const TWITCH_STEP: u64 = 19;

    fn mixed() -> Rc<Engine> {
        engine(json!({"actions": [
            action("a", "Mixed", json!([{"type": TWITCH_STEP, "enabled": true}, log("T after")])),
            action("b", "Plain", json!([log("T plain")])),
        ]}))
    }

    #[test]
    fn everything_is_on_until_it_is_turned_off() {
        let config = Config::default();
        assert!(all().all(|service| on(&config, service.id())));
        assert_eq!(platforms(&config).len(), 4);
        assert!(missing(&config, Kind::SubAction, TWITCH_STEP as u32).is_none());
        let written = serde_json::to_value(&config).unwrap();
        assert!(
            written.get("modules_off").is_none(),
            "nothing is saved for a profile that uses all"
        );
    }

    #[test]
    fn a_kick_moderator_opens_nothing_for_the_rest() {
        run(async {
            let engine = engine(json!({"actions": []}));
            engine.change(|config| {
                config.twitch.channel = "streamer".into();
                config.youtube.channel_id = "UC1234567890123456789012".into();
                config.tiktok.channel = "streamer".into();
            });
            for service in all().filter(|service| *service != Service::Kick) {
                set(&engine, service.id(), false).unwrap();
            }
            assert_eq!(platforms(&engine.config()), ["kick"]);
            engine.auto_connect();
            assert!(engine.twitch().is_none(), "Twitch never starts");
            assert!(engine.youtube().is_none(), "YouTube never starts");
            assert!(engine.tiktok().is_none(), "TikTok never starts");
            assert_eq!(engine.config().twitch.channel, "streamer", "its settings stay");
            let status = super::super::status::summary(&engine);
            assert_eq!(status["total"], 0, "{status}");
            assert!(super::super::integrations::cards(&engine).is_empty());
            assert!(set(&engine, "nowhere", true).is_err());
        });
    }

    #[test]
    fn nothing_asked_directly_reaches_a_service_that_is_off() {
        run(async {
            let engine = engine(json!({"actions": []}));
            engine.change(|config| {
                config.obs.connections.push(
                    json!({"id": "o", "name": "Main", "host": "127.0.0.1", "port": 1})
                        .as_object()
                        .unwrap()
                        .clone(),
                );
                config.spotify.client_id = "app".into();
            });
            let (kick, _commands) = crate::kick::KickHandle::detached();
            engine.set_kick(kick);
            assert!(engine.kick().is_some());
            for service in all() {
                set(&engine, service.id(), false).unwrap();
            }
            assert!(engine.kick().is_none(), "one already running can't be reached");
            let off = |service: Service| trf("modules.is_off", &[("name", service.title())]);
            use crate::servers::{obs_request, search_request, spotify_request};
            let request = json!({"requestType": "GetVersion"});
            assert_eq!(obs_request(&engine, &request).await, Err(off(Service::Obs)));
            assert!(engine.obs().is_none(), "asking starts nothing");
            for platform in ["twitch", "kick", "youtube", "tiktok"] {
                let service = find(platform).unwrap();
                let found = search_request(&engine, &json!({"platform": platform, "query": "someone"})).await;
                assert_eq!(found, Err(off(service)));
                for what in ["login", "bot_login", "connect", "channel"] {
                    let done = super::super::accounts::act(&engine, "accounts", &format!("{platform}.{what}"), "");
                    assert_eq!(done, Err(off(service)), "{platform}.{what}");
                }
            }
            let local = json!({"request": "StreamerzSpotifyLocal"});
            assert_eq!(spotify_request(&engine, &local).await, Err(off(Service::Spotify)));
            for (domain, action, service) in [
                ("spotify", "connect", Service::Spotify),
                ("spotify", "check_local", Service::Spotify),
                ("integrations", "pear.connect", Service::Pear),
                ("integrations", "streamlabs.sign_in", Service::Streamlabs),
                ("integrations", "streamelements.sign_in", Service::StreamElements),
            ] {
                let done = super::super::sections::act(&engine, domain, action);
                assert_eq!(done, Err(off(service)), "{action}");
            }
        });
    }

    #[test]
    fn turning_pear_off_and_on_keeps_it_set_to_connect() {
        run(async {
            let engine = engine(json!({"actions": []}));
            engine.change(|config| config.pear.enabled = true);
            set(&engine, "pear", false).unwrap();
            assert!(engine.config().pear.enabled, "only a Disconnect changes it");
            assert!(crate::pear::client(&engine).is_err());
        });
    }

    #[test]
    fn a_step_that_needs_an_off_service_says_so_and_the_rest_runs() {
        let lines = run(async {
            let engine = mixed();
            set(&engine, "twitch", false).unwrap();
            let step = json!({"type": TWITCH_STEP}).as_object().unwrap().clone();
            let (_, outcome) = engine.execute_one(TWITCH_STEP, step).await;
            assert_eq!(outcome.errors, 1);
            assert_eq!(outcome.error, Some(why(Service::Twitch, Kind::SubAction)));
            let (_, outcome) = engine
                .execute_one(1020, log("T still runs").as_object().unwrap().clone())
                .await;
            assert_eq!(outcome.errors, 0);
        });
        assert_eq!(lines, ["T still runs"]);
    }

    #[test]
    fn turning_off_what_is_used_asks_first_and_keeps_the_actions() {
        run(async {
            let engine = mixed();
            assert_eq!(used_by(&engine.config(), Service::Twitch), ["Mixed"]);
            let asked = super::super::prompts::list().len();
            switch(&engine, "module.twitch", false).unwrap();
            tokio::task::yield_now().await;
            let prompts = super::super::prompts::list();
            assert_eq!(prompts.len(), asked + 1);
            assert!(on(&engine.config(), "twitch"), "it stays on until the answer");
            super::super::prompts::answer(prompts.last().unwrap().id, json!(true)).unwrap();
            for _ in 0..4 {
                tokio::task::yield_now().await;
            }
            assert!(!on(&engine.config(), "twitch"));
            assert_eq!(engine.config().actions.actions.len(), 2);
            // One nothing uses goes off at once, and either comes back without a question.
            switch(&engine, "module.kick", false).unwrap();
            tokio::task::yield_now().await;
            assert!(!on(&engine.config(), "kick"));
            switch(&engine, "module.twitch", true).unwrap();
            assert!(on(&engine.config(), "twitch"));
            assert!(switch(&engine, "module.nowhere", true).is_err());
        });
    }
}

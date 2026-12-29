//! Pages made of sections of labelled rows: Settings, Notifications, Integrations and the legacy
//! Donations domain.
//!
//! A row has a label and an explanation, then optionally a status line and one control: a switch, a
//! choice (stored as its index), text, or buttons. Frontends draw them; `set` and `act` change things,
//! so MCP and any other frontend reach exactly the same behaviour.

use crate::{
    engine::Engine,
    host::Theme,
    i18n::{self, tr, trf},
};
use serde_json::{json, Value};
use std::rc::Rc;
use std::sync::OnceLock;

// The renderer loads its language at startup, while core labels can refresh immediately.
static STARTUP_LOCALE: OnceLock<String> = OnceLock::new();

pub const DOMAINS: &[&str] = &[
    "settings",
    "addons",
    "faces",
    "notifications",
    "donations",
    "integrations",
    "spotify",
    "chat_options",
    "floating_chat",
    "obs_companion",
];

pub fn supports(domain: &str) -> bool {
    DOMAINS.contains(&domain)
}

/// The date and time patterns offered ("" is the system's).
const DATES: [&str; 8] = [
    "",
    "dd/MM/yyyy",
    "MM/dd/yyyy",
    "yyyy-MM-dd",
    "dd.MM.yyyy",
    "dd/MM/yy",
    "MM/dd/yy",
    "d MMM yyyy",
];
const TIMES: [&str; 3] = ["", "HH:mm", "h:mm tt"];
const UPDATES: [crate::update::Updates; 3] = [
    crate::update::Updates::Ask,
    crate::update::Updates::Background,
    crate::update::Updates::Ignore,
];

pub(super) fn section(title: &str, icon: &str, rows: Vec<Value>) -> Value {
    json!({"title": title, "icon": icon, "rows": rows})
}
pub(super) fn row(key: &str, label: &str, about: &str, control: Value) -> Value {
    json!({"key": key, "label": label, "about": about, "control": control})
}
pub(super) fn switch(value: bool) -> Value {
    json!({"type": "switch", "value": value})
}
pub(super) fn choice(value: usize, options: Vec<String>) -> Value {
    json!({"type": "select", "value": value, "options": options})
}
pub(super) fn button(id: &str, label: &str, icon: &str) -> Value {
    json!({"type": "buttons", "buttons": [{"id": id, "label": label, "icon": icon}]})
}

pub fn read(engine: &Rc<Engine>, domain: &str) -> Result<Value, String> {
    let sections = match domain {
        "settings" => settings(engine),
        "addons" => super::addons::sections(engine),
        "faces" => super::face_page::sections(engine),
        "notifications" => notifications(engine),
        "floating_chat" => super::floating::options::sections(engine),
        "chat_options" => super::chat::options(engine),
        "donations" => donations(engine),
        "integrations" => integrations(engine),
        "spotify" => spotify(engine),
        "obs_companion" => super::preflight::companion_sections(engine),
        _ => return Err(format!("no sections page for {domain}")),
    };
    let config = engine.config();
    let mut model = json!({"domain": domain, "sections": sections,
        "appearance": crate::host::appearance(&config)});
    if domain == "faces" {
        model["buttons"] = super::face_page::buttons();
    }
    if domain == "settings" {
        model["searchHint"] = tr("settings.search").into();
    }
    Ok(model)
}

fn notifications(engine: &Rc<Engine>) -> Vec<Value> {
    let current = engine.config().notifications;
    let item = |key: &str, label: &'static str, on: bool| row(key, tr(label), "", switch(on));
    vec![section(
        tr("notifications.title"),
        "bell",
        vec![
            json!({"about": tr("notifications.about")}),
            item("login", "notifications.login", current.login),
            item("updates", "notifications.updates", current.updates),
            item("streams", "notifications.streams", current.streams),
            item("automation", "notifications.automation", current.automation),
        ],
    )]
}

/// Streamerz's own version, and what it does about newer ones (add-ons follow it too).
pub(super) fn updates(config: &crate::Config) -> Value {
    let update_about = match (crate::update::install(), crate::update::found()) {
        // The system updates these; Check now says what's out.
        (crate::update::Install::Flatpak, _) => trf("settings.new_versions.flatpak", &[("version", &crate::version())]),
        (crate::update::Install::Package, _) => trf("settings.new_versions.package", &[("version", &crate::version())]),
        (_, Some(tag)) => trf("settings.new_versions.found", &[("version", &tag)]),
        (_, None) => trf("settings.new_versions.about", &[("version", &crate::version())]),
    };
    row(
        "updates",
        tr("settings.new_versions"),
        &update_about,
        json!({"type": "select", "value": UPDATES.iter().position(|mode| *mode == config.updates).unwrap_or(0),
            "options": [tr("settings.updates.ask"), tr("settings.updates.background"), tr("settings.updates.ignore")],
            "button": {"id": "check_now", "label": tr("settings.check_now"), "icon": "refresh-cw"}}),
    )
}

fn settings(engine: &Rc<Engine>) -> Vec<Value> {
    let config = engine.config();
    let startup_locale = STARTUP_LOCALE.get_or_init(|| config.locale.clone());
    let chosen = config
        .theme
        .unwrap_or(if config.dark { Theme::Dark } else { Theme::Light });
    let system = if crate::host::system_is_dark() {
        tr("settings.theme.dark")
    } else {
        tr("settings.theme.light")
    };
    let languages: Vec<(&str, &str)> = i18n::all().collect();
    let detected = languages
        .iter()
        .find(|language| language.0 == i18n::detect())
        .map_or("", |language| language.1);
    let mut language_names = vec![trf("settings.language.auto", &[("language", detected)])];
    language_names.extend(languages.iter().map(|language| language.1.to_owned()));
    let now = crate::fmt::now();
    let patterns = crate::fmt::locale_patterns();
    let example =
        |pattern: &str, fallback: &str| crate::fmt::date(&now, if pattern.is_empty() { fallback } else { pattern });
    let dates: Vec<String> = DATES
        .iter()
        .map(|pattern| match *pattern {
            "" => trf("settings.system_format", &[("example", &example("", &patterns.0))]),
            pattern => example(&pattern.replace('/', "'/'"), ""),
        })
        .collect();
    let times: Vec<String> = TIMES
        .iter()
        .map(|pattern| match *pattern {
            "" => trf("settings.system_format", &[("example", &example("", &patterns.1))]),
            pattern => example(pattern, ""),
        })
        .collect();
    let path = crate::config_path();
    let mut memory = switch(config.memory_saver);
    if config.memory_saver != crate::memory_saver() {
        memory["button"] = json!({"id": "restart", "label": tr("update.restart"), "icon": "rotate-cw", "tooltip": tr("settings.restart_required")});
    }
    let mut language = choice(
        languages
            .iter()
            .position(|language| language.0 == config.locale)
            .map_or(0, |index| index + 1),
        language_names,
    );
    if startup_locale != &config.locale {
        language["button"] = json!({"id": "restart", "label": tr("update.restart"), "icon": "rotate-cw", "tooltip": tr("settings.restart_required")});
    }
    let mut about = row(
        "about",
        &trf("settings.about.version", &[("version", crate::brand::VERSION)]),
        tr("settings.about.tagline"),
        button("open_github", tr("btn.open_github"), "external-link"),
    );
    about["logo"] = true.into();
    let mut first = vec![about, updates(&config), super::addons::settings_row()];
    // Quick Configure, found by searching Settings too.
    if config.workspace.is_automation() {
        let mut open = button("quick_configure", tr("setup.open"), "sliders-horizontal");
        open["buttons"][0]["go"] = super::setup::PAGE.into();
        first.push(row(
            "quick_configure",
            tr("nav.page.quick_configure"),
            tr("setup.settings_about"),
            open,
        ));
    }
    let mut blocks = vec![
        section(tr("settings.about"), "info", first),
        section(
            tr("settings.appearance"),
            "sun",
            vec![
                row(
                    "workspace",
                    tr("settings.workspace"),
                    tr("settings.workspace.about"),
                    choice(
                        usize::from(!config.workspace.is_automation()),
                        vec![
                            tr("settings.workspace.automation").into(),
                            tr("settings.workspace.moderation").into(),
                        ],
                    ),
                ),
                row(
                    "theme",
                    tr("settings.theme"),
                    tr("settings.theme.about"),
                    choice(
                        match chosen {
                            Theme::System => 0,
                            Theme::Dark => 1,
                            Theme::Light => 2,
                        },
                        vec![
                            trf("settings.theme.system", &[("theme", system)]),
                            tr("settings.theme.dark").into(),
                            tr("settings.theme.light").into(),
                        ],
                    ),
                ),
                row(
                    "desktop_colors",
                    tr("settings.desktop_colors"),
                    tr("settings.desktop_colors.about"),
                    switch(config.desktop_colors),
                ),
                row(
                    "language",
                    tr("settings.language"),
                    tr("settings.language.about"),
                    language,
                ),
                row(
                    "animations",
                    tr("settings.animations"),
                    tr("settings.animations.about"),
                    switch(config.animations),
                ),
                row(
                    "software_render",
                    tr("settings.software_render"),
                    &software_about(),
                    switch(config.software_render),
                ),
            ],
        ),
        section(
            tr("settings.memory"),
            "power",
            vec![row(
                "memory_saver",
                tr("settings.memory.saver"),
                &[
                    tr("settings.memory.saver.about"),
                    tr("settings.memory.effects"),
                    tr("settings.memory.first_words"),
                    tr("settings.memory.files"),
                ]
                .join("\n"),
                memory,
            )],
        ),
        namespace_sections(notifications(engine), "notification").remove(0),
        section(
            tr("settings.startup"),
            "power",
            vec![
                row(
                    "start_hidden",
                    tr("settings.start_hidden"),
                    tr("settings.start_hidden.about"),
                    switch(config.start_hidden),
                ),
                row(
                    "autostart",
                    tr("settings.autostart"),
                    if cfg!(windows) {
                        tr("settings.autostart.about_windows")
                    } else {
                        tr("settings.autostart.about_linux")
                    },
                    switch(config.autostart),
                ),
            ],
        ),
        section(
            tr("settings.datetime"),
            "calendar",
            vec![
                row(
                    "dates",
                    tr("settings.dates"),
                    tr("settings.dates.about"),
                    choice(
                        DATES
                            .iter()
                            .position(|pattern| *pattern == config.date_format)
                            .unwrap_or(0),
                        dates,
                    ),
                ),
                row(
                    "times",
                    tr("settings.times"),
                    tr("settings.times.about"),
                    choice(
                        TIMES
                            .iter()
                            .position(|pattern| *pattern == config.time_format)
                            .unwrap_or(0),
                        times,
                    ),
                ),
            ],
        ),
        section(
            tr("settings.log"),
            "scroll-text",
            vec![row(
                "debug_log",
                tr("settings.debug_log"),
                tr("settings.debug_log.about"),
                switch(config.debug_log),
            )],
        ),
        section(
            tr("settings.files"),
            "folder",
            vec![row(
                "files",
                tr("settings.files"),
                &path.display().to_string(),
                json!({"type": "buttons", "buttons": [
                    {"id": "open_file", "label": tr("btn.open_file"), "icon": "file-text"},
                    {"id": "copy_path", "label": tr("btn.copy_path"), "icon": "copy", "copy": path.display().to_string()},
                    {"id": "open_folder", "label": tr("btn.open_folder"), "icon": "folder-open"}]}),
            )],
        ),
        super::modules::section(engine),
        section(
            tr("settings.tools"),
            "plug",
            vec![row(
                "instance_name",
                tr("settings.instance_name"),
                tr("settings.instance_name.about"),
                json!({"type": "text", "value": config.instance_name}),
            )],
        ),
    ];
    // Reuse the full Chat options model instead of exposing a different subset in Settings.
    let chat = namespace_sections(super::chat::options(engine), "chat");
    blocks.splice(2..2, chat);
    blocks
}

/// What the switch does, and what draws the window now.
fn software_about() -> String {
    let about = tr("settings.software_render.about");
    match super::frontend::renderer() {
        Some((device, software)) => {
            let key = if software {
                "settings.software_render.software"
            } else {
                "settings.software_render.gpu"
            };
            format!("{about}\n{}", trf(key, &[("device", &device)]))
        }
        None => about.to_owned(),
    }
}

/// Reuse another settings domain inline, retaining stable keys within that domain.
fn namespace_sections(mut sections: Vec<Value>, namespace: &str) -> Vec<Value> {
    for section in &mut sections {
        for row in section["rows"].as_array_mut().into_iter().flatten() {
            if let Some(key) = row["key"].as_str() {
                row["key"] = format!("{namespace}.{key}").into();
            }
        }
    }
    sections
}

fn spotify_on(config: &crate::Config) -> bool {
    crate::spotify::state(&config.spotify).api_ready
}

fn integrations(engine: &Rc<Engine>) -> Vec<Value> {
    let on = spotify_on(&engine.config());
    let (health, text) = if on {
        ("up", tr("conns.connected"))
    } else {
        ("off", tr("conns.off"))
    };
    let mut block = section(
        tr("accounts.spotify.name"),
        "",
        vec![
            status(
                health,
                text,
                json!({"id": "configure", "label": tr("btn.configure"), "icon": "sliders-horizontal", "dialog": "spotify", "icon_only": on, "iconOnly": on, "keepLabel": !on}),
            ),
            json!({"about": tr("accounts.spotify.about")}),
        ],
    );
    block["brand"] = "spotify".into();
    block["inline"] = true.into();
    block["card"] = true.into();
    vec![
        section("", "", vec![json!({"about": tr("accounts.integrations.intro")})]),
        block,
        pear_card(engine),
    ]
}

fn pear_card(engine: &Rc<Engine>) -> Value {
    use crate::pear::State;
    let (health, text, action, label, icon) = match engine.pear.state() {
        State::Off => ("off", tr("conns.off"), "pear.connect", tr("btn.connect"), "plug"),
        State::Connected => (
            "up",
            tr("conns.connected"),
            "pear.disconnect",
            tr("btn.disconnect"),
            "unplug",
        ),
        State::Waiting => ("standby", tr("pear.waiting"), "pear.cancel", tr("dialogs.cancel"), "x"),
        State::Connecting | State::Reconnecting => (
            "standby",
            tr("pear.connecting"),
            "pear.disconnect",
            tr("btn.disconnect"),
            "unplug",
        ),
        State::Attention(_) => ("down", tr("pear.failed"), "pear.connect", tr("btn.connect"), "plug"),
    };
    let about = match engine.pear.state() {
        State::Attention(p) => tr(p.key()),
        _ => tr("pear.about"),
    };
    let mut block = section(
        "Pear Desktop",
        "",
        vec![
            json!({"status":{"health":health,"text":text},"control":{"type":"buttons","buttons":[
                {"id":action,"label":label,"icon":icon,"keepLabel":true},
                {"id":"pear.configure","label":tr("btn.configure"),"icon":"sliders-horizontal","form":"integration_pear","iconOnly":true}
            ]}}),
            json!({"about":about}),
        ],
    );
    block["brand"] = "peardesktop".into();
    block["inline"] = true.into();
    block["card"] = true.into();
    block
}

fn spotify(engine: &Rc<Engine>) -> Vec<Value> {
    let config = engine.config();
    let on = spotify_on(&config);
    let (health, text) = if on {
        ("up", tr("conns.connected"))
    } else {
        ("off", tr("conns.off"))
    };
    let enabled = |button: Value, yes: bool| {
        let mut button = button;
        button["enabled"] = yes.into();
        button
    };
    vec![section(
        tr("accounts.spotify.setup"),
        "",
        vec![
            json!({"about": tr("accounts.spotify.help")}),
            row(
                "client_id",
                tr("accounts.spotify.client_id"),
                "",
                json!({"type": "text", "value": config.spotify.client_id}),
            ),
            json!({"control": {"type": "buttons", "buttons": [
                {"id": "open_dashboard", "label": tr("accounts.spotify.dashboard"), "icon": "external-link"},
                {"id": "copy_redirect", "label": tr("btn.copy_redirect_url"), "icon": "copy", "copy": crate::spotify::REDIRECT}]}}),
            json!({"status": {"health": health, "text": text}, "control": {"type": "buttons", "buttons": [
                enabled(json!({"id": "connect", "label": tr("btn.connect"), "icon": "plug"}), !on),
                enabled(json!({"id": "disconnect", "label": tr("btn.disconnect"), "icon": "unplug"}), on)]}}),
            row(
                "local_monitor",
                tr("spotify.local_monitor"),
                "",
                switch(config.spotify.local_monitor),
            ),
            json!({"about": tr("spotify.limited_hint")}),
            json!({"control": {"type": "buttons", "buttons": [{"id": "check_local", "label": tr("spotify.local_check"), "icon": "search"}]}}),
        ],
    )]
}

fn status(health: &str, text: &str, button: Value) -> Value {
    json!({"status": {"health": health, "text": text}, "control": {"type": "buttons", "buttons": [button]}})
}

fn donations(engine: &Rc<Engine>) -> Vec<Value> {
    let config = engine.config();
    let donations = &config.donations;
    let runtime = {
        let live = engine.donations.borrow();
        (live.streamelements.get(), live.streamlabs.get())
    };
    let token_status = |token: &str, connected: bool| {
        if token.trim().is_empty() {
            ("off", tr("lists.donations.off_no_token"))
        } else if connected {
            ("up", tr("lists.donations.connected"))
        } else {
            ("down", tr("lists.donations.not_connected"))
        }
    };
    let edit = |kind: &str, name: &str, configured: bool| json!({"id": "edit", "label": tr(if configured { "btn.edit" } else { "btn.configure" }), "icon": if configured { "pencil" } else { "sliders-horizontal" }, "form": kind, "name": name, "icon_only": configured, "iconOnly": configured, "keepLabel": !configured});
    let (se_health, se_text) = token_status(&donations.streamelements_token, runtime.0);
    let (sl_health, sl_text) = token_status(&donations.streamlabs_token, runtime.1);
    let (drive_health, drive_text) = match (
        donations.donordrive_instance.trim(),
        donations.donordrive_participant_id.trim(),
    ) {
        ("", _) | (_, "") => ("off", tr("lists.donations.status_off").to_owned()),
        (site, id) => (
            "standby",
            trf("lists.donations.donordrive_status", &[("id", id), ("site", site)]),
        ),
    };
    let block = |title: &str, brand: &str, guide: &str, status_row: Value| {
        let mut block = section(title, "", vec![status_row, json!({"about": guide})]);
        block["brand"] = brand.into();
        block["inline"] = true.into();
        block["card"] = true.into();
        block
    };
    vec![
        block(
            "StreamElements",
            "streamelements",
            tr("lists.donations.streamelements_guide"),
            status(
                se_health,
                se_text,
                edit(
                    "donations_streamelements",
                    "StreamElements",
                    !donations.streamelements_token.trim().is_empty(),
                ),
            ),
        ),
        block(
            "Streamlabs",
            "streamlabs",
            tr("lists.donations.streamlabs_guide"),
            status(
                sl_health,
                sl_text,
                edit(
                    "donations_streamlabs",
                    "Streamlabs",
                    !donations.streamlabs_token.trim().is_empty(),
                ),
            ),
        ),
        block(
            "DonorDrive",
            "donordrive",
            tr("lists.donations.donordrive_guide"),
            status(
                drive_health,
                &drive_text,
                edit(
                    "donations_donordrive",
                    "DonorDrive",
                    !donations.donordrive_instance.trim().is_empty()
                        && !donations.donordrive_participant_id.trim().is_empty(),
                ),
            ),
        ),
    ]
}

/// The MCP page's connection fields (address, port, route) plus listener and password status.
pub fn mcp_connection(config: &crate::Config, about: &str) -> Value {
    let field = |key: &str, label: &str, value: String| {
        row(key, label, "", json!({"type": "text", "value": value, "commit": true}))
    };
    let websocket = &config.websockets;
    let failed = crate::error::active_list()
        .into_iter()
        .find(|entry| entry.key == "server.websocket");
    let (listener_health, listener_text) = if websocket.auto_start && failed.is_none() {
        ("up", tr("mcp.connection.listener_on"))
    } else if failed.is_some() {
        ("down", tr("mcp.connection.listener_off"))
    } else {
        ("off", tr("mcp.connection.listener_off"))
    };
    let auth_on = websocket.enable_auth && !websocket.auth_password.trim().is_empty();
    let auth_text = tr(if auth_on {
        "mcp.connection.auth_on"
    } else {
        "mcp.connection.auth_off"
    });
    json!({"domain": "mcp", "sections": [{"title": "", "icon": "", "flow": true, "rows": [
        json!({"status": {"health": listener_health, "text": format!("{listener_text} ({auth_text})")}}),
        field("address", tr("agents.cfg.address"), websocket.address.clone()),
        field("port", tr("agents.cfg.port"), websocket.port.to_string()),
        field("endpoint", tr("agents.cfg.route"), websocket.endpoint.clone()),
        json!({"about": about}),
    ]}]})
}

/// The assistant drawer's settings (AI & MCP, Assistant tab). The agents listed are those that can
/// chat here; finding them reads their config files only.
pub fn assistant(engine: &Rc<Engine>) -> Value {
    let settings = engine.config().ai_assistant.clone();
    let agents: Vec<(String, String)> = super::ai_assistant::choices(engine)
        .into_iter()
        .filter(|choice| choice.agent.is_some())
        .map(|choice| (choice.id, choice.name))
        .collect();
    let mut rows = vec![row(
        "ai_enabled",
        tr("mcp.assistant.enabled"),
        tr("mcp.assistant.enabled_about"),
        switch(settings.enabled),
    )];
    // Off, there is nothing else to choose.
    if !settings.enabled {
        return json!({"domain": "mcp", "sections": [{"title": "", "icon": "", "flow": true, "rows": rows}]});
    }
    if agents.is_empty() {
        rows.push(json!({"about": tr("mcp.assistant.no_agents")}));
    } else {
        let mut options = vec![tr("mcp.assistant.first_agent").to_owned()];
        options.extend(agents.iter().map(|(_, name)| name.clone()));
        let at = agents
            .iter()
            .position(|(id, _)| *id == settings.default_agent)
            .map_or(0, |index| index + 1);
        rows.push(row(
            "ai_default_agent",
            tr("mcp.assistant.agent"),
            tr("mcp.assistant.agent_about"),
            choice(at, options),
        ));
    }
    rows.push(row(
        "ai_approval",
        tr("mcp.assistant.approval"),
        tr("mcp.assistant.approval_about"),
        choice(
            super::ai_assistant::Mode::ALL
                .iter()
                .position(|mode| *mode == settings.approval_mode)
                .unwrap_or(0),
            vec![
                tr("mcp.assistant.ask").into(),
                tr("mcp.assistant.direct").into(),
                tr("mcp.assistant.full").into(),
                tr("mcp.assistant.plan").into(),
            ],
        ),
    ));
    rows.push(row(
        "ai_context",
        tr("mcp.assistant.context"),
        tr("mcp.assistant.context_about"),
        switch(settings.include_context),
    ));
    rows.push(row(
        "ai_sounds",
        tr("mcp.assistant.sounds"),
        tr("mcp.assistant.sounds_about"),
        switch(settings.sounds),
    ));
    rows.push(row(
        "ai_notify",
        tr("mcp.assistant.notify"),
        tr("mcp.assistant.notify_about"),
        switch(settings.notify),
    ));
    rows.push(json!({"about": tr("mcp.assistant.limits")}));
    json!({"domain": "mcp", "sections": [{"title": "", "icon": "", "flow": true, "rows": rows}]})
}

/// Change one setting by its row key. Choices arrive as their index.
pub fn set(engine: &Rc<Engine>, domain: &str, key: &str, value: &Value) -> Result<Value, String> {
    if super::setup::supports(domain) {
        return super::setup::set(engine, key, value);
    }
    if domain == "faces" {
        return super::face_page::set(engine, key, value);
    }
    if domain == "settings" {
        if let Some(key) = key.strip_prefix("notification.") {
            return set(engine, "notifications", key, value);
        }
        if let Some(key) = key.strip_prefix("chat.") {
            return super::chat::set_option(engine, key, value);
        }
    }
    let on = value.as_bool();
    let index = value.as_u64().map(|index| index as usize);
    let need_bool = || on.ok_or_else(|| format!("{key}: true or false"));
    let need_index = |limit: usize| {
        index
            .filter(|index| *index < limit)
            .ok_or_else(|| format!("{key}: a choice from 0 to {}", limit - 1))
    };
    match (domain, key) {
        ("mcp", "ai_enabled") => {
            super::ai_assistant::set_enabled(engine, need_bool()?)?;
        }
        ("mcp", "ai_context") => {
            let value = need_bool()?;
            engine.change(|config| config.ai_assistant.include_context = value);
            crate::host::assistant();
        }
        ("mcp", "ai_sounds") => {
            let value = need_bool()?;
            engine.change(|config| config.ai_assistant.sounds = value);
        }
        ("mcp", "ai_notify") => {
            let value = need_bool()?;
            engine.change(|config| config.ai_assistant.notify = value);
        }
        ("mcp", "ai_approval") => {
            let mode = super::ai_assistant::Mode::ALL[need_index(super::ai_assistant::Mode::ALL.len())?];
            engine.change(|config| config.ai_assistant.approval_mode = mode);
            crate::host::assistant();
        }
        ("mcp", "ai_default_agent") => {
            let agents: Vec<String> = super::ai_assistant::choices(engine)
                .into_iter()
                .filter(|choice| choice.agent.is_some())
                .map(|choice| choice.id)
                .collect();
            let at = need_index(agents.len() + 1)?;
            let id = if at == 0 { String::new() } else { agents[at - 1].clone() };
            super::ai_assistant::act(engine, "set_default", &json!({"agentId": id}), true)?;
        }
        ("mcp", "address" | "port" | "endpoint") => {
            let text = value.as_str().ok_or_else(|| format!("{key}: text"))?.trim().to_owned();
            let mut item = super::settings::read(&engine.config(), "mcp_connection")
                .and_then(|value| value.as_object().cloned())
                .ok_or("mcp: no connection settings")?;
            if key == "port" {
                let port = text.parse::<u16>().ok().filter(|port| *port > 0);
                item.insert(
                    "port".into(),
                    port.ok_or(tr("lists.servers.port_range_warning"))?.into(),
                );
            } else {
                item.insert(key.into(), text.into());
            }
            super::pages::save_mcp_connection(engine, item)?;
        }
        ("settings", "theme") => {
            let picked = [Theme::System, Theme::Dark, Theme::Light][need_index(3)?];
            engine.change(|config| config.theme = Some(picked));
            crate::host::system_dark(crate::host::system_is_dark());
        }
        ("settings", "language") => {
            STARTUP_LOCALE.get_or_init(|| engine.config().locale.clone());
            let index = index.ok_or("language: a choice")?;
            // The first is "automatic": no language saved, the system's followed.
            let code = if index == 0 {
                ""
            } else {
                i18n::all()
                    .nth(index - 1)
                    .map(|language| language.0)
                    .ok_or("language: a listed choice")?
            };
            engine.change(|config| config.locale = code.into());
            i18n::set(code);
        }
        ("settings", module) if module.starts_with("module.") => {
            super::modules::switch(engine, module, need_bool()?)?;
        }
        ("settings", "workspace") => {
            use super::navigation::{shows, Workspace};
            let workspace = [Workspace::Automation, Workspace::Moderation][need_index(2)?];
            engine.change(|config| {
                config.workspace = workspace;
                // The page left open may not be in this workspace: it opens on the chat.
                if !shows(workspace, &config.window.tab) {
                    config.window.tab = "Chat".into();
                }
            });
        }
        ("settings", "animations") => {
            let value = need_bool()?;
            engine.change(|config| config.animations = value);
        }
        ("settings", "desktop_colors") => {
            let value = need_bool()?;
            engine.change(|config| config.desktop_colors = value);
        }
        ("settings", "software_render") => {
            let value = need_bool()?;
            let before = super::frontend::software_reason(engine.config().software_render).is_some();
            engine.change(|config| config.software_render = value);
            crate::tray::show_software(value);
            // The window opens again, drawn the other way; nothing to do when that doesn't change.
            if super::frontend::software_reason(value).is_some() != before {
                crate::host::reopen();
            }
        }
        ("settings", "memory_saver") => {
            let value = need_bool()?;
            engine.change(|config| config.memory_saver = value);
        }
        ("settings", "start_hidden") => {
            let value = need_bool()?;
            engine.change(|config| config.start_hidden = value);
        }
        ("accounts", key) if key.ends_with(".autostart") => {
            super::accounts::set_autostart(engine, key.trim_end_matches(".autostart"), need_bool()?)?;
        }
        ("settings", "autostart") => {
            let value = need_bool()?;
            engine.change(|config| config.autostart = value);
            if let Err(error) = crate::autostart(value) {
                crate::error(format!("Start automatically: {error}"));
            }
        }
        ("settings", "dates") => {
            let pattern = DATES[need_index(DATES.len())?];
            engine.change(|config| config.date_format = pattern.into());
            crate::fmt::set_shown_as(pattern, &engine.config().time_format);
        }
        ("settings", "times") => {
            let pattern = TIMES[need_index(TIMES.len())?];
            engine.change(|config| config.time_format = pattern.into());
            crate::fmt::set_shown_as(&engine.config().date_format, pattern);
        }
        ("settings" | "addons", "updates") => {
            let mode = UPDATES[need_index(UPDATES.len())?];
            engine.change(|config| config.updates = mode);
        }
        ("settings", "debug_log") => {
            let value = need_bool()?;
            engine.change(|config| config.debug_log = value);
            crate::set_debug_log(value);
        }
        ("settings", "instance_name") => {
            let name = value.as_str().ok_or("instance_name: text")?.trim().to_owned();
            engine.change(|config| config.instance_name = name);
        }
        ("spotify", "client_id") => {
            let id = value.as_str().ok_or("client_id: text")?.trim().to_owned();
            let (changed, was_on) = {
                let config = engine.config();
                (config.spotify.client_id != id, config.spotify.enabled)
            };
            // A new client ID forgets the old login (and says so to the triggers).
            if changed {
                engine.change(|config| {
                    config.spotify.client_id = id;
                    config.spotify.enabled = false;
                    config.spotify.token = Default::default();
                });
                if was_on {
                    crate::spotify::event(engine, 99805, "");
                }
            }
        }
        ("spotify", "local_monitor") => {
            let on = need_bool()?;
            engine.change(|config| config.spotify.local_monitor = on);
            if on {
                engine.spotify_local_start();
            } else {
                engine.spotify_local_stop();
            }
        }
        ("floating_chat", _) => return super::floating::options::set(engine, key, value),
        ("chat_options", _) => return super::chat::set_option(engine, key, value),
        ("obs_companion" | "stream", _) if key.starts_with("output.") => {
            return super::preflight::set_setting(engine, key, value);
        }
        ("notifications", "login" | "updates" | "streams" | "automation") => {
            let value = need_bool()?;
            engine.change(|config| {
                match key {
                    "login" => config.notifications.login = value,
                    "updates" => config.notifications.updates = value,
                    "streams" => config.notifications.streams = value,
                    _ => config.notifications.automation = value,
                }
                crate::notify::configure(config.notifications);
            });
        }
        _ => return Err(format!("{domain} has no setting {key}")),
    }
    Ok(json!({"accepted": true}))
}

/// Run one button of a sections page.
pub fn act(engine: &Rc<Engine>, domain: &str, action: &str) -> Result<Value, String> {
    let accepted = Ok(json!({"accepted": true}));
    match (domain, action) {
        ("floating_chat", "center") => super::floating::request(engine, &json!({"op":"center"})),
        ("floating_chat", "test") => super::floating::request(engine, &json!({"op":"test"})),
        ("floating_chat", "restyle") => super::floating::request(engine, &json!({"op":"look"})),
        ("obs_companion", _) => super::preflight::act(engine, action),
        ("integrations", "pear.connect") | ("integrations", "pear.retry") => crate::pear::connect(engine),
        ("integrations", "pear.cancel") => crate::pear::cancel(engine),
        ("integrations", "pear.disconnect") => crate::pear::disconnect(engine),
        ("integrations", _) => super::integrations::act(engine, action),
        // The old Donations page's buttons, for callers that still use its domain.
        ("donations", _) => super::integrations::act(engine, action),
        ("spotify", "open_dashboard") => {
            crate::oauth::open_browser("https://developer.spotify.com/dashboard");
            accepted
        }
        ("spotify", "copy_redirect") => accepted,
        ("spotify", "disconnect") => {
            engine.change(|config| {
                config.spotify.enabled = false;
                config.spotify.token = Default::default();
            });
            crate::spotify::event(engine, 99805, "");
            accepted
        }
        ("spotify", "connect") => {
            super::modules::require(engine, "spotify")?;
            let id = engine.config().spotify.client_id.trim().to_owned();
            if id.is_empty() {
                return Err(tr("accounts.spotify.need_client_id").into());
            }
            let events = engine.clone();
            let request = id.clone();
            super::login::spawn(
                engine,
                "Spotify",
                &tr("accounts.who_broadcaster").to_lowercase(),
                async move {
                    let result = crate::spotify::login(&request).await;
                    if let Err(error) = &result {
                        crate::spotify::event(&events, 99806, error);
                    }
                    result
                },
                move |engine, token| {
                    let current = engine.config().spotify.client_id == id;
                    if current {
                        engine.change(|config| {
                            config.spotify.token = token;
                            config.spotify.enabled = true;
                        });
                        crate::spotify::event(engine, 99804, "");
                    }
                },
            );
            accepted
        }
        ("spotify", "check_local") => {
            super::modules::require(engine, "spotify")?;
            tokio::task::spawn_local(async move {
                let message =
                    match tokio::time::timeout(std::time::Duration::from_secs(2), crate::spotify::local::current())
                        .await
                    {
                        Ok(Ok(Some(track))) => trf(
                            "spotify.local_found",
                            &[("artist", &track.artist), ("title", &track.title)],
                        ),
                        Ok(Ok(None)) => tr("spotify.local_missing").to_owned(),
                        Ok(Err(error)) => trf("spotify.local_error", &[("error", &error)]),
                        Err(_) => tr("spotify.local_timeout").to_owned(),
                    };
                super::prompts::notice(tr("accounts.spotify.setup").into(), message);
            });
            accepted
        }
        ("settings", "open_github") => {
            crate::oauth::open_browser(&format!("https://github.com/{}", crate::brand::REPO));
            accepted
        }
        ("settings", "restart") => {
            crate::host::restart();
            accepted
        }
        ("settings" | "addons", "check_now") => {
            let cfg = engine.config_sender();
            tokio::task::spawn_local(crate::update::check(cfg, true));
            accepted
        }
        ("settings", "open_file") => {
            crate::oauth::open_browser(&crate::config_path().display().to_string());
            accepted
        }
        ("settings", "open_folder") => {
            if let Some(folder) = crate::config_path().parent() {
                crate::oauth::open_browser(&folder.display().to_string());
            }
            accepted
        }
        ("settings", "copy_path") => {
            crate::say(tr("settings.path_copied").into());
            accepted
        }
        ("addons", _) => super::addons::act(engine, action),
        ("faces", _) => super::face_page::act(engine, action),
        _ => Err(format!("{domain} has no action {action}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mcp_connection_fields_save_one_by_one_and_reject_a_bad_port() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(json!({"actions": []}));
            let model = mcp_connection(&engine.config(), "about");
            let rows = model["sections"][0]["rows"].as_array().unwrap();
            assert!(rows[0]["status"]["health"].is_string());
            let keys: Vec<_> = rows.iter().filter_map(|row| row["key"].as_str()).collect();
            assert_eq!(keys, ["address", "port", "endpoint"]);
            assert_eq!(
                rows.iter().find(|row| row["key"] == "port").unwrap()["control"]["commit"],
                true
            );
            assert!(set(&engine, "mcp", "port", &json!("abc")).is_err());
            assert!(set(&engine, "mcp", "port", &json!("0")).is_err());
            assert!(set(&engine, "mcp", "port", &json!(8110)).is_err());
            set(&engine, "mcp", "port", &json!(" 8110 ")).unwrap();
            assert_eq!(engine.config().websockets.port, 8110);
            set(&engine, "mcp", "endpoint", &json!("agents")).unwrap();
            assert_eq!(engine.config().websockets.endpoint, "/agents");
            set(&engine, "mcp", "address", &json!("")).unwrap();
            assert_eq!(engine.config().websockets.address, "127.0.0.1");
            assert!(set(&engine, "mcp", "other", &json!("x")).is_err());
        });
    }

    #[test]
    fn inline_settings_reuse_chat_and_notification_keys_without_collisions() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(json!({"actions": []}));
            let model = read(&engine, "settings").unwrap();
            let rows: Vec<_> = model["sections"]
                .as_array()
                .unwrap()
                .iter()
                .flat_map(|section| section["rows"].as_array().unwrap())
                .collect();
            let keys: Vec<_> = rows.iter().filter_map(|row| row["key"].as_str()).collect();
            let unique: std::collections::HashSet<_> = keys.iter().copied().collect();
            assert_eq!(keys.len(), unique.len(), "inline domains must not share control state");
            assert!(keys.contains(&"notification.updates"));
            assert!(keys.contains(&"updates"));
            assert!(keys.contains(&"chat.keep_history"));
            assert!(!rows
                .iter()
                .any(|row| row["control"]["buttons"].as_array().is_some_and(|buttons| buttons
                    .iter()
                    .any(|button| button["dialog"] == "notifications" || button["dialog"] == "chat_options"))));
            let update_policy = engine.config().updates;
            set(&engine, "settings", "notification.updates", &json!(false)).unwrap();
            assert!(!engine.config().notifications.updates);
            assert!(engine.config().updates == update_policy);
            set(&engine, "settings", "chat.keep_history", &json!(true)).unwrap();
            assert!(engine.config().window.chat.save_history);
            assert!(set(&engine, "settings", "chat.missing", &json!(true)).is_err());
            assert!(set(&engine, "settings", "notification.missing", &json!(true)).is_err());
        });
    }

    #[test]
    fn software_rendering_is_a_switch_that_says_what_draws_the_window() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(json!({"actions": []}));
            let row = |engine: &Rc<Engine>| {
                read(engine, "settings").unwrap()["sections"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .flat_map(|section| section["rows"].as_array().unwrap().clone())
                    .find(|row| row["key"] == "software_render")
                    .expect("the switch is in Settings")
            };
            assert_eq!(row(&engine)["control"]["value"], false);
            assert!(set(&engine, "settings", "software_render", &json!("yes")).is_err());
            set(&engine, "settings", "software_render", &json!(true)).unwrap();
            assert!(engine.config().software_render);
            assert_eq!(row(&engine)["control"]["value"], true);
            // The window says what it is drawn by, and the switch shows it.
            let mut crash = None;
            let report =
                json!({"request": "FrontendRenderer", "device": "llvmpipe (LLVM 21.1.0, 256 bits)", "software": true});
            assert!(super::super::frontend::handle_diag_request(&report, &mut crash));
            let about = row(&engine)["about"].as_str().unwrap_or_default().to_owned();
            assert!(about.contains("llvmpipe (LLVM 21.1.0, 256 bits)"), "{about}");
            set(&engine, "settings", "software_render", &json!(false)).unwrap();
            assert!(!engine.config().software_render);
        });
    }

    #[test]
    fn settings_apply_by_key_validate_their_values_and_every_domain_reads() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(json!({"actions": []}));
            for domain in DOMAINS {
                let model = read(&engine, domain).unwrap();
                assert!(!model["sections"].as_array().unwrap().is_empty(), "{domain}");
            }
            assert!(read(&engine, "nothing").is_err());
            set(&engine, "settings", "theme", &json!(2)).unwrap();
            assert!(!crate::host::dark_of(&engine.config()));
            assert!(set(&engine, "settings", "theme", &json!(3)).is_err());
            assert!(set(&engine, "settings", "animations", &json!("yes")).is_err());
            set(&engine, "settings", "animations", &json!(false)).unwrap();
            assert!(!engine.config().animations);
            assert!(engine.config().desktop_colors, "the desktop's colours by default");
            set(&engine, "settings", "desktop_colors", &json!(false)).unwrap();
            assert!(!engine.config().desktop_colors);
            assert!(set(&engine, "settings", "desktop_colors", &json!(1)).is_err());
            set(&engine, "settings", "instance_name", &json!("  Studio ")).unwrap();
            assert_eq!(engine.config().instance_name, "Studio");
            set(&engine, "notifications", "streams", &json!(false)).unwrap();
            assert!(!engine.config().notifications.streams);
            assert!(set(&engine, "settings", "nonsense", &json!(true)).is_err());
            assert!(act(&engine, "settings", "nonsense").is_err());
            let model = read(&engine, "settings").unwrap();
            let theme = model["sections"][1]["rows"]
                .as_array()
                .and_then(|rows| rows.iter().find(|row| row["key"] == "theme"))
                .cloned()
                .unwrap_or_default();
            assert_eq!(theme["control"]["value"], 2);
            set(&engine, "settings", "workspace", &json!(1)).unwrap();
            assert!(!engine.config().workspace.is_automation(), "moderation");
            assert!(set(&engine, "settings", "workspace", &json!(2)).is_err());
            set(&engine, "settings", "workspace", &json!(0)).unwrap();
            assert!(engine.config().workspace.is_automation());
            // Spotify: connecting needs a client ID, and a new ID forgets any saved login.
            assert!(act(&engine, "spotify", "connect").is_err());
            engine.change(|config| {
                config.spotify.client_id = "old".into();
                config.spotify.enabled = true;
                config.spotify.token.access_token = "token".into();
            });
            assert_eq!(
                read(&engine, "integrations").unwrap()["sections"][1]["rows"][0]["status"]["health"],
                "up"
            );
            set(&engine, "spotify", "client_id", &json!("new")).unwrap();
            assert!(!engine.config().spotify.enabled && engine.config().spotify.token.access_token.is_empty());
            assert_eq!(
                read(&engine, "spotify").unwrap()["sections"][0]["rows"][3]["control"]["buttons"][0]["enabled"],
                true
            );
        });
    }
}

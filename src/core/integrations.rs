//! The Integrations page: one catalog of music, donation and webhook services, in tabs (All, Music,
//! Donations & alerts, Webhooks) with a search the core applies, so MCP and the window see the same.
//!
//! Each service is a card (`kind: "service"`) with its purpose, state and next action; the webhooks are
//! one table of inbound URLs (`kind: "endpoints"`) behind the shared HTTP server. A new service is one
//! more card pushed in `cards`. Reading the page never starts a connection, and no card carries a secret.

use crate::{
    donations::{auth::Provider, AuthMethod},
    engine::Engine,
    i18n::{tr, trf},
};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::rc::Rc;

pub const TABS: [&str; 4] = ["all", "music", "donations", "webhooks"];
const GROUPS: [&str; 3] = ["music", "donations", "webhooks"];

/// The webhook services without a socket: (route slug, name, logo, icon, aliases).
pub const WEBHOOKS: [(&str, &str, &str, &str, &[&str]); 7] = [
    (
        "fourthwall",
        "Fourthwall",
        "",
        "shopping-bag",
        &["fourth wall", "merch"],
    ),
    ("throne", "Throne", "", "gift", &["wishlist"]),
    ("tipeeestream", "TipeeeStream", "", "heart", &["tipeee"]),
    ("treatstream", "TreatStream", "", "gift", &["treat"]),
    ("pallygg", "Pally.gg", "pallygg", "", &["pally"]),
    ("shopify", "Shopify", "shopify", "", &["shop", "store"]),
    ("streamloots", "Streamloots", "", "gift", &["loots", "cards"]),
];

/// Whether a request asks for the tabbed catalog (the window and MCP send a tab or a search); without
/// one, the page reads as it used to.
pub fn wants_view(view: &Value) -> bool {
    view["tab"].is_string() || view["query"].is_string()
}

fn group_title(group: &str) -> &'static str {
    tr(match group {
        "music" => "integrations.music",
        "donations" => "integrations.donations",
        _ => "integrations.webhooks",
    })
}

/// Search text: trimmed and case-folded.
fn fold(text: &str) -> String {
    text.trim().to_lowercase()
}

/// The address a service on this computer reaches the HTTP server at: a wildcard bind becomes the
/// loopback address, and an IPv6 host gets brackets.
pub fn local_base(http: &crate::servers::HttpSettings) -> String {
    let address = http.address.trim();
    let host = match address {
        "" | "0.0.0.0" | "*" => "127.0.0.1".to_owned(),
        "::" | "[::]" => "[::1]".to_owned(),
        a if a.contains(':') && !a.starts_with('[') => format!("[{a}]"),
        a => a.to_owned(),
    };
    format!("http://{host}:{}", http.port)
}

/// The full inbound URL of a service's route (`/api/{slug}`).
pub fn inbound_url(config: &crate::Config, slug: &str) -> String {
    format!("{}/api/{slug}", local_base(&config.http))
}

/// The HTTP server's state: running, off, or failed to start (its error).
fn http_state(config: &crate::Config) -> (&'static str, String) {
    let failed = crate::error::active_list().into_iter().find(|a| a.key == "server.http");
    match (config.http.auto_start, failed) {
        (true, Some(active)) => ("down", active.error.description),
        (true, None) => ("up", tr("integrations.http.running").into()),
        (false, _) => ("off", tr("conns.off").into()),
    }
}

fn state(health: &str, text: &str) -> Value {
    json!({"health": health, "text": text})
}

fn button(id: &str, label: &str, icon: &str) -> Value {
    json!({"id": id, "label": label, "icon": icon})
}

fn settings_button(form: &str, service: &str) -> Value {
    let mut b = button(
        "settings",
        &trf("integrations.settings", &[("service", service)]),
        "settings",
    );
    b["form"] = form.into();
    b["icon_only"] = true.into();
    b
}

fn primary(mut b: Value) -> Value {
    b["primary"] = true.into();
    b
}

fn card(id: &str, group: &str, title: &str, logo: (&str, &str), about: &str) -> Value {
    let mut card = json!({"id": id, "kind": "service", "group": group, "card": true, "title": title, "about": about});
    if !logo.0.is_empty() {
        card["brand"] = logo.0.into();
    } else if !logo.1.is_empty() {
        card["icon"] = logo.1.into();
    }
    card
}

// Sign-ins waiting for the browser, by provider: their attempt number and how to stop them.
thread_local! {
    static PENDING: RefCell<Vec<(Provider, u64, tokio::task::AbortHandle)>> = const { RefCell::new(Vec::new()) };
    static ATTEMPT: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

pub fn pending(provider: Provider) -> bool {
    PENDING.with_borrow(|list| {
        list.iter()
            .any(|(p, _, handle)| *p == provider && !handle.is_finished())
    })
}

fn clear_pending(provider: Provider, attempt: u64) {
    PENDING.with_borrow_mut(|list| list.retain(|(p, a, _)| !(*p == provider && *a == attempt)));
}

/// Cancel a sign-in waiting for the browser: its late answer is dropped.
pub fn cancel(provider: Provider) -> bool {
    let stopped = PENDING.with_borrow_mut(|list| {
        let before = list.len();
        list.retain(|(p, _, handle)| {
            let mine = *p == provider;
            if mine {
                handle.abort();
            }
            !mine
        });
        before != list.len()
    });
    crate::host::prompts_changed();
    crate::host::changed();
    stopped
}

/// Start a browser sign-in with `method`. The working setup stays until the new sign-in succeeds; a
/// cancel, refusal or timeout leaves it as it was.
pub fn sign_in(engine: &Rc<Engine>, provider: Provider, method: AuthMethod) -> Result<Value, String> {
    let draft = engine.config().donations.oauth(provider).clone();
    sign_in_with(engine, provider, method, draft)
}

pub(super) fn sign_in_with(
    engine: &Rc<Engine>,
    provider: Provider,
    method: AuthMethod,
    mut draft: crate::donations::DonationOAuth,
) -> Result<Value, String> {
    if pending(provider) {
        return Err(tr("integrations.auth.wait").into());
    }
    // Checked before the browser opens, so a missing app or service says why at once.
    crate::donations::auth::client_id(provider, method, &draft)?;
    let attempt = ATTEMPT.with(|a| {
        a.set(a.get() + 1);
        a.get()
    });
    struct Done(Provider, u64);
    impl Drop for Done {
        fn drop(&mut self) {
            clear_pending(self.0, self.1);
        }
    }
    let done = Done(provider, attempt);
    draft.account = None;
    let handle = super::login::spawn(
        engine,
        provider.name(),
        &tr("accounts.who_broadcaster").to_lowercase(),
        async move {
            let _done = done;
            let account = crate::donations::auth::login(&draft, provider, method, crate::oauth::open_browser).await?;
            Ok((account, draft))
        },
        move |engine, (account, draft)| {
            engine.change(|config| {
                let oauth = config.donations.oauth_mut(provider);
                if method == AuthMethod::LocalApp {
                    oauth.client_id = draft.client_id;
                    oauth.client_secret = draft.client_secret;
                }
                oauth.method = Some(method);
                oauth.enabled = Some(true);
                oauth.account = Some(account);
            });
            crate::say(format!("{}: signed in", provider.name()));
            engine.donations_retry_one(provider.slug());
        },
    );
    PENDING.with_borrow_mut(|list| list.push((provider, attempt, handle)));
    crate::host::changed();
    Ok(json!({"accepted": true, "pending": true}))
}

/// Turn a provider on (connect with what is saved) or off (stop retrying, keep the credentials).
pub fn set_enabled(engine: &Rc<Engine>, provider: Provider, on: bool) -> Result<Value, String> {
    if on && !engine.config().donations.has_credentials(provider) {
        return Err(trf("integrations.auth.nothing_saved", &[("service", provider.name())]));
    }
    if !on {
        cancel(provider);
    }
    engine.change(|config| config.donations.oauth_mut(provider).enabled = Some(on));
    crate::core::status::clear_failure(provider.slug());
    engine.donations_retry_one(provider.slug());
    Ok(json!({"accepted": true}))
}

/// Forget every saved credential of a provider (sign-in, own app secret, legacy token).
pub fn forget(engine: &Rc<Engine>, provider: Provider) {
    cancel(provider);
    engine.change(|config| {
        let oauth = config.donations.oauth_mut(provider);
        oauth.account = None;
        oauth.client_secret.clear();
        oauth.method = None;
        oauth.enabled = None;
        config.donations.legacy_token_mut(provider).clear();
    });
    crate::core::status::clear_failure(provider.slug());
    engine.donations_retry_one(provider.slug());
}

fn spotify_card(engine: &Rc<Engine>) -> Value {
    let on = crate::spotify::state(&engine.config().spotify).api_ready;
    let mut c = card(
        "spotify",
        "music",
        "Spotify",
        ("spotify", ""),
        tr("integrations.spotify.about"),
    );
    c["aliases"] = json!(["music", "songs", "song requests"]);
    c["detail"] = tr("integrations.spotify.premium").into();
    let mut set_up = primary(button("configure", tr("btn.set_up"), "sliders-horizontal"));
    set_up["dialog"] = "spotify".into();
    if on {
        c["state"] = state("up", tr("conns.connected"));
        let mut settings = button(
            "configure",
            &trf("integrations.settings", &[("service", "Spotify")]),
            "settings",
        );
        settings["dialog"] = "spotify".into();
        settings["icon_only"] = true.into();
        c["buttons"] = json!([button("spotify.disconnect", tr("btn.disconnect"), "unplug"), settings]);
    } else {
        c["state"] = state("off", tr("conns.off"));
        c["buttons"] = json!([set_up]);
    }
    c
}

/// Streamlabs' or StreamElements' card: its chosen method and who signed in, and the one next step.
fn alerts_card(engine: &Rc<Engine>, provider: Provider) -> Value {
    let config = engine.config();
    let donations = &config.donations;
    let (name, slug) = (provider.name(), provider.slug());
    let method = donations.method(provider);
    let mut c = card(slug, "donations", name, (slug, ""), tr("integrations.alerts.about"));
    c["aliases"] = json!(["tips", "alerts", "donations"]);
    let settings = settings_button(&format!("donations_{slug}"), name);
    let account = donations.oauth(provider).account.as_ref();
    let who = account.map(|a| a.name.trim()).filter(|n| !n.is_empty());
    let summary = match (method, who) {
        (AuthMethod::Hosted, Some(who)) => trf("integrations.auth.identity", &[("name", who)]),
        (AuthMethod::LocalApp, Some(who)) => trf("integrations.auth.local_identity", &[("name", who)]),
        (AuthMethod::Hosted, None) => tr("integrations.auth.hosted").into(),
        (AuthMethod::LocalApp, None) => tr("integrations.auth.local_app").into(),
        (AuthMethod::Token, _) => tr("integrations.auth.token").into(),
    };
    let live = {
        let live = engine.donations.borrow();
        match provider {
            Provider::Streamlabs => live.streamlabs.get(),
            Provider::StreamElements => live.streamelements.get(),
        }
    };
    let credentials = donations.has_credentials(provider);
    let sign_in_label = trf("integrations.auth.sign_in", &[("service", name)]);
    let menu = if credentials || !donations.oauth(provider).client_secret.is_empty() {
        json!([button(
            &format!("{slug}.forget"),
            tr("integrations.auth.forget"),
            "trash-2"
        )])
    } else {
        json!([])
    };
    c["menu"] = menu;
    if pending(provider) {
        c["state"] = state("busy", tr("integrations.auth.wait"));
        c["detail"] = summary.into();
        c["buttons"] = json!([button(&format!("{slug}.cancel"), tr("dialogs.cancel"), "x"), settings]);
        return c;
    }
    if !credentials {
        c["state"] = state("off", tr("conns.off"));
        match method {
            AuthMethod::Token => {
                c["detail"] = tr("integrations.auth.token").into();
                let mut set_up = primary(button("configure", tr("btn.set_up"), "sliders-horizontal"));
                set_up["form"] = format!("donations_{slug}").into();
                c["buttons"] = json!([set_up]);
            }
            _ => {
                let mut sign_in = primary(button(&format!("{slug}.sign_in"), &sign_in_label, "log-in"));
                let missing = match method {
                    AuthMethod::Hosted if provider.hosted().is_none() => {
                        Some(crate::donations::auth::hosted_missing(provider))
                    }
                    _ => None,
                };
                // Without the Streamerz sign-in in this build, the card says only why (not both).
                c["detail"] = match &missing {
                    Some(why) => why.clone(),
                    None if method == AuthMethod::Hosted && crate::donations::auth::hosted_pending(provider) => {
                        crate::donations::auth::hosted_pending_text(provider)
                    }
                    None if method == AuthMethod::Hosted => tr("integrations.auth.hosted_hint").to_owned(),
                    None => summary,
                }
                .into();
                if let Some(why) = missing {
                    sign_in["enabled"] = false.into();
                    sign_in["tooltip"] = why.into();
                }
                c["buttons"] = json!([sign_in, settings]);
            }
        }
        return c;
    }
    c["detail"] = summary.into();
    if !donations.enabled(provider) {
        c["state"] = state("off", tr("conns.off"));
        c["buttons"] = json!([
            primary(button(&format!("{slug}.connect"), tr("btn.connect"), "plug")),
            settings
        ]);
        return c;
    }
    if live {
        c["state"] = state("up", tr("conns.connected"));
        c["buttons"] = json!([
            button(&format!("{slug}.disconnect"), tr("btn.disconnect"), "unplug"),
            settings
        ]);
        return c;
    }
    if let Some(failure) = super::status::failure(slug) {
        let refused = failure["kind"] == "handshake";
        c["state"] = json!({"health": "attention", "text": tr("integrations.attention"), "tip": failure["text"]});
        c["note"] = failure["text"].clone();
        let again = if refused && method != AuthMethod::Token {
            c["note"] = tr("integrations.auth.reconnect").into();
            primary(button(
                &format!("{slug}.sign_in"),
                tr("integrations.auth.again"),
                "log-in",
            ))
        } else {
            primary(button(&format!("{slug}.retry"), tr("btn.retry"), "refresh-cw"))
        };
        c["buttons"] = json!([again, settings]);
        return c;
    }
    c["state"] = state("busy", tr("integrations.connecting"));
    c["buttons"] = json!([
        button(&format!("{slug}.disconnect"), tr("btn.disconnect"), "unplug"),
        settings
    ]);
    c
}

fn donordrive_card(engine: &Rc<Engine>) -> Value {
    let config = engine.config();
    let d = &config.donations;
    let mut c = card(
        "donordrive",
        "donations",
        "DonorDrive",
        ("donordrive", ""),
        tr("integrations.drive.about"),
    );
    c["aliases"] = json!(["charity", "extra life"]);
    let settings = settings_button("donations_donordrive", "DonorDrive");
    match (d.donordrive_instance.trim(), d.donordrive_participant_id.trim()) {
        ("", _) | (_, "") => {
            c["state"] = state("off", tr("conns.off"));
            let mut set_up = primary(button("configure", tr("btn.set_up"), "sliders-horizontal"));
            set_up["form"] = "donations_donordrive".into();
            c["buttons"] = json!([set_up]);
        }
        (site, id) => {
            c["state"] = state("standby", tr("integrations.ready"));
            c["detail"] = trf("lists.donations.donordrive_status", &[("id", id), ("site", site)]).into();
            c["buttons"] = json!([button("donordrive.retry", tr("btn.retry"), "refresh-cw"), settings]);
        }
    }
    c
}

/// Ko-fi or Patreon: a webhook with its own verification, on the shared HTTP server.
fn signed_webhook_card(engine: &Rc<Engine>, slug: &str) -> Value {
    let config = engine.config();
    let (title, icon, brand, about, secret, form) = match slug {
        "kofi" => (
            "Ko-fi",
            "heart",
            "",
            tr("integrations.kofi.about"),
            config.donations.kofi_token.trim().to_owned(),
            "donations_kofi",
        ),
        _ => (
            "Patreon",
            "",
            "patreon",
            tr("integrations.patreon.about"),
            config.donations.patreon_webhook_secret.trim().to_owned(),
            "donations_patreon",
        ),
    };
    let url = inbound_url(&config, slug);
    let mut c = card(slug, "donations", title, (brand, icon), about);
    c["aliases"] = if slug == "kofi" {
        json!(["kofi", "ko fi", "support"])
    } else {
        json!(["membership", "members"])
    };
    c["requires"] = "http".into();
    c["detail"] = url.clone().into();
    let (http, _) = http_state(&config);
    let settings = settings_button(form, title);
    if secret.is_empty() {
        let mut set_up = primary(button("configure", tr("btn.set_up"), "sliders-horizontal"));
        set_up["form"] = form.into();
        // Unsigned requests are let through while the listener runs: say so, it is the real behaviour.
        c["state"] = if http == "up" {
            state("attention", tr("integrations.http.unverified"))
        } else {
            state("off", tr("conns.off"))
        };
        c["buttons"] = json!([set_up]);
    } else {
        c["state"] = match http {
            "up" => state("standby", tr("integrations.ready")),
            "down" => state("down", tr("integrations.http.failed")),
            _ => state("off", tr("conns.off")),
        };
        let mut copy = button(&format!("{slug}.copy_url"), tr("integrations.http.copy"), "copy");
        copy["copy"] = url.into();
        c["buttons"] = json!([copy, settings]);
    }
    c
}

/// The webhooks' table: each service's full local URL, ready to copy.
fn endpoints(engine: &Rc<Engine>, query: &str) -> Option<Value> {
    let config = engine.config();
    let (http, _) = http_state(&config);
    let status = match http {
        "up" => state("standby", tr("integrations.ready")),
        "down" => state("down", tr("integrations.http.failed")),
        _ => state("off", tr("conns.off")),
    };
    let group = fold(group_title("webhooks"));
    let rows: Vec<Value> = WEBHOOKS
        .iter()
        .filter_map(|(slug, name, brand, icon, aliases)| {
            let url = inbound_url(&config, slug);
            let hay = [fold(name), fold(&url), group.clone(), (*slug).to_owned()]
                .into_iter()
                .chain(aliases.iter().map(|a| fold(a)));
            if !query.is_empty() && !hay.into_iter().any(|text| text.contains(query)) {
                return None;
            }
            let mut copy = button(&format!("{slug}.copy_url"), tr("integrations.http.copy"), "copy");
            copy["copy"] = url.clone().into();
            copy["tooltip"] = trf("integrations.http.copy_named", &[("service", name)]).into();
            let mut row = json!({"key": slug, "label": name, "value": url, "status": status,
                "control": {"type": "buttons", "buttons": [copy]}});
            if !brand.is_empty() {
                row["brand"] = (*brand).into();
            } else {
                row["icon"] = (*icon).into();
            }
            Some(row)
        })
        .collect();
    (!rows.is_empty()).then(|| {
        json!({"id": "endpoints", "kind": "endpoints", "group": "webhooks", "requires": "http",
            "columns": [tr("integrations.http.service"), tr("integrations.http.url"), tr("lists.state"), tr("integrations.http.action")],
            "note": tr("integrations.http.warning"), "rows": rows})
    })
}

/// The shared HTTP server the webhooks need: its state, local address and the one action it takes.
fn http_section(engine: &Rc<Engine>) -> Value {
    let config = engine.config();
    let (health, text) = http_state(&config);
    let base = local_base(&config.http);
    let address = base.trim_start_matches("http://").to_owned();
    let mut section = json!({"id": "http", "kind": "connection", "icon": "globe", "title": tr("integrations.http.title"),
        "state": state(health, &text), "detail": address});
    match health {
        "up" => {
            section["note"] = tr("integrations.http.local").into();
            let mut go = button("http.settings", tr("integrations.http.settings"), "server");
            go["go"] = "Servers".into();
            section["buttons"] = json!([go]);
        }
        "down" => {
            section["note"] = text.clone().into();
            let mut form = button("http.settings", tr("integrations.http.settings"), "server");
            form["form"] = "server_http".into();
            section["buttons"] = json!([form]);
        }
        _ => {
            section["note"] = trf("integrations.http.start", &[("address", &address)]).into();
            section["buttons"] = json!([primary(button("http.enable", tr("integrations.http.enable"), "power"))]);
        }
    }
    section
}

/// Pear Desktop's card: its local address, approval state and one next step.
fn pear_card(engine: &Rc<Engine>) -> Value {
    use crate::pear::State;
    let config = engine.config();
    let pear = &config.pear;
    let host = if pear.host.trim().is_empty() {
        "127.0.0.1"
    } else {
        pear.host.trim()
    };
    let port = if pear.port == 0 { 26538 } else { pear.port };
    let shown_host = if host.contains(':') && !host.starts_with('[') {
        format!("[{host}]")
    } else {
        host.to_owned()
    };
    let endpoint = if pear.https {
        format!("https://{shown_host}:{port}")
    } else {
        format!("{shown_host}:{port}")
    };
    let mut c = card(
        "pear",
        "music",
        "Pear Desktop",
        ("peardesktop", "music"),
        tr("pear.about"),
    );
    c["aliases"] = json!(["YouTube Music", "ytm", "music", "song requests", "pear"]);
    c["detail"] = endpoint.into();
    let settings = settings_button("integration_pear", "Pear Desktop");
    match engine.pear.state() {
        State::Off => {
            c["state"] = state("off", tr("conns.off"));
            c["buttons"] = json!([primary(button("pear.connect", tr("btn.connect"), "plug")), settings]);
        }
        State::Connected => {
            c["state"] = state("up", tr("conns.connected"));
            c["buttons"] = json!([button("pear.disconnect", tr("btn.disconnect"), "unplug"), settings]);
        }
        State::Waiting => {
            c["state"] = state("busy", tr("pear.waiting"));
            c["buttons"] = json!([button("pear.cancel", tr("dialogs.cancel"), "x"), settings]);
        }
        State::Connecting | State::Reconnecting => {
            c["state"] = state("standby", tr("pear.connecting"));
            c["buttons"] = json!([button("pear.disconnect", tr("btn.disconnect"), "unplug"), settings]);
        }
        State::Attention(problem) => {
            c["state"] = state("attention", tr("pear.failed"));
            c["note"] = tr(problem.key()).into();
            c["buttons"] = json!([primary(button("pear.retry", tr("btn.retry"), "refresh-cw")), settings]);
        }
    }
    c
}

/// Every service's card, in the page's order. Adding a service is one more push here.
pub(crate) fn cards(engine: &Rc<Engine>) -> Vec<Value> {
    vec![
        spotify_card(engine),
        pear_card(engine),
        alerts_card(engine, Provider::Streamlabs),
        alerts_card(engine, Provider::StreamElements),
        donordrive_card(engine),
        signed_webhook_card(engine, "kofi"),
        signed_webhook_card(engine, "patreon"),
    ]
}

/// Whether a card matches a search: its name, aliases, purpose, group, and what it shows (an
/// identity or address). Cards carry no secrets, so none can be found this way.
fn matches(card: &Value, query: &str) -> bool {
    if query.is_empty() {
        return true;
    }
    let group = card["group"].as_str().map(group_title).unwrap_or_default();
    let texts = ["title", "about", "detail"]
        .iter()
        .filter_map(|key| card[*key].as_str())
        .chain(std::iter::once(group))
        .chain(
            card["aliases"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str),
        );
    texts.map(fold).any(|text| text.contains(query))
}

/// The tabbed catalog: the chosen tab (unknown falls back to All), searched, with the HTTP server's
/// notice once, before the first card or table that needs it.
pub fn read_view(engine: &Rc<Engine>, view: &Value) -> Value {
    let tab = view["tab"].as_str().filter(|tab| TABS.contains(tab)).unwrap_or("all");
    let query = fold(view["query"].as_str().unwrap_or_default());
    let mut sections = Vec::new();
    let mut needs_http = false;
    let all = cards(engine);
    for group in GROUPS {
        if tab != "all" && tab != group {
            continue;
        }
        let mut items: Vec<Value> = all
            .iter()
            .filter(|c| c["group"] == group && matches(c, &query))
            .cloned()
            .collect();
        if group == "webhooks" {
            items.extend(endpoints(engine, &query));
        }
        if items.is_empty() {
            continue;
        }
        if tab == "all" {
            sections.push(json!({"id": format!("{group}.heading"), "kind": "heading", "group": group, "title": group_title(group)}));
        }
        for item in items {
            if item["requires"] == "http" && !needs_http {
                needs_http = true;
                sections.push(http_section(engine));
            }
            sections.push(item);
        }
    }
    if sections.is_empty() {
        sections.push(
            json!({"id": "no_matches", "kind": "empty", "about": tr("lists.no_matches"),
            "buttons": [button("clear_search", tr("integrations.clear"), "x")]}),
        );
    }
    let tabs: Vec<Value> = TABS
        .iter()
        .map(|id| {
            json!({"id": id, "label": tr(match *id {
                "all" => "integrations.all",
                "music" => "integrations.music",
                "donations" => "integrations.donations",
                _ => "integrations.webhooks",
            })})
        })
        .collect();
    let mut model = json!({"domain": "integrations", "searchHint": tr("integrations.search"), "coreSearch": true,
        "query": view["query"].as_str().unwrap_or_default(),
        "tabs": {"label": "", "selected": tab, "options": tabs}, "sections": sections,
        "appearance": crate::host::appearance(&engine.config())});
    if needs_http {
        model["resources"] = json!({"http": http_section(engine)});
    }
    model
}

/// Run one button of the Integrations page.
pub fn act(engine: &Rc<Engine>, action: &str) -> Result<Value, String> {
    let accepted = Ok(json!({"accepted": true}));
    if action == "clear_search" {
        return accepted;
    }
    if action == "http.enable" {
        engine.change(|config| config.http.auto_start = true);
        return accepted;
    }
    if action == "spotify.disconnect" {
        return super::sections::act(engine, "spotify", "disconnect");
    }
    if action == "donordrive.retry" {
        engine.donations_retry_one("donordrive");
        return accepted;
    }
    let (slug, what) = action
        .split_once('.')
        .ok_or_else(|| format!("integrations has no action {action}"))?;
    if what == "copy_url" {
        let known = matches!(slug, "kofi" | "patreon") || WEBHOOKS.iter().any(|(s, ..)| *s == slug);
        if !known {
            return Err(format!("integrations has no action {action}"));
        }
        let url = inbound_url(&engine.config(), slug);
        let name = WEBHOOKS
            .iter()
            .find(|(s, ..)| *s == slug)
            .map_or(if slug == "kofi" { "Ko-fi" } else { "Patreon" }, |(_, name, ..)| name);
        crate::say(trf("integrations.http.copied", &[("service", name)]));
        return Ok(json!({"accepted": true, "url": url}));
    }
    let provider = Provider::from_slug(slug).ok_or_else(|| format!("integrations has no action {action}"))?;
    match what {
        "copy_redirect" => Ok(json!({"accepted": true, "url": provider.redirect()})),
        "sign_in" => {
            let method = match engine.config().donations.method(provider) {
                AuthMethod::Token => AuthMethod::Hosted,
                method => method,
            };
            sign_in(engine, provider, method)
        }
        "connect" | "retry" => set_enabled(engine, provider, true),
        "disconnect" => set_enabled(engine, provider, false),
        "cancel" => {
            cancel(provider);
            accepted
        }
        "forget" => {
            let engine = engine.clone();
            let question = super::prompts::confirm(
                trf("integrations.auth.forget_confirm", &[("service", provider.name())]),
                tr("dialogs.cancel"),
                tr("integrations.auth.forget"),
            );
            crate::host::prompts_changed();
            tokio::task::spawn_local(async move {
                if question.await.unwrap_or(false) {
                    forget(&engine, provider);
                }
                crate::host::changed();
            });
            accepted
        }
        _ => Err(format!("integrations has no action {action}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(engine: &Rc<Engine>, view: Value) -> Value {
        read_view(engine, &view)
    }
    fn ids(model: &Value) -> Vec<String> {
        model["sections"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s["id"].as_str().unwrap_or_default().to_owned())
            .collect()
    }

    #[test]
    fn a_build_without_the_streamerz_sign_in_says_only_why() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let e = crate::engine::tests::engine(json!({"actions":[]}));
            for provider in [Provider::Streamlabs, Provider::StreamElements] {
                if provider.hosted().is_some() {
                    continue; // a build made with the client IDs
                }
                let card = alerts_card(&e, provider);
                let why = crate::donations::auth::hosted_missing(provider);
                assert_eq!(card["detail"], why.as_str());
                assert!(card["note"].is_null(), "{card}");
                assert_eq!(card["buttons"][0]["enabled"], false);
            }
        });
    }

    #[test]
    fn webhook_and_oauth_forms_mask_secrets_and_keep_edits_separate() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let e = crate::engine::tests::engine(json!({"actions":[]}));
            let ask = |request: Value| {
                let response = crate::servers::answer(&e, &request, true).unwrap();
                assert_eq!(response["status"], "ok", "{response}");
                assert!(!response.to_string().contains("private-value"));
                response
            };
            for (slug, key) in [("kofi", "verificationToken"), ("patreon", "webhookSecret")] {
                let kind = format!("donations_{slug}");
                ask(
                    json!({"request":"StreamerzEditEntity","kind":kind,"changes":[{"field":0,"value":"private-value"}]}),
                );
                let form = ask(json!({"request":"StreamerzEntityForm","kind":kind}));
                assert_eq!(form["fields"][0]["key"], key);
                assert_eq!(form["fields"][0]["set"], true);
                assert_eq!(form["fields"][1]["disabled"], true);
                assert_eq!(form["fields"][1]["value"], inbound_url(&e.config(), slug));
            }
            assert_eq!(e.config().donations.kofi_token, "private-value");
            assert_eq!(e.config().donations.patreon_webhook_secret, "private-value");
            for provider in Provider::ALL {
                let slug = provider.slug();
                let kind = format!("donations_{slug}");
                e.change(|c| {
                    *c.donations.legacy_token_mut(provider) = "private-value".into();
                    let oauth = c.donations.oauth_mut(provider);
                    oauth.client_secret = "private-value".into();
                    oauth.enabled = Some(false);
                });
                let form = ask(json!({"request":"StreamerzEntityForm","kind":kind}));
                assert_eq!(form["fields"][0]["value"], 2);
                assert_eq!(form["fields"][1]["value"], provider.redirect());
                assert_eq!(form["fields"][3]["set"], true);
                assert_eq!(form["fields"][4]["set"], true);
                ask(json!({"request":"StreamerzEntityDraft","kind":kind,"changes":[]}));
                let change = json!({"request":"StreamerzEditEntity","kind":kind,"changes":[{"field":0,"value":1},{"field":2,"value":"new-id"},{"field":3,"value":"new-secret"}]});
                ask(change);
                assert!(pending(provider));
                assert!(cancel(provider));
                assert_eq!(e.config().donations.oauth(provider).client_secret, "private-value");
                assert!(!e.config().donations.wants(provider));
                assert_eq!(e.config().donations.method(provider), AuthMethod::Token);
            }
            let model = ask(
                json!({"request":"StreamerzCoreView","domain":"integrations","view":{"tab":"webhooks","query":"shopify"},"peek":true}),
            );
            assert_eq!(model["sections"][1]["rows"][0]["key"], "shopify");
            let copy =
                ask(json!({"request":"StreamerzCoreAction","domain":"integrations","action":"shopify.copy_url"}));
            assert_eq!(copy["url"], inbound_url(&e.config(), "shopify"));
            ask(json!({"request":"StreamerzCoreView","domain":"donations","peek":true}));
        });
    }

    #[test]
    fn all_groups_show_in_order_with_one_http_notice_before_the_first_card_needing_it() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(json!({"actions": []}));
            let model = read(&engine, json!({"tab": "all"}));
            assert_eq!(model["tabs"]["selected"], "all");
            assert_eq!(
                ids(&model),
                [
                    "music.heading",
                    "spotify",
                    "pear",
                    "donations.heading",
                    "streamlabs",
                    "streamelements",
                    "donordrive",
                    "http",
                    "kofi",
                    "patreon",
                    "webhooks.heading",
                    "endpoints"
                ]
            );
            assert_eq!(model["coreSearch"], true);
            assert!(model["resources"]["http"].is_object());
            // A specific tab omits the group heading.
            let music = read(&engine, json!({"tab": "music"}));
            assert_eq!(ids(&music), ["spotify", "pear"]);
            // Unknown tabs fall back to All and say so.
            assert_eq!(read(&engine, json!({"tab": "nope"}))["tabs"]["selected"], "all");
            // The webhooks tab alone still gets the HTTP notice.
            assert_eq!(ids(&read(&engine, json!({"tab": "webhooks"}))), ["http", "endpoints"]);
        });
    }

    #[test]
    fn search_matches_names_aliases_and_addresses_and_filters_webhook_rows() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(json!({"actions": []}));
            assert_eq!(
                ids(&read(&engine, json!({"tab": "all", "query": " KOFI "}))),
                ["donations.heading", "http", "kofi"]
            );
            let shop = read(&engine, json!({"tab": "webhooks", "query": "shopify"}));
            let rows = shop["sections"][1]["rows"].as_array().unwrap();
            assert_eq!(rows.len(), 1);
            assert_eq!(rows[0]["key"], "shopify");
            // A query in the music tab doesn't reach the donations.
            assert_eq!(
                ids(&read(&engine, json!({"tab": "music", "query": "patreon"}))),
                ["no_matches"]
            );
            let empty = read(&engine, json!({"tab": "all", "query": "zzzz"}));
            assert_eq!(empty["sections"][0]["buttons"][0]["id"], "clear_search");
            assert_eq!(empty["tabs"]["options"].as_array().unwrap().len(), 4);
        });
    }

    #[test]
    fn every_webhook_row_copies_its_canonical_local_url() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(json!({"actions": []}));
            engine.change(|c| {
                c.http.address = "0.0.0.0".into();
                c.http.port = 8081;
            });
            let model = read(&engine, json!({"tab": "webhooks"}));
            let rows = model["sections"][1]["rows"].as_array().unwrap().clone();
            assert_eq!(rows.len(), 7);
            for (row, (slug, ..)) in rows.iter().zip(WEBHOOKS) {
                let url = format!("http://127.0.0.1:8081/api/{slug}");
                assert_eq!(row["value"], url);
                assert_eq!(row["control"]["buttons"][0]["copy"], url);
                assert_eq!(row["control"]["buttons"][0]["id"], format!("{slug}.copy_url"));
                let reply = act(&engine, &format!("{slug}.copy_url")).unwrap();
                assert_eq!(reply["url"], url);
            }
            assert_eq!(
                act(&engine, "kofi.copy_url").unwrap()["url"],
                "http://127.0.0.1:8081/api/kofi"
            );
            assert!(act(&engine, "nope.copy_url").is_err());
            engine.change(|c| c.http.address = "::1".into());
            assert_eq!(
                inbound_url(&engine.config(), "shopify"),
                "http://[::1]:8081/api/shopify"
            );
        });
    }

    #[test]
    fn the_http_notice_enables_the_shared_server_and_signed_webhooks_say_when_unverified() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::error::clear_all_active_for_test();
        crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(json!({"actions": []}));
            let model = read(&engine, json!({"tab": "donations"}));
            let http = model["sections"]
                .as_array()
                .unwrap()
                .iter()
                .find(|s| s["id"] == "http")
                .unwrap()
                .clone();
            assert_eq!(http["state"]["health"], "off");
            assert_eq!(http["buttons"][0]["id"], "http.enable");
            act(&engine, "http.enable").unwrap();
            assert!(engine.config().http.auto_start);
            let kofi = |engine: &Rc<Engine>| {
                read(engine, json!({"tab": "donations"}))["sections"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|s| s["id"] == "kofi")
                    .cloned()
                    .unwrap()
            };
            assert_eq!(kofi(&engine)["state"]["health"], "attention");
            engine.change(|c| c.donations.kofi_token = "secret-kofi".into());
            let card = kofi(&engine);
            assert_eq!(card["state"]["health"], "standby");
            assert!(!card.to_string().contains("secret-kofi"));
            assert_eq!(card["buttons"][0]["id"], "kofi.copy_url");
        });
    }

    #[test]
    fn alert_cards_offer_sign_in_first_and_disconnect_keeps_credentials_across_reads() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(json!({"actions": []}));
            let find = |engine: &Rc<Engine>, id: &str| {
                read(engine, json!({"tab": "donations"}))["sections"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|s| s["id"] == id)
                    .cloned()
                    .unwrap()
            };
            let fresh = find(&engine, "streamlabs");
            assert_eq!(fresh["buttons"][0]["id"], "streamlabs.sign_in");
            assert_eq!(fresh["buttons"][1]["form"], "donations_streamlabs");
            // A legacy token selects the Legacy token method and connects with it.
            engine.change(|c| c.donations.streamelements_token = "legacy-jwt".into());
            assert_eq!(
                engine.config().donations.method(Provider::StreamElements),
                AuthMethod::Token
            );
            let card = find(&engine, "streamelements");
            assert!(!card.to_string().contains("legacy-jwt"));
            assert_eq!(card["buttons"][0]["id"], "streamelements.disconnect");
            // Disconnect: off, retries stop, the token stays, and it stays off until Connect.
            act(&engine, "streamelements.disconnect").unwrap();
            assert!(!engine.donations.borrow().running(Provider::StreamElements));
            assert_eq!(engine.config().donations.streamelements_token, "legacy-jwt");
            let saved = serde_json::to_value(&engine.config().donations).unwrap();
            let back: crate::donations::DonationsConfig = serde_json::from_value(saved).unwrap();
            assert!(!back.wants(Provider::StreamElements), "Disconnect survives a restart");
            let card = find(&engine, "streamelements");
            assert_eq!(card["buttons"][0]["id"], "streamelements.connect");
            act(&engine, "streamelements.connect").unwrap();
            assert!(engine.config().donations.wants(Provider::StreamElements));
            act(&engine, "streamelements.disconnect").unwrap();
            // Connecting with nothing saved says so.
            assert!(act(&engine, "streamlabs.connect").is_err());
            assert!(act(&engine, "streamlabs.bogus").is_err());
            // Forget asks first, by name.
            act(&engine, "streamelements.forget").unwrap();
            let prompt = super::super::prompts::list().into_iter().last().unwrap();
            assert!(matches!(
                &prompt.content,
                super::super::prompts::Content::Confirm { text, .. } if text.contains("StreamElements")
            ));
            super::super::prompts::answer(prompt.id, json!(true)).unwrap();
            tokio::task::yield_now().await;
            assert!(engine.config().donations.streamelements_token.is_empty());
        });
    }

    #[test]
    fn a_sign_in_waits_on_the_card_and_cancel_leaves_the_old_setup() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(json!({"actions": []}));
            engine.change(|c| {
                c.donations.streamlabs.client_id = "id".into();
                c.donations.streamlabs.client_secret = "secret".into();
                c.donations.streamlabs_token = "old".into();
                c.donations.streamlabs.method = Some(AuthMethod::Token);
            });
            // The port may be taken on a busy machine: the attempt then fails, which is fine here.
            let started = sign_in(&engine, Provider::Streamlabs, AuthMethod::LocalApp);
            if started.is_ok() {
                assert!(pending(Provider::Streamlabs));
                assert!(
                    sign_in(&engine, Provider::Streamlabs, AuthMethod::LocalApp).is_err(),
                    "no duplicates"
                );
                let card = read(&engine, json!({"tab": "donations"}))["sections"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|s| s["id"] == "streamlabs")
                    .cloned()
                    .unwrap();
                assert_eq!(card["state"]["health"], "busy");
                assert_eq!(card["buttons"][0]["id"], "streamlabs.cancel");
                act(&engine, "streamlabs.cancel").unwrap();
                tokio::task::yield_now().await;
                assert!(!pending(Provider::Streamlabs));
            }
            let config = engine.config();
            assert_eq!(config.donations.method(Provider::Streamlabs), AuthMethod::Token);
            assert_eq!(config.donations.streamlabs_token, "old");
            // A local app without its secret can't start.
            drop(config);
            engine.change(|c| c.donations.streamelements.client_id = "id".into());
            assert!(sign_in(&engine, Provider::StreamElements, AuthMethod::LocalApp).is_err());
            for prompt in super::super::prompts::list() {
                let _ = super::super::prompts::answer(prompt.id, Value::Null);
            }
        });
    }
}

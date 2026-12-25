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
// Plus bounded in-memory local test traces (16 most recent) and in-flight test guards.
thread_local! {
    static PENDING: RefCell<Vec<(Provider, u64, tokio::task::AbortHandle)>> = const { RefCell::new(Vec::new()) };
    static ATTEMPT: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    static TEST_SERIAL: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    static TEST_TRACES: RefCell<std::collections::VecDeque<TestTrace>> = const { RefCell::new(std::collections::VecDeque::new()) };
    static TEST_IN_FLIGHT: std::cell::Cell<u8> = const { std::cell::Cell::new(0) };
}

#[derive(Clone)]
struct TestTrace {
    id: String,
    provider: Provider,
    amount: f64,
    currency: &'static str,
    status: String,
    trigger_code: u32,
    trigger_name: String,
    matched: usize,
    skipped: usize,
    dispatched: bool,
    channel: String,
}

fn provider_bit(p: Provider) -> u8 {
    match p {
        Provider::Streamlabs => 1,
        Provider::StreamElements => 2,
    }
}

fn test_busy(p: Provider) -> bool {
    TEST_IN_FLIGHT.with(|f| f.get() & provider_bit(p) != 0)
}

fn set_test_busy(p: Provider, on: bool) {
    TEST_IN_FLIGHT.with(|f| {
        let cur = f.get();
        f.set(if on {
            cur | provider_bit(p)
        } else {
            cur & !provider_bit(p)
        });
    });
}

fn parse_test_amount(val: &Value) -> Result<f64, String> {
    let raw = match val {
        Value::Null => return Ok(5.0),
        Value::Number(n) => n.as_f64(),
        Value::String(s) if s.trim().is_empty() => return Ok(5.0),
        Value::String(s) => s.trim().parse::<f64>().ok(),
        _ => None,
    };
    let Some(amount) = raw.filter(|v| v.is_finite() && *v > 0.0 && *v <= 1_000_000.0) else {
        return Err(tr("integrations.test.invalid_amount").into());
    };
    if ((amount * 100.0) - (amount * 100.0).round()).abs() > 1e-6 {
        return Err(tr("integrations.test.invalid_amount").into());
    }
    Ok((amount * 100.0).round() / 100.0)
}

fn format_money(amount: f64, currency: &str) -> String {
    let cur = currency.trim();
    if cur.is_empty() {
        format!("{amount:.2}")
    } else {
        format!("{cur} {amount:.2}")
    }
}

fn provider_channel_label(engine: &Engine, provider: Provider) -> String {
    let config = engine.config();
    let oauth_name = config
        .donations
        .oauth(provider)
        .account
        .as_ref()
        .map(|a| a.name.trim().to_owned())
        .filter(|n| !n.is_empty());
    let live_name = engine
        .donations
        .borrow()
        .verified_identity(provider)
        .map(|(_, n)| n.trim().to_owned())
        .filter(|n| !n.is_empty());
    live_name
        .or(oauth_name)
        .unwrap_or_else(|| tr("integrations.auth.identity_unavailable").into())
}

fn trace_snapshot(engine: &Engine, trace: &TestTrace) -> Value {
    let (completed, failed, pending_count, first_error) = if trace.dispatched && trace.matched > 0 {
        let history = engine.history();
        let mut comp = 0usize;
        let mut fail = 0usize;
        let mut err: Option<String> = None;
        for rec in history.iter() {
            if rec.arg("testCorrelationId").as_ref().and_then(Value::as_str) == Some(trace.id.as_str()) {
                if rec.outcome.errors == 0 {
                    comp += 1;
                } else {
                    fail += 1;
                    if err.is_none() {
                        err = rec
                            .outcome
                            .error
                            .as_deref()
                            .map(|e| crate::donations::redact_secrets(e, None));
                    }
                }
            }
        }
        (comp, fail, trace.matched.saturating_sub(comp + fail), err)
    } else {
        (0, 0, 0, None)
    };
    let overall = if !trace.dispatched {
        trace.status.as_str()
    } else if trace.matched == 0 {
        "no_match"
    } else if pending_count > 0 {
        "pending"
    } else if failed == 0 {
        "passed"
    } else if completed > 0 {
        "partial_failure"
    } else {
        "failed"
    };
    let result_label = match overall {
        "awaiting_confirmation" => tr("integrations.test.awaiting"),
        "cancelled" => tr("dialogs.cancel"),
        "no_match" => tr("integrations.test.no_match"),
        "pending" => tr("integrations.test.pending"),
        "passed" => tr("integrations.test.passed"),
        "partial_failure" => tr("integrations.test.partial_failure"),
        _ => tr("integrations.test.failed"),
    };
    let stages = if !trace.dispatched {
        json!([{"stage": "sample_received", "status": overall, "detail": format_money(trace.amount, trace.currency)}])
    } else {
        json!([
            {"stage": "sample_received", "status": "ok", "detail": format!("Streamerz Test ({})", format_money(trace.amount, trace.currency))},
            {"stage": "normalized", "status": "ok", "triggerCode": trace.trigger_code, "triggerName": trace.trigger_name, "isTest": true},
            {"stage": "matched", "status": if trace.matched > 0 { "ok" } else { "no_match" }, "matched": trace.matched, "skipped": trace.skipped},
            {"stage": "executed", "status": if trace.matched == 0 { "skipped" } else if pending_count > 0 { "pending" } else if failed > 0 { "failed" } else { "ok" }, "completed": completed, "failed": failed, "pending": pending_count, "error": first_error},
            {"stage": "result", "status": overall, "text": result_label}
        ])
    };
    json!({
        "accepted": true,
        "operationId": trace.id,
        "provider": trace.provider.slug(),
        "channel": trace.channel,
        "isTest": true,
        "amount": trace.amount,
        "currency": trace.currency,
        "status": overall,
        "resultText": result_label,
        "matched": trace.matched,
        "skipped": trace.skipped,
        "completed": completed,
        "failed": failed,
        "pending": pending_count,
        "error": first_error,
        "stages": stages,
        "providerDeliveryHint": tr("integrations.test.provider_delivery"),
    })
}

fn push_trace(trace: TestTrace) {
    TEST_TRACES.with_borrow_mut(|q| {
        if q.len() >= 16 {
            q.pop_front();
        }
        q.push_back(trace);
    });
}

fn update_trace(id: &str, f: impl FnOnce(&mut TestTrace)) {
    TEST_TRACES.with_borrow_mut(|q| {
        if let Some(t) = q.iter_mut().find(|t| t.id == id) {
            f(t);
        }
    });
}

fn find_trace(provider: Provider, id: &str) -> Option<TestTrace> {
    TEST_TRACES.with_borrow(|q| {
        if id.is_empty() {
            q.iter().rev().find(|t| t.provider == provider).cloned()
        } else {
            q.iter().find(|t| t.provider == provider && t.id == id).cloned()
        }
    })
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

/// The provider is being turned off: nothing more is waited for.
pub(super) fn leave(service: &str) {
    if let Some(provider) = Provider::from_slug(service) {
        cancel(provider);
        crate::core::status::clear_failure(service);
    }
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
    super::modules::require(engine, provider.slug())?;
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
    if on {
        super::modules::require(engine, provider.slug())?;
    }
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
    engine.donations.borrow_mut().reset_provider(provider);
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
    let method = donations.setup_method(provider);
    let about = match provider {
        Provider::Streamlabs => tr("integrations.streamlabs.about"),
        Provider::StreamElements => tr("integrations.streamelements.about"),
    };
    let mut c = card(slug, "donations", name, (slug, ""), about);
    c["aliases"] = json!(["tips", "alerts", "donations"]);
    let settings = settings_button(&format!("donations_{slug}"), name);
    let locked = crate::secrets::is_locked();
    if locked && !donations.has_credentials(provider) {
        c["state"] = state("locked", tr("integrations.auth.unlock"));
        c["buttons"] = json!([
            primary(button("accounts.unlock", tr("accounts.unlock_logins"), "lock")),
            settings
        ]);
        return c;
    }
    let account = donations.oauth(provider).account.as_ref();
    let (live, session_tips, had_session, verified_name, loyalty_status) = {
        let live = engine.donations.borrow();
        let is_up = match provider {
            Provider::Streamlabs => live.streamlabs.get(),
            Provider::StreamElements => live.streamelements.get(),
        };
        let (tips, had) = live.session_tips(provider);
        let verified = live
            .verified_identity(provider)
            .map(|(_, n)| n.trim().to_owned())
            .filter(|n| !n.is_empty());
        (is_up, tips, had, verified, live.loyalty_status())
    };
    let who = verified_name.or_else(|| account.map(|a| a.name.trim().to_owned()).filter(|n| !n.is_empty()));
    let summary = match (method, who.as_deref()) {
        (AuthMethod::Hosted, Some(who)) => trf("integrations.auth.identity", &[("name", who)]),
        (AuthMethod::LocalApp, Some(who)) => trf("integrations.auth.local_identity", &[("name", who)]),
        (AuthMethod::Token, Some(who)) => trf("integrations.auth.token_identity", &[("name", who)]),
        (AuthMethod::Hosted, None) => tr("integrations.auth.hosted").into(),
        (AuthMethod::LocalApp, None) => tr("integrations.auth.local_app").into(),
        (AuthMethod::Token, None) if provider == Provider::Streamlabs => format!(
            "{} ({})",
            tr("integrations.auth.identity_unavailable"),
            tr("integrations.auth.socket")
        ),
        (AuthMethod::Token, None) => tr("integrations.auth.token").into(),
    };
    let credentials = donations.has_credentials(provider);
    let sign_in_label = trf("integrations.auth.sign_in", &[("service", name)]);
    let mut menu_items = Vec::new();
    if credentials {
        menu_items.push(button(
            &format!("{slug}.test_alert"),
            tr("integrations.test.button"),
            "flask-conical",
        ));
        if provider == Provider::Streamlabs {
            menu_items.push(button(
                "streamlabs.recent_activity",
                tr("integrations.activity.button"),
                "history",
            ));
        } else {
            menu_items.push(button(
                "streamelements.loyalty_lookup",
                tr("integrations.loyalty.button"),
                "search",
            ));
        }
    }
    if credentials || !donations.oauth(provider).client_secret.is_empty() {
        menu_items.push(button(
            &format!("{slug}.forget"),
            tr("integrations.auth.forget"),
            "trash-2",
        ));
    }
    c["menu"] = json!(menu_items);
    if let Some(identity) = who.as_deref() {
        c["identity"] = identity.into();
    } else if credentials && provider == Provider::Streamlabs && method == AuthMethod::Token {
        c["identity"] = tr("integrations.auth.identity_unavailable").into();
    }
    c["method"] = method.id().into();
    if had_session || live {
        let count_str = session_tips.to_string();
        let label = if live {
            trf("integrations.activity.session_tips", &[("count", &count_str)])
        } else {
            trf("integrations.activity.last_session_tips", &[("count", &count_str)])
        };
        c["activity"] = json!({"count": session_tips, "live": live, "label": label});
    }
    if provider == Provider::StreamElements && credentials {
        c["loyalty"] = json!({"status": loyalty_status.id(), "label": tr(loyalty_status.label_key())});
    }
    if pending(provider) {
        c["state"] = state("busy", tr("integrations.auth.wait"));
        c["detail"] = summary.into();
        c["buttons"] = json!([button(&format!("{slug}.cancel"), tr("dialogs.cancel"), "x"), settings]);
        return c;
    }
    if !credentials {
        c["state"] = state("off", tr("conns.off"));
        if method == AuthMethod::Token {
            c["detail"] = if provider == Provider::Streamlabs {
                tr("integrations.auth.socket")
            } else {
                tr("integrations.auth.jwt")
            }
            .into();
            let mut button = primary(button("configure", tr("btn.set_up"), "sliders-horizontal"));
            button["form"] = format!("donations_{slug}").into();
            c["buttons"] = json!([button]);
        } else {
            c["detail"] = if method == AuthMethod::Hosted {
                tr("integrations.auth.hosted_hint").into()
            } else {
                summary.into()
            };
            let sign_in = primary(button(&format!("{slug}.sign_in"), &sign_in_label, "log-in"));
            c["buttons"] = json!([sign_in, settings]);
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
        c["note"] = match provider {
            Provider::Streamlabs => tr("integrations.streamlabs.kick_note"),
            Provider::StreamElements => tr("integrations.streamelements.channel_note"),
        }
        .into();
        let mut buttons = vec![
            button(&format!("{slug}.disconnect"), tr("btn.disconnect"), "unplug"),
            button(
                &format!("{slug}.test_alert"),
                tr("integrations.test.button"),
                "flask-conical",
            ),
        ];
        if provider == Provider::Streamlabs {
            buttons.push(button(
                "streamlabs.recent_activity",
                tr("integrations.activity.button"),
                "history",
            ));
        } else {
            let mut lookup = button(
                "streamelements.loyalty_lookup",
                tr("integrations.loyalty.button"),
                "search",
            );
            if matches!(
                loyalty_status,
                crate::donations::auth::LoyaltyStatus::Disabled
                    | crate::donations::auth::LoyaltyStatus::PermissionNeeded
            ) {
                lookup["disabled"] = true.into();
                lookup["tip"] = tr(loyalty_status.label_key()).into();
            }
            buttons.push(lookup);
        }
        buttons.push(settings);
        c["buttons"] = json!(buttons);
        return c;
    }
    if let Some(failure) = super::status::failure(slug) {
        let refused = failure["kind"] == "handshake";
        c["state"] = json!({
            "health": "attention",
            "text": if refused { tr("integrations.auth.token_refused") } else { tr("integrations.attention") },
            "tip": failure["text"]
        });
        c["note"] = if refused && method == AuthMethod::Token {
            match provider {
                Provider::Streamlabs => tr("integrations.streamlabs.token_refused").into(),
                Provider::StreamElements => tr("integrations.streamelements.token_refused").into(),
            }
        } else {
            failure["text"].clone()
        };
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
    let mut cards = vec![
        spotify_card(engine),
        pear_card(engine),
        alerts_card(engine, Provider::Streamlabs),
        alerts_card(engine, Provider::StreamElements),
        donordrive_card(engine),
        signed_webhook_card(engine, "kofi"),
        signed_webhook_card(engine, "patreon"),
    ];
    cards.retain(|card| engine.uses(card["id"].as_str().unwrap_or_default()));
    cards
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

/// Run one button of the Integrations page (without extra request fields).
pub fn act(engine: &Rc<Engine>, action: &str) -> Result<Value, String> {
    act_req(engine, &json!({"action": action}))
}

/// Run one Integrations page action, reading optional `itemId` and `value` from `req`.
pub fn act_req(engine: &Rc<Engine>, req: &Value) -> Result<Value, String> {
    let action = req["action"].as_str().unwrap_or_default();
    let item_id = req["itemId"].as_str().unwrap_or_default();
    let value = &req["value"];
    let accepted = Ok(json!({"accepted": true}));
    if action == "clear_search" {
        return accepted;
    }
    if action == "accounts.unlock" {
        return super::accounts::act(engine, "accounts", "unlock", "");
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
        "open_token_page" => {
            let url = provider.token_page_url();
            #[cfg(not(test))]
            crate::oauth::open_browser(url);
            Ok(json!({"accepted": true, "url": url}))
        }
        "open_app_page" => {
            let url = provider.app_page_url();
            #[cfg(not(test))]
            crate::oauth::open_browser(url);
            Ok(json!({"accepted": true, "url": url}))
        }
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
        "test_alert" => start_test_alert(engine, provider, value),
        "test_result" => {
            let trace = find_trace(provider, item_id).ok_or_else(|| tr("integrations.test.not_found").to_owned())?;
            Ok(trace_snapshot(engine, &trace))
        }
        "recent_activity" if provider == Provider::Streamlabs => streamlabs_recent_activity(engine),
        "loyalty_lookup" if provider == Provider::StreamElements => {
            streamelements_loyalty_lookup(engine, item_id, value)
        }
        _ => Err(format!("integrations has no action {action}")),
    }
}

fn start_test_alert(engine: &Rc<Engine>, provider: Provider, value: &Value) -> Result<Value, String> {
    if crate::secrets::is_locked() {
        return Err(tr("preflight.issue.keyring_locked").into());
    }
    if !engine.config().donations.has_credentials(provider) {
        return Err(trf("integrations.auth.nothing_saved", &[("service", provider.name())]));
    }
    if test_busy(provider) {
        return Err(tr("integrations.test.busy").into());
    }
    let amount = parse_test_amount(&value["amount"])?;
    let channel = provider_channel_label(engine, provider);
    let seq = TEST_SERIAL.with(|s| {
        let next = s.get() + 1;
        s.set(next);
        next
    });
    let op_id = format!("{}-test-{seq}", provider.slug());
    let trace = TestTrace {
        id: op_id.clone(),
        provider,
        amount,
        currency: "USD",
        status: "awaiting_confirmation".into(),
        trigger_code: if provider == Provider::Streamlabs {
            crate::donations::T_SL_DONATION
        } else {
            crate::donations::T_SE_TIP
        },
        trigger_name: String::new(),
        matched: 0,
        skipped: 0,
        dispatched: false,
        channel: channel.clone(),
    };
    push_trace(trace);
    set_test_busy(provider, true);
    let formatted = format_money(amount, "USD");
    let test_message = tr("integrations.test.message");
    let prompt_rx = super::prompts::report(super::prompts::Report {
        title: trf("integrations.test.title", &[("service", provider.name())]),
        text: tr("integrations.test.warning").into(),
        groups: vec![json!({
            "title": tr("integrations.test.details"),
            "rows": [
                {"label": tr("integrations.test.provider"), "value": provider.name()},
                {"label": tr("integrations.test.channel"), "value": channel},
                {"label": tr("integrations.test.sender"), "value": "Streamerz Test"},
                {"label": tr("integrations.test.amount"), "value": formatted},
                {"label": tr("integrations.test.message_label"), "value": test_message},
            ]
        })],
        yes: tr("integrations.test.run").into(),
        blocked: false,
    });
    crate::host::prompts_changed();
    let engine_ref = engine.clone();
    let op_id_task = op_id.clone();
    tokio::task::spawn_local(async move {
        let approved = prompt_rx.await.unwrap_or(false);
        if !approved {
            update_trace(&op_id_task, |t| t.status = "cancelled".into());
            set_test_busy(provider, false);
            crate::host::changed();
            return;
        }
        let (code, trigger_name, matched, skipped) = crate::donations::dispatch_local_test(
            &engine_ref,
            provider,
            amount,
            &op_id_task,
            tr("integrations.test.message"),
        );
        update_trace(&op_id_task, |t| {
            t.trigger_code = code;
            t.trigger_name = trigger_name.to_owned();
            t.matched = matched;
            t.skipped = skipped;
            t.dispatched = true;
            t.status = if matched == 0 {
                "no_match".into()
            } else {
                "pending".into()
            };
        });
        // Give synchronous/local action steps one turn to record completion in history.
        tokio::task::yield_now().await;
        set_test_busy(provider, false);
        if let Some(trace) = find_trace(provider, &op_id_task) {
            let snap = trace_snapshot(&engine_ref, &trace);
            let rows: Vec<Value> = snap["stages"]
                .as_array()
                .cloned()
                .unwrap_or_default()
                .into_iter()
                .map(|st| {
                    let stage = st["stage"].as_str().unwrap_or_default();
                    let status = st["status"].as_str().unwrap_or_default();
                    json!({"label": stage, "value": status})
                })
                .collect();
            drop(super::prompts::report(super::prompts::Report {
                title: trf("integrations.test.result_title", &[("service", provider.name())]),
                text: format!(
                    "{}\n{}",
                    snap["resultText"].as_str().unwrap_or_default(),
                    tr("integrations.test.provider_delivery")
                ),
                groups: vec![json!({"title": tr("integrations.test.stages"), "rows": rows})],
                yes: String::new(),
                blocked: false,
            }));
            crate::host::prompts_changed();
        }
        crate::host::changed();
    });
    Ok(json!({
        "accepted": true,
        "operationId": op_id,
        "provider": provider.slug(),
        "status": "awaiting_confirmation",
        "amount": amount,
        "currency": "USD",
    }))
}

fn streamlabs_recent_activity(engine: &Rc<Engine>) -> Result<Value, String> {
    if crate::secrets::is_locked() {
        return Err(tr("preflight.issue.keyring_locked").into());
    }
    if !engine.config().donations.has_credentials(Provider::Streamlabs) {
        return Err(trf("integrations.auth.nothing_saved", &[("service", "Streamlabs")]));
    }
    let (count, records) = {
        let live = engine.donations.borrow();
        (live.session_tips(Provider::Streamlabs).0, live.sl_recent_activity())
    };
    let rows: Vec<Value> = records
        .iter()
        .map(|rec| {
            let time = crate::fmt::shown_time(&crate::fmt::local_time(rec.timestamp));
            let amount_text = rec.amount.map(|a| format_money(a, &rec.currency)).unwrap_or_default();
            let kind_label = if rec.is_test {
                format!("{} ({})", rec.event_type, tr("integrations.activity.test_tag"))
            } else {
                rec.event_type.clone()
            };
            let result = if rec.matched > 0 {
                trf("integrations.activity.matched", &[("count", &rec.matched.to_string())])
            } else {
                tr("integrations.test.no_match").into()
            };
            json!({
                "time": time,
                "timestamp": rec.timestamp,
                "type": rec.event_type,
                "label": kind_label,
                "amount": rec.amount,
                "currency": rec.currency,
                "amountText": amount_text,
                "isTest": rec.is_test,
                "matched": rec.matched,
                "result": result,
                "source": rec.source,
            })
        })
        .collect();
    let report_rows: Vec<Value> = rows
        .iter()
        .map(|r| {
            json!({
                "label": format!("{} - {}", r["time"].as_str().unwrap_or_default(), r["label"].as_str().unwrap_or_default()),
                "value": format!("{} ({})", r["amountText"].as_str().unwrap_or_default(), r["result"].as_str().unwrap_or_default()),
            })
        })
        .collect();
    drop(super::prompts::report(super::prompts::Report {
        title: tr("integrations.activity.title").into(),
        text: if rows.is_empty() {
            tr("integrations.activity.empty").into()
        } else {
            trf("integrations.activity.session_tips", &[("count", &count.to_string())])
        },
        groups: if report_rows.is_empty() {
            Vec::new()
        } else {
            vec![json!({"title": tr("integrations.activity.button"), "rows": report_rows})]
        },
        yes: String::new(),
        blocked: false,
    }));
    crate::host::prompts_changed();
    Ok(json!({
        "accepted": true,
        "provider": "streamlabs",
        "sessionTips": count,
        "records": rows,
    }))
}

fn streamelements_loyalty_lookup(engine: &Rc<Engine>, item_id: &str, value: &Value) -> Result<Value, String> {
    use crate::donations::auth::{self, LoyaltyStatus};
    if crate::secrets::is_locked() {
        return Err(tr("preflight.issue.keyring_locked").into());
    }
    let donations = engine.config().donations.clone();
    if !donations.has_credentials(Provider::StreamElements) {
        return Err(trf("integrations.auth.nothing_saved", &[("service", "StreamElements")]));
    }
    let current_status = engine.donations.borrow().loyalty_status();
    if current_status == LoyaltyStatus::Disabled {
        return Err(tr("integrations.loyalty.disabled").into());
    }
    if current_status == LoyaltyStatus::PermissionNeeded {
        return Err(tr("integrations.loyalty.permission_needed").into());
    }
    let raw_viewer = value["viewer"]
        .as_str()
        .or_else(|| (!item_id.is_empty()).then_some(item_id));
    let channel_label = provider_channel_label(engine, Provider::StreamElements);
    let Some(raw_viewer) = raw_viewer else {
        // Interactive path from GPUI: ask for the viewer name in a prompt, then run the read-only lookup.
        let prompt = super::prompts::input(
            tr("integrations.loyalty.title").into(),
            trf("integrations.loyalty.prompt", &[("channel", &channel_label)]),
            String::new(),
        );
        crate::host::prompts_changed();
        let engine_ref = engine.clone();
        tokio::task::spawn_local(async move {
            if let Ok(Some(entered)) = prompt.await {
                if let Err(err) = run_loyalty_lookup_async(&engine_ref, &entered, auth::SE_API_BASE).await {
                    super::prompts::notice(tr("integrations.loyalty.title").into(), err);
                    crate::host::prompts_changed();
                }
            }
        });
        return Ok(json!({"accepted": true, "prompt": true}));
    };
    let viewer = auth::validate_loyalty_viewer(raw_viewer)?;
    let engine_ref = engine.clone();
    let viewer_task = viewer.clone();
    tokio::task::spawn_local(async move {
        let _ = run_loyalty_lookup_async(&engine_ref, &viewer_task, auth::SE_API_BASE).await;
    });
    Ok(json!({
        "accepted": true,
        "pending": true,
        "provider": "streamelements",
        "channel": channel_label,
        "viewer": viewer,
    }))
}

pub(crate) async fn run_loyalty_lookup_async(
    engine: &Rc<Engine>,
    raw_viewer: &str,
    base_url: &str,
) -> Result<Value, String> {
    use crate::donations::auth::{self, LoyaltyLookup, LoyaltyStatus};
    let viewer = auth::validate_loyalty_viewer(raw_viewer)?;
    let donations = engine.config().donations.clone();
    let method = donations.method(Provider::StreamElements);
    let expected_key = engine
        .donations
        .borrow()
        .account_key(Provider::StreamElements)
        .to_owned();
    let (token, is_oauth) = match method {
        AuthMethod::Token => {
            let tok = donations.legacy_token(Provider::StreamElements).to_owned();
            if tok.is_empty() {
                return Err(trf("integrations.auth.nothing_saved", &[("service", "StreamElements")]));
            }
            (tok, false)
        }
        AuthMethod::Hosted | AuthMethod::LocalApp => {
            let tok = auth::access_token(engine, Provider::StreamElements, false)
                .await
                .map_err(|_| tr("integrations.loyalty.permission_needed").to_owned())?;
            (tok, true)
        }
    };
    // Resolve verified channel ID (never trust an unverified JWT claim).
    let mut channel_id = engine
        .donations
        .borrow()
        .verified_identity(Provider::StreamElements)
        .map(|(id, _)| id.clone())
        .filter(|id| !id.is_empty())
        .or_else(|| {
            donations
                .oauth(Provider::StreamElements)
                .account
                .as_ref()
                .map(|a| a.id.clone())
                .filter(|id| !id.is_empty())
        });
    if channel_id.is_none() {
        if let Ok(profile) = auth::fetch_se_channel(base_url, &token, is_oauth).await {
            let mut live = engine.donations.borrow_mut();
            if !live.set_verified_identity(
                Provider::StreamElements,
                &expected_key,
                profile.id.clone(),
                profile.name,
            ) {
                return Err(tr("integrations.loyalty.stale").into());
            }
            if let Some(enabled) = profile.loyalty_enabled {
                live.set_loyalty_status(if enabled {
                    LoyaltyStatus::Enabled
                } else {
                    LoyaltyStatus::Disabled
                });
            }
            channel_id = (!profile.id.is_empty()).then_some(profile.id);
        }
    }
    let Some(channel_id) = channel_id else {
        return Err(tr("integrations.loyalty.no_channel").into());
    };
    let outcome = auth::lookup_loyalty_at(base_url, &token, is_oauth, &channel_id, &viewer).await;
    // Discard stale responses if the active credential changed while awaiting.
    if engine.donations.borrow().account_key(Provider::StreamElements) != expected_key {
        return Err(tr("integrations.loyalty.stale").into());
    }
    let (status_key, payload) = match &outcome {
        LoyaltyLookup::Found {
            viewer: name,
            points,
            points_alltime,
            rank,
        } => {
            let mut rows = vec![
                json!({"label": tr("integrations.loyalty.viewer"), "value": name}),
                json!({"label": tr("integrations.loyalty.points"), "value": points.to_string()}),
            ];
            if let Some(rank) = rank {
                rows.push(json!({"label": tr("integrations.loyalty.rank"), "value": format!("#{rank}")}));
            }
            drop(super::prompts::report(super::prompts::Report {
                title: tr("integrations.loyalty.title").into(),
                text: provider_channel_label(engine, Provider::StreamElements),
                groups: vec![json!({"title": tr("integrations.loyalty.result"), "rows": rows})],
                yes: String::new(),
                blocked: false,
            }));
            crate::host::prompts_changed();
            (
                "found",
                json!({
                    "accepted": true,
                    "status": "found",
                    "channelId": channel_id,
                    "viewer": name,
                    "points": points,
                    "pointsAlltime": points_alltime,
                    "rank": rank,
                }),
            )
        }
        LoyaltyLookup::ViewerAbsent { viewer: name } => (
            "viewer_absent",
            json!({"accepted": true, "status": "viewer_absent", "channelId": channel_id, "viewer": name, "message": tr("integrations.loyalty.viewer_absent")}),
        ),
        LoyaltyLookup::LoyaltyDisabled => {
            engine
                .donations
                .borrow_mut()
                .set_loyalty_status(LoyaltyStatus::Disabled);
            crate::host::changed();
            (
                "loyalty_disabled",
                json!({"accepted": true, "status": "loyalty_disabled", "channelId": channel_id, "message": tr("integrations.loyalty.disabled")}),
            )
        }
        LoyaltyLookup::AccessDenied => {
            engine
                .donations
                .borrow_mut()
                .set_loyalty_status(LoyaltyStatus::PermissionNeeded);
            crate::host::changed();
            (
                "access_denied",
                json!({"accepted": true, "status": "access_denied", "channelId": channel_id, "message": tr("integrations.loyalty.permission_needed")}),
            )
        }
        LoyaltyLookup::RateLimited => (
            "rate_limited",
            json!({"accepted": true, "status": "rate_limited", "channelId": channel_id, "message": tr("integrations.loyalty.rate_limited")}),
        ),
        LoyaltyLookup::Unavailable(why) => {
            engine
                .donations
                .borrow_mut()
                .set_loyalty_status(LoyaltyStatus::Unavailable);
            crate::host::changed();
            (
                "unavailable",
                json!({"accepted": true, "status": "unavailable", "channelId": channel_id, "message": why}),
            )
        }
    };
    if status_key != "found" {
        drop(super::prompts::report(super::prompts::Report {
            title: tr("integrations.loyalty.title").into(),
            text: payload["message"].as_str().unwrap_or_default().to_owned(),
            groups: Vec::new(),
            yes: String::new(),
            blocked: false,
        }));
        crate::host::prompts_changed();
    }
    Ok(payload)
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
    fn a_build_without_hosted_sign_in_opens_local_setup() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let e = crate::engine::tests::engine(json!({"actions":[]}));
            for provider in [Provider::Streamlabs, Provider::StreamElements] {
                if provider.hosted().is_some() {
                    continue; // a build made with the client IDs
                }
                let card = alerts_card(&e, provider);
                assert_eq!(card["detail"], tr("integrations.auth.jwt"));
                assert!(card["note"].is_null(), "{card}");
                assert_eq!(card["buttons"][0]["form"], format!("donations_{}", provider.slug()));
                assert_ne!(card["buttons"][0]["enabled"], false);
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
            assert_eq!(fresh["buttons"][0]["form"], "donations_streamlabs");
            assert_eq!(
                engine.config().donations.setup_method(Provider::Streamlabs),
                AuthMethod::Token
            );
            assert!(!engine.config().donations.wants(Provider::Streamlabs));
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

    #[test]
    fn test_alert_pipeline_activity_ring_and_redemption_work_end_to_end() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let mut matched_action = crate::engine::tests::action("sl-match", "SL Match", json!([]));
            matched_action["triggers"] = json!([{"type": crate::donations::T_SL_DONATION, "min": 5.0, "max": 20.0}]);
            let mut skipped_action = crate::engine::tests::action("sl-skip", "SL Skip", json!([]));
            skipped_action["triggers"] = json!([{"type": crate::donations::T_SL_DONATION, "min": 50.0}]);
            let mut se_redeem = crate::engine::tests::action("se-redeem", "SE Redeem", json!([]));
            se_redeem["triggers"] = json!([{"type": crate::donations::T_SE_REDEMPTION}]);
            let engine = crate::engine::tests::engine(json!({"actions": [matched_action, skipped_action, se_redeem]}));
            engine.change(|c| {
                c.donations.streamlabs_token = "opaque-socket-token-12345".into();
                c.donations.streamlabs.method = Some(AuthMethod::Token);
                c.donations.streamlabs.enabled = Some(false);
                c.donations.streamelements_token = "eyJhbGciOi.eyJzdWIiOiIxIn0.sig_123".into();
                c.donations.streamelements.method = Some(AuthMethod::Token);
                c.donations.streamelements.enabled = Some(false);
            });
            // Allowlisted destination buttons return exact provider URLs.
            assert_eq!(
                act(&engine, "streamlabs.open_token_page").unwrap()["url"],
                Provider::Streamlabs.token_page_url()
            );
            assert_eq!(
                act(&engine, "streamelements.open_app_page").unwrap()["url"],
                Provider::StreamElements.app_page_url()
            );
            // Invalid amount is refused before opening any confirmation.
            assert!(act_req(
                &engine,
                &json!({"action": "streamlabs.test_alert", "value": {"amount": -1}})
            )
            .is_err());
            assert!(act_req(
                &engine,
                &json!({"action": "streamlabs.test_alert", "value": {"amount": 1.234}})
            )
            .is_err());
            // Opening a test alert requires confirmation and dispatches nothing until approved.
            let started = act_req(
                &engine,
                &json!({"action": "streamlabs.test_alert", "value": {"amount": 10.0}}),
            )
            .unwrap();
            let op_id = started["operationId"].as_str().unwrap().to_owned();
            assert_eq!(started["status"], "awaiting_confirmation");
            assert!(engine.history().is_empty(), "no dispatch before confirmation");
            // Duplicate submission while waiting is rejected.
            assert!(act_req(&engine, &json!({"action": "streamlabs.test_alert"})).is_err());
            // Approve the confirmation prompt.
            let prompt = super::super::prompts::list().into_iter().last().unwrap();
            super::super::prompts::answer(prompt.id, json!(true)).unwrap();
            crate::engine::tests::settle().await;
            let result = act_req(&engine, &json!({"action": "streamlabs.test_result", "itemId": op_id})).unwrap();
            assert_eq!(result["status"], "passed");
            assert_eq!(result["isTest"], true);
            assert_eq!(result["matched"], 1);
            assert_eq!(result["skipped"], 1);
            assert_eq!(result["completed"], 1);
            assert_eq!(result["failed"], 0);
            // Test alerts must NOT increment session tip counter, but DO appear in recent activity tagged Test.
            assert_eq!(engine.donations.borrow().session_tips(Provider::Streamlabs).0, 0);
            let act_res = act(&engine, "streamlabs.recent_activity").unwrap();
            assert_eq!(act_res["sessionTips"], 0);
            assert_eq!(act_res["records"][0]["isTest"], true);
            // 25 live donations cap ring at 20 while counter stays exact (25).
            for i in 0..25 {
                crate::donations::handle_streamlabs(
                    &engine,
                    "donation",
                    &json!({"from": format!("Donor{i}"), "amount": 2.0, "currency": "USD", "message": "secret-donor-msg"}),
                );
            }
            assert_eq!(engine.donations.borrow().session_tips(Provider::Streamlabs).0, 25);
            let act_res = act(&engine, "streamlabs.recent_activity").unwrap();
            assert_eq!(act_res["records"].as_array().unwrap().len(), 20);
            assert!(!act_res.to_string().contains("secret-donor-msg"));
            // StreamElements store redemption trigger parses and fires 1206.
            crate::donations::handle_streamelements(
                &engine,
                "redemption",
                &json!({"username": "Buyer", "redemption": "VIP Hat", "amount": 500, "message": "yay", "_id": "r1"}),
            );
            crate::engine::tests::settle().await;
            assert!(engine.history().iter().any(|h| h.name == "SE Redeem"
                && h.args()["redemptionItem"] == "VIP Hat"
                && h.args()["redemptionAmount"] == 500.0));
            for prompt in super::super::prompts::list() {
                let _ = super::super::prompts::answer(prompt.id, Value::Null);
            }
        });
    }
}

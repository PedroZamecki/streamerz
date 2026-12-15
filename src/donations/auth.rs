//! Signing in to Streamlabs and StreamElements with OAuth2, three ways:
//! - Via Streamerz: the provider's public Streamerz app. Only the code exchange and refreshes pass
//!   through the Streamerz sign-in service, which adds the app secret and stores nothing.
//! - Your own app: the user's client ID and secret, talking to the provider alone.
//! - Legacy token: a token pasted from the provider's dashboard (no OAuth at all).
//!
//! The browser comes back to a fixed loopback address, so it can be registered with the provider.

use super::{AuthMethod, DonationAccount, DonationOAuth, DonationToken};
use crate::engine::Engine;
use serde_json::{json, Value};
use std::rc::Rc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Provider {
    Streamlabs,
    StreamElements,
}

/// The public client ID of the Streamerz Streamlabs app.
const STREAMLABS_CLIENT_ID: &str = "01a26a7e-40f8-7167-9e35-0de9c6392bc4";

impl Provider {
    pub const ALL: [Provider; 2] = [Provider::Streamlabs, Provider::StreamElements];

    pub fn slug(self) -> &'static str {
        match self {
            Provider::Streamlabs => "streamlabs",
            Provider::StreamElements => "streamelements",
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Provider::Streamlabs => "Streamlabs",
            Provider::StreamElements => "StreamElements",
        }
    }
    pub fn from_slug(slug: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.slug() == slug)
    }
    /// The fixed loopback port the browser comes back to (register its redirect URL with your app).
    pub fn port(self) -> u16 {
        match self {
            Provider::Streamlabs => 45565,
            Provider::StreamElements => 45566,
        }
    }
    pub fn redirect(self) -> String {
        format!("http://127.0.0.1:{}/callback", self.port())
    }
    /// Exact allowlisted dashboard destination for copying a legacy token.
    pub fn token_page_url(self) -> &'static str {
        match self {
            Provider::Streamlabs => "https://streamlabs.com/dashboard#/settings/api-settings",
            Provider::StreamElements => "https://streamelements.com/dashboard/account/channels",
        }
    }
    /// Exact allowlisted app registration / OAuth documentation page.
    pub fn app_page_url(self) -> &'static str {
        match self {
            Provider::Streamlabs => "https://streamlabs.com/dashboard#/oauth-clients/register",
            Provider::StreamElements => "https://github.com/StreamElements/api-docs/blob/main/docs/OAuth2.md",
        }
    }
    fn authorize_base(self) -> &'static str {
        match self {
            Provider::Streamlabs => "https://streamlabs.com/api/v2.0/authorize",
            Provider::StreamElements => "https://api.streamelements.com/oauth2/authorize",
        }
    }
    pub fn token_url(self) -> &'static str {
        match self {
            Provider::Streamlabs => "https://streamlabs.com/api/v2.0/token",
            Provider::StreamElements => "https://api.streamelements.com/oauth2/token",
        }
    }
    pub fn scopes(self) -> &'static str {
        match self {
            Provider::Streamlabs => "socket.token",
            Provider::StreamElements => "channel:read tips:read activities:read",
        }
    }
    /// The public client ID of the Streamerz app for this provider (its secret lives only in the
    /// Streamerz API). A dev build may point at another app through the environment.
    fn public_client_id(self) -> &'static str {
        let (built_in, dev) = match self {
            Provider::Streamlabs => (STREAMLABS_CLIENT_ID, option_env!("STREAMERZ_STREAMLABS_CLIENT_ID")),
            Provider::StreamElements => ("", option_env!("STREAMERZ_STREAMELEMENTS_CLIENT_ID")),
        };
        match dev.filter(|id| crate::brand::IS_DEV && !id.trim().is_empty()) {
            Some(id) => id.trim(),
            None => built_in,
        }
    }
    /// The Streamerz app's client ID and the sign-in service's address, when this build has both.
    pub fn hosted(self) -> Option<(&'static str, String)> {
        let id = self.public_client_id();
        let origin = crate::cloud::origin()?;
        (!id.is_empty()).then(|| (id, format!("{origin}/api/v1/{}", self.slug())))
    }
}

/// Where a token request goes: the Streamerz sign-in service (JSON, no secret from here) or the
/// provider itself (a form with the user's own app).
#[derive(Debug, PartialEq)]
pub enum TokenRequest {
    Helper {
        url: String,
        body: Value,
    },
    Direct {
        url: &'static str,
        form: Vec<(&'static str, String)>,
    },
}

/// RFC 3986 percent-encoding for OAuth query parameters and socket URLs (`%20` for spaces).
fn percent_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// The browser address that asks the user to approve access.
pub fn authorize_url(provider: Provider, client_id: &str, redirect: &str, state: &str) -> String {
    let e = percent_encode;
    format!(
        "{}?response_type=code&client_id={}&redirect_uri={}&scope={}&state={}",
        provider.authorize_base(),
        e(client_id),
        e(redirect),
        e(provider.scopes()),
        e(state)
    )
}

/// The client ID a sign-in with `method` uses, or why it can't start.
pub fn client_id(provider: Provider, method: AuthMethod, oauth: &DonationOAuth) -> Result<String, String> {
    match method {
        AuthMethod::Hosted => provider
            .hosted()
            .map(|(id, _)| id.to_owned())
            .ok_or_else(|| hosted_missing(provider)),
        AuthMethod::LocalApp => {
            if oauth.client_id.trim().is_empty() || oauth.client_secret.trim().is_empty() {
                Err(crate::i18n::trf(
                    "integrations.auth.need_app",
                    &[("service", provider.name())],
                ))
            } else {
                Ok(oauth.client_id.trim().to_owned())
            }
        }
        AuthMethod::Token => Err(crate::i18n::tr("integrations.auth.no_sign_in").into()),
    }
}

pub fn hosted_missing(provider: Provider) -> String {
    crate::i18n::trf("integrations.auth.hosted_missing", &[("service", provider.name())])
}

/// Providers whose Streamerz app the Streamerz API said isn't available, at the last check this run
/// (one bit each). Read by the cards; a new sign-in checks again.
static NOT_READY: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

fn ready_bit(provider: Provider) -> u8 {
    match provider {
        Provider::Streamlabs => 1,
        Provider::StreamElements => 2,
    }
}

fn remember_ready(provider: Provider, ready: bool) {
    use std::sync::atomic::Ordering::Relaxed;
    if ready {
        NOT_READY.fetch_and(!ready_bit(provider), Relaxed);
    } else {
        NOT_READY.fetch_or(ready_bit(provider), Relaxed);
    }
}

/// Whether the last check found the Streamerz app for `provider` unavailable.
pub fn hosted_pending(provider: Provider) -> bool {
    NOT_READY.load(std::sync::atomic::Ordering::Relaxed) & ready_bit(provider) != 0
}

pub fn hosted_pending_text(provider: Provider) -> String {
    crate::i18n::trf("integrations.auth.hosted_pending", &[("service", provider.name())])
}

/// Whether a `/api/v1/capabilities` reply says the helper for `provider` can sign in now. An older
/// API without the route (404) has no helper either.
fn capabilities_allow(provider: Provider, status: u16, body: &[u8]) -> bool {
    (200..300).contains(&status)
        && serde_json::from_slice::<Value>(body)
            .ok()
            .and_then(|v| v["helpers"][provider.slug()].as_bool())
            == Some(true)
}

/// Before the browser opens: ask the Streamerz API once whether its app for `provider` can sign in,
/// so a login that can only fail (the provider still reviewing the app) is never started.
pub async fn hosted_ready(provider: Provider) -> Result<(), String> {
    let origin = crate::cloud::origin().ok_or_else(|| hosted_missing(provider))?;
    let headers = [("Accept".to_string(), "application/json".to_string())];
    let reply = crate::http::request("GET", &format!("{origin}/api/v1/capabilities"), &headers, b"")
        .await
        .map_err(|_| crate::i18n::trf("integrations.auth.hosted_offline", &[("service", provider.name())]))?;
    let ready = capabilities_allow(provider, reply.status, &reply.body);
    remember_ready(provider, ready);
    if ready {
        Ok(())
    } else {
        Err(hosted_pending_text(provider))
    }
}

/// Exchanging the browser's code for tokens. The user's own app never reaches the Streamerz service,
/// and the Streamerz service never gets a secret from here.
pub fn exchange_request(
    provider: Provider,
    method: AuthMethod,
    oauth: &DonationOAuth,
    code: &str,
    redirect: &str,
) -> Result<TokenRequest, String> {
    match method {
        AuthMethod::Hosted => {
            let (_, helper) = provider.hosted().ok_or_else(|| hosted_missing(provider))?;
            Ok(TokenRequest::Helper {
                url: format!("{helper}/token"),
                body: json!({"code": code, "redirect_uri": redirect}),
            })
        }
        AuthMethod::LocalApp => Ok(TokenRequest::Direct {
            url: provider.token_url(),
            form: vec![
                ("grant_type", "authorization_code".into()),
                ("client_id", oauth.client_id.trim().into()),
                ("client_secret", oauth.client_secret.trim().into()),
                ("redirect_uri", redirect.into()),
                ("code", code.into()),
            ],
        }),
        AuthMethod::Token => Err(crate::i18n::tr("integrations.auth.no_sign_in").into()),
    }
}

/// Renewing an access token: through the Streamerz service for its own app, else with the provider.
pub fn refresh_request(
    provider: Provider,
    oauth: &DonationOAuth,
    token: &DonationToken,
) -> Result<TokenRequest, String> {
    if token.managed {
        let (_, helper) = provider.hosted().ok_or_else(|| hosted_missing(provider))?;
        return Ok(TokenRequest::Helper {
            url: format!("{helper}/refresh"),
            body: json!({"refresh_token": token.refresh_token}),
        });
    }
    Ok(TokenRequest::Direct {
        url: provider.token_url(),
        form: vec![
            ("grant_type", "refresh_token".into()),
            ("client_id", oauth.client_id.trim().into()),
            ("client_secret", oauth.client_secret.trim().into()),
            ("refresh_token", token.refresh_token.clone()),
        ],
    })
}

/// Sends a token request over HTTP.
pub async fn send(request: TokenRequest) -> Result<crate::oauth::Token, String> {
    match request {
        TokenRequest::Helper { url, body } => crate::oauth::token_json(&url, &body).await,
        TokenRequest::Direct { url, form } => {
            let form: Vec<(&str, &str)> = form.iter().map(|(k, v)| (*k, v.as_str())).collect();
            crate::oauth::token(url, &form).await
        }
    }
}

/// A token endpoint's error without its body (which may echo what was sent).
pub fn token_error(provider: Provider, error: &str) -> String {
    let status = error
        .strip_prefix("token request failed (HTTP ")
        .and_then(|s| s.split_once(')'))
        .and_then(|(code, _)| code.parse::<u16>().ok());
    match status {
        Some(code) => format!("{}: sign-in refused (HTTP {code})", provider.name()),
        None => format!("{}: sign-in failed", provider.name()),
    }
}

/// The StreamElements socket's authenticate message: `oauth2` for a signed-in account, `jwt` for a
/// legacy token.
pub fn se_hello(method: &str, token: &str) -> String {
    format!("42{}", json!(["authenticate", {"method": method, "token": token}]))
}

/// The Streamlabs socket address for a socket token.
pub fn streamlabs_socket_url(socket_token: &str) -> String {
    format!(
        "wss://sockets.streamlabs.com/socket.io/?token={}&EIO=3&transport=websocket",
        percent_encode(socket_token)
    )
}

pub const SL_SOCKET_TOKEN_URL: &str = "https://streamlabs.com/api/v2.0/socket/token";

/// Why a connection couldn't be prepared: worth trying again later, or not until the user acts.
#[derive(Debug, PartialEq)]
pub enum Fail {
    Retry(String),
    Stop(String),
}

/// The answer of Streamlabs' socket token request.
pub fn parse_socket_token(status: u16, body: &[u8]) -> Result<String, Fail> {
    let v: Value = serde_json::from_slice(body).unwrap_or_default();
    match status {
        200..=299 => v["socket_token"]
            .as_str()
            .filter(|t| !t.is_empty())
            .map(str::to_owned)
            .ok_or_else(|| Fail::Retry("Streamlabs: no socket token in the answer".into())),
        401 | 403 => Err(Fail::Stop(format!(
            "Streamlabs: the sign-in was refused (HTTP {status})"
        ))),
        _ => Err(Fail::Retry(format!(
            "Streamlabs: socket token request failed (HTTP {status})"
        ))),
    }
}

/// Signs in through the browser with `method`; the account and the tokens it got.
pub async fn login(
    oauth: &DonationOAuth,
    provider: Provider,
    method: AuthMethod,
    open: impl FnOnce(&str),
) -> Result<DonationAccount, String> {
    let id = client_id(provider, method, oauth)?;
    if method == AuthMethod::Hosted {
        hosted_ready(provider).await?;
    }
    let mut listener = crate::oauth::Login::bind(provider.port(), "/callback").await?;
    listener.service = provider.name();
    open(&authorize_url(provider, &id, &listener.redirect, &listener.state));
    let redirect = listener.redirect.clone();
    let code = listener.code().await?;
    let request = exchange_request(provider, method, oauth, &code, &redirect)?;
    let token = send(request).await.map_err(|error| {
        // The helper was turned off between the check and the exchange.
        if method == AuthMethod::Hosted && error.starts_with("token request failed (HTTP 404)") {
            remember_ready(provider, false);
            return hosted_pending_text(provider);
        }
        token_error(provider, &error)
    })?;
    let (id, name) = identity(provider, &token.access).await;
    Ok(DonationAccount {
        id,
        name,
        token: DonationToken {
            access_token: token.access,
            refresh_token: token.refresh,
            expires_at: token.expires_at,
            managed: method == AuthMethod::Hosted,
        },
    })
}

/// Who signed in: the provider's account id and name (empty when it can't be read; not fatal).
async fn identity(provider: Provider, access: &str) -> (String, String) {
    let (url, auth) = match provider {
        Provider::Streamlabs => ("https://streamlabs.com/api/v2.0/user", format!("Bearer {access}")),
        Provider::StreamElements => (
            "https://api.streamelements.com/kappa/v2/channels/me",
            format!("oAuth {access}"),
        ),
    };
    let headers = [
        ("Authorization".to_string(), auth),
        ("Accept".to_string(), "application/json".to_string()),
    ];
    match crate::http::request("GET", url, &headers, b"").await {
        Ok(reply) if (200..300).contains(&reply.status) => {
            parse_identity(provider, &serde_json::from_slice(&reply.body).unwrap_or_default())
        }
        _ => (String::new(), String::new()),
    }
}

/// Local structural token check (never performs network calls).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenCheck {
    Empty,
    InvalidFormat,
    ReadyToCheck,
}

impl TokenCheck {
    pub fn id(self) -> &'static str {
        match self {
            Self::Empty => "empty",
            Self::InvalidFormat => "invalid_format",
            Self::ReadyToCheck => "ready_to_check",
        }
    }
}

/// Pure structural validation for a pasted provider token.
/// Streamlabs socket tokens are opaque (do not impose JWT format); StreamElements tokens are JWTs.
pub fn validate_token_structure(provider: Provider, raw: &str) -> TokenCheck {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return TokenCheck::Empty;
    }
    if trimmed.chars().any(char::is_whitespace) || trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        return TokenCheck::InvalidFormat;
    }
    match provider {
        Provider::Streamlabs => {
            if trimmed.len() >= 8 && trimmed.is_ascii() {
                TokenCheck::ReadyToCheck
            } else {
                TokenCheck::InvalidFormat
            }
        }
        Provider::StreamElements => {
            let mut parts = trimmed.split('.');
            let (Some(h), Some(p), Some(s), None) = (parts.next(), parts.next(), parts.next(), parts.next()) else {
                return TokenCheck::InvalidFormat;
            };
            let b64url = |seg: &str| {
                !seg.is_empty()
                    && seg
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'='))
            };
            if b64url(h) && b64url(p) && b64url(s) {
                TokenCheck::ReadyToCheck
            } else {
                TokenCheck::InvalidFormat
            }
        }
    }
}

/// Verified StreamElements channel metadata returned by `GET /kappa/v2/channels/me`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChannelProfile {
    pub id: String,
    pub name: String,
    pub loyalty_enabled: Option<bool>,
}

/// Parse StreamElements `channels/me` JSON into verified channel id, display name and loyalty flag.
pub fn parse_se_channel(v: &Value) -> ChannelProfile {
    let (id, name) = parse_identity(Provider::StreamElements, v);
    let loyalty_enabled = v
        .pointer("/loyalty/enabled")
        .and_then(Value::as_bool)
        .or_else(|| v.pointer("/settings/loyalty/enabled").and_then(Value::as_bool));
    ChannelProfile {
        id,
        name,
        loyalty_enabled,
    }
}

pub const SE_API_BASE: &str = "https://api.streamelements.com";

/// Fetch verified StreamElements channel identity using either JWT (`Bearer`) or OAuth (`oAuth`).
pub async fn fetch_se_channel(base_url: &str, token: &str, oauth: bool) -> Result<ChannelProfile, u16> {
    let auth = if oauth {
        format!("oAuth {token}")
    } else {
        format!("Bearer {token}")
    };
    let headers = [
        ("Authorization".to_string(), auth),
        ("Accept".to_string(), "application/json".to_string()),
    ];
    let url = format!("{}/kappa/v2/channels/me", base_url.trim_end_matches('/'));
    let reply = crate::http::request("GET", &url, &headers, b"")
        .await
        .map_err(|_| 0u16)?;
    if !(200..300).contains(&reply.status) {
        return Err(reply.status);
    }
    let v: Value = serde_json::from_slice(&reply.body).unwrap_or_default();
    let profile = parse_se_channel(&v);
    if profile.id.is_empty() && profile.name.is_empty() {
        return Err(0);
    }
    Ok(profile)
}

/// Independent status of StreamElements Loyalty for the active channel.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LoyaltyStatus {
    #[default]
    Unknown,
    Enabled,
    Disabled,
    PermissionNeeded,
    Unavailable,
}

impl LoyaltyStatus {
    pub fn id(self) -> &'static str {
        match self {
            Self::Unknown => "unknown",
            Self::Enabled => "enabled",
            Self::Disabled => "disabled",
            Self::PermissionNeeded => "permission_needed",
            Self::Unavailable => "unavailable",
        }
    }
    pub fn label_key(self) -> &'static str {
        match self {
            Self::Unknown => "integrations.loyalty.unknown",
            Self::Enabled => "integrations.loyalty.enabled",
            Self::Disabled => "integrations.loyalty.disabled",
            Self::PermissionNeeded => "integrations.loyalty.permission_needed",
            Self::Unavailable => "integrations.loyalty.unavailable",
        }
    }
}

/// Outcome of one read-only StreamElements loyalty points lookup.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LoyaltyLookup {
    Found {
        viewer: String,
        points: i64,
        points_alltime: Option<i64>,
        rank: Option<u64>,
    },
    ViewerAbsent {
        viewer: String,
    },
    LoyaltyDisabled,
    AccessDenied,
    RateLimited,
    Unavailable(String),
}

/// Validate a viewer name for read-only loyalty lookup: trim spaces, strip at most one leading `@`,
/// reject empty input, whitespace, or URLs.
pub fn validate_loyalty_viewer(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    let stripped = trimmed.strip_prefix('@').unwrap_or(trimmed);
    if stripped.is_empty() {
        return Err(crate::i18n::tr("integrations.loyalty.viewer_required").into());
    }
    if stripped.len() > 100
        || stripped.chars().any(char::is_whitespace)
        || stripped.contains("://")
        || stripped.contains('/')
        || stripped.contains('?')
        || stripped.contains('#')
        || stripped.starts_with('@')
    {
        return Err(crate::i18n::tr("integrations.loyalty.viewer_invalid").into());
    }
    Ok(stripped.to_owned())
}

/// Parse HTTP response of `GET /kappa/v2/points/{channelId}/{viewer}`.
pub fn parse_loyalty_response(viewer: &str, status: u16, body: &[u8]) -> LoyaltyLookup {
    let v: Value = serde_json::from_slice(body).unwrap_or_default();
    let msg = v["message"]
        .as_str()
        .or_else(|| v["error"].as_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    match status {
        200..=299 => {
            if v.get("points").and_then(Value::as_i64).is_none() && v.get("username").is_none() {
                return LoyaltyLookup::Unavailable(crate::i18n::tr("integrations.loyalty.unavailable").into());
            }
            let name = v["username"]
                .as_str()
                .filter(|s| !s.is_empty())
                .unwrap_or(viewer)
                .to_owned();
            let points = v["points"].as_i64().unwrap_or(0);
            let points_alltime = v["pointsAlltime"].as_i64();
            let rank = v["rank"].as_u64();
            LoyaltyLookup::Found {
                viewer: name,
                points,
                points_alltime,
                rank,
            }
        }
        404 => {
            if msg.contains("loyalty") && (msg.contains("disabled") || msg.contains("not enabled")) {
                LoyaltyLookup::LoyaltyDisabled
            } else {
                LoyaltyLookup::ViewerAbsent {
                    viewer: viewer.to_owned(),
                }
            }
        }
        401 | 403 => LoyaltyLookup::AccessDenied,
        429 => LoyaltyLookup::RateLimited,
        _ => LoyaltyLookup::Unavailable(format!("HTTP {status}")),
    }
}

/// Execute one read-only loyalty points lookup against `base_url`.
pub async fn lookup_loyalty_at(
    base_url: &str,
    token: &str,
    oauth: bool,
    channel_id: &str,
    viewer: &str,
) -> LoyaltyLookup {
    let auth = if oauth {
        format!("oAuth {token}")
    } else {
        format!("Bearer {token}")
    };
    let headers = [
        ("Authorization".to_string(), auth),
        ("Accept".to_string(), "application/json".to_string()),
    ];
    let url = format!(
        "{}/kappa/v2/points/{}/{}",
        base_url.trim_end_matches('/'),
        percent_encode(channel_id),
        percent_encode(viewer)
    );
    match crate::http::request("GET", &url, &headers, b"").await {
        Ok(reply) => parse_loyalty_response(viewer, reply.status, &reply.body),
        Err(_) => LoyaltyLookup::Unavailable(crate::i18n::tr("integrations.loyalty.unavailable").into()),
    }
}

/// The account id and display name in a user (Streamlabs) or channel (StreamElements) answer.
pub fn parse_identity(provider: Provider, v: &Value) -> (String, String) {
    let text = |v: &Value| match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    };
    match provider {
        Provider::Streamlabs => {
            let sl = &v["streamlabs"];
            let name = [
                &sl["display_name"],
                &v["twitch"]["display_name"],
                &v["youtube"]["title"],
            ]
            .into_iter()
            .map(text)
            .find(|s| !s.is_empty())
            .unwrap_or_default();
            (text(&sl["id"]), name)
        }
        Provider::StreamElements => {
            let name = [&v["displayName"], &v["username"], &v["alias"]]
                .into_iter()
                .map(text)
                .find(|s| !s.is_empty())
                .unwrap_or_default();
            (text(&v["_id"]), name)
        }
    }
}

/// One refresh at a time: providers replace the refresh token, so a second refresh with the old one
/// would fail.
static REFRESH: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// The signed-in account's access token, renewed first when it is about to run out (or `force`d,
/// after the socket refused it).
pub async fn access_token(engine: &Rc<Engine>, provider: Provider, force: bool) -> Result<String, Fail> {
    access_token_with(engine, provider, force, send).await
}

pub async fn access_token_with(
    engine: &Rc<Engine>,
    provider: Provider,
    force: bool,
    exchange: impl AsyncFnOnce(TokenRequest) -> Result<crate::oauth::Token, String>,
) -> Result<String, Fail> {
    let _one = REFRESH.lock().await;
    let oauth = engine.config().donations.oauth(provider).clone();
    let Some(account) = oauth.account.clone() else {
        return Err(Fail::Stop(format!("{}: not signed in", provider.name())));
    };
    let token = &account.token;
    let renew =
        force || crate::oauth::needs_refresh(token.expires_at, &token.refresh_token) || token.access_token.is_empty();
    if !renew {
        return Ok(token.access_token.clone());
    }
    if token.refresh_token.is_empty() {
        return Err(Fail::Stop(format!("{}: sign in again", provider.name())));
    }
    let request = refresh_request(provider, &oauth, token).map_err(Fail::Stop)?;
    let fresh = match exchange(request).await {
        Ok(fresh) => fresh,
        Err(error) if error.contains("HTTP 400") || error.contains("HTTP 401") => {
            return Err(Fail::Stop(token_error(provider, &error)))
        }
        Err(error) => return Err(Fail::Retry(token_error(provider, &error))),
    };
    let mut saved = false;
    engine.change(|config| {
        let current = config.donations.oauth_mut(provider);
        if let Some(a) = current
            .account
            .as_mut()
            .filter(|a| a.id == account.id && a.token.refresh_token == account.token.refresh_token)
        {
            a.token.access_token.clone_from(&fresh.access);
            a.token.expires_at = fresh.expires_at;
            if !fresh.refresh.is_empty() {
                a.token.refresh_token.clone_from(&fresh.refresh);
            }
            saved = true;
        }
    });
    if !saved {
        return Err(Fail::Retry(format!(
            "{}: the sign-in changed while renewing it",
            provider.name()
        )));
    }
    Ok(fresh.access)
}

/// What one connection attempt needs: the socket address, its hello and the secret to keep out of logs.
pub struct Prepared {
    pub url: String,
    pub hello: Option<String>,
    pub secret: Option<String>,
}

/// Prepare a signed-in connection: a fresh access token, and for Streamlabs the socket token it
/// grants (asked again once with a renewed token if the first is refused).
pub async fn prepare(engine: &Rc<Engine>, provider: Provider, force: bool) -> Result<Prepared, Fail> {
    let access = access_token(engine, provider, force).await?;
    match provider {
        Provider::StreamElements => Ok(Prepared {
            url: super::SE_URL.to_owned(),
            hello: Some(se_hello("oauth2", &access)),
            secret: Some(access),
        }),
        Provider::Streamlabs => {
            let socket = match socket_token(&access).await {
                Err(Fail::Stop(_)) if !force => {
                    let access = access_token(engine, provider, true).await?;
                    socket_token(&access).await?
                }
                other => other?,
            };
            Ok(Prepared {
                url: streamlabs_socket_url(&socket),
                hello: None,
                secret: Some(socket),
            })
        }
    }
}

async fn socket_token(access: &str) -> Result<String, Fail> {
    let headers = [
        ("Authorization".to_string(), format!("Bearer {access}")),
        ("Accept".to_string(), "application/json".to_string()),
    ];
    match crate::http::request("GET", SL_SOCKET_TOKEN_URL, &headers, b"").await {
        Ok(reply) => parse_socket_token(reply.status, &reply.body),
        Err(_) => Err(Fail::Retry(
            "Streamlabs: couldn't reach the socket token service".into(),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_streamerz_app_still_in_review_stops_before_the_browser() {
        let on = br#"{"version":1,"helpers":{"streamlabs":true,"streamelements":false}}"#;
        assert!(capabilities_allow(Provider::Streamlabs, 200, on));
        assert!(!capabilities_allow(Provider::StreamElements, 200, on));
        assert!(!capabilities_allow(
            Provider::Streamlabs,
            404,
            br#"{"error":"not_found"}"#
        ));
        assert!(!capabilities_allow(Provider::Streamlabs, 200, b"<html>"));
        remember_ready(Provider::StreamElements, false);
        assert!(hosted_pending(Provider::StreamElements) && !hosted_pending(Provider::Streamlabs));
        remember_ready(Provider::StreamElements, true);
        assert!(!hosted_pending(Provider::StreamElements));
        assert!(hosted_pending_text(Provider::Streamlabs).contains("Streamlabs"));
    }

    fn app() -> DonationOAuth {
        DonationOAuth {
            client_id: "my-id".into(),
            client_secret: "my-secret".into(),
            ..Default::default()
        }
    }

    #[test]
    fn redirects_are_fixed_loopback_addresses_per_provider() {
        assert_eq!(Provider::Streamlabs.redirect(), "http://127.0.0.1:45565/callback");
        assert_eq!(Provider::StreamElements.redirect(), "http://127.0.0.1:45566/callback");
        assert_eq!(Provider::from_slug("streamelements"), Some(Provider::StreamElements));
        assert_eq!(Provider::from_slug("kofi"), None);
    }

    #[test]
    fn the_authorize_address_asks_for_the_documented_scopes() {
        let url = authorize_url(Provider::StreamElements, "id", "http://127.0.0.1:45566/callback", "st");
        assert!(url.starts_with("https://api.streamelements.com/oauth2/authorize?response_type=code&client_id=id"));
        assert!(
            url.contains("scope=channel%3Aread%20tips%3Aread%20activities%3Aread"),
            "{url}"
        );
        assert!(url.contains("state=st"));
        let url = authorize_url(Provider::Streamlabs, "id", "http://127.0.0.1:45565/callback", "st");
        assert!(url.starts_with("https://streamlabs.com/api/v2.0/authorize?"));
        assert!(url.contains("scope=socket.token&"), "{url}");
    }

    #[test]
    fn your_own_app_talks_to_the_provider_and_never_to_the_streamerz_service() {
        for provider in Provider::ALL {
            let request = exchange_request(provider, AuthMethod::LocalApp, &app(), "code", "http://r").unwrap();
            let TokenRequest::Direct { url, form } = request else {
                panic!("local app must exchange directly");
            };
            assert_eq!(url, provider.token_url());
            assert!(form.contains(&("client_secret", "my-secret".into())));
            assert!(form.contains(&("grant_type", "authorization_code".into())));
            let token = DonationToken {
                refresh_token: "r".into(),
                ..Default::default()
            };
            let TokenRequest::Direct { url, form } = refresh_request(provider, &app(), &token).unwrap() else {
                panic!("own tokens refresh directly");
            };
            assert_eq!(url, provider.token_url());
            assert!(form.contains(&("grant_type", "refresh_token".into())));
        }
        assert!(exchange_request(Provider::Streamlabs, AuthMethod::Token, &app(), "c", "r").is_err());
    }

    #[test]
    fn the_hosted_way_sends_only_the_code_or_refresh_token_to_the_service() {
        // Without a public client ID in this build, the hosted way says so instead of guessing one.
        for provider in Provider::ALL {
            match provider.hosted() {
                None => {
                    assert!(client_id(provider, AuthMethod::Hosted, &app()).is_err());
                    assert!(exchange_request(provider, AuthMethod::Hosted, &app(), "c", "r").is_err());
                }
                Some((_, helper)) => {
                    let TokenRequest::Helper { url, body } =
                        exchange_request(provider, AuthMethod::Hosted, &app(), "c", "r").unwrap()
                    else {
                        panic!("hosted goes through the service");
                    };
                    assert_eq!(url, format!("{helper}/token"));
                    assert!(!body.to_string().contains("my-secret"));
                }
            }
        }
        assert!(client_id(Provider::Streamlabs, AuthMethod::LocalApp, &DonationOAuth::default()).is_err());
        assert_eq!(
            client_id(Provider::Streamlabs, AuthMethod::LocalApp, &app()).unwrap(),
            "my-id"
        );
    }

    #[test]
    fn streamelements_authenticates_with_oauth2_or_a_legacy_jwt() {
        assert_eq!(
            se_hello("oauth2", "abc"),
            r#"42["authenticate",{"method":"oauth2","token":"abc"}]"#
        );
        assert_eq!(
            se_hello("jwt", "j"),
            r#"42["authenticate",{"method":"jwt","token":"j"}]"#
        );
    }

    #[test]
    fn streamlabs_socket_tokens_are_read_and_a_refusal_stops() {
        assert_eq!(parse_socket_token(200, br#"{"socket_token":"s"}"#), Ok("s".to_string()));
        assert!(matches!(parse_socket_token(200, b"{}"), Err(Fail::Retry(_))));
        assert!(matches!(parse_socket_token(401, b""), Err(Fail::Stop(_))));
        assert!(matches!(parse_socket_token(502, b""), Err(Fail::Retry(_))));
        assert_eq!(
            streamlabs_socket_url("a b"),
            "wss://sockets.streamlabs.com/socket.io/?token=a%20b&EIO=3&transport=websocket"
        );
    }

    #[test]
    fn identities_come_from_the_documented_answers() {
        let se = json!({"_id": "c1", "displayName": "River", "username": "river"});
        assert_eq!(
            parse_identity(Provider::StreamElements, &se),
            ("c1".into(), "River".into())
        );
        let sl = json!({"streamlabs": {"id": 7, "display_name": "Studio"}});
        assert_eq!(parse_identity(Provider::Streamlabs, &sl), ("7".into(), "Studio".into()));
        let sl = json!({"streamlabs": {"id": 7}, "twitch": {"display_name": "Tw"}});
        assert_eq!(parse_identity(Provider::Streamlabs, &sl).1, "Tw");
    }

    #[test]
    fn token_errors_never_echo_the_body() {
        let e = token_error(
            Provider::Streamlabs,
            "token request failed (HTTP 400): {\"secret\":\"x\"}",
        );
        assert_eq!(e, "Streamlabs: sign-in refused (HTTP 400)");
        assert_eq!(
            token_error(Provider::StreamElements, "dns"),
            "StreamElements: sign-in failed"
        );
    }

    fn signed_in_engine(managed: bool, expires_at: u64) -> Rc<Engine> {
        let engine = crate::engine::tests::engine(json!({"actions": []}));
        engine.change(|c| {
            c.donations = serde_json::from_value(json!({"streamlabs": {
                "method": "local_app",
                "clientId": "my-id",
                "clientSecret": "my-secret",
                "account": {
                    "id": "1",
                    "name": "A",
                    "token": {"accessToken": "old", "refreshToken": "r1", "expiresAt": expires_at, "managed": managed}
                }
            }}))
            .unwrap();
        });
        engine
    }

    #[test]
    fn access_tokens_refresh_when_stale_or_forced_and_save_the_new_ones() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let engine = signed_in_engine(false, u64::MAX / 2);
            // Fresh: used as is, no request.
            let token = access_token_with(&engine, Provider::Streamlabs, false, async |_| {
                panic!("a fresh token needs no refresh")
            })
            .await;
            assert_eq!(token, Ok("old".to_string()));
            // Forced (the socket refused it): renewed directly with the provider, saved.
            let token = access_token_with(&engine, Provider::Streamlabs, true, async |request| {
                assert!(matches!(request, TokenRequest::Direct { .. }));
                Ok(crate::oauth::Token {
                    access: "new".into(),
                    refresh: "r2".into(),
                    expires_at: 99,
                })
            })
            .await;
            assert_eq!(token, Ok("new".to_string()));
            let saved = engine.config().donations.streamlabs.account.clone().unwrap();
            assert_eq!(
                (saved.token.access_token.as_str(), saved.token.refresh_token.as_str()),
                ("new", "r2")
            );
            // A refusal stops; a network failure retries later.
            let refused = access_token_with(&engine, Provider::Streamlabs, true, async |_| {
                Err("token request failed (HTTP 401): no".into())
            })
            .await;
            assert!(matches!(refused, Err(Fail::Stop(_))));
            let offline = access_token_with(&engine, Provider::Streamlabs, true, async |_| Err("dns".into())).await;
            assert!(matches!(offline, Err(Fail::Retry(_))));
            // Not signed in at all.
            let none = access_token_with(&engine, Provider::StreamElements, false, async |_| Err("x".into())).await;
            assert!(matches!(none, Err(Fail::Stop(_))));
        });
    }

    #[test]
    fn a_streamerz_app_token_refreshes_through_the_service_or_says_it_is_missing() {
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let engine = signed_in_engine(true, 1);
            let result = access_token_with(&engine, Provider::Streamlabs, false, async |request| match request {
                TokenRequest::Helper { url, body } => {
                    assert!(url.ends_with("/api/v1/streamlabs/refresh"));
                    assert_eq!(body, json!({"refresh_token": "r1"}));
                    Ok(crate::oauth::Token {
                        access: "fresh".into(),
                        refresh: String::new(),
                        expires_at: 0,
                    })
                }
                TokenRequest::Direct { .. } => panic!("a managed token never refreshes directly"),
            })
            .await;
            match Provider::Streamlabs.hosted() {
                Some(_) => {
                    assert_eq!(result, Ok("fresh".to_string()));
                    // An empty refresh token in the answer keeps the old one.
                    let token = engine.config().donations.streamlabs.account.clone().unwrap().token;
                    assert_eq!(token.refresh_token, "r1");
                }
                None => assert!(matches!(result, Err(Fail::Stop(_)))),
            }
        });
    }

    #[test]
    fn provider_destinations_token_validation_and_loyalty_parsing_match_spec() {
        assert_eq!(
            Provider::Streamlabs.token_page_url(),
            "https://streamlabs.com/dashboard#/settings/api-settings"
        );
        assert_eq!(
            Provider::Streamlabs.app_page_url(),
            "https://streamlabs.com/dashboard#/oauth-clients/register"
        );
        assert_eq!(
            Provider::StreamElements.token_page_url(),
            "https://streamelements.com/dashboard/account/channels"
        );
        assert_eq!(
            Provider::StreamElements.app_page_url(),
            "https://github.com/StreamElements/api-docs/blob/main/docs/OAuth2.md"
        );
        // Opaque socket tokens do not require JWT dot structure.
        assert_eq!(
            validate_token_structure(Provider::Streamlabs, "eyOpaqueSocketToken12345"),
            TokenCheck::ReadyToCheck
        );
        assert_eq!(
            validate_token_structure(Provider::Streamlabs, "https://evil.example/tok"),
            TokenCheck::InvalidFormat
        );
        assert_eq!(
            validate_token_structure(Provider::StreamElements, "not-a-jwt"),
            TokenCheck::InvalidFormat
        );
        assert_eq!(
            validate_token_structure(Provider::StreamElements, "eyJhbGciOi.eyJzdWIiOiIxIn0.sig_123"),
            TokenCheck::ReadyToCheck
        );
        // Loyalty viewer validation and response parsing.
        assert_eq!(validate_loyalty_viewer("  @Alice  ").unwrap(), "Alice");
        assert!(validate_loyalty_viewer("   ").is_err());
        assert!(validate_loyalty_viewer("@@double").is_err());
        assert!(validate_loyalty_viewer("https://example.com/u").is_err());
        assert_eq!(
            parse_loyalty_response("alice", 200, br#"{"username":"alice","points":0,"rank":12}"#),
            LoyaltyLookup::Found {
                viewer: "alice".into(),
                points: 0,
                points_alltime: None,
                rank: Some(12),
            }
        );
        assert_eq!(
            parse_loyalty_response("bob", 404, br#"{"message":"User not found"}"#),
            LoyaltyLookup::ViewerAbsent { viewer: "bob".into() }
        );
        assert_eq!(
            parse_loyalty_response("bob", 404, br#"{"message":"Loyalty is disabled"}"#),
            LoyaltyLookup::LoyaltyDisabled
        );
        assert_eq!(parse_loyalty_response("bob", 403, b"{}"), LoyaltyLookup::AccessDenied);
        assert_eq!(parse_loyalty_response("bob", 429, b"{}"), LoyaltyLookup::RateLimited);
    }
}

//! Browser logins for Kick and YouTube: OAuth 2 authorization code with PKCE, the code caught by a
//! one-shot listener on loopback, and token refresh. (Twitch uses the device code flow, twitch.rs.)

use crate::commands::url_encode;
use crate::{engine::Engine, Config};
use base64::Engine as _;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::rc::Rc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

/// Open `url` in the default browser. (Not `cmd /c start` on Windows: cmd splits the URL at `&`.)
pub fn open_browser(url: &str) {
    #[cfg(windows)]
    let _ = std::process::Command::new("rundll32")
        .args(["url.dll,FileProtocolHandler", url])
        .spawn();
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(url).spawn();
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        use std::os::fd::AsFd;
        // What it prints goes where stderr goes (the log, crash.rs). A GDK_BACKEND forced on Streamerz's
        // session isn't the opened app's: GTK apps warn about it.
        let out = std::io::stderr().as_fd().try_clone_to_owned();
        let mut cmd = std::process::Command::new("xdg-open");
        cmd.arg(url)
            .env_remove("GDK_BACKEND")
            .stdin(std::process::Stdio::null());
        if let Ok(out) = out {
            cmd.stdout(out);
        }
        let _ = cmd.spawn();
    }
}

/// A token answer: access token, refresh token (may be empty) and when it expires (Unix seconds).
pub struct Token {
    pub access: String,
    pub refresh: String,
    pub expires_at: u64,
}

pub(crate) fn needs_refresh(expires_at: u64, refresh_token: &str) -> bool {
    stale(expires_at) && !refresh_token.is_empty()
}

pub(crate) fn select_account<A: Clone>(
    broadcaster: &Option<A>,
    bot_account: &Option<A>,
    bot: bool,
    fallback: bool,
    platform: &'static str,
    access: impl Fn(&A) -> &str,
    locked: impl Fn() -> bool,
) -> Result<(A, bool), String> {
    let (first, other) = if bot {
        (bot_account, broadcaster)
    } else {
        (broadcaster, bot_account)
    };
    let pick = |account: &Option<A>| account.as_ref().filter(|a| !access(a).is_empty()).cloned();
    if let Some(account) = pick(first) {
        return Ok((account, bot));
    }
    if let Some(account) = fallback.then(|| pick(other)).flatten() {
        return Ok((account, !bot));
    }
    if locked() {
        return Err(format!(
            "System keyring is locked; unlock it to use saved {platform} login"
        ));
    }
    if fallback {
        return Err(format!("No {platform} account logged in"));
    }
    // Only ask about an account that had a login.
    if first.is_some() {
        crate::notify::login_needed(platform, bot);
    }
    Err(format!(
        "{platform} {} isn't logged in",
        if bot { "bot" } else { "broadcaster" }
    ))
}

type TokenFields<'a> = (&'a mut String, &'a mut String, &'a mut u64);

pub(crate) struct Refresh<'a> {
    pub platform: &'static str,
    pub url: &'static str,
    pub bot: bool,
    pub credentials: (&'a str, &'a str),
}

impl Refresh<'_> {
    pub async fn run(
        self,
        engine: &Rc<Engine>,
        refresh_token: &str,
        exchange: impl AsyncFnOnce(&str, &[(&str, &str)]) -> Result<Token, String>,
        explain: impl FnOnce(&str) -> String,
        target: impl FnOnce(&mut Config) -> Option<TokenFields<'_>>,
    ) -> Result<String, String> {
        let (id, secret) = self.credentials;
        let t = exchange(
            self.url,
            &[
                ("grant_type", "refresh_token"),
                ("refresh_token", refresh_token),
                ("client_id", id),
                ("client_secret", secret),
            ],
        )
        .await
        .map_err(|e| {
            // An explicit rejection needs a new login. Other failures can be retried.
            if e.contains("HTTP 400") || e.contains("HTTP 401") {
                crate::notify::login_needed(self.platform, self.bot);
            }
            explain(&e)
        })?;
        let mut updated = false;
        engine.change(|c| {
            if let Some((access, refresh, expires)) = target(c) {
                access.clone_from(&t.access);
                *expires = t.expires_at;
                if !t.refresh.is_empty() {
                    *refresh = t.refresh;
                }
                updated = true;
            }
        });
        if !updated {
            return Err(format!("{}: login changed during token refresh", self.platform));
        }
        Ok(t.access)
    }
}

pub fn now() -> u64 {
    crate::fmt::now_secs()
}

/// Whether a token expiring at `expires_at` should be refreshed before use (a minute early; 0 is
/// unknown, used as is).
pub fn stale(expires_at: u64) -> bool {
    stale_at(expires_at, now())
}

/// Whether a saved token can be used: it has an access token that is still good, or a refresh
/// token to get a new one.
pub fn token_ready(access: &str, refresh: &str, expires_at: u64) -> bool {
    !access.is_empty() && (!stale(expires_at) || !refresh.is_empty())
}

fn stale_at(expires_at: u64, current: u64) -> bool {
    expires_at != 0 && expires_at <= current.saturating_add(60)
}

fn b64(bytes: &[u8]) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

fn random() -> String {
    let r: Vec<u8> = (0..4).flat_map(|_| crate::math::secure_u64().to_le_bytes()).collect();
    b64(&r)
}

/// A PKCE verifier and its S256 challenge.
pub fn pkce() -> (String, String) {
    let v = random();
    let c = b64(&Sha256::digest(v.as_bytes()));
    (v, c)
}

/// One login: the listener is bound first, so the redirect (with its port) is known before the
/// browser opens. `port` 0 picks a free one (Google); Kick needs the fixed one in the user's app.
pub struct Login {
    listener: TcpListener,
    pub redirect: String,
    pub verifier: String,
    pub challenge: String,
    pub state: String,
    /// Who the browser tab says the sign-in was with ("Twitch"); Streamerz when unset.
    pub service: &'static str,
}

/// One page result: its kind (`ok`, `error`, `warning`), title, line and optional reason.
struct Shown(&'static str, String, &'static str, String);

/// The browser tab's page after a sign-in: the result in the Streamerz look, self-contained (served
/// offline from this socket, no outside request). Every value is escaped and filled in one pass, so
/// a value can't fill another placeholder.
fn result_page(shown: &Shown) -> String {
    let Shown(kind, title, message, detail) = shown;
    let lang = crate::i18n::active().replace('_', "-");
    let template = include_str!("../assets/signin.html");
    let mut out = String::with_capacity(template.len() + 256);
    let mut rest = template;
    while let Some(start) = rest.find("{{") {
        let Some(end) = rest[start..].find("}}") else { break };
        out.push_str(&rest[..start]);
        let value: &str = match &rest[start + 2..start + end] {
            "lang" => &lang,
            "kind" => kind,
            "title" => title,
            "message" => message,
            "detail" => detail,
            _ => "",
        };
        for c in value.chars() {
            match c {
                '&' => out.push_str("&amp;"),
                '<' => out.push_str("&lt;"),
                '>' => out.push_str("&gt;"),
                '"' => out.push_str("&quot;"),
                '\'' => out.push_str("&#39;"),
                c => out.push(c),
            }
        }
        rest = &rest[start + end + 2..];
    }
    out.push_str(rest);
    out
}

impl Login {
    pub async fn bind(port: u16, path: &str) -> Result<Login, String> {
        let listener = TcpListener::bind(("127.0.0.1", port))
            .await
            .map_err(|e| format!("can't listen on 127.0.0.1:{port}: {e}"))?;
        let port = listener.local_addr().map_err(|e| e.to_string())?.port();
        let (verifier, challenge) = pkce();
        Ok(Login {
            listener,
            redirect: format!("http://127.0.0.1:{port}{path}"),
            verifier,
            challenge,
            state: random(),
            service: "Streamerz",
        })
    }

    /// Wait for the browser's redirect (5 minutes at most); the code. Other requests (favicon)
    /// are answered and ignored.
    pub async fn code(self) -> Result<String, String> {
        self.wait(false).await
    }

    /// Streamerz Account requires the exact callback path, host, method and state on every result.
    pub async fn checked_code(self) -> Result<String, String> {
        self.wait(true).await
    }

    async fn wait(self, checked: bool) -> Result<String, String> {
        let (authority, path) = self.redirect["http://".len()..]
            .split_once('/')
            .ok_or("the browser callback path is missing")?;
        let wait = async {
            loop {
                let (mut s, _) = self.listener.accept().await.map_err(|e| e.to_string())?;
                let mut buf = vec![0u8; 8192];
                // A browser opens spare connections it may never send on: one of those must not keep
                // the redirect, on the next, from being read.
                let read = async {
                    let mut n = s.read(&mut buf).await?;
                    if checked {
                        while n < buf.len() && !buf[..n].windows(4).any(|w| w == b"\r\n\r\n") {
                            let got = s.read(&mut buf[n..]).await?;
                            if got == 0 {
                                break;
                            }
                            n += got;
                        }
                    }
                    Ok::<_, std::io::Error>(n)
                };
                let n = tokio::time::timeout(QUIET_CONNECTION, read)
                    .await
                    .map_or(0, |r| r.unwrap_or(0));
                let head = String::from_utf8_lossy(&buf[..n]);
                let target = head.split_whitespace().nth(1).unwrap_or("");
                let q = query(target);
                let get = |k: &str| q.iter().find(|(a, _)| a == k).map(|(_, v)| v.clone());
                let service = self.service;
                let failed = |detail: String| {
                    Shown(
                        "error",
                        crate::i18n::trf("signin.failed_title", &[("service", service)]),
                        crate::i18n::tr("signin.failed_message"),
                        detail,
                    )
                };
                let mismatch = || {
                    Shown(
                        "warning",
                        crate::i18n::tr("signin.mismatch_title").into(),
                        crate::i18n::tr("signin.mismatch_message"),
                        String::new(),
                    )
                };
                let (status, shown, out) = if checked && !valid_callback(&head, authority, path, &q, &self.state) {
                    ("400 Bad Request", Some(mismatch()), None)
                } else if let Some(e) = get("error") {
                    let reason: String = e.chars().filter(|c| !c.is_control()).take(80).collect();
                    (
                        "200 OK",
                        Some(failed(crate::i18n::trf("signin.refused", &[("error", &reason)]))),
                        Some(Err(if checked {
                            "access_denied".into()
                        } else {
                            format!("login refused: {e}")
                        })),
                    )
                } else if let Some(code) = get("code") {
                    if get("state").as_deref() == Some(self.state.as_str()) {
                        let ok = Shown(
                            "ok",
                            crate::i18n::trf("signin.ok_title", &[("service", service)]),
                            crate::i18n::tr("signin.ok_message"),
                            String::new(),
                        );
                        ("200 OK", Some(ok), Some(Ok(code)))
                    } else {
                        ("200 OK", Some(mismatch()), Some(Err("state mismatch".into())))
                    }
                } else {
                    ("200 OK", None, None)
                };
                // Other requests (the favicon, a preconnect) get an empty reply.
                let (kind, page) = match &shown {
                    Some(shown) => ("text/html", result_page(shown)),
                    None => ("text/plain", String::new()),
                };
                let reply = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: {kind}; charset=utf-8\r\nContent-Security-Policy: default-src 'none'; style-src 'unsafe-inline'; img-src data:\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{page}",
                    page.len()
                );
                let _ = s.write_all(reply.as_bytes()).await;
                if let Some(out) = out {
                    return out;
                }
            }
        };
        tokio::time::timeout(std::time::Duration::from_secs(300), wait)
            .await
            .map_err(|_| "login timed out".to_string())?
    }
}

fn valid_callback(head: &str, authority: &str, path: &str, params: &[(String, String)], state: &str) -> bool {
    let Some((head, _)) = head.split_once("\r\n\r\n") else {
        return false;
    };
    let mut lines = head.lines();
    let Some(line) = lines.next() else { return false };
    let mut fields = line.split_ascii_whitespace();
    if fields.next() != Some("GET")
        || fields
            .next()
            .and_then(|target| target.split_once('?'))
            .map(|(path, _)| path.strip_prefix('/'))
            != Some(Some(path))
        || fields.next() != Some("HTTP/1.1")
        || fields.next().is_some()
    {
        return false;
    }
    let mut host = lines.filter_map(|line| {
        let (name, value) = line.split_once(':')?;
        name.eq_ignore_ascii_case("Host").then_some(value.trim())
    });
    if host.next() != Some(authority) || host.next().is_some() {
        return false;
    }
    let mut states = params.iter().filter(|(key, _)| key == "state");
    let mut results = params
        .iter()
        .filter(|(key, _)| matches!(key.as_str(), "code" | "error"));
    states.next().is_some_and(|(_, value)| value == state)
        && states.next().is_none()
        && results.next().is_some_and(|(key, value)| {
            if key == "error" {
                value == "access_denied"
            } else {
                !value.is_empty()
            }
        })
        && results.next().is_none()
}

/// How long a connection to the login listener may send nothing before the next one is taken.
#[cfg(not(test))]
const QUIET_CONNECTION: std::time::Duration = std::time::Duration::from_secs(3);
#[cfg(test)]
const QUIET_CONNECTION: std::time::Duration = std::time::Duration::from_millis(200);

/// The query of a request target, decoded.
fn query(target: &str) -> Vec<(String, String)> {
    let q = target.split_once('?').map_or("", |x| x.1);
    q.split('&')
        .filter_map(|kv| kv.split_once('='))
        .map(|(k, v)| (crate::commands::url_decode(k), crate::commands::url_decode(v)))
        .collect()
}

/// POST a form to a token endpoint.
pub async fn token(url: &str, form: &[(&str, &str)]) -> Result<Token, String> {
    token_with(
        form,
        |body| async move {
            let headers = [(
                "Content-Type".to_string(),
                "application/x-www-form-urlencoded".to_string(),
            )];
            let response = crate::http::request("POST", url, &headers, body.as_bytes()).await?;
            Ok((response.status, response.body))
        },
        now,
    )
    .await
}

/// A token from a JSON endpoint that answers like an OAuth token endpoint (the Streamerz Kick
/// helper, which adds the app secret and stores nothing). No redirect is followed.
pub(crate) async fn token_json(url: &str, body: &Value) -> Result<Token, String> {
    let json = serde_json::to_vec(body).map_err(|e| e.to_string())?;
    token_with(
        &[],
        |_| async move {
            let headers = [
                ("Content-Type".to_string(), "application/json".to_string()),
                ("Accept".to_string(), "application/json".to_string()),
            ];
            let response = crate::http::request_once("POST", url, &headers, &json).await?;
            Ok((response.status, response.body))
        },
        now,
    )
    .await
}

// The exchange depends on a transport and a clock, supplied by the caller. Tests can exercise
// the same flow without a network connection or wall clock.
async fn token_with<F, Fut, C>(form: &[(&str, &str)], send: F, clock: C) -> Result<Token, String>
where
    F: FnOnce(String) -> Fut,
    Fut: std::future::Future<Output = Result<(u16, Vec<u8>), String>>,
    C: FnOnce() -> u64,
{
    let body = form
        .iter()
        .map(|(k, v)| format!("{k}={}", url_encode(v)))
        .collect::<Vec<_>>()
        .join("&");
    let (status, body) = send(body).await?;
    let v: Value = serde_json::from_slice(&body).unwrap_or_default();
    let access = v["access_token"].as_str().unwrap_or("");
    if !(200..300).contains(&status) || access.is_empty() {
        return Err(format!(
            "token request failed (HTTP {}): {}",
            status,
            String::from_utf8_lossy(&body)
        ));
    }
    Ok(Token {
        access: access.into(),
        refresh: v["refresh_token"].as_str().unwrap_or("").into(),
        expires_at: v["expires_in"].as_u64().map_or(0, |s| clock().saturating_add(s)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pkce_and_query() {
        let (v, c) = pkce();
        assert_eq!(v.len(), 43);
        assert_eq!(c, b64(&Sha256::digest(v.as_bytes())));
        let q = query("/callback?code=a%2Fb+c&state=x%");
        assert_eq!(q, [("code".into(), "a/b c".into()), ("state".into(), "x%".into())]);
        assert!(!stale(0));
        assert!(!token_ready("", "", 0));
        assert!(!token_ready("expired", "", 1));
        assert!(token_ready("expired", "refresh", 1));
        assert!(token_ready("valid", "", u64::MAX));
        assert!(stale(now() + 10));
        assert!(!stale(now() + 3600));
    }

    #[test]
    fn a_query_without_values_or_with_errors() {
        assert!(query("/cb").is_empty());
        assert_eq!(query("/cb?flag&x=1"), [("x".to_string(), "1".to_string())]);
        assert_eq!(
            query("/cb?error=access_denied&error_description=The+user+denied"),
            [
                ("error".to_string(), "access_denied".to_string()),
                ("error_description".to_string(), "The user denied".to_string())
            ]
        );
    }

    #[test]
    fn token_exchange_without_network_or_clock() {
        let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
        rt.block_on(async {
            let token = token_with(
                &[("code", "a/b +"), ("client_id", "test")],
                |body| async move {
                    assert_eq!(body, "code=a%2Fb+%2B&client_id=test");
                    Ok((
                        200,
                        br#"{"access_token":"access","refresh_token":"refresh","expires_in":120}"#.to_vec(),
                    ))
                },
                || 1_000,
            )
            .await
            .unwrap();
            assert_eq!(
                (token.access.as_str(), token.refresh.as_str(), token.expires_at),
                ("access", "refresh", 1_120)
            );
            assert!(!stale_at(token.expires_at, 1_059));
            assert!(stale_at(token.expires_at, 1_060));
            assert!(!stale_at(0, u64::MAX));

            let error = token_with(&[], |_| async { Ok((401, b"denied".to_vec())) }, || 0).await;
            assert_eq!(error.err().unwrap(), "token request failed (HTTP 401): denied");
            let error = token_with(&[], |_| async { Err("offline".into()) }, || 0).await;
            assert_eq!(error.err().unwrap(), "offline");
        });
    }

    #[test]
    fn the_result_page_escapes_every_value_once() {
        let shown = Shown("error", "<b>{{kind}}</b>".into(), "line", "a \"quote\" & 'tick'".into());
        let page = result_page(&shown);
        assert!(
            page.contains("&lt;b&gt;{{kind}}&lt;/b&gt;"),
            "a value is never filled again"
        );
        assert!(page.contains("a &quot;quote&quot; &amp; &#39;tick&#39;"));
        assert!(page.contains(r#"class="error""#) && !page.contains("<b>"));
        assert!(
            !page.contains("src=\"http") && !page.contains("href=\"http"),
            "no outside request"
        );
    }

    #[test]
    fn loopback_catches_the_code() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            let l = Login::bind(0, "/cb").await.unwrap();
            let (addr, state) = (
                l.redirect.trim_start_matches("http://").replace("/cb", ""),
                l.state.clone(),
            );
            let wait = tokio::spawn(l.code());
            let get = |target: String| {
                let addr = addr.clone();
                async move {
                    let mut s = tokio::net::TcpStream::connect(addr).await.unwrap();
                    s.write_all(format!("GET {target} HTTP/1.1\r\nHost: x\r\n\r\n").as_bytes())
                        .await
                        .unwrap();
                    let mut out = String::new();
                    s.read_to_string(&mut out).await.unwrap();
                    out
                }
            };
            assert!(get("/favicon.ico".into()).await.starts_with("HTTP/1.1 200"));
            let page = get(format!("/cb?code=abc&state={}", url_encode(&state))).await;
            assert!(page.contains("Content-Type: text/html"), "{page}");
            assert!(
                page.contains("Signed in to Streamerz") && page.contains(r#"<body class="ok""#),
                "{page}"
            );
            assert!(!page.contains("{{"), "every placeholder is filled");
            assert_eq!(wait.await.unwrap().unwrap(), "abc");
        });
    }

    #[test]
    fn a_spare_connection_does_not_hold_up_the_redirect() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            let l = Login::bind(0, "/cb").await.unwrap();
            let addr = l.redirect.trim_start_matches("http://").replace("/cb", "");
            let state = url_encode(&l.state);
            let wait = tokio::spawn(l.code());
            // A browser's preconnect: opened first, never written to, kept open.
            let _idle = tokio::net::TcpStream::connect(&addr).await.unwrap();
            let mut s = tokio::net::TcpStream::connect(&addr).await.unwrap();
            s.write_all(format!("GET /cb?code=xyz&state={state} HTTP/1.1\r\n\r\n").as_bytes())
                .await
                .unwrap();
            let code = tokio::time::timeout(std::time::Duration::from_secs(5), wait).await;
            assert_eq!(code.expect("not held up").unwrap().unwrap(), "xyz");
        });
    }

    #[test]
    fn a_refused_login_or_a_wrong_state_is_an_error() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            for (target, want) in [
                ("/cb?error=access_denied", "login refused: access_denied"),
                ("/cb?code=abc&state=forged", "state mismatch"),
            ] {
                let l = Login::bind(0, "/cb").await.unwrap();
                let addr = l.redirect.trim_start_matches("http://").replace("/cb", "");
                let wait = tokio::spawn(l.code());
                let mut s = tokio::net::TcpStream::connect(&addr).await.unwrap();
                s.write_all(format!("GET {target} HTTP/1.1\r\n\r\n").as_bytes())
                    .await
                    .unwrap();
                let mut page = String::new();
                s.read_to_string(&mut page).await.unwrap();
                assert!(page.contains("didn") || page.contains("match"), "{page}");
                assert!(!page.contains("<body class=\"ok\""), "{page}");
                assert_eq!(wait.await.unwrap().unwrap_err(), want);
            }
        });
    }

    #[test]
    fn streamerz_callback_checks_success_and_denial_before_finishing() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            let login = Login::bind(0, "/callback").await.unwrap();
            let host = login
                .redirect
                .trim_start_matches("http://")
                .trim_end_matches("/callback")
                .to_owned();
            let state = login.state.clone();
            let pending = tokio::spawn(login.checked_code());
            for (method, path, header, query) in [
                (
                    "POST",
                    "/callback",
                    host.as_str(),
                    format!("error=access_denied&state={state}"),
                ),
                ("GET", "/wrong", host.as_str(), format!("code=valid&state={state}")),
                ("GET", "/callback", "evil.example", format!("code=valid&state={state}")),
                (
                    "GET",
                    "/callback",
                    host.as_str(),
                    "error=access_denied&state=forged".into(),
                ),
                (
                    "GET",
                    "/callback",
                    host.as_str(),
                    format!("code=valid&state={state}&state=twice"),
                ),
            ] {
                let mut stream = tokio::net::TcpStream::connect(&host).await.unwrap();
                let request = format!("{method} {path}?{query} HTTP/1.1\r\nHost: {header}\r\n\r\n");
                stream.write_all(request.as_bytes()).await.unwrap();
                let mut reply = String::new();
                stream.read_to_string(&mut reply).await.unwrap();
                assert!(reply.starts_with("HTTP/1.1 400"));
                assert!(!pending.is_finished());
            }
            let mut stream = tokio::net::TcpStream::connect(&host).await.unwrap();
            let first = format!("GET /callback?code=valid&state={state} HTTP/1.1\r\n");
            stream.write_all(first.as_bytes()).await.unwrap();
            tokio::task::yield_now().await;
            stream
                .write_all(format!("Host: {host}\r\n\r\n").as_bytes())
                .await
                .unwrap();
            assert_eq!(pending.await.unwrap().unwrap(), "valid");
        });
    }
}

//! Follows through the kick.com website session. Unofficial: it is how Kick's own activity feed gets
//! them, and Kick can change it without warning.
//!
//! The person signs in to kick.com once in a browser window Streamerz opens with a profile of its own;
//! its `session_token` cookie is kept sealed with the other secrets and the window closes. While Kick
//! is connected and this source is chosen, one WebSocket to Kick's Centrifugo server listens to
//! `private-channel_<channel id>`, renewing both tokens before they run out, and runs Kick Follow once
//! per `FollowerAdded`.
use super::follows::{Follow, Phase, Stop};
use super::*;
use std::time::Instant;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;

const LOGIN_URL: &str = "https://kick.com/login";
const COOKIE: &str = "session_token";
/// How long the sign-in window waits for the person.
const SIGN_IN_WAIT: Duration = Duration::from_secs(15 * 60);

/// Where the session talks to.
pub(crate) struct Endpoints<'a> {
    /// The token routes (`/connection`, `/channel`).
    pub auth: &'a str,
    pub realtime: &'a str,
}

impl Endpoints<'static> {
    pub const KICK: Self = Self {
        auth: "https://web.kick.com/api/v1/realtime/auth",
        realtime: "wss://realtime.us-east-1.platform.kick.com/connection/websocket",
    };
}

/// A token from Kick's realtime routes. An empty one (or a refusal of the session) means the kick.com
/// session ended.
async fn auth(ep: &Endpoints<'_>, session: &str, route: &str, body: Value) -> Result<String, Stop> {
    let headers = [
        ("Authorization".to_owned(), format!("Bearer {session}")),
        ("Content-Type".to_owned(), "application/json".to_owned()),
        ("Accept".to_owned(), "application/json".to_owned()),
        ("x-app-platform".to_owned(), "web".to_owned()),
    ];
    let reply = crate::http::request_once(
        "POST",
        &format!("{}/{route}", ep.auth),
        &headers,
        body.to_string().as_bytes(),
    )
    .await
    .map_err(|_| Stop::Retry)?;
    match reply.status {
        200..=299 => {}
        401 => return Err(Stop::SessionEnded),
        _ => return Err(Stop::Retry),
    }
    let v: Value = serde_json::from_slice(&reply.body).map_err(|_| Stop::Retry)?;
    match v["data"]["token"].as_str() {
        Some("") => Err(Stop::SessionEnded),
        Some(token) => Ok(token.to_owned()),
        None => Err(Stop::Retry),
    }
}

/// When to renew a token that lasts `ttl` seconds: a minute (or a tenth) before it ends.
fn renew_at(ttl: u64) -> Instant {
    Instant::now() + Duration::from_secs(ttl.saturating_sub((ttl / 10).clamp(1, 60)).max(1))
}

/// The follower of a `FollowerAdded` (its `data` is a JSON string), when it is for `channel`.
fn follower(uid: u64, channel: u64, data: &Value) -> Option<Follow> {
    let inner = match &data["data"] {
        Value::String(text) => serde_json::from_str::<Value>(text).ok()?,
        other => other.clone(),
    };
    if inner["channel"]["id"].as_u64() != Some(channel) {
        return None;
    }
    let user = &inner["user"];
    Some(Follow {
        id: inner["id"].as_str().filter(|id| !id.is_empty())?.to_owned(),
        time: inner["created_at"].as_str().unwrap_or_default().to_owned(),
        broadcaster: uid,
        user_id: user["id"].as_u64()?,
        username: user["username"].as_str()?.to_owned(),
        slug: user["slug"].as_str().map(str::to_owned),
        followers: inner["followers_count"].clone(),
    })
}

async fn send(ws: &mut crate::http::Ws, command: Value) -> Result<(), Stop> {
    ws.send(Message::text(command.to_string()))
        .await
        .map_err(|_| Stop::Retry)
}

/// One realtime connection, until it stops. `uid` is the channel owner's user id, `channel` the
/// channel's id (they differ).
pub(super) async fn run(
    engine: &Rc<Engine>,
    ep: &Endpoints<'_>,
    uid: u64,
    channel: u64,
    session: &str,
    failures: &mut u32,
) -> Stop {
    match listen(engine, ep, uid, channel, session, failures).await {
        Ok(never) => match never {},
        Err(stop) => stop,
    }
}

async fn listen(
    engine: &Rc<Engine>,
    ep: &Endpoints<'_>,
    uid: u64,
    channel: u64,
    session: &str,
    failures: &mut u32,
) -> Result<std::convert::Infallible, Stop> {
    let private = format!("private-channel_{channel}");
    let connection = json!({"client_id": uid.to_string()});
    let subscription = json!({"channel": private});
    let token = auth(ep, session, "connection", connection.clone()).await?;
    let channel_token = auth(ep, session, "channel", subscription.clone()).await?;
    let mut request = ep.realtime.into_client_request().map_err(|_| Stop::Retry)?;
    request
        .headers_mut()
        .insert("Origin", "https://kick.com".parse().map_err(|_| Stop::Retry)?);
    let (mut ws, _) = tokio::time::timeout(Duration::from_secs(30), crate::http::ws_connect(request))
        .await
        .map_err(|_| Stop::Retry)?
        .map_err(|_| Stop::Retry)?;
    send(&mut ws, json!({"connect":{"token":token,"name":"js"},"id":1})).await?;
    send(
        &mut ws,
        json!({"subscribe":{"channel":format!("channel_{channel}"),"flag":1},"id":2}),
    )
    .await?;
    send(
        &mut ws,
        json!({"subscribe":{"channel":private,"token":channel_token,"flag":1},"id":3}),
    )
    .await?;
    let never = Instant::now() + Duration::from_secs(365 * 86_400);
    let (mut renew_connection, mut renew_channel) = (never, never);
    // Kick pings every 25 seconds: silence well past that is a dead socket.
    let mut silence = Duration::from_secs(60);
    let mut next = 4u32;
    loop {
        let wake = renew_connection.min(renew_channel);
        let frame = tokio::select! {
            frame = tokio::time::timeout(silence, ws.next()) => frame,
            () = tokio::time::sleep_until(wake.into()) => {
                if renew_connection <= Instant::now() {
                    renew_connection = never;
                    let token = auth(ep, session, "connection", connection.clone()).await?;
                    send(&mut ws, json!({"id":next,"refresh":{"token":token}})).await?;
                } else {
                    renew_channel = never;
                    let token = auth(ep, session, "channel", subscription.clone()).await?;
                    send(&mut ws, json!({"id":next,"sub_refresh":{"channel":private,"token":token}})).await?;
                }
                next += 1;
                continue;
            }
        };
        let text = match frame {
            Ok(Some(Ok(Message::Text(text)))) => text,
            Ok(Some(Ok(Message::Ping(_)))) => {
                ws.flush().await.map_err(|_| Stop::Retry)?;
                continue;
            }
            Ok(Some(Ok(Message::Close(_)))) | Ok(Some(Err(_))) | Ok(None) | Err(_) => return Err(Stop::Retry),
            Ok(Some(Ok(_))) => continue,
        };
        // Several replies can come in one frame, one per line.
        for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
            let Ok(v) = serde_json::from_str::<Value>(line) else {
                continue;
            };
            if v.as_object().is_some_and(|o| o.is_empty()) {
                send(&mut ws, json!({})).await?;
                continue;
            }
            if v["error"].is_object() {
                return Err(Stop::Retry);
            }
            let expiry =
                |reply: &Value| (reply["expires"] == true).then(|| renew_at(reply["ttl"].as_u64().unwrap_or(0)));
            if let Some(reply) = v.get("connect") {
                renew_connection = expiry(reply).unwrap_or(never);
                if let Some(ping) = reply["ping"].as_u64().filter(|p| *p > 0) {
                    silence = Duration::from_secs(ping + 20);
                }
            } else if let Some(reply) = v.get("subscribe") {
                if v["id"] != 3 {
                    continue;
                }
                renew_channel = expiry(reply).unwrap_or(never);
                *failures = 0;
                if engine.kick_follows.session_phase.replace(Phase::Up) != Phase::Up {
                    crate::host::changed();
                }
                crate::say("Kick: listening for follows through the kick.com session.".into());
            } else if let Some(reply) = v.get("refresh") {
                renew_connection = expiry(reply).unwrap_or(never);
            } else if let Some(reply) = v.get("sub_refresh") {
                renew_channel = expiry(reply).unwrap_or(never);
            } else if let Some(push) = v.get("push") {
                if push.get("disconnect").is_some()
                    || (push["channel"] == private.as_str() && push.get("unsubscribe").is_some())
                {
                    return Err(Stop::Retry);
                }
                let data = &push["pub"]["data"];
                if push["channel"] == private.as_str() && data["event"] == "FollowerAdded" {
                    if let Some(follow) = follower(uid, channel, data) {
                        engine
                            .kick_follows
                            .ingest(engine, follow, super::follows::Feed::Session, false);
                    }
                }
            }
        }
    }
}

/// A cookie value as the browser keeps it, %XX decoded (a `+` stays).
fn cookie_value(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = |at: usize| bytes.get(at).and_then(|b| (*b as char).to_digit(16));
        match (bytes[i], hex(i + 1), hex(i + 2)) {
            (b'%', Some(hi), Some(lo)) => {
                out.push((hi * 16 + lo) as u8);
                i += 3;
            }
            (b, ..) => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// kick.com's session cookie among the browser's cookies.
fn session_cookie(cookies: &Value) -> Option<String> {
    cookies.as_array()?.iter().find_map(|c| {
        let domain = c["domain"].as_str()?.trim_start_matches('.');
        let value = c["value"].as_str()?;
        (c["name"] == COOKIE && (domain == "kick.com" || domain.ends_with(".kick.com")) && !value.is_empty())
            .then(|| cookie_value(value))
    })
}

/// Asks the browser at `address` (its DevTools socket) for its cookies every second until kick.com's
/// session cookie is there, then closes the browser. Fails when the browser goes away first.
pub(super) async fn wait_for_session(address: &str) -> Result<String, String> {
    let gone = || "the sign-in window was closed before signing in".to_owned();
    let (mut ws, _) = tokio_tungstenite::connect_async(address)
        .await
        .map_err(|e| format!("cannot talk to the browser: {e}"))?;
    let mut id = 0u64;
    loop {
        id += 1;
        ws.send(Message::text(
            json!({"id":id,"method":"Storage.getCookies"}).to_string(),
        ))
        .await
        .map_err(|_| gone())?;
        let reply = loop {
            match ws.next().await {
                Some(Ok(Message::Text(text))) => {
                    let v: Value = serde_json::from_str(&text).unwrap_or_default();
                    if v["id"] == id {
                        break v;
                    }
                }
                Some(Ok(Message::Close(_))) | Some(Err(_)) | None => return Err(gone()),
                Some(Ok(_)) => {}
            }
        };
        if let Some(token) = session_cookie(&reply["result"]["cookies"]) {
            let _ = ws
                .send(Message::text(json!({"id":id + 1,"method":"Browser.close"}).to_string()))
                .await;
            return Ok(token);
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
}

/// The sign-in window's own profile, beside the settings. Removed when the window closes: the session
/// is kept only sealed.
fn profile() -> std::path::PathBuf {
    crate::config_path().with_file_name(format!("kick-sign-in-{}", crate::engine::uuid()))
}

async fn sign_in() -> Result<String, String> {
    let browser = crate::overlay_shot::launch_window(profile(), LOGIN_URL)?;
    let address = crate::overlay_shot::devtools_address(&browser.profile).await?;
    let found = tokio::time::timeout(SIGN_IN_WAIT, wait_for_session(&address))
        .await
        .unwrap_or_else(|_| Err("the sign-in took too long".into()));
    browser.close(Duration::from_secs(5)).await;
    found
}

/// Opens the kick.com sign-in window (once: a second call while it is open does nothing).
pub(crate) fn start_sign_in(engine: &Rc<Engine>) {
    if engine.kick_follows.signing_in.replace(true) {
        return;
    }
    crate::host::changed();
    let engine = engine.clone();
    tokio::task::spawn_local(async move {
        let result = sign_in().await;
        engine.kick_follows.signing_in.set(false);
        match result {
            Ok(token) => {
                engine.kick_follows.session_ended.set(false);
                engine.change(|c| c.kick.session_token = token);
                crate::say("Kick: signed in to kick.com for follows.".into());
            }
            Err(error) => crate::warn(format!("Kick follows: {error}")),
        }
        crate::host::changed();
    });
}

/// Forgets the kick.com session.
pub(crate) fn sign_out(engine: &Rc<Engine>) {
    engine.kick_follows.session_ended.set(false);
    engine.change(|c| c.kick.session_token.clear());
    crate::host::changed();
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::net::TcpListener;

    /// One HTTP request read from `tcp`: its first line and its body.
    async fn http_request(tcp: &mut tokio::net::TcpStream) -> (String, String) {
        use tokio::io::AsyncReadExt;
        let mut data = Vec::new();
        let mut buf = [0u8; 4096];
        loop {
            let n = tcp.read(&mut buf).await.unwrap();
            data.extend_from_slice(&buf[..n]);
            let text = String::from_utf8_lossy(&data).into_owned();
            if let Some(end) = text.find("\r\n\r\n") {
                let length = text[..end]
                    .lines()
                    .find_map(|l| {
                        l.to_ascii_lowercase()
                            .strip_prefix("content-length:")
                            .map(|v| v.trim().parse::<usize>().unwrap())
                    })
                    .unwrap_or(0);
                if data.len() >= end + 4 + length {
                    let head = text[..end].to_owned();
                    assert!(head.contains("Bearer 130|session"), "the session goes as Bearer");
                    assert!(head.to_ascii_lowercase().contains("x-app-platform: web"));
                    return (
                        head.lines().next().unwrap().to_owned(),
                        text[end + 4..end + 4 + length].to_owned(),
                    );
                }
            }
            if n == 0 {
                panic!("the request ended early");
            }
        }
    }

    /// Kick's token routes: the channel token is empty once `ended` is set.
    async fn fake_auth(server: TcpListener, ended: Rc<std::cell::Cell<bool>>, asked: Rc<RefCell<Vec<String>>>) {
        use tokio::io::AsyncWriteExt;
        loop {
            let (mut tcp, _) = server.accept().await.unwrap();
            let (line, body) = http_request(&mut tcp).await;
            asked.borrow_mut().push(format!("{line} {body}"));
            let token = if line.contains("/channel") {
                assert_eq!(body, r#"{"channel":"private-channel_7"}"#);
                if ended.get() {
                    String::new()
                } else {
                    format!("chan{}", asked.borrow().len())
                }
            } else {
                assert_eq!(body, r#"{"client_id":"42"}"#);
                format!("conn{}", asked.borrow().len())
            };
            let reply = json!({"data":{"token":token}}).to_string();
            let _ = tcp
                .write_all(
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}",
                        reply.len()
                    )
                    .as_bytes(),
                )
                .await;
        }
    }

    use std::cell::RefCell;

    async fn next(peer: &mut tokio_tungstenite::WebSocketStream<tokio::net::TcpStream>) -> Value {
        loop {
            if let Message::Text(t) = peer.next().await.unwrap().unwrap() {
                return serde_json::from_str(&t).unwrap();
            }
        }
    }

    fn follow(id: &str, user: u64) -> Value {
        let inner = json!({"id":id,"channel":{"id":7,"slug":"yoda"},
            "user":{"id":user,"slug":format!("fan{user}"),"username":format!("Fan{user}")},
            "followers_count":100 + user,"created_at":"2026-12-13T22:00:00Z"});
        json!({"push":{"channel":"private-channel_7","pub":{"data":{"event":"FollowerAdded","data":inner.to_string()}}}})
    }

    #[test]
    fn the_session_listens_renews_and_stops_when_it_ends() {
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let mut action = crate::engine::tests::action("follow", "Follow", json!([]));
            action["triggers"] = json!([{"type": T_KICK_FOLLOW}]);
            let engine = crate::engine::tests::engine(json!({"actions": [action]}));
            engine.change(|c| {
                c.kick.channel = "yoda".into();
                c.kick.channel_id = Some(7);
                c.kick.channel_user_id = Some(42);
            });
            let http = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let realtime = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let auth_url = format!("http://{}/realtime/auth", http.local_addr().unwrap());
            let ws_url = format!("ws://{}/connection/websocket", realtime.local_addr().unwrap());
            let ended = Rc::new(std::cell::Cell::new(false));
            let asked = Rc::new(RefCell::new(Vec::new()));
            let centrifugo = async {
                let (tcp, _) = realtime.accept().await.unwrap();
                let mut peer = tokio_tungstenite::accept_async(tcp).await.unwrap();
                let connect = next(&mut peer).await;
                assert_eq!(connect["id"], 1);
                assert_eq!(connect["connect"]["token"], "conn1");
                assert_eq!(
                    next(&mut peer).await,
                    json!({"id":2,"subscribe":{"channel":"channel_7","flag":1}})
                );
                let subscribe = next(&mut peer).await;
                assert_eq!(subscribe["id"], 3);
                assert_eq!(subscribe["subscribe"]["channel"], "private-channel_7");
                assert_eq!(subscribe["subscribe"]["token"], "chan2");
                // Short lifetimes, so both renewals come within the test.
                let replies = [
                    json!({"id":1,"connect":{"client":"c","version":"5","expires":true,"ttl":2,"ping":25,"pong":true}}),
                    json!({"id":2,"subscribe":{}}),
                    json!({"id":3,"subscribe":{"expires":true,"ttl":3}}),
                ];
                let lines: Vec<String> = replies.iter().map(Value::to_string).collect();
                peer.send(Message::text(lines.join("\n"))).await.unwrap();
                // A ping is answered.
                peer.send(Message::text("{}")).await.unwrap();
                assert_eq!(next(&mut peer).await, json!({}));
                // Two follows, one of them twice, and one for another channel.
                for push in [follow("u-1", 501), follow("u-1", 501), follow("u-2", 502)] {
                    peer.send(Message::text(push.to_string())).await.unwrap();
                }
                let mut other = follow("u-3", 503);
                other["push"]["channel"] = "private-channel_8".into();
                peer.send(Message::text(other.to_string())).await.unwrap();
                // The connection token is renewed before it runs out.
                let refresh = next(&mut peer).await;
                assert!(refresh["refresh"]["token"].as_str().unwrap().starts_with("conn"));
                peer.send(Message::text(
                    json!({"id":refresh["id"],"refresh":{"expires":true,"ttl":3600}}).to_string(),
                ))
                .await
                .unwrap();
                let sub = next(&mut peer).await;
                assert_eq!(
                    sub["sub_refresh"],
                    json!({"channel":"private-channel_7","token":"chan4"})
                );
                ended.set(true);
                peer.send(Message::text(
                    json!({"id":sub["id"],"sub_refresh":{"expires":true,"ttl":2}}).to_string(),
                ))
                .await
                .unwrap();
                std::future::pending::<()>().await
            };
            let ep = Endpoints {
                auth: &auth_url,
                realtime: &ws_url,
            };
            let mut failures = 3;
            let desktop = async {
                let stop = run(&engine, &ep, 42, 7, "130|session", &mut failures).await;
                assert_eq!(stop, Stop::SessionEnded);
            };
            tokio::select! {
                _ = fake_auth(http, ended.clone(), asked.clone()) => unreachable!(),
                _ = centrifugo => unreachable!(),
                _ = desktop => {},
                _ = tokio::time::sleep(Duration::from_secs(15)) => panic!("the session didn't end: {:?}", asked.borrow()),
            }
            assert_eq!(failures, 0, "a subscription resets the retries");
            assert_eq!(engine.kick_follows.session_phase.get(), Phase::Up);
            crate::engine::tests::settle().await;
            let history = engine.history();
            assert_eq!(history.len(), 2);
            assert_eq!(history[0].args()["user"], "Fan501");
            assert_eq!(history[0].args()["userId"], 501);
            assert_eq!(history[0].args()["followersCount"], 601);
            assert_eq!(history[1].args()["userId"], 502);
            assert_eq!(asked.borrow().len(), 5, "two tokens, two renewals, then expiration");
        });
    }

    #[test]
    fn an_empty_channel_token_ends_the_session_before_connecting() {
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(json!({"actions": []}));
            let http = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let auth_url = format!("http://{}/auth", http.local_addr().unwrap());
            let ended = Rc::new(std::cell::Cell::new(true));
            let asked = Rc::new(RefCell::new(Vec::new()));
            let ep = Endpoints {
                auth: &auth_url,
                // Never reached.
                realtime: "ws://127.0.0.1:1/",
            };
            let mut failures = 0;
            tokio::select! {
                _ = fake_auth(http, ended, asked.clone()) => unreachable!(),
                stop = run(&engine, &ep, 42, 7, "130|session", &mut failures) => assert_eq!(stop, Stop::SessionEnded),
            }
            assert_eq!(asked.borrow().len(), 2);
        });
    }

    #[test]
    fn the_sign_in_waits_for_kicks_session_cookie() {
        crate::engine::tests::run(async {
            let server = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let address = format!("ws://{}/devtools/browser/x", server.local_addr().unwrap());
            let browser = async {
                let (tcp, _) = server.accept().await.unwrap();
                let mut peer = tokio_tungstenite::accept_async(tcp).await.unwrap();
                let mut asks = 0;
                loop {
                    let Message::Text(t) = peer.next().await.unwrap().unwrap() else {
                        continue;
                    };
                    let v: Value = serde_json::from_str(&t).unwrap();
                    if v["method"] == "Browser.close" {
                        return asks;
                    }
                    assert_eq!(v["method"], "Storage.getCookies");
                    asks += 1;
                    // Unrelated messages come between the answers.
                    peer.send(Message::text(json!({"method":"Target.targetCreated"}).to_string()))
                        .await
                        .unwrap();
                    let cookies = match asks {
                        1 => json!([{"name":"session_token","domain":".twitch.tv","value":"no"}]),
                        2 => json!([{"name":"session_token","domain":".kick.com","value":""}]),
                        _ => json!([{"name":"other","domain":"kick.com","value":"x"},
                            {"name":"session_token","domain":".kick.com","value":"130795575%7Cab+c%2F"}]),
                    };
                    peer.send(Message::text(
                        json!({"id":v["id"],"result":{"cookies":cookies}}).to_string(),
                    ))
                    .await
                    .unwrap();
                }
            };
            let (token, asks) = tokio::join!(wait_for_session(&address), browser);
            assert_eq!(token.unwrap(), "130795575|ab+c/");
            assert_eq!(asks, 3);
        });
    }

    #[test]
    fn a_closed_sign_in_window_is_an_error() {
        crate::engine::tests::run(async {
            let server = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let address = format!("ws://{}/", server.local_addr().unwrap());
            let browser = async {
                let (tcp, _) = server.accept().await.unwrap();
                let mut peer = tokio_tungstenite::accept_async(tcp).await.unwrap();
                let _ = peer.next().await;
                drop(peer);
            };
            let (token, ()) = tokio::join!(wait_for_session(&address), browser);
            assert!(token.unwrap_err().contains("closed"));
        });
    }
}

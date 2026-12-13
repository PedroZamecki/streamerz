//! Individual follows only. A public total can't identify a follower or distinguish
//! simultaneous follows and unfollows. The official feed uses the broadcaster's user id.
use super::*;
use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use std::{cell::RefCell, collections::VecDeque, time::Instant};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;

const EVENT: &str = "channel.followed";

pub(super) fn pusher(engine: &Rc<Engine>, channel: &str, data: &Value) {
    if engine.config().kick.follow_webhook
        || data
            .get("followed")
            .is_some_and(|v| v != true && v != 1 && v != "true" && v != "1")
    {
        return;
    }
    let Some(name) = data["username"].as_str().filter(|name| !name.trim().is_empty()) else {
        return;
    };
    let id = data.get("user_id").or_else(|| data.get("id"));
    let mut args = Obj::new();
    kick_broadcaster(engine, &mut args, channel);
    kick_user(&mut args, &json!({"username":name,"id":id,"slug":data["slug"]}));
    args.insert("followersCount".into(), data["followersCount"].clone());
    kick(engine, T_KICK_FOLLOW, "KickFollow", "Follow", &args);
}

#[derive(Deserialize)]
struct Follow {
    id: String,
    time: String,
    broadcaster: u64,
    user_id: u64,
    username: String,
    slug: Option<String>,
}

#[derive(Default)]
pub(crate) struct Webhook {
    key: tokio::sync::Mutex<Option<(Instant, Vec<u8>)>>,
    recent: RefCell<VecDeque<(u64, String)>>,
}

fn message_id(id: &str) -> bool {
    id.len() == 26 && id.bytes().all(|b| b.is_ascii_alphanumeric())
}

impl Webhook {
    fn deliver(&self, engine: &Rc<Engine>, item: Follow) -> bool {
        let channel = {
            let cfg = engine.config();
            let k = &cfg.kick;
            if !k.follow_webhook
                || k.channel_user_id != Some(item.broadcaster)
                || item.broadcaster == 0
                || item.user_id == 0
                || item.username.trim().is_empty()
                || !message_id(&item.id)
            {
                return false;
            }
            k.channel.clone()
        };
        let mut recent = self.recent.borrow_mut();
        if recent.iter().any(|(_, id)| *id == item.id) {
            return true;
        }
        if recent.len() == 2048 {
            recent.pop_front();
        }
        recent.push_back((item.broadcaster, item.id.clone()));
        drop(recent);
        let mut args = Obj::new();
        crate::platform_args::broadcaster(
            &mut args,
            "broadcastUsername",
            item.broadcaster.into(),
            channel.to_lowercase(),
            Some(&channel),
        );
        kick_user(
            &mut args,
            &json!({"id":item.user_id,"username":item.username,"slug":item.slug}),
        );
        args.insert("messageId".into(), item.id.into());
        args.insert("eventTimestamp".into(), item.time.into());
        args.insert("followersCount".into(), Value::Null);
        kick(engine, T_KICK_FOLLOW, "KickFollow", "Follow", &args);
        true
    }

    /// POST /kick/follows belongs to the user's own app. The hosted route never
    /// needs access to this server. Verify the exact bytes before parsing the JSON.
    pub(crate) async fn receive(&self, engine: &Rc<Engine>, headers: &[(&str, &str)], body: &[u8]) -> u16 {
        let active = || engine.kick_connected() && matches!(source(engine), Some(Source::Local(..)));
        if !active() {
            return 404;
        }
        if body.len() > 16384 {
            return 413;
        }
        let h = |name: &str| {
            let mut found = headers.iter().filter(|(k, _)| k.trim().eq_ignore_ascii_case(name));
            let v = found.next()?.1.trim();
            found.next().is_none().then_some(v)
        };
        if h("Kick-Event-Type") != Some(EVENT) || h("Kick-Event-Version") != Some("1") {
            return 204;
        }
        let (Some(id), Some(time), Some(signature)) = (
            h("Kick-Event-Message-Id"),
            h("Kick-Event-Message-Timestamp"),
            h("Kick-Event-Signature"),
        ) else {
            return 403;
        };
        if !message_id(id)
            || !crate::fmt::parse_iso(time).is_some_and(|t| t.abs_diff(crate::fmt::now_secs() as i64) < 300)
        {
            return 403;
        }
        let Ok(sig) = BASE64.decode(signature) else { return 403 };
        if !(256..=512).contains(&sig.len()) {
            return 403;
        }
        let mut cache = self.key.lock().await;
        if cache.as_ref().is_none_or(|(at, _)| at.elapsed().as_secs() >= 3600) {
            let Some(key) = public_key().await else { return 503 };
            *cache = Some((Instant::now(), key));
        }
        let (at, key) = cache.as_ref().unwrap();
        if !verified(key, id, time, body, &sig) {
            if at.elapsed().as_secs() > 60 {
                *cache = None;
            }
            return 403;
        }
        drop(cache);
        if !active() {
            return 404;
        }
        let Ok(payload) = serde_json::from_slice::<Value>(body) else {
            return 400;
        };
        let follower = &payload["follower"];
        if follower["is_anonymous"] == true {
            return 204;
        }
        let Ok(item) = serde_json::from_value(json!({
            "id":id,"time":time,"broadcaster":payload["broadcaster"]["user_id"],
            "user_id":follower["user_id"],"username":follower["username"],"slug":follower["channel_slug"]
        })) else {
            return 400;
        };
        self.deliver(engine, item);
        204
    }
}

fn verified(key: &[u8], id: &str, time: &str, body: &[u8], sig: &[u8]) -> bool {
    use ring::signature::{UnparsedPublicKey, RSA_PKCS1_2048_8192_SHA256};
    let mut signed = format!("{id}.{time}.").into_bytes();
    signed.extend_from_slice(body);
    UnparsedPublicKey::new(&RSA_PKCS1_2048_8192_SHA256, key)
        .verify(&signed, sig)
        .is_ok()
}

// Kick returns a PEM SubjectPublicKeyInfo. ring expects its inner PKCS#1 key.
fn rsa_key(pem: &str) -> Option<Vec<u8>> {
    let data = pem
        .trim()
        .strip_prefix("-----BEGIN PUBLIC KEY-----")?
        .strip_suffix("-----END PUBLIC KEY-----")?;
    let der = BASE64.decode(data.split_whitespace().collect::<String>()).ok()?;
    let [0x30, 0x82, a, b, 0x30, 0x0d, 0x06, 0x09, 0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x01, 0x05, 0x00, 0x03, 0x82, c, d, 0, key @ ..] =
        der.as_slice()
    else {
        return None;
    };
    (usize::from(u16::from_be_bytes([*a, *b])) + 4 == der.len()
        && usize::from(u16::from_be_bytes([*c, *d])) == key.len() + 1)
        .then(|| key.to_vec())
}

async fn public_key() -> Option<Vec<u8>> {
    let r = crate::http::request_once("GET", &format!("{KICK_API_BASE}/public-key"), &[], &[])
        .await
        .ok()?;
    if r.status != 200 {
        return None;
    }
    let v: Value = serde_json::from_slice(&r.body).ok()?;
    rsa_key(v["data"]["public_key"].as_str()?)
}

#[derive(PartialEq)]
enum Source {
    Local(u64, String, String),
    Hosted(u64),
    MissingApp,
    MissingHttp,
    SignedOut,
}

fn source(engine: &Engine) -> Option<Source> {
    let cfg = engine.config();
    let k = &cfg.kick;
    if !k.follow_webhook || k.channel.is_empty() || !engine.uses_trigger(T_KICK_FOLLOW) {
        return None;
    }
    let uid = k.channel_user_id.filter(|id| *id > 0)?;
    Some(match (k.client_id.trim(), k.client_secret.trim()) {
        ("", "") if engine.cloud.has_session() => Source::Hosted(uid),
        ("", "") => Source::SignedOut,
        ("", _) | (_, "") => Source::MissingApp,
        _ if !cfg.http.auto_start => Source::MissingHttp,
        (id, secret) => Source::Local(uid, id.into(), secret.into()),
    })
}

// Runs inside the connection future. Changes to the watched channel, trigger or
// account immediately drop the old stream. No requests or timers while disabled.
pub(super) async fn watch_channel(engine: &Rc<Engine>) {
    let mut cfg = engine.cfg_tx().subscribe();
    loop {
        let current = source(engine);
        let changed = async {
            loop {
                tokio::select! {
                    _=engine.cloud.session_changed.notified()=>{},
                    _=cfg.changed()=>{},
                }
                if current != source(engine) {
                    break;
                }
            }
        };
        let listen = async {
            match &current {
                None => {}
                Some(Source::SignedOut) => {
                    crate::warn("Kick follows: sign in to Streamerz or set up your own Kick app in Accounts.".into())
                }
                Some(Source::MissingApp) => crate::warn("Kick follows: set both the Kick client ID and secret.".into()),
                Some(Source::MissingHttp) => {
                    crate::warn("Kick follows: enable the HTTP server and forward only POST /kick/follows.".into())
                }
                Some(source) => {
                    let mut failures = 0;
                    loop {
                        let result = match source {
                            Source::Local(uid, id, secret) => subscribe(*uid, id, secret).await,
                            Source::Hosted(uid) => hosted(engine, *uid, &mut failures).await,
                            _ => unreachable!(),
                        };
                        if result.is_ok() {
                            if matches!(source, Source::Hosted(_)) {
                                // The relay requested a fresh session. Resume from the last delivery.
                                continue;
                            }
                            crate::say("Kick: subscribed to individual follows. Waiting for signed deliveries.".into());
                            break;
                        }
                        if failures == 0 {
                            crate::warn(
                                "Kick follows: the event service is unavailable or refused the subscription. Retrying."
                                    .into(),
                            )
                        }
                        tokio::time::sleep(crate::http::reconnect_delay(&mut failures, 300)).await;
                    }
                }
            }
            std::future::pending::<()>().await
        };
        tokio::select! {biased; _=changed=>{}, _=listen=>{} }
    }
}

async fn subscribe(uid: u64, id: &str, secret: &str) -> Result<(), ()> {
    // A user token always targets the signed-in channel. An app token can
    // subscribe to the channel being watched, even when they differ.
    let token = crate::oauth::token(
        KICK_TOKEN_URL,
        &[
            ("grant_type", "client_credentials"),
            ("client_id", id),
            ("client_secret", secret),
        ],
    )
    .await
    .map_err(|_| ())?;
    let list = api(
        &token.access,
        "GET",
        &format!("/events/subscriptions?broadcaster_user_id={uid}"),
        None,
    )
    .await
    .map_err(|_| ())?;
    if list["data"].as_array().ok_or(())?.iter().any(|s| {
        s["event"] == EVENT && s["version"] == 1 && s["method"] == "webhook" && s["broadcaster_user_id"] == uid
    }) {
        return Ok(());
    }
    let body = json!({"method":"webhook","broadcaster_user_id":uid,"events":[{"name":EVENT,"version":1}]});
    let response = api(&token.access, "POST", "/events/subscriptions", Some(body))
        .await
        .map_err(|_| ())?;
    response["data"]
        .as_array()
        .ok_or(())?
        .iter()
        .any(|s| {
            s["name"] == EVENT
                && s["version"] == 1
                && s["subscription_id"].as_str().is_some_and(|v| !v.is_empty())
                && s["error"].as_str().is_none_or(str::is_empty)
        })
        .then_some(())
        .ok_or(())
}

async fn hosted(engine: &Rc<Engine>, uid: u64, failures: &mut u32) -> Result<(), ()> {
    let cloud = &engine.cloud;
    let origin = crate::cloud::origin().ok_or(())?.replacen("http", "ws", 1);
    let mut url = format!("{origin}/api/v1/desktop/kick/follows/{uid}");
    if let Some((_, id)) = engine
        .kick_webhook
        .recent
        .borrow()
        .iter()
        .rev()
        .find(|(b, _)| *b == uid)
    {
        url.push_str("?after=");
        url.push_str(id);
    }
    let mut request = url.into_client_request().map_err(|_| ())?;
    {
        let _operation = cloud.operation.lock().await;
        let access = cloud.access_with(false).await.map_err(|_| ())?;
        request
            .headers_mut()
            .insert("Authorization", format!("Bearer {access}").parse().map_err(|_| ())?);
    }
    let (mut ws, _) = tokio::time::timeout(Duration::from_secs(30), crate::http::ws_connect(request))
        .await
        .map_err(|_| ())?
        .map_err(|_| ())?;
    *failures = 0;
    crate::say("Kick: connected to individual follows.".into());
    #[cfg(test)]
    println!("listening for follows");
    read_hosted(engine, uid, &mut ws).await
}

async fn read_hosted(engine: &Rc<Engine>, uid: u64, ws: &mut crate::http::Ws) -> Result<(), ()> {
    while let Some(Ok(frame)) = ws.next().await {
        match frame {
            Message::Text(text) if text.len() <= 16384 => {
                let item: Follow = serde_json::from_str(&text).map_err(|_| ())?;
                if item.broadcaster != uid || !engine.cloud.has_session() || !engine.kick_webhook.deliver(engine, item)
                {
                    return Err(());
                }
            }
            Message::Ping(_) => ws.flush().await.map_err(|_| ())?,
            Message::Close(Some(frame)) if frame.reason == "Renew" => return Ok(()),
            Message::Close(_) => break,
            _ => {}
        }
    }
    Err(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renewal_returns_before_the_transport_closes() {
        use tokio_tungstenite::tungstenite::protocol::{frame::coding::CloseCode, CloseFrame};
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(json!({"actions":[]}));
            let server = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let url = format!("ws://{}", server.local_addr().unwrap());
            let relay = async {
                let (tcp, _) = server.accept().await.unwrap();
                let mut peer = tokio_tungstenite::accept_async(tcp).await.unwrap();
                peer.close(Some(CloseFrame {
                    code: CloseCode::Normal,
                    reason: "Renew".into(),
                }))
                .await
                .unwrap();
                std::future::pending::<()>().await;
            };
            let desktop = async {
                let (mut ws, _) = crate::http::ws_connect(url).await.unwrap();
                assert!(read_hosted(&engine, 42, &mut ws).await.is_ok());
            };
            tokio::select! {
                _ = relay => unreachable!(),
                _ = desktop => {},
                _ = tokio::time::sleep(Duration::from_secs(5)) => panic!("stuck waiting for the old socket"),
            }
        });
    }

    #[test]
    fn individual_follows_reach_history_once() {
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let mut action = crate::engine::tests::action("follow", "Follow", json!([]));
            action["triggers"] = json!([{"type": T_KICK_FOLLOW}]);
            let engine = crate::engine::tests::engine(json!({"actions": [action]}));
            engine.change(|c| {
                c.kick.channel = "yoda".into();
                c.kick.channel_user_id = Some(42);
                c.kick.follow_webhook = true;
            });
            let data = json!({"id":"00000000000000000000000001","time":"2026-12-13T18:00:00Z","broadcaster":42,"user_id":123,"username":"Follower","slug":"follower"});
            assert!(engine
                .kick_webhook
                .deliver(&engine, serde_json::from_value(data.clone()).unwrap()));
            assert!(engine
                .kick_webhook
                .deliver(&engine, serde_json::from_value(data.clone()).unwrap()));
            let mut wrong = data;
            wrong["broadcaster"] = 43.into();
            assert!(!engine
                .kick_webhook
                .deliver(&engine, serde_json::from_value(wrong).unwrap()));
            crate::engine::tests::settle().await;
            let history = engine.history();
            assert_eq!(history.len(), 1);
            assert_eq!(history[0].args["user"], "Follower");
            assert_eq!(history[0].args["userId"], 123);
        });
    }

    #[test]
    #[ignore = "run by the local web integration with STREAMERZ_KICK_TEST"]
    fn through_worker() {
        let mut input = String::new();
        std::io::stdin().read_line(&mut input).unwrap();
        let (port, token) = input.trim().split_once(' ').unwrap();
        crate::engine::tests::run(async {
            let mut action = crate::engine::tests::action("follow", "Test", json!([]));
            action["triggers"] = json!([{"type": T_KICK_FOLLOW}]);
            let e = crate::engine::tests::engine(json!({"actions": [action]}));
            e.cloud.local_test_session(port.parse().unwrap(), token.into());
            e.change(|c| {
                c.kick.channel = "test".into();
                c.kick.channel_user_id = Some(42);
                c.kick.follow_webhook = true;
            });
            tokio::select! {
                _ = watch_channel(&e) => panic!("listener stopped"),
                _ = tokio::time::sleep(Duration::from_secs(25)) => panic!("only {} follows", e.history().len()),
                _ = async {
                    while e.history().len()<16 { crate::engine::tests::settle().await; }
                    crate::engine::tests::settle().await;
                    let h=e.history();
                    assert_eq!(h.len(),16);
                    for id in 1..=16 {
                        assert!(h.iter().any(|r|r.name=="Test" && r.args["userId"]==id && r.args["user"]==format!("Fan{id}") && r.args["broadcastUserId"]==42));
                    }
                } => {}
            }
        });
    }
}

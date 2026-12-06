//! A live read through a hidden Chromium (when turned on in TikTok's settings): a real browser's
//! connection, for when TikTok treats Streamerz's own one differently. TikTok's live page hides the
//! chat from a hidden browser, so it isn't opened: the browser loads a bare tiktok.com page (no
//! scripts, no pictures) and opens the live's WebSocket from it. Its frames come over the debugging
//! socket; Streamerz sends the heartbeats and acks, as on its own connection.
//!
//! The browser runs only while the live is read, with a profile of its own that goes with it.

use super::feeds::{Event, Feed, Tx};
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::time::Duration;
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::Message;

/// A tiny page on TikTok's own address: the socket opens from it as from TikTok.
const PAGE: &str = "https://www.tiktok.com/robots.txt";

/// Switches that keep the browser small: no pictures, no GPU, nothing of its own in the background.
const LIGHT: [&str; 7] = [
    "--blink-settings=imagesEnabled=false",
    "--disable-gpu",
    "--disable-background-networking",
    "--disable-component-update",
    "--disable-sync",
    "--no-pings",
    "--disable-features=Translate,OptimizationHints,MediaRouter",
];

/// Reads `url` (the live's WebSocket) until it ends; the reason it ended.
pub async fn run(url: String, ttwid: String, tx: Tx, out: mpsc::UnboundedReceiver<Vec<u8>>) -> String {
    let browser = match crate::overlay_shot::launch_with(800, 600, true, &LIGHT) {
        Ok(browser) => browser,
        Err(err) => return err,
    };
    let why = read(&browser.profile, &url, &ttwid, &tx, out)
        .await
        .err()
        .unwrap_or_else(|| "closed".into());
    browser.close(Duration::ZERO).await;
    why
}

/// The script that opens the socket on the page: it answers once the socket is open.
fn open_script(url: &str) -> String {
    format!(
        "new Promise((ok, no) => {{ const s = new WebSocket({url}); s.binaryType = 'arraybuffer'; \
         window.__streamerz = s; const t = setTimeout(() => no('no answer'), 20000); \
         s.onopen = () => {{ clearTimeout(t); ok(true); }}; s.onerror = () => {{ clearTimeout(t); no('refused'); }}; }})",
        url = Value::String(url.into())
    )
}

fn send_script(bytes: &[u8]) -> String {
    use base64::Engine as _;
    let data = base64::engine::general_purpose::STANDARD.encode(bytes);
    format!("window.__streamerz?.readyState === 1 && window.__streamerz.send(Uint8Array.from(atob('{data}'), c => c.charCodeAt(0)))")
}

async fn read(
    profile: &std::path::Path,
    url: &str,
    ttwid: &str,
    tx: &Tx,
    mut out: mpsc::UnboundedReceiver<Vec<u8>>,
) -> Result<(), String> {
    let address = crate::overlay_shot::devtools_address(profile).await?;
    let (mut ws, _) = tokio_tungstenite::connect_async(address)
        .await
        .map_err(|e| format!("cannot talk to the browser: {e}"))?;
    let mut next = 0u64;
    // One request, and its answer (what the browser says meanwhile is let go: nothing is open yet).
    macro_rules! call {
        ($session:expr, $method:expr, $params:expr) => {{
            next += 1;
            let mut request = json!({"id": next, "method": $method, "params": $params});
            if let Some(session) = $session {
                request["sessionId"] = Value::String(String::clone(session));
            }
            ws.send(Message::text(request.to_string()))
                .await
                .map_err(|e| format!("the browser went away: {e}"))?;
            loop {
                let message = tokio::time::timeout(Duration::from_secs(30), ws.next())
                    .await
                    .map_err(|_| format!("the browser didn't answer {}", $method))?
                    .ok_or("the browser went away")?
                    .map_err(|e| format!("the browser went away: {e}"))?;
                let Message::Text(text) = message else { continue };
                let message: Value = serde_json::from_str(&text).unwrap_or_default();
                if message["id"] == next {
                    if let Some(error) = message["error"]["message"].as_str() {
                        break Err(format!("{}: {error}", $method));
                    }
                    break Ok::<Value, String>(message["result"].clone());
                }
            }
        }};
    }
    let none: Option<&String> = None;
    // The browser's own name, without the "Headless" TikTok would see.
    let agent = call!(none, "Browser.getVersion", json!({}))?["userAgent"]
        .as_str()
        .unwrap_or_default()
        .replace("HeadlessChrome", "Chrome");
    let target = call!(none, "Target.createTarget", json!({"url": "about:blank"}))?;
    let attached = call!(
        none,
        "Target.attachToTarget",
        json!({"targetId": target["targetId"], "flatten": true})
    )?;
    let session = attached["sessionId"]
        .as_str()
        .ok_or("the browser opened no page")?
        .to_owned();
    let page = Some(&session);
    call!(page, "Network.enable", json!({}))?;
    if !agent.is_empty() {
        call!(page, "Network.setUserAgentOverride", json!({"userAgent": agent}))?;
    }
    if !ttwid.is_empty() {
        call!(
            page,
            "Network.setCookie",
            json!({"name": "ttwid", "value": ttwid, "domain": ".tiktok.com", "path": "/",
                "secure": true, "httpOnly": true, "sameSite": "None"})
        )?;
    }
    let went = call!(page, "Page.navigate", json!({"url": PAGE}))?;
    if let Some(error) = went["errorText"].as_str().filter(|e| !e.is_empty()) {
        return Err(format!("tiktok.com didn't open: {error}"));
    }
    let opened = call!(
        page,
        "Runtime.evaluate",
        json!({"expression": open_script(url), "awaitPromise": true, "returnByValue": true})
    )?;
    if opened["exceptionDetails"].is_object() {
        let why = opened["exceptionDetails"]["exception"]["value"]
            .as_str()
            .unwrap_or("refused")
            .to_owned();
        return Err(format!("TikTok's live {why}"));
    }
    let _ = tx.send(Event::Up(Feed::Browser));
    loop {
        tokio::select! {
            bytes = out.recv() => {
                let Some(bytes) = bytes else { return Ok(()) };
                next += 1;
                let request = json!({"id": next, "sessionId": session, "method": "Runtime.evaluate",
                    "params": {"expression": send_script(&bytes)}});
                ws.send(Message::text(request.to_string()))
                    .await
                    .map_err(|e| format!("the browser went away: {e}"))?;
            }
            message = ws.next() => {
                let message = message
                    .ok_or("the browser went away")?
                    .map_err(|e| format!("the browser went away: {e}"))?;
                let Message::Text(text) = message else { continue };
                let message: Value = serde_json::from_str(&text).unwrap_or_default();
                match message["method"].as_str().unwrap_or_default() {
                    "Network.webSocketFrameReceived" if message["params"]["response"]["opcode"] == 2 => {
                        use base64::Engine as _;
                        let data = message["params"]["response"]["payloadData"].as_str().unwrap_or_default();
                        if let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(data) {
                            let _ = tx.send(Event::Frame(Feed::Browser, bytes));
                        }
                    }
                    "Network.webSocketClosed" => return Err("TikTok closed the hidden browser's connection".into()),
                    "Inspector.detached" | "Target.targetCrashed" => return Err("the hidden browser's page closed".into()),
                    _ => {}
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_page_scripts_carry_the_address_and_bytes_safely() {
        let open = super::open_script("wss://webcast-ws.tiktok.com/x?a=1&b='2'");
        assert!(
            open.contains(r#"new WebSocket("wss://webcast-ws.tiktok.com/x?a=1&b='2'")"#),
            "{open}"
        );
        let send = super::send_script(&[0, 255, 10]);
        assert!(send.contains("atob('AP8K')"), "{send}");
    }
}

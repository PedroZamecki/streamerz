//! TikTok's page in the browser can stop being heard while it still looks fine: it answers, but TikTok gives
//! its requests nothing back. Only a new page helps, so one that a message failed on is replaced, less
//! often each time that didn't help. What each request got is kept for the log.

use super::{Bridge, HandoffError};
use serde_json::{json, Value};
use std::cell::{Cell, RefCell};
use std::time::{Duration, Instant};

/// How long before the page is replaced again, by how many new ones in a row didn't help.
const AGAIN: [Duration; 3] = [
    Duration::from_secs(60),
    Duration::from_secs(300),
    Duration::from_secs(600),
];
const CLOSE: Duration = Duration::from_millis(if cfg!(test) { 200 } else { 10_000 });

#[derive(Default)]
pub(super) struct Care {
    /// Pages replaced since a message last went through, and when the last one was.
    replaced: Cell<usize>,
    at: Cell<Option<Instant>>,
    /// TikTok took nothing from a new page either: only the person can look.
    refusing: Cell<bool>,
    /// What the last message got, for the log.
    said: RefCell<String>,
}

impl Bridge {
    /// Closes TikTok's page, so the next request opens a new one. False when it was replaced too recently.
    pub(crate) async fn replace_page(&self) -> bool {
        let replaced = self.care.replaced.get();
        let wait = replaced
            .checked_sub(1)
            .map_or(Duration::ZERO, |n| AGAIN[n.min(AGAIN.len() - 1)]);
        if !self.is_connected() || self.care.at.get().is_some_and(|at| at.elapsed() < wait) {
            return false;
        }
        self.care.replaced.set(replaced + 1);
        self.care.at.set(Some(Instant::now()));
        self.params.borrow_mut().take();
        crate::warn(format!(
            "TikTok: opening a new TikTok page in the browser, the last one stopped working ({})",
            self.said()
        ));
        let serial = self.serial();
        if let Err(HandoffError::Timeout) = self.call_raw_with_timeout(json!({"op": "close"}), CLOSE).await {
            if self.serial() == serial {
                self.restart();
            }
        }
        true
    }

    /// A message went through.
    pub(super) fn page_worked(&self) {
        self.care.replaced.set(0);
        self.care.at.set(None);
        self.trust_page();
    }

    pub(super) fn trust_page(&self) {
        if self.care.refusing.replace(false) {
            crate::host::changed();
        }
    }

    /// TikTok took nothing from a new page either. True the first time, until a message goes through.
    pub(crate) fn page_refused(&self) -> bool {
        let first = !self.care.refusing.replace(true);
        if first {
            crate::host::changed();
        }
        first
    }

    pub(super) fn page_warning(&self) -> Option<&'static str> {
        self.care
            .refusing
            .get()
            .then(|| crate::i18n::tr("accounts.tiktok_sending.refusing"))
    }

    /// Another message's turn: what the last one got isn't about it.
    pub(crate) fn start_message(&self) {
        self.care.said.borrow_mut().clear();
    }

    pub(super) fn note_said(&self, said: String) {
        *self.care.said.borrow_mut() = said;
    }

    /// What the last message got, for the log. Never what it said.
    pub(crate) fn said(&self) -> String {
        self.care.said.borrow().clone()
    }
}

/// Only fixed events cross into the log. A browser can send arbitrary text, including credentials.
pub(super) fn diagnostic(code: &str) -> Option<&'static str> {
    Some(match code {
        "page.opening" => "opening the hidden page",
        "page.restored" => "found the previous page after the extension restarted",
        "page.idle" => "closing the idle page",
        "page.closed" => "closed the page",
        "page.unreachable" => "lost contact with the page",
        "page.failed" => "the page answered but its request failed",
        "page.replacing" => "discarding the page after a failure",
        "account.ready" => "the browser confirmed the account",
        "account.loadFailed" => "could not load the account",
        "account.loginRequired" => "the browser needs a TikTok login",
        "account.sessionChanged" => "the browser login changed",
        "heartbeat.missed" => "missed a reply from Streamerz",
        "heartbeat.recovered" => "Streamerz is answering again",
        "relay.opened" => "opened the live connection through the page",
        "relay.closed" => "the live connection through the page closed",
        "send.pending" => "waiting for the previous attempt, no new post",
        "send.recalled" => "returned a saved answer, no new post",
        "send.unknown" => "the previous attempt has no recorded answer, no new post",
        "send.recordFailed" => "could not record the attempt, nothing sent",
        _ => return None,
    })
}

/// The extension's answer in words, for the log: how TikTok answered and how old its page was.
pub(super) fn describe(reply: &Value) -> String {
    let mut words = Vec::new();
    match reply["error"].as_str() {
        Some(why) => {
            let reason = match why {
                "Failed to fetch" | "TikTok's page gave no answer" => why,
                _ => "browser request failed",
            };
            let code = reply["code"]
                .as_str()
                .filter(|code| matches!(*code, "request_failed" | "not_sent" | "login_required"))
                .unwrap_or("unknown");
            words.push(format!("{reason}, code {code}"));
        }
        None => {
            let body = reply["body"].as_str().unwrap_or_default();
            words.push(format!(
                "TikTok answered HTTP {}",
                reply["status"].as_u64().unwrap_or(0)
            ));
            words.push(match serde_json::from_str::<Value>(body) {
                Ok(json) if json["status_code"].is_i64() => format!("its code {}", json["status_code"]),
                _ => format!("{} bytes that aren't an answer", body.len()),
            });
        }
    }
    let trace = &reply["trace"];
    if let Some(mime) = trace["type"].as_str().and_then(|s| s.split(';').next()) {
        if matches!(
            mime,
            "text/plain" | "text/html" | "application/json" | "application/octet-stream" | "other"
        ) {
            words.push(format!("as {mime}"));
        }
    }
    if let Some(check) = trace["check"].as_str().filter(|s| !s.is_empty()) {
        words.push(if check == "bdturing-verify" {
            "asking for a check: bdturing-verify".into()
        } else {
            "asking for verification".into()
        });
    }
    if let Some(ms) = trace["ms"].as_u64() {
        words.push(format!("in {ms} ms"));
    }
    if let Some(secs) = trace["page"].as_u64() {
        words.push(format!("on a page open for {}", crate::engine::chatlog::span(secs)));
    }
    words.join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_is_described_without_what_was_said() {
        let empty = json!({"status": 200, "body": "", "trace": {"page": 3480, "ms": 212, "type": "text/plain", "size": 0, "check": "bdturing-verify"}});
        assert_eq!(
            describe(&empty),
            "TikTok answered HTTP 200, 0 bytes that aren't an answer, as text/plain, asking for a check: bdturing-verify, in 212 ms, on a page open for 58 min"
        );
        let refused = json!({"status": 200, "body": "{\"status_code\":4003,\"data\":{\"prompts\":\"secret\"}}"});
        assert_eq!(describe(&refused), "TikTok answered HTTP 200, its code 4003");
        let threw = json!({"error": "Failed to fetch", "code": "request_failed"});
        assert_eq!(describe(&threw), "Failed to fetch, code request_failed");
        let bad = json!({"error":"secret", "code":"secret", "trace":{"type":"secret", "check":"secret"}});
        assert!(!describe(&bad).contains("secret"));
        assert_eq!(
            diagnostic("send.recalled"),
            Some("returned a saved answer, no new post")
        );
        assert!(diagnostic("secret").is_none());
    }

    #[test]
    fn a_page_is_replaced_less_often_while_that_does_not_help() {
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(async {
            let bridge = Bridge::default();
            assert!(!bridge.replace_page().await, "no browser to ask");
            let mut wire = bridge.test_sender("run-1");
            let (done, ()) = tokio::join!(bridge.replace_page(), async {
                let asked: Value = serde_json::from_str(&wire.recv().await.unwrap()).unwrap();
                assert_eq!(asked["op"], "close");
                bridge.test_reply(asked["id"].as_u64().unwrap(), json!({}));
            });
            assert!(done);
            assert!(!bridge.replace_page().await, "too soon");
            bridge.care.at.set(Instant::now().checked_sub(AGAIN[0]));
            // One that can't even close its page is asked to connect again.
            assert!(bridge.replace_page().await);
            assert!(!bridge.is_connected());
            let _wire = bridge.test_sender("run-1");
            bridge.care.at.set(Instant::now().checked_sub(AGAIN[0]));
            assert!(!bridge.replace_page().await, "it waits longer now");
            assert!(bridge.page_refused() && !bridge.page_refused(), "told once");
            assert!(bridge.sending_warning().is_some());
            bridge.page_worked();
            assert!(bridge.sending_warning().is_none());
            assert!(bridge.replace_page().await, "it worked in between");
        });
    }
}

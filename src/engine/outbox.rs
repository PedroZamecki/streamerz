//! The line TikTok messages wait in. They go through a browser and a page that can both be gone for a
//! moment, so a message is tried until it is sent, refused or too old: late is better than never, and
//! never twice.

use super::Engine;
use crate::i18n::{tr, trf};
use crate::tiktok_bridge::SendError;
use std::{
    rc::Rc,
    time::{Duration, Instant},
};

/// The most messages that wait their turn: past that, a reply would come long after its question.
const WAITING: usize = 10;
/// How long a message is worth sending.
pub(crate) const KEEP: Duration = Duration::from_secs(90);
/// How long the chat is watched for a message whose answer was lost.
const ECHO: Duration = Duration::from_millis(if cfg!(test) { 300 } else { 4000 });
/// How often a message that waits looks again. Nothing looks while none waits.
const LOOK: Duration = Duration::from_millis(250);
/// A wait shorter than this isn't worth telling.
const QUIET: Duration = Duration::from_secs(3);
/// The waits between tries that never left.
const RETRY: [u64; 4] = [1, 2, 5, 10];

pub(crate) struct Waiting {
    text: String,
    /// The line shown for it in the chat.
    local: Option<u64>,
    at: Instant,
    /// The live and the account it was written for (none yet known while TikTok was away): it never
    /// goes to another.
    room: Option<String>,
    user: String,
}

/// How a message ended when it wasn't seen to be sent.
#[derive(Debug, PartialEq, Eq)]
enum Failed {
    NotSent(String),
    /// It may be in the live: only the person can look.
    Unsure,
}

impl Engine {
    /// Puts a TikTok message in line. One task sends them in order, waiting the time set in Accounts
    /// between two (TikTok hides or refuses comments that come too fast), and ends when none waits.
    pub(super) fn tiktok_queue(self: &Rc<Self>, text: String, local: Option<u64>) {
        let (room, user) = (
            self.tiktok().and_then(|t| t.room_written_to()),
            self.tiktok_bridge.writing_as(),
        );
        let start = {
            let mut st = self.st.borrow_mut();
            if st.tiktok_out.len() >= WAITING {
                drop(st);
                if let Some(seq) = local {
                    self.chat_unlocal(seq);
                }
                crate::error(format!(
                    "TikTok: message not sent, the queue is full ({WAITING} waiting)"
                ));
                let n = WAITING.to_string();
                self.chat_note("tiktok", trf("chat.tiktok_queue_full", &[("count", &n)]));
                crate::tiktok_bridge::push_desktop_state(self);
                return;
            }
            st.tiktok_out.push_back(Waiting {
                text,
                local,
                at: Instant::now(),
                room,
                user,
            });
            !std::mem::replace(&mut st.tiktok_sending, true)
        };
        crate::tiktok_bridge::push_desktop_state(self);
        crate::tiktok_bridge::recover(self, true);
        if !start {
            return;
        }
        let e = self.clone();
        tokio::task::spawn_local(async move {
            // Said once for each time TikTok goes, not once for each message.
            let mut told = false;
            loop {
                let next = {
                    let mut st = e.st.borrow_mut();
                    let next = st.tiktok_out.pop_front();
                    if next.is_none() {
                        st.tiktok_sending = false;
                    }
                    next.map(|item| (item, st.tiktok_sent_at))
                };
                crate::tiktok_bridge::push_desktop_state(&e);
                let Some((message, last)) = next else { return };
                let gap = e.cfg.borrow().tiktok.send_gap();
                if let Some(wait) = last.and_then(|at| (at + gap).checked_duration_since(Instant::now())) {
                    tokio::time::sleep(wait.min(KEEP.saturating_sub(message.at.elapsed()))).await;
                }
                let started = Instant::now();
                e.tiktok_bridge.start_message();
                let result = e.tiktok_deliver(&message, &mut told).await;
                e.st.borrow_mut().tiktok_sent_at = Some(Instant::now());
                crate::tiktok_bridge::push_desktop_state(&e);
                let about = if result.is_ok() {
                    String::new()
                } else {
                    e.tiktok_about(&message)
                };
                match result {
                    Ok(()) => e.chat_sent("tiktok", message.local, started, Ok(()), about),
                    Err(Failed::NotSent(why)) => e.chat_sent("tiktok", message.local, started, Err(why), about),
                    Err(Failed::Unsure) => e.chat_unsure("tiktok", message.local, &about),
                }
            }
        });
    }

    /// Whether the browser and the live are both there to send through.
    fn tiktok_can_send(&self) -> bool {
        let b = &self.tiktok_bridge;
        // Whose account it is comes first: a message is never sent as somebody else.
        self.tiktok_connected() && b.is_connected() && !b.login_required() && !b.user().is_empty()
    }

    /// Whether what is missing comes back by itself. Not live, never set up or logged out don't.
    fn tiktok_comes_back(&self) -> bool {
        (self.tiktok_connected() || self.tiktok_recovering())
            && crate::tiktok_bridge::set_up(&self.cfg.borrow())
            && !self.tiktok_bridge.login_required()
    }

    async fn tiktok_deliver(self: &Rc<Self>, message: &Waiting, told: &mut bool) -> Result<(), Failed> {
        let b = &self.tiktok_bridge;
        let mut tries = 0usize;
        // Where it went when its answer was lost, until that is settled.
        let mut lost: Option<Option<String>> = None;
        let mut why = String::new();
        let waiting = Instant::now();
        let mut key = b.message_id();
        let mut blocked = false;
        loop {
            let late = message.at.elapsed() >= KEEP;
            // Asked again with the same key, the browser says what became of it, or sends it now if it
            // never did. Any other browser run, or none, doesn't know, and could post it twice.
            if let Some(ledger) = &lost {
                let another = b.is_connected() && b.ledger() != *ledger;
                if ledger.is_none() || another || late || !self.tiktok_comes_back() {
                    let reason = if ledger.is_none() {
                        "the browser cannot recall earlier sends"
                    } else if another {
                        "the browser restarted"
                    } else if late {
                        "the wait expired"
                    } else {
                        "the live or account is unavailable"
                    };
                    crate::debug(format!("TikTok: no second post because {reason}"));
                    return Err(Failed::Unsure);
                }
            }
            if !self.tiktok_can_send() {
                if !self.tiktok_comes_back() {
                    return Err(Failed::NotSent(self.tiktok_absent()));
                }
                if late {
                    return Err(Failed::NotSent(self.tiktok_late(&why)));
                }
                crate::tiktok_bridge::recover(self, true);
                if !*told && waiting.elapsed() >= QUIET {
                    *told = true;
                    crate::debug("TikTok: a message is waiting for the live or browser account to return".into());
                    self.chat_note("tiktok", tr("chat.tiktok_waiting").to_string());
                }
                tokio::time::sleep(LOOK).await;
                continue;
            }
            if late {
                return Err(Failed::NotSent(self.tiktok_late(&why)));
            }
            if self.tiktok_elsewhere(message) {
                return Err(match lost {
                    Some(_) => Failed::Unsure,
                    None => Failed::NotSent(tr("chat.tiktok_changed").to_string()),
                });
            }
            let ledger = b.ledger();
            if let (Some(seq), 0) = (message.local, tries) {
                self.chat_expect_echo(seq);
            }
            let serial = b.serial();
            crate::debug(format!(
                "TikTok: chat attempt {} on connection {serial}, {} ms since queued, {}",
                tries + 1,
                message.at.elapsed().as_millis(),
                if lost.is_some() {
                    "checking the previous attempt with the same key"
                } else if blocked {
                    "after replacing the page"
                } else {
                    "sending"
                }
            ));
            let failed = match crate::tiktok_bridge::send_message(self, &message.text, &key).await {
                Ok(()) => {
                    *told = false;
                    return Ok(());
                }
                Err(failed) => failed,
            };
            why = failed.reason().to_owned();
            tries += 1;
            match failed {
                SendError::Refused(why) => return Err(Failed::NotSent(why)),
                // It stopped before this try left. An earlier one may have.
                SendError::NeedsPerson(_) if lost.is_some() => return Err(Failed::Unsure),
                SendError::NeedsPerson(why) => return Err(Failed::NotSent(why)),
                SendError::NotSent(_) => {
                    crate::debug(format!("TikTok: a message waits ({why})"));
                    let secs = RETRY[(tries - 1).min(RETRY.len() - 1)];
                    let left = KEEP.saturating_sub(message.at.elapsed());
                    tokio::time::sleep(Duration::from_secs(secs).min(left)).await;
                }
                // The page is what fails, not the message: once more from a new page, as a new message,
                // when it surely isn't in the live.
                SendError::Blocked { why, sure } => {
                    if self.tiktok_arrived(message.local).await {
                        return Ok(());
                    }
                    let fresh = !blocked && b.serial() == serial && b.replace_page().await;
                    if !sure && (message.local.is_none() || !self.tiktok_read_elsewhere()) {
                        crate::debug("TikTok: no independent chat confirmation, no second post".into());
                        return Err(Failed::Unsure);
                    }
                    if !fresh {
                        self.tiktok_refusing();
                        return Err(Failed::NotSent(trf("chat.tiktok_blocked", &[("why", &why)])));
                    }
                    blocked = true;
                    lost = None;
                    key = b.message_id();
                }
                SendError::Unknown(_) => {
                    if self.tiktok_arrived(message.local).await {
                        return Ok(());
                    }
                    if lost.is_some() {
                        // This message is given up, and the next one gets a page that works.
                        if b.serial() == serial {
                            b.replace_page().await;
                        }
                        return Err(Failed::Unsure);
                    }
                    lost = Some(ledger);
                }
            }
        }
    }

    /// Whether the live or the account isn't the one the message was written for.
    fn tiktok_elsewhere(&self, message: &Waiting) -> bool {
        let room = self.tiktok().and_then(|t| t.room_id());
        message.room.is_none()
            || message.room != room
            || (!message.user.is_empty() && message.user != self.tiktok_bridge.user())
    }

    /// Whether the live's own copy of a message came, which takes the place of the line shown for it.
    async fn tiktok_arrived(&self, local: Option<u64>) -> bool {
        let Some(seq) = local else { return false };
        let since = Instant::now();
        loop {
            if self.chat_echoed(seq) {
                crate::debug("TikTok: confirmed the message in the live, no second post".into());
                return true;
            }
            if since.elapsed() >= ECHO {
                crate::debug(format!(
                    "TikTok: no copy in the live after {} ms",
                    since.elapsed().as_millis()
                ));
                return false;
            }
            tokio::time::sleep(LOOK).await;
        }
    }

    /// Whether the live is read some way that doesn't need the browser's page, so a message that is in it
    /// would have been seen.
    fn tiktok_read_elsewhere(&self) -> bool {
        use crate::tiktok::{feeds::Feed, FeedState};
        self.tiktok().is_some_and(|t| {
            t.feeds()
                .iter()
                .any(|(feed, state)| *feed != Feed::Extension && *state == FeedState::Up)
        })
    }

    /// A new page didn't help: said once, until a message goes through.
    fn tiktok_refusing(&self) {
        if self.tiktok_bridge.page_refused() && !cfg!(test) && !self.dev() {
            let why = tr("accounts.tiktok_sending.refusing");
            crate::notify::send(crate::notify::Kind::Login, "Streamerz", why);
        }
    }

    /// The facts a log needs about a message that failed, never what it said.
    fn tiktok_about(&self, message: &Waiting) -> String {
        use crate::tiktok::FeedState;
        let b = &self.tiktok_bridge;
        let ways: Vec<&str> = self.tiktok().map_or_else(Vec::new, |t| {
            let up = t.feeds().into_iter().filter(|(_, state)| *state == FeedState::Up);
            up.map(|(feed, _)| feed.name()).collect()
        });
        let said = b.said();
        format!(
            "{}; {} characters, {} after it was written; live read through {}; extension {}",
            if said.is_empty() {
                "it never left Streamerz"
            } else {
                &said
            },
            message.text.chars().count(),
            super::chatlog::span(message.at.elapsed().as_secs()),
            if ways.is_empty() {
                "nothing".into()
            } else {
                ways.join(" and ")
            },
            if b.is_connected() {
                b.version()
            } else {
                "not connected".into()
            },
        )
    }

    /// Why nothing can be sent, when waiting won't help.
    fn tiktok_absent(&self) -> String {
        if self.tiktok_bridge.login_required() {
            tr("chat.tiktok_login").to_string()
        } else {
            "TikTok isn't connected to a live".to_string()
        }
    }

    fn tiktok_late(&self, why: &str) -> String {
        let secs = KEEP.as_secs().to_string();
        let why = if !why.is_empty() {
            why
        } else if self.tiktok_can_send() {
            return tr("chat.tiktok_slow").to_string();
        } else if self.tiktok_connected() {
            tr("chat.tiktok_no_browser")
        } else {
            tr("chat.tiktok_no_live")
        };
        trf("chat.tiktok_late", &[("seconds", &secs), ("why", why)])
    }

    /// Snapshot of the TikTok send queue for bridge `desktop_state` telemetry:
    /// `(depth, limit, state, next_send_at_unix_ms)`.
    pub fn tiktok_queue_telemetry(&self) -> (usize, usize, &'static str, Option<u64>) {
        let (depth, last_sent) = {
            let st = self.st.borrow();
            (st.tiktok_out.len(), st.tiktok_sent_at)
        };
        let gap = self.cfg.borrow().tiktok.send_gap();
        let next_send_at = last_sent
            .and_then(|at| (at + gap).checked_duration_since(std::time::Instant::now()))
            .filter(|rem| !rem.is_zero())
            .map(|rem| crate::templates::clock::now_ms().saturating_add(rem.as_millis() as u64));
        let state =
            if !self.tiktok_bridge.is_connected() || self.tiktok_bridge.login_required() || !self.tiktok_bridge.ready()
            {
                "unavailable"
            } else if depth >= WAITING {
                "full"
            } else if depth > 0 || next_send_at.is_some() {
                "paced"
            } else {
                "ready"
            };
        (depth, WAITING, state, next_send_at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tiktok::{TikTokHandle, TikTokStatus};
    use serde_json::{json, Value};
    use tokio::sync::mpsc::UnboundedReceiver;

    /// An engine reading a live, set up to send, with no extension connected yet.
    fn live(room: &str) -> (Rc<Engine>, TikTokHandle) {
        let mut c = crate::Config::default();
        c.window.chat.total = 100;
        c.tiktok.channel = "pedrozamecki".into();
        c.tiktok.bridge_token = "ab".repeat(32);
        c.tiktok.send_gap_ms = Some(500);
        let e = Engine::new(std::sync::Arc::new(tokio::sync::watch::channel(c).0), |_| {});
        let tiktok = TikTokHandle::test_live(room);
        e.set_tiktok(tiktok.clone());
        (e, tiktok)
    }

    fn say(e: &Rc<Engine>, text: &str) {
        e.send_chat_list(&["tiktok"], text, false, false, None);
    }

    /// The next message the extension is asked to send, answering what it is asked before it.
    async fn sending(e: &Rc<Engine>, wire: &mut UnboundedReceiver<String>, wait_ms: u64) -> Option<Value> {
        loop {
            let text = tokio::time::timeout(Duration::from_millis(wait_ms), wire.recv())
                .await
                .ok()??;
            let asked: Value = serde_json::from_str(&text).unwrap();
            let Some(id) = asked["id"].as_u64() else { continue };
            if asked["url"].as_str().is_some_and(|url| url.contains("/room/chat/")) {
                return Some(asked);
            }
            e.tiktok_bridge.test_reply(
                id,
                json!({"params": {"aid": "1988", "device_id": "42"}, "page": "page-1"}),
            );
        }
    }

    async fn reply(e: &Rc<Engine>, asked: &Value, answer: Value) {
        assert!(e.tiktok_bridge.test_reply(asked["id"].as_u64().unwrap(), answer));
        tokio::time::sleep(Duration::from_millis(50)).await;
    }

    fn accepted() -> Value {
        json!({"status": 200, "body": "{\"status_code\":0}"})
    }

    fn notes(e: &Rc<Engine>) -> Vec<String> {
        let (_, _, lines) = e.chat_sync(0, 0);
        lines.iter().filter(|l| l.note).map(|l| l.text.to_string()).collect()
    }

    fn run(test: impl std::future::Future<Output = ()>) {
        let _g = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::engine::tests::run(test);
    }

    #[test]
    fn a_message_waits_for_the_browser_and_goes_once() {
        run(async {
            let (e, _tiktok) = live("1");
            say(&e, "hello");
            tokio::time::sleep(Duration::from_millis(300)).await;
            assert!(notes(&e).is_empty(), "a short wait is no news");
            let mut wire = e.tiktok_bridge.test_sender("run-1");
            let asked = sending(&e, &mut wire, 1000)
                .await
                .expect("it goes when the browser is back");
            assert_eq!(asked["key"].as_str().map(str::len), Some(32));
            reply(&e, &asked, accepted()).await;
            assert!(sending(&e, &mut wire, 700).await.is_none(), "only once");
            assert!(notes(&e).is_empty(), "{:?}", notes(&e));
        });
    }

    #[test]
    fn a_message_that_never_left_is_tried_again() {
        run(async {
            let (e, _tiktok) = live("1");
            let mut wire = e.tiktok_bridge.test_sender("run-1");
            say(&e, "hello");
            let first = sending(&e, &mut wire, 1000).await.unwrap();
            reply(
                &e,
                &first,
                json!({"error": "TikTok's page isn't open", "code": "not_sent"}),
            )
            .await;
            let second = sending(&e, &mut wire, 2000).await.expect("tried again");
            assert_eq!(first["key"], second["key"]);
            reply(&e, &second, accepted()).await;
            assert!(notes(&e).is_empty());
        });
    }

    #[test]
    fn a_lost_answer_is_asked_for_with_the_same_key() {
        run(async {
            let (e, _tiktok) = live("1");
            let mut wire = e.tiktok_bridge.test_sender("run-1");
            say(&e, "hello");
            let first = sending(&e, &mut wire, 1000).await.unwrap();
            e.tiktok_bridge.test_disconnect();
            tokio::time::sleep(Duration::from_millis(100)).await;
            let mut wire = e.tiktok_bridge.test_sender("run-1");
            let again = sending(&e, &mut wire, 2000).await.expect("asked what became of it");
            assert_eq!(first["key"], again["key"], "the extension knows it is the same message");
            reply(&e, &again, accepted()).await;
            assert!(notes(&e).is_empty());
        });
    }

    /// What TikTok's page is asked next: "close", or the text of a message.
    async fn next(e: &Rc<Engine>, wire: &mut UnboundedReceiver<String>, wait_ms: u64) -> Option<Value> {
        loop {
            let text = tokio::time::timeout(Duration::from_millis(wait_ms), wire.recv())
                .await
                .ok()??;
            let asked: Value = serde_json::from_str(&text).unwrap();
            let Some(id) = asked["id"].as_u64() else { continue };
            if asked["op"] == "close" || asked["url"].as_str().is_some_and(|url| url.contains("/room/chat/")) {
                return Some(asked);
            }
            e.tiktok_bridge.test_reply(
                id,
                json!({"params": {"aid": "1988", "device_id": "42"}, "page": "page-1"}),
            );
        }
    }

    fn empty() -> Value {
        json!({"status": 200, "body": "", "trace": {"page": 3480, "ms": 212, "type": "text/plain", "size": 0}})
    }

    /// The same page was asked for the rest of a live after TikTok stopped answering it.
    #[test]
    fn a_page_tiktok_stopped_answering_is_replaced_and_the_message_goes() {
        run(async {
            crate::capture(true);
            let (e, tiktok) = live("1");
            tiktok.set_native(true);
            let mut wire = e.tiktok_bridge.test_sender("run-1");
            say(&e, "hello");
            let first = next(&e, &mut wire, 1000).await.unwrap();
            reply(&e, &first, empty()).await;
            let close = next(&e, &mut wire, 1000).await.expect("a new page");
            assert_eq!(close["op"], "close");
            reply(&e, &close, json!({})).await;
            let second = next(&e, &mut wire, 2000).await.expect("sent from the new page");
            assert_ne!(
                first["key"], second["key"],
                "asked with the first key, the browser repeats its answer"
            );
            reply(&e, &second, accepted()).await;
            assert!(notes(&e).is_empty(), "{:?}", notes(&e));
            assert!(e.tiktok_bridge.sending_warning().is_none());
            let log = crate::capture(false).join("\n");
            assert!(
                log.contains("opening a new TikTok page") && log.contains("on a page open for 58 min"),
                "{log}"
            );
        });
    }

    #[test]
    fn a_message_that_did_arrive_is_not_sent_from_the_new_page() {
        run(async {
            let (e, tiktok) = live("1");
            tiktok.set_native(true);
            let mut wire = e.tiktok_bridge.test_sender("run-1");
            say(&e, "hello");
            let first = next(&e, &mut wire, 1000).await.unwrap();
            e.log_chat(&copy(&e, "hello"));
            reply(&e, &first, empty()).await;
            assert!(next(&e, &mut wire, 900).await.is_none(), "it is in the live");
            assert!(notes(&e).is_empty());
        });
    }

    /// With nothing else reading the live nobody can say that an empty answer posted nothing.
    #[test]
    fn a_message_nobody_can_look_for_is_not_sent_twice() {
        run(async {
            let (e, _tiktok) = live("1");
            let mut wire = e.tiktok_bridge.test_sender("run-1");
            say(&e, "hello");
            let first = next(&e, &mut wire, 1000).await.unwrap();
            reply(&e, &first, empty()).await;
            let close = next(&e, &mut wire, 1000)
                .await
                .expect("the next message gets a new page");
            assert_eq!(close["op"], "close");
            reply(&e, &close, json!({})).await;
            assert!(next(&e, &mut wire, 900).await.is_none());
            assert_eq!(notes(&e), [tr("chat.tiktok_unsure")]);
        });
    }

    /// Both pages turned away: said with its facts, once in Accounts, and not tried in a loop.
    #[test]
    fn a_new_page_that_does_not_help_is_told_with_the_facts() {
        run(async {
            crate::capture(true);
            let (e, tiktok) = live("1");
            tiktok.set_native(true);
            let mut wire = e.tiktok_bridge.test_sender("run-1");
            say(&e, "hello secret");
            for _ in 0..2 {
                let asked = next(&e, &mut wire, 2000).await.unwrap();
                reply(&e, &asked, json!({"status": 403, "body": "<html>"})).await;
                if let Some(close) = next(&e, &mut wire, 900).await {
                    assert_eq!(close["op"], "close");
                    reply(&e, &close, json!({})).await;
                }
            }
            assert!(next(&e, &mut wire, 900).await.is_none(), "not in a loop");
            assert!(notes(&e)[0].contains("HTTP 403"), "{:?}", notes(&e));
            assert_eq!(
                e.tiktok_bridge.sending_warning(),
                Some(tr("accounts.tiktok_sending.refusing"))
            );
            let log = crate::capture(false).join("\n");
            for fact in [
                "TikTok answered HTTP 403",
                "12 characters",
                "the direct connection",
                "1 in a row, 0 went before",
            ] {
                assert!(log.contains(fact), "{fact}: {log}");
            }
            assert!(!log.contains("secret"));
            // The next message still tries, and one that goes ends it.
            say(&e, "again");
            let asked = next(&e, &mut wire, 2000).await.unwrap();
            reply(&e, &asked, accepted()).await;
            assert!(e.tiktok_bridge.sending_warning().is_none());
        });
    }

    /// A page whose requests fail is replaced for the next message; this one may have been posted.
    #[test]
    fn a_page_that_fails_is_replaced_for_the_next_message() {
        run(async {
            let (e, tiktok) = live("1");
            tiktok.set_native(true);
            let mut wire = e.tiktok_bridge.test_sender("run-1");
            say(&e, "hello");
            for _ in 0..2 {
                let asked = next(&e, &mut wire, 2000).await.unwrap();
                assert!(asked["key"].is_string());
                reply(
                    &e,
                    &asked,
                    json!({"error": "Failed to fetch", "code": "request_failed"}),
                )
                .await;
            }
            let close = next(&e, &mut wire, 2000).await.unwrap();
            assert_eq!(close["op"], "close");
            reply(&e, &close, json!({})).await;
            assert_eq!(notes(&e), [tr("chat.tiktok_unsure")]);
        });
    }

    /// The platform's copy of what this account said.
    fn copy(e: &Rc<Engine>, text: &str) -> crate::commands::Chat {
        crate::commands::Chat {
            platform: "tiktok".into(),
            user: e.tiktok_bridge.user(),
            user_id: e.tiktok_bridge.uid(),
            msg_id: "m1".into(),
            text: text.into(),
            ..Default::default()
        }
    }

    #[test]
    fn a_message_is_confirmed_and_goes_once_with_history_off() {
        run(async {
            let (e, _tiktok) = live("1");
            e.change(|c| c.window.chat.save_history = false);
            let mut wire = e.tiktok_bridge.test_sender("run-1");
            say(&e, "hello");
            let first = sending(&e, &mut wire, 1000).await.unwrap();
            // Its copy comes, but the browser's answer is lost: the same browser is asked again.
            e.log_chat(&copy(&e, "hello"));
            e.tiktok_bridge.test_disconnect();
            tokio::time::sleep(Duration::from_millis(100)).await;
            let mut wire = e.tiktok_bridge.test_sender("run-1");
            let again = sending(&e, &mut wire, 2000).await.expect("asked what became of it");
            assert_eq!(first["key"], again["key"], "the same message, not a second one");
            assert!(e.st.borrow().tiktok_sending);
            reply(&e, &again, accepted()).await;
            assert!(!e.st.borrow().tiktok_sending, "confirmed");
            assert!(sending(&e, &mut wire, 700).await.is_none(), "only once");
        });
    }

    /// The line of a message still waiting is there until the next clean-up: its copy confirms it.
    #[test]
    fn a_message_is_confirmed_when_history_goes_off_while_it_waits() {
        run(async {
            for overlay in [false, true] {
                let (e, _tiktok) = live("1");
                let (tx, _heard) = tokio::sync::mpsc::unbounded_channel();
                if overlay {
                    let mut subs = crate::engine::events::Subs::new();
                    subs.entry("Chat".into()).or_default().insert("Line".to_string());
                    e.listen(1, &subs, &tx);
                }
                let mut wire = e.tiktok_bridge.test_sender("");
                say(&e, "hello");
                let seq = e.chat_last_seq();
                sending(&e, &mut wire, 1000).await.unwrap();
                e.change(|c| c.window.chat.save_history = false);
                e.log_chat(&copy(&e, "hello"));
                assert!(e.chat_echoed(seq), "its copy confirms it (overlay: {overlay})");
                // The answer is lost, and this extension can't be asked: the copy is what says it went.
                e.tiktok_bridge.test_disconnect();
                tokio::time::sleep(Duration::from_millis(400)).await;
                assert!(!e.st.borrow().tiktok_sending);
                let mut wire = e.tiktok_bridge.test_sender("");
                assert!(sending(&e, &mut wire, 700).await.is_none(), "only once");
            }
        });
    }

    /// An older extension can't say what became of a message: it is never sent again blindly.
    #[test]
    fn an_uncertain_message_is_never_posted_twice() {
        run(async {
            let (e, _tiktok) = live("1");
            let mut wire = e.tiktok_bridge.test_sender("");
            say(&e, "hello");
            let first = sending(&e, &mut wire, 1000).await.unwrap();
            assert!(first["key"].is_null());
            e.tiktok_bridge.test_disconnect();
            let mut wire = e.tiktok_bridge.test_sender("");
            assert!(sending(&e, &mut wire, 1500).await.is_none());
            let said = notes(&e);
            assert!(
                said.len() == 1 && said[0].contains(tr("chat.tiktok_unsure")),
                "{said:?}"
            );
        });
    }

    /// A browser that restarted remembers nothing: asked about the message, it would post it again.
    #[test]
    fn a_restarted_browser_is_never_asked_to_send_it_again() {
        run(async {
            let (e, _tiktok) = live("1");
            let mut wire = e.tiktok_bridge.test_sender("run-1");
            say(&e, "hello");
            sending(&e, &mut wire, 1000).await.unwrap();
            e.tiktok_bridge.test_disconnect();
            let mut wire = e.tiktok_bridge.test_sender("run-2");
            assert!(sending(&e, &mut wire, 1500).await.is_none());
            let said = notes(&e);
            assert_eq!(said, [tr("chat.tiktok_unsure")]);
        });
    }

    /// While the account is read again nothing goes: it may be another one by now.
    #[test]
    fn a_message_waits_for_the_account_to_be_known() {
        run(async {
            let (e, _tiktok) = live("1");
            let mut wire = e.tiktok_bridge.test_sender("run-1");
            e.tiktok_bridge.test_disconnect();
            say(&e, "hello");
            wire = {
                drop(wire);
                e.tiktok_bridge.test_sender("run-1")
            };
            e.tiktok_bridge.test_account("", "");
            assert!(sending(&e, &mut wire, 700).await.is_none());
            e.tiktok_bridge.test_account("another", "7");
            assert!(sending(&e, &mut wire, 700).await.is_none());
            assert!(notes(&e)[0].contains(tr("chat.tiktok_changed")));
        });
    }

    /// What is written while a live is away is for that live, not for the next one.
    #[test]
    fn a_message_written_while_the_live_is_away_never_goes_to_the_next_one() {
        run(async {
            let (e, tiktok) = live("1");
            let mut wire = e.tiktok_bridge.test_sender("run-1");
            tiktok.set_status(TikTokStatus::Error("lost, retrying in 5s".into()));
            tiktok.lose_room();
            say(&e, "hello");
            tokio::time::sleep(Duration::from_millis(50)).await;
            tiktok.set_status(TikTokStatus::Connected("live".into()));
            tiktok.set_room(Some("2"));
            assert!(sending(&e, &mut wire, 800).await.is_none());
            assert!(notes(&e)[0].contains(tr("chat.tiktok_changed")));
        });
    }

    #[test]
    fn a_message_too_old_is_not_sent_even_the_first_time() {
        run(async {
            let (e, _tiktok) = live("1");
            let mut wire = e.tiktok_bridge.test_sender("run-1");
            let old = Waiting {
                text: "hello".into(),
                local: None,
                at: Instant::now() - KEEP,
                room: Some("1".into()),
                user: String::new(),
            };
            let ended = e.tiktok_deliver(&old, &mut false).await;
            assert_eq!(ended, Err(Failed::NotSent(tr("chat.tiktok_slow").to_string())));
            assert!(sending(&e, &mut wire, 100).await.is_none());
        });
    }

    /// A busy chat drops old lines: one that is gone says nothing about the message.
    #[test]
    fn a_line_pushed_out_of_the_chat_is_not_an_answer() {
        run(async {
            let (e, _tiktok) = live("1");
            let mut wire = e.tiktok_bridge.test_sender("");
            say(&e, "hello");
            sending(&e, &mut wire, 1000).await.unwrap();
            e.chat_clear("tiktok");
            e.tiktok_bridge.test_disconnect();
            tokio::time::sleep(Duration::from_millis(900)).await;
            assert!(
                notes(&e).iter().any(|note| note == tr("chat.tiktok_unsure")),
                "{:?}",
                notes(&e)
            );
        });
    }

    #[test]
    fn a_message_never_goes_to_another_live_or_from_another_account() {
        run(async {
            let (e, tiktok) = live("1");
            say(&e, "hello");
            tiktok.set_room(Some("2"));
            let mut wire = e.tiktok_bridge.test_sender("run-1");
            assert!(sending(&e, &mut wire, 800).await.is_none());
            assert!(notes(&e)[0].contains(tr("chat.tiktok_changed")));

            let (e, _tiktok) = live("1");
            e.tiktok_bridge.test_account("another", "7");
            say(&e, "hello");
            let mut wire = e.tiktok_bridge.test_sender("run-1");
            assert!(sending(&e, &mut wire, 800).await.is_none());
            assert!(notes(&e)[0].contains(tr("chat.tiktok_changed")));
        });
    }

    /// What waiting can't fix is said at once, and what can is given up after a while.
    #[test]
    fn a_message_is_not_kept_for_nothing() {
        run(async {
            let (e, _tiktok) = live("1");
            e.tiktok_bridge.test_state(true, false, true, "");
            say(&e, "hello");
            tokio::time::sleep(Duration::from_millis(100)).await;
            assert!(notes(&e)[0].contains(tr("chat.tiktok_login")));

            let (e, _tiktok) = live("1");
            let old = Waiting {
                text: "hello".into(),
                local: None,
                at: Instant::now() - KEEP,
                room: None,
                user: String::new(),
            };
            let why = e.tiktok_deliver(&old, &mut false).await.unwrap_err();
            assert!(
                matches!(&why, Failed::NotSent(why) if why.contains(tr("chat.tiktok_no_browser"))),
                "{why:?}"
            );
        });
    }

    /// A reply to every chat still goes to TikTok when its live was only lost for a moment.
    #[test]
    fn a_live_lost_for_a_moment_is_still_written_to() {
        run(async {
            let (e, tiktok) = live("1");
            assert!(!e.tiktok_recovering());
            tiktok.set_status(TikTokStatus::Error("lost, retrying in 5s".into()));
            tiktok.lose_room();
            assert!(e.tiktok_recovering());
            let mut wire = e.tiktok_bridge.test_sender("run-1");
            e.send_chat("all", "hello", false);
            assert!(sending(&e, &mut wire, 600).await.is_none(), "it waits for the live");
            tiktok.set_status(TikTokStatus::Connected("live".into()));
            tiktok.set_room(Some("1"));
            let asked = sending(&e, &mut wire, 1000).await.expect("then it goes");
            reply(&e, &asked, accepted()).await;
            // The live ending is no loss: nothing waits for it.
            tiktok.set_status(TikTokStatus::Standby("not live".into()));
            assert!(!e.tiktok_recovering());
        });
    }
}

//! Events for WebSocket clients: each connection subscribes to sources and types (or "*"); `emit`
//! sends `{timeStamp, event: {source, type}, data}` to the ones that want it, and builds nothing
//! when nobody does.

use super::globals::iso_now;
use super::Engine;
use crate::model::Obj;
use serde::{ser::SerializeMap, Serialize};
use serde_json::Value;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::rc::{Rc, Weak};
use std::sync::Arc;
use tokio::sync::{mpsc::UnboundedSender, Notify};

pub const MAX_PENDING_EVENTS: usize = 4096;
pub const MAX_PENDING_BYTES: usize = 8 << 20;

#[derive(Default)]
struct Pending {
    events: VecDeque<Arc<str>>,
    bytes: usize,
    overloaded: bool,
}

/// One external reader's live events. The front stays charged until the socket accepts the write.
#[derive(Default)]
pub struct EventQueue {
    pending: RefCell<Pending>,
    ready: Notify,
    overflow: Notify,
}

impl EventQueue {
    fn enqueue(&self, event: &Arc<str>) -> bool {
        let mut pending = self.pending.borrow_mut();
        if pending.overloaded {
            return false;
        }
        if pending.events.len() == MAX_PENDING_EVENTS || event.len() > MAX_PENDING_BYTES - pending.bytes {
            *pending = Pending {
                overloaded: true,
                ..Pending::default()
            };
            self.overflow.notify_one();
            return false;
        }
        if pending.events.is_empty() {
            self.ready.notify_one();
        }
        pending.bytes += event.len();
        pending.events.push_back(event.clone());
        true
    }

    pub async fn front(&self) -> Arc<str> {
        loop {
            if let Some(event) = self.pending.borrow().events.front() {
                return event.clone();
            }
            self.ready.notified().await;
        }
    }

    pub fn sent(&self) {
        let mut pending = self.pending.borrow_mut();
        if let Some(event) = pending.events.pop_front() {
            pending.bytes -= event.len();
        }
    }

    /// Race this against the whole session, including writes and requests that await other services.
    pub async fn overloaded(&self) {
        if !self.pending.borrow().overloaded {
            self.overflow.notified().await;
        }
    }
}

/// A connection's subscriptions: source -> types ("*" for all).
pub type Subs = HashMap<String, HashSet<String>>;

pub struct Listener {
    id: u64,
    subs: Subs,
    target: Target,
}

enum Target {
    Internal(UnboundedSender<Arc<str>>),
    External(Weak<EventQueue>),
}

impl Target {
    fn enqueue(&self, event: &Arc<str>) -> bool {
        match self {
            Self::Internal(tx) => tx.send(event.clone()).is_ok(),
            Self::External(queue) => queue.upgrade().is_some_and(|queue| queue.enqueue(event)),
        }
    }
}

fn wants(subs: &Subs, source: &str, kind: &str) -> bool {
    subs.get(source).is_some_and(|t| t.contains(kind) || t.contains("*"))
}

/// Kinds of event one connection may subscribe to, all sources together (Streamer.bot has about 900; a
/// client asking for more names than that is making them up, and each would be kept and copied).
pub const MOST_SUBSCRIBED: usize = 2048;

/// Merge (or remove) a Subscribe/UnSubscribe request's `events` object.
pub fn update(subs: &mut Subs, events: &Value, add: bool) {
    let Some(m) = events.as_object() else { return };
    let mut count: usize = subs.values().map(HashSet::len).sum();
    for (source, kinds) in m {
        let kinds = kinds
            .as_array()
            .map(|a| a.iter().filter_map(Value::as_str).collect::<Vec<_>>());
        let set = subs.entry(source.clone()).or_default();
        for k in kinds.unwrap_or_default() {
            if add {
                if count < MOST_SUBSCRIBED && set.insert(k.into()) {
                    count += 1;
                }
            } else if k == "*" {
                count -= set.len();
                set.clear();
            } else if set.remove(k) {
                count -= 1;
            }
        }
        if set.is_empty() {
            subs.remove(source);
        }
    }
}

fn connection_event(kind: &str) -> bool {
    kind.ends_with("Connected")
        || kind.ends_with("Disconnected")
        || kind == "BroadcastMonitoringStarted"
        || kind == "BroadcastMonitoringEnded"
}

/// An event as the connections get it, written straight from what it was made of.
#[derive(Serialize)]
struct Event<'a, T> {
    #[serde(rename = "timeStamp")]
    time: String,
    event: Name<'a>,
    data: T,
}

#[derive(Serialize)]
struct Name<'a> {
    source: &'a str,
    #[serde(rename = "type")]
    kind: &'a str,
}

/// An event's fields, then the arguments of the run it is about.
pub(super) struct WithArguments<'a>(pub Value, pub &'a Obj);

impl Serialize for WithArguments<'_> {
    fn serialize<S: serde::Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        let mut map = to.serialize_map(None)?;
        for (name, value) in self.0.as_object().into_iter().flatten() {
            map.serialize_entry(name, value)?;
        }
        map.serialize_entry("arguments", self.1)?;
        map.end()
    }
}

impl Engine {
    /// Send an event to the connections subscribed to it; `data` is only built if one is.
    pub fn emit<T: Serialize>(&self, source: &str, kind: &str, data: impl FnOnce() -> T) {
        // A connection came or went: the window's status and chat follow.
        if connection_event(kind) {
            crate::host::changed();
        }
        if !self.hub.borrow().iter().any(|l| wants(&l.subs, source, kind)) {
            return;
        }
        let data = data();
        let event = Event {
            time: iso_now(),
            event: Name { source, kind },
            data,
        };
        let Ok(text) = serde_json::to_string(&event) else {
            return;
        };
        let msg: Arc<str> = text.into();
        // Closed and overloaded connections drop out at admission.
        self.hub
            .borrow_mut()
            .retain(|l| !wants(&l.subs, source, kind) || l.target.enqueue(&msg));
    }

    /// Whether anyone listens to this event (to skip work for Raw events).
    pub fn listening(&self, source: &str, kind: &str) -> bool {
        self.hub.borrow().iter().any(|l| wants(&l.subs, source, kind))
    }

    /// Whether anyone listens to any event of this source.
    pub fn listening_to(&self, source: &str) -> bool {
        self.hub
            .borrow()
            .iter()
            .any(|l| l.subs.get(source).is_some_and(|t| !t.is_empty()))
    }

    /// A temporary subscription used inside the engine.
    pub fn listen(&self, id: u64, subs: &Subs, tx: &UnboundedSender<Arc<str>>) {
        self.set_listener(id, subs, Target::Internal(tx.clone()));
    }

    /// An external event feed's subscriptions changed (an empty set removes it).
    pub fn listen_external(&self, id: u64, subs: &Subs, queue: &Rc<EventQueue>) {
        if !queue.pending.borrow().overloaded {
            self.set_listener(id, subs, Target::External(Rc::downgrade(queue)));
        }
    }

    pub fn unlisten(&self, id: u64) {
        self.hub.borrow_mut().retain(|listener| listener.id != id);
    }

    fn set_listener(&self, id: u64, subs: &Subs, target: Target) {
        let mut hub = self.hub.borrow_mut();
        hub.retain(|l| l.id != id);
        if !subs.is_empty() {
            hub.push(Listener {
                id,
                subs: subs.clone(),
                target,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    // Clients read these: borrowing instead of copying mustn't change a byte.
    #[test]
    fn events_are_written_as_they_were_from_a_copy() {
        let args: Obj = serde_json::from_value(
            json!({"user": "Ana \"\u{1}\u{2028}😀", "n": 1, "big": u64::MAX, "f": 1.0,
            "small": 0.1, "no": null, "yes": true, "list": [1, {"b": 2, "a": []}], "empty": {}}),
        )
        .unwrap();
        let e = Engine::new(
            Arc::new(tokio::sync::watch::channel(crate::Config::default()).0),
            |_| {},
        );
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let mut subs = Subs::new();
        update(&mut subs, &json!({"Raw": ["*"]}), true);
        e.listen(1, &subs, &tx);
        let mut same = |kind: &str, data: Value| {
            let got = rx.try_recv().unwrap();
            let time = serde_json::from_str::<Value>(&got).unwrap()["timeStamp"].clone();
            let want = json!({"timeStamp": time, "event": {"source": "Raw", "type": kind}, "data": data});
            assert_eq!(&*got, want.to_string());
        };
        e.emit("Raw", "One", || &args);
        same("One", json!(args));
        e.emit("Raw", "Two", || json!(args));
        same("Two", json!(args));
        e.emit("Raw", "Three", || WithArguments(json!({"id": "x", "n": null}), &args));
        same("Three", json!({"id": "x", "n": null, "arguments": args}));
    }

    // Each Subscribe could add names without end, all kept for the connection and copied on every change.
    #[test]
    fn a_connection_subscribes_to_so_many_kinds_at_most() {
        let mut subs = Subs::new();
        let many: Vec<String> = (0..MOST_SUBSCRIBED + 100).map(|n| format!("Kind{n}")).collect();
        update(&mut subs, &json!({"Twitch": many[..1000], "Kick": many[1000..]}), true);
        assert_eq!(subs.values().map(HashSet::len).sum::<usize>(), MOST_SUBSCRIBED);
        update(&mut subs, &json!({"Twitch": ["*"]}), false);
        update(&mut subs, &json!({"Twitch": ["ChatMessage", "Kind0"]}), true);
        assert!(
            wants(&subs, "Twitch", "ChatMessage"),
            "what was given back may be asked for again"
        );
        update(&mut subs, &json!({"Kick": ["Kind1000"]}), false);
        update(&mut subs, &json!({"Kick": ["Kind1000"]}), true);
        assert!(wants(&subs, "Kick", "Kind1000"));
    }

    #[tokio::test]
    async fn admission_enforces_count_and_bytes_including_the_frame_being_written() {
        for (one, count) in [
            ("{}".into(), MAX_PENDING_EVENTS),
            ("a".repeat(MAX_PENDING_BYTES / 2), 2),
        ] {
            let queue = EventQueue::default();
            let event: Arc<str> = one.into();
            assert!(queue.enqueue(&event));
            assert!(Arc::ptr_eq(&queue.front().await, &event));
            for _ in 1..count {
                assert!(queue.enqueue(&event));
            }
            queue.sent();
            assert!(queue.enqueue(&event), "a completed write returns its capacity");
            assert!(!queue.enqueue(&event));
            queue.overloaded().await;
            assert!(queue.pending.borrow().events.is_empty());
            assert_eq!(queue.pending.borrow().bytes, 0);
            assert!(!queue.enqueue(&event), "the old listener cannot resume");
        }
    }

    #[test]
    fn subscriptions() {
        let mut s = Subs::new();
        update(&mut s, &json!({"General": ["Custom"], "Raw": ["*"]}), true);
        assert!(wants(&s, "Raw", "SubAction") && wants(&s, "General", "Custom") && !wants(&s, "Twitch", "Follow"));
        update(&mut s, &json!({"General": ["Custom"]}), false);
        assert!(!s.contains_key("General"));
    }

    #[test]
    fn unsubscribe_wildcard_clears_specific_kinds() {
        let mut s = Subs::new();
        update(&mut s, &json!({"Twitch": ["ChatMessage", "Follow"]}), true);
        assert!(wants(&s, "Twitch", "ChatMessage"));
        assert!(wants(&s, "Twitch", "Follow"));
        update(&mut s, &json!({"Twitch": ["*"]}), false);
        assert!(!s.contains_key("Twitch"));
        assert!(!wants(&s, "Twitch", "ChatMessage"));
    }

    #[test]
    fn connection_events_cover_connects_and_disconnects() {
        for kind in [
            "Connected",
            "Disconnected",
            "BroadcasterChatConnected",
            "BroadcasterChatDisconnected",
            "InstanceConnected",
            "InstanceDisconnected",
            "BroadcastMonitoringStarted",
            "BroadcastMonitoringEnded",
        ] {
            assert!(connection_event(kind), "{kind}");
        }
        assert!(!connection_event("ChatMessage"));
    }

    #[test]
    fn emit_allows_reentrant_queries_and_drops_closed_listeners() {
        let cfg = std::sync::Arc::new(tokio::sync::watch::channel(crate::Config::default()).0);
        let e = Engine::new(cfg, |_| {});
        let (tx1, mut rx1) = tokio::sync::mpsc::unbounded_channel();
        let (tx2, rx2) = tokio::sync::mpsc::unbounded_channel();
        let mut subs = Subs::new();
        update(&mut subs, &json!({"Twitch": ["Follow"]}), true);
        e.listen(1, &subs, &tx1);
        e.listen(2, &subs, &tx2);
        drop(rx2);

        // Querying the hub inside the lazy data builder must not double-borrow self.hub.
        e.emit("Twitch", "Follow", || {
            assert!(e.listening("Twitch", "Follow"));
            assert!(e.listening_to("Twitch"));
            json!({"user": "Ana"})
        });

        let msg: Value = serde_json::from_str(&rx1.try_recv().unwrap()).unwrap();
        assert_eq!(msg["event"]["source"], "Twitch");
        assert_eq!(msg["event"]["type"], "Follow");
        assert_eq!(msg["data"]["user"], "Ana");
        assert_eq!(e.hub.borrow().len(), 1, "closed listener was pruned");

        // Unsubscribing with an empty map removes the remaining listener.
        e.listen(1, &Subs::new(), &tx1);
        assert!(!e.listening_to("Twitch"));
        let mut built = false;
        e.emit("Twitch", "Follow", || {
            built = true;
            json!({})
        });
        assert!(!built, "data is not built when nobody listens");
    }
}

//! The Stream page's studio: what a connected OBS shows and can do, read over the connection already
//! open, and the changes the streamer makes from Streamerz (switch a scene, show or lock a layer, move
//! it, mute an input, record, save a replay). OBS renders, encodes and owns everything; Streamerz reads
//! its replies and asks it to change.
//!
//! Nothing here runs on its own: the studio is read when the Stream page reads (opened, Refresh, an
//! OBS event while it shows), never on a timer. A reply carries no picture, no source setting, no
//! window title and no file path: the layout comes from `obs_layout` (geometry only), the mixer from
//! volumes and filter names. The one picture path is `frame`, which only the window's private pipe
//! reaches (never MCP or the WebSocket server) and which hands its bytes straight back to the window.
//!
//! The Plugin Doctor checks OBS plugins and the WebSocket connection read-only (request and kind lists, vendor requests that
//! only read) and says what each one enables here, with the publisher's page.

mod build;
mod create;
mod feed;
mod lighter;
mod links;
mod module;
mod profiler;
pub(crate) use links::program_changed;
mod render;
mod strain;
mod transitions;
use super::obs_masks as masks;
use crate::LayerRate;
use crate::{
    engine::Engine,
    i18n::{tr, trf},
    ports::ObsPort,
};
use serde_json::{json, Map, Value};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
    time::{Duration, Instant},
};

// Copy

fn copy(key: &'static str) -> Value {
    json!({"key": key, "text": tr(key)})
}

fn copy_f(key: &'static str, args: &[(&str, &str)]) -> Value {
    json!({"key": key, "text": crate::i18n::trf(key, args)})
}

fn status(health: &str, label: &'static str, reason: Option<Value>) -> Value {
    json!({"health": health, "label": copy(label), "reason": reason.unwrap_or(Value::Null)})
}

/// One action: its id, label, Lucide icon and whether it can run now (and why not).
pub fn action(id: &str, label: Value, icon: &str, why: Option<&'static str>) -> Value {
    json!({"id": id, "label": label, "icon": icon, "enabled": why.is_none(),
        "reason": why.map_or(Value::Null, copy), "primary": false, "form": Value::Null})
}

fn primary(mut a: Value) -> Value {
    a["primary"] = true.into();
    a
}

/// An opaque id for a name: stable across reads, so a selection survives a refresh.
fn oid(prefix: &str, parts: &[&str]) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for part in parts {
        for b in part.bytes().chain([0x1f]) {
            hash ^= u64::from(b);
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
    }
    format!("{prefix}{:010x}", hash & 0xff_ffff_ffff)
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// `obs_source_info.output_flags` bit for a source that makes sound (libobs `OBS_SOURCE_AUDIO`).
const OBS_SOURCE_AUDIO: u64 = 1 << 1;

async fn ask(port: &dyn ObsPort, conn: &str, kind: &str, data: Value) -> Result<Value, String> {
    debug_assert!(!super::obs_layout::is_screenshot(kind));
    tokio::time::timeout(Duration::from_secs(5), port.send_request(Some(conn), kind, data))
        .await
        .map_err(|_| format!("OBS {kind} timed out"))?
}

// The Plugin Doctor

pub struct Plugin {
    pub id: &'static str,
    pub name: &'static str,
    pub about: &'static str,
    /// The publisher's releases page: the only links Streamerz opens for a plugin.
    pub url: &'static str,
    pub fork: Option<&'static str>,
}

pub const PLUGINS: [Plugin; 8] = [
    Plugin {
        id: "obs-websocket",
        name: "doctor.websocket",
        about: "doctor.websocket.about",
        url: "https://github.com/obsproject/obs-websocket/releases",
        fork: None,
    },
    Plugin {
        id: "vertical",
        name: "doctor.vertical",
        about: "doctor.vertical.about",
        url: "https://github.com/Aitum/obs-vertical-canvas/releases",
        fork: None,
    },
    Plugin {
        id: "multistream",
        name: "doctor.multistream",
        about: "doctor.multistream.about",
        url: "https://github.com/Aitum/obs-aitum-multistream/releases",
        fork: None,
    },
    Plugin {
        id: "suite",
        name: "doctor.suite",
        about: "doctor.suite.about",
        url: "https://github.com/Aitum/obs-aitum-stream-suite/releases",
        fork: None,
    },
    Plugin {
        id: "clone",
        name: "doctor.clone",
        about: "doctor.clone.about",
        url: "https://github.com/exeldro/obs-source-clone/releases",
        fork: None,
    },
    Plugin {
        id: "masks",
        name: "doctor.masks",
        about: "doctor.masks.about",
        url: "https://github.com/FiniteSingularity/obs-advanced-masks/releases",
        fork: None,
    },
    Plugin {
        id: "move",
        name: "doctor.move",
        about: "doctor.move.about",
        url: "https://github.com/exeldro/obs-move-transition/releases",
        fork: None,
    },
    Plugin {
        id: "rtmp",
        name: "doctor.rtmp",
        about: "doctor.rtmp.about",
        url: "https://github.com/sorayuki/obs-multi-rtmp/releases",
        fork: Some("https://github.com/davidcool/obs-multi-rtmp-websocket-support"),
    },
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Check {
    Ready,
    Limited,
    Unavailable,
    Unknown,
    Checking,
    Error,
}

impl Check {
    fn id(self) -> &'static str {
        match self {
            Self::Ready => "ready",
            Self::Limited => "limited",
            Self::Unavailable => "unavailable",
            Self::Unknown => "unknown",
            Self::Checking => "checking",
            Self::Error => "error",
        }
    }
    fn health(self) -> &'static str {
        match self {
            Self::Ready => "up",
            Self::Limited => "attention",
            Self::Unavailable | Self::Unknown => "unset",
            Self::Checking => "busy",
            Self::Error => "down",
        }
    }
    fn label(self) -> &'static str {
        match self {
            Self::Ready => "doctor.ready",
            Self::Limited => "doctor.limited",
            Self::Unavailable => "doctor.unavailable",
            Self::Unknown => "doctor.unknown",
            Self::Checking => "doctor.checking",
            Self::Error => "doctor.error",
        }
    }
}

/// What OBS answered, kept only as far as the Doctor needs (kind names, whether a vendor request
/// worked and the shape of its reply): never a setting, a file or an error payload.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Probes {
    pub websocket_version: Option<String>,
    pub requests: Option<Vec<String>>,
    pub inputs: Option<Result<Vec<String>, ()>>,
    pub filters: Option<Result<Vec<String>, ()>>,
    pub transitions: Option<Result<Vec<String>, ()>>,
    /// `vendor/request`: Ok(reply) or Err(true when the vendor isn't there, false when it failed).
    pub vendor: HashMap<String, Result<Value, bool>>,
    /// Advanced Masks: the filter's defaults hold the fields the cutout adapter sets.
    pub advanced_fields: Option<bool>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Finding {
    pub id: &'static str,
    pub check: Check,
    pub evidence: Vec<Value>,
    pub version: Option<String>,
}

/// A vendor's error that means it isn't loaded in this OBS (obs-websocket's 604, or its words).
fn vendor_missing(error: &str) -> bool {
    let e = error.to_ascii_lowercase();
    e.contains("604") || e.contains("no vendor") || (e.contains("vendor") && e.contains("not found"))
}

pub async fn probe(port: &dyn ObsPort, conn: &str) -> Probes {
    let mut p = Probes::default();
    if let Ok(v) = ask(port, conn, "GetVersion", json!({})).await {
        p.websocket_version = v["obsWebSocketVersion"]
            .as_str()
            .filter(|v| v.len() <= 32 && v.chars().all(|c| c.is_ascii_digit() || c == '.'))
            .map(str::to_owned);
        p.requests = v["availableRequests"]
            .as_array()
            .map(|list| list.iter().filter_map(|r| r.as_str().map(str::to_owned)).collect());
    }
    let has = |p: &Probes, r: &str| p.requests.as_ref().is_none_or(|list| list.iter().any(|x| x == r));
    async fn kinds(port: &dyn ObsPort, conn: &str, request: &str, field: &str) -> Result<Vec<String>, ()> {
        let v = ask(port, conn, request, json!({"unversioned": false}))
            .await
            .map_err(|_| ())?;
        v[field]
            .as_array()
            .map(|list| list.iter().filter_map(|k| k.as_str().map(str::to_owned)).collect())
            .ok_or(())
    }
    if has(&p, "GetInputKindList") {
        p.inputs = Some(kinds(port, conn, "GetInputKindList", "inputKinds").await);
    }
    if has(&p, "GetSourceFilterKindList") {
        p.filters = Some(kinds(port, conn, "GetSourceFilterKindList", "sourceFilterKinds").await);
    }
    if has(&p, "GetTransitionKindList") {
        p.transitions = Some(kinds(port, conn, "GetTransitionKindList", "transitionKinds").await);
    }
    if let Some(Ok(filters)) = &p.filters {
        if let Some(kind) = masks::advanced_kind(filters) {
            if has(&p, "GetSourceFilterDefaultSettings") {
                p.advanced_fields = Some(
                    ask(
                        port,
                        conn,
                        "GetSourceFilterDefaultSettings",
                        json!({"filterKind": kind}),
                    )
                    .await
                    .is_ok_and(|v| {
                        masks::ADVANCED_FIELDS
                            .iter()
                            .all(|f| v["defaultFilterSettings"].get(*f).is_some())
                    }),
                );
            }
        }
    }
    if has(&p, "CallVendorRequest") {
        for (vendor, request) in [
            (module::VENDOR, "version"),
            ("aitum-vertical-canvas", "status"),
            ("aitum-multistream", "get_outputs"),
            ("aitum-stream-suite", "get_outputs"),
            ("aitum-stream-suite", "get_canvas"),
            ("sorayuki.multi_rtmp", "list_targets"),
        ] {
            let got = ask(
                port,
                conn,
                "CallVendorRequest",
                json!({"vendorName": vendor, "requestType": request, "requestData": {}}),
            )
            .await;
            let result = match got {
                Ok(v) => {
                    let data = v["responseData"].clone();
                    if data["success"] == false || data.get("error").is_some_and(|e| !e.is_null() && e != "") {
                        Err(false)
                    } else {
                        Ok(data)
                    }
                }
                Err(e) => Err(vendor_missing(&e)),
            };
            p.vendor.insert(format!("{vendor}/{request}"), result);
        }
    }
    p
}

fn kind_check(
    list: &Option<Result<Vec<String>, ()>>,
    wanted: &str,
    family: bool,
) -> (Check, Vec<Value>, Option<String>) {
    match list {
        None => (Check::Unknown, vec![copy("doctor.ev_not_checked")], None),
        Some(Err(())) => (Check::Error, vec![copy("doctor.ev_failed")], None),
        Some(Ok(kinds)) => {
            let found = if family && wanted == masks::ADVANCED_FAMILY {
                masks::advanced_kind(kinds)
            } else {
                kinds.iter().find(|k| {
                    if family {
                        k.starts_with(wanted)
                    } else {
                        k.as_str() == wanted
                    }
                })
            };
            match found {
                Some(kind) => {
                    let version = kind
                        .strip_prefix(wanted)
                        .and_then(|v| v.strip_prefix("_v"))
                        .map(|v| format!("v{v}"));
                    (
                        Check::Ready,
                        vec![copy_f("doctor.ev_kind_found", &[("kind", kind)])],
                        version,
                    )
                }
                None => (
                    Check::Unavailable,
                    vec![copy_f("doctor.ev_kind_missing", &[("kind", wanted)])],
                    None,
                ),
            }
        }
    }
}

fn vendor_check(p: &Probes, key: &str, valid: impl Fn(&Value) -> bool) -> (Check, Vec<Value>) {
    match p.vendor.get(key) {
        None => (Check::Unknown, vec![copy("doctor.ev_not_checked")]),
        Some(Ok(data)) if valid(data) => (Check::Ready, vec![copy("doctor.ev_vendor_ok")]),
        Some(Ok(_)) => (Check::Limited, vec![copy("doctor.ev_malformed")]),
        Some(Err(true)) => (Check::Unavailable, vec![copy("doctor.ev_vendor_missing")]),
        Some(Err(false)) => (Check::Error, vec![copy("doctor.ev_failed")]),
    }
}

/// What each plugin can do on this connection, from what OBS answered.
pub fn evaluate(p: &Probes) -> Vec<Finding> {
    let list = |data: &Value, field: &str| data[field].is_array();
    PLUGINS
        .iter()
        .map(|plugin| {
            let (check, evidence, version) = match plugin.id {
                "obs-websocket" => match &p.requests {
                    Some(requests) if requests.iter().any(|r| r == "GetSceneList") => (
                        Check::Ready,
                        vec![copy("doctor.websocket.about")],
                        p.websocket_version.clone(),
                    ),
                    Some(_) => (
                        Check::Limited,
                        vec![copy("doctor.ev_malformed")],
                        p.websocket_version.clone(),
                    ),
                    None => (Check::Unknown, vec![copy("doctor.ev_not_checked")], None),
                },
                "vertical" => {
                    let (c, e) = vendor_check(p, "aitum-vertical-canvas/status", |d| d["streaming"].is_boolean());
                    (c, e, None)
                }
                "multistream" => {
                    let (c, e) = vendor_check(p, "aitum-multistream/get_outputs", |d| list(d, "outputs"));
                    (c, e, None)
                }
                "suite" => {
                    let (c, mut e) = vendor_check(p, "aitum-stream-suite/get_outputs", |d| list(d, "outputs"));
                    let canvas = vendor_check(p, "aitum-stream-suite/get_canvas", |d| list(d, "canvas")).0;
                    if c == Check::Ready && canvas != Check::Ready {
                        e.push(copy("doctor.ev_suite_no_canvas"));
                        (Check::Limited, e, None)
                    } else {
                        (c, e, None)
                    }
                }
                "clone" => kind_check(&p.inputs, masks::CLONE_KIND, false),
                "masks" => {
                    let (c, mut e, v) = kind_check(&p.filters, masks::ADVANCED_FAMILY, true);
                    if c == Check::Ready && p.advanced_fields != Some(true) {
                        e.push(copy("doctor.ev_masks_adapter"));
                        (Check::Limited, e, v)
                    } else {
                        (c, e, v)
                    }
                }
                "move" => kind_check(&p.transitions, "move_transition", false),
                _ => {
                    let (c, mut e) = vendor_check(p, "sorayuki.multi_rtmp/list_targets", |d| list(d, "targets"));
                    if c == Check::Ready {
                        e.push(copy("doctor.ev_rtmp_fork"));
                    }
                    (c, e, None)
                }
            };
            Finding {
                id: plugin.id,
                check,
                evidence,
                version,
            }
        })
        .collect()
}

#[derive(Clone, Default)]
struct DoctorState {
    generation: u64,
    checked_at_ms: Option<u64>,
    checking: bool,
    findings: Vec<Finding>,
    probes: Option<Probes>,
}

thread_local! {
    static DOCTOR: RefCell<HashMap<String, DoctorState>> = RefCell::default();
}

/// Plugin rows for a connection: the last check, or not checked.
pub fn plugins_json(conn: Option<&str>, connected: bool) -> Vec<Value> {
    let state = conn.and_then(|c| DOCTOR.with_borrow(|d| d.get(c).cloned()));
    let current = state.as_ref().filter(|s| Some(s.generation) == conn.map(generation));
    PLUGINS
        .iter()
        .map(|plugin| {
            let found = current.and_then(|s| s.findings.iter().find(|f| f.id == plugin.id));
            let check = match (current, found) {
                (Some(s), _) if s.checking => Check::Checking,
                (_, Some(f)) => f.check,
                _ => Check::Unknown,
            };
            let evidence = match found {
                Some(f) => f.evidence.clone(),
                None if !connected => vec![copy("doctor.offline")],
                None => vec![copy("doctor.ev_not_checked")],
            };
            let mut actions = vec![
                action(
                    "doctor.check",
                    copy("studio.check_again"),
                    "refresh-cw",
                    (!connected).then_some("doctor.offline"),
                ),
                action("doctor.open", copy("doctor.open"), "external-link", None),
            ];
            if plugin.fork.is_some() {
                actions.push(action("doctor.open", copy("doctor.fork"), "external-link", None));
                actions.last_mut().unwrap()["value"] = json!({"page": "fork"});
            }
            json!({
                "id": plugin.id, "name": copy(plugin.name), "state": check.id(),
                "status": status(check.health(), check.label(), None),
                "benefit": copy(plugin.about), "evidence": evidence,
                "recommendedFor":match plugin.id {
                    "vertical"=>Some("vertical-scenes"),"multistream"=>Some("multiple-destinations"),
                    "clone"=>Some("independent-filters"),"masks"=>Some("editable-cutouts"),_=>None
                },
                "version": found.and_then(|f| f.version.clone()),
                "checkedAtMs": current.and_then(|s| s.checked_at_ms),
                "guide": if matches!(check, Check::Unavailable | Check::Limited) {
                    vec![copy("doctor.install"), copy("doctor.restart")]
                } else {Vec::new()},
                "actions": actions,
            })
        })
        .collect()
}

/// The Doctor's summary line (ready, limited, not checked) and when it last checked.
fn doctor_summary(plugins: &[Value]) -> Value {
    let count = |states: &[&str]| {
        plugins
            .iter()
            .filter(|p| states.contains(&p["state"].as_str().unwrap_or("")))
            .count()
    };
    let (ready, limited) = (count(&["ready"]), count(&["limited"]));
    let unavailable = count(&["unavailable", "error"]);
    let unknown = plugins.len() - ready - limited - unavailable;
    let checked = plugins.iter().find_map(|p| p["checkedAtMs"].as_u64()).map(|ms| {
        let secs = i64::try_from(ms / 1000).unwrap_or_default();
        copy_f("doctor.last_checked", &[("when", &crate::fmt::shown_when(secs))])
    });
    json!({
        "summary": copy_f("doctor.summary", &[
            ("ready", &ready.to_string()), ("limited", &limited.to_string()), ("unavailable",&unavailable.to_string()), ("unknown", &unknown.to_string()),
        ]),
        "checked": checked,
    })
}

async fn check_plugins(engine: &Rc<Engine>, conn: &str) -> Result<(), String> {
    let port = connected(engine, conn)?;
    let generation = generation(conn);
    let already = DOCTOR.with_borrow_mut(|d| {
        let s = d.entry(conn.into()).or_default();
        if s.checking && s.generation == generation {
            return true;
        }
        s.checking = true;
        s.generation = generation;
        false
    });
    if already {
        return Ok(());
    }
    crate::host::changed();
    let Some(probes) = window_read(probe(port.as_ref(), conn)).await else {
        DOCTOR.with_borrow_mut(|d| {
            if d.get(conn).is_some_and(|s| s.generation == generation) {
                d.remove(conn);
            }
        });
        return Ok(());
    };
    module::invalidate();
    let findings = evaluate(&probes);
    DOCTOR.with_borrow_mut(|d| {
        let s = d.entry(conn.into()).or_default();
        if s.generation == generation {
            s.checking = false;
            s.checked_at_ms = Some(now_ms());
            s.findings = findings;
            s.probes = Some(probes);
        }
    });
    crate::host::changed();
    Ok(())
}

fn doctor_open(plugin: &str, page: &str) -> Result<Value, String> {
    let p = PLUGINS
        .iter()
        .find(|p| p.id == plugin)
        .ok_or_else(|| tr("doctor.unknown_plugin").to_owned())?;
    let url = match page {
        "fork" => p.fork.ok_or_else(|| tr("doctor.unknown_plugin").to_owned())?,
        "official" => p.url,
        _ => return Err(tr("doctor.unknown_plugin").into()),
    };
    crate::oauth::open_browser(url);
    Ok(json!({"opened": url}))
}

// Connections and generations

thread_local! {
    /// Bumped when a connection's OBS state can no longer be trusted: it disconnected, or its profile
    /// or scene collection changed. Replies for an older generation are dropped.
    static GENERATION: RefCell<HashMap<String, u64>> = RefCell::default();
    static SNAP: RefCell<HashMap<String, Snap>> = RefCell::default();
    /// The connection and scenes the window looks at (a view choice, never sent to OBS).
    static PICK: RefCell<Pick> = RefCell::default();
    static ACTIVE: Cell<Option<u64>> = const { Cell::new(None) };
    static FAILED: RefCell<Option<String>> = const { RefCell::new(None) };
    static HIDDEN: Rc<tokio::sync::Notify> = Rc::default();
    static READING: Rc<tokio::sync::Mutex<()>> = Rc::default();
}

#[derive(Clone, Default)]
struct Pick {
    portrait: Option<(String, String)>,
    connection: Option<String>,
    scene: Option<String>,
    layer: Option<String>,
}

impl Pick {
    fn inspect(&mut self, canvas: &str, name: String) {
        if canvas == "main" {
            self.scene = Some(name);
        } else {
            self.portrait = Some((canvas.to_owned(), name));
        }
        self.layer = None;
    }
}

pub fn generation(conn: &str) -> u64 {
    GENERATION.with_borrow(|g| g.get(conn).copied().unwrap_or(1))
}

/// A single outstanding window read provides back pressure. No timer, event bus
/// messages or per-input JSON objects are needed for the audio stream.
#[derive(Default)]
struct Meters {
    conn: String,
    levels: Vec<(String, [u8; 4])>,
    last: Option<Instant>,
    reply: Option<tokio::sync::oneshot::Sender<String>>,
}

thread_local! {
    static METERS: RefCell<Meters> = RefCell::default();
    static LISTEN: tokio::sync::watch::Sender<Option<String>> = tokio::sync::watch::channel(None).0;
}

pub(crate) fn meter_subscription() -> tokio::sync::watch::Receiver<Option<String>> {
    LISTEN.with(|tx| tx.subscribe())
}

fn stop_meters() {
    METERS.with_borrow_mut(|m| *m = Meters::default());
    LISTEN.with(|tx| {
        tx.send_if_modified(|id| id.take().is_some());
    });
}

async fn next_meter(conn: String) -> Result<Value, String> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    SNAP.with_borrow(|all| {
        let s = all.get(&conn).ok_or_else(|| tr("studio.changed").to_owned())?;
        METERS.with_borrow_mut(|m| {
            if m.conn != conn || !m.levels.iter().map(|(n, _)| n).eq(s.mixer.iter().map(|c| &c.name)) {
                m.conn.clone_from(&conn);
                m.levels = s.mixer.iter().map(|c| (c.name.clone(), [0; 4])).collect();
                m.last = None;
            }
            m.reply = Some(tx);
        });
        Ok::<_, String>(())
    })?;
    LISTEN.with(|tx| {
        tx.send_if_modified(|id| {
            if id.as_ref() == Some(&conn) {
                return false;
            }
            *id = Some(conn);
            true
        });
    });
    Ok(json!({"levels":rx.await.ok()}))
}

#[derive(serde::Deserialize)]
struct MeterInput<'a> {
    #[serde(borrow, rename = "inputName")]
    name: std::borrow::Cow<'a, str>,
    #[serde(rename = "inputLevelsMul", deserialize_with = "stereo")]
    levels: [[f32; 3]; 2],
}

fn stereo<'de, D: serde::Deserializer<'de>>(de: D) -> Result<[[f32; 3]; 2], D::Error> {
    struct Channels;
    impl<'de> serde::de::Visitor<'de> for Channels {
        type Value = [[f32; 3]; 2];
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("OBS channels")
        }
        fn visit_seq<A: serde::de::SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
            let left = seq.next_element()?.unwrap_or_default();
            let right = seq.next_element()?.unwrap_or(left);
            while seq.next_element::<serde::de::IgnoredAny>()?.is_some() {}
            Ok([left, right])
        }
    }
    de.deserialize_seq(Channels)
}

fn meter_byte(mul: f32) -> u8 {
    ((1. + mul.max(0.001).log10() / 3.) * 255.).round() as u8
}

impl<'de> serde::de::Visitor<'de> for &mut Meters {
    type Value = ();
    fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("OBS inputs")
    }
    fn visit_seq<A: serde::de::SeqAccess<'de>>(self, mut seq: A) -> Result<(), A::Error> {
        // Decay even when OBS no longer includes an inactive input.
        for (_, v) in &mut self.levels {
            for [mag, peak] in v.as_chunks_mut::<2>().0 {
                *mag = mag.saturating_sub(12);
                *peak = peak.saturating_sub(5);
            }
        }
        while let Some(input) = seq.next_element::<MeterInput>()? {
            if let Some((_, v)) = self.levels.iter_mut().find(|(n, _)| *n == input.name) {
                for (channel, [mag, peak, _]) in input.levels.into_iter().enumerate() {
                    let i = 2 * channel;
                    v[i] = v[i].max(meter_byte(mag));
                    v[i + 1] = v[i + 1].max(meter_byte(peak));
                }
            }
        }
        Ok(())
    }
}

pub(crate) fn meter_event(conn: &str, inputs: &serde_json::value::RawValue) {
    use serde::Deserializer;
    if !active() {
        return;
    }
    METERS.with_borrow_mut(|m| {
        if m.conn != conn
            || serde_json::Deserializer::from_str(inputs.get())
                .deserialize_seq(&mut *m)
                .is_err()
        {
            return;
        }
        if m.last.is_some_and(|t| t.elapsed() < Duration::from_millis(50)) {
            return;
        }
        if let Some(reply) = m.reply.take() {
            use std::fmt::Write;
            let mut packed = String::with_capacity(m.levels.len() * 8);
            for (_, v) in &m.levels {
                let _ = write!(packed, "{:08x}", u32::from_be_bytes(*v));
            }
            m.last = Some(Instant::now());
            let _ = reply.send(packed);
        }
    });
}

pub fn visible(on: bool) {
    ACTIVE.set(on.then(crate::host::windows_closed));
    if !on {
        strain::end();
        render::close();
        HIDDEN.with(|hidden| hidden.notify_waiters());
        stop_meters();
        SNAP.with_borrow_mut(|s| {
            s.clear();
            s.shrink_to_fit();
        });
        FRAMES.with_borrow_mut(|f| {
            f.clear();
            f.shrink_to_fit();
        });
        DONE.with_borrow_mut(|d| {
            d.clear();
            d.shrink_to_fit();
        });
        FAILED.with_borrow_mut(|s| *s = None);
    }
}

// Cancel a window read as soon as the page closes, including any remaining
// OBS requests in a multi-step read. Explicit reads from other clients work
// while the window is closed.
async fn window_read<T>(read: impl std::future::Future<Output = T>) -> Option<T> {
    if !active() {
        return Some(read.await);
    }
    let hidden = HIDDEN.with(Rc::clone);
    tokio::select! {
        biased;
        _ = hidden.notified() => None,
        result = read => Some(result),
    }
}

pub(super) fn active() -> bool {
    ACTIVE.get() == Some(crate::host::windows_closed())
}

fn bump(conn: &str) {
    render::clear();
    if METERS.with_borrow(|m| m.conn == conn) {
        stop_meters();
    }
    FAILED.with_borrow_mut(|s| *s = None);
    GENERATION.with_borrow_mut(|g| *g.entry(conn.into()).or_insert(1) += 1);
    SNAP.with_borrow_mut(|s| {
        s.remove(conn);
    });
}

/// OBS disconnected: what it said is dropped at once (and any preview or cutout draft with it).
pub fn disconnected(conn: &str) {
    bump(conn);
    DOCTOR.with_borrow_mut(|d| {
        d.remove(conn);
    });
    FRAMES.with_borrow_mut(|f| {
        f.retain(|key, _| key.split_once('/').is_none_or(|(c, _)| c != conn));
    });
    DRAFTS.with_borrow_mut(|all| {
        all.retain(|_, d| d.connection != conn);
    });
}

/// An OBS event: small changes are applied to what is known (no request); others make the next
/// read of the page ask again. Only while the studio was read (the page shows).
pub fn observe(conn: &str, event: &str, data: &Value) {
    if matches!(event, "CurrentProfileChanged" | "CurrentSceneCollectionChanged") {
        bump(conn);
        DOCTOR.with_borrow_mut(|d| {
            d.remove(conn);
        });
        crate::host::changed();
        return;
    }
    let touched = SNAP.with_borrow_mut(|all| {
        let Some(s) = all.get_mut(conn) else {
            return false;
        };
        let text = |k: &str| data[k].as_str().unwrap_or_default().to_owned();
        match event {
            "CurrentProgramSceneChanged" => {
                s.program = Some(text("sceneName"));
                s.stale = true;
            }
            "CurrentPreviewSceneChanged" => {
                s.preview = Some(text("sceneName"));
                s.stale = true;
            }
            "StudioModeStateChanged" => {
                s.studio_mode = data["studioModeEnabled"].as_bool();
                s.stale = true;
            }
            "VendorEvent" if data["vendorName"] == "aitum-vertical-canvas" => s.stale = true,
            "InputMuteStateChanged" | "InputVolumeChanged" => {
                let name = text("inputName");
                if let Some(c) = s.mixer.iter_mut().find(|c| c.name == name) {
                    if event == "InputMuteStateChanged" {
                        c.muted = data["inputMuted"].as_bool();
                    } else {
                        c.volume_db = data["inputVolumeDb"].as_f64();
                    }
                }
            }
            "InputAudioMonitorTypeChanged" => {
                let name = text("inputName");
                if let Some(c) = s.mixer.iter_mut().find(|c| c.name == name) {
                    c.monitor = monitor_of(data["monitorType"].as_str());
                }
            }
            "RecordStateChanged" => {
                s.record = match data["outputState"].as_str().unwrap_or_default() {
                    "OBS_WEBSOCKET_OUTPUT_STARTED" | "OBS_WEBSOCKET_OUTPUT_RESUMED" => "recording",
                    "OBS_WEBSOCKET_OUTPUT_PAUSED" => "paused",
                    "OBS_WEBSOCKET_OUTPUT_STOPPED" => "stopped",
                    "OBS_WEBSOCKET_OUTPUT_STARTING" => "starting",
                    "OBS_WEBSOCKET_OUTPUT_STOPPING" => "stopping",
                    _ => return false,
                };
                s.pending.retain(|p| p != "studio.record" && p != "studio.pause");
            }
            "ReplayBufferStateChanged" => s.replay = Some(data["outputActive"] == true),
            "ReplayBufferSaved" => s.pending.retain(|p| p != "studio.saveReplay"),
            "VirtualcamStateChanged" => {
                s.virtual_cam = Some(data["outputActive"] == true);
                s.pending.retain(|p| p != "studio.virtualCam");
            }
            "SceneTransitionStarted" => s.transitioning = Some(true),
            "SceneTransitionEnded" | "SceneTransitionVideoEnded" => {
                s.transitioning = Some(false);
                s.pending.retain(|p| p != "studio.transition");
            }
            "CurrentSceneTransitionChanged" => {
                s.transition = Some(text("transitionName"));
                // Its time comes with the next reading; a stinger's own is the only one that is fixed.
                let kind = s
                    .transitions
                    .iter()
                    .find(|(name, _)| Some(name) == s.transition.as_ref());
                s.timing.fixed = kind.is_some_and(|(_, kind)| kind.contains("stinger") || kind.starts_with("cut"));
            }
            "CurrentSceneTransitionDurationChanged" => s.timing.ms = data["transitionDuration"].as_u64(),
            "SceneItemEnableStateChanged" | "SceneItemLockStateChanged" => {
                let (scene, id) = (text("sceneName"), data["sceneItemId"].as_i64());
                let key = if event == "SceneItemEnableStateChanged" {
                    ("visible", data["sceneItemEnabled"].clone())
                } else {
                    ("locked", data["sceneItemLocked"].clone())
                };
                if let Some(v) = s.portrait.as_mut() {
                    patch_item(&mut v.layout["items"], &scene, v.inspected.as_deref(), id, key.clone());
                }
                patch_item(&mut s.layout["items"], &scene, s.inspected.as_deref(), id, key);
            }
            "SourceFilterEnableStateChanged" => {
                let (source, filter) = (text("sourceName"), text("filterName"));
                let on = data["filterEnabled"].clone();
                for c in &mut s.mixer {
                    if c.name == source {
                        for f in &mut c.filters {
                            if f.0 == filter {
                                f.2 = on == true;
                            }
                        }
                    }
                }
                if let Some(v) = s.portrait.as_mut() {
                    patch_filter(&mut v.layout["items"], &source, &filter, &on);
                }
                patch_filter(&mut s.layout["items"], &source, &filter, &on);
            }
            "SceneItemTransformChanged" if data["sceneItemTransform"]["sourceWidth"].is_number() => {
                let scene = text("sceneName");
                for target in std::iter::once((&mut s.layout, &s.inspected))
                    .chain(s.portrait.as_mut().map(|v| (&mut v.layout, &v.inspected)))
                {
                    patch_item(
                        &mut target.0["items"],
                        &scene,
                        target.1.as_deref(),
                        data["sceneItemId"].as_i64(),
                        ("transform", data["sceneItemTransform"].clone()),
                    );
                }
            }
            // What a source shows changed (a text, an image file): the window reads it again.
            "InputSettingsChanged" => {
                let name = text("inputName");
                // Its own page or video opens again with the new settings; no other layer moves.
                render::forget(&name);
                if s.inputs.iter().any(|(n, k)| {
                    n == &name && matches!(super::obs_layout::category(k, "", false), "browser" | "color")
                }) {
                    s.stale = true;
                }
                bump_settings(&mut s.layout["items"], &name);
                if let Some(p) = s.portrait.as_mut() {
                    bump_settings(&mut p.layout["items"], &name);
                }
            }
            "SceneItemCreated"
            | "SceneItemRemoved"
            | "SceneItemListReindexed"
            | "SceneItemTransformChanged"
            | "SceneCreated"
            | "SceneRemoved"
            | "SceneNameChanged"
            | "InputCreated"
            | "InputRemoved"
            | "InputNameChanged"
            | "SourceFilterCreated"
            | "SourceFilterRemoved"
            | "SourceFilterNameChanged"
            | "SourceFilterListReindexed"
            | "SceneTransitionCreated"
            | "SceneTransitionRemoved" => {
                s.stale = true;
            }
            _ => return false,
        }
        s.revision += 1;
        if !matches!(
            event,
            "InputVolumeChanged" | "SceneItemTransformChanged" | "InputSettingsChanged"
        ) {
            s.edit_floor = s.revision;
        }
        if let Some(portrait) = s.portrait.as_mut() {
            portrait.revision = s.revision;
        }
        true
    });
    if touched && active() {
        crate::host::changed();
    }
}

/// Counts a change of a source's settings on every item that shows it, groups included.
fn bump_settings(items: &mut Value, name: &str) {
    for item in items.as_array_mut().into_iter().flatten() {
        if item["name"] == name {
            item["settingsRev"] = (item["settingsRev"].as_u64().unwrap_or(0) + 1).into();
        }
        if item["items"].is_array() {
            bump_settings(&mut item["items"], name);
        }
    }
}

// OBS does not include our preview revisions in GetSceneItemList. Keep them
// when a structural read races a settings event, including reused inputs.
fn keep_settings_revisions(old: &Snap, fresh: &mut Snap) {
    fn collect<'a>(items: &'a Value, out: &mut HashMap<&'a str, u64>) {
        for item in items.as_array().into_iter().flatten() {
            if let (Some(name), Some(rev)) = (item["name"].as_str(), item["settingsRev"].as_u64()) {
                out.insert(name, rev);
            }
            collect(&item["items"], out);
        }
    }
    fn restore(items: &mut Value, revisions: &HashMap<&str, u64>) {
        for item in items.as_array_mut().into_iter().flatten() {
            if let Some(rev) = item["name"].as_str().and_then(|n| revisions.get(n)) {
                item["settingsRev"] = (*rev).into();
            }
            if let Some(children) = item.get_mut("items") {
                restore(children, revisions);
            }
        }
    }
    let mut revisions = HashMap::new();
    for canvas in std::iter::once(old).chain(old.portrait.as_deref()) {
        collect(&canvas.layout["items"], &mut revisions);
    }
    if revisions.is_empty() {
        return;
    }
    restore(&mut fresh.layout["items"], &revisions);
    if let Some(v) = fresh.portrait.as_mut() {
        restore(&mut v.layout["items"], &revisions);
    }
}

fn patch_item(items: &mut Value, scene: &str, inspected: Option<&str>, id: Option<i64>, (key, value): (&str, Value)) {
    // Only the inspected scene's items are known; a group's are checked by id within it too.
    if inspected != Some(scene) {
        if let Some(list) = items.as_array_mut() {
            for item in list {
                if item["name"] == scene && item["items"].is_array() {
                    patch_item(&mut item["items"], scene, Some(scene), id, (key, value.clone()));
                }
            }
        }
        return;
    }
    if let Some(list) = items.as_array_mut() {
        for item in list {
            if item["id"].as_i64() == id {
                item[key] = value.clone();
                if key == "transform" {
                    if let Value::Object(place) = super::obs_layout::geometry(&value) {
                        item.as_object_mut().unwrap().extend(place);
                    }
                }
            }
        }
    }
}

fn patch_filter(items: &mut Value, source: &str, filter: &str, on: &Value) {
    for item in items.as_array_mut().into_iter().flatten() {
        if item["name"] == source {
            for f in item["filters"].as_array_mut().into_iter().flatten() {
                if f["name"] == filter {
                    f["enabled"] = on.clone();
                }
            }
        }
        patch_filter(&mut item["items"], source, filter, on);
    }
}

#[derive(Clone)]
struct Conn {
    id: String,
    name: String,
    local: bool,
}

/// How far the OBS in use is behind (0: it keeps up), watched while something here draws beside it.
pub(super) fn spare(engine: &Engine) -> u8 {
    let Some(conn) = selected_connection(engine) else {
        return 0;
    };
    if let Ok(port) = connected(engine, &conn) {
        strain::watch(&conn, port);
    }
    strain::step(Some(&conn))
}

/// Another module may be the one to install now: it is looked at again.
pub(super) fn module_moved() {
    module::invalidate();
}

/// Keeps OBS's module the newest one built beside a development build (`module::follow_build`).
pub(super) fn module_follow() {
    if let Err(why) = module::follow_build() {
        crate::warn(format!(
            "OBS module: the one built here could not be put in place ({why})"
        ));
    }
}

/// The Streamerz module on this computer's OBS and in the connected one. `None` with no OBS set up.
pub fn module_state(engine: &Engine) -> Option<Value> {
    (!connections(engine).is_empty()).then(|| module::model(chosen(engine).as_ref()))
}

/// Installs or updates the module, or goes back to the one before, after asking in the window.
pub async fn module_setup(engine: &Rc<Engine>, restore: bool) -> Result<Value, String> {
    let setup = if restore {
        module::Setup::Restore
    } else {
        module::Setup::Install
    };
    module::setup(engine, &json!({}), setup).await
}

fn connections(engine: &Engine) -> Vec<Conn> {
    let config = engine.config();
    let list: Vec<Conn> = config
        .obs
        .connections
        .iter()
        .map(crate::obs::ObsConnInfo::from_obj)
        .map(|c| Conn {
            local: matches!(c.host.as_str(), "127.0.0.1" | "localhost" | "::1" | "[::1]"),
            id: c.id,
            name: c.name,
        })
        .collect();
    if list.is_empty() && engine.obs().is_some_and(|o| o.is_connected(None)) {
        return vec![Conn {
            id: "default".into(),
            name: "OBS".into(),
            local: false,
        }];
    }
    list
}

fn connected(engine: &Engine, conn: &str) -> Result<Rc<dyn ObsPort>, String> {
    match engine.obs() {
        Some(port) if port.is_connected(Some(conn)) => Ok(port),
        _ => Err(tr("studio.offline").into()),
    }
}

/// The connection the studio shows: the one picked if still connected, else the first connected.
pub(super) fn selected_connection(engine: &Engine) -> Option<String> {
    chosen(engine).map(|c| c.id)
}

fn chosen(engine: &Engine) -> Option<Conn> {
    let port = engine.obs()?;
    let all = connections(engine);
    let picked = PICK.with_borrow(|p| p.connection.clone());
    let live = |c: &&Conn| port.is_connected(Some(&c.id));
    picked
        .and_then(|id| all.iter().filter(live).find(|c| c.id == id).cloned())
        .or_else(|| all.iter().find(live).cloned())
}

// The snapshot

#[derive(Clone, Debug, Default, PartialEq)]
struct Channel {
    name: String,
    /// OBS's id of the input. Empty when it didn't say.
    uuid: String,
    kind: String,
    muted: Option<bool>,
    volume_db: Option<f64>,
    monitor: Option<&'static str>,
    tracks: Vec<u64>,
    /// (name, kind, enabled), in OBS order.
    filters: Vec<(String, String, bool)>,
}

#[derive(Clone, Debug, Default)]
struct Snap {
    generation: u64,
    revision: u64,
    // Oldest window revision still referring to this same set of layers and inputs.
    edit_floor: u64,
    observed_at_ms: u64,
    stale: bool,
    requests: Option<Vec<String>>,
    /// `obs_layout::read` of the inspected scene: geometry and filter names, no picture, no setting.
    layout: Value,
    inspected: Option<String>,
    scenes: Vec<String>,
    program: Option<String>,
    preview: Option<String>,
    studio_mode: Option<bool>,
    base: Option<masks::Size>,
    inputs: Vec<(String, String)>,
    mixer: Vec<Channel>,
    vod_track: Option<u64>,
    stats: Value,
    stream: Value,
    record: &'static str,
    replay: Option<bool>,
    virtual_cam: Option<bool>,
    transitioning: Option<bool>,
    transition: Option<String>,
    transitions: Vec<(String, String)>,
    timing: transitions::Timing,
    /// The vertical canvas's own, as the Streamerz module reads them.
    tall: Option<transitions::vertical::Tall>,
    profile: Option<String>,
    collection: Option<String>,
    pending: Vec<String>,
    canvas_id: String,
    /// OBS's id of this canvas, sent with every request naming one of its scenes; None for Main.
    canvas_uuid: Option<String>,
    portrait: Option<Box<Snap>>,
    /// Aitum Vertical's own links, as the Streamerz module in OBS reads them: main scene UUID to the
    /// vertical scene's name. None when that module isn't in OBS.
    native_links: Option<std::collections::BTreeMap<String, String>>,
    // OBS resolves names on the requested canvas. A main input used on another canvas needs its UUID.
    shared_sources: HashMap<String, String>,
}

impl Snap {
    // Reading statistics through MCP must not invalidate an open source form.
    // Compare editable state on both canvases, including scene and source identities.
    fn same_targets(&self, other: &Self) -> bool {
        !self.stale
            && self.generation == other.generation
            && self.collection == other.collection
            && self.canvas_uuid == other.canvas_uuid
            && self.scenes == other.scenes
            && self.inspected == other.inspected
            && self.program == other.program
            && self.preview == other.preview
            && self.studio_mode == other.studio_mode
            && self.base == other.base
            && self.inputs == other.inputs
            && self.shared_sources == other.shared_sources
            && self.mixer == other.mixer
            && self.layout == other.layout
            && match (&self.portrait, &other.portrait) {
                (Some(a), Some(b)) => a.same_targets(b),
                (None, None) => true,
                _ => false,
            }
    }
}

/// A canvas's base size as `GetCanvasList` gives it (`canvasVideoSettings`), or older shapes.
fn canvas_size(c: &Value) -> (u64, u64) {
    let video = &c["canvasVideoSettings"];
    let pick = |base: &str, keys: [&str; 3]| {
        video[base]
            .as_u64()
            .or_else(|| keys.iter().find_map(|k| c[*k].as_u64()))
            .unwrap_or(0)
    };
    (
        pick("baseWidth", ["canvasWidth", "width", "baseWidth"]),
        pick("baseHeight", ["canvasHeight", "height", "baseHeight"]),
    )
}

pub(crate) fn is_main_canvas(c: &Value) -> bool {
    c["isMain"] == true
        || c["canvasFlags"]["MAIN"] == true
        || c["canvasName"].as_str().is_some_and(|n| n.eq_ignore_ascii_case("main"))
}

fn monitor_of(wire: Option<&str>) -> Option<&'static str> {
    match wire? {
        "OBS_MONITORING_TYPE_NONE" => Some("off"),
        "OBS_MONITORING_TYPE_MONITOR_ONLY" => Some("only"),
        "OBS_MONITORING_TYPE_MONITOR_AND_OUTPUT" => Some("both"),
        _ => None,
    }
}

fn monitor_wire(choice: &str) -> Option<&'static str> {
    match choice {
        "off" => Some("OBS_MONITORING_TYPE_NONE"),
        "only" => Some("OBS_MONITORING_TYPE_MONITOR_ONLY"),
        "both" => Some("OBS_MONITORING_TYPE_MONITOR_AND_OUTPUT"),
        _ => None,
    }
}

/// At most this many inputs are looked at for the mixer (each costs a few requests).
const MIXER_MAX: usize = 32;
/// And this many web pages, which are only asked whether OBS gets their sound.
const PAGES_MAX: usize = 256;

/// Whether an input has a place in OBS's mixer. A web page sends its sound there only when told to.
async fn in_mixer(port: &dyn ObsPort, conn: &str, name: &str, kind: &str) -> bool {
    if kind != "browser_source" {
        return true;
    }
    let set = ask(port, conn, "GetInputSettings", json!({"inputName": name})).await;
    set.is_ok_and(|v| v["inputSettings"]["reroute_audio"] == true)
}

/// An input's row in the mixer. None when OBS says it has no volume.
async fn channel(port: &dyn ObsPort, conn: &str, name: String, kind: String) -> Option<Channel> {
    let of = |request: &'static str| ask(port, conn, request, json!({"inputName": name}));
    let (volume, muted, monitor, tracks, filters) = tokio::join!(
        of("GetInputVolume"),
        of("GetInputMute"),
        of("GetInputAudioMonitorType"),
        of("GetInputAudioTracks"),
        ask(port, conn, "GetSourceFilterList", json!({"sourceName": name})),
    );
    let mut c = Channel {
        name: name.clone(),
        kind,
        volume_db: volume.ok()?["inputVolumeDb"].as_f64(),
        muted: muted.ok().and_then(|v| v["inputMuted"].as_bool()),
        monitor: monitor.ok().and_then(|v| monitor_of(v["monitorType"].as_str())),
        ..Channel::default()
    };
    if let Ok(Value::Object(tracks)) = tracks.map(|mut v| v["inputAudioTracks"].take()) {
        c.tracks = tracks
            .iter()
            .filter(|(_, on)| **on == true)
            .filter_map(|(k, _)| k.parse().ok())
            .collect();
        c.tracks.sort_unstable();
    }
    if let Ok(v) = filters {
        c.filters = v["filters"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|f| {
                (
                    f["filterName"].as_str().unwrap_or_default().to_owned(),
                    f["filterKind"].as_str().unwrap_or_default().to_owned(),
                    f["filterEnabled"] != false,
                )
            })
            .collect();
    }
    Some(c)
}

/// Reads all the page shows. What doesn't wait for another answer is asked together: the connection sends
/// it as one message (`obs::pack`), so a setup of hundreds of sources takes OBS a handful.
async fn read_snap(
    port: &dyn ObsPort,
    conn: &str,
    inspected: Option<String>,
    ours: impl Into<super::obs_layout::Ours>,
) -> Result<Snap, String> {
    let ours = ours.into();
    let mut s = Snap {
        generation: generation(conn),
        record: "unknown",
        ..Snap::default()
    };
    // What OBS can do stays the same while it is connected.
    s.requests = SNAP.with_borrow(|all| {
        let old = all.get(conn).filter(|old| old.generation == s.generation)?;
        old.requests.clone()
    });
    if s.requests.is_none() {
        if let Ok(v) = ask(port, conn, "GetVersion", json!({})).await {
            s.requests = v["availableRequests"]
                .as_array()
                .map(|list| list.iter().filter_map(|r| r.as_str().map(str::to_owned)).collect());
        }
    }
    let has = |s: &Snap, r: &str| s.requests.as_ref().is_none_or(|list| list.iter().any(|x| x == r));
    let mut wanted = json!({"filters": true});
    if let Some(scene) = &inspected {
        wanted["scene"] = scene.clone().into();
    }
    let layout = async {
        // A scene inspected before but gone since: read the program scene instead.
        match super::obs_layout::read(port, Some(conn), &wanted, ours.clone()).await {
            Err(_) if inspected.is_some() => {
                super::obs_layout::read(port, Some(conn), &json!({"filters": true}), ours.clone()).await
            }
            read => read,
        }
    };
    let plain = |request: &'static str| ask(port, conn, request, json!({}));
    let if_has = |request: &'static str| {
        let known = has(&s, request);
        async move {
            if known {
                plain(request).await.unwrap_or_default()
            } else {
                Value::Null
            }
        }
    };
    let param = |category: &str, name: &str| {
        let data = json!({"parameterCategory": category, "parameterName": name});
        async move {
            ask(port, conn, "GetProfileParameter", data)
                .await
                .ok()
                .and_then(|v| v["parameterValue"].as_str().map(str::to_owned))
        }
    };
    let state = async {
        tokio::join!(
            if_has("GetStudioModeEnabled"),
            plain("GetStats"),
            plain("GetStreamStatus"),
            plain("GetRecordStatus"),
            plain("GetReplayBufferStatus"),
            plain("GetVirtualCamStatus"),
            plain("GetProfileList"),
            plain("GetSceneCollectionList"),
            if_has("GetCanvasList"),
        )
    };
    let (layout, inputs, special, state, (mode, vod_on, vod_track)) =
        tokio::join!(layout, plain("GetInputList"), plain("GetSpecialInputs"), state, async {
            tokio::join!(
                param("Output", "Mode"),
                param("AdvOut", "VodTrackEnabled"),
                param("AdvOut", "VodTrackIndex")
            )
        },);
    let layout = layout?;
    let (studio_mode, stats, stream, record, replay, camera, profile, collection, canvases) = state;
    s.scenes = layout["scenes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|n| n.as_str().map(str::to_owned))
        .collect();
    s.program = layout["programScene"].as_str().map(str::to_owned);
    s.preview = layout["previewScene"].as_str().map(str::to_owned);
    s.inspected = layout["scene"].as_str().map(str::to_owned);
    s.base = match (layout["canvas"]["width"].as_u64(), layout["canvas"]["height"].as_u64()) {
        (Some(w), Some(h)) if w > 0 && h > 0 => Some(masks::Size {
            width: w as u32,
            height: h as u32,
        }),
        _ => None,
    };
    s.layout = layout;
    s.studio_mode = studio_mode["studioModeEnabled"].as_bool();
    // OBS says which inputs carry sound (`inputKindCaps`, OBS_SOURCE_AUDIO): a camera without it is
    // never asked for its volume.
    let mut shared_sources = HashMap::new();
    let mut silent = std::collections::HashSet::new();
    let mut uuids = HashMap::new();
    if let Ok(v) = inputs {
        for i in v["inputs"].as_array().into_iter().flatten() {
            if let (Some(name), Some(uuid)) = (i["inputName"].as_str(), i["inputUuid"].as_str()) {
                uuids.insert(name.to_owned(), uuid.to_owned());
            }
            if let (Some(name), Some(kind), Some(uuid)) = (
                i["inputName"].as_str(),
                i["inputKind"].as_str(),
                i["inputUuid"].as_str(),
            ) {
                if !kind.is_empty() && !uuid.is_empty() && super::obs_layout::category(kind, "", false) != "audio" {
                    shared_sources.insert(oid("i", &[name]), uuid.to_owned());
                }
            }
            if let (Some(name), Some(caps)) = (i["inputName"].as_str(), i["inputKindCaps"].as_u64()) {
                if caps & OBS_SOURCE_AUDIO == 0 {
                    silent.insert(name.to_owned());
                }
            }
        }
        s.inputs = v["inputs"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|i| {
                Some((
                    i["inputName"].as_str()?.to_owned(),
                    i["inputKind"].as_str().unwrap_or_default().to_owned(),
                ))
            })
            .collect();
    }
    if let Ok(v) = special {
        for key in ["desktop1", "desktop2", "mic1", "mic2", "mic3", "mic4"] {
            if let Some(name) = v[key].as_str().filter(|n| !n.is_empty()) {
                if !s.inputs.iter().any(|(n, _)| n == name) {
                    s.inputs.push((name.into(), String::new()));
                }
            }
        }
    }
    // The VOD track is only known in Advanced output mode, where the profile names it.
    if mode.as_deref() == Some("Advanced") && vod_on.is_some_and(|v| v == "true" || v == "1") {
        s.vod_track = vod_track.and_then(|v| v.parse().ok()).filter(|t| (1..=6).contains(t));
    }
    s.stats = stats.unwrap_or_default();
    s.stream = stream.unwrap_or_default();
    if let Ok(v) = record {
        s.record = match (v["outputActive"].as_bool(), v["outputPaused"].as_bool()) {
            (Some(true), Some(true)) => "paused",
            (Some(true), _) => "recording",
            (Some(false), _) => "stopped",
            _ => "unknown",
        };
    }
    s.replay = replay.ok().and_then(|v| v["outputActive"].as_bool());
    s.virtual_cam = camera.ok().and_then(|v| v["outputActive"].as_bool());
    s.profile = profile
        .ok()
        .and_then(|v| v["currentProfileName"].as_str().map(str::to_owned));
    s.collection = collection
        .ok()
        .and_then(|v| v["currentSceneCollectionName"].as_str().map(str::to_owned));
    // Inputs that never carry sound are not asked.
    let mixer = s
        .inputs
        .iter()
        .filter(|(name, kind)| {
            let category = super::obs_layout::category(kind, "", false);
            !matches!(category, "image" | "text" | "color" | "scene" | "group") && !silent.contains(name)
        })
        .take(PAGES_MAX);
    let mixer = mixer.map(|(name, kind)| async move { in_mixer(port, conn, name, kind).await.then_some((name, kind)) });
    let mixer = futures_util::future::join_all(mixer).await;
    let mixer = mixer.into_iter().flatten().take(MIXER_MAX);
    let mixer = mixer.map(|(name, kind)| channel(port, conn, name.clone(), kind.clone()));
    let mixer = futures_util::future::join_all(mixer.collect::<Vec<_>>());
    let vendors = has(&s, "CallVendorRequest");
    let vertical = read_vertical(port, conn, &canvases, vendors, ours.clone());
    let (mixer, vertical, ()) = tokio::join!(mixer, vertical, transitions::read(port, conn, &mut s));
    s.mixer = mixer.into_iter().flatten().collect();
    for input in &mut s.mixer {
        input.uuid = uuids.remove(&input.name).unwrap_or_default();
    }
    if let Some(mut vertical) = vertical {
        s.scenes.retain(|n| !vertical.scenes.contains(n));
        vertical.shared_sources = shared_sources;
        vertical.generation = s.generation;
        s.portrait = Some(Box::new(vertical));
    }
    s.canvas_id = "main".into();
    if let Some(size) = s.portrait.as_deref().and_then(|v| v.base) {
        if has(&s, "CallVendorRequest") {
            (s.native_links, s.tall) = tokio::join!(
                links::native(port, conn, size),
                transitions::vertical::read(port, conn, size)
            );
        }
    }
    s.observed_at_ms = now_ms();
    Ok(s)
}

/// The vertical canvas (OBS 31+ canvases, Aitum Vertical): its scenes are read on that canvas. OBS leaves
/// its program scene empty there; Aitum says which one it shows.
async fn read_vertical(
    port: &dyn ObsPort,
    conn: &str,
    canvases: &Value,
    vendors: bool,
    ours: super::obs_layout::Ours,
) -> Option<Snap> {
    let mut vertical = canvases["canvases"].as_array().into_iter().flatten().filter(|c| {
        let (w, h) = canvas_size(c);
        w > 0 && h > w && c["canvasUuid"].is_string() && !is_main_canvas(c)
    });
    let (Some(canvas), None) = (vertical.next(), vertical.next()) else {
        return None;
    };
    let uuid = canvas["canvasUuid"].as_str().unwrap_or_default();
    let list = ask(port, conn, "GetSceneList", json!({"canvasUuid": uuid}))
        .await
        .unwrap_or_default();
    let names: Vec<String> = list["scenes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|x| x["sceneName"].as_str().map(str::to_owned))
        .collect();
    let mut current = list["currentProgramSceneName"].as_str().map(str::to_owned);
    if current.is_none() && vendors {
        let got = ask(
            port,
            conn,
            "CallVendorRequest",
            json!({"vendorName":"aitum-vertical-canvas","requestType":"current_scene","requestData":{}}),
        )
        .await
        .unwrap_or_default();
        current = got["responseData"]["scene"].as_str().map(str::to_owned);
    }
    if current.is_none() && names.len() == 1 {
        current = names.first().cloned();
    }
    let canvas_id = oid("c", &[uuid]);
    let program = current.filter(|n| names.contains(n));
    let picked = PICK.with_borrow(|p| {
        p.portrait
            .as_ref()
            .filter(|(id, name)| *id == canvas_id && names.contains(name))
            .map(|(_, name)| name.clone())
    });
    let scene = picked.or_else(|| program.clone()).or_else(|| names.first().cloned())?;
    let (w, h) = canvas_size(canvas);
    let ask_layout = json!({"scene": scene, "filters": true, "canvasUuid": uuid,
        "canvasVideoSettings": {"baseWidth": w, "baseHeight": h}});
    let layout = super::obs_layout::read(port, Some(conn), &ask_layout, ours)
        .await
        .ok()?;
    Some(Snap {
        canvas_id,
        canvas_uuid: Some(uuid.to_owned()),
        base: Some(masks::Size {
            width: w as u32,
            height: h as u32,
        }),
        inspected: Some(scene),
        program,
        scenes: names,
        layout,
        ..Snap::default()
    })
}

/// Reads the studio again for the connection shown (the Stream page asks: opened, Refresh, an OBS
/// event while it shows). One read at a time; a reply for an older generation is dropped.
pub async fn refresh(engine: &Rc<Engine>) {
    // OBS can emit SceneCreated before it acknowledges CreateScene. Wait for the
    // event read, then read the newly inspected scene instead of losing that edit.
    let gate = READING.with(Rc::clone);
    let Some(guard) = window_read(gate.lock()).await else {
        return;
    };
    let Some(conn) = chosen(engine) else {
        return;
    };
    let Ok(port) = connected(engine, &conn.id) else {
        return;
    };
    let pick = PICK.with_borrow(Clone::clone);
    let inspected = pick.scene.clone();
    let before = generation(&conn.id);
    let ours = super::obs_layout::Ours::of(&engine.config());
    let read = window_read(read_snap(port.as_ref(), &conn.id, inspected, ours)).await;
    drop(guard);
    // A queued read will publish the new selection. Do not briefly expose the old
    // destination for the next Add source command.
    if PICK.with_borrow(|p| p.scene != pick.scene || p.portrait != pick.portrait || p.connection != pick.connection) {
        return;
    }
    let Some(read) = read else { return };
    FAILED.with_borrow_mut(|f| *f = read.is_err().then(|| conn.id.clone()));
    if let Ok(mut snap) = read {
        if generation(&conn.id) != before {
            return;
        }
        SNAP.with_borrow_mut(|all| {
            let old = all.get(&conn.id);
            if let Some(previous) = old {
                keep_settings_revisions(previous, &mut snap);
            }
            if let Some(o) = old.filter(|o| o.same_targets(&snap)) {
                snap.revision = o.revision;
                snap.edit_floor = o.edit_floor;
            } else {
                snap.revision = old.map_or(1, |o| o.revision + 1);
                snap.edit_floor = snap.revision;
            }
            if let Some(secondary) = snap.portrait.as_mut() {
                secondary.revision = snap.revision;
            }
            snap.pending = old.map(|o| o.pending.clone()).unwrap_or_default();
            all.insert(conn.id.clone(), snap);
        });
        links::show_in_obs(port.as_ref(), &conn.id).await;
    }
    // The Doctor checks once per generation by itself; after that only when asked.
    let unchecked = DOCTOR.with_borrow(|d| d.get(&conn.id).is_none_or(|s| s.generation != generation(&conn.id)));
    if unchecked {
        let _ = check_plugins(engine, &conn.id).await;
    }
}

/// Whether the shown snapshot needs reading again (an OBS event said its structure changed).
pub fn stale(engine: &Engine) -> bool {
    READING.with(|gate| gate.try_lock().is_ok())
        && chosen(engine).is_some_and(|c| {
            FAILED.with_borrow(|f| f.as_ref() != Some(&c.id))
                && SNAP.with_borrow(|s| s.get(&c.id).is_none_or(|s| s.stale))
        })
}

// The public model

fn category_icon(category: &str) -> &'static str {
    match category {
        "camera" => "camera",
        "game" => "monitor-play",
        "screen" | "window" => "app-window",
        "media" => "film",
        "image" => "image",
        "browser" | "overlay" => "globe",
        "text" => "type",
        "audio" => "mic",
        "group" | "scene" => "folder",
        _ => "layers",
    }
}

fn layer_json(item: &Value, parent: &str, revision: u64, owned: &[(String, i64)]) -> Value {
    let name = item["name"].as_str().unwrap_or_default();
    let item_id = item["id"].as_i64().unwrap_or(0);
    let id = oid("l", &[parent, &item_id.to_string()]);
    let category = item["category"].as_str().unwrap_or("other");
    let kind = item["kind"].as_str().unwrap_or(category);
    let filters: Vec<Value> = item["filters"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|f| {
            let fname = f["name"].as_str().unwrap_or_default();
            let on = f["enabled"] != false;
            json!({"id": oid("f", &[name, fname]), "revision": revision, "name": fname,
                "kind": f["kind"].as_str().unwrap_or_default(), "enabled": on,
                "actions": [action("filter.enabled", copy_f(if on { "studio.filter_off" } else { "studio.filter_on" },
                    &[("filter", fname), ("name", name)]), if on { "eye-off" } else { "eye" }, None)]})
        })
        .collect();
    let mut badges = Vec::new();
    if kind == masks::CLONE_KIND {
        badges.push("clone");
    }
    if filters.iter().any(|f| {
        f["enabled"] == true
            && f["kind"]
                .as_str()
                .is_some_and(|k| k.starts_with("mask_filter") || k.starts_with(masks::ADVANCED_FAMILY))
    }) {
        badges.push("masked");
    }
    if category == "overlay" {
        badges.push("overlay");
    }
    let visible = item["visible"] != false;
    let locked = item["locked"] == true;
    let has_size =
        item["sourceWidth"].as_f64().is_some_and(|w| w > 0.0) && item["sourceHeight"].as_f64().is_some_and(|h| h > 0.0);
    let geometry = (has_size && category != "audio").then(|| {
        json!({"frame": item["frame"], "content": item["content"], "crop": item["crop"], "corners": item["corners"]})
    });
    let lock_why = locked.then_some("studio.locked");
    let mut actions = vec![
        action(
            "layer.visible",
            copy_f(if visible { "studio.hide" } else { "studio.show" }, &[("name", name)]),
            if visible { "eye" } else { "eye-off" },
            None,
        ),
        action(
            "layer.lock",
            copy_f(if locked { "studio.unlock" } else { "studio.lock" }, &[("name", name)]),
            if locked { "lock" } else { "lock-open" },
            None,
        ),
        action(
            "layer.fit",
            copy("studio.fit"),
            "maximize",
            lock_why.or(geometry.is_none().then_some("studio.no_size")),
        ),
        action(
            "layer.center",
            copy("studio.center"),
            "layout-template",
            lock_why.or(geometry.is_none().then_some("studio.no_size")),
        ),
        action("layer.up", copy("studio.raise"), "arrow-up", None),
        action("layer.down", copy("studio.lower"), "arrow-down", None),
    ];
    for (op, label, icon) in [
        ("stretch", "studio.stretch", "layout-template"),
        ("flipX", "studio.flip_x", "arrow-right"),
        ("flipY", "studio.flip_y", "arrow-down"),
        ("reset", "studio.reset", "rotate-ccw"),
    ] {
        let mut a = action(
            "layer.transform",
            copy(label),
            icon,
            lock_why.or(geometry.is_none().then_some("studio.no_size")),
        );
        a["value"] = json!({"op":op});
        actions.push(a);
    }
    if matches!(category, "browser" | "overlay") {
        actions.push(action("layer.refresh", copy("studio.refresh_page"), "refresh-cw", None));
    }
    if category == "overlay" {
        actions.push(action("layer.test_overlay", copy("studio.test_overlay"), "play", None));
    }
    if category == "media" {
        for (op, label, icon) in [
            ("play", "studio.media_play", "play"),
            ("pause", "studio.media_pause", "pause"),
            ("restart", "studio.media_restart", "rotate-ccw"),
        ] {
            let mut a = action("layer.media", copy(label), icon, None);
            a["value"] = json!({"op": op});
            actions.push(a);
        }
    }
    if create::editable(item) {
        actions.push(action("layer.edit", copy("studio.source_properties"), "settings", None));
    }
    if !matches!(category, "scene" | "group") {
        actions.push(action("layer.rename", copy("studio.rename"), "pencil", None));
    }
    actions.push(action("layer.duplicate", copy("studio.duplicate"), "copy", None));
    actions.push(action(
        "layer.remove",
        copy("studio.remove_source"),
        "trash-2",
        lock_why,
    ));
    actions.push(action("studio.ask_ai", copy("studio.ask_layer"), "sparkles", None));
    let visual = !matches!(category, "audio" | "group" | "scene") && has_size;
    if visual {
        actions.push(action("cutout.begin", copy("cutout.open"), "scissors", None));
    }
    if owned.iter().any(|(scene, i)| scene == parent && *i == item_id) {
        actions.push(action("cutout.remove", copy("cutout.remove"), "trash-2", None));
    }
    let children: Vec<Value> = item["items"]
        .as_array()
        .map(|list| {
            list.iter()
                .rev()
                .map(|child| layer_json(child, name, revision, owned))
                .collect()
        })
        .unwrap_or_default();
    let transform: Map<String, Value> = [
        "positionX",
        "positionY",
        "scaleX",
        "scaleY",
        "rotation",
        "cropLeft",
        "cropRight",
        "cropTop",
        "cropBottom",
    ]
    .into_iter()
    .filter_map(|k| item["transform"][k].as_f64().map(|v| (k.to_owned(), json!(v))))
    .collect();
    json!({
        "id": id, "revision": revision, "parentId": oid("s", &[parent]), "sceneItemId": item_id,
        "index": 0, "sourceId": oid("i", &[name]), "name": name, "kind": kind, "category": category,
        "private": item["private"] == true, "visible": visible, "locked": locked,
        "sourceSize": if has_size { json!({"width": item["sourceWidth"].as_f64().unwrap_or(0.0) as u64,
            "height": item["sourceHeight"].as_f64().unwrap_or(0.0) as u64}) } else { Value::Null },
        "geometry": geometry,
        "bounded": item["transform"]["boundsType"].as_str().is_some_and(|b|b != "OBS_BOUNDS_NONE"),
        "color": item["color"],
        "overlay": (category=="overlay").then(||json!({"name":item["overlay"]["name"],"file":item["overlay"]["file"]})),
        "transform": transform, "settingsRev": item["settingsRev"].as_u64().unwrap_or(0),
        "badges": badges, "filters": filters, "children": children,
        "icon": category_icon(category), "actions": actions,
    })
}

/// Inactive media and unconfigured captures report 0 x 0 until OBS shows them.
/// Keep the layout editable using their bounds, or the canvas when unbounded.
fn preview_size(item: &Value, base: Option<masks::Size>) -> Option<(u32, u32)> {
    let pair = |v: &Value, w: &str, h: &str| {
        let side = |key: &str| v[key].as_f64().filter(|n| n.is_finite() && *n >= 1.).map(|n| n as u32);
        Some((side(w)?, side(h)?))
    };
    pair(item, "sourceWidth", "sourceHeight").or_else(|| {
        if !matches!(
            item["category"].as_str(),
            Some("game" | "window" | "screen" | "media" | "camera")
        ) {
            return None;
        }
        pair(&item["transform"], "boundsWidth", "boundsHeight").or_else(|| base.map(|s| (s.width, s.height)))
    })
}

/// Items topmost first (as OBS's own list shows them), each with its index from the top.
fn layers(snap: &Snap, owned: &[(String, i64)]) -> Vec<Value> {
    let scene = snap.inspected.clone().unwrap_or_default();
    let mut list: Vec<Value> = snap.layout["items"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .rev()
                .map(|i| {
                    let mut layer = layer_json(i, &scene, snap.revision, owned);
                    if layer["sourceSize"].is_null() {
                        if let Some((w, h)) = preview_size(i, snap.base) {
                            let mut t = i["transform"].clone();
                            if t.is_object() {
                                t["sourceWidth"] = w.into();
                                t["sourceHeight"] = h.into();
                                layer["geometry"] = super::obs_layout::geometry(&t);
                                layer["sourceSize"] = json!({"width":w,"height":h});
                                layer["estimated"] = true.into();
                            }
                        }
                    }
                    layer
                })
                .collect()
        })
        .unwrap_or_default();
    for (i, layer) in list.iter_mut().enumerate() {
        layer["index"] = i.into();
    }
    list
}

fn removable(snap: &Snap, name: &str) -> bool {
    snap.scenes.len() > 1 && snap.program.as_deref().is_some_and(|p| p != name) && snap.preview.as_deref() != Some(name)
}

fn require_confirmation(value: &Value) -> Result<(), String> {
    if value["confirm"] != true {
        return Err(tr("studio.confirm_required").into());
    }
    Ok(())
}

fn scenes_json(snap: &Snap, owned: &[(String, i64)]) -> Vec<Value> {
    let studio = snap.studio_mode == Some(true);
    snap.scenes
        .iter()
        .map(|name| {
            let program = snap.program.as_deref() == Some(name);
            let preview = studio && snap.preview.as_deref() == Some(name);
            let loaded = snap.inspected.as_deref() == Some(name);
            let st = if program {
                status("up", "studio.program", None)
            } else if preview {
                status("standby", "studio.preview", None)
            } else {
                status("off", "studio.scene_idle", None)
            };
            let (switch, label) = if studio {
                ("preview", copy_f("studio.switch_preview", &[("name", name)]))
            } else {
                ("program", copy_f("studio.switch_program", &[("name", name)]))
            };
            let mut go = action("scene.activate", label, "play", None);
            go["value"] = json!({"target": switch});
            // A click inspects. Only an explicit transport button switches the output.
            let mut actions = vec![
                primary(action("scene.inspect", copy("studio.inspect"), "layers", None)),
                go,
            ];
            if studio {
                let mut live = action(
                    "scene.activate",
                    copy_f("studio.switch_program", &[("name", name)]),
                    "radio",
                    None,
                );
                live["value"] = json!({"target": "program"});
                actions.push(live);
            }
            actions.push(action("scene.rename", copy("studio.rename"), "pencil", None));
            actions.push(action(
                "scene.remove",
                copy("studio.remove_scene"),
                "trash-2",
                (!removable(snap, name)).then_some("studio.scene_in_use"),
            ));
            actions.push(action("studio.refresh", copy("btn.refresh"), "refresh-cw", None));
            json!({"id": oid("s", &[name]), "revision": snap.revision, "name": name, "loaded": loaded,
                "status": st, "items": if loaded { layers(snap, owned) } else { Vec::new() },
                "program": program, "preview": preview, "actions": actions})
        })
        .collect()
}

fn mixer_json(snap: &Snap) -> Vec<Value> {
    snap.mixer
        .iter()
        .map(|c| {
            let name = c.name.as_str();
            let vod = snap.vod_track.map(|t| c.tracks.contains(&t));
            let filters: Vec<Value> = c
                .filters
                .iter()
                .map(|(fname, kind, on)| {
                    json!({"id": oid("f", &[name, fname]), "revision": snap.revision, "name": fname, "kind": kind,
                        "enabled": on, "actions": [action("filter.enabled",
                            copy_f(if *on { "studio.filter_off" } else { "studio.filter_on" }, &[("filter", fname), ("name", name)]),
                            if *on { "eye-off" } else { "eye" }, None)]})
                })
                .collect();
            let muted = c.muted == Some(true);
            let st = match (c.muted, c.monitor) {
                (Some(true), _) => status("off", "studio.muted", None),
                (_, Some("only")) => status("attention", "studio.monitor_only", Some(copy("studio.monitor_warning"))),
                (Some(false), _) => status("up", "studio.on_air", None),
                _ => status("unset", "studio.unknown", None),
            };
            let mut monitor = action("mixer.monitor", copy("studio.monitor"), "headphones", None);
            monitor["options"] = json!([
                {"id": "off", "label": copy("studio.monitor_off")},
                {"id": "only", "label": copy("studio.monitor_only")},
                {"id": "both", "label": copy("studio.monitor_both")},
            ]);
            json!({
                "id": oid("a", &[name]), "revision": snap.revision, "inputId": oid("i", &[name]), "name": name,
                "muted": c.muted, "volumeDb": c.volume_db.map(|d| (d * 10.0).round() / 10.0),
                "monitor": c.monitor, "tracks": c.tracks, "vodIncluded": vod, "filters": filters, "status": st,
                "actions": [
                    action("mixer.mute", copy_f(if muted { "studio.unmute" } else { "studio.mute" }, &[("name", name)]),
                        if muted { "volume-x" } else { "volume-2" }, None),
                    action("mixer.volume", copy_f("studio.gain", &[("name", name)]), "sliders-horizontal", None),
                    monitor,
                ],
            })
        })
        .collect()
}

fn telemetry_json(snap: &Snap) -> Value {
    let st = &snap.stats;
    let stream = &snap.stream;
    let congestion = stream["outputCongestion"].as_f64();
    let health = if stream["outputReconnecting"] == true || congestion.is_some_and(|c| c > 0.5) {
        status("attention", "studio.telemetry", Some(copy("studio.congested")))
    } else {
        status("up", "studio.telemetry", None)
    };
    json!({
        "observedAtMs": snap.observed_at_ms,
        "fps": st["activeFps"].as_f64().map(|f| (f * 10.0).round() / 10.0),
        "renderMs": st["averageFrameRenderTime"].as_f64().map(|f| (f * 100.0).round() / 100.0),
        "droppedFrames": stream["outputSkippedFrames"].as_u64(),
        "totalFrames": stream["outputTotalFrames"].as_u64(),
        "congestion": congestion,
        "outputDurationMs": stream["outputDuration"].as_u64(),
        "profile": snap.profile, "collection": snap.collection, "status": health,
    })
}

fn transport_json(snap: &Snap, conn: &Conn) -> Value {
    let pending = |p: &str| snap.pending.iter().any(|x| x == p);
    let busy = |p: &str| pending(p).then_some("studio.pending");
    let recording = matches!(snap.record, "recording" | "paused");
    let record = action(
        "studio.record",
        copy(if recording {
            "studio.stop_record"
        } else {
            "studio.record"
        }),
        if recording { "square" } else { "circle-dot" },
        busy("studio.record").or((snap.record == "unknown").then_some("studio.unknown_state")),
    );
    let paused = snap.record == "paused";
    let pause = action(
        "studio.pause",
        copy(if paused { "studio.resume" } else { "studio.pause" }),
        if paused { "play" } else { "pause" },
        busy("studio.pause").or((!recording).then_some("studio.not_recording")),
    );
    let buffer = action(
        "studio.replay",
        copy(if snap.replay == Some(true) {
            "studio.stop_buffer"
        } else {
            "studio.start_buffer"
        }),
        "timer",
        snap.replay.is_none().then_some("studio.unknown_state"),
    );
    let replay = action(
        "studio.saveReplay",
        copy("studio.save_replay"),
        "save",
        busy("studio.saveReplay").or((snap.replay != Some(true)).then_some("studio.replay_off")),
    );
    let cam_on = snap.virtual_cam == Some(true);
    let cam = action(
        "studio.virtualCam",
        copy(if cam_on {
            "studio.stop_camera"
        } else {
            "studio.start_camera"
        }),
        "video",
        busy("studio.virtualCam").or(snap.virtual_cam.is_none().then_some("studio.unknown_state")),
    );
    let mode = action(
        "studio.mode",
        copy("studio.mode"),
        "layout-template",
        snap.studio_mode.is_none().then_some("studio.unknown_state"),
    );
    let take_why = if snap.studio_mode != Some(true) {
        Some("studio.mode_off")
    } else if snap.transitioning == Some(true) || pending("studio.transition") {
        Some("studio.pending")
    } else if snap.preview.is_none() {
        Some("studio.no_preview")
    } else {
        None
    };
    let take = action(
        "studio.transition",
        copy_f(
            "studio.take",
            &[("name", snap.transition.as_deref().unwrap_or_default())],
        ),
        "replace",
        take_why,
    );
    let _ = conn;
    json!({
        "record": snap.record, "replayActive": snap.replay, "virtualCamActive": snap.virtual_cam,
        "studioMode": snap.studio_mode, "transitioning": snap.transitioning,
        "transitionId": snap.transition.as_deref().map(|t| oid("t", &[t])),
        "transitions": snap.transitions.iter().map(|(name, kind)| json!({"id": oid("t", &[name]), "name": name, "kind": kind})).collect::<Vec<_>>(),
        "pending": snap.pending, "actions": [record, pause, buffer, replay, cam, mode, take],
    })
}

fn canvases_json(snap: &Snap, owned: &[(String, i64)], extra: &[Value]) -> Vec<Value> {
    let studio = snap.studio_mode == Some(true);
    let mut list = vec![json!({
        "id": "main", "name": tr("studio.main"), "providers": ["obs"],
        "size": snap.base.map(|b| json!({"width": b.width, "height": b.height})),
        "vertical": snap.base.map(|b| b.height > b.width),
        "programId": snap.program.as_deref().map(|p| oid("s", &[p])),
        "previewId": if studio { snap.preview.as_deref().map(|p| oid("s", &[p])) } else { None },
        "inspectedId": snap.inspected.as_deref().map(|p| oid("s", &[p])),
        "sceneAccess": if studio { "preview" } else { "program" }, "canPlace": snap.base.is_some(),
        "canSample": snap.requests.as_ref().is_none_or(|r| r.iter().any(|x| x == "GetSourceScreenshot")),
        "status": status("up", "studio.main", None),
        "scenes": scenes_json(snap, owned), "actions": [],
    })];
    // The layout can arrive before output discovery or with that integration turned off.
    if let Some(p) = snap.portrait.as_deref() {
        list.push(
            json!({"id":p.canvas_id,"canvasUuid":p.canvas_uuid,"name":tr("studio.vertical"),"providers":["obs"],"size":p.base,"vertical":true,
            "programId":p.program.as_deref().map(|n|oid("s",&[n])),"previewId":null,
            "inspectedId":p.inspected.as_deref().map(|n|oid("s",&[n])),"sceneAccess":"inspect",
            "canPlace":true,"canSample":list[0]["canSample"],"scenes":scenes_json(p,owned),"actions":[],
            "status":status("up","studio.vertical",None)}),
        );
    }
    for c in extra {
        let id = c["canvasUuid"]
            .as_str()
            .or_else(|| c["uuid"].as_str())
            .unwrap_or_default();
        let name = c["canvasName"]
            .as_str()
            .or_else(|| c["name"].as_str())
            .unwrap_or_default();
        if is_main_canvas(c) {
            continue;
        }
        if id.is_empty() || name.is_empty() || list.iter().any(|l| l["id"] == oid("c", &[id])) {
            continue;
        }
        let (w, h) = canvas_size(c);
        let (w, h) = ((w > 0).then_some(w), (h > 0).then_some(h));
        let size = match (w, h) {
            (Some(w), Some(h)) if w > 0 && h > 0 => json!({"width": w, "height": h}),
            _ => Value::Null,
        };
        let providers = if c.get("canvasUuid").is_some() {
            json!(["obs"])
        } else {
            json!(["aitum-stream-suite"])
        };
        list.push(json!({
            "id": oid("c", &[id]), "name": name, "providers": providers, "size": size,
            "vertical": match (w, h) { (Some(w), Some(h)) => json!(h > w), _ => Value::Null },
            "programId": null, "previewId": null, "inspectedId": null, "sceneAccess": "none",
            "canPlace": false, "canSample": false,
            "status": status("attention", "studio.canvas_read_only", Some(copy("studio.canvas_limited"))),
            "scenes": [], "actions": [],
        }));
    }
    list
}

fn inputs_json(snap: &Snap) -> Vec<Value> {
    // Sizes are known for what the inspected scene shows.
    let mut sizes: HashMap<String, (u64, u64)> = HashMap::new();
    fn walk(items: &Value, sizes: &mut HashMap<String, (u64, u64)>) {
        for i in items.as_array().into_iter().flatten() {
            let (w, h) = (
                i["sourceWidth"].as_f64().unwrap_or(0.0) as u64,
                i["sourceHeight"].as_f64().unwrap_or(0.0) as u64,
            );
            if w > 0 && h > 0 {
                sizes.insert(i["name"].as_str().unwrap_or_default().to_owned(), (w, h));
            }
            walk(&i["items"], sizes);
        }
    }
    if let Some(p) = snap.portrait.as_deref() {
        walk(&p.layout["items"], &mut sizes);
    }
    walk(&snap.layout["items"], &mut sizes);
    snap.inputs
        .iter()
        .filter_map(|(name, kind)| {
            let category = super::obs_layout::category(kind, "", false);
            if category == "audio" || kind.is_empty() {
                return None;
            }
            let size = sizes.get(name);
            Some(json!({
                "id": oid("i", &[name]), "revision": snap.revision, "name": name, "category": category,
                "size": size.map(|(w, h)| json!({"width": w, "height": h})),
                "status": if size.is_some() { status("up", "studio.visual", None) }
                    else { status("unset", "studio.no_size", Some(copy("cutout.source_unseen"))) },
                "canClone": size.is_some(),
            }))
        })
        .collect()
}

/// The owned cutout items on a connection: (scene, item id).
fn owned_items(conn: &str) -> Vec<(String, i64)> {
    masks::receipts(&masks::dir())
        .into_iter()
        .filter(|r| r.connection_id == conn && r.state == "applied")
        .filter_map(|r| Some((r.scene, r.item?)))
        .collect()
}

/// The `studio` model of the Stream page (OBS's part; `stream` adds destinations). `extra_canvases`
/// are the canvases output discovery found (native and Stream Suite).
pub fn view(engine: &Rc<Engine>, extra_canvases: &[Value]) -> Value {
    let all = connections(engine);
    let port = engine.obs();
    let is_on = |id: &str| port.as_ref().is_some_and(|p| p.is_connected(Some(id)));
    let conns: Vec<Value> = all
        .iter()
        .map(|c| {
            let on = is_on(&c.id);
            json!({"id": c.id, "name": c.name, "connected": on, "generation": generation(&c.id),
                "status": if on { status("up", "stream.state_connected", None) } else { status("off", "stream.state_disconnected", None) }})
        })
        .collect();
    let chosen = chosen(engine);
    let returning = all
        .iter()
        .find(|c| super::status::passing(&engine.config(), &format!("obs:{}", c.id)))
        .map(|c| c.name.clone());
    SNAP.with_borrow(|snapshots| {
    let snap = chosen.as_ref().and_then(|c| snapshots.get(&c.id))
        .filter(|s| chosen.as_ref().is_some_and(|c| s.generation == generation(&c.id)));
    let state = match (&chosen, &snap) {
        _ if all.is_empty() => "off",
        // Lost, and tried again by itself: nothing to set up.
        (None, _) if returning.is_some() => "reconnecting",
        (None, _) => "disconnected",
        (Some(c), None) if FAILED.with_borrow(|f| f.as_ref() == Some(&c.id)) => "partial",
        (Some(_), None) => "loading",
        (Some(_), Some(s)) if s.stale => "partial",
        _ => "ready",
    };
    let conn_id = chosen.as_ref().map(|c| c.id.clone());
    let owned = conn_id.as_deref().map(owned_items).unwrap_or_default();
    let (telemetry, transport, canvases, inputs, mixer) = match (&chosen, &snap) {
        (Some(c), Some(s)) => (
            telemetry_json(s),
            transport_json(s, c),
            with_overlays(canvases_json(s, &owned, extra_canvases), &engine.config()),
            inputs_json(s),
            mixer_json(s),
        ),
        _ => (Value::Null, Value::Null, Vec::new(), Vec::new(), Vec::new()),
    };
    let layer = PICK.with_borrow(|p| p.layer.clone());
    // Cutout receipts and HUD profiles live on disk: read only with an OBS connection picked.
    let (receipts, profiles): (Vec<Value>, Vec<Value>) = match &conn_id {
        Some(conn) => (
            masks::receipts(&masks::dir())
                .into_iter()
                .filter(|r| r.connection_id == *conn)
                .map(|r| receipt_json(&r))
                .collect(),
            masks::profiles(&masks::dir())
                .into_iter()
                .map(|p| json!({"id": p.id, "revision": p.revision, "name": p.name, "recipe": p.recipe}))
                .collect(),
        ),
        None => (Vec::new(), Vec::new()),
    };
    let plugins = plugins_json(conn_id.as_deref(), chosen.is_some());
    let doctor = doctor_summary(&plugins);
    let draft = conn_id.as_deref().and_then(|c| draft_json("window", c, snap));
    let doctor_action = action(
        "doctor.check",
        copy("doctor.title"),
        "puzzle",
        chosen.is_none().then_some("doctor.offline"),
    );
    let module = module::model(chosen.as_ref());
    let strain = strain::step(conn_id.as_deref());
    let notice = strain::notice(strain).or_else(|| lighter::notice(engine, conn_id.as_deref()?)).or_else(|| {
        let config = engine.config();
        snap.and_then(|_| module::notice(&module, config.window.studio_view.module_note.as_deref()))
    });
    json!({
        "notice": notice,
        "transitions": snap.zip(chosen.as_ref()).map(|(s, c)| transitions::model(engine, c, s, &module)),
        "sceneLinks":snap.zip(conn_id.as_deref()).map(|(s,c)|links::model(engine,c,s)).unwrap_or_default(),
        "module":module,
        "nativeLinks":snap.is_some_and(|s| s.native_links.is_some()),
        "profile":profiler::latest(conn_id.as_deref()),
        "lighter":conn_id.as_deref().map(|c| lighter::model(engine, c)),
        "version": 1, "revision": snap.as_ref().map_or(0, |s| s.revision), "state": state, "returning": returning,
        "connections": conns, "connectionId": conn_id,
        "generation": conn_id.as_deref().map(generation),
        "canvasId": snap.as_ref().map(|_| "main"), "secondaryCanvasId": canvases.iter().skip(1)
            .find(|c| c["vertical"] == true).map(|c| c["id"].clone()),
        "layerId": layer, "telemetry": telemetry, "transport": transport, "canvases": canvases,
        "inputs": inputs, "mixer": mixer, "plugins": plugins, "doctor": doctor,
        "feed": "chat", "cutout": draft, "profiles": profiles, "receipts": receipts,
        "filterPresets":create::presets(),
        "create": chosen.as_ref().map(|c|create::choices(&engine.config(),c.local)),
        "preview": preview_json(&engine.config().window.studio_view, feed::offered(chosen.as_ref()), strain),
        "actions": [
            action("studio.refresh", copy("btn.refresh"), "refresh-cw", chosen.is_none().then_some("doctor.offline")),
            doctor_action,
            action("studio.ask_ai",copy("studio.ask"),"sparkles",None),
        ],
    })
    })
}

/// Pictures a second the raw feed can ask for, and a layer of the drawn view (0: none).
const FEED_RATES: [u8; 7] = [1, 2, 5, 10, 15, 20, 30];
const LAYER_RATES: [u8; 7] = [0, 1, 2, 5, 10, 15, 30];

/// How the Stream page shows the canvases, as the window and assistants read it.
/// `pace` is the `fps` picked, or less while OBS falls behind (`strain`, up to 3: no pictures).
fn preview_json(v: &crate::StudioView, offer: feed::Offer, strain: u8) -> Value {
    let shared = offer != feed::Offer::No;
    let fps = if shared { v.feed_fps } else { v.fps };
    json!({"mode": feed::mode(v), "shared": shared, "fps": fps, "pace": strain::pace(fps, strain), "strain": strain, "quality": v.quality,
        "placeholders":v.placeholders.keys().collect::<Vec<_>>(),
        "webPages":v.web_pages, "localMedia":v.local_media, "layerFps": v.layer_fps, "layers": v.layers, "feedRates": FEED_RATES, "layerRates": LAYER_RATES})
}

/// Changes how the preview is shown: `mode` (drawn or raw), `fps` and `quality` of the raw feed,
/// `layerFps` of the drawn view's layers, or `layer` (a source's name) with its own `fps` (null: back
/// to the default).
fn set_preview(engine: &Rc<Engine>, value: &Value) -> Result<Value, String> {
    let mut next = engine.config().window.studio_view.clone();
    let offer = feed::offered(chosen(engine).as_ref());
    if let Some(mode) = value["mode"].as_str() {
        next.drawn = match mode {
            "raw" => false,
            "drawn" => true,
            _ => return Err(format!("unknown preview mode {mode}")),
        };
    }
    // The page's note about the module, closed for good (or null: shown again).
    if let Some(note) = value.get("moduleNote") {
        next.module_note = note.as_str().map(|n| n.chars().take(64).collect());
    }
    let rate = |v: &Value, rates: &[u8]| -> Result<u8, String> {
        v.as_u64()
            .and_then(|n| u8::try_from(n).ok())
            .filter(|n| rates.contains(n))
            .ok_or_else(|| format!("pick one of {rates:?}"))
    };
    let layer_rate = |v: &Value| {
        if v == "still" {
            Ok(LayerRate::Still)
        } else {
            rate(v, &LAYER_RATES).map(LayerRate::Fps)
        }
    };
    if value.get("verticalTransitions").is_some() {
        next.vertical_alone = !flag(value, "verticalTransitions")?;
    }
    if value.get("webPages").is_some() {
        next.web_pages = flag(value, "webPages")?;
    }
    if value.get("localMedia").is_some() {
        next.local_media = flag(value, "localMedia")?;
    }
    if let Some(layer) = value["layer"].as_str() {
        if let Some(path) = value.get("placeholder") {
            if path.is_null() {
                next.placeholders.remove(layer);
            } else {
                let path = path.as_str().ok_or(tr("studio.invalid_source"))?;
                if !std::path::Path::new(path).is_absolute()
                    || picture_file("image_source", &json!({"file":path}))["kind"] != "file"
                    || (next.placeholders.len() >= 64 && !next.placeholders.contains_key(layer))
                {
                    return Err(tr("studio.invalid_source").into());
                }
                next.placeholders.insert(layer.into(), path.into());
            }
        } else if value["fps"].is_null() {
            next.layers.remove(layer);
        } else {
            next.layers.insert(layer.into(), layer_rate(&value["fps"])?);
        }
        // Bounded: past 64 sources, the first by name goes.
        while next.layers.len() > 64 {
            let first = next.layers.keys().next().cloned().unwrap_or_default();
            next.layers.remove(&first);
        }
    } else if !value["fps"].is_null() {
        let fps = value["fps"]
            .as_u64()
            .filter(|n| (1..=30).contains(n))
            .ok_or("fps must be between 1 and 30")? as u8;
        *if offer == feed::Offer::No {
            &mut next.fps
        } else {
            &mut next.feed_fps
        } = fps;
    }
    if !value["layerFps"].is_null() {
        next.layer_fps = layer_rate(&value["layerFps"])?;
    }
    if !value["quality"].is_null() {
        next.quality = value["quality"]
            .as_u64()
            .filter(|q| *q <= 2)
            .ok_or("quality is 0, 1 or 2")? as u8;
    }
    let shown = preview_json(
        &next,
        offer,
        strain::step(chosen(engine).as_ref().map(|c| c.id.as_str())),
    );
    let old = engine.config().window.studio_view.clone();
    if old != next {
        // Only what the change touches closes: every page for a new kind of rendering, else the
        // one layer whose own setting changed.
        if (old.local_media, old.web_pages) != (next.local_media, next.web_pages) {
            render::clear();
        } else if let Some(layer) = value["layer"].as_str() {
            render::forget(layer);
        }
        engine.change(|c| c.window.studio_view = next);
    }
    Ok(json!({"preview": shown}))
}

/// Overlay layers get what the Stream page offers for them: their settings and live controls.
fn with_overlays(mut canvases: Vec<Value>, config: &crate::Config) -> Vec<Value> {
    fn walk(items: &mut Value, config: &crate::Config) {
        for item in items.as_array_mut().into_iter().flatten() {
            if item["name"]
                .as_str()
                .is_some_and(|n| config.window.studio_view.placeholders.contains_key(n))
            {
                item["placeholder"] = true.into();
            }
            if let Some(group) = item["overlay"]["name"].as_str().map(str::to_owned) {
                let file = item["overlay"]["file"].as_str().unwrap_or_default().to_owned();
                if let Some(info) = super::overlays::layer_info(config, &group, &file) {
                    item["overlay"]["id"] = info["id"].clone();
                    item["overlay"]["controls"] = info["controls"].clone();
                    item["overlay"]["quick"] = info["quick"].clone();
                }
            }
            walk(&mut item["children"], config);
        }
    }
    for canvas in &mut canvases {
        for scene in canvas["scenes"].as_array_mut().into_iter().flatten() {
            walk(&mut scene["items"], config);
        }
    }
    canvases
}

fn receipt_json(r: &masks::Receipt) -> Value {
    let live = r.state == "applied";
    json!({
        "id": r.id, "receiptId":r.id, "revision": r.revision, "connectionId": r.connection_id, "canvasId": r.canvas_id,
        "sceneId": oid("s", &[&r.scene]),
        "layerId": r.item.map(|i| oid("l", &[&r.scene, &i.to_string()])),
        "planId": r.plan_id, "state": r.state,
        "steps": r.done.iter().enumerate().map(|(i, request)| json!({"id": format!("w{i}"),
            "label": {"key": "cutout.step_done", "text": request}, "state": "done", "output": null,
            "vertical": null, "reason": null, "result": null, "actions": []})).collect::<Vec<_>>(),
        "actions": [
            action("cutout.undo", copy("btn.undo"), "rotate-ccw", (!live).then_some("cutout.nothing_to_undo")),
            action("cutout.remove", copy("cutout.remove"), "trash-2", (!live).then_some("cutout.nothing_to_undo")),
            action("cutout.reconcile", copy("studio.check_again"), "refresh-cw", None),
        ],
    })
}

// Commands

/// What a command acts on, found in the snapshot by its opaque id.
fn find_layer<'a>(items: &'a Value, parent: &str, id: &str) -> Option<(String, &'a Value)> {
    for item in items.as_array().into_iter().flatten() {
        let item_id = item["id"].as_i64().unwrap_or(0).to_string();
        if oid("l", &[parent, &item_id]) == id {
            return Some((parent.to_owned(), item));
        }
        let name = item["name"].as_str().unwrap_or_default();
        if let Some(found) = find_layer(&item["items"], name, id) {
            return Some(found);
        }
    }
    None
}

/// Requests naming a scene of another canvas say which canvas; inputs are shared, so the rest don't.
fn on_canvas(requests: &mut [(&'static str, Value)], uuid: &str) {
    for (_, data) in requests {
        if data.get("sceneName").is_some() {
            data["canvasUuid"] = uuid.into();
        }
    }
}

fn scene_name(snap: &Snap, id: &str) -> Option<String> {
    snap.scenes.iter().find(|n| oid("s", &[n]) == id).cloned()
}

fn num(v: &Value, key: &str) -> Result<f64, String> {
    v[key]
        .as_f64()
        .filter(|n| n.is_finite())
        .ok_or_else(|| crate::i18n::trf("studio.bad_value", &[("name", key)]))
}

fn flag(v: &Value, key: &str) -> Result<bool, String> {
    v[key]
        .as_bool()
        .ok_or_else(|| crate::i18n::trf("studio.bad_value", &[("name", key)]))
}

/// The box an item covers on the canvas, from its corners after rotation.
fn bbox(item: &Value) -> Option<(f64, f64, f64, f64)> {
    let corners = item["corners"].as_array()?;
    let xs: Vec<f64> = corners.iter().filter_map(|c| c[0].as_f64()).collect();
    let ys: Vec<f64> = corners.iter().filter_map(|c| c[1].as_f64()).collect();
    if xs.len() != 4 || ys.len() != 4 {
        return None;
    }
    let min = |v: &[f64]| v.iter().copied().fold(f64::INFINITY, f64::min);
    let max = |v: &[f64]| v.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    Some((min(&xs), min(&ys), max(&xs), max(&ys)))
}

/// The OBS requests a studio command becomes, after checking it against what OBS said. Pure: the
/// tests run it on made-up snapshots.
fn plan_command(snap: &Snap, action: &str, item_id: &str, value: &Value) -> Result<Vec<(&'static str, Value)>, String> {
    let edit = action.starts_with("layer.")
        || action.starts_with("mixer.")
        || action.starts_with("filter.")
        || action.starts_with("scene.");
    if edit {
        if let Some(rev) = value["revision"].as_u64() {
            if rev != snap.revision {
                return Err(tr("studio.changed").into());
            }
        }
    }
    let layer = || -> Result<(String, &Value), String> {
        let scene = snap.inspected.clone().unwrap_or_default();
        find_layer(&snap.layout["items"], &scene, item_id).ok_or_else(|| tr("studio.changed").to_owned())
    };
    let channel = || -> Result<&Channel, String> {
        snap.mixer
            .iter()
            .find(|c| oid("a", &[&c.name]) == item_id)
            .ok_or_else(|| tr("studio.changed").to_owned())
    };
    let one = |kind: &'static str, data: Value| Ok(vec![(kind, data)]);
    match action {
        "scene.remove" | "scene.rename" => {
            let name = scene_name(snap, item_id).ok_or(tr("studio.changed"))?;
            if action == "scene.remove" {
                if !removable(snap, &name) {
                    return Err(tr("studio.scene_in_use").into());
                }
                require_confirmation(value)?;
                one("RemoveScene", json!({"sceneName":name}))
            } else {
                let next = create::name(value)?;
                if snap.scenes.iter().any(|s| s == next) || snap.inputs.iter().any(|(n, _)| n == next) {
                    return Err(tr("studio.name_taken").into());
                }
                one("SetSceneName", json!({"sceneName":name,"newSceneName":next}))
            }
        }
        "layer.remove" | "layer.duplicate" => {
            let (scene, item) = layer()?;
            let data = json!({"sceneName":scene,"sceneItemId":item["id"]});
            if action == "layer.remove" {
                if item["locked"] == true {
                    return Err(tr("studio.locked").into());
                }
                require_confirmation(value)?;
                one("RemoveSceneItem", data)
            } else {
                one("DuplicateSceneItem", data)
            }
        }
        "layer.rename" | "layer.edit" => {
            let (_, item) = layer()?;
            if matches!(item["category"].as_str(), Some("scene" | "group")) {
                return Err(tr("studio.invalid_source").into());
            }
            if action == "layer.rename" {
                let name = create::name(value)?;
                if snap.scenes.iter().any(|s| s == name) || snap.inputs.iter().any(|(n, _)| n == name) {
                    return Err(tr("studio.name_taken").into());
                }
                one("SetInputName", json!({"inputName":item["name"],"newInputName":name}))
            } else {
                one("SetInputSettings", create::edit(item, value)?)
            }
        }
        "scene.create" => {
            let name = create::name(value)?;
            if snap.scenes.iter().any(|n| n == name) || snap.inputs.iter().any(|(n, _)| n == name) {
                return Err(tr("studio.name_taken").into());
            }
            one("CreateScene", json!({"sceneName":name}))
        }
        "layer.create" => {
            let (kind, data) = create::input(snap, value)?;
            one(kind, data)
        }
        "scene.activate" => {
            let name = scene_name(snap, item_id).ok_or_else(|| tr("studio.changed").to_owned())?;
            if snap.canvas_uuid.is_some() {
                // Aitum Vertical owns which vertical scene is shown.
                return one(
                    "CallVendorRequest",
                    json!({"vendorName":"aitum-vertical-canvas","requestType":"switch_scene","requestData":{"scene":name}}),
                );
            }
            match value["target"].as_str().unwrap_or("program") {
                "program" => one("SetCurrentProgramScene", json!({"sceneName": name})),
                "preview" if snap.studio_mode == Some(true) => {
                    one("SetCurrentPreviewScene", json!({"sceneName": name}))
                }
                "preview" => Err(tr("studio.mode_off").into()),
                _ => Err(crate::i18n::trf("studio.bad_value", &[("name", "target")])),
            }
        }
        "studio.mode" => one(
            "SetStudioModeEnabled",
            json!({"studioModeEnabled": flag(value, "enabled")?}),
        ),
        "studio.transition" => {
            if snap.studio_mode != Some(true) {
                return Err(tr("studio.mode_off").into());
            }
            if snap.transitioning == Some(true) || snap.pending.iter().any(|p| p == "studio.transition") {
                return Err(tr("studio.pending").into());
            }
            if snap.preview.is_none() {
                return Err(tr("studio.no_preview").into());
            }
            one("TriggerStudioModeTransition", json!({}))
        }
        "studio.chooseTransition" => {
            let (name, _) = snap
                .transitions
                .iter()
                .find(|(n, _)| oid("t", &[n]) == item_id)
                .ok_or_else(|| tr("studio.changed").to_owned())?;
            one("SetCurrentSceneTransition", json!({"transitionName": name}))
        }
        "studio.record" => {
            let on = flag(value, "enabled")?;
            match (on, snap.record) {
                (true, "stopped") => one("StartRecord", json!({})),
                (false, "recording" | "paused") => one("StopRecord", json!({})),
                (_, "unknown") => Err(tr("studio.unknown_state").into()),
                _ => Err(tr("studio.already").into()),
            }
        }
        "studio.pause" => {
            let on = flag(value, "enabled")?;
            match (on, snap.record) {
                (true, "recording") => one("PauseRecord", json!({})),
                (false, "paused") => one("ResumeRecord", json!({})),
                (_, "recording" | "paused") => Err(tr("studio.already").into()),
                _ => Err(tr("studio.not_recording").into()),
            }
        }
        "studio.replay" => {
            let on = flag(value, "enabled")?;
            if snap.replay != Some(!on) {
                return Err(tr("studio.unknown_state").into());
            }
            one(if on { "StartReplayBuffer" } else { "StopReplayBuffer" }, json!({}))
        }
        "studio.saveReplay" => {
            // Saving never starts the buffer.
            if snap.replay != Some(true) {
                return Err(tr("studio.replay_off").into());
            }
            if snap.pending.iter().any(|p| p == "studio.saveReplay") {
                return Err(tr("studio.pending").into());
            }
            one("SaveReplayBuffer", json!({}))
        }
        "studio.virtualCam" => {
            let on = flag(value, "enabled")?;
            match (on, snap.virtual_cam) {
                (true, Some(false)) => one("StartVirtualCam", json!({})),
                (false, Some(true)) => one("StopVirtualCam", json!({})),
                (_, None) => Err(tr("studio.unknown_state").into()),
                _ => Err(tr("studio.already").into()),
            }
        }
        "layer.refresh" => {
            let (_, item) = layer()?;
            if !matches!(item["category"].as_str(), Some("browser" | "overlay")) {
                return Err(tr("studio.changed").into());
            }
            one(
                "PressInputPropertiesButton",
                json!({"inputName": item["name"], "propertyName": "refreshnocache"}),
            )
        }
        "layer.media" => {
            let (_, item) = layer()?;
            if item["category"] != "media" {
                return Err(tr("studio.changed").into());
            }
            let wire = match value["op"].as_str() {
                Some("play") => "OBS_WEBSOCKET_MEDIA_INPUT_ACTION_PLAY",
                Some("pause") => "OBS_WEBSOCKET_MEDIA_INPUT_ACTION_PAUSE",
                Some("restart") => "OBS_WEBSOCKET_MEDIA_INPUT_ACTION_RESTART",
                Some("stop") => "OBS_WEBSOCKET_MEDIA_INPUT_ACTION_STOP",
                _ => return Err(crate::i18n::trf("studio.bad_value", &[("name", "op")])),
            };
            one(
                "TriggerMediaInputAction",
                json!({"inputName": item["name"], "mediaAction": wire}),
            )
        }
        "layer.visible" | "layer.lock" => {
            let (scene, item) = layer()?;
            let id = item["id"].as_i64().unwrap_or(0);
            let on = flag(value, "enabled")?;
            if action == "layer.visible" {
                one(
                    "SetSceneItemEnabled",
                    json!({"sceneName": scene, "sceneItemId": id, "sceneItemEnabled": on}),
                )
            } else {
                one(
                    "SetSceneItemLocked",
                    json!({"sceneName": scene, "sceneItemId": id, "sceneItemLocked": on}),
                )
            }
        }
        "layer.reorder" | "layer.up" | "layer.down" => {
            let (scene, item) = layer()?;
            let siblings = if scene == snap.inspected.clone().unwrap_or_default() {
                snap.layout["items"].as_array().cloned().unwrap_or_default()
            } else {
                find_group(&snap.layout["items"], &scene)
            };
            let id = item["id"].as_i64().unwrap_or(0);
            let bottom_first = siblings.iter().position(|s| s["id"].as_i64() == Some(id)).unwrap_or(0) as i64;
            let last = siblings.len().saturating_sub(1) as i64;
            // The window counts from the top; OBS from the bottom.
            let to = match action {
                "layer.up" => bottom_first + 1,
                "layer.down" => bottom_first - 1,
                _ => {
                    last - value["index"]
                        .as_i64()
                        .ok_or_else(|| crate::i18n::trf("studio.bad_value", &[("name", "index")]))?
                }
            };
            if !(0..=last).contains(&to) || to == bottom_first {
                return Err(tr("studio.already").into());
            }
            one(
                "SetSceneItemIndex",
                json!({"sceneName": scene, "sceneItemId": id, "sceneItemIndex": to}),
            )
        }
        "layer.transform" | "layer.fit" | "layer.center" => {
            let (scene, item) = layer()?;
            if item["locked"] == true {
                return Err(tr("studio.locked").into());
            }
            let id = item["id"].as_i64().unwrap_or(0);
            let t = &item["transform"];
            let op = match action {
                "layer.fit" => "fit",
                "layer.center" => "center",
                _ => value["op"].as_str().unwrap_or_default(),
            };
            let (bw, bh) = snap
                .base
                .map(|b| (f64::from(b.width), f64::from(b.height)))
                .ok_or_else(|| tr("studio.no_size").to_owned())?;
            let pos = (
                t["positionX"].as_f64().unwrap_or(0.0),
                t["positionY"].as_f64().unwrap_or(0.0),
            );
            let mut patch = Map::new();
            match op {
                "move" => {
                    patch.insert("positionX".into(), (pos.0 + num(value, "dx")?).into());
                    patch.insert("positionY".into(), (pos.1 + num(value, "dy")?).into());
                }
                "center" => {
                    let (x0, y0, x1, y1) = bbox(item).ok_or_else(|| tr("studio.no_size").to_owned())?;
                    patch.insert("positionX".into(), (pos.0 + (bw - (x1 - x0)) / 2.0 - x0).into());
                    patch.insert("positionY".into(), (pos.1 + (bh - (y1 - y0)) / 2.0 - y0).into());
                }
                "flipX" | "flipY" => {
                    let axis = if op == "flipX" { "scaleX" } else { "scaleY" };
                    patch.insert(axis.into(), (-t[axis].as_f64().unwrap_or(1.)).into());
                }
                "reset" | "stretch" => {
                    let w = item["sourceWidth"].as_f64().unwrap_or_default();
                    let h = item["sourceHeight"].as_f64().unwrap_or_default();
                    if w <= 0. || h <= 0. {
                        return Err(tr("studio.no_size").into());
                    }
                    let (sx, sy) = if op == "stretch" { (bw / w, bh / h) } else { (1., 1.) };
                    patch = serde_json::from_value(json!({"positionX":0,"positionY":0,"alignment":5,
                        "rotation":0,"scaleX":sx,"scaleY":sy,"boundsType":"OBS_BOUNDS_NONE",
                        "cropTop":0,"cropLeft":0,"cropRight":0,"cropBottom":0}))
                    .unwrap();
                }
                "fit" => {
                    if t["boundsType"].as_str().is_some_and(|b| b != "OBS_BOUNDS_NONE") {
                        return Err(tr("studio.bounded").into());
                    }
                    let sw = t["sourceWidth"].as_f64().unwrap_or(0.0)
                        - t["cropLeft"].as_f64().unwrap_or(0.0)
                        - t["cropRight"].as_f64().unwrap_or(0.0);
                    let sh = t["sourceHeight"].as_f64().unwrap_or(0.0)
                        - t["cropTop"].as_f64().unwrap_or(0.0)
                        - t["cropBottom"].as_f64().unwrap_or(0.0);
                    if sw <= 0.0 || sh <= 0.0 {
                        return Err(tr("studio.no_size").into());
                    }
                    let (sin, cos) = t["rotation"].as_f64().unwrap_or(0.0).to_radians().sin_cos();
                    let (rw, rh) = (sw * cos.abs() + sh * sin.abs(), sw * sin.abs() + sh * cos.abs());
                    let s = (bw / rw).min(bh / rh);
                    let sign = |k: &str| if t[k].as_f64().unwrap_or(1.0) < 0.0 { -1.0 } else { 1.0 };
                    // Where the scaled box's centre must go, through the item's own anchor.
                    let (x0, y0, x1, y1) = bbox(item).ok_or_else(|| tr("studio.no_size").to_owned())?;
                    let old = (t["scaleX"].as_f64().unwrap_or(1.0).abs()).max(1e-9);
                    let k = s / old;
                    let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
                    let (nx, ny) = (pos.0 + (cx - pos.0) * k, pos.1 + (cy - pos.1) * k);
                    patch.insert("scaleX".into(), (s * sign("scaleX")).into());
                    patch.insert("scaleY".into(), (s * sign("scaleY")).into());
                    patch.insert("positionX".into(), (pos.0 + bw / 2.0 - nx).into());
                    patch.insert("positionY".into(), (pos.1 + bh / 2.0 - ny).into());
                }
                "patch" => {
                    let fields = value["patch"]
                        .as_object()
                        .ok_or_else(|| crate::i18n::trf("studio.bad_value", &[("name", "patch")]))?;
                    for (k, v) in fields {
                        let allowed = [
                            "positionX",
                            "positionY",
                            "scaleX",
                            "scaleY",
                            "rotation",
                            "cropLeft",
                            "cropTop",
                            "cropRight",
                            "cropBottom",
                            "boundsWidth",
                            "boundsHeight",
                        ];
                        if !allowed.contains(&k.as_str()) {
                            return Err(crate::i18n::trf("studio.bad_value", &[("name", k)]));
                        }
                        let n = v
                            .as_f64()
                            .filter(|n| n.is_finite())
                            .ok_or_else(|| crate::i18n::trf("studio.bad_value", &[("name", k)]))?;
                        if k.starts_with("crop") && (n < 0.0 || n.fract() != 0.0) {
                            return Err(crate::i18n::trf("studio.bad_value", &[("name", k)]));
                        }
                        if k.starts_with("bounds") && n <= 0.0 || k.starts_with("scale") && n == 0.0 {
                            return Err(crate::i18n::trf("studio.bad_value", &[("name", k)]));
                        }
                        patch.insert(k.clone(), v.clone());
                    }
                    for (first, last, axis) in [
                        ("cropLeft", "cropRight", "sourceWidth"),
                        ("cropTop", "cropBottom", "sourceHeight"),
                    ] {
                        let crop = |k: &str| patch.get(k).unwrap_or(&t[k]).as_f64().unwrap_or(0.);
                        if (patch.contains_key(first) || patch.contains_key(last))
                            && crop(first) + crop(last) >= item[axis].as_f64().unwrap_or_default()
                        {
                            return Err(crate::i18n::trf("studio.bad_value", &[("name", first)]));
                        }
                    }
                    if patch.is_empty() {
                        return Err(tr("studio.already").into());
                    }
                }
                _ => return Err(crate::i18n::trf("studio.bad_value", &[("name", "op")])),
            }
            one(
                "SetSceneItemTransform",
                json!({"sceneName": scene, "sceneItemId": id, "sceneItemTransform": patch}),
            )
        }
        "mixer.mute" => {
            let c = channel()?;
            one(
                "SetInputMute",
                json!({"inputName": c.name, "inputMuted": flag(value, "muted")?}),
            )
        }
        "mixer.volume" => {
            let c = channel()?;
            let db = num(value, "volumeDb")?;
            if !(-100.0..=26.0).contains(&db) {
                return Err(crate::i18n::trf("studio.bad_value", &[("name", "volumeDb")]));
            }
            one(
                "SetInputVolume",
                json!({"inputName": c.name, "inputVolumeDb": (db * 10.0).round() / 10.0}),
            )
        }
        "mixer.monitor" => {
            let c = channel()?;
            let wire = value["monitor"]
                .as_str()
                .and_then(monitor_wire)
                .ok_or_else(|| crate::i18n::trf("studio.bad_value", &[("name", "monitor")]))?;
            one(
                "SetInputAudioMonitorType",
                json!({"inputName": c.name, "monitorType": wire}),
            )
        }
        "filter.create" => {
            let (_, item) = layer()?;
            one("CreateSourceFilter", create::filter(item, value)?)
        }
        "filter.enabled" | "filter.remove" => {
            // A filter of a mixer input, or of a layer's source: either way it changes that source
            // everywhere it is used.
            let found = snap
                .mixer
                .iter()
                .flat_map(|c| c.filters.iter().map(move |f| (c.name.clone(), f.0.clone())))
                .chain(filters_in(&snap.layout["items"]))
                .find(|(source, filter)| oid("f", &[source, filter]) == item_id);
            let (source, filter) = found.ok_or_else(|| tr("studio.changed").to_owned())?;
            if action == "filter.remove" {
                require_confirmation(value)?;
                if value["sourceId"] != oid("i", &[&source]) {
                    return Err(tr("studio.changed").into());
                }
                return one("RemoveSourceFilter", json!({"sourceName":source,"filterName":filter}));
            }
            let on = flag(value, "enabled")?;
            one(
                "SetSourceFilterEnabled",
                json!({"sourceName": source, "filterName": filter, "filterEnabled": on}),
            )
        }
        _ => Err(tr("stream.use_form").into()),
    }
}

fn find_group(items: &Value, name: &str) -> Vec<Value> {
    for item in items.as_array().into_iter().flatten() {
        if item["name"] == name && item["items"].is_array() {
            return item["items"].as_array().cloned().unwrap_or_default();
        }
        let inner = find_group(&item["items"], name);
        if !inner.is_empty() {
            return inner;
        }
    }
    Vec::new()
}

fn filters_in(items: &Value) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for item in items.as_array().into_iter().flatten() {
        let source = item["name"].as_str().unwrap_or_default();
        for f in item["filters"].as_array().into_iter().flatten() {
            out.push((source.to_owned(), f["name"].as_str().unwrap_or_default().to_owned()));
        }
        out.extend(filters_in(&item["items"]));
    }
    out
}

/// Whether this action is the studio's (the Stream page routes it here).
pub fn handles(action: &str) -> bool {
    [
        "studio.",
        "scene.",
        "layer.",
        "mixer.",
        "filter.",
        "doctor.",
        "cutout.",
        "transition.",
        "lighter.",
    ]
    .iter()
    .any(|p| action.starts_with(p))
}

thread_local! {
    /// Side effects already done, by caller and request id: the same request again gets the same
    /// answer; the same id with other arguments is refused. Bounded.
    static IN_FLIGHT: RefCell<std::collections::HashSet<String>> = RefCell::default();
    static DONE: RefCell<Vec<Completed>> = const { RefCell::new(Vec::new()) };
}

type Completed = (String, String, Result<Value, String>);

fn side_effect(action: &str) -> bool {
    !matches!(
        action,
        "studio.ask_ai"
            | "studio.refresh"
            | "studio.profile"
            | "scene.inspect"
            | "layer.select"
            | "doctor.module"
            | "doctor.check"
            | "studio.pick"
            | "studio.preview"
            | "cutout.reconcile"
            | "transition.list"
            | "transition.preview"
            | "lighter.list"
            | "lighter.check"
            | "lighter.stop"
    )
}

/// Runs a studio action and waits for OBS: `scope` is `connectionId` and `generation` in `value`
/// for both clients. Stale generations are refused.
pub async fn run(
    engine: &Rc<Engine>,
    action: &str,
    item_id: &str,
    value: &Value,
    origin: &str,
) -> Result<Value, String> {
    let filled;
    let value = if origin == "window" {
        value
    } else {
        filled = inspecting(engine, action, filled_in(engine, value), origin).await?;
        &filled
    };
    let request_id = value["requestId"].as_str().unwrap_or_default().to_owned();
    let is_write = side_effect(action);
    if is_write && (request_id.is_empty() || request_id.len() > 128) {
        return Err(crate::i18n::trf("studio.bad_value", &[("name", "requestId")]));
    }
    let fingerprint = if is_write {
        let fp = json!([action, item_id, value]).to_string();
        let key = format!("{origin}\u{1f}{request_id}");
        let seen = DONE.with_borrow(|d| {
            d.iter()
                .find(|(k, _, _)| *k == key)
                .map(|(_, f, r)| (f.clone(), r.clone()))
        });
        if let Some((f, result)) = seen {
            return if f == fp {
                result
            } else {
                Err(tr("studio.request_reused").into())
            };
        }
        fp
    } else {
        String::new()
    };
    let key = if is_write {
        let k = format!("{origin}/{request_id}");
        if !IN_FLIGHT.with_borrow_mut(|set| set.insert(k.clone())) {
            return Err(tr("studio.pending").into());
        }
        k
    } else {
        String::new()
    };
    let result = run_inner(engine, action, item_id, value, origin).await;
    if is_write {
        IN_FLIGHT.with_borrow_mut(|set| set.remove(&key));
        if !request_id.is_empty() {
            DONE.with_borrow_mut(|d| {
                d.push((format!("{origin}\u{1f}{request_id}"), fingerprint, result.clone()));
                if d.len() > 64 {
                    let _ = d.remove(0);
                }
            });
        }
    }
    result
}

/// An assistant's request with the window's bookkeeping it left out filled in from the studio as
/// it is now: the connection, its generation and revision, and a request id of its own. What it
/// did give is kept, so an old reading is still refused (and says the new numbers).
fn filled_in(engine: &Engine, value: &Value) -> Value {
    let mut value = if value.is_object() { value.clone() } else { json!({}) };
    if value["connectionId"].as_str().is_none_or(str::is_empty) {
        if let Some(conn) = chosen(engine) {
            value["connectionId"] = conn.id.into();
        }
    }
    let conn = value["connectionId"].as_str().unwrap_or_default().to_owned();
    if !value["generation"].is_u64() && !conn.is_empty() {
        value["generation"] = generation(&conn).into();
    }
    if !value["revision"].is_u64() {
        if let Some(revision) = SNAP.with_borrow(|all| all.get(&conn).map(|snap| snap.revision)) {
            value["revision"] = revision.into();
        }
    }
    if value["requestId"].as_str().is_none_or(str::is_empty) {
        value["requestId"] = format!("auto-{:016x}", crate::math::secure_u64()).into();
    }
    value
}

/// A layer change an assistant aims at a scene the studio isn't looking at: that scene is inspected
/// first (as the window does when it is clicked), then the change goes on with the new reading.
async fn inspecting(engine: &Rc<Engine>, action: &str, value: Value, origin: &str) -> Result<Value, String> {
    if action == "layer.create" && value["sceneId"].as_str().is_none_or(str::is_empty) {
        // With no scene said and none looked at, there is nowhere to put it: say so, not "it changed".
        let conn = value["connectionId"].as_str().unwrap_or_default();
        let canvas = value["canvasId"].as_str().unwrap_or("main");
        let looking = SNAP.with_borrow(|all| {
            all.get(conn)
                .and_then(|s| target_canvas(s, canvas).ok())
                .is_some_and(|t| t.inspected.is_some())
        });
        if !looking {
            return Err(tr("studio.layer_needs_scene").into());
        }
    }
    let Some(scene) = value["sceneId"]
        .as_str()
        .filter(|_| action.starts_with("layer.") && action != "layer.select")
        .map(str::to_owned)
    else {
        return Ok(value);
    };
    let canvas = value["canvasId"].as_str().unwrap_or("main").to_owned();
    let conn = value["connectionId"].as_str().unwrap_or_default().to_owned();
    let looking = SNAP.with_borrow(|all| {
        let target = target_canvas(all.get(&conn)?, &canvas).ok()?;
        target.inspected.as_ref().map(|name| oid("s", &[name]))
    });
    if looking.as_deref() == Some(&*scene) {
        return Ok(value);
    }
    Box::pin(run_inner(engine, "scene.inspect", &scene, &value, origin)).await?;
    let mut value = value;
    if let Some((generation, revision)) = SNAP.with_borrow(|all| all.get(&conn).map(|s| (s.generation, s.revision))) {
        value["generation"] = generation.into();
        value["revision"] = revision.into();
    }
    Ok(value)
}

fn scope(engine: &Engine, value: &Value) -> Result<String, String> {
    let conn = match value["connectionId"].as_str().filter(|c| !c.is_empty()) {
        Some(c) => c.to_owned(),
        None => chosen(engine)
            .map(|c| c.id)
            .ok_or_else(|| tr("studio.offline").to_owned())?,
    };
    if let Some(g) = value["generation"].as_u64() {
        if g != generation(&conn) {
            return Err(tr("studio.changed").into());
        }
    }
    connected(engine, &conn)?;
    Ok(conn)
}

/// Only categorical and numeric fields go into the draft. Even user-chosen
/// scene, source, filter and plugin version strings can contain credentials.
fn studio_brief(snap: Option<&Snap>, item_id: &str, plugins: &[Value]) -> Value {
    fn walk(items: &Value, parent: &str, selected: &str, brief: &mut Vec<Value>) {
        for item in items.as_array().into_iter().flatten().take(128) {
            if brief.len() >= 128 {
                break;
            }
            let category = super::obs_layout::category(
                item["kind"].as_str().unwrap_or_default(),
                "",
                item["category"] == "group",
            );
            let id = oid("l", &[parent, &item["id"].as_i64().unwrap_or_default().to_string()]);
            let mut placement = Map::new();
            for k in [
                "positionX",
                "positionY",
                "scaleX",
                "scaleY",
                "rotation",
                "cropLeft",
                "cropRight",
                "cropTop",
                "cropBottom",
                "sourceWidth",
                "sourceHeight",
            ] {
                if let Some(n) = item["transform"][k].as_f64() {
                    placement.insert(k.into(), n.into());
                }
            }
            brief.push(
                json!({"layerId":id, "selected":id==selected,
                "enabledFilters":item["filters"].as_array().map_or(0, |fs|fs.iter().filter(|f|f["enabled"]!=false).count()),
                "category":if item["category"]=="overlay" {"overlay"}else{category},
                "visible":item["visible"]==true,"locked":item["locked"]==true,"transform":placement}),
            );
            walk(
                &item["items"],
                item["name"].as_str().unwrap_or_default(),
                selected,
                brief,
            );
        }
    }
    let mut layers = Vec::new();
    if let Some(s) = snap {
        walk(
            &s.layout["items"],
            s.inspected.as_deref().unwrap_or_default(),
            item_id,
            &mut layers,
        );
    }
    let doctor: Vec<_> = plugins
        .iter()
        .map(|p| json!({"id":p["id"],"state":p["state"]}))
        .collect();
    json!({"canvas":snap.and_then(|s|s.base),"layers":layers,"doctor":doctor,
        "canvasId":snap.map(|s|&s.canvas_id),
        "inspectingProgram":snap.is_some_and(|s|s.inspected.is_some() && s.inspected==s.program),
        "sceneCount":snap.map_or(0,|s|s.scenes.len())})
}

fn ask_studio(engine: &Rc<Engine>, item: &str, value: &Value) -> Result<Value, String> {
    let conn = selected_connection(engine);
    let plugins = plugins_json(conn.as_deref(), conn.is_some());
    let brief = SNAP.with_borrow(|all| {
        let root = conn.as_ref().and_then(|c| all.get(c));
        let snap = root.and_then(|s| target_canvas(s, value["canvasId"].as_str().unwrap_or("main")).ok());
        let mut brief = studio_brief(snap, item, &plugins);
        brief["layoutChecks"]=json!(["Keep the face and game HUD clear of chat and alert animations.","Use a separate source for each independently controlled element. Reuse inputs across canvases.","Use source clones and editable masks for live HUD details. Check each aspect ratio with long names and busy backgrounds.","Inspect scenes off air first. Ask before switching program or changing a shared source."]);
        brief["canvases"] = root
            .into_iter()
            .flat_map(|s| std::iter::once(s).chain(s.portrait.as_deref()))
            .map(|s| {
                let view=studio_brief(Some(s),"",&[]);
                json!({"id":s.canvas_id,"size":s.base,"inspectingProgram":view["inspectingProgram"],"layers":view["layers"]})
            })
            .collect::<Vec<_>>()
            .into();
        brief
    });
    super::ai_assistant::open_with_context(
        engine,
        tr(if item.is_empty() {
            "studio.prompt"
        } else {
            "studio.prompt_layer"
        }),
        brief,
    )
}

async fn run_inner(
    engine: &Rc<Engine>,
    action: &str,
    item_id: &str,
    value: &Value,
    origin: &str,
) -> Result<Value, String> {
    match action {
        "studio.ask_ai" => return ask_studio(engine, item_id, value),
        "studio.pick" => {
            // A view choice: which connection, scene and layer the window shows. Nothing goes to OBS.
            PICK.with_borrow_mut(|p| {
                if let Some(c) = value["connectionId"].as_str() {
                    if p.connection.as_deref() != Some(c) {
                        p.scene = None;
                        p.portrait = None;
                        p.layer = None;
                    }
                    p.connection = Some(c.into());
                }
                if let Some(l) = value["layerId"].as_str() {
                    p.layer = (!l.is_empty()).then(|| l.to_owned());
                }
            });
            crate::host::changed();
            return Ok(json!({"picked": true}));
        }
        "doctor.module" => return module::setup(engine, value, module::Setup::Check).await,
        "doctor.install" => return module::setup(engine, value, module::Setup::Install).await,
        "doctor.open" => return doctor_open(item_id, value["page"].as_str().unwrap_or("official")),
        "studio.preview" => return set_preview(engine, value),
        "transition.preview" => return Box::pin(transitions::preview(engine, item_id, value)).await,
        _ => {}
    }
    let conn = scope(engine, value)?;
    match action {
        // A test of the Streamerz overlay this layer shows: OBS reloads it first when it isn't open.
        "layer.control" => {
            let group = SNAP
                .with_borrow(|all| {
                    let snap = all.get(&conn)?;
                    let target = target_canvas(snap, value["canvasId"].as_str().unwrap_or("main")).ok()?;
                    let scene = target.inspected.as_ref()?;
                    if snap.stale
                        || value["revision"] != snap.revision
                        || value["generation"] != snap.generation
                        || value["sceneId"] != oid("s", &[scene])
                    {
                        return None;
                    }
                    let (_, item) = find_layer(&target.layout["items"], scene, item_id)?;
                    item["overlay"]["name"].as_str().map(str::to_owned)
                })
                .ok_or(tr("studio.changed"))?;
            let name = value["control"].as_str().ok_or(tr("studio.changed"))?;
            engine.overlay_control_set(&group, name, &value["value"], origin, false)?;
            return Ok(json!({"accepted":true}));
        }
        "layer.test_overlay" => {
            let group = SNAP.with_borrow(|all| {
                let snap = all.get(&conn)?;
                let target = target_canvas(snap, value["canvasId"].as_str().unwrap_or("main")).ok()?;
                let scene = target.inspected.clone()?;
                let (_, item) = find_layer(&target.layout["items"], &scene, item_id)?;
                item["overlay"]["name"].as_str().map(str::to_owned)
            });
            let group = group.ok_or_else(|| tr("studio.changed").to_owned())?;
            return super::overlays::test_opening(engine, &group).await;
        }
        "studio.refresh" => {
            transitions::forget(&conn);
            SNAP.with_borrow_mut(|s| {
                if let Some(s) = s.get_mut(&conn) {
                    s.stale = true;
                }
            });
            refresh(engine).await;
            crate::host::changed();
            return Ok(json!({"refreshed": true}));
        }
        "doctor.check" => {
            check_plugins(engine, &conn).await?;
            return Ok(json!({"plugins": plugins_json(Some(&conn), true)}));
        }
        "studio.profile" => return profiler::sample(engine, &conn).await,
        "scene.link" => return links::set(engine, &conn, item_id, value).await,
        _ if action.starts_with("transition.") => {
            return Box::pin(transitions::run(engine, &conn, action, item_id, value)).await
        }
        _ if action.starts_with("lighter.") => {
            return Box::pin(lighter::run(engine, &conn, action, value, origin)).await
        }
        "studio.build" => return Box::pin(build::build(engine, &conn, value, origin)).await,
        "scene.inspect" => {
            let canvas = value["canvasId"].as_str().unwrap_or("main");
            let name = SNAP
                .with_borrow(|all| scene_name(target_canvas(all.get(&conn)?, canvas).ok()?, item_id))
                .ok_or_else(|| tr("studio.changed").to_owned())?;
            PICK.with_borrow_mut(|p| p.inspect(canvas, name));
            refresh(engine).await;
            crate::host::changed();
            return Ok(json!({"inspected": item_id}));
        }
        "layer.select" => {
            PICK.with_borrow_mut(|p| p.layer = Some(item_id.to_owned()));
            crate::host::changed();
            return Ok(json!({"selected": item_id}));
        }
        _ => {}
    }
    if action.starts_with("cutout.") {
        return cutout(engine, &conn, action, item_id, value, origin).await;
    }
    let mut prepared;
    let value = if matches!(action, "layer.create" | "layer.edit")
        && matches!(value["kind"].as_str(), Some("overlay" | "image" | "video" | "html"))
    {
        if !connections(engine).iter().any(|c| c.id == conn && c.local) {
            return Err(tr("studio.invalid_source").into());
        }
        prepared = value.clone();
        if value["kind"] == "overlay" {
            let c = engine.config();
            let pages = crate::overlays::list(&c);
            let (g, f) = pages
                .iter()
                .find(|(g, f)| value["group"] == *g && value["file"] == *f)
                .cloned()
                .ok_or_else(|| {
                    // Name the pages that group has, so a wrong file name is fixed in one go.
                    let have: Vec<&str> = pages
                        .iter()
                        .filter(|(g, _)| value["group"] == *g)
                        .map(|(_, f)| f.as_str())
                        .collect();
                    match have.is_empty() {
                        true => tr("studio.changed").to_owned(),
                        false => trf("studio.overlay_pages", &[("pages", &have.join(", "))]),
                    }
                })?;
            if !c.http.auto_start {
                return Err(tr("overlays.server_off").into());
            }
            prepared["obsOverlay"] = create::overlay(&c, &g, &f, value)?;
        }
        &prepared
    } else {
        value
    };
    let (requests, activated) = SNAP.with_borrow(|all| -> Result<_, String> {
        let snap = all.get(&conn).ok_or_else(|| tr("studio.changed").to_owned())?;
        if value["generation"].as_u64() != Some(snap.generation)
            || value["connectionId"] != conn
            || snap.stale
            || snap.pending.iter().any(|p| p == action)
        {
            if origin != "window" {
                return Err(trf(
                    "studio.changed_now",
                    &[
                        ("generation", &snap.generation.to_string()),
                        ("revision", &snap.revision.to_string()),
                    ],
                ));
            }
            return Err(tr("studio.changed").into());
        }
        // Absolute gestures may run ahead of the window receiving their own volume/transform echoes,
        // and so may arrow-key moves (added to where the layer is now). Never rebase across a
        // structural change.
        let mut rebased;
        // A new scene can't overwrite anything, whoever asks and however old their reading is.
        let value = if action == "scene.create" && value["revision"].as_u64() != Some(snap.revision)
            || origin == "window"
                && (matches!(action, "layer.create" | "scene.create")
                    || value["intermediate"].is_boolean()
                        && (action == "mixer.volume"
                            || action == "layer.transform" && matches!(value["op"].as_str(), Some("patch" | "move"))))
                && value["revision"]
                    .as_u64()
                    .is_some_and(|r| (snap.edit_floor..snap.revision).contains(&r))
        {
            rebased = value.clone();
            rebased["revision"] = snap.revision.into();
            &rebased
        } else {
            value
        };
        let target = target_canvas(snap, value["canvasId"].as_str().unwrap_or("main"))?;
        if (action.starts_with("layer.")
            || action.starts_with("scene.")
            || action.starts_with("mixer.")
            || action.starts_with("filter."))
            && value["revision"].as_u64() != Some(snap.revision)
        {
            // An assistant has no picture to review: it reads the studio again and retries.
            if origin != "window" {
                return Err(trf(
                    "studio.changed_now",
                    &[
                        ("generation", &snap.generation.to_string()),
                        ("revision", &snap.revision.to_string()),
                    ],
                ));
            }
            return Err(tr("studio.changed").into());
        }
        if (action.starts_with("layer.") || matches!(action, "filter.create" | "filter.remove"))
            && target
                .inspected
                .as_deref()
                .is_none_or(|n| value["sceneId"] != oid("s", &[n]))
        {
            return Err(tr("studio.changed").into());
        }
        if action == "studio.transition"
            && (snap
                .preview
                .as_deref()
                .is_none_or(|n| value["previewId"] != oid("s", &[n]))
                || snap
                    .transition
                    .as_deref()
                    .is_none_or(|n| value["transitionId"] != oid("t", &[n])))
        {
            return Err(tr("studio.changed").into());
        }
        if target.canvas_id != "main"
            && !action.starts_with("layer.")
            && !matches!(
                action,
                "filter.enabled"
                    | "filter.create"
                    | "filter.remove"
                    | "scene.activate"
                    | "scene.create"
                    | "scene.remove"
                    | "scene.rename"
            )
        {
            return Err(tr("studio.canvas_limited").into());
        }
        let mut requests = plan_command(target, action, item_id, value)?;
        if let Some(uuid) = &target.canvas_uuid {
            on_canvas(&mut requests, uuid);
        }
        if snap
            .requests
            .as_ref()
            .is_some_and(|list| requests.iter().any(|(kind, _)| !list.iter().any(|r| r == kind)))
        {
            return Err(tr("studio.failed").into());
        }
        Ok((
            requests,
            if action == "scene.activate" {
                scene_name(target, item_id)
            } else {
                None
            },
        ))
    })?;
    let port = connected(engine, &conn)?;
    let pending = matches!(
        action,
        "studio.record" | "studio.pause" | "studio.saveReplay" | "studio.virtualCam" | "studio.transition"
    );
    if pending {
        SNAP.with_borrow_mut(|s| {
            if let Some(s) = s.get_mut(&conn) {
                s.pending.push(action.to_owned());
            }
        });
        crate::host::changed();
    }
    // On release read only the edited layer. OBS does not include high-volume
    // transform events in its ordinary subscriptions.
    let edited = (action == "layer.transform" && origin == "window" && value["intermediate"] != true)
        .then(|| {
            requests.first().map(|(_, data)| {
                let mut ask = json!({"sceneName":data["sceneName"],"sceneItemId":data["sceneItemId"]});
                if data["canvasUuid"].is_string() {
                    ask["canvasUuid"] = data["canvasUuid"].clone();
                }
                ask
            })
        })
        .flatten();
    let renamed = requests
        .iter()
        .find(|(kind, data)| *kind == "SetSceneName" && data["canvasUuid"].is_string())
        .and_then(|(_, d)| {
            Some((
                d["sceneName"].as_str()?.to_owned(),
                d["newSceneName"].as_str()?.to_owned(),
            ))
        });
    let mut sent = Vec::new();
    for (kind, mut data) in requests {
        if kind == "CreateInput" && matches!(value["kind"].as_str(), Some("text" | "color")) {
            let kinds = ask(port.as_ref(), &conn, "GetInputKindList", json!({"unversioned":false}))
                .await
                .map_err(|_| tr("studio.failed"))?;
            let supported = kinds["inputKinds"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .find(|k| {
                    super::obs_layout::category(k, "", false) == value["kind"]
                        && (value["kind"] == "color"
                            || k.starts_with("text_ft2_source")
                            || k.starts_with("text_gdiplus"))
                })
                .ok_or(tr("studio.invalid_source"))?;
            data["inputKind"] = supported.into();
        }
        if let Err(e) = ask(port.as_ref(), &conn, kind, data).await {
            SNAP.with_borrow_mut(|s| {
                if let Some(s) = s.get_mut(&conn) {
                    s.pending.retain(|p| p != action);
                }
            });
            crate::host::changed();
            let _ = e;
            // OBS's own error text can name private things: say it in our words.
            return Err(tr("studio.failed").into());
        }
        sent.push(kind);
    }
    if let Some((old, new)) = &renamed {
        links::renamed(port.as_ref(), &conn, old, new).await;
    }
    if origin == "window" && value["intermediate"] == true && matches!(action, "layer.transform" | "mixer.volume") {
        return Ok(json!({"accepted":true}));
    }
    if let Some(mut event) = edited {
        if active() {
            if let Ok(mut result) = ask(port.as_ref(), &conn, "GetSceneItemTransform", event.clone()).await {
                if result["sceneItemTransform"]["sourceWidth"].is_number() && value["generation"] == generation(&conn) {
                    event["sceneItemTransform"] = result["sceneItemTransform"].take();
                    observe(&conn, "SceneItemTransformChanged", &event);
                    return Ok(json!({"accepted":true,"sent":sent,"pending":false}));
                }
            }
        } else {
            return Ok(json!({"accepted":true,"sent":sent,"pending":false}));
        }
    }
    // Structural edits are read back; small ones arrive as OBS events.
    if let Some(name) = activated.or_else(|| {
        (matches!(action, "scene.create" | "scene.rename"))
            .then(|| create::name(value).ok().map(str::to_owned))
            .flatten()
    }) {
        PICK.with_borrow_mut(|p| p.inspect(value["canvasId"].as_str().unwrap_or("main"), name));
    }
    if matches!(action, "layer.media" | "layer.refresh") {
        SNAP.with_borrow(|all| {
            let snap = all.get(&conn)?;
            let target = target_canvas(snap, value["canvasId"].as_str().unwrap_or("main")).ok()?;
            let (_, item) = find_layer(&target.layout["items"], target.inspected.as_ref()?, item_id)?;
            render::command(item["name"].as_str()?, value["op"].as_str());
            Some(())
        });
    }
    // Refreshing a page or playing a video changes no layout: nothing to read back.
    if action.starts_with("layer.") && !matches!(action, "layer.refresh" | "layer.media")
        || matches!(
            action,
            "scene.create"
                | "scene.remove"
                | "scene.rename"
                | "filter.remove"
                | "scene.activate"
                | "studio.mode"
                | "filter.enabled"
                | "filter.create"
                | "studio.chooseTransition"
        )
    {
        SNAP.with_borrow_mut(|s| {
            if let Some(s) = s.get_mut(&conn) {
                s.stale = true;
            }
        });
        refresh(engine).await;
    }
    crate::host::changed();
    Ok(json!({"accepted": true, "sent": sent, "pending": pending}))
}

/// The window's click: the action runs on its own and the page shows how it went.
pub fn act(engine: &Rc<Engine>, action: &str, item_id: &str, value: &Value) -> Result<Value, String> {
    if action == "studio.ask_ai" {
        return ask_studio(engine, item_id, value);
    }
    // Quick checks first, so a click that can't work says why at once.
    if !matches!(action, "doctor.open" | "studio.pick") {
        scope(engine, value)?;
    }
    if action == "doctor.open" {
        return doctor_open(item_id, value["page"].as_str().unwrap_or("official"));
    }
    let (e, action, item_id, value) = (engine.clone(), action.to_owned(), item_id.to_owned(), value.clone());
    let operation = format!("op{}", &crate::engine::uuid()[..8]);
    tokio::task::spawn_local(async move {
        if let Err(message) = run(&e, &action, &item_id, &value, "window").await {
            NOTE.with_borrow_mut(|n| *n = Some(message));
            crate::host::changed();
        }
    });
    NOTE.with_borrow_mut(|n| *n = None);
    Ok(json!({"accepted": true, "operationId": operation}))
}

thread_local! {
    /// Why the window's last studio action failed (shown once, cleared by the next one).
    static NOTE: RefCell<Option<String>> = const { RefCell::new(None) };
}

pub fn note() -> Option<String> {
    NOTE.with_borrow(Clone::clone)
}

// The cutout wizard

#[derive(Clone, Debug)]
struct Draft {
    id: String,
    revision: u64,
    step: u8,
    connection: String,
    canvas: String,
    generation: u64,
    source: Option<String>,
    scene: Option<String>,
    camera: bool,
    profile: Option<String>,
    recipe: Option<masks::Recipe>,
    plan: Option<(String, masks::Plan, masks::Caps)>,
    error: Option<&'static str>,
    notes: Vec<&'static str>,
}

thread_local! {
    /// One draft per caller (the window, MCP): never shared, never sent to OBS until Apply.
    static DRAFTS: RefCell<HashMap<String, Draft>> = RefCell::default();
}

fn draft_json(origin: &str, conn: &str, snap: Option<&Snap>) -> Option<Value> {
    let d = DRAFTS.with_borrow(|all| all.get(origin).cloned())?;
    if d.connection != conn {
        return None;
    }
    let live = snap.and_then(|s| {
        let scene = d.scene.as_deref()?;
        Some(target_canvas(s, &d.canvas).ok()?.program.as_deref() == Some(scene))
    });
    let plan = d.plan.as_ref().map(|(id, p, _)| masks::plan_json(id, p, live));
    let st = match (&d.error, &d.plan) {
        (Some(e), _) => json!({"health": "down", "label": copy("cutout.blocked"), "reason": copy(e)}),
        (None, Some((_, p, _))) if p.blocked.is_some() => {
            json!({"health": "down", "label": copy("cutout.blocked"), "reason": copy(p.blocked.unwrap_or("cutout.unsafe"))})
        }
        _ => status("up", "stream.state_ready", None),
    };
    let target = d.scene.clone().unwrap_or_default();
    let apply_label = if live == Some(true) {
        copy_f("cutout.apply_live", &[("name", &target)])
    } else {
        copy("cutout.apply")
    };
    let can_apply = d.plan.as_ref().is_some_and(|(_, p, _)| p.blocked.is_none()) && d.error.is_none();
    Some(json!({
        "id": d.id, "revision": d.revision, "step": d.step, "connectionId": d.connection,
        "generation": d.generation,
        "sourceId": d.source.as_deref().map(|s| oid("i", &[s])),
        "canvasId": d.canvas, "sceneId": d.scene.as_deref().map(|s| oid("s", &[s])), "profileId": d.profile,
        "recipe": d.recipe, "plan": plan, "status": st,
        "regions": masks::REGION_PRESETS.map(|p| json!({"id":p.id(),"label":tr(p.key())})),
        "shapes": masks::SHAPES.into_iter().filter(|p| *p!=masks::ShapeKind::Image).map(|p| json!({"id":p.id(),"label":tr(p.key())})).collect::<Vec<_>>(),
        "placements": masks::PLACEMENTS.map(|p| json!({"id":p.id(),"label":tr(p.key())})),
        "notes": d.notes.iter().map(|k| copy(k)).collect::<Vec<_>>(),
        "actions": [
            primary(action("cutout.apply", apply_label, "plus", (!can_apply).then_some("cutout.plan_first"))),
            action("cutout.plan", copy("cutout.review"), "check", d.recipe.is_none().then_some("cutout.choose")),
            action("cutout.cancel", copy("dialogs.cancel"), "x", None),
        ],
    }))
}

fn source_size(snap: &Snap, name: &str) -> Option<(masks::Size, bool)> {
    fn walk(items: &Value, name: &str) -> Option<(masks::Size, bool)> {
        for i in items.as_array().into_iter().flatten() {
            if i["name"] == name {
                let (w, h) = (i["sourceWidth"].as_f64()?, i["sourceHeight"].as_f64()?);
                if w >= 1.0 && h >= 1.0 {
                    return Some((
                        masks::Size {
                            width: w as u32,
                            height: h as u32,
                        },
                        i["category"] == "camera",
                    ));
                }
            }
            if let Some(found) = walk(&i["items"], name) {
                return Some(found);
            }
        }
        None
    }
    walk(&snap.layout["items"], name).or_else(|| walk(&snap.portrait.as_deref()?.layout["items"], name))
}

fn parse<T: serde::de::DeserializeOwned>(v: &Value, name: &str) -> Result<T, String> {
    serde_json::from_value(v.clone()).map_err(|_| crate::i18n::trf("studio.bad_value", &[("name", name)]))
}

/// Applies a wizard change to a draft: whole recipes are checked in full; single fields (the window's
/// controls) are applied to the current recipe. Every edit drops the reviewed plan.
fn target_canvas<'a>(snap: &'a Snap, id: &str) -> Result<&'a Snap, String> {
    if id == "main" {
        return Ok(snap);
    }
    snap.portrait
        .as_deref()
        .filter(|p| p.canvas_id == id)
        .ok_or_else(|| tr("studio.canvas_limited").to_owned())
}

/// One edit to a draft, whole or not at all: a value that doesn't validate leaves the draft as it was.
fn edit_draft(d: &mut Draft, snap: &Snap, changes: &Value) -> Result<(), String> {
    let mut next = d.clone();
    apply_draft_edit(&mut next, snap, changes)?;
    *d = next;
    Ok(())
}

fn apply_draft_edit(d: &mut Draft, snap: &Snap, changes: &Value) -> Result<(), String> {
    if let Some(id) = changes["canvasId"].as_str() {
        if id != d.canvas {
            let target = target_canvas(snap, id)?;
            d.canvas = id.into();
            d.scene = target.inspected.clone();
        }
    }
    let target = target_canvas(snap, &d.canvas)?;
    if let Some(id) = changes["sourceId"].as_str() {
        let name = snap
            .inputs
            .iter()
            .map(|(n, _)| n)
            .find(|n| oid("i", &[n]) == id)
            .cloned()
            .ok_or_else(|| tr("cutout.source_unseen").to_owned())?;
        d.source = Some(name);
        d.recipe = None;
    }
    if let Some(id) = changes["sceneId"].as_str() {
        d.scene = Some(scene_name(target, id).ok_or_else(|| tr("cutout.target_changed").to_owned())?);
    }
    let base = target.base.ok_or_else(|| tr("studio.no_size").to_owned())?;
    if d.recipe.is_none() {
        if let Some(source) = &d.source {
            let (size, camera) = source_size(snap, source).ok_or_else(|| tr("cutout.source_unseen").to_owned())?;
            d.camera = camera;
            d.recipe = Some(masks::new_recipe(
                size,
                base,
                if camera {
                    masks::RegionPreset::FaceRound
                } else {
                    masks::RegionPreset::MinimapBr
                },
                masks::PlacementPreset::FloatingCorner,
                camera,
            ));
        }
    }
    if !changes["recipe"].is_null() {
        let recipe: masks::Recipe = parse(&changes["recipe"], "recipe")?;
        d.recipe = Some(recipe);
    }
    if let Some(r) = d.recipe.as_mut() {
        if let Some(p) = changes.get("regionPreset").filter(|v| !v.is_null()) {
            let preset: masks::RegionPreset = parse(p, "regionPreset")?;
            if preset != masks::RegionPreset::Custom {
                r.region = masks::preset_region(preset, r.source_size);
                r.shape = masks::preset_shape(preset, r.region);
            }
            r.region_preset = preset;
        }
        if let Some(region) = changes.get("region").filter(|v| !v.is_null()) {
            r.region = parse(region, "region")?;
            r.region_preset = masks::RegionPreset::Custom;
        }
        if let Some(k) = changes.get("shapeKind").filter(|v| !v.is_null()) {
            let kind: masks::ShapeKind = parse(k, "shapeKind")?;
            if kind == masks::ShapeKind::Circle {
                r.region.square();
            }
            r.shape = masks::shape_for(kind, r.region);
        }
        for (key, field) in [("radiusPx", 0), ("featherPx", 1)] {
            if let Some(n) = changes[key].as_u64() {
                let n = u32::try_from(n).map_err(|_| crate::i18n::trf("studio.bad_value", &[("name", key)]))?;
                if field == 0 {
                    r.shape.radius_px = n;
                } else {
                    r.shape.feather_px = n;
                }
            }
        }
        if let Some(b) = changes.get("backend").filter(|v| !v.is_null()) {
            r.backend = parse(b, "backend")?;
        }
        if let Some(a) = changes.get("anchor").filter(|v| !v.is_null()) {
            r.anchor = parse(a, "anchor")?;
        }
        if let Some(p) = changes.get("placementPreset").filter(|v| !v.is_null()) {
            r.placement_preset = parse(p, "placementPreset")?;
        }
        if let Some(p) = changes.get("placement").filter(|v| !v.is_null()) {
            r.placement = parse(p, "placement")?;
            r.placement_preset = masks::PlacementPreset::Custom;
        }
        r.target_size = base;
        r.placement = masks::place(r.placement_preset, r.anchor, r.region, base, d.camera, r.placement);
        masks::validate(r).map_err(|k| tr(k).to_owned())?;
    }
    if let Some(step) = changes["step"].as_u64() {
        if !(1..=3).contains(&step) {
            return Err(crate::i18n::trf("studio.bad_value", &[("name", "step")]));
        }
        if step > 1 && (d.recipe.is_none() || d.scene.is_none()) {
            return Err(tr("cutout.choose").into());
        }
        d.step = step as u8;
    }
    d.revision += 1;
    d.plan = None;
    d.error = None;
    Ok(())
}

async fn caps(engine: &Rc<Engine>, conn: &str, master: &str, snap: &Snap) -> masks::Caps {
    // The Doctor's last check, else a fresh one (read-only).
    let probes = DOCTOR.with_borrow(|d| {
        d.get(conn)
            .filter(|s| s.generation == generation(conn))
            .and_then(|s| s.probes.clone())
    });
    let probes = match probes {
        Some(p) => p,
        None => match connected(engine, conn) {
            Ok(port) => probe(port.as_ref(), conn).await,
            Err(_) => Probes::default(),
        },
    };
    let filters = probes.filters.clone().and_then(Result::ok).unwrap_or_default();
    let local = connections(engine).iter().any(|c| c.id == conn && c.local);
    // A helper scene could start a master's sound that isn't playing yet.
    let audio = snap.mixer.iter().any(|c| c.name == master);
    let on_program = snap.program == snap.inspected && source_size(snap, master).is_some();
    masks::Caps {
        clone: probes
            .inputs
            .clone()
            .and_then(Result::ok)
            .is_some_and(|k| k.iter().any(|k| k == masks::CLONE_KIND)),
        advanced: masks::advanced_kind(&filters).cloned(),
        advanced_fields: probes.advanced_fields == Some(true),
        crop: filters.is_empty() || filters.iter().any(|k| k == masks::CROP_KIND),
        mask: filters.is_empty() || filters.iter().any(|k| k == masks::MASK_KIND),
        local_files: local,
        canvas: snap.base,
        audio_risk: audio && !on_program,
    }
}

async fn cutout(
    engine: &Rc<Engine>,
    conn: &str,
    action: &str,
    item_id: &str,
    value: &Value,
    origin: &str,
) -> Result<Value, String> {
    let snap = SNAP
        .with_borrow(|s| s.get(conn).cloned())
        .ok_or_else(|| tr("studio.changed").to_owned())?;
    let folder = masks::dir();
    let draft = |id: &str| -> Result<Draft, String> {
        let d = DRAFTS
            .with_borrow(|all| all.get(origin).cloned())
            .filter(|d| d.id == id && d.connection == conn && d.generation == generation(conn))
            .ok_or_else(|| tr("cutout.draft_missing").to_owned())?;
        if let Some(rev) = value["revision"].as_u64() {
            if rev != d.revision {
                return Err(tr("cutout.draft_changed").into());
            }
        }
        Ok(d)
    };
    let store = |d: Draft| {
        DRAFTS.with_borrow_mut(|all| {
            if !all.contains_key(origin) && all.len() >= 16 {
                if let Some(evict) = all.keys().find(|k| k.as_str() != "frontend").cloned() {
                    all.remove(&evict);
                }
            }
            all.insert(origin.to_owned(), d);
        });
        crate::host::changed();
    };
    match action {
        "cutout.begin" => {
            let mut d = Draft {
                id: format!("d{}", &crate::engine::uuid()[..8]),
                revision: 0,
                step: 1,
                connection: conn.into(),
                canvas: "main".into(),
                generation: generation(conn),
                source: None,
                scene: None,
                camera: false,
                profile: None,
                recipe: None,
                plan: None,
                error: None,
                notes: Vec::new(),
            };
            // From a layer: that layer's source; the target defaults to the scene shown.
            let mut changes = json!({"canvasId":value["canvasId"]});
            let target = target_canvas(&snap, value["canvasId"].as_str().unwrap_or("main"))?;
            let from_layer = find_layer(
                &target.layout["items"],
                target.inspected.as_deref().unwrap_or_default(),
                item_id,
            )
            .and_then(|(_, i)| i["name"].as_str());
            if let Some(name) = from_layer {
                changes["sourceId"] = oid("i", &[name]).into();
            } else if let Some(s) = value["sourceId"].as_str() {
                changes["sourceId"] = s.into();
            }
            match value["sceneId"].as_str() {
                Some(s) => changes["sceneId"] = s.into(),
                None => {
                    if let Some(p) = target.inspected.as_deref() {
                        changes["sceneId"] = oid("s", &[p]).into();
                    }
                }
            }
            edit_draft(&mut d, &snap, &changes)?;
            let out = json!({"draftId": d.id, "revision": d.revision});
            store(d);
            Ok(out)
        }
        "cutout.update" => {
            let mut d = draft(item_id)?;
            edit_draft(&mut d, &snap, &value["changes"])?;
            let out = json!({"draftId": d.id, "revision": d.revision, "recipe": d.recipe});
            store(d);
            Ok(out)
        }
        "cutout.cancel" => {
            draft(item_id)?;
            DRAFTS.with_borrow_mut(|all| {
                all.remove(origin);
            });
            crate::host::changed();
            Ok(json!({"cancelled": true}))
        }
        "cutout.plan" => {
            let mut d = draft(item_id)?;
            let (Some(recipe), Some(master), Some(_)) = (d.recipe.clone(), d.source.clone(), d.scene.clone()) else {
                return Err(tr("cutout.choose").into());
            };
            if d.generation != generation(conn) {
                return Err(tr("studio.changed").into());
            }
            masks::validate(&recipe).map_err(|k| tr(k).to_owned())?;
            let caps = caps(engine, conn, &master, &snap).await;
            let plan = masks::resolve(&recipe, &caps);
            let id = format!("p{}", &crate::engine::uuid()[..8]);
            let target = target_canvas(&snap, &d.canvas)?;
            let mut out = masks::plan_json(&id, &plan, Some(target.program == d.scene));
            // The transport reserves id for its own request correlation.
            out["planId"] = id.clone().into();
            out["revision"] = (d.revision + 1).into();
            d.plan = Some((id, plan, caps));
            d.step = 3;
            d.revision += 1;
            store(d);
            Ok(out)
        }
        "cutout.apply" => {
            let d = draft(item_id)?;
            let plan_id = value["planId"].as_str().unwrap_or_default();
            let Some((id, plan, caps)) = d.plan.clone().filter(|(id, _, _)| id == plan_id) else {
                return Err(tr("cutout.plan_first").into());
            };
            if let Some(why) = plan.blocked {
                return Err(tr(why).into());
            }
            // The same plan applied twice: the first answer.
            if let Some(r) = masks::receipts(&folder).into_iter().find(|r| r.plan_id == id) {
                return Ok(receipt_json(&r));
            }
            let (Some(recipe), Some(master), Some(scene)) = (d.recipe.clone(), d.source.clone(), d.scene.clone())
            else {
                return Err(tr("cutout.choose").into());
            };
            // Nothing changed since the review: the connection, the source size and the target.
            if d.generation != generation(conn)
                || source_size(&snap, &master).map(|s| s.0) != Some(recipe.source_size)
                || !target_canvas(&snap, &d.canvas)?.scenes.contains(&scene)
                || target_canvas(&snap, &d.canvas)?.base != Some(recipe.target_size)
                || snap.stale
            {
                return Err(tr("cutout.review_again").into());
            }
            let current = self::caps(engine, conn, &master, &snap).await;
            if current != caps || generation(conn) != d.generation {
                return Err(tr("cutout.review_again").into());
            }
            let fresh = masks::resolve(&recipe, &current);
            if fresh != plan {
                return Err(tr("cutout.review_again").into());
            }
            let owned = masks::owned_name(&master);
            let mask_path = if plan.mask == masks::MaskWay::AlphaPng {
                Some(
                    masks::mask_file(&folder, &recipe.shape, recipe.region.width, recipe.region.height)?
                        .to_string_lossy()
                        .into_owned(),
                )
            } else {
                None
            };
            let target = target_canvas(&snap, &d.canvas)?;
            let names = masks::Names {
                master: master.clone(),
                master_uuid: target.shared_sources.get(&oid("i", &[&master])).cloned(),
                target: scene.clone(),
                owned,
                mask_path: mask_path.clone(),
                canvas: snap.base.unwrap_or(recipe.target_size),
            };
            let steps = masks::steps(&plan, &recipe, &names);
            let receipt = masks::Receipt {
                id: format!("r{}", &crate::engine::uuid()[..8]),
                revision: 1,
                connection_id: conn.into(),
                canvas_id: d.canvas.clone(),
                canvas_uuid: target.canvas_uuid.clone(),
                scene: scene.clone(),
                master,
                plan_id: id,
                state: "applying".into(),
                item: None,
                owned: Vec::new(),
                mask_path,
                done: Vec::new(),
                failed: None,
            };
            let port = connected(engine, conn)?;
            masks::save_receipt(&folder, &receipt)?;
            let done = masks::apply(port.as_ref(), conn, steps, receipt).await;
            masks::save_receipt(&folder, &done)?;
            if done.state != "applied" {
                return Err(tr(if done.state == "partial" {
                    "cutout.partial"
                } else {
                    "studio.failed"
                })
                .into());
            }
            DRAFTS.with_borrow_mut(|all| {
                all.remove(origin);
            });
            if let Some(i) = done.item {
                PICK.with_borrow_mut(|p| p.layer = Some(oid("l", &[&scene, &i.to_string()])));
            }
            SNAP.with_borrow_mut(|s| {
                if let Some(s) = s.get_mut(conn) {
                    s.stale = true;
                }
            });
            refresh(engine).await;
            crate::host::changed();
            Ok(receipt_json(&done))
        }
        "cutout.undo" | "cutout.remove" | "cutout.reconcile" => {
            let list = masks::receipts(&folder);
            // By receipt id, or by the cutout's layer.
            let r = list
                .into_iter()
                .find(|r| {
                    r.connection_id == conn
                        && (r.id == item_id
                            || (r.state == "applied"
                                && value["canvasId"].as_str().is_none_or(|canvas| canvas == r.canvas_id)
                                && r.item.is_some_and(|i| oid("l", &[&r.scene, &i.to_string()]) == item_id)))
                })
                .ok_or_else(|| tr("cutout.nothing_to_undo").to_owned())?;
            if action == "cutout.reconcile" {
                return Ok(receipt_json(&r));
            }
            if r.state != "applied" || target_canvas(&snap, &r.canvas_id)?.canvas_uuid != r.canvas_uuid {
                return Err(tr("cutout.nothing_to_undo").into());
            }
            let port = connected(engine, conn)?;
            if action == "cutout.remove"
                && !super::prompts::confirm(
                    crate::i18n::trf("cutout.confirm_remove", &[("name", &r.master), ("scene", &r.scene)]),
                    tr("dialogs.cancel"),
                    tr("cutout.remove"),
                )
                .await
                .unwrap_or(false)
            {
                return Ok(json!({"removed":false}));
            }
            let kept = masks::remove(port.as_ref(), conn, &r, snap.requests.as_deref().unwrap_or_default())
                .await
                .map_err(|_| tr("studio.failed").to_owned())?;
            let mut r = r;
            r.state = if kept.is_empty() { "removed" } else { "partial" }.into();
            masks::save_receipt(&folder, &r)?;
            SNAP.with_borrow_mut(|s| {
                if let Some(s) = s.get_mut(conn) {
                    s.stale = true;
                }
            });
            refresh(engine).await;
            crate::host::changed();
            Ok(json!({"removed": kept.is_empty(), "kept": kept}))
        }
        "cutout.profileSave" => {
            let d = draft(item_id)?;
            let recipe = d.recipe.ok_or_else(|| tr("cutout.choose").to_owned())?;
            let p = masks::save_profile(
                &folder,
                value["profileId"].as_str(),
                value["profileRevision"].as_u64(),
                value["name"].as_str().unwrap_or_default(),
                &recipe,
            )?;
            crate::host::changed();
            Ok(json!({"profileId": p.id, "revision": p.revision}))
        }
        "cutout.profileLoad" => {
            let mut d = draft(item_id)?;
            let id = value["profileId"].as_str().unwrap_or_default();
            let p = masks::profiles(&folder)
                .into_iter()
                .find(|p| p.id == id && Some(p.revision) == value["profileRevision"].as_u64())
                .ok_or_else(|| tr("cutout.profile_missing").to_owned())?;
            let source = d.source.clone().ok_or_else(|| tr("cutout.choose").to_owned())?;
            let (size, _) = source_size(&snap, &source).ok_or_else(|| tr("cutout.source_unseen").to_owned())?;
            let base = target_canvas(&snap, &d.canvas)?
                .base
                .ok_or_else(|| tr("studio.no_size").to_owned())?;
            let (recipe, notes) = masks::rescale(&p.recipe, size, base);
            d.recipe = Some(recipe);
            d.notes = notes;
            d.profile = Some(p.id);
            d.plan = None;
            d.revision += 1;
            let out = json!({"draftId": d.id, "revision": d.revision, "recipe": d.recipe});
            store(d);
            Ok(out)
        }
        _ => Err(tr("stream.use_form").into()),
    }
}

/// The draft for MCP or the window, as the public model shows it.
pub fn draft_for(engine: &Rc<Engine>, origin: &str) -> Value {
    let Some(conn) = chosen(engine) else {
        return Value::Null;
    };
    let snap = SNAP.with_borrow(|s| s.get(&conn.id).cloned());
    draft_json(origin, &conn.id, snap.as_ref()).unwrap_or(Value::Null)
}

// The private preview

/// The longest side of a raw feed picture and its JPEG quality, by the quality picked (low, normal,
/// high).
const FEED_EDGE: [u64; 3] = [640, 1280, 1920];
const FEED_JPEG: [u64; 3] = [50, 70, 88];
/// The longest side of a layer's own picture in the drawn view.
const LAYER_EDGE: u64 = 960;
/// Sources the drawn view reads at once (texts and picture files).
const SOURCES_READ: usize = 48;
/// The longest text a text layer is drawn with.
const TEXT_MOST: usize = 2000;

thread_local! {
    /// When each canvas (or layer) last had a picture, and whether one is on its way.
    static FRAMES: RefCell<HashMap<String, (Instant, bool)>> = RefCell::default();
}

fn every(fps: u8) -> Duration {
    Duration::from_millis(1000 / u64::from(fps.max(1)))
}

/// A picture for the window's live preview only: of the scene one canvas shows (the raw feed), or of
/// one layer of it (`source`, for the drawn view's layers Streamerz can't draw itself). Reached through
/// the private renderer pipe alone (the WebSocket server and MCP refuse it before it gets here); the
/// bytes go straight back to the window and are never kept, logged or put on the event bus. Paced by
/// the user's pictures a second: too soon after the last one it waits; with one still on its way, or a
/// snapshot being read, nothing is asked (`skipped`) and the window asks again with its next model.
/// A layer set to no pictures answers `off`.
pub async fn frame(engine: &Rc<Engine>, req: &Value) -> Result<Value, String> {
    if req["resetLayers"] == true {
        render::clear();
        return Ok(json!({}));
    }
    if req["ended"] == true {
        strain::end();
        return Ok(json!({}));
    }
    // The layers the stage still shows: the others close, these keep running untouched.
    if let Some(names) = req["keepLayers"].as_array() {
        render::retain(&names.iter().filter_map(Value::as_str).collect::<Vec<_>>());
        return Ok(json!({}));
    }
    if req["meters"].is_boolean() {
        if !active() || req["meters"] == false {
            stop_meters();
            return Ok(json!({}));
        }
        if let Some(conn) = req["connectionId"]
            .as_str()
            .filter(|_| req["shared"] != true)
            .filter(|c| METERS.with_borrow(|m| m.conn == *c) && req["generation"] == generation(c))
        {
            return next_meter(conn.into()).await;
        }
        let conn = scope(engine, req)?;
        if selected_connection(engine).as_ref() != Some(&conn) {
            return Err(tr("studio.changed").into());
        }
        if req["shared"] == true {
            if let Some(memory) = feed::levels(engine, &conn).await {
                stop_meters();
                return Ok(json!({"memory": memory}));
            }
        }
        return next_meter(conn).await;
    }
    if active() && req["properties"] == true {
        return create::properties(engine, req).await;
    }
    if active() && req["textPreview"] == true {
        return read_sources(engine, req).await;
    }
    let skipped = || Ok(json!({"skipped": true}));
    if !active() {
        return skipped();
    }
    let conn = scope(engine, req)?;
    if req["refuseShared"] == true {
        feed::refuse(&conn);
        return skipped();
    }
    let canvas = req["canvasId"].as_str().unwrap_or("main").to_owned();
    let source = req["source"].as_str().filter(|s| !s.is_empty()).map(str::to_owned);
    // A snapshot being read again, or another scene shown: the window asks again with the new model.
    let Some((shot, size, before, uuid, category)) = SNAP.with_borrow(|s| {
        let root = s.get(&conn).filter(|snap| !snap.stale)?;
        let snap = target_canvas(root, &canvas).ok()?;
        let scene = snap
            .inspected
            .as_ref()
            .filter(|n| req["sceneId"] == oid("s", &[n]) && req["generation"] == snap.generation)?;
        let Some(source) = &source else {
            let base = snap.base?;
            return Some((
                scene.clone(),
                (base.width, base.height),
                snap.generation,
                snap.canvas_uuid.clone(),
                String::new(),
            ));
        };
        // A layer of the scene shown: inputs are the same on every canvas, scenes and groups are not.
        let item = snap.layout["items"]
            .as_array()?
            .iter()
            .find(|i| i["name"] == source.as_str() && i["visible"] != false)?;
        let nested = matches!(item["category"].as_str(), Some("scene" | "group"));
        Some((
            source.clone(),
            preview_size(item, snap.base)?,
            snap.generation,
            snap.canvas_uuid.clone().filter(|_| nested),
            item["category"].as_str().unwrap_or_default().to_owned(),
        ))
    }) else {
        return skipped();
    };
    if size.0 == 0 || size.1 == 0 {
        return skipped();
    }
    strain::watch(&conn, connected(engine, &conn)?);
    let step = strain::step(Some(&conn));
    let chosen = chosen(engine);
    let offer = feed::offered(chosen.as_ref().filter(|c| c.id == conn));
    if source.is_none() && offer != feed::Offer::No {
        let id = SNAP.with_borrow(|s| {
            let snap = target_canvas(s.get(&conn)?, &canvas).ok()?;
            snap.layout["sceneUuids"][&shot].as_str().map(str::to_owned)
        });
        let (Some(id), feed::Offer::Yes) = (id, offer) else {
            return skipped();
        };
        let port = connected(engine, &conn)?;
        let mut view = engine.config().window.studio_view.clone();
        view.feed_fps = strain::pace(view.feed_fps, step);
        if view.feed_fps == 0 {
            return Ok(json!({"off": true}));
        }
        let (edge, socket) = (req["maxEdge"].as_u64(), req["socket"].as_str());
        let got = feed::open(port.as_ref(), &conn, &canvas, &id, edge, socket, &view).await;
        if !active() || generation(&conn) != before {
            return skipped();
        }
        let Some(got) = got else {
            // This OBS can't share it after all: the other views take over.
            feed::refuse(&conn);
            return skipped();
        };
        return Ok(json!({"shared":got,"sceneId":req["sceneId"],"canvasId":canvas}));
    }
    let (drawn, view_fps, quality, rate, fallback, local_media, has_placeholder) = {
        let cfg = engine.config();
        let view = &cfg.window.studio_view;
        let quality = usize::from(view.quality.min(2));
        let rate = source.as_deref().and_then(|n| view.layers.get(n)).copied();
        let fallback = match rate.unwrap_or(if matches!(category.as_str(), "game" | "window" | "screen") {
            LayerRate::Fps(0)
        } else {
            view.layer_fps
        }) {
            LayerRate::Fps(n) => LayerRate::Fps(strain::pace(n, step)),
            still => still,
        };
        let has_placeholder = source
            .as_deref()
            .is_some_and(|name| view.placeholders.contains_key(name));
        (
            view.drawn,
            strain::pace(view.fps, step),
            quality,
            rate,
            fallback,
            view.local_media && step == 0,
            has_placeholder,
        )
    };
    if has_placeholder {
        return Ok(json!({"off":true}));
    }
    let still = source.is_some() && fallback == LayerRate::Still;
    if let Some(name) = &source {
        if drawn && local_media && rate.is_none() && matches!(category.as_str(), "browser" | "overlay" | "media") {
            let edge = req["maxEdge"].as_u64().unwrap_or(LAYER_EDGE).clamp(64, 1920) as u32;
            if let Some(frame) = render::picture(engine, &conn, name, size, edge, req["have"] == true).await {
                return Ok(frame);
            }
            if !active() || generation(&conn) != before {
                return skipped();
            }
        }
    }
    let (fps, most, jpeg) = match &source {
        Some(_) => (
            match fallback {
                LayerRate::Still => 30,
                LayerRate::Fps(n) => n,
            },
            LAYER_EDGE,
            70,
        ),
        None => (view_fps, FEED_EDGE[quality], FEED_JPEG[quality]),
    };
    if fps == 0 {
        return Ok(json!({"off": true, "source": source}));
    }
    let port = connected(engine, &conn)?;
    let key = match &source {
        Some(name) => format!("{conn}/{canvas}/{name}"),
        None => format!("{conn}/{canvas}"),
    };
    let pace = every(fps);
    let Some(wait) = FRAMES.with_borrow_mut(|f| {
        // Layers come and go: what hasn't been asked for a while is forgotten.
        if f.len() > 64 {
            f.retain(|_, (at, busy)| *busy || at.elapsed() < Duration::from_secs(30));
        }
        let entry = f.entry(key.clone()).or_insert((Instant::now() - pace, false));
        if entry.1 {
            return None;
        }
        entry.1 = true;
        Some(pace.saturating_sub(entry.0.elapsed()))
    }) else {
        return skipped();
    };
    // Frees the slot however this ends, a dropped request included.
    struct Slot(String);
    impl Drop for Slot {
        fn drop(&mut self) {
            FRAMES.with_borrow_mut(|f| {
                if let Some(entry) = f.get_mut(&self.0) {
                    *entry = (Instant::now(), false);
                }
            });
        }
    }
    let _slot = Slot(key);
    if !wait.is_zero() {
        tokio::time::sleep(wait).await;
        if !active() || generation(&conn) != before {
            return skipped();
        }
    }
    let want = req["maxEdge"].as_u64().unwrap_or(most).clamp(32, most);
    let long = u64::from(size.0.max(size.1));
    let k = (want as f64 / long as f64).min(1.0);
    let (w, h) = (
        ((f64::from(size.0) * k).round() as u64).max(8),
        ((f64::from(size.1) * k).round() as u64).max(8),
    );
    let mut ask = json!({"sourceName": shot, "imageFormat": "jpg", "imageWidth": w, "imageHeight": h,
        "imageCompressionQuality": jpeg});
    if source.is_some() && !matches!(category.as_str(), "camera" | "game" | "window" | "screen") {
        ask["imageFormat"] = "png".into();
        ask.as_object_mut().unwrap().remove("imageCompressionQuality");
    }
    if let Some(uuid) = uuid {
        ask["canvasUuid"] = uuid.into();
    }
    let got = tokio::time::timeout(
        Duration::from_secs(3),
        port.send_request(Some(&conn), "GetSourceScreenshot", ask),
    )
    .await;
    // A connection that changed while it was on its way: the late picture is dropped.
    if !active() || generation(&conn) != before {
        return skipped();
    }
    match got {
        Ok(Ok(v)) => {
            let data = v["imageData"].as_str().unwrap_or_default();
            // Limits before the window decodes it: a 1920 px JPEG is far below this.
            if data.len() > 4_000_000
                || !(data.starts_with("data:image/jpeg;base64,")
                    || data.starts_with("data:image/jpg;base64,")
                    || data.starts_with("data:image/png;base64,"))
            {
                return Err(tr("studio.sample_failed").into());
            }
            Ok(
                json!({"image": data, "still":still,"width": w, "height": h, "sceneId": req["sceneId"], "canvasId": canvas,
                "source": source}),
            )
        }
        _ => Err(tr("studio.sample_failed").into()),
    }
}

/// What the drawn view draws by itself, read from the sources' settings: texts (with their font,
/// colours and alignment) and picture files on this computer, by source id. `names` reads only those
/// sources (the ones whose settings changed). `previews` keeps the short texts the layer labels show.
async fn read_sources(engine: &Rc<Engine>, req: &Value) -> Result<Value, String> {
    let conn = scope(engine, req)?;
    let port = connected(engine, &conn)?;
    let only: Option<Vec<&str>> = req["names"]
        .as_array()
        .map(|a| a.iter().filter_map(Value::as_str).collect());
    let wanted = SNAP.with_borrow(|all| {
        let Some(s) = all.get(&conn) else { return vec![] };
        let mut seen: Vec<(String, String, String)> = vec![];
        for i in std::iter::once(s)
            .chain(s.portrait.as_deref())
            .flat_map(|s| s.layout["items"].as_array().into_iter().flatten())
            .filter(|i| {
                i["visible"] == true
                    && (matches!(i["category"].as_str(), Some("text" | "image" | "media"))
                        || i["name"]
                            .as_str()
                            .is_some_and(|n| engine.config().window.studio_view.placeholders.contains_key(n)))
            })
        {
            let (Some(name), Some(kind), Some(category)) =
                (i["name"].as_str(), i["kind"].as_str(), i["category"].as_str())
            else {
                continue;
            };
            if only.as_ref().is_some_and(|o| !o.contains(&name)) || seen.iter().any(|(n, _, _)| n == name) {
                continue;
            }
            seen.push((name.into(), kind.into(), category.into()));
            if seen.len() == SOURCES_READ {
                break;
            }
        }
        seen
    });
    let mut previews = Map::new();
    let mut sources = Map::new();
    for (name, kind, category) in wanted {
        if !active() || req["generation"] != generation(&conn) {
            return Err(tr("studio.changed").into());
        }
        if let Some(path) = engine.config().window.studio_view.placeholders.get(&name) {
            sources.insert(oid("i", &[&name]), json!({"kind":"placeholder","path":path}));
            continue;
        }
        let Some(Ok(data)) =
            window_read(ask(port.as_ref(), &conn, "GetInputSettings", json!({"inputName":name}))).await
        else {
            continue;
        };
        let settings = &data["inputSettings"];
        let id = oid("i", &[&name]);
        let drawn = match category.as_str() {
            "text" => {
                let style = text_style(&kind, settings);
                if let Some(text) = style["text"].as_str() {
                    previews.insert(
                        id.clone(),
                        text.chars()
                            .take(120)
                            .map(|c| if c.is_control() { ' ' } else { c })
                            .collect::<String>()
                            .into(),
                    );
                }
                style
            }
            _ => picture_file(&kind, settings),
        };
        sources.insert(id, drawn);
    }
    Ok(json!({"previews": previews, "sources": sources}))
}

/// A text source as the drawn view draws it. One read from a file has no text here (`text` null):
/// its layer is then shown as OBS draws it.
fn text_style(kind: &str, s: &Value) -> Value {
    let gdi = kind.starts_with("text_gdiplus");
    let from_file = s["read_from_file"] == true || s["from_file"] == true;
    let text: Option<String> =
        (!from_file).then(|| s["text"].as_str().unwrap_or_default().chars().take(TEXT_MOST).collect());
    let font = &s["font"];
    let flags = font["flags"].as_u64().unwrap_or(0);
    let style = font["style"].as_str().unwrap_or_default();
    // GDI+ keeps the colour without its alpha (and an opacity in percent); the others ABGR.
    let colour = |abgr: Option<u64>, opacity: &Value, fallback: u64| {
        let abgr = abgr.unwrap_or(fallback);
        if gdi {
            let alpha = (opacity.as_f64().unwrap_or(100.0).clamp(0.0, 100.0) * 2.55).round() as u64;
            super::obs_layout::css_colour((abgr & 0x00ff_ffff) | (alpha << 24))
        } else {
            super::obs_layout::css_colour(abgr)
        }
    };
    let color = if gdi {
        colour(s["color"].as_u64(), &s["opacity"], 0xffff_ffff)
    } else {
        colour(s["color1"].as_u64(), &Value::Null, 0xffff_ffff)
    };
    let background = (gdi && s["bk_opacity"].as_f64().is_some_and(|o| o > 0.0))
        .then(|| colour(s["bk_color"].as_u64(), &s["bk_opacity"], 0));
    let outline = if gdi {
        (s["outline"] == true).then(|| colour(s["outline_color"].as_u64(), &s["outline_opacity"], 0xffff_ffff))
    } else {
        (s["outline"] == true).then(|| "#000000ff".to_owned())
    };
    json!({
        "kind": "text", "text": text, "color": color, "background": background, "outline": outline,
        "face": font["face"].as_str().unwrap_or(if gdi { "Arial" } else { "Sans Serif" }),
        "size": font["size"].as_f64().filter(|n| *n > 0.0).unwrap_or(if gdi { 36.0 } else { 32.0 }),
        "bold": flags & 1 != 0 || style.contains("Bold"),
        "italic": flags & 2 != 0 || style.contains("Italic"),
        "align": s["align"].as_str().unwrap_or("left"),
        "valign": s["valign"].as_str().unwrap_or("top"),
    })
}

/// Extensions of the picture files the drawn view reads itself (videos are shown as OBS draws them).
const PICTURE_FILES: [&str; 8] = ["png", "jpg", "jpeg", "gif", "webp", "bmp", "tga", "tiff"];

/// The picture file an image (or media) source shows, when it is one on this computer.
fn picture_file(kind: &str, s: &Value) -> Value {
    let path = match kind {
        "image_source" => s["file"].as_str(),
        "ffmpeg_source" if s["is_local_file"] != false => s["local_file"].as_str(),
        _ => None,
    };
    let path = path.map(std::path::Path::new).filter(|p| {
        p.extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| PICTURE_FILES.contains(&e.to_ascii_lowercase().as_str()))
            && p.is_file()
    });
    match path {
        Some(p) => json!({"kind": "file", "path": p.to_string_lossy()}),
        None => json!({"kind": "live"}),
    }
}

/// A window request for one preview picture of the test snapshot's scene.
#[cfg(test)]
pub(crate) fn test_frame_request(conn: &str) -> Value {
    // An OBS without the module, whatever this computer has installed.
    feed::refuse(conn);
    json!({"request": "StreamerzStudioFrame", "connectionId": conn, "generation": generation(conn),
        "canvasId": "main", "sceneId": oid("s", &["Game"]), "maxEdge": 320})
}

#[cfg(test)]
pub(crate) fn test_snapshot(conn: &str, layout: Value) {
    let mut snap = Snap {
        generation: generation(conn),
        revision: 3,
        record: "stopped",
        replay: Some(false),
        virtual_cam: Some(false),
        studio_mode: Some(false),
        ..Snap::default()
    };
    snap.scenes = vec!["Game".into(), "Vertical".into()];
    snap.program = Some("Game".into());
    snap.inspected = Some("Game".into());
    snap.base = Some(masks::Size {
        width: 1920,
        height: 1080,
    });
    snap.inputs = vec![("Game capture".into(), "game_capture".into())];
    snap.layout = layout;
    SNAP.with_borrow_mut(|s| {
        s.insert(conn.into(), snap);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn probes_all() -> Probes {
        let mut p = Probes {
            requests: Some(vec!["GetSceneList".into()]),
            websocket_version: Some("5.5.0".into()),
            inputs: Some(Ok(vec!["source-clone".into(), "game_capture".into()])),
            filters: Some(Ok(vec![
                "crop_filter".into(),
                "mask_filter_v2".into(),
                "advanced_masks_filter_v2".into(),
            ])),
            transitions: Some(Ok(vec!["move_transition".into(), "fade_transition".into()])),
            vendor: HashMap::new(),
            advanced_fields: Some(true),
        };
        p.vendor
            .insert("aitum-vertical-canvas/status".into(), Ok(json!({"streaming": false})));
        p.vendor
            .insert("aitum-multistream/get_outputs".into(), Ok(json!({"outputs": []})));
        p.vendor
            .insert("aitum-stream-suite/get_outputs".into(), Ok(json!({"outputs": []})));
        p.vendor
            .insert("aitum-stream-suite/get_canvas".into(), Ok(json!({"canvas": []})));
        p.vendor
            .insert("sorayuki.multi_rtmp/list_targets".into(), Ok(json!({"targets": []})));
        p
    }

    fn checks(p: &Probes) -> Vec<(&'static str, Check)> {
        evaluate(p).into_iter().map(|f| (f.id, f.check)).collect()
    }

    #[test]
    fn the_doctor_has_plugin_and_websocket_rows_with_allowlisted_links() {
        let all = evaluate(&probes_all());
        assert_eq!(all.len(), PLUGINS.len());
        assert!(all.iter().all(|f| f.check == Check::Ready), "{all:?}");
        let conn = "doctor-ready";
        DOCTOR.with_borrow_mut(|d| {
            d.insert(
                conn.into(),
                DoctorState {
                    generation: generation(conn),
                    findings: all.clone(),
                    ..Default::default()
                },
            );
        });
        let rows = plugins_json(Some(conn), true);
        assert!(rows.iter().all(|p| p["guide"] == json!([])));
        DOCTOR.with_borrow_mut(|d| d.remove(conn));
        let masks = all.iter().find(|f| f.id == "masks").unwrap();
        assert_eq!(masks.version.as_deref(), Some("v2"));
        for p in PLUGINS {
            assert!(p.url.starts_with("https://github.com/") && p.url.ends_with("/releases"));
        }
        assert!(doctor_open("nope", "official").is_err());
        assert!(doctor_open("clone", "fork").is_err());
    }

    #[test]
    fn the_doctor_tells_missing_from_failed_and_unchecked() {
        let summary = doctor_summary(&[
            json!({"state":"ready"}),
            json!({"state":"unavailable"}),
            json!({"state":"error"}),
        ]);
        assert_eq!(
            summary["summary"]["text"],
            trf(
                "doctor.summary",
                &[("ready", "1"), ("limited", "0"), ("unavailable", "2"), ("unknown", "0")]
            )
        );
        let mut p = probes_all();
        p.inputs = Some(Ok(vec!["game_capture".into()]));
        p.filters = Some(Err(()));
        p.transitions = None;
        p.vendor.insert("aitum-multistream/get_outputs".into(), Err(true));
        p.vendor.insert("aitum-vertical-canvas/status".into(), Err(false));
        p.vendor.insert("aitum-stream-suite/get_canvas".into(), Err(true));
        p.vendor.insert(
            "sorayuki.multi_rtmp/list_targets".into(),
            Ok(json!({"targets": "oops"})),
        );
        let got = checks(&p);
        assert_eq!(
            got,
            [
                ("obs-websocket", Check::Ready),
                ("vertical", Check::Error),
                ("multistream", Check::Unavailable),
                ("suite", Check::Limited),
                ("clone", Check::Unavailable),
                ("masks", Check::Error),
                ("move", Check::Unknown),
                ("rtmp", Check::Limited),
            ]
        );
        // Advanced Masks whose fields don't match the adapter: limited, not ready.
        let mut p = probes_all();
        p.advanced_fields = Some(false);
        assert!(checks(&p).contains(&("masks", Check::Limited)));
        assert!(vendor_missing("Request failed: 604 No vendor was found by that name"));
        assert!(!vendor_missing("timed out"));
    }

    #[test]
    fn unchecked_rows_are_unknown_and_offline_says_so() {
        let rows = plugins_json(Some("never-checked"), false);
        assert_eq!(rows.len(), PLUGINS.len());
        assert!(rows.iter().all(|r| r["state"] == "unknown"));
        assert_eq!(rows[0]["evidence"][0]["key"], "doctor.offline");
        // Multi-RTMP also links its websocket fork.
        assert_eq!(
            rows.iter().find(|r| r["id"] == "rtmp").unwrap()["actions"]
                .as_array()
                .unwrap()
                .len(),
            3
        );
        assert_eq!(rows.iter().filter(|r| r["id"] != "obs-websocket").count(), 7);
    }

    fn layout() -> Value {
        json!({"items": [
            {"id": 1, "name": "Game capture", "kind": "game_capture", "category": "game", "private": true,
             "visible": true, "locked": false, "sourceWidth": 1920.0, "sourceHeight": 1080.0,
             "transform": {"positionX": 0.0, "positionY": 0.0, "scaleX": 1.0, "scaleY": 1.0, "rotation": 0.0,
                "sourceWidth": 1920.0, "sourceHeight": 1080.0, "boundsType": "OBS_BOUNDS_NONE"},
             "frame": {"x": 0.0, "y": 0.0, "width": 1920.0, "height": 1080.0}, "content": {}, "crop": {},
             "corners": [[0, 0], [1920, 0], [1920, 1080], [0, 1080]],
             "filters": [{"name": "Sharpen", "kind": "sharpness_filter_v2", "enabled": true}]},
            {"id": 2, "name": "Cam", "kind": "dshow_input", "category": "camera", "private": true,
             "visible": true, "locked": true, "sourceWidth": 640.0, "sourceHeight": 480.0,
             "transform": {"positionX": 100.0, "positionY": 100.0, "scaleX": 0.5, "scaleY": 0.5, "rotation": 0.0,
                "sourceWidth": 640.0, "sourceHeight": 480.0, "boundsType": "OBS_BOUNDS_NONE"},
             "corners": [[100, 100], [420, 100], [420, 340], [100, 340]], "filters": []},
            {"id": 3, "name": "Logo", "kind": "image_source", "category": "image", "private": true,
             "visible": true, "locked": false, "sourceWidth": 200.0, "sourceHeight": 100.0,
             "transform": {"positionX": 10.0, "positionY": 20.0, "scaleX": 1.0, "scaleY": 1.0, "rotation": 0.0,
                "sourceWidth": 200.0, "sourceHeight": 100.0, "boundsType": "OBS_BOUNDS_NONE"},
             "corners": [[10, 20], [210, 20], [210, 120], [10, 120]], "filters": [
                {"name": "Mask", "kind": "mask_filter_v2", "enabled": true}]}
        ]})
    }

    fn snap() -> Snap {
        let mut s = Snap {
            revision: 3,
            record: "stopped",
            replay: Some(false),
            virtual_cam: Some(true),
            studio_mode: Some(false),
            base: Some(masks::Size {
                width: 1920,
                height: 1080,
            }),
            ..Snap::default()
        };
        s.scenes = vec!["Game".into(), "Vertical".into()];
        s.program = Some("Game".into());
        s.inspected = Some("Game".into());
        s.layout = layout();
        s.mixer = vec![Channel {
            name: "Mic".into(),
            uuid: "mic-uuid".into(),
            kind: "pulse_input_capture".into(),
            muted: Some(false),
            volume_db: Some(-3.0),
            monitor: Some("off"),
            tracks: vec![1, 2],
            filters: vec![("Noise Gate".into(), "noise_gate_filter".into(), true)],
        }];
        s
    }

    fn lid(item: i64) -> String {
        oid("l", &["Game", &item.to_string()])
    }

    #[test]
    fn layers_are_topmost_first_with_badges_and_icons() {
        let s = snap();
        let list = layers(&s, &[("Game".into(), 3)]);
        let names: Vec<_> = list.iter().map(|l| l["name"].as_str().unwrap()).collect();
        assert_eq!(names, ["Logo", "Cam", "Game capture"]);
        assert_eq!(list[0]["badges"], json!(["masked"]));
        assert_eq!(list[1]["icon"], "camera");
        assert_eq!(list[2]["icon"], "monitor-play");
        assert_eq!(list[0]["index"], 0);
        // The owned cutout offers Remove; a locked layer can't be fitted.
        assert!(list[0]["actions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|a| a["id"] == "cutout.remove"));
        let fit = list[1]["actions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|a| a["id"] == "layer.fit")
            .unwrap();
        assert_eq!(fit["enabled"], false);
        // Nothing private: no setting, no path.
        let text = serde_json::to_string(&list).unwrap();
        assert!(!text.contains("inputSettings") && !text.contains("image_path"));
    }

    #[test]
    fn inactive_sources_use_their_bounds_then_canvas_size() {
        let item = json!({"category":"media","sourceWidth":0,"sourceHeight":0,"transform":{"boundsWidth":304,"boundsHeight":64}});
        assert_eq!(preview_size(&item, snap().base), Some((304, 64)));
        assert_eq!(
            preview_size(&json!({"category":"screen"}), snap().base),
            Some((1920, 1080))
        );
        assert!(preview_size(&json!({"category":"audio"}), snap().base).is_none());
    }

    #[test]
    fn scene_and_layer_removal_are_scoped_and_confirmed() {
        let mut s = snap();
        let off = oid("s", &["Vertical"]);
        let program = oid("s", &["Game"]);
        let yes = json!({"confirm":true});
        assert!(plan_command(&s, "scene.remove", &program, &yes).is_err());
        assert!(plan_command(&s, "scene.remove", &off, &json!({})).is_err());
        assert_eq!(
            plan_command(&s, "scene.remove", &off, &yes).unwrap()[0],
            ("RemoveScene", json!({"sceneName":"Vertical"}))
        );
        assert_eq!(
            plan_command(&s, "scene.rename", &off, &json!({"name":"New"})).unwrap()[0].1["newSceneName"],
            "New"
        );
        s.preview = Some("Vertical".into());
        assert!(plan_command(&s, "scene.remove", &off, &yes).is_err());
        assert!(plan_command(&s, "layer.remove", &lid(2), &yes).is_err());
        assert!(plan_command(&s, "layer.remove", &lid(3), &json!({})).is_err());
        assert_eq!(
            plan_command(&s, "layer.remove", &lid(3), &yes).unwrap()[0],
            ("RemoveSceneItem", json!({"sceneName":"Game","sceneItemId":3}))
        );
        assert_eq!(
            plan_command(&s, "layer.duplicate", &lid(1), &json!({})).unwrap()[0].0,
            "DuplicateSceneItem"
        );
        let mask = oid("f", &["Logo", "Mask"]);
        assert!(plan_command(&s, "filter.remove", &mask, &yes).is_err());
        assert_eq!(
            plan_command(
                &s,
                "filter.remove",
                &mask,
                &json!({"confirm":true,"sourceId":oid("i",&["Logo"])})
            )
            .unwrap()[0]
                .0,
            "RemoveSourceFilter"
        );
    }

    #[test]
    fn studio_styles_are_declared_choices_and_keep_the_overlay_marker() {
        let _guard = crate::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut config = crate::Config::default();
        let package = crate::examples::package("studio").unwrap();
        let (group, _) = crate::package::install(&mut config, &package).unwrap();
        let style = |s: &str| create::overlay(&config, &group, "chat.html", &json!({"style":s}));
        let source = style("Minecraft").unwrap();
        let url = source["url"].as_str().unwrap();
        assert!(url.contains("?streamerz=") && url.ends_with("&style=Minecraft"));
        assert!(style("Other").is_err());
        assert!(style("League&stage=1").is_err());
    }

    #[test]
    fn source_editor_changes_content_and_keeps_unrelated_settings() {
        let mut s = snap();
        let edit = |s: &Snap, v| plan_command(s, "layer.edit", &lid(3), &v);
        assert!(edit(&s, json!({"kind":"web","url":"https://example.org"})).is_err());
        let i = &mut s.layout["items"][2];
        i["kind"] = "color_source_v3".into();
        i["category"] = "color".into();
        let saved = edit(&s, json!({"kind":"color","color":"#224466"})).unwrap();
        assert_eq!(
            saved[0],
            (
                "SetInputSettings",
                json!({"inputName":"Logo","inputSettings":{"color":0xff664422u32},"overlay":true})
            )
        );
        assert!(edit(&s, json!({"kind":"color","color":"no"})).is_err());
        let r = plan_command(&s, "layer.rename", &lid(3), &json!({"name":"Brand"})).unwrap();
        assert_eq!(r[0].1, json!({"inputName":"Logo","newInputName":"Brand"}));
    }

    #[test]
    fn portrait_events_update_the_inspected_layer_on_the_right_canvas() {
        let mut s = snap();
        let mut v = snap();
        v.inspected = Some("Tall".into());
        s.portrait = Some(Box::new(v));
        SNAP.with_borrow_mut(|m| m.insert("events-portrait".into(), s));
        observe(
            "events-portrait",
            "SceneItemEnableStateChanged",
            &json!({"sceneName":"Tall","sceneItemId":1,"sceneItemEnabled":false}),
        );
        observe(
            "events-portrait",
            "SourceFilterEnableStateChanged",
            &json!({"sourceName":"Game capture","filterName":"Sharpen","filterEnabled":false}),
        );
        let s = SNAP.with_borrow_mut(|m| m.remove("events-portrait").unwrap());
        let v = s.portrait.unwrap();
        assert_eq!(v.layout["items"][0]["visible"], false);
        assert_eq!(s.layout["items"][0]["visible"], true);
        assert_eq!(v.layout["items"][0]["filters"][0]["enabled"], false);
        assert_eq!(s.layout["items"][0]["filters"][0]["enabled"], false);
    }

    fn linked_studio(conn: &str, native: Option<&[(&str, &str)]>) {
        let mut s = snap();
        s.generation = generation(conn);
        s.layout["sceneUuids"] = json!({"Game":"wide-id"});
        s.native_links = native.map(|n| n.iter().map(|(a, b)| ((*a).to_owned(), (*b).to_owned())).collect());
        let mut v = snap();
        v.canvas_uuid = Some("portrait".into());
        v.canvas_id = "v".into();
        v.base = Some(masks::Size {
            width: 1080,
            height: 1920,
        });
        v.layout["sceneUuids"] = json!({"Vertical":"vertical-id"});
        s.portrait = Some(Box::new(v));
        SNAP.with_borrow_mut(|m| m.insert(conn.into(), s));
    }

    fn switches(obs: &crate::ports::fakes::FakeObs) -> Vec<Value> {
        obs.requests("CallVendorRequest")
            .into_iter()
            .filter(|r| r["requestType"] == "switch_scene")
            .map(|r| r["requestData"]["scene"].clone())
            .collect()
    }

    #[test]
    fn an_obs_that_went_away_is_reconnecting_not_something_to_set_up() {
        use crate::core::status::{record_failure, Failure};
        let _lock = crate::TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        crate::engine::tests::run(async {
            let config: crate::Config =
                serde_json::from_value(json!({"obs": {"connections": [{"id": "gone", "name": "Main OBS"}]}})).unwrap();
            let engine = Engine::new(std::sync::Arc::new(tokio::sync::watch::channel(config).0), |_| {});
            assert_eq!(view(&engine, &[])["state"], "disconnected", "never tried");
            record_failure("obs:gone", Failure::Closed);
            let lost = view(&engine, &[]);
            assert_eq!(
                (&lost["state"], &lost["returning"]),
                (&json!("reconnecting"), &json!("Main OBS"))
            );
            // A wrong password is for a person to fix.
            record_failure("obs:gone", Failure::Handshake);
            assert_eq!(view(&engine, &[])["state"], "disconnected");
        });
    }

    #[test]
    fn scene_links_follow_program_by_uuid_in_one_request_and_never_switch_on_edit() {
        crate::engine::tests::run(async {
            let e = crate::engine::tests::engine(json!({"actions":[]}));
            let obs = Rc::new(crate::ports::fakes::FakeObs::default());
            obs.connected.set(true);
            e.set_obs(obs.clone());
            let conn = "test-linked";
            linked_studio(conn, None);
            let main = oid("s", &["Game"]);
            let mut data = json!({"connectionId":conn,"generation":generation(conn),"revision":3,"canvasId":"v","verticalId":oid("s",&["Vertical"])});
            // No Streamerz module in this OBS: the link is kept here.
            assert_eq!(links::set(&e, conn, &main, &data).await.unwrap()["native"], false);
            assert!(obs.requests("CallVendorRequest").is_empty());
            obs.answer("CallVendorRequest", json!({"responseData":{"success":true}}));
            for id in ["other", "wide-id"] {
                program_changed(&e, conn, &json!({"sceneUuid":id}));
                tokio::task::yield_now().await;
            }
            // The name the studio holds, straight away: no scene list, no second look at the program.
            assert_eq!(switches(&obs), [json!("Vertical")]);
            assert!(obs.requests("GetSceneList").is_empty() && obs.requests("GetCurrentProgramScene").is_empty());

            // Renamed while the Stream page was closed: Aitum refuses the old name, the list has the new one.
            obs.answer("CallVendorRequest", json!({"responseData":{"success":false}}));
            obs.answer(
                "GetSceneList",
                json!({"scenes":[{"sceneName":"Renamed","sceneUuid":"vertical-id"}]}),
            );
            program_changed(&e, conn, &json!({"sceneUuid":"wide-id"}));
            for _ in 0..4 {
                tokio::task::yield_now().await;
            }
            assert_eq!(switches(&obs)[1..], [json!("Vertical"), json!("Renamed")]);
            assert_eq!(
                NOTE.with_borrow_mut(Option::take),
                Some(tr("studio.link_failed").into())
            );

            // A quick second change wins: the first one's switch never lands after it.
            obs.answer("CallVendorRequest", json!({"responseData":{"success":true}}));
            let before = switches(&obs).len();
            program_changed(&e, conn, &json!({"sceneUuid":"wide-id"}));
            program_changed(&e, conn, &json!({"sceneUuid":"other"}));
            tokio::task::yield_now().await;
            assert_eq!(switches(&obs).len(), before);

            // An assistant's own spelling links too; a missing vertical scene is named as such.
            let spelled = json!({"connectionId":conn,"generation":generation(conn),"revision":3,
                "verticalCanvasId":"v","verticalSceneId":oid("s",&["Vertical"]),"mainSceneId":main});
            assert_eq!(links::set(&e, conn, "", &spelled).await.unwrap()["linked"], true);
            let missing = json!({"connectionId":conn,"generation":generation(conn),"revision":3,"canvasId":"v"});
            assert_eq!(
                links::set(&e, conn, &main, &missing).await.unwrap_err(),
                tr("studio.link_needs_vertical")
            );
            data["verticalId"] = Value::Null;
            links::set(&e, conn, &main, &data).await.unwrap();
            program_changed(&e, conn, &json!({"sceneUuid":"wide-id"}));
            tokio::task::yield_now().await;
            assert_eq!(switches(&obs).len(), before);
            SNAP.with_borrow_mut(|m| m.remove(conn));
        });
    }

    #[test]
    fn with_the_module_a_link_is_aitums_own_and_obs_switches_it() {
        crate::engine::tests::run(async {
            let e = crate::engine::tests::engine(json!({"actions":[]}));
            let obs = Rc::new(crate::ports::fakes::FakeObs::default());
            obs.connected.set(true);
            e.set_obs(obs.clone());
            let conn = "test-native";
            linked_studio(conn, Some(&[]));
            let main = oid("s", &["Game"]);
            let mut data = json!({"connectionId":conn,"generation":generation(conn),"revision":3,"canvasId":"v","verticalId":oid("s",&["Vertical"])});
            obs.answer(
                "CallVendorRequest#streamerz/scene_link",
                json!({"responseData":{"state":"ready","scene":"Vertical"}}),
            );
            assert_eq!(
                links::set(&e, conn, &main, &data).await.unwrap(),
                json!({"linked":true,"native":true})
            );
            let asked = obs.requests("CallVendorRequest");
            assert_eq!(
                asked[0]["requestData"],
                json!({"sceneUuid":"wide-id","width":1080,"height":1920,"scene":"Vertical"})
            );
            // Kept in OBS only, shown as OBS's own, and never switched a second time from here.
            assert!(e.config().window.studio_view.scene_links.is_empty());
            let shown = SNAP.with_borrow(|m| links::model(&e, conn, &m[conn]));
            assert_eq!(
                shown,
                [json!({"main":main,"vertical":oid("s",&["Vertical"]),"canvasId":"v","native":true})]
            );
            program_changed(&e, conn, &json!({"sceneUuid":"wide-id"}));
            tokio::task::yield_now().await;
            assert!(switches(&obs).is_empty());

            // Unlinking clears it in OBS.
            obs.answer(
                "CallVendorRequest#streamerz/scene_link",
                json!({"responseData":{"state":"ready","scene":""}}),
            );
            data["verticalId"] = Value::Null;
            assert_eq!(links::set(&e, conn, &main, &data).await.unwrap()["native"], true);
            assert_eq!(obs.requests("CallVendorRequest")[1]["requestData"]["scene"], "");
            assert!(SNAP.with_borrow(|m| links::model(&e, conn, &m[conn])).is_empty());

            // OBS refusing the link (its vertical scene went away there) leaves Streamerz's own.
            obs.answer(
                "CallVendorRequest#streamerz/scene_link",
                json!({"responseData":{"state":"no_vertical"}}),
            );
            data["verticalId"] = json!(oid("s", &["Vertical"]));
            assert_eq!(links::set(&e, conn, &main, &data).await.unwrap()["native"], false);
            assert_eq!(e.config().window.studio_view.scene_links.len(), 1);
            data["adopt"] = json!(true);
            obs.answer(
                "CallVendorRequest#streamerz/scene_adopt",
                json!({"responseData":{"state":"conflict"}}),
            );
            assert!(links::set(&e, conn, &main, &data).await.is_err());
            assert_eq!(e.config().window.studio_view.scene_links.len(), 1);
            obs.answer(
                "CallVendorRequest#streamerz/scene_adopt",
                json!({"responseData":{"state":"ready","scene":"Vertical"}}),
            );
            assert_eq!(links::set(&e, conn, &main, &data).await.unwrap()["native"], true);
            assert!(e.config().window.studio_view.scene_links.is_empty());
            assert!(links::set(&e, conn, &main, &data).await.is_err());
            SNAP.with_borrow_mut(|m| m.remove(conn));
        });
    }

    #[test]
    fn a_new_or_renamed_vertical_scene_shows_in_obs_with_its_links() {
        crate::engine::tests::run(async {
            let obs = crate::ports::fakes::FakeObs::default();
            let conn = "test-aitum";
            let asked = || obs.requests("CallVendorRequest").len();
            linked_studio(conn, None);
            links::show_in_obs(&obs, conn).await;
            assert_eq!(asked(), 0, "without the module nothing is asked");
            linked_studio(conn, Some(&[("wide-id", "Vertical"), ("other-id", "Other")]));
            links::show_in_obs(&obs, conn).await;
            links::show_in_obs(&obs, conn).await;
            assert_eq!(asked(), 1, "asked once for the same scenes");
            SNAP.with_borrow_mut(|m| {
                let v = m.get_mut(conn).unwrap().portrait.as_mut().unwrap();
                v.scenes.push("Vertical New".into());
            });
            links::show_in_obs(&obs, conn).await;
            assert_eq!(obs.requests("CallVendorRequest")[1]["requestType"], "aitum_refresh");
            links::renamed(&obs, conn, "Vertical", "Tall").await;
            let last = obs.requests("CallVendorRequest");
            assert_eq!(last.len(), 3, "only the links to the renamed scene change");
            assert_eq!(
                last[2]["requestData"],
                json!({"sceneUuid":"wide-id","width":1080,"height":1920,"scene":"Tall"})
            );
            SNAP.with_borrow_mut(|m| m.remove(conn));
        });
    }

    #[test]
    fn aitums_links_are_read_with_the_studio_only_when_the_module_answers() {
        crate::engine::tests::run(async {
            let obs = crate::ports::fakes::FakeObs::default();
            let size = masks::Size {
                width: 1080,
                height: 1920,
            };
            assert_eq!(links::native(&obs, "c", size).await, None);
            obs.answer(
                "CallVendorRequest#streamerz/scene_links",
                json!({"responseData":{"state":"ready","links":[{"sceneUuid":"wide-id","sceneName":"Game","scene":"Vertical"}]}}),
            );
            let read = links::native(&obs, "c", size).await.unwrap();
            assert_eq!(read.get("wide-id").map(String::as_str), Some("Vertical"));
            assert_eq!(
                obs.requests("CallVendorRequest")[1]["requestData"],
                json!({"width":1080,"height":1920})
            );
            obs.answer(
                "CallVendorRequest#streamerz/scene_links",
                json!({"responseData":{"state":"unsupported"}}),
            );
            assert_eq!(links::native(&obs, "c", size).await, None);
        });
    }

    #[test]
    fn creation_only_targets_the_inspected_scene() {
        let mut s = snap();
        s.inspected = Some("Vertical".into());
        let scene = plan_command(&s, "scene.create", "", &json!({"name":" New "})).unwrap();
        assert_eq!(scene, vec![("CreateScene", json!({"sceneName":"New"}))]);
        for name in ["", "Game", "   "] {
            assert!(plan_command(&s, "scene.create", "", &json!({"name":name})).is_err());
        }
        let make = |v| plan_command(&s, "layer.create", "", &v);
        let color = make(json!({"kind":"color","name":"Sea","color":"#112233"})).unwrap();
        assert_eq!(color[0].0, "CreateInput");
        assert_eq!(color[0].1["sceneName"], "Vertical");
        assert_eq!(color[0].1["inputSettings"]["color"], 0xff332211u32);
        let text = make(json!({"kind":"text","name":"Score","text":"012"})).unwrap();
        assert_eq!(text[0].1["inputSettings"]["text"], "012");
        assert!(make(json!({"kind":"web","name":"bad","url":"file:///tmp/secret"})).is_err());
        assert!(make(json!({"kind":"unknown","name":"anything"})).is_err());
        assert!(make(json!({"kind":"image","name":"bad","path":"missing.png"})).is_err());
        assert!(make(json!({"kind":"existing","sourceId":"no"})).is_err());
        s.inputs.push(("Cam".into(), "v4l2_input".into()));
        let reuse = plan_command(
            &s,
            "layer.create",
            "",
            &json!({"kind":"existing","sourceId":oid("i",&["Cam"])}),
        )
        .unwrap();
        assert_eq!(reuse[0].0, "CreateSceneItem");
        assert_eq!(reuse[0].1["sourceName"], "Cam");
    }

    #[test]
    fn scene_commands_follow_studio_mode() {
        let mut s = snap();
        let id = oid("s", &["Vertical"]);
        let got = plan_command(&s, "scene.activate", &id, &json!({"target": "program"})).unwrap();
        assert_eq!(got, [("SetCurrentProgramScene", json!({"sceneName": "Vertical"}))]);
        assert!(plan_command(&s, "scene.activate", &id, &json!({"target": "preview"})).is_err());
        s.studio_mode = Some(true);
        let got = plan_command(&s, "scene.activate", &id, &json!({"target": "preview"})).unwrap();
        assert_eq!(got[0].0, "SetCurrentPreviewScene");
        // A stale revision is refused.
        assert!(plan_command(&s, "scene.activate", &id, &json!({"target": "program", "revision": 1})).is_err());
        // The take needs a preview and no transition in progress.
        assert!(plan_command(&s, "studio.transition", "", &json!({})).is_err());
        s.preview = Some("Vertical".into());
        assert_eq!(
            plan_command(&s, "studio.transition", "", &json!({})).unwrap()[0].0,
            "TriggerStudioModeTransition"
        );
        s.transitioning = Some(true);
        assert!(plan_command(&s, "studio.transition", "", &json!({})).is_err());
    }

    #[test]
    fn transport_commands_check_the_current_state() {
        let mut s = snap();
        assert_eq!(
            plan_command(&s, "studio.record", "", &json!({"enabled": true})).unwrap()[0].0,
            "StartRecord"
        );
        assert!(plan_command(&s, "studio.record", "", &json!({"enabled": false})).is_err());
        assert!(plan_command(&s, "studio.pause", "", &json!({"enabled": true})).is_err());
        s.record = "recording";
        assert_eq!(
            plan_command(&s, "studio.pause", "", &json!({"enabled": true})).unwrap()[0].0,
            "PauseRecord"
        );
        // A replay is saved only while the buffer runs, and never starts it.
        assert!(plan_command(&s, "studio.saveReplay", "", &json!({})).is_err());
        s.replay = Some(true);
        assert_eq!(
            plan_command(&s, "studio.saveReplay", "", &json!({})).unwrap()[0].0,
            "SaveReplayBuffer"
        );
        s.pending.push("studio.saveReplay".into());
        assert!(plan_command(&s, "studio.saveReplay", "", &json!({})).is_err());
        assert_eq!(
            plan_command(&s, "studio.virtualCam", "", &json!({"enabled": false})).unwrap()[0].0,
            "StopVirtualCam"
        );
        s.virtual_cam = None;
        assert!(plan_command(&s, "studio.virtualCam", "", &json!({"enabled": true})).is_err());
        assert!(plan_command(&s, "studio.record", "", &json!({})).is_err());
    }

    #[test]
    fn layer_commands_resolve_the_exact_item_and_respect_the_lock() {
        let s = snap();
        let got = plan_command(&s, "layer.visible", &lid(3), &json!({"enabled": false})).unwrap();
        assert_eq!(
            got,
            [(
                "SetSceneItemEnabled",
                json!({"sceneName": "Game", "sceneItemId": 3, "sceneItemEnabled": false})
            )]
        );
        let moved = plan_command(
            &s,
            "layer.transform",
            &lid(3),
            &json!({"op": "move", "dx": 10, "dy": 0}),
        )
        .unwrap();
        assert_eq!(
            moved[0].1["sceneItemTransform"],
            json!({"positionX": 20.0, "positionY": 20.0})
        );
        // Locked: no transform at all, keyboard or not.
        assert!(plan_command(&s, "layer.transform", &lid(2), &json!({"op": "move", "dx": 1, "dy": 0})).is_err());
        let centred = plan_command(&s, "layer.center", &lid(3), &json!({})).unwrap();
        assert_eq!(
            centred[0].1["sceneItemTransform"],
            json!({"positionX": 860.0, "positionY": 490.0})
        );
        let fit = plan_command(&s, "layer.fit", &lid(3), &json!({})).unwrap();
        let t = &fit[0].1["sceneItemTransform"];
        assert!((t["scaleX"].as_f64().unwrap() - 9.6).abs() < 1e-9);
        // Only known numeric fields go in a patch; crops are whole pixels.
        assert!(plan_command(
            &s,
            "layer.transform",
            &lid(3),
            &json!({"op": "patch", "patch": {"boundsType": 1}})
        )
        .is_err());
        assert!(plan_command(
            &s,
            "layer.transform",
            &lid(3),
            &json!({"op": "patch", "patch": {"cropLeft": -1}})
        )
        .is_err());
        let p = plan_command(
            &s,
            "layer.transform",
            &lid(3),
            &json!({"op": "patch", "patch": {"rotation": 90}}),
        )
        .unwrap();
        assert_eq!(p[0].1["sceneItemTransform"], json!({"rotation": 90}));
        // The window counts from the top: Logo (top) can't go up, it can go down.
        assert!(plan_command(&s, "layer.up", &lid(3), &json!({})).is_err());
        assert_eq!(
            plan_command(&s, "layer.down", &lid(3), &json!({})).unwrap()[0].1["sceneItemIndex"],
            1
        );
        assert_eq!(
            plan_command(&s, "layer.reorder", &lid(1), &json!({"index": 0})).unwrap()[0].1["sceneItemIndex"],
            2
        );
        assert!(plan_command(&s, "layer.visible", "lnothing", &json!({"enabled": true})).is_err());
    }

    #[test]
    fn filter_presets_target_only_the_resolved_source() {
        let s = snap();
        let make = |v: Value| plan_command(&s, "filter.create", &lid(1), &v);
        for preset in create::presets() {
            let req = make(json!({"name":"Look","preset":preset["id"],"sourceName":"Cam"})).unwrap();
            assert_eq!(req[0].0, "CreateSourceFilter");
            assert_eq!(req[0].1["sourceName"], "Game capture");
            assert_eq!(req[0].1["filterKind"], "color_filter_v2");
        }
        assert!(make(json!({"name":"Sharpen","preset":"mono"})).is_err());
        assert!(make(json!({"name":"Look","preset":"unknown"})).is_err());
        assert!(make(json!({"name":"Look","preset":"mono","revision":2})).is_err());
    }

    #[test]
    fn mixer_and_filter_commands_validate_their_values() {
        let s = snap();
        let a = oid("a", &["Mic"]);
        assert_eq!(
            plan_command(&s, "mixer.volume", &a, &json!({"volumeDb": -6.04})).unwrap()[0].1,
            json!({"inputName": "Mic", "inputVolumeDb": -6.0})
        );
        assert!(plan_command(&s, "mixer.volume", &a, &json!({"volumeDb": 40})).is_err());
        assert_eq!(
            plan_command(&s, "mixer.monitor", &a, &json!({"monitor": "only"})).unwrap()[0].1["monitorType"],
            "OBS_MONITORING_TYPE_MONITOR_ONLY"
        );
        assert!(plan_command(&s, "mixer.monitor", &a, &json!({"monitor": "loud"})).is_err());
        assert_eq!(
            plan_command(&s, "mixer.mute", &a, &json!({"muted": true})).unwrap()[0].0,
            "SetInputMute"
        );
        let f = oid("f", &["Mic", "Noise Gate"]);
        assert_eq!(
            plan_command(&s, "filter.enabled", &f, &json!({"enabled": false})).unwrap()[0].1,
            json!({"sourceName": "Mic", "filterName": "Noise Gate", "filterEnabled": false})
        );
        let layer_filter = oid("f", &["Game capture", "Sharpen"]);
        assert!(plan_command(&s, "filter.enabled", &layer_filter, &json!({"enabled": false})).is_ok());
        let mixer = mixer_json(&s);
        assert_eq!(mixer[0]["vodIncluded"], Value::Null);
        let mut s2 = s.clone();
        s2.vod_track = Some(3);
        assert_eq!(mixer_json(&s2)[0]["vodIncluded"], false);
    }

    #[test]
    fn events_patch_the_snapshot_and_a_profile_change_drops_it() {
        let conn = "obs-event-test";
        test_snapshot(conn, layout());
        observe(conn, "StudioModeStateChanged", &json!({"studioModeEnabled": true}));
        observe(
            conn,
            "SceneItemEnableStateChanged",
            &json!({"sceneName": "Game", "sceneItemId": 2, "sceneItemEnabled": false}),
        );
        observe(
            conn,
            "RecordStateChanged",
            &json!({"outputState": "OBS_WEBSOCKET_OUTPUT_STARTED"}),
        );
        let s = SNAP.with_borrow(|s| s.get(conn).cloned()).unwrap();
        assert_eq!(s.studio_mode, Some(true));
        assert_eq!(s.record, "recording");
        assert_eq!(s.layout["items"][1]["visible"], false);
        observe(conn, "SceneItemCreated", &json!({}));
        assert!(SNAP.with_borrow(|s| s[conn].stale));
        let before = generation(conn);
        observe(conn, "CurrentSceneCollectionChanged", &json!({}));
        assert_eq!(generation(conn), before + 1);
        assert!(SNAP.with_borrow(|s| s.get(conn).is_none()));
    }

    #[test]
    fn the_public_model_never_holds_pictures_or_settings() {
        let s = snap();
        let c = Conn {
            id: "c1".into(),
            name: "OBS".into(),
            local: true,
        };
        let all = json!({
            "canvases": canvases_json(&s, &[], &[json!({"canvasUuid": "u1", "canvasName": "Portrait", "canvasWidth": 1080, "canvasHeight": 1920})]),
            "mixer": mixer_json(&s), "telemetry": telemetry_json(&s), "transport": transport_json(&s, &c),
            "inputs": inputs_json(&s),
        })
        .to_string();
        for secret in [
            "imageData",
            "data:image",
            "inputSettings",
            "image_path",
            "GetSourceScreenshot",
        ] {
            assert!(!all.contains(secret), "{secret}");
        }
        let canvases = canvases_json(
            &s,
            &[],
            &[json!({"canvasUuid": "u1", "canvasName": "Portrait", "canvasWidth": 1080, "canvasHeight": 1920})],
        );
        assert_eq!(canvases.len(), 2);
        assert_eq!(canvases[1]["vertical"], true);
        assert_eq!(canvases[1]["sceneAccess"], "none");
    }

    #[test]
    fn a_wizard_draft_starts_from_the_layer_and_validates_each_edit() {
        let mut s = snap();
        s.inputs = vec![("Game capture".into(), "game_capture".into())];
        let mut d = Draft {
            id: "d1".into(),
            revision: 0,
            step: 1,
            connection: "c1".into(),
            canvas: "main".into(),
            generation: 1,
            source: None,
            scene: None,
            camera: false,
            profile: None,
            recipe: None,
            plan: None,
            error: None,
            notes: Vec::new(),
        };
        edit_draft(
            &mut d,
            &s,
            &json!({"sourceId": oid("i", &["Game capture"]), "sceneId": oid("s", &["Vertical"])}),
        )
        .unwrap();
        let r = d.recipe.clone().unwrap();
        assert_eq!(r.region_preset, masks::RegionPreset::MinimapBr);
        assert_eq!(d.scene.as_deref(), Some("Vertical"));
        edit_draft(&mut d, &s, &json!({"shapeKind": "circle"})).unwrap();
        let r = d.recipe.clone().unwrap();
        assert_eq!(r.region.width, r.region.height);
        assert!(edit_draft(
            &mut d,
            &s,
            &json!({"region": {"x": 1900, "y": 0, "width": 100, "height": 10}})
        )
        .is_err());
        assert_eq!(d.recipe.as_ref().unwrap().region, r.region);
        edit_draft(&mut d, &s, &json!({"step": 3})).unwrap();
        assert_eq!(d.step, 3);
        assert!(edit_draft(&mut d, &s, &json!({"step": 4})).is_err());
    }

    #[test]
    fn a_scene_read_waits_for_the_previous_event_read() {
        crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(json!({"actions":[]}));
            let obs = Rc::new(crate::ports::fakes::FakeObs::default());
            obs.connected.set(true);
            engine.set_obs(obs.clone());
            let gate = READING.with(Rc::clone);
            let event = gate.lock().await;
            let queued = tokio::task::spawn_local(async move {
                refresh(&engine).await;
            });
            tokio::task::yield_now().await;
            assert!(!queued.is_finished());
            assert!(obs.requests("GetVersion").is_empty());
            drop(event);
            queued.await.unwrap();
            // Plugin Doctor also reads GetVersion on a new connection.
            assert!(!obs.requests("GetVersion").is_empty());
        });
    }

    #[test]
    fn meter_reads_are_bounded_stereo_and_cancelled_on_hide() {
        crate::engine::tests::run(async {
            visible(true);
            SNAP.with_borrow_mut(|all| all.insert("meters".into(), snap()));
            let pending = tokio::task::spawn_local(window_read(std::future::pending::<()>()));
            let subscription = meter_subscription();
            let read = tokio::task::spawn_local(next_meter("meters".into()));
            tokio::task::yield_now().await;
            assert_eq!(subscription.borrow().as_deref(), Some("meters"));
            let raw = serde_json::value::RawValue::from_string(
                r#"[{"inputName":"Mic","inputLevelsMul":[[0.001,0.01,0.01],[0.1,1,1]]}]"#.into(),
            )
            .unwrap();
            meter_event("other", &raw);
            assert!(!read.is_finished());
            meter_event("meters", &raw);
            assert_eq!(read.await.unwrap().unwrap()["levels"], "0055aaff");
            let read = tokio::task::spawn_local(next_meter("meters".into()));
            tokio::task::yield_now().await;
            meter_event("meters", &raw);
            assert!(!read.is_finished());
            visible(false);
            assert!(subscription.borrow().is_none());
            assert!(pending.await.unwrap().is_none());
            assert!(read.await.unwrap().unwrap()["levels"].is_null());
            assert!(METERS.with_borrow(|m| m.levels.is_empty()));
        });
    }

    #[test]
    fn studio_brief_omits_arbitrary_names_settings_and_plugin_details() {
        let mut s = snap();
        s.layout["items"][0]["name"] = "/sensitive/capture".into();
        s.layout["items"][0]["transform"]["sourceWidth"] = "sensitive".into();
        s.layout["items"][1]["overlay"] = json!({"page":"?key=sensitive"});
        let p = json!({"id":"clone","state":"ready","version":"sensitive"});
        let brief = studio_brief(Some(&s), &lid(1), &[p]);
        assert_eq!(brief["layers"][0]["selected"], true);
        assert_eq!(brief["layers"][0]["layerId"], lid(1));
        assert_eq!(brief["layers"][0]["enabledFilters"], 1);
        assert_eq!(brief["inspectingProgram"], true);
        assert_eq!(brief["doctor"][0]["state"], "ready");
        assert!(!brief.to_string().contains("sensitive"));
    }

    #[test]
    fn an_assistant_creates_scenes_from_an_old_reading_and_is_told_the_new_revision_otherwise() {
        crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(json!({"actions":[]}));
            let obs = Rc::new(crate::ports::fakes::FakeObs::default());
            obs.connected.set(true);
            obs.answer("CreateScene", json!({}));
            engine.set_obs(obs.clone());
            let mut s = snap();
            s.generation = generation("default");
            s.canvas_id = "main".into();
            s.revision = 9;
            let generation = s.generation;
            SNAP.with_borrow_mut(|all| all.insert("default".into(), s));
            let rename =
                json!({"revision":3,"connectionId":"default","generation":generation,"canvasId":"main","name":"Other"});
            let error = run_inner(&engine, "scene.rename", &oid("s", &["Scene"]), &rename, "mcp")
                .await
                .unwrap_err();
            assert!(error.contains("stream_studio") && error.contains('9'), "{error}");
            let error = run_inner(&engine, "scene.rename", &oid("s", &["Scene"]), &rename, "window")
                .await
                .unwrap_err();
            assert_eq!(error, tr("studio.changed"));
            let old =
                json!({"revision":3,"connectionId":"default","generation":generation,"canvasId":"main","name":"BRB"});
            let _ = run_inner(&engine, "scene.create", "", &old, "mcp").await;
            assert_eq!(obs.requests("CreateScene").len(), 1);
            // Only what matters said: the rest comes from the studio as it is now.
            let bare = super::filled_in(&engine, &json!({"canvasId":"main","name":"Ending"}));
            assert_eq!(bare["generation"], generation);
            assert!(bare["revision"].is_u64());
            assert!(bare["requestId"].as_str().is_some_and(|id| id.starts_with("auto-")));
            assert_eq!(super::filled_in(&engine, &old)["revision"], 3);
            visible(false);
        });
    }

    #[test]
    fn an_assistant_layer_change_inspects_its_scene_only_when_the_studio_looks_elsewhere() {
        crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(json!({"actions":[]}));
            let obs = Rc::new(crate::ports::fakes::FakeObs::default());
            obs.connected.set(true);
            engine.set_obs(obs.clone());
            let mut s = snap();
            s.generation = generation("look");
            s.inspected = Some("Scene".into());
            SNAP.with_borrow_mut(|all| all.insert("look".into(), s));
            let here = json!({"connectionId":"look","canvasId":"main","sceneId":oid("s", &["Scene"]),"revision":1});
            let same = inspecting(&engine, "layer.create", here.clone(), "mcp").await.unwrap();
            assert_eq!(same, here);
            let nowhere = json!({"connectionId":"look","canvasId":"main"});
            assert_eq!(
                inspecting(&engine, "layer.create", nowhere.clone(), "mcp")
                    .await
                    .unwrap(),
                nowhere,
                "the scene looked at is where it goes"
            );
            SNAP.with_borrow_mut(|all| all.get_mut("look").unwrap().inspected = None);
            assert_eq!(
                inspecting(&engine, "layer.create", nowhere, "mcp").await.unwrap_err(),
                tr("studio.layer_needs_scene")
            );
            SNAP.with_borrow_mut(|all| all.get_mut("look").unwrap().inspected = Some("Scene".into()));
            let other = json!({"connectionId":"look","canvasId":"main","sceneId":oid("s", &["Nowhere"])});
            assert!(inspecting(&engine, "layer.create", other.clone(), "mcp").await.is_err());
            assert_eq!(
                inspecting(&engine, "scene.create", other.clone(), "mcp").await.unwrap(),
                other
            );
            SNAP.with_borrow_mut(|all| all.remove("look"));
        });
    }

    #[test]
    fn absolute_volume_release_survives_its_echo_but_rejects_a_changed_source() {
        crate::engine::tests::run(async {
            let engine = crate::engine::tests::engine(json!({"actions":[]}));
            let obs = Rc::new(crate::ports::fakes::FakeObs::default());
            obs.connected.set(true);
            obs.answer("SetInputVolume", json!({}));
            engine.set_obs(obs.clone());
            let mut s = snap();
            s.generation = generation("default");
            s.canvas_id = "main".into();
            let value = json!({"revision":3,"connectionId":"default","generation":s.generation,"intermediate":false,"volumeDb":-6});
            SNAP.with_borrow_mut(|all| all.insert("default".into(), s));
            let id = oid("a", &["Mic"]);
            observe(
                "default",
                "InputVolumeChanged",
                &json!({"inputName":"Mic","inputVolumeDb":-3}),
            );
            assert!(run_inner(&engine, "mixer.volume", &id, &value, "mcp").await.is_err());
            run_inner(&engine, "mixer.volume", &id, &value, "window").await.unwrap();
            observe("default", "InputRemoved", &json!({"inputName":"Mic"}));
            assert!(run_inner(&engine, "mixer.volume", &id, &value, "window").await.is_err());
            assert_eq!(obs.requests("SetInputVolume").len(), 1);
            visible(false);
        });
    }

    #[test]
    fn final_drag_reads_back_one_layer_and_rebuilds_the_frame() {
        crate::engine::tests::run(async {
            visible(true);
            let engine = crate::engine::tests::engine(json!({"actions":[]}));
            let obs = Rc::new(crate::ports::fakes::FakeObs::default());
            obs.connected.set(true);
            obs.answer("SetSceneItemTransform", json!({}));
            engine.set_obs(obs.clone());
            let mut s = snap();
            s.generation = generation("default");
            s.canvas_id = "main".into();
            let mut transform = s.layout["items"][2]["transform"].clone();
            transform["positionX"] = 80.into();
            obs.answer("GetSceneItemTransform", json!({"sceneItemTransform":transform}));
            let value = json!({"revision":3,"connectionId":"default","generation":s.generation,"intermediate":false,
                "sceneId":oid("s",&["Game"]),"op":"patch","patch":{"positionX":80}});
            SNAP.with_borrow_mut(|all| all.insert("default".into(), s));
            run_inner(&engine, "layer.transform", &lid(3), &value, "window")
                .await
                .unwrap();
            assert_eq!(obs.requests("GetSceneItemTransform").len(), 1);
            assert!(obs.requests("GetSceneList").is_empty());
            SNAP.with_borrow(|all| assert_eq!(all["default"].layout["items"][2]["frame"]["x"].as_f64(), Some(80.)));
            visible(false);
        });
    }

    #[test]
    fn an_arrow_move_after_its_own_echo_lands_on_the_new_position() {
        crate::engine::tests::run(async {
            visible(true);
            let engine = crate::engine::tests::engine(json!({"actions":[]}));
            let obs = Rc::new(crate::ports::fakes::FakeObs::default());
            obs.connected.set(true);
            obs.answer("SetSceneItemTransform", json!({}));
            engine.set_obs(obs.clone());
            let mut s = snap();
            s.generation = generation("default");
            s.canvas_id = "main".into();
            let mut moved = s.layout["items"][2]["transform"].clone();
            let x = moved["positionX"].as_f64().unwrap_or_default();
            moved["positionX"] = (x + 1.).into();
            obs.answer("GetSceneItemTransform", json!({"sceneItemTransform": moved}));
            SNAP.with_borrow_mut(|all| all.insert("default".into(), s));
            // The window still has revision 3 when it sends the next held-key move.
            let value = json!({"revision":3,"connectionId":"default","generation":generation("default"),
                "intermediate":false,"sceneId":oid("s",&["Game"]),"op":"move","dx":1,"dy":0});
            run_inner(&engine, "layer.transform", &lid(3), &value, "window")
                .await
                .unwrap();
            run_inner(&engine, "layer.transform", &lid(3), &value, "window")
                .await
                .unwrap();
            let sent = obs.requests("SetSceneItemTransform");
            assert_eq!(sent.len(), 2);
            assert_eq!(sent[1]["sceneItemTransform"]["positionX"].as_f64(), Some(x + 2.));
            // Not across a change of layers.
            observe(
                "default",
                "SceneItemRemoved",
                &json!({"sceneName":"Game","sceneItemId":9}),
            );
            assert!(run_inner(&engine, "layer.transform", &lid(3), &value, "window")
                .await
                .is_err());
            visible(false);
        });
    }

    #[test]
    fn transform_shortcuts_respect_lock_and_crop_must_leave_pixels() {
        let s = snap();
        for op in ["reset", "stretch", "flipX", "flipY"] {
            let cmd = json!({"op":op});
            assert!(plan_command(&s, "layer.transform", &lid(2), &cmd).is_err());
            assert_eq!(
                plan_command(&s, "layer.transform", &lid(3), &cmd).unwrap()[0].0,
                "SetSceneItemTransform"
            );
        }
        let crop = json!({"op":"patch","patch":{"cropLeft":150,"cropRight":50}});
        assert!(plan_command(&s, "layer.transform", &lid(3), &crop).is_err());
    }

    /// Answers as OBS 33.0.3 with obs-websocket 5.7.6 and Aitum Vertical 1.6.7 did when probed: the
    /// vertical canvas's size sits in `canvasVideoSettings`, its scenes are found only with its
    /// `canvasUuid`, inputs only without it, and Aitum alone knows the scene it shows.
    #[derive(Default)]
    struct Obs33 {
        calls: RefCell<Vec<(String, Value)>>,
    }

    const VERTICAL: &str = "5bfa2676-97fb-4a9a-9b86-7845fdf041c0";

    impl ObsPort for Obs33 {
        fn send_request<'a>(
            &'a self,
            _: Option<&'a str>,
            kind: &'a str,
            data: Value,
        ) -> crate::ports::Fut<'a, Result<Value, String>> {
            self.calls.borrow_mut().push((kind.into(), data.clone()));
            let on_vertical = data["canvasUuid"] == VERTICAL;
            let camera = json!({"sceneItemId": 1, "sceneItemIndex": 0, "sourceName": "Cam", "inputKind": "v4l2_input",
                "sourceType": "OBS_SOURCE_TYPE_INPUT", "sceneItemEnabled": true, "sceneItemLocked": false,
                "sceneItemTransform": {"positionX": 0.0, "positionY": 0.0, "scaleX": 1.0, "scaleY": 1.0, "rotation": 0.0,
                    "sourceWidth": 1090.0, "sourceHeight": 613.0, "width": 1090.0, "height": 613.0, "alignment": 5,
                    "boundsType": "OBS_BOUNDS_NONE", "cropLeft": 0, "cropRight": 0, "cropTop": 0, "cropBottom": 0}});
            let answer = match kind {
                "GetVideoSettings" => Ok(json!({"baseWidth": 1920, "baseHeight": 1080, "outputWidth": 1280,
                    "outputHeight": 720, "fpsNumerator": 30, "fpsDenominator": 1})),
                "GetCanvasList" => Ok(json!({"canvases": [
                    {"canvasName": "Main", "canvasUuid": "6c69626f-6273-4c00-9d88-c5136d61696e",
                     "canvasFlags": {"MAIN": true}, "canvasVideoSettings": {"baseWidth": 1920, "baseHeight": 1080}},
                    {"canvasName": "Aitum Vertical", "canvasUuid": VERTICAL,
                     "canvasFlags": {"MAIN": false}, "canvasVideoSettings": {"baseWidth": 1080, "baseHeight": 1920}}]})),
                "GetSceneList" if on_vertical => Ok(json!({"currentProgramSceneName": null,
                    "scenes": [{"sceneIndex": null, "sceneName": "Vertical Scene"}]})),
                "GetSceneList" => Ok(
                    json!({"currentProgramSceneName": "Scene", "currentPreviewSceneName": null,
                    "scenes": [{"sceneIndex": 0, "sceneName": "Scene"}]}),
                ),
                "GetSceneItemList" if (data["sceneName"] == "Vertical Scene") == on_vertical => {
                    Ok(json!({"sceneItems": [camera]}))
                }
                "GetInputSettings" if data["inputName"] != "Cam" => {
                    let sound = data["inputName"] == "Ad break";
                    Ok(json!({"inputSettings": {"reroute_audio": sound}}))
                }
                "GetSourceFilterList" | "GetInputSettings" if !on_vertical => {
                    Ok(json!({"filters": [], "inputSettings": {}}))
                }
                "CallVendorRequest" if data["requestType"] == "current_scene" => {
                    Ok(json!({"vendorName": "aitum-vertical-canvas",
                    "requestType": "current_scene", "responseData": {"scene": "Vertical Scene", "success": true}}))
                }
                // Real OBS 33 caps: the camera has no sound, the desktop and the browser do.
                // Forty pages come before them, whose sound stays outside OBS.
                "GetInputList" => {
                    let page = |n| json!({"inputKind": "browser_source", "inputKindCaps": 32939, "inputName": format!("Page {n}")});
                    let mut all: Vec<Value> = (0..40).map(page).collect();
                    all.extend([
                        json!({"inputKind": "browser_source", "inputKindCaps": 32939, "inputName": "Ad break"}),
                        json!({"inputKind": "v4l2_input", "inputKindCaps": 133, "inputName": "Cam", "inputUuid":"cam-uuid"}),
                        json!({"inputKind": "pulse_output_capture", "inputKindCaps": 642, "inputName": "Desktop Audio"}),
                    ]);
                    all.rotate_left(20);
                    Ok(json!({"inputs": all}))
                }
                "GetInputVolume" if data["inputName"] == "Cam" => {
                    Err("The specified input does not support audio.".to_owned())
                }
                "GetInputVolume" => Ok(json!({"inputVolumeDb": 0.0, "inputVolumeMul": 1.0})),
                "CallVendorRequest" if data["requestType"] == "status" => Ok(json!({"responseData":
                    {"backtrack": false, "recording": false, "streaming": false, "success": true, "virtual_camera": false}})),
                _ => Err(format!("No source was found within the canvas for {kind}")),
            };
            Box::pin(async move { answer })
        }
        fn send_batch<'a>(
            &'a self,
            _: Option<&'a str>,
            _: bool,
            _: Vec<Value>,
        ) -> crate::ports::Fut<'a, Result<Vec<Value>, String>> {
            Box::pin(async { Err("no batch".to_owned()) })
        }
        fn is_connected(&self, _: Option<&str>) -> bool {
            true
        }
        fn connect(&self, _: Option<&str>) {}
        fn disconnect(&self, _: Option<&str>) {}
        fn reload(&self) {}
    }

    #[test]
    fn the_aitum_vertical_canvas_of_obs_33_is_read_with_its_scene_and_layers() {
        crate::engine::tests::run(async {
            let obs = Obs33::default();
            let s = read_snap(&obs, "c1", None, 8080).await.unwrap();
            let p = s.portrait.as_deref().expect("the vertical canvas");
            assert_eq!(p.canvas_uuid.as_deref(), Some(VERTICAL));
            assert_eq!(p.inspected.as_deref(), Some("Vertical Scene"));
            assert_eq!(p.scenes, ["Vertical Scene"]);
            let canvases = canvases_json(&s, &[], &[]);
            assert_eq!(canvases.len(), 2);
            assert_eq!(canvases[1]["scenes"][0]["actions"][0]["id"], "scene.inspect");
            let mut req = plan_command(
                p,
                "layer.create",
                "",
                &json!({"kind":"existing","sourceId":oid("i",&["Cam"])}),
            )
            .unwrap();
            on_canvas(&mut req, VERTICAL);
            assert_eq!(req[0].1["sourceUuid"], "cam-uuid");
            assert_eq!(req[0].1["canvasUuid"], VERTICAL);
            assert!(req[0].1["sourceName"].is_null());
            let mut pick = Pick::default();
            pick.inspect("main", "Game".to_owned());
            pick.inspect(&p.canvas_id, "Vertical Scene".to_owned());
            assert_eq!(pick.scene.as_deref(), Some("Game"));
            assert_eq!(pick.portrait.as_ref().unwrap().1, "Vertical Scene");
            assert_eq!(p.base.map(|b| (b.width, b.height)), Some((1080, 1920)));
            assert_eq!(p.layout["items"].as_array().map(Vec::len), Some(1));
            assert_eq!(s.scenes, ["Scene"]);
            // Inputs live on every canvas: asking with the vertical canvas would not find them.
            for (kind, data) in obs.calls.borrow().iter() {
                if matches!(kind.as_str(), "GetInputSettings" | "GetSourceFilterList") && data["sourceName"] == "Cam" {
                    assert!(data["canvasUuid"].is_null(), "{kind} {data}");
                }
            }
        });
    }

    #[test]
    fn preview_accepts_custom_rates_and_per_layer_stills() {
        crate::engine::tests::run(async {
            let e = crate::engine::tests::engine(json!({}));
            assert!(set_preview(&e, &json!({"fps": 7})).is_ok());
            assert!(set_preview(&e, &json!({"fps": 31})).is_err());
            assert_eq!(
                preview_json(&crate::StudioView::default(), feed::Offer::No, 0)["layerFps"],
                "still"
            );
            let old: crate::StudioView = serde_json::from_value(json!({"layerFps":2,"layers":{"Cam":0}})).unwrap();
            assert_eq!(old.layer_fps, LayerRate::Fps(2));
            let still = set_preview(&e, &json!({"layer":"Cam","fps":"still"})).unwrap();
            assert_eq!(still["preview"]["layers"]["Cam"], "still");
            assert!(set_preview(&e, &json!({"mode": "ndi"})).is_err());
            assert!(set_preview(&e, &json!({"quality": 3})).is_err());
            let shown = set_preview(&e, &json!({"mode": "raw", "fps": 30, "layerFps": 0})).unwrap();
            assert_eq!(shown["preview"]["mode"], "raw");
            assert_eq!(shown["preview"]["fps"], 30);
            set_preview(&e, &json!({"layer": "Cam", "fps": 5})).unwrap();
            assert_eq!(
                e.config().window.studio_view.layers.get("Cam"),
                Some(&LayerRate::Fps(5))
            );
            // A layer back to the default is forgotten; the raw feed's rate is untouched.
            set_preview(&e, &json!({"layer": "Cam", "fps": null})).unwrap();
            let v = e.config().window.studio_view.clone();
            assert!(v.layers.is_empty());
            assert_eq!((v.drawn, v.fps, v.layer_fps), (false, 30, LayerRate::Fps(0)));
        });
    }

    #[test]
    fn text_layers_are_drawn_with_their_font_colour_and_alignment() {
        let gdi = text_style(
            "text_gdiplus_v3",
            &json!({"text": "Hi", "color": 0x0000ff, "opacity": 50, "align": "center",
                "font": {"face": "Inter", "size": 48, "style": "Bold Italic"}}),
        );
        assert_eq!(gdi["text"], "Hi");
        assert_eq!(gdi["color"], "#ff00007f");
        assert_eq!(
            (gdi["face"].clone(), gdi["size"].clone()),
            (json!("Inter"), json!(48.0))
        );
        assert_eq!((gdi["bold"].clone(), gdi["italic"].clone()), (json!(true), json!(true)));
        assert_eq!(gdi["align"], "center");
        assert!(gdi["background"].is_null());
        let ft2 = text_style(
            "text_ft2_source_v2",
            &json!({"text": "Yo", "color1": 0xff00ff00u64, "font": {"flags": 2}}),
        );
        assert_eq!(ft2["color"], "#00ff00ff");
        assert_eq!(
            (ft2["bold"].clone(), ft2["italic"].clone()),
            (json!(false), json!(true))
        );
        assert_eq!(ft2["size"], 32.0);
        // Read from a file: shown as OBS draws it.
        assert!(text_style("text_ft2_source_v2", &json!({"text": "x", "from_file": true}))["text"].is_null());
    }

    #[test]
    fn only_picture_files_on_this_computer_are_drawn_from_disk() {
        let dir = std::env::temp_dir().join(format!("streamerz-pictures-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let gif = dir.join("loop.GIF");
        std::fs::write(&gif, b"GIF89a").unwrap();
        let path = gif.to_string_lossy();
        assert_eq!(picture_file("image_source", &json!({"file": path}))["path"], *path);
        assert_eq!(
            picture_file("ffmpeg_source", &json!({"local_file": path}))["kind"],
            "file"
        );
        assert_eq!(
            picture_file("ffmpeg_source", &json!({"local_file": path, "is_local_file": false}))["kind"],
            "live"
        );
        let video = dir.join("clip.mp4");
        std::fs::write(&video, b"x").unwrap();
        assert_eq!(
            picture_file("ffmpeg_source", &json!({"local_file": video.to_string_lossy()}))["kind"],
            "live"
        );
        assert_eq!(
            picture_file("image_source", &json!({"file": "/nowhere/gone.png"}))["kind"],
            "live"
        );
        assert_eq!(picture_file("slideshow", &json!({"files": [path]}))["kind"], "live");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_changed_source_setting_is_counted_on_its_layers_only() {
        test_snapshot(
            "settings-c",
            json!({"items": [{"id": 1, "name": "Title", "category": "text", "visible": true},
                {"id": 2, "name": "Group", "category": "group", "items": [{"id": 3, "name": "Title"}]},
                {"id": 4, "name": "Other", "category": "text"}]}),
        );
        observe("settings-c", "InputSettingsChanged", &json!({"inputName": "Title"}));
        SNAP.with_borrow(|all| {
            let s = &all["settings-c"];
            assert_eq!(s.layout["items"][0]["settingsRev"], 1);
            assert_eq!(s.layout["items"][1]["items"][0]["settingsRev"], 1);
            assert!(s.layout["items"][2]["settingsRev"].is_null());
            let mut refreshed = Snap {
                layout: json!({"items":[{"name":"Other"},{"name":"Title"}]}),
                portrait: Some(Box::new(Snap {
                    layout: json!({"items":[{"name":"Title"}]}),
                    ..Snap::default()
                })),
                ..Snap::default()
            };
            keep_settings_revisions(s, &mut refreshed);
            assert!(refreshed.layout["items"][0]["settingsRev"].is_null());
            assert_eq!(refreshed.layout["items"][1]["settingsRev"], 1);
            assert_eq!(refreshed.portrait.unwrap().layout["items"][0]["settingsRev"], 1);
            // Not a layout change: gestures in flight still land.
            assert!(s.edit_floor < s.revision);
        });
    }

    #[test]
    fn inputs_without_sound_are_never_asked_for_their_volume() {
        crate::engine::tests::run(async {
            let obs = Obs33::default();
            let s = read_snap(&obs, "c1", None, 8080).await.unwrap();
            let asked: Vec<_> = obs
                .calls
                .borrow()
                .iter()
                .filter(|(kind, _)| kind == "GetInputVolume")
                .map(|(_, data)| data["inputName"].as_str().unwrap_or_default().to_owned())
                .collect();
            // Nor are pages whose sound OBS doesn't get, and however many there are, nothing is left out for them.
            assert_eq!(asked, ["Ad break", "Desktop Audio"]);
            let mixer: Vec<_> = s.mixer.iter().map(|c| c.name.as_str()).collect();
            assert_eq!(mixer, ["Ad break", "Desktop Audio"]);
        });
    }

    #[test]
    fn canvas_sizes_and_the_main_canvas_are_read_in_every_shape() {
        let new = json!({"canvasName": "Aitum Vertical", "canvasFlags": {"MAIN": false},
            "canvasVideoSettings": {"baseWidth": 1080, "baseHeight": 1920}});
        assert_eq!(canvas_size(&new), (1080, 1920));
        assert!(!is_main_canvas(&new));
        assert_eq!(
            canvas_size(&json!({"canvasWidth": 720, "canvasHeight": 1280})),
            (720, 1280)
        );
        assert_eq!(canvas_size(&json!({"width": 720, "height": 1280})), (720, 1280));
        assert!(is_main_canvas(
            &json!({"canvasName": "Other", "canvasFlags": {"MAIN": true}})
        ));
        assert!(is_main_canvas(&json!({"canvasName": "Main"})));
    }

    #[test]
    fn statistics_do_not_invalidate_forms_but_changed_vertical_targets_do() {
        let s = Snap {
            portrait: Some(Box::default()),
            ..Snap::default()
        };
        let mut fresh = s.clone();
        fresh.observed_at_ms = 90;
        fresh.stats = json!({"activeFps":60});
        assert!(s.same_targets(&fresh));
        fresh.portrait.as_mut().unwrap().layout = json!({"items":[{"name":"new"}]});
        assert!(!s.same_targets(&fresh));
        fresh = s.clone();
        fresh.stale = true;
        assert!(!fresh.same_targets(&s));
    }

    #[test]
    fn vertical_commands_name_their_canvas_only_on_scene_requests() {
        let mut requests = vec![
            ("SetSceneItemTransform", json!({"sceneName": "V", "sceneItemId": 1})),
            ("TriggerMediaInputAction", json!({"inputName": "Clip"})),
        ];
        on_canvas(&mut requests, VERTICAL);
        assert_eq!(requests[0].1["canvasUuid"], VERTICAL);
        assert!(requests[1].1["canvasUuid"].is_null());
        let mut v = snap();
        v.canvas_uuid = Some(VERTICAL.into());
        let switch = plan_command(&v, "scene.activate", &oid("s", &["Vertical"]), &json!({})).unwrap();
        assert_eq!(switch[0].0, "CallVendorRequest");
        assert_eq!(switch[0].1["requestType"], "switch_scene");
        assert_eq!(switch[0].1["requestData"]["scene"], "Vertical");
    }

    #[test]
    fn browser_layers_refresh_and_media_layers_play() {
        let mut s = snap();
        s.layout["items"][0]["category"] = "browser".into();
        s.layout["items"][1]["category"] = "media".into();
        let refresh = plan_command(&s, "layer.refresh", &lid(1), &json!({})).unwrap();
        assert_eq!(refresh[0].0, "PressInputPropertiesButton");
        assert_eq!(refresh[0].1["propertyName"], "refreshnocache");
        assert!(plan_command(&s, "layer.refresh", &lid(2), &json!({})).is_err());
        let play = plan_command(&s, "layer.media", &lid(2), &json!({"op": "pause"})).unwrap();
        assert_eq!(play[0].0, "TriggerMediaInputAction");
        assert_eq!(play[0].1["mediaAction"], "OBS_WEBSOCKET_MEDIA_INPUT_ACTION_PAUSE");
        assert!(plan_command(&s, "layer.media", &lid(2), &json!({"op": "jump"})).is_err());
        assert!(plan_command(&s, "layer.media", &lid(1), &json!({"op": "play"})).is_err());
        let item = layer_json(&s.layout["items"][1], "Game", 3, &[]);
        let ops: Vec<_> = list_actions(&item, "layer.media");
        assert_eq!(ops, ["play", "pause", "restart"]);
    }

    fn list_actions(item: &Value, id: &str) -> Vec<String> {
        item["actions"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|a| a["id"] == id)
            .filter_map(|a| a["value"]["op"].as_str().map(str::to_owned))
            .collect()
    }
}

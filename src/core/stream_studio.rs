//! Stream Studio composition, Go Live Everywhere / End Everywhere orchestration,
//! YouTube Live Setup preparation and TikTok Next Live Title state.
//!
//! Pure core module: no toolkit imports, no background timers, and no OBS pixels.

use super::obs_masks as masks;
use super::obs_studio as studio;
use super::outputs::Inventory;
use crate::{
    automation::schema::{F, W},
    engine::Engine,
    i18n::{tr, trf},
    model::Obj,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    path::PathBuf,
    rc::Rc,
};

fn copy(key: &'static str) -> Value {
    json!({"key": key, "text": tr(key)})
}

fn copy_f(key: &'static str, args: &[(&str, &str)]) -> Value {
    json!({"key": key, "text": trf(key, args)})
}

fn status(health: &str, label: &'static str, reason: Option<Value>) -> Value {
    json!({"health": health, "label": copy(label), "reason": reason.unwrap_or(Value::Null)})
}

fn action_btn(
    id: &str,
    label: Value,
    icon: &str,
    why: Option<&'static str>,
    primary: bool,
    form: Option<&str>,
) -> Value {
    json!({
        "id": id,
        "label": label,
        "icon": icon,
        "enabled": why.is_none(),
        "reason": why.map_or(Value::Null, copy),
        "primary": primary,
        "form": form.map_or(Value::Null, Value::from),
    })
}

/// Snapshot of platform and OBS state passed from `stream.rs` into composition.
#[derive(Clone, Debug, Default)]
pub(crate) struct PlatformSnap {
    pub slug: &'static str,
    pub name: &'static str,
    pub channel_id: String,
    pub channel: String,
    pub shown: bool,
    pub ready: bool,
    pub live: Option<bool>,
    pub since: Option<i64>,
    pub viewers: Option<u64>,
    pub title: String,
    pub description: String,
    pub category_id: String,
    pub tags: Vec<String>,
    pub privacy: String,
    pub broadcast_id: String,
    pub bound_stream: String,
    pub stream_inputs: Vec<(String, String)>,
    pub auto_start: Option<bool>,
    pub auto_stop: Option<bool>,
    pub latency: String,
    pub dvr: Option<bool>,
    pub made_for_kids: Option<bool>,
    pub next_title: String,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct StreamContext {
    pub received: u64,
    pub busy: bool,
    pub obs_streaming: bool,
    pub platforms: Vec<PlatformSnap>,
    pub inventories: Vec<(String, Inventory)>,
}

/// Normalize output provider identifiers to the public schema enum.
fn provider_id(source: &str) -> &'static str {
    match source {
        "main" | "obs" => "obs",
        "aitum-vertical" | "aitum-vertical-canvas" => "aitum-vertical-canvas",
        "aitum-multistream" => "aitum-multistream",
        "aitum-stream-suite" => "aitum-stream-suite",
        "obs-multi-rtmp" | "sorayuki.multi_rtmp" => "sorayuki.multi_rtmp",
        _ => "obs-output",
    }
}

/// Review and operation state for Go Live Everywhere / End Everywhere.
#[derive(Clone, Debug, Default)]
struct StepRecord {
    state: &'static str,
    result: Option<Value>,
    reason: Option<Value>,
}

#[derive(Clone, Debug)]
struct EverywhereState {
    review_id: Option<String>,
    operation_id: Option<String>,
    operation: &'static str,
    phase: &'static str,
    /// Outputs explicitly included or excluded in the review (keyed by (connectionId, outputId)).
    overrides: HashMap<(String, String), bool>,
    /// Frozen selection captured when a review opens.
    frozen_accounts: Vec<(String, String)>,
    frozen_outputs: Vec<(String, String)>,
    identities: Vec<Value>,
    generations: HashMap<String, u64>,
    step_results: HashMap<String, StepRecord>,
    /// Idempotent confirmation receipt keyed by reviewId.
    confirmed: HashMap<String, (String, Value)>,
}

impl Default for EverywhereState {
    fn default() -> Self {
        Self {
            review_id: None,
            operation_id: None,
            operation: "check",
            phase: "idle",
            overrides: HashMap::new(),
            frozen_accounts: Vec::new(),
            frozen_outputs: Vec::new(),
            identities: Vec::new(),
            generations: HashMap::new(),
            step_results: HashMap::new(),
            confirmed: HashMap::new(),
        }
    }
}

/// TikTok next live title application tracking.
#[derive(Clone, Debug)]
struct TikTokTitleTracker {
    state: &'static str,
    reason: Option<String>,
    result: Option<String>,
}

impl Default for TikTokTitleTracker {
    fn default() -> Self {
        Self {
            state: "empty",
            reason: None,
            result: None,
        }
    }
}

/// Persisted YouTube Live Setup preset and prepared broadcast draft.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioTasks {
    #[serde(default)]
    pub game_title: bool,
    #[serde(default)]
    pub dual_format: bool,
    #[serde(default)]
    pub vertical_key: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThumbnailAsset {
    pub asset_id: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveSetup {
    pub channel_id: String,
    pub revision: u64,
    pub source_broadcast_id: Option<String>,
    pub title: String,
    pub description: String,
    pub category_id: Option<String>,
    pub tags: Vec<String>,
    pub privacy: String,
    pub made_for_kids: Option<bool>,
    pub latency: String,
    pub dvr: bool,
    pub auto_start: bool,
    pub auto_stop: bool,
    pub thumbnail: Option<ThumbnailAsset>,
    pub playlist_id: Option<String>,
    pub stream_id: Option<String>,
    pub studio_tasks: StudioTasks,
}

impl LiveSetup {
    fn blank(channel_id: &str) -> Self {
        Self {
            channel_id: channel_id.to_owned(),
            revision: 1,
            source_broadcast_id: None,
            title: String::new(),
            description: String::new(),
            category_id: None,
            tags: Vec::new(),
            privacy: "private".into(),
            made_for_kids: None,
            latency: "low".into(),
            dvr: true,
            auto_start: false,
            auto_stop: true,
            thumbnail: None,
            playlist_id: None,
            stream_id: None,
            studio_tasks: StudioTasks::default(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreparedLive {
    pub broadcast_id: Option<String>,
    pub channel_id: String,
    pub revision: u64,
    pub state: String,
    pub title: String,
    pub privacy: String,
    pub scheduled_at: Option<String>,
    pub create_done: bool,
    pub metadata_done: bool,
    pub bind_done: bool,
    pub thumbnail_done: Option<bool>,
    pub playlist_done: Option<bool>,
    pub last_error: Option<String>,
    pub requested_tasks: StudioTasks,
    pub completed_tasks: StudioTasks,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SetupStore {
    setups: HashMap<String, LiveSetup>,
    prepared: HashMap<String, PreparedLive>,
}

thread_local! {
    static EVERYWHERE: RefCell<EverywhereState> = RefCell::new(EverywhereState::default());
    static TIKTOK_TITLE: RefCell<TikTokTitleTracker> = RefCell::new(TikTokTitleTracker::default());
    static SETUP_MEM: RefCell<Option<SetupStore>> = const { RefCell::new(None) };
}

fn setup_path() -> PathBuf {
    masks::dir().join("youtube_live_setup.json")
}

fn load_setup_store() -> SetupStore {
    SETUP_MEM.with_borrow_mut(|slot| {
        if let Some(store) = slot {
            return store.clone();
        }
        let store = std::fs::read_to_string(setup_path())
            .ok()
            .and_then(|txt| serde_json::from_str::<SetupStore>(&txt).ok())
            .unwrap_or_default();
        *slot = Some(store.clone());
        store
    })
}

fn save_setup_store(store: &SetupStore) -> Result<(), String> {
    #[cfg(not(test))]
    {
        let bytes = serde_json::to_vec_pretty(store).map_err(|_| tr("studio.failed").to_owned())?;
        masks::write_atomic(&setup_path(), &bytes).map_err(|_| tr("studio.failed").to_owned())?;
    }
    SETUP_MEM.with_borrow_mut(|slot| *slot = Some(store.clone()));
    Ok(())
}

pub(crate) fn note_tiktok_title_state(state: &'static str, reason: Option<String>, result: Option<String>) {
    TIKTOK_TITLE.with_borrow_mut(|t| {
        t.state = state;
        t.reason = reason;
        t.result = result;
    });
}

/// Partition existing sections into `sectionRefs` by deterministic IDs.
pub(crate) fn section_refs(sections: &[Value]) -> Value {
    let mut overview = Vec::new();
    let mut platforms = Vec::new();
    let mut setup = Vec::new();
    let mut outputs = Vec::new();
    for s in sections {
        let Some(id) = s["id"].as_str().filter(|id| !id.is_empty()) else {
            continue;
        };
        if id == "stream-overview" {
            overview.push(id.to_owned());
        } else if id.starts_with("platform.") {
            platforms.push(id.to_owned());
        } else if matches!(id, "stream-setup" | "disconnected") {
            setup.push(id.to_owned());
        } else if id == "obs-outputs" {
            outputs.push(id.to_owned());
        }
    }
    json!({
        "overview": overview,
        "platforms": platforms,
        "setup": setup,
        "outputs": outputs,
    })
}

/// Summary block for `studio.summary`.
fn build_summary(ctx: &StreamContext) -> Value {
    let mut live_accounts = Vec::new();
    let mut earliest_start: Option<i64> = None;
    let mut total_viewers: u64 = 0;
    let mut all_viewers_known = true;
    let mut any_live = false;

    for p in &ctx.platforms {
        if p.shown && p.live == Some(true) {
            any_live = true;
            let cid = if p.channel_id.is_empty() {
                p.slug.to_owned()
            } else {
                p.channel_id.clone()
            };
            live_accounts.push(json!({"platform": p.slug, "channelId": cid}));
            if let Some(since) = p.since {
                earliest_start = Some(earliest_start.map_or(since, |prev| prev.min(since)));
            }
            match p.viewers {
                Some(v) => total_viewers = total_viewers.saturating_add(v),
                None => all_viewers_known = false,
            }
        }
    }

    let encoder_only = !any_live && ctx.obs_streaming;
    let st = if any_live {
        status("up", "stream.state_live", None)
    } else if encoder_only {
        status("attention", "studio.sending", Some(copy("studio.sending")))
    } else if ctx.busy || ctx.received == 0 && ctx.platforms.iter().any(|p| p.shown) {
        status("busy", "stream.checking", None)
    } else {
        status("standby", "studio.standby", None)
    };

    json!({
        "status": st,
        "live": live_accounts,
        "viewers": (any_live && all_viewers_known).then_some(total_viewers),
        "startedAtMs": earliest_start.and_then(|s| u64::try_from(s).ok()).map(|s| s.saturating_mul(1000)),
        "encoderOnly": encoder_only,
    })
}

/// Build destination rows across all connected OBS inventories.
/// Suppresses the Aitum Vertical aggregate when Aitum Multistream already exposes vertical outputs.
fn build_destinations(ctx: &StreamContext, overrides: &HashMap<(String, String), bool>) -> Vec<Value> {
    let mut out = Vec::new();
    for (_, inv) in &ctx.inventories {
        let has_multistream_vertical = inv
            .outputs
            .iter()
            .any(|o| o.source == "aitum-multistream" && o.vertical == Some(true));
        for o in &inv.outputs {
            if has_multistream_vertical && provider_id(&o.source) == "aitum-vertical-canvas" {
                continue;
            }
            let conn = inv.connection_id.clone();
            let key = (conn.clone(), o.id.clone());
            // Ignore is a preflight preference. A live destination still
            // belongs in the end review unless explicitly excluded.
            let default_selected = o.live() || (o.required && o.controllable);
            let selected = overrides.get(&key).copied().unwrap_or(default_selected);

            let mapping = if !o.required {
                "ignored"
            } else if !o.controllable {
                "manual"
            } else if o.platform.as_deref().is_some_and(|p| !p.is_empty()) {
                "mapped"
            } else {
                "unmapped"
            };

            let targets: Vec<Value> = o
                .platform
                .as_deref()
                .and_then(|slug| ctx.platforms.iter().find(|p| p.slug == slug && p.shown))
                .map(|p| {
                    let cid = if p.channel_id.is_empty() {
                        p.slug.to_owned()
                    } else {
                        p.channel_id.clone()
                    };
                    vec![json!({"platform": p.slug, "channelId": cid})]
                })
                .unwrap_or_default();

            let limitation = if provider_id(&o.source) == "aitum-vertical-canvas" {
                Some(copy("studio.group_warning"))
            } else if !o.controllable {
                Some(copy("stream.everywhere_manual"))
            } else if o.active.is_none() {
                Some(copy("studio.output_unknown"))
            } else {
                None
            };

            let dest_status = match (o.reconnecting, o.active) {
                (Some(true), _) => status("attention", "conns.reconnecting", limitation.clone()),
                (_, Some(true)) => status("up", "stream.state_live", None),
                (_, Some(false)) => status("standby", "studio.standby", limitation.clone()),
                (_, None) => status("unset", "studio.unknown", limitation.clone()),
            };

            let canvas_id = (provider_id(&o.source) == "obs").then_some("main");
            let review_btn = action_btn("everywhere.review", copy("studio.review"), "radio", None, false, None);
            out.push(json!({
                "connectionId": conn,
                "id": o.id,
                "source": provider_id(&o.source),
                "name": o.name,
                "platform": o.platform,
                "platformSource": o.platform_source,
                "active": o.active,
                "reconnecting": o.reconnecting,
                "vertical": o.vertical,
                "controllable": o.can_stop(),
                "required": o.required,
                "limitation": limitation,
                "canvasId": canvas_id,
                "selected": selected,
                "groupId": (provider_id(&o.source) == "aitum-vertical-canvas").then_some("vertical-group"),
                "mapping": mapping,
                "targets": targets,
                "status": dest_status,
                "actions": [review_btn],
            }));
        }
    }
    out
}

fn stop_selection(dests: &mut [Value]) {
    for d in dests {
        if d["active"] != true && d["reconnecting"] != true {
            d["selected"] = false.into();
        }
    }
}

fn reviewed_destinations(ctx: &StreamContext, state: &EverywhereState) -> Vec<Value> {
    let mut dests = build_destinations(ctx, &state.overrides);
    if state.operation_id.is_some() {
        for d in &mut dests {
            d["selected"] = state
                .frozen_outputs
                .iter()
                .any(|(conn, id)| d["connectionId"] == *conn && d["id"] == *id)
                .into();
        }
    } else if state.review_id.is_some() && state.operation == "stop" {
        stop_selection(&mut dests);
    }
    dests
}

/// Determine whether a review has gone stale because an OBS connection generation changed.
fn review_is_stale(state: &EverywhereState) -> bool {
    if state.review_id.is_none() || state.generations.is_empty() {
        return false;
    }
    state
        .generations
        .iter()
        .any(|(conn, &gen)| studio::generation(conn) != gen)
}

fn build_everywhere(ctx: &StreamContext, destinations: &[Value], prepared: Option<&PreparedLive>) -> Value {
    let state = EVERYWHERE.with_borrow(Clone::clone);
    let stale = state.phase == "review" && review_is_stale(&state);
    let phase = if stale {
        "stale"
    } else if state.phase == "idle" && ctx.received == 0 && ctx.platforms.iter().any(|p| p.shown) {
        "checking"
    } else {
        state.phase
    };

    let any_active = destinations
        .iter()
        .any(|d| d["selected"] == true && (d["active"] == true || d["reconnecting"] == true))
        || ctx.platforms.iter().any(|p| p.shown && p.live == Some(true));
    let any_unknown = destinations
        .iter()
        .any(|d| d["selected"] == true && d["active"].is_null());

    let default_op = if any_active {
        "stop"
    } else if any_unknown || phase == "checking" {
        "check"
    } else {
        "start"
    };
    let op = if state.review_id.is_some() {
        state.operation
    } else {
        default_op
    };

    let (btn_label, btn_icon) = match op {
        "stop" => (copy("studio.end_all"), "square"),
        "start" => (copy("studio.go_all"), "radio"),
        _ => (copy("studio.review"), "radio"),
    };
    let btn_why = (phase == "checking").then_some("stream.checking");
    let button = action_btn("everywhere.review", btn_label, btn_icon, btn_why, true, None);

    let mut targets = Vec::new();
    let mut selected_outputs: Vec<Value> = Vec::new();
    let mut top_steps: Vec<Value> = Vec::new();
    let mut any_selected_ready = false;
    let mut any_selected_blocked = false;

    for p in &ctx.platforms {
        if !p.shown {
            continue;
        }
        let cid = if p.channel_id.is_empty() {
            p.slug.to_owned()
        } else {
            p.channel_id.clone()
        };
        let matching_dests: Vec<&Value> = destinations
            .iter()
            .filter(|d| d["platform"].as_str() == Some(p.slug))
            .collect();
        let output_refs: Vec<Value> = matching_dests
            .iter()
            .filter(|d| d["selected"] == true)
            .map(|d| json!({"connectionId": d["connectionId"], "outputId": d["id"]}))
            .collect();
        let selected = if state.review_id.is_some() {
            state.frozen_accounts.iter().any(|(pl, ch)| pl == p.slug && ch == &cid)
        } else {
            !output_refs.is_empty() || (matching_dests.is_empty() && p.ready)
        };

        let mut steps = Vec::new();
        let mut blocked = false;
        for d in &matching_dests {
            if d["selected"] != true {
                continue;
            }
            let conn = d["connectionId"].as_str().unwrap_or_default();
            let out_id = d["id"].as_str().unwrap_or_default();
            let out_name = d["name"].as_str().unwrap_or("OBS");
            let step_id = format!("encode:{conn}:{out_id}");
            let recorded = state.step_results.get(&step_id);
            let label = if op == "stop" {
                copy_f("stream.everywhere_encode_stop", &[("name", out_name)])
            } else {
                copy_f("stream.everywhere_encode_start", &[("name", out_name)])
            };
            let (step_state, reason, result) = if let Some(rec) = recorded {
                (rec.state, rec.reason.clone(), rec.result.clone())
            } else if d["controllable"] != true {
                blocked = true;
                ("blocked", Some(copy("stream.everywhere_manual")), None)
            } else {
                ("ready", None, None)
            };
            let check_actions = if step_state == "unconfirmed" {
                vec![action_btn(
                    "everywhere.check",
                    copy("studio.check_again"),
                    "refresh-cw",
                    None,
                    false,
                    None,
                )]
            } else {
                Vec::new()
            };
            steps.push(json!({
                "id": step_id,
                "label": label,
                "state": step_state,
                "output": {"connectionId": conn, "outputId": out_id},
                "vertical": d["vertical"],
                "reason": reason,
                "result": result,
                "actions": check_actions,
            }));
        }

        if p.slug == "youtube" && selected {
            if op == "start" {
                let bind_ok = !p.bound_stream.is_empty();
                steps.push(json!({
                    "id": "yt:bind",
                    "label": copy("stream.everywhere_yt_bind"),
                    "state": if bind_ok { "done" } else { "ready" },
                    "output": Value::Null,
                    "vertical": false,
                    "reason": if p.auto_start == Some(true) {
                        Some(copy("stream.everywhere_auto_start"))
                    } else {
                        None
                    },
                    "result": Value::Null,
                    "actions": [],
                }));
                if let Some(prep) = prepared {
                    let pending_tasks = (prep.requested_tasks.game_title && !prep.completed_tasks.game_title)
                        || (prep.requested_tasks.dual_format && !prep.completed_tasks.dual_format)
                        || (prep.requested_tasks.vertical_key && !prep.completed_tasks.vertical_key);
                    if pending_tasks {
                        steps.push(json!({
                            "id": "yt:studio",
                            "label": copy("stream.everywhere_studio_tasks"),
                            "state": "pending",
                            "output": Value::Null,
                            "vertical": Value::Null,
                            "reason": Some(copy("stream.everywhere_studio_tasks")),
                            "result": Value::Null,
                            "actions": [],
                        }));
                    }
                }
                let pub_rec = state.step_results.get("yt:publish");
                steps.push(json!({
                    "id": "yt:publish",
                    "label": copy("stream.everywhere_yt_publish"),
                    "state": pub_rec.map_or("pending", |r| r.state),
                    "output": Value::Null,
                    "vertical": false,
                    "reason": pub_rec.and_then(|r| r.reason.clone()),
                    "result": pub_rec.and_then(|r| r.result.clone()),
                    "actions": [],
                }));
            } else if op == "stop" {
                let fin_rec = state.step_results.get("yt:finish");
                let fin_state = fin_rec.map_or("ready", |r| r.state);
                let actions = if fin_state == "unconfirmed" {
                    vec![action_btn(
                        "everywhere.check",
                        copy("studio.check_again"),
                        "refresh-cw",
                        None,
                        false,
                        None,
                    )]
                } else {
                    Vec::new()
                };
                steps.push(json!({
                    "id": "yt:finish",
                    "label": copy("stream.everywhere_yt_finish"),
                    "state": fin_state,
                    "output": Value::Null,
                    "vertical": false,
                    "reason": fin_rec.and_then(|r| r.reason.clone()),
                    "result": fin_rec.and_then(|r| r.result.clone()),
                    "actions": actions,
                }));
            }
        }

        if selected {
            if blocked && op != "stop" {
                any_selected_blocked = true;
            } else if !steps.is_empty() || p.ready {
                any_selected_ready = true;
            }
        }

        let target_state = if blocked {
            "blocked"
        } else if steps.iter().any(|s| s["state"] == "failed") {
            "failed"
        } else if steps.iter().any(|s| s["state"] == "unconfirmed") {
            "unconfirmed"
        } else if !steps.is_empty() && steps.iter().all(|s| s["state"] == "done") {
            "done"
        } else if p.live == Some(true) {
            "active"
        } else {
            "ready"
        };

        let target_status = match target_state {
            "blocked" => status("down", "cutout.blocked", Some(copy("stream.everywhere_manual"))),
            "failed" => status("down", "studio.failed", None),
            "unconfirmed" => status("attention", "studio.unconfirmed", None),
            "done" if op == "stop" => status("standby", "studio.standby", None),
            "done" | "active" => status("up", "stream.state_live", None),
            _ => status("up", "stream.state_ready", None),
        };

        targets.push(json!({
            "platform": p.slug,
            "channelId": cid,
            "channel": if p.channel.is_empty() { p.name } else { &p.channel },
            "selected": selected,
            "state": target_state,
            "broadcastId": (!p.broadcast_id.is_empty()).then_some(&p.broadcast_id),
            "title": (!p.title.is_empty()).then_some(&p.title),
            "privacy": matches!(p.privacy.as_str(), "public" | "private" | "unlisted").then_some(&p.privacy),
            "streamId": (!p.bound_stream.is_empty()).then_some(&p.bound_stream),
            "autoStart": p.auto_start,
            "autoStop": p.auto_stop,
            "outputs": output_refs,
            "steps": steps,
            "status": target_status,
        }));
    }

    // Collect all selected outputs (including unmapped OBS outputs) for top-level review.
    for d in destinations {
        if d["selected"] != true {
            continue;
        }
        let conn = d["connectionId"].as_str().unwrap_or_default();
        let out_id = d["id"].as_str().unwrap_or_default();
        selected_outputs.push(json!({"connectionId": conn, "outputId": out_id}));
        if op != "stop" && (d["controllable"] != true || d["active"].is_null() || d["reconnecting"] == true) {
            any_selected_blocked = true;
        } else {
            any_selected_ready = true;
        }
        let step_id = format!("encode:{conn}:{out_id}");
        let rec = state.step_results.get(&step_id);
        let out_name = if d["source"] == "obs" {
            tr("stream.obs_main_output")
        } else {
            d["name"].as_str().unwrap_or("OBS")
        };
        let label = if op == "stop" {
            copy_f("stream.everywhere_encode_stop", &[("name", out_name)])
        } else {
            copy_f("stream.everywhere_encode_start", &[("name", out_name)])
        };
        let (step_state, reason, result) = if let Some(r) = rec {
            (r.state, r.reason.clone(), r.result.clone())
        } else if d["controllable"] != true {
            ("blocked", Some(copy("stream.everywhere_manual")), None)
        } else {
            ("ready", None, None)
        };
        top_steps.push(json!({
            "id": step_id,
            "label": label,
            "state": step_state,
            "output": {"connectionId": conn, "outputId": out_id},
            "vertical": d["vertical"],
            "reason": reason,
            "result": result,
            "actions": if step_state == "unconfirmed" {
                vec![action_btn("everywhere.check", copy("studio.check_again"), "refresh-cw", None, false, None)]
            } else {
                Vec::new()
            },
        }));
    }

    let confirm = if phase == "review" || phase == "stale" {
        let why = if stale {
            Some("studio.review_changed")
        } else if any_selected_blocked {
            Some("stream.everywhere_blocked")
        } else if !any_selected_ready || selected_outputs.is_empty() {
            Some("stream.everywhere_no_targets")
        } else {
            None
        };
        let label = if op == "stop" {
            copy("studio.confirm_end")
        } else {
            copy("studio.confirm_start")
        };
        Some(action_btn("everywhere.confirm", label, "check", why, true, None))
    } else {
        None
    };

    let cancel = if state.review_id.is_some() && phase != "running" {
        Some(action_btn(
            "everywhere.cancel",
            copy(if matches!(phase, "review" | "stale") {
                "dialogs.cancel"
            } else {
                "dialogs.close"
            }),
            "x",
            None,
            false,
            None,
        ))
    } else {
        None
    };

    let retry = if matches!(phase, "partial" | "failed" | "unconfirmed") {
        Some(action_btn(
            "everywhere.retry",
            copy("studio.retry_failed"),
            "refresh-cw",
            None,
            false,
            None,
        ))
    } else {
        None
    };

    json!({
        "operation": op,
        "phase": phase,
        "reviewId": state.review_id,
        "operationId": state.operation_id,
        "button": button,
        "confirm": confirm,
        "cancel": cancel,
        "retry": retry,
        "targets": targets,
        "outputs": selected_outputs,
        "steps": top_steps,
    })
}

fn build_live_setup(ctx: &StreamContext, store: &SetupStore) -> (Value, Option<PreparedLive>, Value) {
    let Some(yt) = ctx.platforms.iter().find(|p| p.slug == "youtube" && p.shown) else {
        return (Value::Null, None, Value::Null);
    };
    let cid = if yt.channel_id.is_empty() {
        "youtube".to_owned()
    } else {
        yt.channel_id.clone()
    };
    let setup = store
        .setups
        .get(&cid)
        .cloned()
        .unwrap_or_else(|| LiveSetup::blank(&cid));
    let stream_options: Vec<Value> = yt
        .stream_inputs
        .iter()
        .map(|(id, label)| json!({"id": id, "label": label}))
        .collect();
    let prepare_why = if !yt.ready {
        Some("stream.accounts_needed")
    } else if setup.auto_start && ctx.obs_streaming {
        Some("stream.setup_auto_start_block")
    } else {
        None
    };
    let buttons = vec![
        action_btn(
            "setup.capture",
            copy("studio.use_last"),
            "history",
            (!yt.ready).then_some("stream.accounts_needed"),
            false,
            None,
        ),
        action_btn(
            "setup.edit",
            copy("stream.setup_edit"),
            "pencil",
            None,
            false,
            Some("stream_youtube_setup"),
        ),
        action_btn(
            "setup.prepare",
            copy("studio.prepare"),
            "radio",
            prepare_why,
            true,
            None,
        ),
    ];
    let live_setup = json!({
        "channelId": setup.channel_id,
        "revision": setup.revision,
        "sourceBroadcastId": setup.source_broadcast_id,
        "title": setup.title,
        "description": setup.description,
        "categoryId": setup.category_id,
        "tags": setup.tags,
        "privacy": setup.privacy,
        "madeForKids": setup.made_for_kids,
        "latency": setup.latency,
        "dvr": setup.dvr,
        "autoStart": setup.auto_start,
        "autoStop": setup.auto_stop,
        "thumbnail": setup.thumbnail,
        "playlistId": setup.playlist_id,
        "streamId": setup.stream_id,
        "streamOptions": stream_options,
        "playlistOptions": [],
        "studioTasks": setup.studio_tasks,
        "buttons": buttons,
    });

    let prepared_opt = store.prepared.get(&cid).cloned();
    let prepared_json = match &prepared_opt {
        None => Value::Null,
        Some(prep) => {
            let mut steps = vec![
                json!({"id":"create","label":copy("stream.setup_step_create"),"state":if prep.create_done { "done" } else { "failed" },"output":Value::Null,"vertical":Value::Null,"reason":Value::Null,"result":Value::Null,"actions":[]}),
                json!({"id":"metadata","label":copy("stream.setup_step_metadata"),"state":if prep.metadata_done { "done" } else { "pending" },"output":Value::Null,"vertical":Value::Null,"reason":Value::Null,"result":Value::Null,"actions":[]}),
                json!({"id":"bind","label":copy("stream.setup_step_bind"),"state":if prep.bind_done { "done" } else if prep.last_error.is_some() { "failed" } else { "pending" },"output":Value::Null,"vertical":Value::Null,"reason":Value::Null,"result":Value::Null,"actions":[]}),
            ];
            if let Some(done) = prep.thumbnail_done {
                steps.push(json!({"id":"thumbnail","label":copy("stream.setup_step_thumbnail"),"state":if done { "done" } else { "failed" },"output":Value::Null,"vertical":Value::Null,"reason":Value::Null,"result":Value::Null,"actions":[]}));
            }
            if let Some(done) = prep.playlist_done {
                steps.push(json!({"id":"playlist","label":copy("stream.setup_step_playlist"),"state":if done { "done" } else { "failed" },"output":Value::Null,"vertical":Value::Null,"reason":Value::Null,"result":Value::Null,"actions":[]}));
            }
            let mut tasks = Vec::new();
            if prep.requested_tasks.game_title {
                tasks.push(json!({"id":"gameTitle","label":copy("stream.setup_task_game"),"checked":prep.completed_tasks.game_title}));
            }
            if prep.requested_tasks.dual_format {
                tasks.push(json!({"id":"dualFormat","label":copy("stream.setup_task_dual"),"checked":prep.completed_tasks.dual_format}));
            }
            if prep.requested_tasks.vertical_key {
                tasks.push(json!({"id":"verticalKey","label":copy("stream.setup_task_vertical_key"),"checked":prep.completed_tasks.vertical_key}));
            }
            let studio_box = prep.broadcast_id.as_ref().map(|_| {
                json!({
                    "title": copy("stream.setup_finish_studio"),
                    "button": action_btn("setup.studio", copy("btn.youtube_studio"), "external-link", None, false, None),
                    "tasks": tasks,
                })
            });
            let mut actions = Vec::new();
            if prep.state == "failed" || !prep.bind_done || !prep.metadata_done {
                actions.push(action_btn(
                    "setup.retry",
                    copy("stream.setup_resume"),
                    "refresh-cw",
                    None,
                    true,
                    None,
                ));
            }
            if prep.broadcast_id.is_some() {
                actions.push(action_btn(
                    "setup.studio",
                    copy("btn.youtube_studio"),
                    "external-link",
                    None,
                    false,
                    None,
                ));
            }
            json!({
                "broadcastId": prep.broadcast_id,
                "channelId": prep.channel_id,
                "revision": prep.revision,
                "state": prep.state,
                "title": prep.title,
                "privacy": prep.privacy,
                "scheduledAt": prep.scheduled_at,
                "steps": steps,
                "studio": studio_box,
                "actions": actions,
            })
        }
    };

    (live_setup, prepared_opt, prepared_json)
}

fn build_next_live_title(ctx: &StreamContext) -> Value {
    let Some(tt) = ctx.platforms.iter().find(|p| p.slug == "tiktok" && p.shown) else {
        return Value::Null;
    };
    let cid = if tt.channel_id.is_empty() {
        "tiktok".to_owned()
    } else {
        tt.channel_id.clone()
    };
    let tracked = TIKTOK_TITLE.with_borrow(Clone::clone);
    let value = tt.next_title.trim().to_owned();
    let state = if value.is_empty() {
        if tracked.state == "applied" {
            "applied"
        } else {
            "empty"
        }
    } else if matches!(tracked.state, "applying" | "failed") {
        tracked.state
    } else {
        "saved"
    };
    let reason = if state == "failed" {
        Some(copy("studio.title_failed"))
    } else {
        None
    };
    let result = match state {
        "saved" => Some(copy("studio.title_saved")),
        "applying" => Some(copy("studio.title_applying")),
        "applied" => Some(copy("studio.title_applied")),
        _ => None,
    };
    let btn = if state == "failed" {
        action_btn(
            "tiktok.retry",
            copy("studio.retry_failed"),
            "refresh-cw",
            None,
            false,
            None,
        )
    } else {
        action_btn(
            "tiktok.edit",
            copy("btn.edit_stream"),
            "pencil",
            (!tt.ready).then_some("stream.accounts_needed"),
            false,
            Some("stream_info.tiktok"),
        )
    };
    json!({
        "channelId": cid,
        "label": copy("studio.next_title"),
        "value": value,
        "state": state,
        "help": copy("stream.next_title_help"),
        "button": btn,
        "reason": reason,
        "result": result,
    })
}

/// Compose the full public `domain="stream"` model, keeping `sections` intact for older readers.
pub(crate) fn compose(engine: &Rc<Engine>, sections: Vec<Value>, ctx: &StreamContext, origin: &str) -> Value {
    let extra_canvases: Vec<Value> = ctx
        .inventories
        .iter()
        .filter(|(_, inv)| studio::selected_connection(engine).as_deref() == Some(inv.connection_id.as_str()))
        .flat_map(|(_, inv)| inv.canvases.iter().cloned())
        .collect();
    let mut studio_val = studio::view(engine, &extra_canvases);
    let destinations = EVERYWHERE.with_borrow(|state| reviewed_destinations(ctx, state));
    let refs = section_refs(&sections);
    studio_val["summary"] = build_summary(ctx);
    studio_val["destinations"] = Value::Array(destinations.clone());
    studio_val["sectionRefs"] = refs;
    studio_val["feed"] = "chat".into();
    if origin == "mcp" {
        studio_val["cutout"] = studio::draft_for(engine, "mcp");
    }
    if let Some(note) = studio::note() {
        studio_val["note"] = note.into();
    }

    let store = load_setup_store();
    let (live_setup, prepared_opt, prepared_live) = build_live_setup(ctx, &store);
    let everywhere = build_everywhere(ctx, &destinations, prepared_opt.as_ref());
    let next_live_title = build_next_live_title(ctx);

    json!({
        "domain": "stream",
        "sections": sections,
        "studio": studio_val,
        "everywhere": everywhere,
        "liveSetup": live_setup,
        "preparedLive": prepared_live,
        "nextLiveTitle": next_live_title,
    })
}

/// Whether `stream_studio` handles this action asynchronously.
pub(crate) fn handles(action: &str) -> bool {
    action.starts_with("everywhere.") || action.starts_with("setup.") || action == "tiktok.retry"
}

/// Normalize top-level `reviewId` and `selected` WebSocket aliases into `value`, rejecting conflicts.
fn normalize_everywhere_value(req: &Value) -> Result<Value, String> {
    let mut val = if req["value"].is_object() {
        req["value"].clone()
    } else {
        json!({})
    };
    if let Some(top_rev) = req.get("reviewId").filter(|v| !v.is_null()) {
        if let Some(inner) = val.get("reviewId").filter(|v| !v.is_null()) {
            if inner != top_rev {
                return Err(trf("studio.bad_value", &[("name", "reviewId")]));
            }
        } else {
            val["reviewId"] = top_rev.clone();
        }
    }
    if let Some(top_sel) = req.get("selected").filter(|v| !v.is_null()) {
        if let Some(inner) = val.get("selected").filter(|v| !v.is_null()) {
            if inner != top_sel {
                return Err(trf("studio.bad_value", &[("name", "selected")]));
            }
        } else {
            val["selected"] = top_sel.clone();
        }
    }
    Ok(val)
}

/// Execute `everywhere.*`, `setup.*`, and `tiktok.retry` actions.
pub(crate) async fn run_action(
    engine: &Rc<Engine>,
    action: &str,
    item_id: &str,
    req: &Value,
    ctx: &StreamContext,
) -> Result<Value, String> {
    if action.starts_with("everywhere.") {
        return run_everywhere(engine, action, item_id, req, ctx).await;
    }
    if action.starts_with("setup.") {
        return run_setup(engine, action, item_id, &req["value"], ctx).await;
    }
    if action == "tiktok.retry" {
        return run_tiktok_retry(engine, ctx).await;
    }
    Err(tr("stream.use_form").into())
}

fn review_identities(
    ctx: &StreamContext,
    dests: &[Value],
    accounts: &[(String, String)],
) -> Result<Vec<Value>, String> {
    let mut identities = Vec::new();
    for (slug, id) in accounts {
        let account = ctx
            .platforms
            .iter()
            .find(|p| {
                p.shown
                    && p.ready
                    && p.slug == slug
                    && (p.channel_id == *id || (p.channel_id.is_empty() && p.slug == id))
            })
            .ok_or_else(|| tr("studio.review_changed").to_owned())?;
        identities.push(json!([
            slug,
            id,
            account.broadcast_id,
            account.bound_stream,
            account.privacy,
            account.auto_start,
            account.auto_stop
        ]));
    }
    for d in dests.iter().filter(|d| d["selected"] == true) {
        identities.push(json!([
            d["connectionId"],
            d["id"],
            d["name"],
            d["platform"],
            d["controllable"],
            d["vertical"]
        ]));
    }
    Ok(identities)
}

/// Whether what was reviewed is still what will change. An output that stopped by itself since then
/// must not hold back stopping the others; one that went live since then has to be reviewed.
fn review_holds(ctx: &StreamContext, dests: &[Value], state: &EverywhereState) -> Result<bool, String> {
    if state.operation != "stop" {
        return Ok(review_identities(ctx, dests, &state.frozen_accounts)? == state.identities);
    }
    Ok(dests.iter().filter(|d| d["selected"] == true).all(|d| {
        state
            .frozen_outputs
            .iter()
            .any(|(conn, id)| d["connectionId"] == *conn && d["id"] == *id)
    }))
}

async fn finish_operation(
    engine: &Rc<Engine>,
    state: &EverywhereState,
    rid: &str,
    op_id: String,
    start: bool,
    targets: &[(String, String)],
    check: bool,
) -> Result<Value, String> {
    let mut results = state.step_results.clone();
    if !check {
        let mut by_conn: HashMap<&str, Vec<&str>> = HashMap::new();
        for (conn, id) in targets {
            by_conn.entry(conn).or_default().push(id);
        }
        for (conn, ids) in by_conn {
            let request = json!({"connectionId":conn,"op":if start {"start"} else {"stop"},"outputs":ids});
            let reply = if review_is_stale(state) {
                Value::Null
            } else if !start {
                super::outputs::stop(engine, conn, Some(&ids)).await.unwrap_or_default()
            } else {
                super::outputs::request(engine, &request).await.unwrap_or_default()
            };
            for id in ids {
                let kind = reply["results"]
                    .as_array()
                    .and_then(|rows| {
                        // The horizontal and the vertical output can share a name: the one that failed counts.
                        let mut same = rows.iter().filter(|r| r["id"] == id);
                        let first = same.clone().next();
                        same.find(|r| r["state"] == "error").or(first)
                    })
                    .and_then(|r| r["state"].as_str());
                let status = match kind {
                    Some("requested") => "unconfirmed",
                    Some("confirmed" | "unchanged") => "done",
                    _ => "failed",
                };
                results.insert(
                    format!("encode:{conn}:{id}"),
                    StepRecord {
                        state: status,
                        reason: (status == "failed").then(|| {
                            copy(if start {
                                "studio.failed"
                            } else {
                                "stream.stop_unconfirmed"
                            })
                        }),
                        result: None,
                    },
                );
            }
        }
    }
    super::stream::refresh_inventory(engine).await;
    let inventories = super::stream::cached_obs_inventories();
    for (conn, id) in targets {
        if !review_is_stale(state)
            && inventories.iter().any(|(_, inv)| {
                let mut same = inv.outputs.iter().filter(|o| o.id == *id).peekable();
                inv.connection_id == *conn
                    && same.peek().is_some()
                    && same.all(|o| o.active == Some(start) && o.reconnecting != Some(true))
            })
        {
            results.insert(
                format!("encode:{conn}:{id}"),
                StepRecord {
                    state: "done",
                    reason: None,
                    result: Some(copy(if start {
                        "stream.everywhere_encode_started"
                    } else {
                        "stream.everywhere_encode_stopped"
                    })),
                },
            );
        }
    }
    let phase = if results.values().all(|r| r.state == "done") {
        "done"
    } else if results.values().any(|r| r.state == "unconfirmed") {
        "unconfirmed"
    } else if results.values().any(|r| r.state == "done") {
        "partial"
    } else {
        "failed"
    };
    let reply = json!({"accepted":true,"operationId":op_id,"phase":phase,"checked":check});
    EVERYWHERE.with_borrow_mut(|e| {
        e.phase = phase;
        e.step_results = results;
        if e.confirmed.len() >= 16 {
            e.confirmed.clear();
        }
        e.confirmed.insert(rid.to_owned(), (op_id, reply.clone()));
    });
    crate::host::changed();
    Ok(reply)
}

async fn run_everywhere(
    engine: &Rc<Engine>,
    action: &str,
    item_id: &str,
    req: &Value,
    ctx: &StreamContext,
) -> Result<Value, String> {
    let val = normalize_everywhere_value(req)?;
    let state = EVERYWHERE.with_borrow(Clone::clone);
    if state.phase == "running" {
        return Err(tr("studio.review_changed").into());
    }
    if matches!(action, "everywhere.cancel" | "everywhere.retry" | "everywhere.check")
        && (state.review_id.is_none()
            || val["reviewId"].as_str() != state.review_id.as_deref()
            || (action != "everywhere.cancel"
                && (state.operation_id.is_none()
                    || val["operationId"].as_str() != state.operation_id.as_deref()
                    || review_is_stale(&state))))
    {
        return Err(tr("studio.review_changed").into());
    }
    match action {
        "everywhere.toggle" => {
            let conn = val["connectionId"]
                .as_str()
                .filter(|s| !s.is_empty())
                .ok_or_else(|| trf("studio.bad_value", &[("name", "connectionId")]))?;
            let out_id = val["outputId"]
                .as_str()
                .filter(|s| !s.is_empty())
                .or_else(|| (!item_id.is_empty()).then_some(item_id))
                .ok_or_else(|| trf("studio.bad_value", &[("name", "outputId")]))?;
            let selected = val["selected"]
                .as_bool()
                .ok_or_else(|| trf("studio.bad_value", &[("name", "selected")]))?;
            EVERYWHERE.with_borrow_mut(|e| {
                e.phase = "idle";
                e.review_id = None;
                e.operation_id = None;
                e.step_results.clear();
                e.overrides.insert((conn.to_owned(), out_id.to_owned()), selected);
            });
            crate::host::changed();
            Ok(json!({"toggled": true, "connectionId": conn, "outputId": out_id, "selected": selected}))
        }
        "everywhere.review" => {
            let mut overrides = EVERYWHERE.with_borrow(|e| e.overrides.clone());
            if let Some(outputs) = val["outputs"].as_array() {
                // Explicit output set: mark listed outputs selected and others excluded.
                let wanted: HashSet<(String, String)> = outputs
                    .iter()
                    .filter_map(|o| {
                        Some((
                            o["connectionId"].as_str()?.to_owned(),
                            o["outputId"].as_str()?.to_owned(),
                        ))
                    })
                    .collect();
                if wanted.len() != outputs.len()
                    || wanted.iter().any(|(conn, id)| {
                        !ctx.inventories
                            .iter()
                            .any(|(_, inv)| inv.connection_id == *conn && inv.outputs.iter().any(|o| o.id == *id))
                    })
                {
                    return Err(tr("studio.review_changed").into());
                }
                for (_, inv) in &ctx.inventories {
                    for o in &inv.outputs {
                        let key = (inv.connection_id.clone(), o.id.clone());
                        overrides.insert(key.clone(), wanted.contains(&key));
                    }
                }
            }
            let mut dests = build_destinations(ctx, &overrides);
            let any_active = dests
                .iter()
                .any(|d| d["selected"] == true && (d["active"] == true || d["reconnecting"] == true))
                || ctx.platforms.iter().any(|p| p.shown && p.live == Some(true));
            let op = match val["operation"].as_str() {
                Some("start") => "start",
                Some("stop") => "stop",
                _ if any_active => "stop",
                _ => "start",
            };
            if op == "stop" {
                stop_selection(&mut dests);
            }
            let review_id = format!("r{}", &crate::engine::uuid()[..8]);
            let frozen_accounts: Vec<(String, String)> = match val["selected"].as_array() {
                Some(arr) => arr
                    .iter()
                    .filter_map(|a| Some((a["platform"].as_str()?.to_owned(), a["channelId"].as_str()?.to_owned())))
                    .collect(),
                None => ctx
                    .platforms
                    .iter()
                    .filter(|p| {
                        p.shown && p.ready && dests.iter().any(|d| d["selected"] == true && d["platform"] == p.slug)
                    })
                    .map(|p| {
                        let cid = if p.channel_id.is_empty() {
                            p.slug.to_owned()
                        } else {
                            p.channel_id.clone()
                        };
                        (p.slug.to_owned(), cid)
                    })
                    .collect(),
            };
            let frozen_outputs: Vec<(String, String)> = dests
                .iter()
                .filter(|d| d["selected"] == true)
                .filter_map(|d| Some((d["connectionId"].as_str()?.to_owned(), d["id"].as_str()?.to_owned())))
                .collect();
            let identities = review_identities(ctx, &dests, &frozen_accounts)?;
            if val["selected"]
                .as_array()
                .is_some_and(|a| a.len() != frozen_accounts.len())
            {
                return Err(tr("studio.review_changed").into());
            }
            let mut gens = HashMap::new();
            for (_, inv) in &ctx.inventories {
                gens.insert(inv.connection_id.clone(), studio::generation(&inv.connection_id));
            }
            EVERYWHERE.with_borrow_mut(|e| {
                e.review_id = Some(review_id.clone());
                e.operation_id = None;
                e.operation = op;
                e.phase = "review";
                e.overrides = overrides;
                e.frozen_accounts = frozen_accounts;
                e.frozen_outputs = frozen_outputs;
                e.identities = identities;
                e.generations = gens;
                e.step_results.clear();
            });
            crate::host::changed();
            let store = load_setup_store();
            let (_, prep, _) = build_live_setup(ctx, &store);
            let ew = build_everywhere(ctx, &dests, prep.as_ref());
            Ok(json!({"reviewId": review_id, "everywhere": ew}))
        }
        "everywhere.cancel" => {
            let rid = val["reviewId"].as_str().unwrap_or_default();
            EVERYWHERE.with_borrow_mut(|e| {
                if rid.is_empty() || e.review_id.as_deref() == Some(rid) {
                    e.review_id = None;
                    e.operation_id = None;
                    e.phase = "idle";
                    e.frozen_accounts.clear();
                    e.frozen_outputs.clear();
                    e.generations.clear();
                    e.step_results.clear();
                }
            });
            crate::host::changed();
            Ok(json!({"cancelled": true}))
        }
        "everywhere.confirm" => {
            let rid = val["reviewId"]
                .as_str()
                .filter(|s| !s.is_empty())
                .ok_or_else(|| trf("studio.bad_value", &[("name", "reviewId")]))?;
            // Idempotent repeat confirmation returns the same operation.
            if let Some(prev) = EVERYWHERE.with_borrow(|e| e.confirmed.get(rid).cloned()) {
                return Ok(prev.1);
            }
            let state = EVERYWHERE.with_borrow(Clone::clone);
            if state.phase != "review" || state.review_id.as_deref() != Some(rid) {
                return Err(tr("studio.review_changed").into());
            }
            if review_is_stale(&state) {
                EVERYWHERE.with_borrow_mut(|e| e.phase = "stale");
                crate::host::changed();
                return Err(tr("studio.review_changed").into());
            }
            let dests = reviewed_destinations(ctx, &state);
            // Check explicit selection if provided, else use frozen accounts.
            let selected_accounts: Vec<(String, String)> = match val["selected"].as_array() {
                Some(arr) => arr
                    .iter()
                    .filter_map(|a| Some((a["platform"].as_str()?.to_owned(), a["channelId"].as_str()?.to_owned())))
                    .collect(),
                None => state.frozen_accounts.clone(),
            };
            if selected_accounts != state.frozen_accounts
                || val["selected"]
                    .as_array()
                    .is_some_and(|a| a.len() != selected_accounts.len())
                || !review_holds(ctx, &dests, &state)?
            {
                return Err(tr("studio.review_changed").into());
            }
            let (_, prep, _) = build_live_setup(ctx, &load_setup_store());
            if state.operation != "stop" && build_everywhere(ctx, &dests, prep.as_ref())["confirm"]["enabled"] != true {
                return Err(tr("stream.everywhere_blocked").into());
            }
            let op_id = format!("op{}", &crate::engine::uuid()[..8]);
            let start = state.operation != "stop";
            EVERYWHERE.with_borrow_mut(|e| {
                e.operation_id = Some(op_id.clone());
                e.phase = "running";
            });
            crate::host::changed();

            finish_operation(engine, &state, rid, op_id, start, &state.frozen_outputs, false).await
        }
        "everywhere.check" | "everywhere.retry" => {
            let check = action == "everywhere.check";
            let targets: Vec<_> = state
                .frozen_outputs
                .iter()
                .filter(|(c, o)| {
                    state.step_results.get(&format!("encode:{c}:{o}")).is_some_and(|s| {
                        if check {
                            s.state != "done"
                        } else {
                            s.state == "failed"
                        }
                    })
                })
                .cloned()
                .collect();
            if !check && (targets.is_empty() || !review_holds(ctx, &reviewed_destinations(ctx, &state), &state)?) {
                return Err(tr("studio.review_changed").into());
            }
            EVERYWHERE.with_borrow_mut(|e| {
                e.phase = "running";
                if !check {
                    // Being tried again, so not failed for now.
                    for (conn, id) in &targets {
                        e.step_results.remove(&format!("encode:{conn}:{id}"));
                    }
                }
            });
            crate::host::changed();
            finish_operation(
                engine,
                &state,
                state.review_id.as_deref().unwrap_or_default(),
                state.operation_id.clone().unwrap_or_default(),
                state.operation != "stop",
                &targets,
                check,
            )
            .await
        }
        _ => Err(tr("stream.use_form").into()),
    }
}

async fn run_setup(
    engine: &Rc<Engine>,
    action: &str,
    item_id: &str,
    value: &Value,
    ctx: &StreamContext,
) -> Result<Value, String> {
    let yt = ctx
        .platforms
        .iter()
        .find(|p| p.slug == "youtube" && p.shown)
        .ok_or_else(|| tr("stream.accounts_needed").to_owned())?;
    let cid = if !item_id.is_empty() {
        item_id.to_owned()
    } else if !yt.channel_id.is_empty() {
        yt.channel_id.clone()
    } else {
        "youtube".to_owned()
    };
    if !yt.ready || (!yt.channel_id.is_empty() && cid != yt.channel_id) {
        return Err(tr("stream.youtube_target_changed").into());
    }
    let mut store = load_setup_store();

    match action {
        "setup.capture" => {
            let mut setup = store
                .setups
                .get(&cid)
                .cloned()
                .unwrap_or_else(|| LiveSetup::blank(&cid));
            setup.revision += 1;
            if !yt.broadcast_id.is_empty() {
                setup.source_broadcast_id = Some(yt.broadcast_id.clone());
            }
            if !yt.title.is_empty() {
                setup.title = yt.title.clone();
            }
            if !yt.description.is_empty() {
                setup.description = yt.description.clone();
            }
            if !yt.category_id.is_empty() {
                setup.category_id = Some(yt.category_id.clone());
            }
            if !yt.tags.is_empty() {
                setup.tags = yt.tags.clone();
            }
            if matches!(yt.privacy.as_str(), "public" | "private" | "unlisted") {
                setup.privacy = yt.privacy.clone();
            }
            if yt.made_for_kids.is_some() {
                setup.made_for_kids = yt.made_for_kids;
            }
            if matches!(yt.latency.as_str(), "normal" | "low" | "ultraLow") {
                setup.latency = yt.latency.clone();
            }
            if let Some(dvr) = yt.dvr {
                setup.dvr = dvr;
            }
            if !yt.bound_stream.is_empty() {
                setup.stream_id = Some(yt.bound_stream.clone());
            }
            store.setups.insert(cid.clone(), setup.clone());
            save_setup_store(&store)?;
            crate::host::changed();
            Ok(json!({"captured": true, "channelId": cid, "revision": setup.revision}))
        }
        "setup.prepare" | "setup.retry" => {
            let setup = store
                .setups
                .get(&cid)
                .cloned()
                .unwrap_or_else(|| LiveSetup::blank(&cid));
            if let Some(rev) = value["revision"].as_u64() {
                if rev != setup.revision {
                    return Err(tr("studio.changed").into());
                }
            }
            if setup.auto_start && ctx.obs_streaming {
                return Err(tr("stream.setup_auto_start_block").into());
            }
            if setup.title.trim().is_empty() {
                return Err(tr("stream.title_needed").into());
            }
            // Reuse existing prepared broadcast ID on retry instead of creating a duplicate!
            let existing = store.prepared.get(&cid).cloned();
            let mut prep = match existing {
                Some(p) if action == "setup.retry" || value["resume"] == true => p,
                _ => PreparedLive {
                    broadcast_id: None,
                    channel_id: cid.clone(),
                    revision: setup.revision,
                    state: "creating".into(),
                    title: setup.title.clone(),
                    privacy: setup.privacy.clone(),
                    scheduled_at: None,
                    create_done: false,
                    metadata_done: false,
                    bind_done: false,
                    thumbnail_done: setup.thumbnail.as_ref().map(|_| false),
                    playlist_done: setup.playlist_id.as_ref().map(|_| false),
                    last_error: None,
                    requested_tasks: setup.studio_tasks.clone(),
                    completed_tasks: StudioTasks::default(),
                },
            };

            let youtube = engine
                .youtube()
                .ok_or_else(|| tr("stream.accounts_needed").to_owned())?;
            if !engine
                .config()
                .youtube
                .broadcaster
                .as_ref()
                .is_some_and(|a| a.channel_id == cid)
            {
                return Err(tr("stream.youtube_target_changed").into());
            }
            if action == "setup.retry"
                && (prep.revision != setup.revision || prep.broadcast_id.as_deref() != value["broadcastId"].as_str())
            {
                return Err(tr("studio.changed").into());
            }
            let broadcast_id = if let Some(id) = prep.broadcast_id.clone() {
                id
            } else {
                let audience = match setup.made_for_kids {
                    Some(true) => "kids",
                    Some(false) => "general",
                    None => return Err(tr("stream.youtube_create_audience").into()),
                };
                let fields = json!({"title":setup.title,"description":setup.description,"audience":audience,
                    "privacy":setup.privacy,"auto_stop":setup.auto_stop});
                let mut body =
                    super::stream::youtube_create_body(fields.as_object().unwrap(), crate::oauth::now() as i64)?;
                body["contentDetails"]["enableAutoStart"] = setup.auto_start.into();
                body["contentDetails"]["enableDvr"] = setup.dvr.into();
                body["contentDetails"]["latencyPreference"] = setup.latency.clone().into();
                let created = youtube
                    .data(
                        "POST",
                        "",
                        "liveBroadcasts?part=snippet,status,contentDetails",
                        Some(body),
                    )
                    .await;
                let Some(id) = created
                    .ok()
                    .and_then(|v| v["id"].as_str().filter(|s| !s.is_empty()).map(str::to_owned))
                else {
                    prep.state = "unconfirmed".into();
                    store.prepared.insert(cid, prep);
                    save_setup_store(&store)?;
                    return Err(tr("stream.youtube_create_unconfirmed").into());
                };
                prep.broadcast_id = Some(id.clone());
                prep.create_done = true;
                prep.state = "preparing".into();
                store.prepared.insert(cid.clone(), prep.clone());
                save_setup_store(&store)?;
                id
            };
            let result: Result<(), String> = async {
                if !prep.metadata_done {
                    youtube
                        .update_video(
                            &broadcast_id,
                            crate::youtube::VideoUpdate {
                                title: Some(setup.title.clone()),
                                description: Some(setup.description.clone()),
                                tags: Some(setup.tags.clone()),
                                category: setup.category_id.clone(),
                                privacy: Some(setup.privacy.clone()),
                            },
                        )
                        .await?;
                    prep.metadata_done = true;
                }
                if !prep.bind_done {
                    if let Some(sid) = setup.stream_id.as_deref().filter(|s| !s.is_empty()) {
                        let id = crate::commands::url_encode(&broadcast_id);
                        let current = youtube
                            .api(&format!("liveBroadcasts?part=contentDetails,status&id={id}"))
                            .await?;
                        let item = &current["items"][0];
                        if !matches!(item["status"]["lifeCycleStatus"].as_str(), Some("created" | "ready")) {
                            return Err(tr("stream.youtube_target_changed").into());
                        }
                        match item["contentDetails"]["boundStreamId"].as_str() {
                            Some(bound) if bound == sid => {}
                            Some(bound) if !bound.is_empty() => return Err(tr("stream.youtube_target_changed").into()),
                            _ => {
                                let stream_id = crate::commands::url_encode(sid);
                                youtube
                                    .data(
                                        "POST",
                                        "",
                                        &format!(
                                            "liveBroadcasts/bind?part=contentDetails&id={id}&streamId={stream_id}"
                                        ),
                                        None,
                                    )
                                    .await?;
                            }
                        }
                    }
                    prep.bind_done = true;
                }
                Ok(())
            }
            .await;
            if result.is_err() {
                prep.state = "failed".into();
                prep.last_error = Some(tr("studio.failed").into());
                store.prepared.insert(cid, prep);
                save_setup_store(&store)?;
                return Err(tr("studio.failed").into());
            }
            let needs_studio = prep.requested_tasks.game_title
                || prep.requested_tasks.dual_format
                || prep.requested_tasks.vertical_key;
            prep.state = if needs_studio { "needsStudio" } else { "ready" }.into();
            prep.last_error = None;
            store.prepared.insert(cid.clone(), prep.clone());
            save_setup_store(&store)?;
            crate::host::changed();
            Ok(json!({"broadcastId": broadcast_id, "state": prep.state}))
        }
        "setup.studio" => {
            let prep = store
                .prepared
                .get(&cid)
                .and_then(|p| p.broadcast_id.as_deref())
                .or_else(|| value["broadcastId"].as_str())
                .ok_or_else(|| tr("studio.changed").to_owned())?;
            let url = format!(
                "https://studio.youtube.com/video/{}/livestreaming",
                crate::commands::url_encode(prep)
            );
            crate::oauth::open_browser(&url);
            Ok(json!({"opened": url}))
        }
        "setup.studio_done" => {
            let Some(prep) = store.prepared.get_mut(&cid) else {
                return Err(tr("studio.changed").into());
            };
            if let Some(bid) = value["broadcastId"].as_str() {
                if prep.broadcast_id.as_deref() != Some(bid) {
                    return Err(tr("studio.changed").into());
                }
            }
            let checked = value["checked"].as_bool().unwrap_or(true);
            match value["taskId"].as_str().unwrap_or_default() {
                "gameTitle" => prep.completed_tasks.game_title = checked,
                "dualFormat" => prep.completed_tasks.dual_format = checked,
                "verticalKey" => prep.completed_tasks.vertical_key = checked,
                _ => return Err(trf("studio.bad_value", &[("name", "taskId")])),
            }
            let all_done = (!prep.requested_tasks.game_title || prep.completed_tasks.game_title)
                && (!prep.requested_tasks.dual_format || prep.completed_tasks.dual_format)
                && (!prep.requested_tasks.vertical_key || prep.completed_tasks.vertical_key);
            prep.state = if all_done { "ready" } else { "needsStudio" }.into();
            let out_state = prep.state.clone();
            save_setup_store(&store)?;
            crate::host::changed();
            Ok(json!({"updated": true, "state": out_state}))
        }
        _ => Err(tr("stream.use_form").into()),
    }
}

async fn run_tiktok_retry(engine: &Rc<Engine>, ctx: &StreamContext) -> Result<Value, String> {
    let title = engine.config().tiktok.next_title.trim().to_owned();
    if title.is_empty() {
        note_tiktok_title_state("empty", None, None);
        crate::host::changed();
        return Ok(json!({"state": "empty"}));
    }
    let tt = ctx.platforms.iter().find(|p| p.slug == "tiktok");
    if !tt.is_some_and(|p| p.ready) {
        return Err(tr("stream.accounts_needed").into());
    }
    let is_live = tt.is_some_and(|p| p.live == Some(true));
    if !is_live {
        // Offline retry never opens a browser or starts a live.
        note_tiktok_title_state("saved", None, None);
        crate::host::changed();
        return Ok(json!({"state": "saved", "title": title}));
    }
    note_tiktok_title_state("applying", None, None);
    crate::host::changed();
    match crate::tiktok_bridge::set_stream_title(engine, &title).await {
        Ok(()) => {
            crate::webcast::room_titled(&title);
            engine.change(|c| {
                if c.tiktok.next_title.trim() == title {
                    c.tiktok.next_title.clear();
                }
            });
            note_tiktok_title_state("applied", None, Some(title.clone()));
            crate::host::changed();
            Ok(json!({"state": "applied", "title": title}))
        }
        Err(why) => {
            note_tiktok_title_state("failed", Some(why.clone()), None);
            crate::host::changed();
            Err(why)
        }
    }
}

/// Form schema for editing YouTube Live Setup (`stream_youtube_setup`).
pub(crate) const YOUTUBE_SETUP_FIELDS: &[F] = &[
    ("title", "Title", W::Text),
    ("description", "Description", W::Multi),
    ("privacy", "Privacy", W::Text),
    ("audience", "Audience", W::Text),
    ("latency", "Latency", W::Text),
    ("dvr", "DVR", W::Bool),
    ("auto_start", "Auto-start", W::Bool),
    ("auto_stop", "Stop when the encoder stops", W::Bool),
    ("stream_id", "YouTube stream key", W::Text),
    ("task_game_title", "Choose the game title", W::Bool),
    ("task_dual_format", "Enable dual format", W::Bool),
    ("task_vertical_key", "Choose the vertical stream key", W::Bool),
];

pub(crate) fn youtube_setup_form(channel_id: &str, stream_inputs: &[(String, String)]) -> Result<Value, String> {
    let cid = if channel_id.is_empty() { "youtube" } else { channel_id };
    let store = load_setup_store();
    let setup = store.setups.get(cid).cloned().unwrap_or_else(|| LiveSetup::blank(cid));
    let audience = match setup.made_for_kids {
        Some(true) => "kids",
        Some(false) => "general",
        None => "",
    };
    let item = json!({
        "id": cid,
        "title": setup.title,
        "description": setup.description,
        "privacy": setup.privacy,
        "audience": audience,
        "latency": setup.latency,
        "dvr": setup.dvr,
        "auto_start": setup.auto_start,
        "auto_stop": setup.auto_stop,
        "stream_id": setup.stream_id.unwrap_or_default(),
        "task_game_title": setup.studio_tasks.game_title,
        "task_dual_format": setup.studio_tasks.dual_format,
        "task_vertical_key": setup.studio_tasks.vertical_key,
    });
    let fields: Vec<_> = YOUTUBE_SETUP_FIELDS
        .iter()
        .map(|field| (field, String::new()))
        .collect();
    let mut form = super::stream::form_json(
        "stream_youtube_setup",
        tr("studio.live_setup"),
        tr("btn.save"),
        &fields,
        item,
        vec![],
    );
    for field in form["fields"].as_array_mut().into_iter().flatten() {
        match field["key"].as_str() {
            Some("latency") => {
                field["choices"] = json!([
                {"id":"normal","label":tr("stream.latency_normal")},
                {"id":"low","label":tr("stream.latency_low")},
                {"id":"ultraLow","label":tr("stream.latency_ultra_low")}])
            }
            Some("stream_id") => {
                field["choices"] = json!(stream_inputs
                    .iter()
                    .map(|(id, label)| json!({"id":id,"label":label}))
                    .collect::<Vec<_>>())
            }
            _ => continue,
        }
        field["strict"] = true.into();
    }
    Ok(form)
}

pub(crate) fn save_youtube_setup(channel_id: &str, item: &Obj) -> Result<Value, String> {
    let cid = if channel_id.is_empty() { "youtube" } else { channel_id };
    let text = |k: &str| {
        item.get(k)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim()
            .to_owned()
    };
    let flag = |k: &str, default: bool| item.get(k).and_then(Value::as_bool).unwrap_or(default);
    let audience = text("audience");
    let made_for_kids = match audience.as_str() {
        "kids" => Some(true),
        "general" => Some(false),
        _ => return Err(tr("stream.youtube_create_audience").into()),
    };
    let privacy = match text("privacy").as_str() {
        "public" => "public",
        "unlisted" => "unlisted",
        _ => "private",
    }
    .to_owned();
    let latency = match text("latency").as_str() {
        "ultraLow" => "ultraLow",
        "normal" => "normal",
        _ => "low",
    }
    .to_owned();
    if !matches!(text("privacy").as_str(), "public" | "unlisted" | "private") {
        return Err(tr("stream.youtube_create_privacy").into());
    }
    super::stream::youtube_create_body(item, crate::oauth::now() as i64)?;
    let mut store = load_setup_store();
    let mut setup = store.setups.get(cid).cloned().unwrap_or_else(|| LiveSetup::blank(cid));
    setup.revision += 1;
    setup.title = text("title");
    setup.description = text("description");
    setup.privacy = privacy;
    setup.made_for_kids = made_for_kids;
    setup.latency = latency;
    setup.dvr = flag("dvr", true);
    setup.auto_start = flag("auto_start", false);
    setup.auto_stop = flag("auto_stop", true);
    let sid = text("stream_id");
    setup.stream_id = (!sid.is_empty()).then_some(sid);
    setup.studio_tasks = StudioTasks {
        game_title: flag("task_game_title", false),
        dual_format: flag("task_dual_format", false),
        vertical_key: flag("task_vertical_key", false),
    };
    store.setups.insert(cid.to_owned(), setup.clone());
    save_setup_store(&store)?;
    crate::host::changed();
    Ok(json!({"saved": true, "channelId": cid, "revision": setup.revision}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::outputs::Output;

    fn sample_output(
        source: &str,
        id: &str,
        name: &str,
        platform: Option<&str>,
        active: Option<bool>,
        vertical: Option<bool>,
        controllable: bool,
    ) -> Output {
        Output {
            id: id.into(),
            source: source.into(),
            name: name.into(),
            platform: platform.map(str::to_owned),
            platform_source: platform.map(|_| "user".into()),
            active,
            reconnecting: Some(false),
            vertical,
            controllable,
            limitation: None,
            required: true,
            key: id.into(),
        }
    }

    fn reset_state() {
        EVERYWHERE.with_borrow_mut(|e| *e = EverywhereState::default());
        TIKTOK_TITLE.with_borrow_mut(|t| *t = TikTokTitleTracker::default());
        SETUP_MEM.with_borrow_mut(|s| *s = Some(SetupStore::default()));
    }

    #[test]
    fn vertical_aggregate_suppressed_when_multistream_exposes_vertical() {
        reset_state();
        let inv = Inventory {
            connection_id: "c1".into(),
            outputs: vec![
                sample_output("main", "o1", "Main", Some("twitch"), Some(false), Some(false), true),
                sample_output(
                    "aitum-multistream",
                    "o2",
                    "TikTok Vertical",
                    Some("tiktok"),
                    Some(false),
                    Some(true),
                    true,
                ),
                sample_output(
                    "aitum-vertical",
                    "o3",
                    "Vertical Group",
                    None,
                    Some(false),
                    Some(true),
                    true,
                ),
            ],
            ..Inventory::default()
        };
        let ctx = StreamContext {
            received: 1,
            inventories: vec![("OBS".into(), inv)],
            ..StreamContext::default()
        };
        let dests = build_destinations(&ctx, &HashMap::new());
        assert_eq!(dests.len(), 2);
        assert!(dests.iter().all(|d| d["source"] != "aitum-vertical-canvas"));
    }

    #[test]
    fn viewers_sum_is_null_when_any_live_platform_has_unknown_viewers() {
        let ctx = StreamContext {
            received: 1,
            platforms: vec![
                PlatformSnap {
                    slug: "twitch",
                    name: "Twitch",
                    channel_id: "t1".into(),
                    shown: true,
                    ready: true,
                    live: Some(true),
                    since: Some(1000),
                    viewers: Some(42),
                    ..PlatformSnap::default()
                },
                PlatformSnap {
                    slug: "kick",
                    name: "Kick",
                    channel_id: "k1".into(),
                    shown: true,
                    ready: true,
                    live: Some(true),
                    since: Some(900),
                    viewers: None,
                    ..PlatformSnap::default()
                },
            ],
            ..StreamContext::default()
        };
        let summary = build_summary(&ctx);
        assert_eq!(summary["viewers"], Value::Null);
        assert_eq!(summary["startedAtMs"], json!(900_000));
        assert_eq!(summary["live"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn conflicting_top_level_review_alias_is_rejected() {
        let req = json!({
            "reviewId": "r1",
            "value": {"reviewId": "r2"}
        });
        assert!(normalize_everywhere_value(&req).is_err());
        let ok_req = json!({
            "reviewId": "r1",
            "selected": [{"platform": "youtube", "channelId": "ch1"}],
            "value": {}
        });
        let norm = normalize_everywhere_value(&ok_req).unwrap();
        assert_eq!(norm["reviewId"], "r1");
        assert_eq!(norm["selected"][0]["channelId"], "ch1");
    }

    #[test]
    fn end_review_includes_ignored_and_reconnecting_but_respects_explicit_exclusions() {
        reset_state();
        let mut kick = sample_output("aitum-multistream", "one", "Kick", None, Some(true), Some(false), true);
        kick.required = false;
        let mut vertical = sample_output(
            "aitum-multistream",
            "two",
            "Vertical",
            None,
            Some(false),
            Some(true),
            true,
        );
        vertical.reconnecting = Some(true);
        let dormant = sample_output("aitum-multistream", "three", "Dormant", None, None, Some(true), true);
        let ctx = StreamContext {
            received: 1,
            inventories: vec![(
                "OBS".into(),
                Inventory {
                    connection_id: "c".into(),
                    outputs: vec![kick, vertical, dormant],
                    ..Default::default()
                },
            )],
            ..Default::default()
        };
        let mut review = EverywhereState {
            review_id: Some("review".into()),
            operation: "stop",
            phase: "review",
            ..Default::default()
        };
        let dests = reviewed_destinations(&ctx, &review);
        assert_eq!(dests[0]["selected"], true);
        assert_eq!(dests[1]["selected"], true);
        assert_eq!(dests[2]["selected"], false);
        assert_eq!(dests[2]["status"]["label"]["key"], "studio.unknown");
        EVERYWHERE.with_borrow_mut(|s| *s = review.clone());
        assert_eq!(build_everywhere(&ctx, &dests, None)["confirm"]["enabled"], true);
        // One that stopped by itself since the review doesn't hold back the others; a new one does.
        let (one, two) = (dests[0]["id"].as_str().unwrap(), dests[1]["id"].as_str().unwrap());
        review.frozen_outputs = vec![("c".into(), one.into()), ("c".into(), two.into())];
        let mut later = ctx.clone();
        later.inventories[0].1.outputs[0].active = Some(false);
        assert_eq!(
            review_holds(&later, &reviewed_destinations(&later, &review), &review),
            Ok(true)
        );
        later.inventories[0].1.outputs[2].active = Some(true);
        assert_eq!(
            review_holds(&later, &reviewed_destinations(&later, &review), &review),
            Ok(false)
        );
        review.overrides.insert(("c".into(), "one".into()), false);
        assert_eq!(reviewed_destinations(&ctx, &review)[0]["selected"], false);
        reset_state();
    }

    #[test]
    fn stale_review_is_rejected_after_obs_generation_changes() {
        reset_state();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        tokio::task::LocalSet::new().block_on(&runtime, async {
            let engine = crate::engine::tests::engine(json!({}));
            let inv = Inventory {
                connection_id: "c_stale".into(),
                outputs: vec![sample_output(
                    "main",
                    "o1",
                    "Main",
                    Some("twitch"),
                    Some(false),
                    Some(false),
                    true,
                )],
                ..Inventory::default()
            };
            let ctx = StreamContext {
                received: 1,
                inventories: vec![("OBS".into(), inv)],
                ..StreamContext::default()
            };
            let rev = run_everywhere(&engine, "everywhere.review", "", &json!({}), &ctx)
                .await
                .unwrap();
            let rid = rev["reviewId"].as_str().unwrap().to_owned();
            // Simulate OBS disconnect bumping connection generation.
            studio::disconnected("c_stale");
            let res = run_everywhere(&engine, "everywhere.confirm", "", &json!({"reviewId": rid}), &ctx).await;
            assert!(res.is_err());
        });
    }

    #[test]
    fn youtube_setup_blocks_auto_start_when_encoder_active_and_tracks_studio_tasks() {
        reset_state();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        tokio::task::LocalSet::new().block_on(&runtime, async {
            let engine = crate::engine::tests::engine(json!({}));
            let mut setup = LiveSetup::blank("ch1");
            setup.title = "Friday Show".into();
            setup.auto_start = true;
            setup.studio_tasks = StudioTasks {
                game_title: true,
                dual_format: true,
                vertical_key: false,
            };
            SETUP_MEM.with_borrow_mut(|s| {
                let st = s.as_mut().unwrap();
                st.setups.insert("ch1".into(), setup.clone());
                st.prepared.insert(
                    "ch1".into(),
                    PreparedLive {
                        broadcast_id: Some("vid1".into()),
                        channel_id: "ch1".into(),
                        revision: 1,
                        state: "needsStudio".into(),
                        title: "Friday Show".into(),
                        privacy: "private".into(),
                        scheduled_at: None,
                        create_done: true,
                        metadata_done: true,
                        bind_done: true,
                        thumbnail_done: None,
                        playlist_done: None,
                        last_error: None,
                        requested_tasks: setup.studio_tasks.clone(),
                        completed_tasks: StudioTasks::default(),
                    },
                );
            });
            let ctx = StreamContext {
                received: 1,
                obs_streaming: true,
                platforms: vec![PlatformSnap {
                    slug: "youtube",
                    name: "YouTube",
                    channel_id: "ch1".into(),
                    shown: true,
                    ready: true,
                    ..PlatformSnap::default()
                }],
                ..StreamContext::default()
            };
            // Auto-start blocked while encoder is sending video.
            let err = run_setup(&engine, "setup.prepare", "ch1", &json!({}), &ctx).await;
            assert!(err.is_err());

            // Manual studio task completion moves state from needsStudio to ready.
            let r1 = run_setup(
                &engine,
                "setup.studio_done",
                "ch1",
                &json!({"broadcastId": "vid1", "taskId": "gameTitle", "checked": true}),
                &ctx,
            )
            .await
            .unwrap();
            assert_eq!(r1["state"], "needsStudio");
            let r2 = run_setup(
                &engine,
                "setup.studio_done",
                "ch1",
                &json!({"broadcastId": "vid1", "taskId": "dualFormat", "checked": true}),
                &ctx,
            )
            .await
            .unwrap();
            assert_eq!(r2["state"], "ready");
        });
    }
}

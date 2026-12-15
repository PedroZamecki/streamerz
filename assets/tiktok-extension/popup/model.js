// What the popup shows, worked out from a sanitized snapshot. Texts are message keys with arguments.
import { PROTOCOL, BRIDGE_PATH } from "../tiktok/protocol.js";
import { project } from "../tiktok/state.js";

const text = (key, ...args) => ({ key, args: args.map(String) });

const HEADER = {
  checking: ["status_checking", "loader-circle"],
  connected: ["status_connected", "circle-check"],
  connecting: ["status_connecting", "loader-circle"],
  disconnected: ["status_disconnected", "circle-off"],
  mismatch: ["status_mismatch", "triangle-alert"],
  unavailable: ["pairing_unavailable", "circle-alert"],
};
const ACCOUNT = {
  ready: ["account_ready", "circle-check"],
  loginRequired: ["account_loginRequired", "circle-alert"],
  loading: ["account_loading", "loader-circle"],
  notActive: ["account_notActive", "circle-dashed"],
  unknown: ["status_checking", "loader-circle"],
};
const REASON = {
  idle: "account_reasonIdle",
  disconnected: "account_reasonDisconnected",
  loadFailed: "account_reasonLoadFailed",
  sessionChanged: "account_reasonSessionChanged",
};

export function header(snapshot, { lost = false } = {}) {
  const state = lost ? "unavailable" : snapshot ? snapshot.connection : "checking";
  const [key, icon] = HEADER[state];
  return { state, text: text(key), icon };
}

function heartbeat(snapshot) {
  if (snapshot.heartbeatMs === null) return text("heartbeat_unavailable");
  return text(snapshot.heartbeatStale ? "heartbeat_stale" : "heartbeat_value", snapshot.heartbeatMs);
}

export function desktop(snapshot) {
  const port = snapshot.port;
  const endpoint = snapshot.host && port ? `${snapshot.host}:${port}` : null;
  const pairing = text("pairing_" + snapshot.pairing);
  let mismatch = null;
  if (snapshot.connection === "mismatch") {
    const range = snapshot.protocolRange;
    mismatch = {
      update: text(snapshot.updateSide === "streamerz" ? "mismatch_updateStreamerz"
        : snapshot.updateSide === "extension" ? "mismatch_updateExtension" : "mismatch_checkVersions"),
      range: range ? text("mismatch_range", PROTOCOL, range.minimum, range.maximum) : text("mismatch_running", PROTOCOL),
    };
  }
  let guidance = null;
  if (snapshot.pendingPort) guidance = text("pairing_pending", snapshot.pendingPort);
  else if (snapshot.pairing === "notPaired") guidance = text("pairing_instructions");
  else if (snapshot.connection === "disconnected") guidance = text("pairing_check");
  return {
    endpoint: endpoint ?? null,
    endpointUrl: endpoint ? `ws://${endpoint}${BRIDGE_PATH}` : null,
    port,
    pairing,
    heartbeat: heartbeat(snapshot),
    guidance,
    mismatch,
    canReconnect: snapshot.pairing !== "notPaired" && snapshot.pairing !== "unavailable" && snapshot.connection !== "connecting",
  };
}

// snapshot is null until the first one arrives, and again when the worker is gone.
export function account(snapshot, { lost = false } = {}) {
  const state = snapshot?.accountState ?? "unknown";
  const [key, icon] = lost ? HEADER.unavailable : ACCOUNT[state];
  const view = { state, text: text(key), icon, handle: null, room: null, reason: null, showLogin: false, showRetry: false };
  if (state === "ready") {
    view.handle = snapshot.handle ? text("account_handle", snapshot.handle) : null;
    view.room = snapshot.roomHandle ? text("room_active", snapshot.roomHandle)
      : snapshot.roomHandle === "" ? text("room_none") : text("room_unknown");
  }
  if (state === "loginRequired") view.showLogin = true;
  if (state === "notActive") {
    view.reason = REASON[snapshot.accountReason] ? text(REASON[snapshot.accountReason]) : null;
    // Reading the account again goes through Streamerz, so it needs the connection.
    view.showRetry = snapshot.connection === "connected";
  }
  return view;
}

export function capacity(snapshot) {
  const queue = snapshot?.capacity;
  if (!queue) return null;
  const line = queue.depth === null ? null
    : queue.limit ? text("queue_ofLimit", queue.depth, queue.limit) : text("queue_depth", queue.depth);
  return {
    line,
    meter: queue.depth !== null && queue.limit ? { value: Math.min(queue.depth, queue.limit), max: queue.limit } : null,
    state: queue.state ? text("queue_" + queue.state) : null,
    nextSendAt: queue.nextSendAt,
  };
}

export function moderation(snapshot) {
  const module = snapshot?.moderation;
  if (!module) return null;
  const amount = (key, value) => (value === null || !module.available ? text("moderation_countUnavailable", key) : text("moderation_count", key, value));
  return {
    controller: module.mode === "controller",
    enabled: module.enabled,
    twitch: amount("Twitch", module.twitch),
    youtube: amount("YouTube", module.youtube),
    connecting: module.connecting ? text("moderation_connecting", module.connecting) : null,
    hint: text(module.mode === "readonly" ? "moderation_manage"
      : !module.enabled ? "moderation_explain"
        : !module.available ? "moderation_failed"
          : module.tab === "unsupported" ? "moderation_unsupported" : "moderation_attachHint"),
    attach: module.mode === "controller" && module.enabled && module.tab === "eligible",
    detach: module.mode === "controller" && module.enabled && (module.tab === "attached" || module.tab === "connecting"),
  };
}

// Only one filled button: pairing recovery first, then reconnect, then opening TikTok.
export function primaryAction(snapshot) {
  if (!snapshot) return "openLive";
  if (snapshot.pairing === "notPaired" || snapshot.pairing === "refused" || snapshot.pendingPort) return "repair";
  if (snapshot.connection === "disconnected" || snapshot.connection === "mismatch") return "reconnect";
  return "openLive";
}

// The text the Copy diagnostics button puts on the clipboard. No handle, room, address or free text.
export function report(snapshot, version) {
  const s = project(snapshot ?? {});
  const known = value => value ?? "unknown";
  const lines = [
    "Streamerz Bridge diagnostics",
    `version: ${/^\d{1,4}(\.\d{1,4}){0,3}$/.test(version) ? version : "unknown"}`,
    `protocol: ${PROTOCOL}`,
    `connection: ${snapshot ? s.connection : "unknown"}`,
    `pairing: ${snapshot ? s.pairing : "unknown"}`,
    `port: ${known(s.port)}`,
    `heartbeatMs: ${known(s.heartbeatMs)}${s.heartbeatStale ? " (stale)" : ""}`,
    `account: ${snapshot ? s.accountState : "unknown"}`,
    "events:",
    ...s.events.map(event => `${new Date(event.at).toISOString()} ${event.code} x${event.count}`),
  ];
  return lines.join("\n") + "\n";
}

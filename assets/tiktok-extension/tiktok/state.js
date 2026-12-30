// What the popup is allowed to see. Everything leaves through project(), which keeps only known
// values: no token, cookie, address, message or error text can pass.
import { DEFAULT_PORT } from "./protocol.js";

export const EVENT_CODES = Object.freeze([
  "desktop.connected", "desktop.disconnected", "desktop.reconnect",
  "pairing.saved", "pairing.refused",
  "protocol.updateDesktop", "protocol.updateExtension",
  "heartbeat.missed",
  "account.ready", "account.loginRequired", "account.loadFailed", "account.sessionChanged",
  "queue.limited", "queue.full",
  "moderation.enabled", "moderation.disabled", "moderation.attached", "moderation.detached", "moderation.failed",
  "unknown",
]);
export const RING_SIZE = 5;
export const CONNECTIONS = Object.freeze(["connected", "connecting", "disconnected", "mismatch"]);
export const PAIRINGS = Object.freeze(["paired", "notPaired", "saved", "refused", "unavailable"]);
export const ACCOUNT_STATES = Object.freeze(["ready", "loginRequired", "loading", "notActive"]);
export const ACCOUNT_REASONS = Object.freeze(["idle", "disconnected", "loadFailed", "sessionChanged"]);
export const QUEUE_STATES = Object.freeze(["ready", "paced", "limited", "full", "unavailable"]);
export const HOSTS = Object.freeze(["127.0.0.1", "localhost", "[::1]"]);
export const TAB_STATES = Object.freeze(["eligible", "attached", "connecting", "unsupported"]);

// TikTok handles are at most 24 characters, which also keeps credentials out of this field.
const HANDLE_RE = /^[A-Za-z0-9._]{1,24}$/;

export function cleanHandle(value) {
  if (typeof value !== "string" || !HANDLE_RE.test(value) || value === "." || value === "..") return null;
  return value;
}

export function validPort(value) {
  const text = typeof value === "number" ? String(value) : typeof value === "string" ? value.trim() : "";
  if (!/^[0-9]{1,5}$/.test(text)) return null;
  const port = Number(text);
  return port >= 1 && port <= 65535 ? port : null;
}

const oneOf = (value, list, fallback) => (list.includes(value) ? value : fallback);
const count = value => (Number.isSafeInteger(value) && value >= 0 ? Math.min(value, 1_000_000) : null);
const millis = value => (Number.isFinite(value) && value >= 0 ? Math.min(Math.round(value), 3_600_000) : null);

function range(value) {
  const minimum = count(value?.minimum), maximum = count(value?.maximum);
  return minimum === null || maximum === null || minimum > maximum ? null : { minimum, maximum };
}

function capacity(value) {
  if (!value || typeof value !== "object") return null;
  const depth = count(value.depth);
  const limit = count(value.limit);
  const state = oneOf(value.state, QUEUE_STATES, null);
  if (depth === null && state === null) return null;
  const next = Number.isSafeInteger(value.nextSendAt) && value.nextSendAt > 0 ? value.nextSendAt : null;
  return { depth, limit: limit || null, state, nextSendAt: next };
}

function moderation(value) {
  if (!value || typeof value !== "object") return null;
  const mode = oneOf(value.mode, ["controller", "readonly"], null);
  if (!mode) return null;
  return {
    mode,
    enabled: value.enabled === true,
    available: value.available !== false,
    twitch: count(value.twitch),
    youtube: count(value.youtube),
    connecting: count(value.connecting) ?? 0,
    tab: oneOf(value.tab, TAB_STATES, null),
  };
}

export function cleanEvent(entry) {
  const code = oneOf(entry?.code, EVENT_CODES, "unknown");
  const at = Number.isSafeInteger(entry?.at) && entry.at >= 0 && entry.at < 8_640_000_000_000_000 ? entry.at : 0;
  return { code, component: code.split(".")[0], at, count: Math.max(1, count(entry?.count) ?? 1) };
}

// A desktop diagnostic carries just a known code, never the popup snapshot.
export const DIAGNOSTICS = Object.freeze([
  "page.opening", "page.restored", "page.idle", "page.closed",
  "page.unreachable", "page.failed", "page.replacing", "account.ready",
  "account.loadFailed", "account.loginRequired", "account.sessionChanged", "heartbeat.missed",
  "heartbeat.recovered", "relay.opened", "relay.closed", "send.pending",
  "send.recalled", "send.unknown", "send.recordFailed",
]);

export function project(raw) {
  if (Object.hasOwn(raw, "diagnostic")) {
    const code = oneOf(raw.diagnostic, DIAGNOSTICS, null);
    return code && { op: "diagnostic", code };
  }
  return {
    revision: count(raw.revision) ?? 0,
    connection: oneOf(raw.connection, CONNECTIONS, "disconnected"),
    pairing: oneOf(raw.pairing, PAIRINGS, "unavailable"),
    host: oneOf(raw.host, HOSTS, null),
    port: validPort(raw.port),
    pendingPort: validPort(raw.pendingPort),
    protocolRange: range(raw.protocolRange),
    updateSide: oneOf(raw.updateSide, ["streamerz", "extension"], null),
    heartbeatMs: millis(raw.heartbeatMs),
    heartbeatStale: raw.heartbeatStale === true,
    accountState: oneOf(raw.accountState, ACCOUNT_STATES, "notActive"),
    accountReason: oneOf(raw.accountReason, ACCOUNT_REASONS, null),
    handle: cleanHandle(raw.handle),
    // "" is a confirmed "no active room", null is "not reported".
    roomHandle: raw.roomHandle === "" ? "" : cleanHandle(raw.roomHandle),
    capacity: capacity(raw.capacity),
    moderation: moderation(raw.moderation),
    events: (Array.isArray(raw.events) ? raw.events : []).slice(0, RING_SIZE).map(cleanEvent),
  };
}

export function createRing(now = Date.now) {
  const entries = [];
  return {
    record(code) {
      const event = cleanEvent({ code, at: now() });
      if (entries[0]?.code === event.code) {
        entries[0] = { ...event, count: entries[0].count + 1 };
      } else {
        entries.unshift(event);
        if (entries.length > RING_SIZE) entries.length = RING_SIZE;
      }
    },
    entries: () => entries.map(entry => ({ ...entry })),
  };
}

export function createState({ now = Date.now } = {}) {
  const ring = createRing(now);
  const listeners = new Set();
  const raw = {
    connection: "disconnected", pairing: "notPaired", host: "127.0.0.1", port: DEFAULT_PORT, pendingPort: null,
    protocolRange: null, updateSide: null, heartbeatMs: null, heartbeatStale: false,
    accountState: "notActive", accountReason: "idle", handle: null, roomHandle: null,
    capacity: null, moderation: null,
  };
  let revision = 0;
  let last = "";
  const current = () => project({ ...raw, revision, events: ring.entries() });
  function publish() {
    // Nothing is computed while no popup is open.
    if (!listeners.size) return;
    const next = current();
    const key = JSON.stringify({ ...next, revision: 0 });
    if (key === last) return;
    last = key;
    next.revision = ++revision;
    for (const listener of [...listeners]) listener(next);
  }
  return {
    raw,
    update(patch) {
      Object.assign(raw, patch);
      publish();
    },
    record(code) {
      ring.record(code);
      publish();
    },
    snapshot: current,
    subscribe(listener) {
      listeners.add(listener);
      const first = current();
      last = JSON.stringify({ ...first, revision: 0 });
      listener(first);
      return () => listeners.delete(listener);
    },
  };
}

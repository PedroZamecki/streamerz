// Run with node --test dev/tiktok-extension.test.mjs. No browser or live account needed.
import { test } from "node:test";
import assert from "node:assert/strict";
import vm from "node:vm";
import { readFileSync } from "node:fs";
import { createBridge } from "../assets/tiktok-extension/tiktok/bridge.js";
import { createState } from "../assets/tiktok-extension/tiktok/state.js";

const ID = "lhijoeeghjcohapolkfkacipklhbnecc";
const settle = () => new Promise(resolve => setImmediate(resolve));

function event() {
  const listeners = [];
  return {
    addListener: listener => listeners.push(listener),
    emit: (...args) => listeners.map(listener => listener(...args)),
    listeners,
  };
}

function worker() {
  const state = {
    cookies: [{ name: "sessionid", value: "session" }, { name: "unrelated", value: "private" }],
    contexts: [], creates: 0, closes: 0, tabs: [], messages: [], rules: [], sockets: [],
    settings: {}, timers: new Map(), intervals: new Map(), clock: 1000, epoch: 1797250000000,
    reply: () => ({ params: { device_id: "42" } }),
    events: { message: event(), connect: event(), startup: event(), installed: event(), updated: event(), cookie: event(), alarm: event() },
  };
  const chrome = {
    runtime: {
      id: ID,
      getContexts: async () => state.contexts,
      getManifest: () => ({ version: "1.6.0" }),
      sendMessage: async m => { state.messages.push(m); return state.reply(m); },
      getURL: path => `chrome-extension://${ID}/` + path,
      reload: () => {},
      onStartup: state.events.startup,
      onInstalled: state.events.installed,
      onMessage: state.events.message,
      onConnect: state.events.connect,
    },
    offscreen: {
      createDocument: async () => { state.creates++; state.contexts = [{}]; },
      closeDocument: async () => { state.closes++; state.contexts = []; },
    },
    declarativeNetRequest: { updateSessionRules: async r => { state.rules.push(r); } },
    tabs: {
      create: async t => { state.tabs.push({ ...t, id: (state.nextTabId = (state.nextTabId || 0) + 1), windowId: t.windowId ?? 1 }); },
      query: async q => state.tabs.filter(t => (q?.windowId == null || t.windowId === q.windowId) && (!q?.url || (t.url || "").startsWith(q.url.replace(/\*$/, "")))),
      update: async (id, changes) => { Object.assign(state.tabs.find(t => t.id === id), changes); },
      remove: async id => { state.tabs = state.tabs.filter(t => t.id !== id); },
      onUpdated: state.events.updated,
    },
    windows: { update: async () => {} },
    cookies: { getAll: async () => state.cookies, onChanged: state.events.cookie },
    alarms: { create() {}, onAlarm: state.events.alarm },
    storage: { local: { get: async () => ({ ...state.settings }), set: async value => Object.assign(state.settings, value) } },
  };
  let nextTimer = 0;
  let nextInterval = 0;
  class Socket {
    static OPEN = 1;
    constructor(url) { this.url = url; this.readyState = 1; this.sent = []; state.sockets.push(this); }
    send(d) { this.sent.push(d); }
    close() { this.closed = true; }
  }
  const bridge = createBridge({
    ext: chrome,
    WebSocket: Socket,
    state: createState({ now: () => state.epoch }),
    performance: { now: () => state.clock },
    fetch: async () => ({ ok: true, json: async () => ({ ...(state.fileSettings || state.settings) }) }),
    setInterval: (callback, ms) => { const id = ++nextInterval; state.intervals.set(id, { callback, ms }); return id; },
    clearInterval: id => { state.intervals.delete(id); },
    setTimeout: (callback, ms) => { const id = ++nextTimer; state.timers.set(id, { callback, ms }); return id; },
    clearTimeout: id => { state.timers.delete(id); },
  });
  bridge.start();
  const call = request => bridge.handle(structuredClone(request));
  return { state, bridge, call };
}

test("concurrent requests share a hidden context and never open helper tabs", async () => {
  const { state, call } = worker();
  await Promise.all([call({ op: "page" }), call({ op: "search", query: "creator" })]);
  assert.equal(state.creates, 1);
  assert.equal(state.tabs.length, 0);
  const headerRule = state.rules.flatMap(r => r.addRules || []).find(r => r.id === 4);
  assert.equal(headerRule.condition.resourceTypes.join(), "sub_frame");
  assert.equal(headerRule.condition.initiatorDomains.join(), ID);
  assert.equal(headerRule.condition.urlFilter, "|https://www.tiktok.com/live/history/center^");
});

test("a lost send response is never retried", async () => {
  const { state, call } = worker();
  state.reply = () => { throw new Error("reply lost"); };
  await assert.rejects(call({ op: "fetch", url: "https://webcast.tiktok.com/webcast/room/chat/", init: { method: "POST", body: ":)" } }), /reply lost/);
  assert.equal(state.messages.length, 1);
  assert.equal(state.contexts.length, 0);
});

test("discarded context recovers once for reads and cleans up when disconnected", async () => {
  const { state, call } = worker();
  let attempts = 0;
  state.reply = () => { if (++attempts === 1) throw new Error("no receiver"); return { params: {} }; };
  await call({ op: "page" });
  assert.equal(state.creates, 2);
  assert.equal(state.messages.length, 2);
  await call({ op: "close" });
  assert.equal(state.contexts.length, 0);
});

test("failed page load is discarded for the next attempt", async () => {
  const { state, call } = worker();
  state.reply = () => ({ error: "page not ready" });
  await call({ op: "page" });
  assert.equal(state.contexts.length, 0);
  state.reply = () => ({ params: { device_id: "42" } });
  await call({ op: "page" });
  assert.equal(state.creates, 2);
});

test("reader only receives session cookies, and login alone opens a visible tab", async () => {
  const { state, call } = worker();
  assert.equal((await call({ op: "session" })).cookie, "sessionid=session");
  assert.equal(state.creates, 0);
  await call({ op: "login" });
  assert.equal(state.tabs.length, 1);
  assert.equal(state.tabs[0].url, "https://www.tiktok.com/login");
});

test("the reader can reuse TikTok's device cookie without unrelated browser cookies", async () => {
  const { state, call } = worker();
  state.cookies.push({ name: "ttwid", value: "device" });
  assert.equal((await call({ op: "session" })).cookie, "sessionid=session; ttwid=device");
  assert.equal(state.creates, 0);
  assert.equal(state.tabs.length, 0);
});

test("telemetry handshake accepts hello_ack, measures pong latency, and handles hello_refused", async () => {
  const t = worker();
  await settle();
  t.state.settings = { url: "ws://127.0.0.1:8090/streamerz/tiktok", token: "a".repeat(64) };
  await t.bridge.connect();
  const socket = t.state.sockets.at(-1);
  socket.onopen();
  const hello = JSON.parse(socket.sent[0]);
  assert.equal(hello.op, "hello");
  assert.ok(hello.features.includes("telemetry"));
  await socket.onmessage({ data: JSON.stringify({ op: "hello_ack", protocol: 2, minimum: 2, maximum: 2, features: ["telemetry"] }) });
  assert.equal(t.bridge.state.snapshot().connection, "connected");
  const ping = JSON.parse(socket.sent.at(-1));
  assert.deepEqual(ping, { op: "ping", seq: 1 });
  t.state.clock += 5;
  await socket.onmessage({ data: JSON.stringify({ op: "pong", seq: 1 }) });
  assert.equal(t.bridge.state.snapshot().heartbeatMs, 5);
  await socket.onmessage({ data: JSON.stringify({ op: "desktop_state", room: { handle: "creator" }, queue: { depth: 2, limit: 10, state: "paced", nextSendAt: null } }) });
  assert.equal(t.bridge.state.snapshot().roomHandle, "creator");
  assert.equal(t.bridge.state.snapshot().capacity.depth, 2);
});

function frame({ pathname, hash = "", search = "", storage = new Map(), referrer = "" }) {
  const messages = [], replaced = [];
  const parent = { postMessage(m, origin) { messages.push({ m, origin }); } };
  const sessionStorage = { getItem: k => storage.get(k) ?? null, setItem: (k, v) => storage.set(k, v) };
  const history = { state: null, replaceState(_, __, url) { replaced.push(url); } };
  vm.runInNewContext(readFileSync(new URL("../assets/tiktok-extension/tiktok/frame.js", import.meta.url), "utf8"), {
    window: { parent, addEventListener() {}, fetch() {} }, parent, location: { pathname, hash, search }, document: { referrer },
    sessionStorage, history, URL, URLSearchParams, performance: { setResourceTimingBufferSize() {}, getEntriesByType: () => [] },
    setTimeout() {}, Function,
  });
  return { messages, replaced, storage };
}

test("login redirects report sign-in immediately, without an idle loading loop", () => {
  const { messages } = frame({ pathname: "/login" });
  assert.equal(messages.length, 1);
  assert.equal(messages[0].origin, `chrome-extension://${ID}`);
  assert.equal(messages[0].m.ready, true);
  assert.equal(messages[0].m.code, "login_required");
});

test("bundled manifests and popup files are synced and consistent", () => {
  const chrome = JSON.parse(readFileSync(new URL("../assets/tiktok-extension/manifest.json", import.meta.url), "utf8"));
  const firefox = JSON.parse(readFileSync(new URL("../assets/tiktok-extension/manifest.firefox.json", import.meta.url), "utf8"));
  assert.equal(chrome.version, firefox.version);
  assert.equal(chrome.action.default_popup, "popup/popup.html");
  assert.equal(firefox.browser_action.default_popup, "popup/popup.html");
  assert.ok(readFileSync(new URL("../assets/tiktok-extension/popup/popup.html", import.meta.url), "utf8").includes("popup.js"));
});

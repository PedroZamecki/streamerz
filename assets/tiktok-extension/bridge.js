// The browser owns the account. TikTok runs in an offscreen frame, never a visible helper tab.
// Firefox's `browser` answers with promises in every manifest version; Chromium has only `chrome`.
const ext = globalThis.browser ?? chrome;
const ORIGIN = "https://www.tiktok.com";
const PAGE = ORIGIN + "/live/history/center";
const PROTOCOL = 2;
let ws = null;
let creating = null;
let generation = 0;
let connecting = false;
let pingTimer = null;
// A lost connection is tried again soon, a little later each time (the minute alarm stays as the
// backstop for when the browser had put this worker to sleep).
const RETRY = [1000, 2000, 5000, 10000, 30000];
let retries = 0;
let retryTimer = null;
function retrySoon() {
  if (retryTimer != null) return;
  const wait = RETRY[Math.min(retries++, RETRY.length - 1)];
  retryTimer = setTimeout(() => { retryTimer = null; connect(); }, wait);
}
// A live's WebSocket the TikTok frame keeps open for Streamerz: the hidden context stays while it is.
let relaying = false;
function push(message) {
  if (ws?.readyState === WebSocket.OPEN) { try { ws.send(JSON.stringify(message)); } catch {} }
  if (message.op === "relay_closed") {
    relaying = false;
    if (!running && hasContext) touch();
  }
}

function stopPing() {
  if (pingTimer != null) { clearInterval(pingTimer); pingTimer = null; }
}

function disconnect() {
  stopPing();
  if (!ws) return;
  const old = ws;
  ws = null;
  generation++;
  old.onclose = null;
  try { old.close(); } catch {}
  closeContext().catch(() => {});
}

// The context expires after 90 s without a request: never under one that is running.
let idleTimer = null;
let running = 0;
let hasContext = false;
function awake() {
  if (idleTimer) { clearTimeout(idleTimer); idleTimer = null; }
}
function touch() {
  awake();
  idleTimer = setTimeout(() => { closeContext().catch(() => {}); }, 90000);
}

const hasOffscreen = typeof ext.offscreen !== "undefined";
let ffFrame = null;
let ffPending = new Map();
let ffNext = 0;
let ffReadyResolve = null;
let ffReady = new Promise(resolve => { ffReadyResolve = resolve; });

function setupFirefoxListener() {
  window.addEventListener("message", e => {
    if (e.source !== ffFrame?.contentWindow || e.origin !== ORIGIN || e.data?.streamerz !== true) return;
    if (e.data.ready) { ffReadyResolve?.({ error: e.data.error, code: e.data.code }); return; }
    if (e.data.push) { push(e.data.push); return; }
    const p = ffPending.get(e.data.id);
    if (p) { clearTimeout(p.timer); ffPending.delete(e.data.id); p.resolve(e.data.result); }
  });
}

async function closeContext() {
  if (relaying) push({ op: "relay_closed", reason: "closed with the TikTok frame" });
  awake();
  if (creating) await creating.catch(() => {});
  hasContext = false;
  if (hasOffscreen) {
    if ((await ext.runtime.getContexts({ contextTypes: ["OFFSCREEN_DOCUMENT"] })).length) {
      await ext.offscreen.closeDocument();
    }
  } else if (ffFrame) {
    ffFrame.remove();
    ffFrame = null;
    const ready = ffReadyResolve;
    ffReadyResolve = null;
    ready?.({ error: "Streamerz closed" });
    for (const p of ffPending.values()) {
      clearTimeout(p.timer);
      p.resolve({ error: "Streamerz closed" });
    }
    ffPending.clear();
  }
  await ext.declarativeNetRequest.updateSessionRules({ removeRuleIds: [1, 2, 3, 4, 5, 6] });
}

async function context() {
  if (creating) return creating;
  creating = (async () => {
    if (hasOffscreen) {
      if ((await ext.runtime.getContexts({ contextTypes: ["OFFSCREEN_DOCUMENT"] })).length) return;
    } else if (ffFrame) {
      return;
    }
    const cookies = await ext.cookies.getAll({ url: "https://www.tiktok.com/" });
    if (!cookies.some(c => c.name === "sessionid" && c.value)) throw Object.assign(new Error("Log in to TikTok from Accounts > TikTok > Set up."), { code: "login_required" });
    const block = { type: "block" };
    await ext.declarativeNetRequest.updateSessionRules({ removeRuleIds: [1, 2, 3, 4, 5, 6], addRules: [
      { id: 1, priority: 1, action: block, condition: { tabIds: [-1],
        requestDomains: ["tiktok.com", "tiktokcdn.com", "tiktokcdn-us.com", "tiktokcdn-eu.com", "tiktokv.com", "ibyteimg.com", "ibytedtos.com", "ttwstatic.com"],
        resourceTypes: ["image", "media", "font", "stylesheet"] } },
      { id: 2, priority: 1, action: block, condition: { tabIds: [-1],
        requestDomains: ["mon.tiktokv.com", "mon-sg.tiktokv.com", "mcs-sg.tiktokv.com", "libraweb-sg.tiktok.com", "analytics.tiktok.com"] } },
      { id: 3, priority: 1, action: block, condition: { tabIds: [-1], urlFilter: "||webcast.tiktok.com/webcast/feed/" } },
      // Only our offscreen frame / background iframe may embed this one page. Normal browser tabs keep their headers.
      { id: 4, priority: 1, action: { type: "modifyHeaders", responseHeaders: [{ header: "x-frame-options", operation: "remove" }] },
        condition: { urlFilter: "|" + PAGE + "^", resourceTypes: ["sub_frame"],
          initiatorDomains: [new URL(ext.runtime.getURL("")).hostname] } },
      // Block video players and sentry error tracking to slash background RAM
      { id: 5, priority: 1, action: block, condition: { tabIds: [-1], urlFilter: "||tiktokcdn.com/*xgplayer*" } },
      { id: 6, priority: 1, action: block, condition: { tabIds: [-1], urlFilter: "*sentry*" } },
    ] });
    if (hasOffscreen) {
      try {
        await ext.offscreen.createDocument({ url: "offscreen.html", reasons: ["IFRAME_SCRIPTING"],
          justification: "Use TikTok's signed requests without opening a tab or window." });
      } catch (err) {
        await ext.declarativeNetRequest.updateSessionRules({ removeRuleIds: [1, 2, 3, 4, 5, 6] }).catch(() => {});
        throw err;
      }
    } else {
      ffReady = new Promise(resolve => { ffReadyResolve = resolve; });
      ffFrame = document.createElement("iframe");
      ffFrame.src = PAGE + "#streamerz-parent=" + encodeURIComponent(location.origin);
      ffFrame.style.display = "none";
      if (!window.__ffListener) {
        window.__ffListener = true;
        setupFirefoxListener();
      }
      document.body.appendChild(ffFrame);
    }
  })().then(() => { hasContext = true; });
  try { await creating; } finally { creating = null; }
}

const TIKTOK_HANDLE_RE = /^[a-zA-Z0-9._]{1,64}$/;
function moderationHandoffUrl(m) {
  const target = m.target === "user_profile" ? "user_profile" : "live";
  const clean = value => String(value || "").trim().replace(/^@+/, "");
  const channel = clean(m.channel);
  if (!TIKTOK_HANDLE_RE.test(channel) || channel === "." || channel === "..") {
    throw Object.assign(new Error("Invalid TikTok channel handle."), { code: "invalid_target" });
  }
  if (target === "user_profile") {
    const user = clean(m.user);
    if (!TIKTOK_HANDLE_RE.test(user) || user === "." || user === "..") {
      throw Object.assign(new Error("Invalid TikTok username."), { code: "invalid_target" });
    }
    return { target, url: `${ORIGIN}/@${user}` };
  }
  return { target, url: `${ORIGIN}/@${channel}/live` };
}

function sameTikTokPath(tabUrl, expectedUrl) {
  try {
    const a = new URL(tabUrl || "");
    const b = new URL(expectedUrl);
    return a.origin === b.origin && a.pathname.replace(/\/+$/, "").toLowerCase() === b.pathname.replace(/\/+$/, "").toLowerCase();
  } catch {
    return false;
  }
}

async function handle(m) {
  const epoch = generation;
  if (m.op === "close") { await closeContext(); return {}; }
  if (m.op === "login") {
    const existing = (await ext.tabs.query({ url: "https://www.tiktok.com/login*" })).find(t => !t.incognito);
    if (existing) {
      await ext.tabs.update(existing.id, { active: true });
      await ext.windows.update(existing.windowId, { focused: true });
      return {};
    }
    await ext.tabs.create({ url: "https://www.tiktok.com/login", active: true });
    return {};
  }
  if (m.op === "moderation_handoff") {
    const { target, url } = moderationHandoffUrl(m);
    const tabs = await ext.tabs.query({ url: `${ORIGIN}/*` });
    if (epoch !== generation) throw Object.assign(new Error("Streamerz closed"), { code: "stale_session" });
    const existing = tabs.find(t => !t.incognito && sameTikTokPath(t.url, url));
    if (existing) {
      await ext.tabs.update(existing.id, { active: true });
      if (epoch !== generation) throw Object.assign(new Error("Streamerz closed"), { code: "stale_session" });
      await ext.windows.update(existing.windowId, { focused: true });
      if (epoch !== generation) throw Object.assign(new Error("Streamerz closed"), { code: "stale_session" });
      return { ok: true, reused: true, target, url };
    }
    await ext.tabs.create({ url, active: true });
    if (epoch !== generation) throw Object.assign(new Error("Streamerz closed"), { code: "stale_session" });
    return { ok: true, reused: false, target, url };
  }
  if (m.op === "session") {
    const keep = new Set(["ttwid", "sessionid", "sessionid_ss", "sid_tt", "sid_guard", "uid_tt", "tt-target-idc"]);
    const cookies = await ext.cookies.getAll({ url: "https://www.tiktok.com/" });
    return { cookie: cookies.filter(c => keep.has(c.name)).map(c => c.name + "=" + c.value).join("; ") };
  }
  if (m.op === "relay_close") {
    relaying = false;
    if (m.reset) { await closeContext(); return {}; }
    if (hasContext) await (hasOffscreen ? askOffscreen(m, epoch) : askFrame(m)).catch(() => {});
    if (!running && hasContext) touch();
    return {};
  }
  if (m.op === "relay_send") {
    if (relaying && hasContext) await (hasOffscreen ? askOffscreen(m, epoch) : askFrame(m)).catch(() => {});
    return {};
  }
  if (!["page", "fetch", "search", "relay_open"].includes(m.op)) throw new Error("unknown request " + m.op);
  running++;
  awake();
  try {
    await context();
    if (epoch !== generation) throw new Error("Streamerz closed");
    const result = await (hasOffscreen ? askOffscreen(m, epoch) : askFrame(m));
    if (result?.error && m.op !== "relay_open") await closeContext();
    if (m.op === "relay_open" && result?.ok) relaying = true;
    return result;
  } finally {
    if (!--running && hasContext && !relaying) touch();
  }
}

async function askOffscreen(m, epoch) {
  try { return await ext.runtime.sendMessage({ target: "offscreen", request: m }); }
  catch (error) {
    if (epoch !== generation) throw error;
    await closeContext();
    if (m.op === "fetch" && (m.init?.method || "GET").toUpperCase() !== "GET") throw error;
    await context();
    if (epoch !== generation) throw new Error("Streamerz closed");
    return ext.runtime.sendMessage({ target: "offscreen", request: m });
  }
}

async function askFrame(m) {
  const frame = ffFrame;
  try {
    const state = await Promise.race([ffReady, new Promise((_, reject) => {
      const timer = setTimeout(() => reject(new Error("TikTok didn't load. Try again, or log in from Accounts.")), 30000);
      ffReady.then(() => clearTimeout(timer));
    })]);
    if (state.error) throw Object.assign(new Error(state.error), { code: state.code });
    if (!ffFrame?.contentWindow) throw new Error("Streamerz closed");
  } catch (error) {
    // A frame that didn't load never will: the next request gets a new one.
    if (frame && ffFrame === frame) await closeContext().catch(() => {});
    throw error;
  }
  return new Promise(resolve => {
    const id = ++ffNext;
    const timer = setTimeout(() => { ffPending.delete(id); resolve({ error: "TikTok didn't answer. Try again." }); }, 30000);
    ffPending.set(id, { resolve, timer });
    ffFrame.contentWindow.postMessage({ streamerz: true, id, request: m }, ORIGIN);
  });
}

const SETUP_RE = /^file:\/\/.*\/tiktok-setup\.html([?#]|$)/;

async function closeSetupTabs() {
  const tabs = (await ext.tabs.query({})).filter(t => SETUP_RE.test(t.url || ""));
  for (const tab of tabs) {
    const sameWindow = await ext.tabs.query({ windowId: tab.windowId });
    if (sameWindow.length <= 1) await ext.tabs.create({ windowId: tab.windowId });
    await ext.tabs.remove(tab.id).catch(() => {});
  }
}

// Where Streamerz is and its pairing token. A copy Streamerz wrote to disk has them in config.json; a
// copy from a store learns them from the setup page Streamerz opens (#pair=... in its address).
function pairingFrom(address) {
  if (!SETUP_RE.test(address || "")) return null;
  const hash = (address.split("#")[1] || "");
  const params = new URLSearchParams(hash);
  const url = params.get("url") || "", token = params.get("token") || "";
  if (!/^ws:\/\/(127\.0\.0\.1|localhost|\[::1\]):\d+\/streamerz\/tiktok$/.test(url) || !/^[0-9a-f]{64}$/.test(token)) return null;
  return { url, token };
}

async function remember(pairing) {
  const known = await ext.storage.local.get(["url", "token"]);
  if (known.url === pairing.url && known.token === pairing.token) return false;
  await ext.storage.local.set(pairing);
  return true;
}

// A setup page already open (the extension was installed from it, or the browser restarted).
async function pairFromOpenTabs() {
  for (const tab of await ext.tabs.query({})) {
    const pairing = pairingFrom(tab.url);
    if (pairing && await remember(pairing)) disconnect();
  }
}

// The files this copy was started with (config.json's "build"): when Streamerz writes new ones, the
// next connection attempt restarts the extension once, so the browser runs them.
let loadedBuild;
async function settings() {
  let bundled;
  try {
    const response = await fetch(ext.runtime.getURL("config.json"), { cache: "no-store" });
    if (response.ok) {
      const s = await response.json();
      const build = s.build || "";
      if (loadedBuild === undefined) loadedBuild = build;
      else if (build !== loadedBuild) { ext.runtime.reload(); return null; }
      if (s.url && s.token) bundled = s;
    }
  } catch {}
  // An explicit pairing is newer than the defaults shipped with an unpacked copy. Keep reading the
  // build above so changed local files still reload, but never undo a user's re-pair to another port.
  try {
    const stored = await ext.storage.local.get(["url", "token"]);
    if (stored.url && stored.token) return stored;
  } catch {}
  return bundled || null;
}

async function connect() {
  if (ws || connecting) return;
  connecting = true;
  let s;
  try { s = await settings(); }
  finally { connecting = false; }
  if (ws || !s) return;
  let socket;
  try { socket = new WebSocket(s.url); } catch { return; }
  ws = socket;
  let paired = false;
  socket.onopen = () => {
    if (ws !== socket) return;
    stopPing();
    pingTimer = setInterval(() => {
      if (ws === socket && socket.readyState === WebSocket.OPEN) {
        try { socket.send('{"op":"ping"}'); } catch {}
      }
    }, 20000);
    socket.send(JSON.stringify({ op: "hello", token: s.token, protocol: PROTOCOL,
      version: ext.runtime.getManifest().version, features: ["relay", "moderation_handoff"] }));
  };
  socket.onmessage = async e => {
    let m;
    try { m = JSON.parse(e.data); } catch { return; }
    if (!m || typeof m !== "object") return;
    // Heartbeats and acks for the relayed live: nothing to answer.
    if (m.id == null) {
      if (m.op === "relay_send" || m.op === "relay_close") handle(m).catch(() => {});
      return;
    }
    if (!paired) { paired = true; retries = 0; closeSetupTabs().catch(() => {}); }
    let reply;
    try { reply = await handle(m); } catch (err) { reply = { error: String(err.message || err), code: err.code }; }
    if (ws === socket && socket.readyState === WebSocket.OPEN) socket.send(JSON.stringify({ id: m.id, ...reply }));
  };
  socket.onerror = () => {};
  socket.onclose = () => {
    if (ws !== socket) return;
    stopPing(); generation++; ws = null; relaying = false;
    closeContext().catch(() => {});
    retrySoon();
  };
}

// The relayed live's frames, from the offscreen document (Chromium).
ext.runtime.onMessage?.addListener((m, sender) => {
  if (sender.id !== ext.runtime.id || m?.target !== "bridge" || !m.push) return;
  push(m.push);
});

// Session changes invalidate identity and signing state, without polling for a login.
let resetting = null;
ext.cookies.onChanged.addListener(({ cookie }) => {
  if (cookie.name !== "sessionid" || !/(^|\.)tiktok\.com$/.test(cookie.domain.replace(/^\./, "")) || ws?.readyState !== WebSocket.OPEN || resetting) return;
  resetting = closeContext().then(() => {
    if (ws?.readyState === WebSocket.OPEN) ws.send('{"op":"session_changed"}');
  }).catch(() => {}).finally(() => { resetting = null; });
});
async function ensureAlarm() {
  try {
    if (ext.alarms.get && await ext.alarms.get("streamerz")) return;
  } catch {}
  ext.alarms.create("streamerz", { periodInMinutes: 1 });
}
ensureAlarm();
ext.alarms.onAlarm.addListener(connect);
ext.runtime.onStartup.addListener(connect);
// Set up opens its tab in the user's existing profile. Retry there immediately, not a minute later.
ext.tabs.onUpdated.addListener(async (_id, change) => {
  const pairing = pairingFrom(change.url);
  // A new pairing (Streamerz was set up again, or moved to another port) replaces the old connection.
  if (pairing && await remember(pairing)) disconnect();
  if (/^(chrome|edge|brave|vivaldi|opera):\/\/extensions\/?/.test(change.url || "") || SETUP_RE.test(change.url || "")) connect();
});
ext.runtime.onInstalled.addListener(async () => {
  // Upgrade from the visible-tab version: close only the exact tab it recorded as its own.
  // Firefox's persistent background has no session storage (and never had the visible tab).
  const { tabId } = (await ext.storage.session?.get("tabId")) ?? {};
  if (tabId != null) {
    const tab = await ext.tabs.get(tabId).catch(() => null);
    if (tab?.pinned && tab.url === PAGE) await ext.tabs.remove(tabId).catch(() => {});
    await ext.storage.session?.remove("tabId");
  }
  await pairFromOpenTabs().catch(() => {});
  connect();
});
pairFromOpenTabs().catch(() => {}).finally(connect);

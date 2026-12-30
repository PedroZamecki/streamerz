// The browser owns the account. TikTok runs in an offscreen frame, never a visible helper tab.
import { PROTOCOL, FEATURES, ENDPOINT_RE, TOKEN_RE, POPUP_PORT, RELAY_PORT } from "./protocol.js";
import { createState, project, cleanHandle, validPort, HOSTS } from "./state.js";

const ORIGIN = "https://www.tiktok.com";
const PAGE = ORIGIN + "/live/history/center";
const ACCOUNT_PATH = "/passport/web/account/info/";
const OFFSCREEN_URL = "tiktok/offscreen.html";
const POPUP_URL = "popup/popup.html";
const RULES = [1, 2, 3, 4, 5, 6];
const SETUP_RE = /^file:\/\/.*\/tiktok-setup\.html([?#]|$)/;
const TIKTOK_HANDLE_RE = /^[a-zA-Z0-9._]{1,64}$/;
// A lost connection is tried again soon, a little later each time (the half-minute alarm stays as the
// backstop for when the browser had put this worker to sleep).
const RETRY = [1000, 2000, 5000, 10000, 30000];
// How long the hidden TikTok page outlives a lost connection to Streamerz: loading it again takes seconds.
const LINK_GRACE = 60000;
const IDLE = 90000;
// Requests with a key run once. This many answers are kept, for a Streamerz that asks again.
const ANSWERS = 8;
const ANSWER_MAX = 4096;
// A renewed cookie comes as a removal and an addition: looked at once both are in.
const COOKIE_SETTLE = 1000;

const failure = (message, code) => Object.assign(new Error(message), { code });

function moderationHandoffUrl(m) {
  const target = m.target === "user_profile" ? "user_profile" : "live";
  const clean = value => String(value || "").trim().replace(/^@+/, "");
  const channel = clean(m.channel);
  if (!TIKTOK_HANDLE_RE.test(channel) || channel === "." || channel === "..") {
    throw failure("Invalid TikTok channel handle.", "invalid_target");
  }
  if (target === "user_profile") {
    const user = clean(m.user);
    if (!TIKTOK_HANDLE_RE.test(user) || user === "." || user === "..") {
      throw failure("Invalid TikTok username.", "invalid_target");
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

// Where Streamerz is and its pairing token. A copy Streamerz wrote to disk has them in config.json; a
// copy from a store learns them from the setup page Streamerz opens (#pair=... in its address).
function pairingFrom(address) {
  if (!SETUP_RE.test(address || "")) return null;
  const hash = (address.split("#")[1] || "");
  const params = new URLSearchParams(hash);
  const url = params.get("url") || "", token = params.get("token") || "";
  const match = ENDPOINT_RE.exec(url);
  if (!match || !validPort(match[2]) || !TOKEN_RE.test(token)) return null;
  return { url, token };
}

function endpoint(url) {
  try {
    const u = new URL(url);
    return { host: HOSTS.includes(u.hostname) ? u.hostname : null, port: validPort(u.port || "80") };
  } catch {
    return { host: null, port: null };
  }
}

export function createBridge(env) {
  const { ext } = env;
  const global = globalThis;
  const Socket = env.WebSocket ?? global.WebSocket;
  const fetch = env.fetch ?? global.fetch.bind(global);
  const setTimeout = env.setTimeout ?? global.setTimeout.bind(global);
  const clearTimeout = env.clearTimeout ?? global.clearTimeout.bind(global);
  const setInterval = env.setInterval ?? global.setInterval.bind(global);
  const clearInterval = env.clearInterval ?? global.clearInterval.bind(global);
  const clock = env.performance ?? global.performance;
  const state = env.state ?? createState();
  const moderation = env.moderation ?? null;

  let ws = null;
  let creating = null;
  let generation = 0;
  // One deadline covers storage, opening the socket and waiting for the desktop's hello.
  let connecting = null;
  function endAttempt() {
    if (connecting != null) clearTimeout(connecting);
    connecting = null;
  }
  let pingTimer = null;
  let retries = 0;
  let retryTimer = null;
  // A protocol refusal stays until something new happens: retrying the same pair is futile.
  let refusedProtocol = false;
  // TikTok is off in Streamerz: the page goes, and only the alarm looks again.
  let turnedOff = false;
  // Whether this desktop answers pings (it said so in hello_ack).
  let telemetry = false;
  let diagnostics = false;
  function report(code) {
    if (!diagnostics) return;
    const event = project({ diagnostic: code });
    if (event) push(event);
  }
  function recordChange(code) {
    state.record(code);
    report(code);
  }
  let sequence = 0;
  let awaited = null;

  // What outlives this worker while the browser runs, never on disk. Only here in a browser without it.
  const memory = ext.storage.session;
  const known = new Map();
  async function recall(name) {
    if (known.has(name) || !memory) return known.get(name);
    try { return (await memory.get(name))?.[name]; } catch { return undefined; }
  }
  async function keep(name, value) {
    known.set(name, value);
    try { await memory?.set({ [name]: value }); return true; } catch { return false; }
  }
  // Names this browser run's memory of what was sent. Streamerz asks what became of a message only while
  // the same one is here: with another, nobody knows, and asking could post it twice.
  let ledger = "";
  async function openLedger() {
    if (ledger) return;
    const id = (await recall("ledger")) || crypto.randomUUID();
    if (await keep("ledger", id)) ledger = id;
  }

  function retrySoon() {
    if (retryTimer != null) return;
    const wait = RETRY[Math.min(retries++, RETRY.length - 1)];
    retryTimer = setTimeout(() => { retryTimer = null; connect(); }, wait);
  }
  // A live's WebSocket the TikTok frame keeps open for Streamerz: the hidden context stays while it is.
  let relaying = false;
  // Chromium's offscreen page brings the frames, and takes the answers, on one port.
  let relayPort = null;
  function push(message) {
    if (ws?.readyState === Socket.OPEN) { try { ws.send(JSON.stringify(message)); } catch {} }
    if (message.op === "relay_closed") {
      report("relay.closed");
      relaying = false;
      if (!running && hasContext) touch();
    }
  }

  function stopPing() {
    if (pingTimer != null) { clearInterval(pingTimer); pingTimer = null; }
    awaited = null;
    telemetry = false;
    diagnostics = false;
  }

  function ping() {
    if (!telemetry) {
      ws.send('{"op":"ping"}');
      return;
    }
    if (awaited) {
      recordChange("heartbeat.missed");
      // Two in a row: the connection is dead even if the browser hasn't noticed.
      if (state.raw.heartbeatStale) { dropped(ws); return; }
      state.update({ heartbeatStale: true });
    }
    awaited = { seq: ++sequence, at: clock.now() };
    ws.send(JSON.stringify({ op: "ping", seq: awaited.seq }));
  }

  function lost() {
    const patch = { heartbeatMs: null, heartbeatStale: false, roomHandle: null, capacity: null };
    // The TikTok page stays through a short loss, and the account with it.
    if (!hasContext || state.raw.accountState !== "ready") {
      Object.assign(patch, { accountState: "notActive", accountReason: "disconnected", handle: null });
    }
    if (!refusedProtocol) patch.connection = "disconnected";
    if (state.raw.pairing === "paired") patch.pairing = "saved";
    if (state.raw.moderation?.mode === "readonly") patch.moderation = null;
    if (state.raw.connection === "connected") state.record("desktop.disconnected");
    state.update(patch);
  }

  function disconnect() {
    endAttempt();
    stopPing();
    if (!ws) return;
    const old = ws;
    ws = null;
    generation++;
    old.onclose = null;
    try { old.close(); } catch {}
    hasContext = false;
    lost();
    closeContext().catch(() => {});
  }

  // The connection to Streamerz went without being asked to. The TikTok page waits for it to come back.
  function dropped(socket) {
    if (ws !== socket) return;
    endAttempt();
    socket.onclose = null;
    try { socket.close(); } catch {}
    stopPing();
    generation++;
    ws = null;
    if (relaying) {
      relaying = false;
      askPage({ op: "relay_close" }).catch(() => {});
    }
    lost();
    if (hasContext) touch(LINK_GRACE);
    if (!refusedProtocol && !turnedOff) retrySoon();
  }

  // The context expires after 90 s without a request (60 s without Streamerz): never under a running one.
  let idleTimer = null;
  let running = 0;
  let hasContext = false;
  function awake() {
    if (idleTimer) { clearTimeout(idleTimer); idleTimer = null; }
  }
  function touch(after = IDLE) {
    awake();
    idleTimer = setTimeout(() => {
      report("page.idle");
      closeContext().catch(() => {});
    }, after);
  }
  // Which TikTok page this is, so Streamerz knows it is still talking to the same one.
  let pageId = null;
  // Requests in a row that failed inside a page that still answers.
  let stumbles = 0;

  const hasOffscreen = typeof ext.offscreen !== "undefined";
  let ffFrame = null;
  let ffListening = false;
  const ffPending = new Map();
  let ffNext = 0;
  let ffReadyResolve = null;
  let ffReady = new Promise(resolve => { ffReadyResolve = resolve; });

  function setupFirefoxListener() {
    env.window.addEventListener("message", e => {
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
    const wasOpen = hasContext;
    hasContext = false;
    pageId = null;
    stumbles = 0;
    await keep("page", "");
    if (state.raw.accountState === "loading") state.update({ accountState: "notActive", accountReason: "idle" });
    if (!ws && state.raw.accountState === "ready") state.update({ accountState: "notActive", accountReason: "disconnected", handle: null });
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
        p.resolve({ error: "Streamerz closed", code: "unknown" });
      }
      ffPending.clear();
    }
    await ext.declarativeNetRequest.updateSessionRules({ removeRuleIds: RULES });
    if (wasOpen) report("page.closed");
  }

  function loading() {
    if (state.raw.accountState !== "ready") state.update({ accountState: "loading", accountReason: null });
  }

  function signedOut() {
    if (state.raw.accountState !== "loginRequired") recordChange("account.loginRequired");
    state.update({ accountState: "loginRequired", accountReason: null, handle: null, roomHandle: null });
  }

  function loadFailed() {
    if (state.raw.accountState === "loginRequired") return;
    if (state.raw.accountReason !== "loadFailed") recordChange("account.loadFailed");
    state.update({ accountState: "notActive", accountReason: "loadFailed", handle: null });
  }

  // Passive: the account answer Streamerz asks for already says who is signed in.
  function observe(m, result) {
    if (result?.code === "login_required") return signedOut();
    if (result?.error) {
      // One refused request says nothing about the frame: a page that can't load does.
      if (m.op === "page" || state.raw.accountState === "loading") loadFailed();
      return;
    }
    if (m.op !== "fetch" || result?.status !== 200) return;
    let username;
    try {
      const url = new URL(m.url);
      if (url.hostname !== "www.tiktok.com" || url.pathname !== ACCOUNT_PATH) return;
      username = JSON.parse(result.body)?.data?.username;
    } catch {
      return;
    }
    const handle = cleanHandle(username);
    if (!handle) return signedOut();
    if (state.raw.handle !== handle || state.raw.accountState !== "ready") recordChange("account.ready");
    state.update({ accountState: "ready", accountReason: null, handle });
  }

  async function context() {
    if (creating) return creating;
    creating = (async () => {
      if (hasOffscreen) {
        if ((await ext.runtime.getContexts({ contextTypes: ["OFFSCREEN_DOCUMENT"] })).length) {
          if (!hasContext) report("page.restored");
          return;
        }
      } else if (ffFrame) {
        return;
      }
      report("page.opening");
      loading();
      const cookies = await ext.cookies.getAll({ url: "https://www.tiktok.com/" });
      if (!cookies.some(c => c.name === "sessionid" && c.value)) throw failure("Log in to TikTok from Accounts > TikTok > Set up.", "login_required");
      const block = { type: "block" };
      await ext.declarativeNetRequest.updateSessionRules({ removeRuleIds: RULES, addRules: [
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
          await ext.offscreen.createDocument({ url: OFFSCREEN_URL, reasons: ["IFRAME_SCRIPTING"],
            justification: "Use TikTok's signed requests without opening a tab or window." });
        } catch (err) {
          await ext.declarativeNetRequest.updateSessionRules({ removeRuleIds: RULES }).catch(() => {});
          throw err;
        }
      } else {
        ffReady = new Promise(resolve => { ffReadyResolve = resolve; });
        ffFrame = env.document.createElement("iframe");
        ffFrame.src = PAGE + "#streamerz-parent=" + encodeURIComponent(env.location.origin);
        ffFrame.hidden = true;
        if (!ffListening) {
          ffListening = true;
          setupFirefoxListener();
        }
        env.document.body.appendChild(ffFrame);
      }
    })().then(async () => {
      if (!hasContext) {
        // A page this worker didn't open is one an earlier run of it left: still the same page.
        pageId = (await recall("page")) || crypto.randomUUID();
        await keep("page", pageId);
        rememberAccount().catch(() => {});
      }
      hasContext = true;
    });
    try {
      await creating;
    } catch (error) {
      if (error.code === "login_required") signedOut();
      else loadFailed();
      throw error;
    } finally {
      creating = null;
    }
  }

  // Reuses a visible, non-private TikTok tab on exactly this page, else opens one.
  async function showTab(url, epoch) {
    const stale = () => {
      if (epoch !== generation) throw failure("Streamerz closed", "stale_session");
    };
    const tabs = await ext.tabs.query({ url: `${ORIGIN}/*` });
    stale();
    const existing = tabs.find(t => !t.incognito && sameTikTokPath(t.url, url));
    if (existing) {
      await ext.tabs.update(existing.id, { active: true });
      stale();
      await ext.windows.update(existing.windowId, { focused: true });
      stale();
      return true;
    }
    await ext.tabs.create({ url, active: true });
    stale();
    return false;
  }

  async function openLogin() {
    const existing = (await ext.tabs.query({ url: "https://www.tiktok.com/login*" })).find(t => !t.incognito);
    if (existing) {
      await ext.tabs.update(existing.id, { active: true });
      await ext.windows.update(existing.windowId, { focused: true });
      return;
    }
    await ext.tabs.create({ url: "https://www.tiktok.com/login", active: true });
  }

  async function handle(m) {
    const epoch = generation;
    if (m.op === "close") { await closeContext(); return {}; }
    if (m.op === "login") { await openLogin(); return {}; }
    if (m.op === "moderation_handoff") {
      const { target, url } = moderationHandoffUrl(m);
      const reused = await showTab(url, epoch);
      return { ok: true, reused, target, url };
    }
    if (m.op === "session") {
      const keep = new Set(["ttwid", "sessionid", "sessionid_ss", "sid_tt", "sid_guard", "uid_tt", "tt-target-idc"]);
      const cookies = await ext.cookies.getAll({ url: "https://www.tiktok.com/" });
      return { cookie: cookies.filter(c => keep.has(c.name)).map(c => c.name + "=" + c.value).join("; ") };
    }
    if (m.op === "relay_close") {
      relaying = false;
      if (m.reset) { await closeContext(); return {}; }
      if (hasContext) await askPage(m, epoch).catch(() => {});
      if (!running && hasContext) touch();
      return {};
    }
    if (m.op === "relay_send") {
      if (!relaying || !hasContext) return {};
      // Nobody waits for an answer. Chromium has no port before the first frame.
      if (relayPort) relayPort.postMessage(m);
      else if (ffFrame) ffFrame.contentWindow.postMessage({ streamerz: true, request: m }, ORIGIN);
      else await askPage(m, epoch).catch(() => {});
      return {};
    }
    if (!["page", "fetch", "search", "relay_open"].includes(m.op)) throw new Error("unknown request " + m.op);
    return m.op === "fetch" && typeof m.key === "string" && m.key ? once(m, epoch) : ask(m, epoch);
  }

  // A request that changes something on TikTok (a chat message) has a key and runs once. Asked again
  // with the same key, because its answer was lost, it gets that answer. What this browser can't know
  // (it stopped in between) is said as such, never tried again here.
  const answers = new Map();
  let recorded = null;
  // What an earlier run of this worker sent, and the answers it got.
  function record(key, value) {
    if (value === undefined) recorded.delete(key);
    else recorded.set(key, value);
    while (recorded.size > ANSWERS) recorded.delete(recorded.keys().next().value);
    return keep("answers", [...recorded]);
  }
  async function once(m, epoch) {
    const { key, ...request } = m;
    if (!recorded) {
      const kept = await recall("answers");
      recorded ??= new Map(Array.isArray(kept) ? kept : []);
    }
    if (answers.has(key)) {
      report("send.pending");
      return answers.get(key);
    }
    const kept = recorded.get(key);
    if (kept) {
      report(kept === "sent" ? "send.unknown" : "send.recalled");
      return kept === "sent" ? { error: "TikTok's answer was lost.", code: "unknown" } : kept;
    }
    const run = (async () => {
      let result;
      try { result = await ask(request, epoch, () => leave(key)); }
      catch (error) { result = { error: String(error.message || error), code: error.code || "unknown" }; }
      answers.delete(key);
      // One that never left can be asked for again. One whose answer can't be kept stays "sent".
      if (result?.code === "not_sent" || result?.code === "login_required") await record(key, undefined);
      else if (JSON.stringify(result ?? null).length <= ANSWER_MAX) await record(key, result);
      return result;
    })();
    answers.set(key, run);
    return run;
  }

  // The last thing before a message goes: still the login it was written with, and its key written down.
  async function leave(key) {
    if (await recall("account") === undefined) await rememberAccount();
    if (await account() !== await recall("account")) {
      accountChanged().catch(() => {});
      throw failure("The TikTok login changed.", "not_sent");
    }
    if (!(await record(key, "sent"))) {
      report("send.recordFailed");
      throw failure("The browser couldn't note this message.", "not_sent");
    }
  }

  const askPage = (m, epoch = generation) => hasOffscreen ? askOffscreen(m, epoch) : askFrame(m);

  // Whether the page itself is the problem. One that answered "that request failed" is fine, unless it
  // keeps saying so. What the page says about itself ("page") reaches no TikTok, so it proves nothing.
  function broken(m, result) {
    if (!result?.error) {
      if (m.op !== "page") stumbles = 0;
      return false;
    }
    if (result.code === "request_failed") {
      report("page.failed");
      return ++stumbles >= 2;
    }
    return true;
  }

  async function ask(m, epoch, leaving) {
    running++;
    awake();
    try {
      try { await context(); }
      catch (error) { throw failure(String(error.message || error), error.code || "not_sent"); }
      if (epoch !== generation) throw failure("Streamerz closed", "not_sent");
      await leaving?.();
      let result;
      try {
        result = await askPage(m, epoch);
      } catch (error) {
        if (epoch === generation) observe(m, { error: true, code: error.code });
        throw error;
      }
      if (epoch === generation && m.op !== "relay_open") observe(m, result);
      if (m.op !== "relay_open" && broken(m, result)) {
        report("page.replacing");
        await closeContext();
      }
      if (m.op === "relay_open" && result?.ok) {
        relaying = true;
        report("relay.opened");
      }
      if (m.op === "page" && result?.params && pageId) return { ...result, page: pageId };
      return result;
    } finally {
      if (!--running && hasContext && !relaying) touch();
    }
  }

  async function askOffscreen(m, epoch) {
    try { return await ext.runtime.sendMessage({ target: "offscreen", request: m }); }
    catch (error) {
      if (epoch !== generation) throw error;
      report("page.unreachable");
      await closeContext();
      if (m.op === "fetch" && (m.init?.method || "GET").toUpperCase() !== "GET") {
        throw failure(String(error.message || error), /Receiving end does not exist/.test(error.message) ? "not_sent" : "unknown");
      }
      await context();
      if (epoch !== generation) throw new Error("Streamerz closed");
      return ext.runtime.sendMessage({ target: "offscreen", request: m });
    }
  }

  async function askFrame(m) {
    const frame = ffFrame;
    try {
      const ready = await Promise.race([ffReady, new Promise((_, reject) => {
        const timer = setTimeout(() => reject(failure("TikTok didn't load. Try again, or log in from Accounts.", "not_sent")), 30000);
        ffReady.then(() => clearTimeout(timer));
      })]);
      if (ready.error) throw failure(ready.error, ready.code || "not_sent");
      if (!ffFrame?.contentWindow) throw failure("Streamerz closed", "not_sent");
    } catch (error) {
      // A frame that didn't load never will: the next request gets a new one.
      if (frame && ffFrame === frame) {
        report("page.unreachable");
        await closeContext().catch(() => {});
      }
      throw error;
    }
    return new Promise(resolve => {
      const id = ++ffNext;
      const timer = setTimeout(() => { ffPending.delete(id); resolve({ error: "TikTok didn't answer. Try again.", code: "unknown" }); }, 30000);
      ffPending.set(id, { resolve, timer });
      ffFrame.contentWindow.postMessage({ streamerz: true, id, request: m }, ORIGIN);
    });
  }

  async function closeSetupTabs() {
    const tabs = (await ext.tabs.query({})).filter(t => SETUP_RE.test(t.url || ""));
    for (const tab of tabs) {
      const sameWindow = await ext.tabs.query({ windowId: tab.windowId });
      if (sameWindow.length <= 1) await ext.tabs.create({ windowId: tab.windowId });
      await ext.tabs.remove(tab.id).catch(() => {});
    }
  }

  async function remember(pairing) {
    const known = await ext.storage.local.get(["url", "token"]);
    if (known.url === pairing.url && known.token === pairing.token) return false;
    await ext.storage.local.set(pairing);
    return true;
  }

  // A new pairing (Streamerz was set up again, or moved to another port) replaces the old connection.
  async function pair(pairing) {
    if (!(await remember(pairing))) return;
    refusedProtocol = false;
    disconnect();
    state.record("pairing.saved");
    state.update({ pairing: "saved", connection: "disconnected", pendingPort: null,
      updateSide: null, protocolRange: null, ...endpoint(pairing.url) });
  }

  // A setup page already open (the extension was installed from it, or the browser restarted).
  async function pairFromOpenTabs() {
    for (const tab of await ext.tabs.query({})) {
      const pairing = pairingFrom(tab.url);
      if (pairing) await pair(pairing);
    }
  }

  // The files this copy was started with (config.json's "build"): when Streamerz writes new ones, the
  // next connection attempt restarts the extension once, so the browser runs them.
  let loadedBuild;
  let unreadable = false;
  async function settings() {
    let bundled;
    unreadable = false;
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
    } catch {
      unreadable = true;
    }
    return bundled || null;
  }

  function refuse(m) {
    const minimum = Number(m.minimum), maximum = Number(m.maximum);
    if (m.reason === "pairing") {
      state.record("pairing.refused");
      state.update({ pairing: "refused", connection: "disconnected" });
      return;
    }
    if (m.reason === "disabled") {
      turnedOff = true;
      closeContext().catch(() => {});
      return;
    }
    if (m.reason !== "protocol") return;
    refusedProtocol = true;
    const known = Number.isInteger(minimum) && Number.isInteger(maximum);
    const updateSide = !known ? null : maximum < PROTOCOL ? "streamerz" : minimum > PROTOCOL ? "extension" : null;
    if (updateSide) state.record(updateSide === "streamerz" ? "protocol.updateDesktop" : "protocol.updateExtension");
    state.update({ connection: "mismatch", updateSide, protocolRange: known ? { minimum, maximum } : null });
  }

  function desktopState(m) {
    const patch = {};
    if (m.room !== undefined) patch.roomHandle = m.room === null ? "" : cleanHandle(m.room?.handle);
    if (m.queue !== undefined) {
      patch.capacity = m.queue;
      const next = m.queue?.state;
      if (next !== state.raw.capacity?.state && (next === "limited" || next === "full")) state.record("queue." + next);
    }
    if (m.moderation !== undefined && !moderation) {
      patch.moderation = m.moderation
        ? { mode: "readonly", twitch: m.moderation.twitch, youtube: m.moderation.youtube }
        : null;
    }
    state.update(patch);
  }

  // Messages that are about the connection itself and carry no request id.
  function control(m, socket, accept) {
    if (m.op === "hello_ack") {
      telemetry = Array.isArray(m.features) && m.features.includes("telemetry");
      diagnostics = telemetry && m.features.includes("diagnostics");
      accept();
      if (telemetry && socket.readyState === Socket.OPEN) ping();
      return true;
    }
    if (m.op === "hello_refused") {
      refuse(m);
      try { socket.close(); } catch {}
      return true;
    }
    if (m.op === "pong") {
      if (awaited && m.seq === awaited.seq) {
        if (state.raw.heartbeatStale) report("heartbeat.recovered");
        state.update({ heartbeatMs: clock.now() - awaited.at, heartbeatStale: false });
        awaited = null;
      }
      return true;
    }
    if (m.op === "desktop_state") {
      desktopState(m);
      return true;
    }
    return false;
  }

  async function connect({ fresh = false } = {}) {
    if (fresh) refusedProtocol = false;
    if (ws || connecting != null || refusedProtocol) return;
    const attempt = connecting = setTimeout(() => {
      if (connecting !== attempt) return;
      if (ws) dropped(ws);
      else {
        endAttempt();
        retrySoon();
      }
    }, 12000);
    // This is the attempt the timer was waiting for: the alarm and the timer never both try.
    if (retryTimer != null) { clearTimeout(retryTimer); retryTimer = null; }
    let s;
    try {
      s = await settings();
      if (s && connecting === attempt) await openLedger();
    } catch {
      if (connecting === attempt) {
        endAttempt();
        retrySoon();
      }
      return;
    }
    if (connecting !== attempt) return;
    if (!s) {
      endAttempt();
      state.update({ connection: "disconnected", pairing: unreadable ? "unavailable" : "notPaired" });
      return;
    }
    const at = endpoint(s.url);
    let socket;
    try { socket = new Socket(s.url); }
    catch {
      endAttempt();
      retrySoon();
      state.update({ connection: "disconnected", pairing: "saved", ...at });
      return;
    }
    ws = socket;
    turnedOff = false;
    let paired = false;
    state.update({ connection: "connecting", updateSide: null, protocolRange: null,
      pairing: state.raw.pairing === "refused" ? "refused" : "saved", ...at });
    const accept = () => {
      if (paired) return;
      paired = true;
      endAttempt();
      retries = 0;
      state.record("desktop.connected");
      state.update({ connection: "connected", pairing: "paired" });
      closeSetupTabs().catch(() => {});
    };
    socket.onopen = () => {
      if (ws !== socket) return;
      stopPing();
      pingTimer = setInterval(() => {
        if (ws !== socket) return;
        if (socket.readyState !== Socket.OPEN) return dropped(socket);
        try { ping(); } catch { dropped(socket); }
      }, 20000);
      const hello = { op: "hello", token: s.token, protocol: PROTOCOL,
        version: ext.runtime.getManifest().version, features: FEATURES };
      if (ledger) hello.ledger = ledger;
      if (hasContext && pageId && state.raw.accountState === "ready") hello.resume = pageId;
      if (hasContext) touch();
      socket.send(JSON.stringify(hello));
    };
    socket.onmessage = async e => {
      if (ws !== socket) return;
      let m;
      try { m = JSON.parse(e.data); } catch { return; }
      if (!m || typeof m !== "object") return;
      // Heartbeats and acks for the relayed live: nothing to answer.
      if (m.id == null) {
        if (control(m, socket, accept)) return;
        if (m.op === "relay_send" || m.op === "relay_close") handle(m).catch(() => {});
        return;
      }
      accept();
      let reply;
      try { reply = await handle(m); } catch (err) { reply = { error: String(err.message || err), code: err.code }; }
      if (ws === socket && socket.readyState === Socket.OPEN) socket.send(JSON.stringify({ id: m.id, ...reply }));
    };
    socket.onerror = () => dropped(socket);
    socket.onclose = () => dropped(socket);
  }

  async function reconnect() {
    if (!(await settings())) return "notPaired";
    retries = 0;
    refusedProtocol = false;
    state.record("desktop.reconnect");
    disconnect();
    await connect();
    return "ok";
  }

  // Actions from the popup. Destinations are worked out here; the popup only names what to do.
  const actions = {
    reconnect,
    async beginPairing(m) {
      if (m.port === undefined) return "ok";
      const port = validPort(m.port);
      if (!port) return "invalidPort";
      // Only remembered so the popup can guide: the saved token never goes to another listener.
      state.update({ pendingPort: port === state.raw.port ? null : port });
      return "ok";
    },
    async cancelPairing() {
      state.update({ pendingPort: null });
      return "ok";
    },
    async login() {
      await openLogin();
      return "ok";
    },
    async openLive() {
      const room = state.raw.roomHandle;
      await showTab(room && cleanHandle(room) ? `${ORIGIN}/@${room}/live` : `${ORIGIN}/live`, generation);
      return "ok";
    },
    async retryAccount() {
      if (ws?.readyState !== Socket.OPEN) return "notConnected";
      await closeContext();
      if (ws?.readyState !== Socket.OPEN) return "notConnected";
      state.update({ accountState: "loading", accountReason: null });
      // Streamerz reads the page and the account again, the same as after a session change.
      ws.send('{"op":"session_changed"}');
      return "ok";
    },
    async moderationEnable(m) {
      if (!moderation) return "unavailable";
      return moderation.enable(m.enable === true);
    },
    async attachCurrent() {
      return moderation ? moderation.attachCurrent() : "unavailable";
    },
    async detachCurrent() {
      return moderation ? moderation.detachCurrent() : "unavailable";
    },
  };

  // Each port belongs to one packaged page. Any other sender is turned away.
  function serve(port) {
    const page = port.name === POPUP_PORT ? POPUP_URL : port.name === RELAY_PORT ? OFFSCREEN_URL : null;
    if (!page) return;
    if (port.sender?.id !== ext.runtime.id || port.sender?.url !== ext.runtime.getURL(page)) port.disconnect();
    else if (page === POPUP_URL) servePopup(port);
    else serveRelay(port);
  }

  function serveRelay(port) {
    relayPort = port;
    port.onMessage.addListener(push);
    port.onDisconnect.addListener(() => { if (relayPort === port) relayPort = null; });
  }

  function servePopup(port) {
    let open = true;
    const post = message => {
      if (!open) return;
      try { port.postMessage(message); } catch {}
    };
    const unsubscribe = state.subscribe(snapshot => post({ type: "snapshot", snapshot }));
    port.onDisconnect.addListener(() => {
      open = false;
      unsubscribe();
    });
    port.onMessage.addListener(async m => {
      if (!m || !Object.hasOwn(actions, m.type)) return;
      let code;
      try { code = await actions[m.type](m); } catch { code = "failed"; }
      post({ type: "result", action: m.type, opId: Number.isSafeInteger(m.opId) ? m.opId : 0, ok: code === "ok", code });
    });
    moderation?.refresh();
  }

  // TikTok renews its login cookie about once an hour with the same value: only another value is
  // another login. Known by a digest, kept while the browser runs.
  async function account() {
    const cookies = await ext.cookies.getAll({ url: ORIGIN + "/" });
    const value = cookies.find(c => c.name === "sessionid")?.value;
    if (!value) return "";
    const digest = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(value));
    return Array.from(new Uint8Array(digest), b => b.toString(16).padStart(2, "0")).join("");
  }

  async function rememberAccount() {
    if (await recall("account") === undefined) await keep("account", await account());
  }

  let settling = null;
  function cookieChanged({ cookie }) {
    if (cookie.name !== "sessionid" || !/(^|\.)tiktok\.com$/.test(cookie.domain.replace(/^\./, ""))) return;
    if (settling != null) clearTimeout(settling);
    settling = setTimeout(() => { settling = null; accountChanged().catch(() => {}); }, COOKIE_SETTLE);
  }

  async function accountChanged() {
    const now = await account();
    if (now === await recall("account")) return;
    await keep("account", now);
    if (!now) signedOut();
    else {
      recordChange("account.sessionChanged");
      state.update({ accountState: "notActive", accountReason: "sessionChanged", handle: null, roomHandle: null });
    }
    await closeContext();
    if (ws?.readyState === Socket.OPEN) ws.send('{"op":"session_changed"}');
  }

  // Every half minute (Chromium's shortest) while Streamerz can't be reached and this worker sleeps.
  async function ensureAlarm() {
    try {
      if ((await ext.alarms.get?.("streamerz"))?.periodInMinutes === 0.5) return;
    } catch {}
    ext.alarms.create("streamerz", { periodInMinutes: 0.5 });
  }

  // Registers the browser's events. Call once, synchronously, as the background script loads.
  function start() {
    ext.runtime.onConnect?.addListener(serve);
    ext.cookies.onChanged.addListener(cookieChanged);
    ensureAlarm();
    ext.alarms.onAlarm.addListener(() => connect());
    ext.runtime.onStartup.addListener(() => connect({ fresh: true }));
    // Set up opens its tab in the user's existing profile. Retry there immediately, not a minute later.
    ext.tabs.onUpdated.addListener(async (_id, change) => {
      const pairing = pairingFrom(change.url);
      if (pairing) await pair(pairing);
      if (/^(chrome|edge|brave|vivaldi|opera):\/\/extensions\/?/.test(change.url || "") || SETUP_RE.test(change.url || "")) connect({ fresh: true });
    });
    ext.runtime.onInstalled.addListener(async () => {
      await pairFromOpenTabs().catch(() => {});
      connect({ fresh: true });
    });
    pairFromOpenTabs().catch(() => {}).finally(() => connect());
  }

  return {
    state,
    start,
    handle,
    connect,
    settings,
    closeContext,
    // Makes every request in flight stale, as a lost connection does.
    invalidate() { generation++; },
  };
}

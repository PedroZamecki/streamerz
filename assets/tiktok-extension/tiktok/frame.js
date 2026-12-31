// MAIN world: TikTok's own fetch wrapper signs the requests. Only our parent may ask for one.
(() => {
  if (window.parent === window) return;
  const extension = o => /^(moz|chrome)-extension:\/\/[a-z0-9-]+$/.test(o || "") ? o : null;
  // Every store gives the extension its own id, so who embeds the frame is never assumed: Chromium says it
  // in ancestorOrigins (its referrer is empty here). Firefox gives each install its own moz-extension
  // address, so its background page names itself in the frame's address (#streamerz-parent=..., never sent
  // to TikTok).
  let parentOrigin = extension(new URLSearchParams(location.hash.slice(1)).get("streamerz-parent"));
  // Gone before TikTok's scripts run, so it never reaches TikTok (its login redirect copies the address).
  if (location.hash) {
    try { history.replaceState(history.state, "", location.pathname + location.search); } catch {}
  }
  parentOrigin ||= extension(location.ancestorOrigins?.[0]);
  try {
    if (!parentOrigin && document.referrer) parentOrigin = extension(new URL(document.referrer).origin);
  } catch {}
  // TikTok's own redirects (to /login) lose both: the frame keeps the one it was first loaded from.
  try {
    if (parentOrigin) sessionStorage.setItem("streamerz-parent", parentOrigin);
    else parentOrigin = sessionStorage.getItem("streamerz-parent");
  } catch {}
  parentOrigin ||= "chrome-extension://lhijoeeghjcohapolkfkacipklhbnecc";
  const send = data => parent.postMessage({ streamerz: true, ...data }, parentOrigin);
  if (location.pathname.startsWith("/login")) {
    send({ ready: true, error: "Log in to TikTok from Accounts > TikTok > Set up.", code: "login_required" });
    return;
  }
  // The page's own requests say who the browser is (device_id, aid, region...). Keep them all: a busy page
  // fills the browser's default record of 250 before the one we need.
  try { performance.setResourceTimingBufferSize(2000); } catch {}
  const common = () => {
    const urls = performance.getEntriesByType("resource").map(e => e.name)
      .filter(u => /^https:\/\/([a-z0-9-]+\.)*tiktok\.com\//.test(u) && u.includes("device_id=") && u.includes("aid="));
    // A webcast request first (the LIVE ones), else any of TikTok's own (they carry the same keys).
    const best = urls.filter(u => /^https:\/\/webcast[a-z0-9.-]*\.tiktok\.com\//.test(u)).pop() || urls.pop();
    if (!best) return null;
    const params = Object.fromEntries(new URL(best).searchParams);
    // Only webcast requests carry verifyFp: it is TikTok's s_v_web_id cookie.
    if (!params.verifyFp) {
      const fp = document.cookie.match(/(?:^|; )s_v_web_id=([^;]+)/);
      if (fp) params.verifyFp = fp[1];
    }
    return params;
  };
  // TikTok's own request signing is running: its old globals, a request it already signed (X-Bogus,
  // X-Gnarly in the address), or its wrapper in place of the browser's fetch.
  const signed = () => !!(window.byted_acrawler || window.secsdk)
    || performance.getEntriesByType("resource").some(e => /[?&]X-(Bogus|Gnarly)=/.test(e.name))
    || !/\[native code\]/.test(Function.prototype.toString.call(window.fetch));
  // A live's WebSocket, opened here for Streamerz: its frames go back as they come (base64), and
  // Streamerz sends its heartbeats and acks on it. One at a time.
  let relay = null;
  const base64 = buffer => {
    const bytes = new Uint8Array(buffer);
    // The browser's own, where it has one (Chromium 140, Firefox 133).
    if (bytes.toBase64) return bytes.toBase64();
    let text = "";
    for (let i = 0; i < bytes.length; i += 0x8000) text += String.fromCharCode.apply(null, bytes.subarray(i, i + 0x8000));
    return btoa(text);
  };
  function closeRelay() {
    const old = relay;
    relay = null;
    if (old) { old.onclose = old.onmessage = old.onerror = null; try { old.close(); } catch {} }
  }
  function openRelay(url) {
    const u = new URL(url);
    if (u.protocol !== "wss:" || !/(^|\.)tiktok\.com$/.test(u.hostname)) throw new Error("unsupported TikTok address");
    closeRelay();
    const socket = new WebSocket(url);
    socket.binaryType = "arraybuffer";
    relay = socket;
    socket.onmessage = e => { if (relay === socket && e.data instanceof ArrayBuffer) send({ push: { op: "relay_frame", data: base64(e.data) } }); };
    socket.onclose = e => { if (relay === socket) { relay = null; send({ push: { op: "relay_closed", reason: "closed (" + e.code + ")" } }); } };
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => { if (relay === socket) closeRelay(); reject(new Error("TikTok's live didn't answer")); }, 20000);
      socket.onopen = () => { clearTimeout(timer); resolve({ ok: true }); };
      socket.onerror = () => { clearTimeout(timer); if (relay === socket) { closeRelay(); reject(new Error("TikTok refused the live's connection")); } };
    });
  }
  async function request(m) {
    if (!m || typeof m !== "object") throw new Error("invalid request");
    if (m.op === "relay_open") return openRelay(m.url);
    if (m.op === "relay_send") {
      if (relay?.readyState === WebSocket.OPEN) relay.send(Uint8Array.from(atob(m.data || ""), c => c.charCodeAt(0)));
      return {};
    }
    if (m.op === "relay_close") { closeRelay(); return {}; }
    if (m.op === "page") {
      const params = common();
      if (!params) throw new Error("TikTok hasn't finished loading. Try again.");
      return { params };
    }
    let url = m.url;
    if (m.op === "search") {
      const params = common();
      if (!params) throw new Error("TikTok hasn't finished loading. Try again.");
      for (const k of Object.keys(params)) if (k.startsWith("X-") || k === "msToken") delete params[k];
      let ctx;
      try {
        ctx = JSON.parse(document.getElementById("__UNIVERSAL_DATA_FOR_REHYDRATION__")?.textContent || "{}").__DEFAULT_SCOPE__?.["webapp.app-context"];
      } catch {}
      Object.assign(params, { aid: "1988", app_name: "tiktok_web", channel: "tiktok_web", keyword: m.query,
        count: "12", cursor: "0", offset: "0", from_page: "search", is_non_personalized_search: "0", odinId: ctx?.user?.uid || "",
        web_search_code: JSON.stringify({ tiktok: { client_params_x: { search_engine: {
          ies_mt_user_live_video_card_use_libra: 1, mt_search_general_user_live_card: 1 } }, search_server: {} } }) });
      url = "https://www.tiktok.com/api/search/user/full/?" + new URLSearchParams(params);
    }
    const u = new URL(url);
    if (u.protocol !== "https:" || !["www.tiktok.com", "webcast.tiktok.com"].includes(u.hostname)) throw new Error("unsupported TikTok address");
    const started = performance.now();
    // What Streamerz writes in its log when TikTok doesn't take a request: never what was asked or said.
    const trace = more => ({ page: Math.round(started / 1000), ms: Math.round(performance.now() - started), ...more });
    try {
      const res = await fetch(url, { ...m.init, credentials: "include" });
      // TikTok's wrapper can swallow a failure and give nothing back.
      if (!res) throw new Error("TikTok's page gave no answer");
      const body = await res.text();
      const headers = [...(res.headers?.keys?.() ?? [])];
      const check = headers.includes("bdturing-verify") ? "bdturing-verify"
        : headers.some(name => /verify|captcha|turing/i.test(name)) ? "verification" : "";
      const mime = res.headers?.get("content-type")?.split(";")[0].trim().toLowerCase();
      const type = ["text/plain", "text/html", "application/json", "application/octet-stream"].includes(mime) ? mime : "other";
      return { status: res.status, body, trace: trace({ type, size: body.length, ...(check && { check }) }) };
    } catch (err) {
      // The page works, this request didn't: it may or may not have reached TikTok.
      throw Object.assign(new Error(String(err?.message || err)), { code: "request_failed", trace: trace() });
    }
  }
  window.addEventListener("message", async e => {
    const fromExt = extension(e.origin);
    if (e.source !== parent || (e.origin !== parentOrigin && !fromExt) || e.data?.streamerz !== true) return;
    if (fromExt) parentOrigin = fromExt;
    // Heartbeats and acks come without an id: nobody waits for an answer.
    let result;
    try { result = await request(e.data.request); } catch (err) { result = { error: String(err.message || err), code: err.code || undefined, trace: err.trace }; }
    if (e.data.id != null) send({ id: e.data.id, result });
  });
  // Only while loading, never an idle poll.
  (async () => {
    for (let i = 0; i < 50; i++) {
      if (signed() && common()) {
        send({ ready: true });
        try {
          window.requestAnimationFrame = () => 0;
          window.stop();
        } catch {}
        return;
      }
      await new Promise(resolve => setTimeout(resolve, 500));
    }
    // Given up: say what is missing, so the log tells why.
    const missing = [!signed() && "signer", !common() && "request details"].filter(Boolean);
    send({ ready: true, error: "TikTok's page didn't finish loading (no " + missing.join(", ") + "). Try again." });
  })();
})();

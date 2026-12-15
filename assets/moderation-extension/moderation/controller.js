// Attaches moderator chat tabs the user picks to Streamerz. Used by the standalone extension and by
// the optional module of the unified build. The token stays in this worker.
const CONFIG_URL_RE = /^ws:\/\/(127\.0\.0\.1|localhost|\[::1\]):\d{1,5}\/streamerz\/moderation$/;

export function eligibility(address) {
  let url;
  try { url = new URL(address || ""); } catch { return null; }
  if (url.protocol !== "https:") return null;
  const twitch = url.hostname === "www.twitch.tv" && url.pathname.startsWith("/moderator/") ||
    url.hostname === "dashboard.twitch.tv" && url.pathname.endsWith("/stream-manager");
  if (twitch) return { platform: "twitch", video: "" };
  if (url.hostname !== "www.youtube.com" || url.pathname !== "/live_chat") return null;
  const video = url.searchParams.get("v") || "";
  return /^[\w-]{11}$/.test(video) ? { platform: "youtube", video } : null;
}

export function createController({ ext, WebSocket: Socket = globalThis.WebSocket, loadConfig, onTab = () => {}, onChange = () => {} }) {
  const links = new Map();
  const opening = new Set();

  // Closed on purpose, which is not a failure even before the feed was up.
  function detach(tabId) {
    const link = links.get(tabId);
    if (!link) return;
    link.closing = true;
    link.socket.close();
  }

  function detachAll() {
    opening.clear();
    for (const [tabId, link] of [...links]) {
      detach(tabId);
      // The close event comes later: stop counting this tab now.
      link.drop();
    }
  }

  async function attach(tab) {
    const tabId = tab.id;
    if (links.has(tabId) || opening.has(tabId)) return "ok";
    const target = eligibility(tab.url);
    if (!target) return "unsupportedTab";
    opening.add(tabId);
    let config;
    try {
      config = await loadConfig();
    } catch {
      config = null;
    }
    // Detached or turned off while the settings were read.
    if (!opening.delete(tabId)) return "ok";
    if (!config || !CONFIG_URL_RE.test(config.url || "") || !config.token) return "notConfigured";
    const socket = new Socket(config.url);
    let tabPort, active = false, dropped = false;
    const link = { socket, platform: target.platform, ready: false, drop };
    links.set(tabId, link);
    onChange();
    function drop() {
      if (dropped) return;
      dropped = true;
      if (links.get(tabId) === link) links.delete(tabId);
      tabPort?.disconnect();
      onTab(tabId, active || link.closing ? "detached" : "failed");
      onChange();
    }
    socket.onclose = drop;
    socket.onopen = () => socket.send(JSON.stringify({ op: "hello", token: config.token, platform: target.platform, video: target.video }));
    socket.onmessage = async event => {
      try {
        const message = JSON.parse(event.data);
        if (message.op === "ready" && !tabPort) {
          await ext.scripting.executeScript({ target: { tabId }, files: ["moderation/page.js"], world: "MAIN" });
          await ext.scripting.executeScript({ target: { tabId }, files: ["moderation/tab.js"] });
          if (dropped || socket.readyState !== Socket.OPEN) return;
          tabPort = ext.tabs.connect(tabId, { name: "streamerz-moderation", frameId: 0 });
          tabPort.onDisconnect.addListener(() => socket.close());
          tabPort.onMessage.addListener(data => {
            if (socket.readyState === Socket.OPEN && socket.bufferedAmount < 32_768) {
              socket.send(JSON.stringify(data));
            }
            if (data.op === "feed") {
              link.ready = data.ready === true;
              onTab(tabId, link.ready ? "attached" : "waiting");
              onChange();
            }
          });
          active = true;
          onTab(tabId, "waiting");
        } else if (message.op === "approve") {
          tabPort?.postMessage(message);
        } else if (message.op === "idle") {
          tabPort?.postMessage({ op: "refresh" });
        }
      } catch {
        socket.close();
      }
    };
    return "ok";
  }

  return {
    attach,
    detach(tabId) {
      opening.delete(tabId);
      detach(tabId);
    },
    detachAll,
    has: tabId => links.has(tabId) || opening.has(tabId),
    tabState: tabId => (!links.has(tabId) ? null : links.get(tabId).ready ? "attached" : "connecting"),
    // Only feeds the page confirmed count as attached.
    counts() {
      const counts = { twitch: 0, youtube: 0, connecting: 0 };
      for (const link of links.values()) {
        if (link.ready) counts[link.platform]++;
        else counts.connecting++;
      }
      return counts;
    },
  };
}

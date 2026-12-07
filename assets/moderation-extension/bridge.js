// Access comes from the toolbar button on the active tab. The token stays in this worker.
const links = new Map();

function badge(tabId, text, title) {
  chrome.action.setBadgeText({ tabId, text }).catch(() => {});
  chrome.action.setTitle({ tabId, title }).catch(() => {});
}

chrome.action.onClicked.addListener(async tab => {
  const tabId = tab.id;
  if (links.has(tabId)) {
    links.get(tabId).close();
    return;
  }
  try {
    const url = new URL(tab.url);
    const twitch = url.hostname === "www.twitch.tv" && url.pathname.startsWith("/moderator/") ||
      url.hostname === "dashboard.twitch.tv" && url.pathname.endsWith("/stream-manager");
    const platform = twitch ? "twitch" :
      url.hostname === "www.youtube.com" && url.pathname === "/live_chat" ? "youtube" : "";
    const video = platform === "youtube" ? url.searchParams.get("v") || "" : "";
    if (!platform || (platform === "youtube" && !/^[\w-]{11}$/.test(video))) {
      throw new Error("Open Twitch chat or a YouTube live chat popout first.");
    }
    const config = await fetch(chrome.runtime.getURL("config.json")).then(response => response.json());
    const socket = new WebSocket(config.url);
    let tabPort, active = false;
    links.set(tabId, socket);
    socket.onclose = () => {
      if (links.get(tabId) !== socket) return;
      links.delete(tabId);
      tabPort?.disconnect();
      if (active) badge(tabId, "", "Connect this moderator chat to Streamerz");
      else badge(tabId, "!", "Could not connect. Run browser moderation setup in Streamerz.");
    };
    socket.onopen = () => socket.send(JSON.stringify({ op: "hello", token: config.token, platform, video }));
    socket.onmessage = async event => {
      try {
        const message = JSON.parse(event.data);
        if (message.op === "ready" && !tabPort) {
          await chrome.scripting.executeScript({ target: { tabId }, files: ["page.js"], world: "MAIN" });
          await chrome.scripting.executeScript({ target: { tabId }, files: ["tab.js"] });
          if (socket.readyState !== WebSocket.OPEN) return;
          tabPort = chrome.tabs.connect(tabId, { name: "streamerz-moderation", frameId: 0 });
          tabPort.onDisconnect.addListener(() => socket.close());
          tabPort.onMessage.addListener(data => {
            if (socket.readyState === WebSocket.OPEN && socket.bufferedAmount < 32_768) {
              socket.send(JSON.stringify(data));
            }
            if (data.op === "feed") {
              badge(tabId, data.ready ? "ON" : "...", data.ready ?
                "Disconnect this moderator chat from Streamerz" : "Waiting for this tab's moderator feed");
            }
          });
          active = true;
          badge(tabId, "...", "Waiting for this tab's moderator feed");
        } else if (message.op === "approve") {
          tabPort?.postMessage(message);
        } else if (message.op === "idle") {
          tabPort?.postMessage({ op: "refresh" });
        }
      } catch {
        socket.close();
      }
    };
  } catch (error) {
    badge(tabId, "!", error.message);
  }
});

chrome.tabs.onRemoved.addListener(tabId => links.get(tabId)?.close());
chrome.tabs.onUpdated.addListener((tabId, change) => {
  if (change.status === "loading" || change.url) links.get(tabId)?.close();
});

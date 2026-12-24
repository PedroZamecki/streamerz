// The separate moderation extension: the toolbar button attaches or detaches the current tab.
import { createController, eligibility } from "./controller.js";

export function createStandalone({ ext, fetch = globalThis.fetch.bind(globalThis), WebSocket: Socket }) {
  const say = (key, fallback) => ext.i18n?.getMessage(key) || fallback;
  function badge(tabId, text, title) {
    ext.action.setBadgeText({ tabId, text }).catch(() => {});
    ext.action.setTitle({ tabId, title }).catch(() => {});
  }
  const connectTitle = () => say("moderation_actionConnect", "Connect this moderator chat to Streamerz");
  const setupError = () => say("moderation_actionSetup", "Could not connect. Run browser moderation setup in Streamerz.");

  const controller = createController({
    ext,
    WebSocket: Socket,
    loadConfig: () => fetch(ext.runtime.getURL("config.json")).then(response => response.json()),
    onTab(tabId, status) {
      if (status === "detached") badge(tabId, "", connectTitle());
      else if (status === "failed") badge(tabId, "!", setupError());
      else if (status === "attached") badge(tabId, "ON", say("moderation_actionDisconnect", "Disconnect this moderator chat from Streamerz"));
      else badge(tabId, "...", say("moderation_actionWaiting", "Waiting for this tab's moderator feed"));
    },
  });

  async function clicked(tab) {
    if (controller.has(tab.id)) {
      controller.detach(tab.id);
      return;
    }
    if (!eligibility(tab.url)) {
      badge(tab.id, "!", say("moderation_actionUnsupported", "Open Twitch chat or a YouTube live chat popout first."));
      return;
    }
    let code;
    try { code = await controller.attach(tab); } catch { code = "failed"; }
    if (code !== "ok") badge(tab.id, "!", setupError());
  }

  function start() {
    ext.action.onClicked.addListener(clicked);
    ext.tabs.onRemoved.addListener(tabId => controller.detach(tabId));
    ext.tabs.onUpdated.addListener((tabId, change) => {
      if (change.status === "loading" || change.url) controller.detach(tabId);
    });
  }

  return { start, clicked, controller };
}

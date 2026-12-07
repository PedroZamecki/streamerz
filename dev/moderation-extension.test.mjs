import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import vm from "node:vm";

const page = readFileSync(new URL("../assets/moderation-extension/page.js", import.meta.url), "utf8");

function browser(hostname, extra = {}) {
  const listeners = new Set(), sent = [];
  const origin = "https://" + hostname;
  const window = {
    addEventListener(_kind, listener) { listeners.add(listener); },
    removeEventListener(_kind, listener) { listeners.delete(listener); },
    postMessage(message) { sent.push(message); },
    ...extra.window,
  };
  vm.runInNewContext(page, { ...extra, window, location: { hostname, origin } });
  return {
    sent,
    send(op, data = {}, sender = origin) {
      for (const listener of [...listeners]) {
        listener({ source: window, origin: sender, data: { streamerzModeration: "tab", channel: "fixture", op, ...data } });
      }
    },
  };
}

test("Twitch forwards only the exact messages the moderator feed marks as raiders", () => {
  const feed = new EventTarget();
  const tab = browser("www.twitch.tv", { window: { __twitch_pubsub_events: feed } });
  tab.send("start");
  function notify(type, source_channel_id) {
    feed.dispatchEvent(new CustomEvent("notification", {
      detail: JSON.stringify({ type: "chat-highlight", data: { msg_id: "raid-message", highlights: [{ type, source_channel_id }] } }),
    }));
  }
  notify("returning_chatter", "42");
  notify("raider", "42");
  assert.deepEqual(JSON.parse(JSON.stringify(tab.sent)), [{
    op: "raid", id: "raid-message", source: "42", streamerzModeration: "page", channel: "fixture",
  }]);
  tab.send("stop");
  notify("raider", "42");
  assert.equal(tab.sent.length, 1);
});

test("YouTube requests approval only for the selected, currently held message", () => {
  let changed, clicks = 0;
  let visible = [];
  let items = [{
    isConnected: true,
    data: { id: "held", authorName: { simpleText: "Ana" }, authorExternalChannelId: "UC123", message: { runs: [{ text: "Test" }] } },
    querySelectorAll: () => [{
      disabled: false, textContent: "Mostrar", getAttribute: () => null,
      click() { clicks++; items = []; visible = [{ data: { id: "held" } }]; changed(); },
    }],
  }];
  const tab = browser("www.youtube.com", {
    document: { querySelector: () => ({}), querySelectorAll: selector => selector.includes("auto-mod") ? items : visible },
    MutationObserver: class {
      constructor(callback) { changed = callback; }
      observe() {}
      disconnect() {}
    },
  });
  tab.send("start");
  assert.equal(tab.sent[0].text, "Test");
  tab.send("approve", { id: "held" }, "https://example.org");
  tab.send("approve", { id: "other" });
  assert.equal(clicks, 0);
  assert.equal(tab.sent[1].op, "reviewFailed");
  tab.send("approve", { id: "held" });
  assert.equal(clicks, 1);
  assert.equal(tab.sent.at(-2).op, "removed");
  assert.equal(tab.sent.at(-1).op, "approved");
  assert.equal(tab.sent.at(-1).id, "held");
});
